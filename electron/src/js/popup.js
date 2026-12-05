/**
 * shortcutAI — Popup Logic
 * Handles action menu display, keyboard shortcuts, and auto-paste.
 */

let clipboardData = null;
let detectedType = 'text';
let currentActions = [];

const LANGUAGES = [
  { code: 'id', name: 'Indonesia', flag: '🇮🇩' },
  { code: 'en', name: 'English', flag: '🇺🇸' },
  { code: 'ja', name: '日本語', flag: '🇯🇵' },
  { code: 'ko', name: '한국어', flag: '🇰🇷' },
  { code: 'zh', name: '中文', flag: '🇨🇳' },
  { code: 'ar', name: 'العربية', flag: '🇸🇦' },
  { code: 'es', name: 'Español', flag: '🇪🇸' },
  { code: 'fr', name: 'Français', flag: '🇫🇷' },
  { code: 'de', name: 'Deutsch', flag: '🇩🇪' },
  { code: 'pt', name: 'Português', flag: '🇧🇷' },
  { code: 'ru', name: 'Русский', flag: '🇷🇺' },
  { code: 'th', name: 'ไทย', flag: '🇹🇭' },
  { code: 'vi', name: 'Tieng Viet', flag: 'VN' },
  { code: 'ms', name: 'Melayu', flag: '🇲🇾' },
];

// --- Init ---
document.addEventListener('DOMContentLoaded', async () => {
  // Register IPC listener BEFORE any async ops (prevents race condition)
  window.rightClickAI.onClipboardData(async (data) => {
    clipboardData = data;
    await processClipboard(data);
  });

  await initAPI();

  // Auto-paste checkbox
  const autoPasteCheckbox = document.getElementById('autoPasteCheck');
  try {
    autoPasteCheckbox.checked = await window.rightClickAI.getAutoPaste();
  } catch (e) {
    autoPasteCheckbox.checked = false;
  }

  autoPasteCheckbox.addEventListener('change', () => {
    updateSettings({ auto_paste: autoPasteCheckbox.checked }).catch(console.warn);
  });

  // Ask AI input
  document.getElementById('askAiInput').addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      sendAskAI();
    }
  });

  document.getElementById('askAiSend').addEventListener('click', sendAskAI);

  // Language overlay back button
  document.getElementById('langBack').addEventListener('click', () => {
    document.getElementById('langOverlay').classList.remove('active');
  });

  // File picker + drag & drop for images
  const pickInput = document.getElementById('pickImageInput');
  const pickBtn = document.getElementById('pickImageBtn');
  const clearBtn = document.getElementById('clearImageBtn');
  pickBtn?.addEventListener('click', () => pickInput?.click());
  clearBtn?.addEventListener('click', clearPickedImage);
  pickInput?.addEventListener('change', async (e) => {
    const f = e.target.files && e.target.files[0];
    if (f) await handlePickedFile(f);
    e.target.value = '';
  });
  const popupEl = document.getElementById('popup');
  popupEl?.addEventListener('dragover', (e) => { e.preventDefault(); popupEl.style.outline = '1px dashed var(--accent-border)'; });
  popupEl?.addEventListener('dragleave', () => { popupEl.style.outline = ''; });
  popupEl?.addEventListener('drop', async (e) => {
    e.preventDefault();
    popupEl.style.outline = '';
    const f = e.dataTransfer?.files && e.dataTransfer.files[0];
    if (f) await handlePickedFile(f);
  });

  // Keyboard navigation
  document.addEventListener('keydown', (e) => {
    // Don't intercept when typing in the Ask AI input
    if (document.activeElement === document.getElementById('askAiInput')) {
      if (e.key === 'Escape') {
        document.getElementById('askAiInput').blur();
      }
      return;
    }

    if (e.key === 'Escape') {
      window.rightClickAI.closeWindow();
      return;
    }

    // Press 1-9 to trigger action
    if (e.key >= '1' && e.key <= '9') {
      const idx = parseInt(e.key) - 1;
      if (idx < currentActions.length) {
        e.preventDefault();
        onActionClick(currentActions[idx]);
      }
      return;
    }

    // Press / to focus the Ask AI input
    if (e.key === '/' && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      document.getElementById('askAiInput').focus();
    }
  });
});

