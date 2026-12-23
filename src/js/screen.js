/**
 * Shortcut AI — Kapsul Layar
 * Shows what the assistant sees on screen before anything is sent.
 */

let screenView = null;
let screenActions = [];
let imageEnabled = false;

const SOURCE_LABELS = {
  uia: 'Teks aplikasi',
  ocr: 'Teks gambar (OCR)',
  none: 'Teks tidak tersedia',
};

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
  { code: 'vi', name: 'Tiếng Việt', flag: '🇻🇳' },
  { code: 'ms', name: 'Melayu', flag: '🇲🇾' },
];

let pendingLangAction = null;

document.addEventListener('DOMContentLoaded', async () => {
  // Listeners first: the capture may finish before initAPI resolves.
  window.shortcutAI.onScreenLoading((data) => showLoading(data));
  window.shortcutAI.onScreenContext((data) => showContext(data));
  window.shortcutAI.onScreenError((data) => showError(data.message));
  window.shortcutAI.onScreenDenied((data) => showDenied(data));

  try {
    await initAPI();
  } catch (_) {
    /* initAPI only reads the stream setting */
  }

  bindControls();

  // Fallback when the event fired before this listener existed.
  try {
    const pending = await window.shortcutAI.getScreenContext?.();
    if (pending) showContext(pending);
  } catch (_) {
    /* nothing pending */
  }

  // A denied/error capture may also have finished before the listeners were
  // attached (the capsule is created lazily on first use).
  if (!screenView) {
    try {
      const notice = await window.shortcutAI.getScreenNotice?.();
      if (notice?.kind === 'denied') showDenied(notice);
      else if (notice?.kind === 'error') showError(notice.message);
    } catch (_) {
      /* nothing to show */
    }
  }

  try {
    screenActions = (await window.shortcutAI.getScreenActions?.()) || [];
    if (screenView) renderActions();
  } catch (error) {
    console.warn('Could not load screen actions:', error);
  }
});

function bindControls() {
  document.getElementById('screenClose').addEventListener('click', close);
  document.getElementById('screenRetry').addEventListener('click', retry);
  document.getElementById('screenDeniedSettings').addEventListener('click', () => {
    window.shortcutAI.openSettings('screen');
    close();
  });
  document.getElementById('screenDenyApp').addEventListener('click', denyApp);
  document.getElementById('screenAskSend').addEventListener('click', sendAsk);
  document.getElementById('screenCopyText').addEventListener('click', copyScreenText);
  document.getElementById('langBack')?.addEventListener('click', closeLanguageSelector);

  document.getElementById('screenAskInput').addEventListener('keydown', (event) => {
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault();
      sendAsk();
    }
  });

  document.getElementById('chipImage').addEventListener('change', (event) => {
    imageEnabled = event.target.checked;
  });

  document.addEventListener('keydown', (event) => {
    const input = document.getElementById('screenAskInput');
    if (document.activeElement === input) {
      if (event.key === 'Escape') input.blur();
      return;
    }
    if (event.key === 'Escape') {
      if (document.getElementById('langOverlay')?.classList.contains('active')) {
        closeLanguageSelector();
        return;
      }
      close();
      return;
    }
    if (event.key >= '1' && event.key <= '9') {
      const index = parseInt(event.key, 10) - 1;
      const action = screenActions[index];
      if (action) {
        event.preventDefault();
        dispatch(action);
      }
      return;
    }
    if (event.key === '/' && !event.ctrlKey && !event.metaKey) {
      event.preventDefault();
      input.focus();
    }
  });
}

function setHeader(data) {
  document.getElementById('screenApp').textContent = data.app_name || data.app || 'Layar';
  document.getElementById('screenTitle').textContent = data.title || '';
}

function showLoading(data) {
  setHeader(data || {});
  document.getElementById('screenDot').classList.add('reading');
  document.getElementById('screenLoading').style.display = 'block';
  document.getElementById('screenContent').style.display = 'none';
  document.getElementById('screenError').style.display = 'none';
  document.getElementById('screenDenied').style.display = 'none';
  document.getElementById('screenDenyApp').style.display = 'none';
}

