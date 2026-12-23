/**
 * Shortcut AI — Popup Logic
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
  window.shortcutAI.onClipboardData(async (data) => {
    // New selection: drop any prompt/language state from the previous show.
    const input = document.getElementById('askAiInput');
    if (input) input.value = '';
    document.getElementById('langOverlay')?.classList.remove('active');
    clipboardData = data;
    syncOnboarding();
    await processClipboard(data);
  });

  await initAPI();

  // Fallback for the very first show: the event may fire before this listener
  // exists because the window is pre-created at startup.
  try {
    const pending = await window.shortcutAI.getClipboardPayload?.();
    if (pending) {
      clipboardData = pending;
      await processClipboard(pending);
    }
  } catch (e) {
    console.warn('Failed to load pending clipboard payload:', e);
  }

  // Auto-paste checkbox
  const autoPasteCheckbox = document.getElementById('autoPasteCheck');
  try {
    autoPasteCheckbox.checked = await window.shortcutAI.getAutoPaste();
  } catch (e) {
    autoPasteCheckbox.checked = false;
  }

  autoPasteCheckbox.addEventListener('change', () => {
    updateSettings({ auto_paste: autoPasteCheckbox.checked }).catch(console.warn);
  });

  // First-run setup card
  document.getElementById('setupOpen').addEventListener('click', () => {
    window.shortcutAI.openSettings('providers');
  });
  document.getElementById('setupLater').addEventListener('click', async () => {
    try {
      await updateSettings({ onboarded: true });
    } catch (_) {
      /* still hide it for this session */
    }
    hideSetup();
  });
  syncOnboarding();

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
    if (e.key === 'Escape' && document.getElementById('langOverlay')?.classList.contains('active')) {
      document.getElementById('langOverlay').classList.remove('active');
      _pendingLangActionId = null;
      return;
    }

    // Don't intercept when typing in the Ask AI input
    if (document.activeElement === document.getElementById('askAiInput')) {
      if (e.key === 'Escape') {
        document.getElementById('askAiInput').blur();
      }
      return;
    }

    // While the first-run setup card replaces the action list, only Esc works.
    if (document.getElementById('setupCard').style.display === 'flex') {
      if (e.key === 'Escape') window.shortcutAI.closeWindow();
      return;
    }

    if (e.key === 'Escape') {
      window.shortcutAI.closeWindow();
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
  meta.textContent = `${mimeType} · ~${approxKB} KB `;
  const remove = document.createElement('span');
  remove.className = 'remove-image';
  remove.textContent = '✕ hapus';
  remove.addEventListener('click', clearPickedImage);
  meta.appendChild(remove);
  wrap.classList.add('has-image');
  if (clearBtn) clearBtn.style.display = '';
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
      previewText.textContent = 'Belum ada teks. Pilih gambar atau ketik pertanyaan.';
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
    askAiContainer.style.display = 'flex';
  } catch (err) {
    console.error('Detection failed:', err);
    showPopupError('Layanan AI belum siap. Coba buka ulang aplikasi.');
    // Fallback: show default actions
    renderActions([
      { id: 'translate', name: 'Terjemahkan', icon: '\u{1F310}', description: 'Terjemahkan teks' },
      { id: 'explain', name: 'Jelaskan', icon: '\u{1F4D6}', description: 'Jelaskan dengan sederhana' },
      { id: 'summarize', name: 'Ringkas', icon: '\u{1F4DD}', description: 'Buat ringkasan' },
      { id: 'fix_writing', name: 'Perbaiki Tulisan', icon: '\u270D\uFE0F', description: 'Perbaiki grammar' },
    ]);
    askAiContainer.style.display = 'flex';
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

    const icon = document.createElement('div');
    icon.className = 'action-icon';
    icon.textContent = action.icon || '⚡';

    const info = document.createElement('div');
    info.className = 'action-info';
    const name = document.createElement('div');
    name.className = 'action-name';
    name.textContent = action.name || action.id || '';
    const desc = document.createElement('div');
    desc.className = 'action-desc';
    desc.textContent = action.description || '';
    info.appendChild(name);
    info.appendChild(desc);

    const shortcut = document.createElement('div');
    shortcut.className = 'action-shortcut';
    const shortcutNum = index + 1;
    if (shortcutNum <= 9) {
      const kbd = document.createElement('span');
      kbd.className = 'kbd';
      kbd.textContent = String(shortcutNum);
      shortcut.appendChild(kbd);
    }
    const arrow = document.createElement('span');
    arrow.className = 'action-arrow';
    arrow.textContent = '→';
    shortcut.appendChild(arrow);

    item.appendChild(icon);
    item.appendChild(info);
    item.appendChild(shortcut);
    item.tabIndex = 0;
    item.setAttribute('role', 'button');
    item.addEventListener('click', () => onActionClick(action));
    item.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        onActionClick(action);
      }
    });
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
    item.tabIndex = 0;
    item.setAttribute('role', 'button');
    const flag = document.createElement('span');
    flag.className = 'lang-flag';
    flag.textContent = lang.flag;
    const name = document.createElement('span');
    name.textContent = lang.name;
    item.append(flag, name);
    const choose = () => {
      langOverlay.classList.remove('active');
      const targetId = _pendingLangActionId || 'translate';
      _pendingLangActionId = null;
      executeSelectedAction(targetId, lang.code);
    };
    item.addEventListener('click', choose);
    item.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        choose();
      }
    });
    langList.appendChild(item);
  });

  langOverlay.classList.add('active');
  langList.querySelector('.lang-item')?.focus();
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

  window.shortcutAI.executeAction(actionData);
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

  window.shortcutAI.executeAction(actionData);
}

function showSetup() {
  document.getElementById('setupCard').style.display = 'flex';
  document.getElementById('actionList').style.display = 'none';
  document.getElementById('askAiContainer').style.display = 'none';
}

function hideSetup() {
  document.getElementById('setupCard').style.display = 'none';
  document.getElementById('actionList').style.display = '';
  document.getElementById('askAiContainer').style.display = '';
}

async function syncOnboarding() {
  try {
    const settings = await getSettings();
    if (settings.onboarded === false) showSetup();
    else hideSetup();
  } catch (_) {
    /* keep the current state when settings are unavailable */
  }
}

function showPopupError(message) {
  hideSetup();
  const actionList = document.getElementById('actionList');
  actionList.innerHTML = '';
  const wrap = document.createElement('div');
  wrap.className = 'result-error';
  const icon = document.createElement('div');
  icon.className = 'result-error-icon';
  icon.textContent = '⚠️';
  const text = document.createElement('div');
  text.className = 'result-error-detail';
  text.textContent = message;
  const button = document.createElement('button');
  button.className = 'btn btn-ghost';
  button.textContent = 'Buka Pengaturan';
  button.addEventListener('click', () => window.shortcutAI.openSettings('providers'));
  wrap.appendChild(icon);
  wrap.appendChild(text);
  wrap.appendChild(button);
  actionList.appendChild(wrap);
}