// --- Image helpers (preview + file picker + resize) ---
function setImagePreview(base64, mime) {
  const wrap = document.getElementById('imagePreviewWrap');
  const img = document.getElementById('imagePreview');
  const meta = document.getElementById('imageMeta');
  const clearBtn = document.getElementById('clearImageBtn');
  if (!base64) {
    wrap.classList.remove('has-image');
    img.removeAttribute('src');
    meta.textContent = '';
    if (clearBtn) clearBtn.style.display = 'none';
    return;
  }
  const mimeType = mime || 'image/png';
  const approxKB = Math.round((base64.length * 3/4)/1024);
  img.src = `data:${mimeType};base64,${base64}`;
  meta.innerHTML = `${mimeType} · ~${approxKB} KB <span class="remove-image" id="removeImageLink" style="margin-left:6px;cursor:pointer;">✕ hapus</span>`;
  wrap.classList.add('has-image');
  if (clearBtn) clearBtn.style.display = '';
  document.getElementById('removeImageLink')?.addEventListener('click', clearPickedImage);
}

function clearPickedImage() {
  if (!clipboardData) clipboardData = { text: '', hasImage: false, imageBase64: null, imageMimeType: null };
  clipboardData.imageBase64 = null;
  clipboardData.imageMimeType = null;
  clipboardData.hasImage = false;
  setImagePreview(null, null);
  // re-detect so action list switches back to text/code
  processClipboard({ text: clipboardData.text || '', hasImage: false, imageBase64: null, imageMimeType: null });
}

async function handlePickedFile(file) {
  if (!file || !file.type.startsWith('image/')) {
    alert('Pilih file gambar (png/jpg/webp/gif).');
    return;
  }
  if (file.size > 8 * 1024 * 1024) {
    alert('Gambar terlalu besar (>8 MB). Pilih yang lebih kecil.');
    return;
  }
  const dataUrl = await new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(r.result);
    r.onerror = rej;
    r.readAsDataURL(file);
  });
  // dataUrl = data:image/png;base64,xxxx
  const m = String(dataUrl).match(/^data:(.+);base64,(.+)$/);
  if (!m) return;
  let mime = m[1];
  let b64 = m[2];
  // lightweight client resize: if >1.2 MB base64, downscale via canvas
  const approxKB = (b64.length * 3/4)/1024;
  if (approxKB > 1200) {
    try {
      const resized = await downscaleDataUrl(dataUrl, 1280);
      const mm = String(resized).match(/^data:(.+);base64,(.+)$/);
      if (mm) { mime = mm[1]; b64 = mm[2]; }
    } catch (_) { /* keep original */ }
  }
  if (!clipboardData) clipboardData = { text: '', hasImage: false, imageBase64: null, imageMimeType: null };
  clipboardData.imageBase64 = b64;
  clipboardData.imageMimeType = mime;
  clipboardData.hasImage = true;
  if (!clipboardData.text) clipboardData.text = '';
  setImagePreview(b64, mime);
  // re-detect to update actions (image prompts)
  await processClipboard({ text: clipboardData.text || '', hasImage: true, imageBase64: b64, imageMimeType: mime });
}

function downscaleDataUrl(dataUrl, maxSide) {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      let w = img.width, h = img.height;
      if (w <= maxSide && h <= maxSide) return resolve(dataUrl);
      const s = Math.min(maxSide / w, maxSide / h);
      w = Math.round(w * s); h = Math.round(h * s);
      const c = document.createElement('canvas');
      c.width = w; c.height = h;
      const ctx = c.getContext('2d');
      ctx.drawImage(img, 0, 0, w, h);
      // prefer jpeg for photos to shrink, png for transparency not needed
      resolve(c.toDataURL('image/jpeg', 0.82));
    };
    img.onerror = reject;
    img.src = dataUrl;
  });
}

// --- Process Clipboard ---
async function processClipboard(data) {
  const previewText = document.getElementById('previewText');
  const contentTypeBadge = document.getElementById('contentTypeBadge');
  const actionList = document.getElementById('actionList');
  const askAiContainer = document.getElementById('askAiContainer');

  // Keep global clipboardData in sync (important after file picker)
  clipboardData = data;

  // Preview text
  if (data.hasImage) {
    previewText.textContent = '\u{1F5BC}\uFE0F Gambar dari clipboard';
    setImagePreview(data.imageBase64 || null, data.imageMimeType || 'image/png');
  } else {
    setImagePreview(null, null);
    if (data.text) {
      const preview = data.text.substring(0, 60).replace(/\n/g, ' ');
      previewText.textContent = preview + (data.text.length > 60 ? '...' : '');
    } else {
      previewText.textContent = 'Teks kosong — pilih gambar atau ketik prompt';
    }
  }

  try {
    // Detect content type
    const result = await detectContent(data.text || '', !!data.hasImage);
    detectedType = result.content_type;

    // Show content type badge
    const typeIcons = { text: '\u{1F4DD}', code: '\u{1F4BB}', image: '\u{1F5BC}\uFE0F' };
    const typeLabels = { text: 'Teks', code: 'Kode', image: 'Gambar' };
    document.getElementById('contentTypeIcon').textContent = typeIcons[detectedType] || '\u{1F4DD}';
    document.getElementById('contentTypeLabel').textContent = typeLabels[detectedType] || 'Teks';
    contentTypeBadge.style.display = 'flex';

    // Render actions
    renderActions(result.available_actions);

    // Show Ask AI input
    askAiContainer.style.display = 'block';
  } catch (err) {
    console.error('Detection failed:', err);
    showPopupError('Backend tidak tersedia. Pastikan aplikasi berjalan.');
    // Fallback: show default actions
    renderActions([
      { id: 'translate', name: 'Terjemahkan', icon: '\u{1F310}', description: 'Terjemahkan teks' },
      { id: 'explain', name: 'Jelaskan', icon: '\u{1F4D6}', description: 'Jelaskan dengan sederhana' },
      { id: 'summarize', name: 'Ringkas', icon: '\u{1F4DD}', description: 'Buat ringkasan' },
      { id: 'fix_writing', name: 'Perbaiki Tulisan', icon: '\u270D\uFE0F', description: 'Perbaiki grammar' },
    ]);
    askAiContainer.style.display = 'block';
  }
}

