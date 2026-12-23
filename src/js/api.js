/**
 * Shortcut AI — API layer (Tauri IPC)
 *
 * Streaming uses a Tauri Channel; cancelling actually drops the upstream HTTP
 * request instead of only hiding the UI.
 */

const { invoke, Channel } = window.__TAURI__.core;

const MAX_STREAM_CHARS = 200000;

// Mirrors Settings → "Streaming respons".
let STREAM_ENABLED = true;

async function initAPI() {
  try {
    const settings = await invoke('get_settings');
    STREAM_ENABLED = settings.stream_responses !== false;
  } catch (error) {
    console.warn('Could not read stream setting:', error);
  }
  return true;
}

/**
 * Detect content type and get available actions.
 */
async function detectContent(content, hasImage = false) {
  return invoke('detect_content', { content, hasImage });
}

function makeRequestId() {
  return (crypto.randomUUID && crypto.randomUUID()) || String(Date.now()) + Math.random();
}

/** One channel wrapper for every streaming command (main, screen, follow-up). */
function streamController(requestId, onChunk, onDone, onError) {
  const channel = new Channel();
  let settled = false;
  let totalChars = 0;

  channel.onmessage = (event) => {
    if (settled) return;
    if (event.type === 'chunk') {
      totalChars += event.text.length;
      if (totalChars > MAX_STREAM_CHARS) {
        settled = true;
        invoke('cancel_action', { requestId }).catch(() => {});
        onError?.(new Error('Jawaban dipotong: melebihi batas 200.000 karakter'));
        return;
      }
      onChunk?.(event.text);
    } else if (event.type === 'done') {
      settled = true;
      onDone?.(event);
    } else if (event.type === 'error') {
      settled = true;
      onError?.(new Error(event.message));
    }
  };

  return {
    channel,
    isSettled: () => settled,
    stop: () => { settled = true; },
    abort() {
      if (settled) return;
      settled = true;
      invoke('cancel_action', { requestId }).catch(() => {});
    },
  };
}

function invokeStream(command, args, onChunk, onDone, onError) {
  const requestId = makeRequestId();
  const controller = streamController(requestId, onChunk, onDone, onError);
  invoke(command, {
    ...args,
    requestId,
    stream: STREAM_ENABLED,
    onEvent: controller.channel,
  }).catch((error) => {
    if (controller.isSettled()) return;
    controller.stop();
    onError?.(error instanceof Error ? error : new Error(String(error)));
  });
  return { abort: () => controller.abort() };
}

function actionRequest(params) {
  return {
    action_id: params.action_id,
    content: params.content || '',
    image_base64: params.image_base64 || null,
    image_mime_type: params.image_mime_type || null,
    target_lang: params.target_lang || null,
    user_prompt: params.user_prompt || null,
    provider: params.provider || null,
    model: params.model || null,
  };
}

/**
 * Execute an AI action with streaming.
 * @returns {{abort: Function}}
 */
function executeActionStream(params, onChunk, onDone, onError) {
  return invokeStream('run_action', { request: actionRequest(params) }, onChunk, onDone, onError);
}

/**
 * Execute a Context Capsule action with streaming. The screen context and the
 * full screenshot stay in Rust; only the answer chunks cross the channel.
 */
function executeScreenActionStream(payload, onChunk, onDone, onError) {
  return invokeStream('run_screen_action', {
    sessionId: payload.session_id,
    actionId: payload.action_id,
    userPrompt: payload.user_prompt || null,
    targetLang: payload.target_lang || null,
    includeImage: !!payload.include_image,
  }, onChunk, onDone, onError);
}

// --- Follow-up --------------------------------------------------------------

function executeFollowUpStream(params, onChunk, onDone, onError) {
  return invokeStream('run_follow_up', {
    request: actionRequest(params),
    initialAnswer: params.initial_answer || '',
    turns: params.turns || [],
    userPrompt: params.follow_up || '',
  }, onChunk, onDone, onError);
}

function executeScreenFollowUpStream(payload, initialAnswer, turns, followUp, provider, model, onChunk, onDone, onError) {
  return invokeStream('run_screen_follow_up', {
    sessionId: payload.session_id,
    actionId: payload.action_id,
    originalUserPrompt: payload.user_prompt || null,
    targetLang: payload.target_lang || null,
    initialAnswer,
    turns,
    userPrompt: followUp,
    provider: provider || null,
    model: model || null,
  }, onChunk, onDone, onError);
}

// --- Settings ---------------------------------------------------------------

async function getSettings() {
  return invoke('get_settings');
}

async function updateSettings(updates) {
  return invoke('update_settings', { patch: updates });
}

// --- Custom prompts ---------------------------------------------------------

async function getCustomPrompts() {
  return invoke('get_prompts');
}

async function createCustomPrompt(payload) {
  return invoke('create_prompt', { prompt: payload });
}

async function updateCustomPrompt(promptId, payload) {
  return invoke('update_prompt', { promptId, prompt: payload });
}

async function deleteCustomPrompt(promptId) {
  return invoke('delete_prompt', { promptId });
}

// --- Providers --------------------------------------------------------------

async function getProviders(force = false) {
  return invoke('get_providers', { force });
}

// --- History ----------------------------------------------------------------

async function getHistory(limit = 50, offset = 0) {
  const items = await invoke('get_history', { limit, offset });
  return { items, limit, offset };
}

async function deleteHistoryItem(id) {
  const deleted = await invoke('delete_history_item', { id });
  return { deleted, id };
}

async function getHistoryItem(id) {
  return invoke('get_history_item', { id });
}

async function clearHistory() {
  const count = await invoke('clear_history');
  return { cleared: true, count };
}

async function searchHistory(query, limit = 50, offset = 0) {
  const items = await invoke('search_history', { q: query, limit, offset });
  return { items, query, limit, offset };
}

async function exportHistory(ids) {
  return invoke('export_history', { ids });
}