function showContext(view) {
  screenView = view;
  imageEnabled = false;
  closeLanguageSelector();

  setHeader(view);
  document.getElementById('screenDot').classList.remove('reading');
  document.getElementById('screenLoading').style.display = 'none';
  document.getElementById('screenError').style.display = 'none';
  document.getElementById('screenDenied').style.display = 'none';
  document.getElementById('screenContent').style.display = 'flex';
  document.getElementById('screenDenyApp').style.display = 'inline-block';

  document.getElementById('screenSource').textContent =
    SOURCE_LABELS[view.text_source] || view.text_source || 'Teks';
  document.getElementById('screenChars').textContent = `${view.text_chars.toLocaleString('id-ID')} karakter`;

  const redactions = document.getElementById('screenRedactions');
  if (view.redactions > 0) {
    redactions.textContent = `${view.redactions} data sensitif disamarkan`;
    redactions.style.color = 'var(--accent)';
  } else {
    redactions.textContent = '';
  }

  const thumb = document.getElementById('screenThumb');
  if (view.thumb_base64) {
    thumb.src = `data:image/jpeg;base64,${view.thumb_base64}`;
    thumb.style.display = 'block';
  } else {
    thumb.removeAttribute('src');
    thumb.style.display = 'none';
  }

  const chip = document.getElementById('chipImage');
  chip.checked = false;
  chip.disabled = !view.has_image;
  chip.parentElement.title = view.has_image
    ? 'Kirim gambar layar ke model untuk aksi ini'
    : 'Gambar layar tidak tersedia untuk jendela ini';

  const copyBtn = document.getElementById('screenCopyText');
  copyBtn.textContent = 'Salin teks';
  copyBtn.disabled = view.text_chars === 0;

  const preview = document.getElementById('screenPreview');
  const text = (view.text_preview || '').trim();
  preview.textContent = text || 'Tidak ada teks yang bisa dibaca. Coba aksi berbasis gambar.';
  if (!text) preview.classList.add('empty');
  else preview.classList.remove('empty');

  renderActions();
}

function showError(message) {
  document.getElementById('screenDot').classList.remove('reading');
  document.getElementById('screenLoading').style.display = 'none';
  document.getElementById('screenContent').style.display = 'none';
  document.getElementById('screenDenied').style.display = 'none';
  document.getElementById('screenError').style.display = 'flex';
  document.getElementById('screenErrorText').textContent = message || 'Gagal membaca layar.';
  document.getElementById('screenDenyApp').style.display = 'none';
}

function showDenied(data) {
  document.getElementById('screenDot').classList.remove('reading');
  document.getElementById('screenLoading').style.display = 'none';
  document.getElementById('screenContent').style.display = 'none';
  document.getElementById('screenError').style.display = 'none';
  document.getElementById('screenDenied').style.display = 'flex';
  document.getElementById('screenDeniedText').textContent =
    `${data.app_name || data.app || 'Aplikasi ini'} dikecualikan dari pembacaan layar.`;
  document.getElementById('screenDenyApp').style.display = 'none';
}