// --- Render Actions ---
function renderActions(actions) {
  const actionList = document.getElementById('actionList');
  actionList.innerHTML = '';
  currentActions = actions;

  actions.forEach((action, index) => {
    const item = document.createElement('div');
    item.className = 'action-item animate-slide-up';
    item.style.animationDelay = `${index * 0.04}s`;

    const shortcutNum = index + 1;
    const shortcutDisplay = shortcutNum <= 9 ? `<span class="kbd">${shortcutNum}</span>` : '';

    item.innerHTML = `
      <div class="action-icon">${action.icon}</div>
      <div class="action-info">
        <div class="action-name">${action.name}</div>
        <div class="action-desc">${action.description}</div>
      </div>
      <div class="action-shortcut">
        ${shortcutDisplay}
        <span class="action-arrow">\u2192</span>
      </div>
    `;

    item.addEventListener('click', () => onActionClick(action));
    actionList.appendChild(item);
  });
}

// --- Action Click ---
// Generic: if the prompt template contains {target_lang} (translate-style), show language selector.
function needsTargetLang(action) {
  // backend now sends has_target_lang; fallback check name/id
  if (typeof action.has_target_lang === 'boolean') return action.has_target_lang;
  if (action.id === 'translate') return true;
  // safety: any action whose description hints translation
  return false;
}

function onActionClick(action) {
  if (needsTargetLang(action)) {
    showLanguageSelector(action);
    return;
  }
  executeSelectedAction(action.id);
}

// --- Language Selector ---
let _pendingLangActionId = null;
function showLanguageSelector(action) {
  _pendingLangActionId = (action && action.id) || 'translate';
  const langOverlay = document.getElementById('langOverlay');
  const langList = document.getElementById('langList');

  langList.innerHTML = '';
  LANGUAGES.forEach((lang) => {
    const item = document.createElement('div');
    item.className = 'lang-item';
    item.innerHTML = `
      <span class="lang-flag">${lang.flag}</span>
      <span>${lang.name}</span>
    `;
    item.addEventListener('click', () => {
      langOverlay.classList.remove('active');
      const targetId = _pendingLangActionId || 'translate';
      _pendingLangActionId = null;
      executeSelectedAction(targetId, lang.code);
    });
    langList.appendChild(item);
  });

  langOverlay.classList.add('active');
}

// --- Execute Action ---
function executeSelectedAction(actionId, targetLang = null) {
  const actionData = {
    action_id: actionId,
    content: clipboardData?.text || '',
    image_base64: clipboardData?.imageBase64 || null,
    image_mime_type: clipboardData?.imageMimeType || null,
    target_lang: targetLang,
    user_prompt: null,
  };

  window.rightClickAI.executeAction(actionData);
}

// --- Ask AI ---
function sendAskAI() {
  const input = document.getElementById('askAiInput');
  const prompt = input.value.trim();
  if (!prompt) return;

  const actionData = {
    action_id: 'ask_ai',
    content: clipboardData?.text || '',
    image_base64: clipboardData?.imageBase64 || null,
    image_mime_type: clipboardData?.imageMimeType || null,
    target_lang: null,
    user_prompt: prompt,
  };

  window.rightClickAI.executeAction(actionData);
}

function showPopupError(message) {
  const actionList = document.getElementById('actionList');
  actionList.innerHTML = `
    <div style="text-align:center;padding:var(--space-xl);color:var(--text-tertiary)">
      <div style="font-size:2rem;margin-bottom:var(--space-sm)">\u26A0\uFE0F</div>
      <div>${message}</div>
      <button class="btn btn-ghost" style="margin-top:var(--space-md)"
              onclick="window.rightClickAI.openSettings()">\u2699\uFE0F Buka Settings</button>
    </div>`;
}
