/**
 * shortcutAI — API Communication Layer
 * Handles all HTTP requests to the Python backend.
 */

let BACKEND_URL = 'http://127.0.0.1:8765';
let AUTH_TOKEN = null;

/**
 * Build headers with auth token for all API requests.
 */
function apiHeaders(extra = {}) {
  const headers = { ...extra };
  if (AUTH_TOKEN) {
    headers['X-Auth-Token'] = AUTH_TOKEN;
  }
  return headers;
}

// Initialize backend URL and auth token from Electron
async function initAPI() {
  if (window.rightClickAI) {
    BACKEND_URL = await window.rightClickAI.getBackendUrl();
    try {
      AUTH_TOKEN = await window.rightClickAI.getAuthToken();
    } catch (e) {
      console.warn('Failed to get auth token:', e);
    }
  }
}

async function apiFetch(path, opts = {}) {
  const res = await fetch(`${BACKEND_URL}${path}`, {
    ...opts,
    headers: apiHeaders(opts.headers || {}),
  });
  if (!res.ok) {
    const err = await res.json().catch(() => ({ detail: res.statusText }));
    throw new Error(err.detail || `Request failed: ${res.status}`);
  }
  return res;
}

/**
 * Detect content type and get available actions.
 */
async function detectContent(content, hasImage = false) {
  const res = await apiFetch('/api/ai/detect', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ content, has_image: hasImage }),
  });
  return res.json();
}

/**
 * Execute an AI action with streaming SSE response.
 * @param {Object} params - Action parameters
 * @param {Function} onChunk - Called with each text chunk
 * @param {Function} onDone - Called when streaming is complete
 * @param {Function} onError - Called on error
 * @returns {AbortController} - Controller to abort the stream
 */
function executeActionStream(params, onChunk, onDone, onError) {
  const controller = new AbortController();
  // Hard cap so a compromised/huge backend stream can't OOM the renderer.
  const MAX_STREAM_CHARS = 200000;
  let totalChars = 0;

  // 3-minute timeout
  const timeoutId = setTimeout(() => controller.abort(), 180000);

  fetch(`${BACKEND_URL}/api/ai/action`, {
    method: 'POST',
    headers: apiHeaders({ 'Content-Type': 'application/json' }),
    body: JSON.stringify({ ...params, stream: true }),
    signal: controller.signal,
  })
    .then(async (response) => {
      if (!response.ok) {
        const err = await response.json().catch(() => ({ detail: 'Unknown error' }));
        throw new Error(err.detail || `HTTP ${response.status}`);
      }

      const reader = response.body.getReader();
      const decoder = new TextDecoder();
      let buffer = '';

      while (true) {
        const { done, value } = await reader.read();
        if (done) break;

        buffer += decoder.decode(value, { stream: true });
        const lines = buffer.split('\n');
        buffer = lines.pop() || '';

        for (const line of lines) {
          if (line.startsWith('data: ')) {
            try {
              const data = JSON.parse(line.slice(6));
              if (data.chunk) {
                totalChars += data.chunk.length;
                if (totalChars > MAX_STREAM_CHARS) {
                  onError?.(new Error('Response truncated: exceeded 200k char limit'));
                  controller.abort();
                  return;
                }
                onChunk(data.chunk);
              }
              if (data.done) {
                onDone?.();
                return;
              }
              if (data.error) {
                onError?.(new Error(data.error));
                return;
              }
            } catch (e) {
              console.warn('SSE parse error:', line.substring(0, 100), e.message);
            }
          }
        }
      }
      onDone?.();
    })
    .catch((err) => {
      if (err.name !== 'AbortError') {
        onError?.(err);
      }
    })
    .finally(() => {
      clearTimeout(timeoutId);
    });

  return controller;
}

/**
 * Get app settings.
 */
async function getSettings() {
  const res = await apiFetch('/api/settings');
  return res.json();
}

/**
 * Update app settings.
 */
async function updateSettings(updates) {
  const res = await apiFetch('/api/settings', {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(updates),
  });
  return res.json();
}

/**
 * Get custom prompts.
 */
async function getCustomPrompts() {
  const res = await apiFetch('/api/settings/prompts');
  return res.json();
}

async function createCustomPrompt(payload) {
  const res = await apiFetch('/api/settings/prompts', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  return res.json();
}

async function updateCustomPrompt(promptId, payload) {
  const res = await apiFetch(`/api/settings/prompts/${encodeURIComponent(promptId)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  return res.json();
}

async function deleteCustomPrompt(promptId) {
  const res = await apiFetch(`/api/settings/prompts/${encodeURIComponent(promptId)}`, {
    method: 'DELETE',
  });
  return res.json();
}

/**
 * Get available providers and their status.
 */
async function getProviders() {
  const res = await apiFetch('/api/ai/providers');
  return res.json();
}

/**
 * Get interaction history.
 */
async function getHistory(limit = 50, offset = 0) {
  const res = await apiFetch(`/api/ai/history?limit=${limit}&offset=${offset}`);
  return res.json();
}

/**
 * Delete a single history item.
 */
async function deleteHistoryItem(id) {
  const res = await apiFetch(`/api/ai/history/${id}`, { method: 'DELETE' });
  return res.json();
}

/**
 * Get a single history item with full response.
 */
async function getHistoryItem(id) {
  const res = await apiFetch(`/api/ai/history/${id}`);
  return res.json();
}

async function clearHistory() {
  const res = await apiFetch('/api/ai/history', { method: 'DELETE' });
  return res.json();
}

async function searchHistory(query, limit = 50) {
  const res = await apiFetch(`/api/ai/history/search?q=${encodeURIComponent(query)}&limit=${limit}`);
  return res.json();
}

async function exportHistory(ids) {
  const res = await apiFetch('/api/ai/export', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ids }),
  });
  return res.text();
}