function renderActions() {
  const list = document.getElementById('screenActionList');
  list.innerHTML = '';
  const hasImage = !!screenView?.has_image;

  screenActions.forEach((action, index) => {
    const item = document.createElement('div');
    item.className = 'action-item';
    const disabled = action.needs_vision && !hasImage;
    if (disabled) {
      item.classList.add('disabled');
      item.title = 'Aksi ini membutuhkan gambar layar';
    }
    item.style.animationDelay = `${index * 0.03}s`;

    const icon = document.createElement('div');
    icon.className = 'action-icon';
    icon.textContent = action.icon || '⚡';

    const info = document.createElement('div');
    info.className = 'action-info';
    const name = document.createElement('div');
    name.className = 'action-name';
    name.textContent = action.name || action.id;
    const desc = document.createElement('div');
    desc.className = 'action-desc';
    desc.textContent = action.needs_vision
      ? `${action.description} · Perlu gambar`
      : action.description || '';
    info.appendChild(name);
    info.appendChild(desc);

    const shortcut = document.createElement('div');
    shortcut.className = 'action-shortcut';
    if (index < 9) {
      const kbd = document.createElement('span');
      kbd.className = 'kbd';
      kbd.textContent = String(index + 1);
      shortcut.appendChild(kbd);
    }
    const arrow = document.createElement('span');
    arrow.className = 'action-arrow';
    arrow.textContent = '→';
    shortcut.appendChild(arrow);

    item.appendChild(icon);
    item.appendChild(info);
    item.appendChild(shortcut);
    if (!disabled) {
      item.tabIndex = 0;
      item.setAttribute('role', 'button');
      item.addEventListener('click', () => dispatch(action));
      item.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          dispatch(action);
        }
      });
    }
    list.appendChild(item);
  });
}

function closeLanguageSelector() {
  pendingLangAction = null;
  document.getElementById('langOverlay')?.classList.remove('active');
}

function showLanguageSelector(action, userPrompt = null) {
  const overlay = document.getElementById('langOverlay');
  const list = document.getElementById('langList');
  if (!overlay || !list) {
    // No overlay available: fall back to the default target language.
    dispatch(action, userPrompt, null, true);
    return;
  }
  pendingLangAction = { action, userPrompt };
  list.replaceChildren(...LANGUAGES.map(lang => {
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
      overlay.classList.remove('active');
      const pending = pendingLangAction;
      pendingLangAction = null;
      if (pending) dispatch(pending.action, pending.userPrompt, lang.code, true);
    };
    item.addEventListener('click', choose);
    item.addEventListener('keydown', (event) => {
      if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault();
        choose();
      }
    });
    return item;
  }));
  overlay.classList.add('active');
  list.querySelector('.lang-item')?.focus();
}

async function dispatch(action, userPrompt = null, targetLang = null, skipLangSelector = false) {
  if (!screenView) return;
  if (action.needs_vision && !screenView.has_image) {
    showError('Aksi ini membutuhkan gambar layar, tetapi gambar tidak tersedia.');
    return;
  }
  if (action.has_target_lang && !skipLangSelector) {
    showLanguageSelector(action, userPrompt);
    return;
  }

  const includeImage = !!action.needs_vision || imageEnabled;
  try {
    await window.shortcutAI.executeScreenAction({
      sessionId: screenView.session_id,
      actionId: action.id,
      userPrompt,
      targetLang,
      includeImage,
    });
  } catch (error) {
    showError(error?.message || String(error));
  }
}

function sendAsk() {
  const input = document.getElementById('screenAskInput');
  const prompt = input.value.trim();
  if (!prompt) return;
  input.value = '';
  const ask = screenActions.find((action) => action.id === 'screen_ask') || {
    id: 'screen_ask',
    needs_vision: false,
  };
  dispatch(ask, prompt);
}

async function denyApp() {
  if (!screenView) return;
  try {
    await window.shortcutAI.denyScreenApp(screenView.app);
  } catch (error) {
    showError(error?.message || String(error));
  }
}

async function copyScreenText() {
  const btn = document.getElementById('screenCopyText');
  const previous = btn.textContent;
  btn.disabled = true;
  try {
    await window.shortcutAI.copyScreenText();
    btn.textContent = 'Tersalin!';
    setTimeout(() => {
      btn.textContent = previous;
      btn.disabled = !screenView || screenView.text_chars === 0;
    }, 1500);
  } catch (error) {
    btn.disabled = false;
    showError(error?.message || String(error));
  }
}

function close() {
  window.shortcutAI.closeScreen();
}

function retry() {
  window.shortcutAI.retryScreen();
}
