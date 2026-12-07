/**
 * Shortcut AI — Settings Logic
 * Manages settings UI, provider configuration, custom prompts, and history.
 */

let currentSettings = {};

const PROVIDER_LABELS = {
  ollama: 'Ollama',
  openai: 'OpenAI',
  gemini: 'Google Gemini',
  anthropic: 'Anthropic',
  openrouter: 'OpenRouter',
  opencode: 'OpenCode Go',
};

const ACTION_META = {
  translate: { icon: '\u{1F310}', name: 'Terjemahkan' },
  explain: { icon: '\u{1F4D6}', name: 'Jelaskan' },
  summarize: { icon: '\u{1F4DD}', name: 'Ringkas' },
  fix_writing: { icon: '\u270D\uFE0F', name: 'Perbaiki Tulisan' },
  explain_code: { icon: '\u{1F41B}', name: 'Jelaskan Kode' },
  review_code: { icon: '\u{1F50D}', name: 'Review Kode' },
  describe_image: { icon: '\u{1F5BC}\uFE0F', name: 'Jelaskan Gambar' },
  ocr: { icon: '\u{1F4C4}', name: 'Ekstrak Teks' },
  ask_ai: { icon: '\u{1F4AC}', name: 'Tanya AI' },
  screen_explain: { icon: '\u{1F5A5}\uFE0F', name: 'Jelaskan Layar' },
  screen_summarize: { icon: '\u{1F4DD}', name: 'Ringkas Layar' },
  screen_troubleshoot: { icon: '\u{1F6E0}\uFE0F', name: 'Cari Masalah' },
  screen_next: { icon: '\u27A1\uFE0F', name: 'Saran Tindakan' },
  screen_reply: { icon: '\u{1F4AC}', name: 'Buat Balasan' },
  screen_translate: { icon: '\u{1F310}', name: 'Terjemahkan Layar' },
  screen_ui_review: { icon: '\u{1F3A8}', name: 'Review Tampilan' },
  screen_ask: { icon: '\u2753', name: 'Tanya Layar' },
  follow_up: { icon: '\u{1F4AC}', name: 'Tindak Lanjut' },
};

// --- Init ---
document.addEventListener('DOMContentLoaded', async () => {
  try {
    await initAPI();
  } catch (e) {
    console.error('API init failed:', e);
  }

  window.rightClickAI.onSettingsSection?.((section) => {
    if (section) switchSection(section);
  });

  // Window controls
  document.getElementById('closeBtn').addEventListener('click', () => {
    window.rightClickAI.closeWindow();
  });
  document.getElementById('minimizeBtn').addEventListener('click', () => {
    window.rightClickAI.minimizeWindow();
  });

  document.getElementById('openDataDir')?.addEventListener('click', async () => {
    const opened = await window.rightClickAI.openDataDir();
    if (!opened) showToast('Gagal membuka folder data', 'error');
  });

  document.getElementById('openRepo')?.addEventListener('click', () => {
    window.rightClickAI.openExternal('https://github.com/gnwancode/shortcut-ai');
  });

  document.getElementById('openLicense')?.addEventListener('click', () => {
    window.rightClickAI.openExternal('https://github.com/gnwancode/shortcut-ai/blob/main/LICENSE');
  });

  const updateBtn = document.getElementById('checkUpdates');
  const updateStatus = document.getElementById('updateStatus');
  window.rightClickAI.onUpdateProgress?.((progress) => {
    if (!updateStatus) return;
    const downloaded = (progress.downloaded / 1048576).toFixed(1);
    const total = progress.total
      ? ` / ${(progress.total / 1048576).toFixed(1)} MB`
      : '';
    updateStatus.textContent = `Mengunduh ${downloaded}${total}…`;
  });
  updateBtn?.addEventListener('click', async () => {
    updateBtn.disabled = true;
    if (updateStatus) updateStatus.textContent = 'Memeriksa pembaruan…';
    try {
      const message = await window.rightClickAI.checkAndInstallUpdate();
      if (updateStatus) updateStatus.textContent = message;
      if (message.includes('terbaru')) updateBtn.disabled = false;
    } catch (error) {
      if (updateStatus) updateStatus.textContent = error?.message || String(error);
      updateBtn.disabled = false;
    }
  });

  // Sidebar navigation
  document.querySelectorAll('.sidebar-item').forEach(item => {
    item.tabIndex = 0;
    item.setAttribute('role', 'button');
    item.addEventListener('click', () => {
      const section = item.dataset.section;
      switchSection(section);
      if (section === 'history') {
        loadHistory();
      }
    });
    item.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        item.click();
      }
    });
  });

  // Load settings with retry (backend might not be ready yet)
  await loadSettingsWithRetry(5);

  try {
    const requestedSection = await window.rightClickAI.getSettingsSection?.();
    if (requestedSection) switchSection(requestedSection);
  } catch (_) {
    /* default to Umum */
  }
  
  bindPromptModalOnce();
  try {
    await loadPrompts();
  } catch (e) {
    console.error('Failed to load prompts:', e);
  }
  
  try {
    checkProviderStatus();
  } catch (e) {
    console.error('Failed to check providers:', e);
  }

  // General settings change handlers
  document.getElementById('languageSelect').addEventListener('change', async (e) => {
    await updateSettings({ language: e.target.value });
    showToast('Bahasa tujuan diperbarui');
  });

  document.getElementById('streamToggle').addEventListener('change', async (e) => {
    await updateSettings({ stream_responses: e.target.checked });
    showToast('Tampilan bertahap ' + (e.target.checked ? 'diaktifkan' : 'dinonaktifkan'));
  });

  document.getElementById('autoPasteToggle')?.addEventListener('change', async (e) => {
    await updateSettings({ auto_paste: e.target.checked });
    showToast('Tempel otomatis ' + (e.target.checked ? 'diaktifkan' : 'dinonaktifkan'));
  });

  document.getElementById('screenEnabled')?.addEventListener('change', async (e) => {
    try {
      await updateSettings({ screen_enabled: e.target.checked });
      showToast('Kapsul Layar ' + (e.target.checked ? 'diaktifkan' : 'dinonaktifkan'));
    } catch (err) {
      showToast(err.message || 'Gagal menyimpan', 'error');
      await loadSettings();
    }
  });

  document.getElementById('storeScreenThumb')?.addEventListener('change', async (e) => {
    await updateSettings({ store_screen_thumb: e.target.checked });
    showToast('Pratinjau layar ' + (e.target.checked ? 'disimpan 24 jam' : 'tidak disimpan'));
  });

  document.getElementById('redactSensitive')?.addEventListener('change', async (e) => {
    await updateSettings({ redact_sensitive: e.target.checked });
    showToast('Penyamaran data sensitif ' + (e.target.checked ? 'aktif' : 'nonaktif'));
  });

  document.getElementById('screenDenylist')?.addEventListener('blur', async (e) => {
    const list = e.target.value
      .split('\n')
      .map((line) => line.trim())
      .filter(Boolean);
    await updateSettings({ screen_denylist: list });
    showToast('Daftar aplikasi yang tidak dibaca disimpan');
  });

  document.getElementById('historyRetention')?.addEventListener('change', async (e) => {
    const days = parseInt(e.target.value, 10) || 0;
    await updateSettings({ history_retention_days: days });
    showToast(days === 0 ? 'Riwayat disimpan selamanya' : `Riwayat disimpan ${days} hari`);
  });

  document.getElementById('clearHistoryOnExit')?.addEventListener('change', async (e) => {
    await updateSettings({ clear_history_on_exit: e.target.checked });
    showToast('Hapus riwayat saat keluar ' + (e.target.checked ? 'aktif' : 'nonaktif'));
  });

  document.getElementById('clearThumbsBtn')?.addEventListener('click', async () => {
    if (!confirm('Hapus semua pratinjau layar? Teks riwayat tetap tersimpan.')) return;
    try {
      const count = await window.rightClickAI.clearScreenThumbs();
      showToast(`${count} pratinjau layar dihapus`);
      if (document.getElementById('section-history').classList.contains('active')) {
        loadHistory(true);
      }
    } catch (err) {
      showToast(err.message || 'Gagal menghapus pratinjau', 'error');
    }
  });

  // Hotkey inputs
  setupHotkeyInput('hotkeyInput', 'hotkey', 'CommandOrControl+Shift+Q');
  setupHotkeyInput('screenHotkeyInput', 'screen_hotkey', 'CommandOrControl+Shift+S');
});

async function loadSettingsWithRetry(maxRetries) {
  for (let i = 0; i < maxRetries; i++) {
    try {
      await loadSettings();
      return;
    } catch (e) {
      console.warn(`Settings load attempt ${i + 1}/${maxRetries} failed:`, e.message);
      if (i < maxRetries - 1) {
        await new Promise(r => setTimeout(r, 1500));
      }
    }
  }
  console.error('All settings load attempts failed');
  showToast('Aplikasi belum siap. Coba lagi.', 'error');
}

// --- Section Navigation ---
function switchSection(sectionId) {
  // Update sidebar
  document.querySelectorAll('.sidebar-item').forEach(item => {
    item.classList.toggle('active', item.dataset.section === sectionId);
  });

  // Update content
  document.querySelectorAll('.settings-section').forEach(section => {
    section.classList.toggle('active', section.id === `section-${sectionId}`);
  });

  // Refresh provider health when the panel opens; cached statuses go stale
  // (for example after a key is added or the network comes back).
  if (sectionId === 'providers') checkProviderStatus(true);
}

// --- Load Settings ---
async function loadSettings() {
  try {
    currentSettings = await getSettings();

    // General
    document.getElementById('languageSelect').value = currentSettings.language || 'id';
    document.getElementById('streamToggle').checked = currentSettings.stream_responses !== false;
    const autoPasteToggle = document.getElementById('autoPasteToggle');
    if (autoPasteToggle) autoPasteToggle.checked = !!currentSettings.auto_paste;
    document.getElementById('hotkeyInput').value = currentSettings.hotkey || 'CommandOrControl+Shift+Q';
    const aboutHotkey = document.getElementById('aboutHotkey');
    if (aboutHotkey) aboutHotkey.textContent = currentSettings.hotkey || 'CommandOrControl+Shift+Q';
    const aboutScreenHotkey = document.getElementById('aboutScreenHotkey');
    if (aboutScreenHotkey) {
      aboutScreenHotkey.textContent = currentSettings.screen_hotkey || 'CommandOrControl+Shift+S';
    }

    const screenEnabled = document.getElementById('screenEnabled');
    if (screenEnabled) screenEnabled.checked = currentSettings.screen_enabled !== false;
    const screenHotkey = document.getElementById('screenHotkeyInput');
    if (screenHotkey) {
      screenHotkey.value = currentSettings.screen_hotkey || 'CommandOrControl+Shift+S';
    }
    const storeThumb = document.getElementById('storeScreenThumb');
    if (storeThumb) storeThumb.checked = currentSettings.store_screen_thumb !== false;
    const redact = document.getElementById('redactSensitive');
    if (redact) redact.checked = currentSettings.redact_sensitive !== false;
    const denylist = document.getElementById('screenDenylist');
    if (denylist) denylist.value = (currentSettings.screen_denylist || []).join('\n');

    const retention = document.getElementById('historyRetention');
    if (retention) retention.value = String(currentSettings.history_retention_days ?? 0);
    const clearOnExit = document.getElementById('clearHistoryOnExit');
    if (clearOnExit) clearOnExit.checked = !!currentSettings.clear_history_on_exit;

    // Provider-specific configs
    if (currentSettings.ollama) {
      if (currentSettings.ollama.base_url) {
        document.getElementById('ollama-url').value = currentSettings.ollama.base_url;
      }
      if (currentSettings.ollama.default_model) {
        const sel = document.getElementById('ollama-model');
        if (![...sel.options].some(o => o.value === currentSettings.ollama.default_model)) {
          const opt = document.createElement('option');
          opt.value = currentSettings.ollama.default_model;
          opt.textContent = currentSettings.ollama.default_model;
          sel.appendChild(opt);
        }
        sel.value = currentSettings.ollama.default_model;
      }
    }

    if (currentSettings.openai) {
      if (currentSettings.openai.api_key) {
        document.getElementById('openai-key').value = currentSettings.openai.api_key;
      }
      if (currentSettings.openai.default_model) {
        document.getElementById('openai-model').value = currentSettings.openai.default_model;
      }
    }

    if (currentSettings.gemini) {
      if (currentSettings.gemini.api_key) {
        document.getElementById('gemini-key').value = currentSettings.gemini.api_key;
      }
      if (currentSettings.gemini.default_model) {
        document.getElementById('gemini-model').value = currentSettings.gemini.default_model;
      }
    }

    if (currentSettings.anthropic) {
      if (currentSettings.anthropic.api_key) {
        document.getElementById('anthropic-key').value = currentSettings.anthropic.api_key;
      }
      if (currentSettings.anthropic.default_model) {
        document.getElementById('anthropic-model').value = currentSettings.anthropic.default_model;
      }
    }

    if (currentSettings.openrouter) {
      if (currentSettings.openrouter.api_key) {
        document.getElementById('openrouter-key').value = currentSettings.openrouter.api_key;
      }
      if (currentSettings.openrouter.default_model) {
        document.getElementById('openrouter-model').value = currentSettings.openrouter.default_model;
      }
    }

    if (currentSettings.opencode) {
      if (currentSettings.opencode.api_key) {
        document.getElementById('opencode-key').value = currentSettings.opencode.api_key;
      }
      if (currentSettings.opencode.default_model) {
        document.getElementById('opencode-model').value = currentSettings.opencode.default_model;
      }
    }

    // Highlight active provider
    updateActiveProviderUI(currentSettings.active_provider || 'ollama');
  } catch (err) {
    console.error('Failed to load settings:', err);
    showToast('Gagal memuat pengaturan', 'error');
  }
}

// --- Active Provider UI ---
function updateActiveProviderUI(providerName) {
  document.querySelectorAll('.provider-card').forEach(card => {
    card.classList.remove('active-provider');
  });
  const card = document.getElementById(`card-${providerName}`);
  if (card) {
    card.classList.add('active-provider');
  }
}

// --- Set Active Provider ---
async function setActiveProvider(providerName) {
  try {
    await updateSettings({ active_provider: providerName });
    updateActiveProviderUI(providerName);
    showToast(`Provider aktif: ${providerName}`);
  } catch (err) {
    showToast('Gagal mengubah provider', 'error');
  }
}

// --- Save & Use Provider ---
async function saveAndUseProvider(providerName) {
  try {
    const updates = {};

    if (providerName === 'ollama') {
      const url = document.getElementById('ollama-url').value.trim() || 'http://localhost:11434';
      const model = document.getElementById('ollama-model').value || 'llama3.2';
      updates.ollama = { base_url: url, default_model: model, enabled: true };
    } else if (providerName === 'openai') {
      const key = document.getElementById('openai-key').value.trim();
      const model = document.getElementById('openai-model').value;
      if (!key) {
        showToast('Masukkan kunci API yang valid', 'error');
        return;
      }
      if (isKeyMasked(key, currentSettings.openai?.api_key)) {
        updates.openai = { default_model: model, enabled: true };
      } else {
        updates.openai = { api_key: key, default_model: model, enabled: true };
      }
    } else if (providerName === 'gemini') {
      const key = document.getElementById('gemini-key').value.trim();
      const model = document.getElementById('gemini-model').value;
      if (!key) {
        showToast('Masukkan kunci API yang valid', 'error');
        return;
      }
      if (isKeyMasked(key, currentSettings.gemini?.api_key)) {
        updates.gemini = { default_model: model, enabled: true };
      } else {
        updates.gemini = { api_key: key, default_model: model, enabled: true };
      }
    } else if (providerName === 'anthropic') {
      const key = document.getElementById('anthropic-key').value.trim();
      const model = document.getElementById('anthropic-model').value;
      if (!key) {
        showToast('Masukkan kunci API yang valid', 'error');
        return;
      }
      if (isKeyMasked(key, currentSettings.anthropic?.api_key)) {
        updates.anthropic = { default_model: model, enabled: true };
      } else {
        updates.anthropic = { api_key: key, default_model: model, enabled: true };
      }
    } else if (providerName === 'openrouter') {
      const key = document.getElementById('openrouter-key').value.trim();
      const model = document.getElementById('openrouter-model').value.trim();
      if (!key) {
        showToast('Masukkan kunci API yang valid', 'error');
        return;
      }
      if (isKeyMasked(key, currentSettings.openrouter?.api_key)) {
        updates.openrouter = { default_model: model, enabled: true };
      } else {
        updates.openrouter = { api_key: key, default_model: model, enabled: true };
      }
    } else if (providerName === 'opencode') {
      const key = document.getElementById('opencode-key').value.trim();
      const model = document.getElementById('opencode-model').value.trim() || 'claude-haiku-5-5';
      if (!key) {
        showToast('Masukkan kunci API yang valid', 'error');
        return;
      }
      if (isKeyMasked(key, currentSettings.opencode?.api_key)) {
        updates.opencode = { default_model: model, enabled: true };
      } else {
        updates.opencode = { api_key: key, default_model: model, enabled: true };
      }
    }

    updates.active_provider = providerName;
    updates.onboarded = true;
    await updateSettings(updates);
    currentSettings = await getSettings();
    updateActiveProviderUI(providerName);
    showToast(`${PROVIDER_LABELS[providerName] || providerName} tersimpan dan aktif`);

    checkProviderStatus(true);
  } catch (err) {
    showToast('Gagal menyimpan: ' + err.message, 'error');
  }
}

function isKeyMasked(inputValue, maskedValue) {
  if (!inputValue) return false;
  if (inputValue.includes('•') || inputValue.includes('****') || inputValue === '[stored-in-credential-manager]') {
    return true;
  }
  return maskedValue && inputValue === maskedValue;
}

// --- Check Provider Status ---
async function checkProviderStatus(force = false) {
  try {
    const providers = await getProviders(force);

    providers.forEach(p => {
      const badge = document.getElementById(`status-${p.name}`);
      if (!badge) return;
      badge.style.color = '';

      if (p.name !== 'ollama' && !p.configured) {
        badge.className = 'badge';
        badge.textContent = 'Belum ada kunci';
        badge.style.color = 'var(--text-tertiary)';
      } else if (!p.enabled) {
        badge.className = 'badge';
        badge.textContent = 'Belum aktif';
        badge.style.color = 'var(--text-tertiary)';
      } else if (p.healthy) {
        badge.className = 'badge badge-success';
        badge.textContent = `Siap (${p.models.length} model)`;

        // Suggest the models reported by the provider.
        if (p.name === 'ollama' && p.models.length > 0) {
          const select = document.getElementById('ollama-model');
          const prev = select.value;
          select.innerHTML = p.models.map(m =>
            `<option value="${m}">${m}</option>`
          ).join('');
          if (p.models.includes(prev)) select.value = prev;
        }
        if (p.name === 'opencode' && p.models.length > 0) {
          const list = document.getElementById('opencode-models');
          if (list) {
            list.innerHTML = p.models
              .map(m => `<option value="${m}"></option>`)
              .join('');
          }
        }
      } else {
        badge.className = 'badge badge-error';
        badge.textContent = 'Offline';
      }
    });
    return true;
  } catch (err) {
    console.error('Failed to check providers:', err);
    return false;
  }
}

async function testProviders() {
  const btn = document.getElementById('testProviders');
  const label = btn?.textContent || 'Tes koneksi';
  if (btn) {
    btn.disabled = true;
    btn.textContent = 'Menguji…';
  }
  try {
    const ok = await checkProviderStatus(true);
    showToast(
      ok ? 'Status provider diperbarui' : 'Gagal menguji provider',
      ok ? undefined : 'error'
    );
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = label;
    }
  }
}

// --- Custom Prompts CRUD ---
let _editingPromptId = null; // null = create, string = edit

function slugifyId(s) {
  return s.toLowerCase().trim()
    .replace(/\s+/g, '_')
    .replace(/[^a-z0-9_-]/g, '')
    .replace(/__+/g, '_')
    .replace(/^[_-]+|[_-]+$/g, '')
    .slice(0, 32) || 'custom_' + Date.now().toString(36);
}

function openPromptModal(mode, prompt) {
  _editingPromptId = mode === 'edit' ? prompt.id : null;
  document.getElementById('promptModalTitle').textContent = mode === 'edit' ? 'Edit Prompt' : 'Tambah Prompt';
  document.getElementById('pmId').value = prompt ? prompt.id : '';
  document.getElementById('pmId').disabled = mode === 'edit';
  document.getElementById('pmName').value = prompt ? prompt.name : '';
  document.getElementById('pmIcon').value = prompt ? prompt.icon : '✨';
  document.getElementById('pmDesc').value = prompt ? (prompt.description || '') : '';
  document.getElementById('pmTemplate').value = prompt ? prompt.prompt_template : '';
  const cts = new Set(prompt ? prompt.content_types : ['text']);
  document.getElementById('pmCtText').checked = cts.has('text');
  document.getElementById('pmCtCode').checked = cts.has('code');
  document.getElementById('pmCtImage').checked = cts.has('image');
  document.getElementById('pmCtScreen').checked = cts.has('screen');
  document.getElementById('pmTemplateWarn').style.display = 'none';
  document.getElementById('promptModalOverlay').style.display = 'flex';
  document.getElementById('pmName').focus();
}

function closePromptModal() {
  document.getElementById('promptModalOverlay').style.display = 'none';
  _editingPromptId = null;
}

async function submitPromptModal() {
  const rawId = document.getElementById('pmId').value.trim();
  const name = document.getElementById('pmName').value.trim();
  const icon = document.getElementById('pmIcon').value.trim() || '💬';
  const description = document.getElementById('pmDesc').value.trim();
  const template = document.getElementById('pmTemplate').value;
  const warnEl = document.getElementById('pmTemplateWarn');

  if (!name) { showToast('Nama wajib diisi', 'error'); return; }
  if (!template || !template.includes('{content}')) {
    warnEl.style.display = 'block';
    showToast('Template harus mengandung {content}', 'error');
    return;
  }
  warnEl.style.display = 'none';

  const id = _editingPromptId || (rawId ? slugifyId(rawId) : slugifyId(name));
  // basic id validation
  if (!/^[a-z0-9_-]{2,32}$/.test(id)) {
    showToast('ID harus 2-32 karakter: huruf kecil, angka, - _', 'error');
    return;
  }

  const content_types = [];
  if (document.getElementById('pmCtText').checked) content_types.push('text');
  if (document.getElementById('pmCtCode').checked) content_types.push('code');
  if (document.getElementById('pmCtImage').checked) content_types.push('image');
  if (document.getElementById('pmCtScreen').checked) content_types.push('screen');
  if (content_types.length === 0) { showToast('Pilih minimal satu tipe konten', 'error'); return; }

  const payload = { id, name, icon, prompt_template: template, description, content_types };
  const saveBtn = document.getElementById('pmSave');
  saveBtn.disabled = true;
  saveBtn.textContent = 'Menyimpan…';
  try {
    if (_editingPromptId) {
      await updateCustomPrompt(_editingPromptId, payload);
      showToast('Prompt diperbarui');
    } else {
      await createCustomPrompt(payload);
      showToast('Prompt ditambahkan');
    }
    closePromptModal();
    await loadPrompts();
  } catch (e) {
    showToast(e.message || 'Gagal menyimpan', 'error');
  } finally {
    saveBtn.disabled = false;
    saveBtn.textContent = 'Simpan';
  }
}

async function deletePromptById(id, name) {
  if (!confirm(`Hapus prompt "${name}" (${id})?`)) return;
  try {
    await deleteCustomPrompt(id);
    showToast('Prompt dihapus');
    await loadPrompts();
  } catch (e) {
    showToast(e.message || 'Gagal menghapus', 'error');
  }
}

// --- Load Custom Prompts ---
async function loadPrompts() {
  try {
    const prompts = await getCustomPrompts();
    renderPrompts(prompts);
  } catch (err) {
    console.error('Failed to load prompts:', err);
  }
}

function renderPrompts(prompts) {
  const list = document.getElementById('promptList');
  list.innerHTML = '';

  if (!prompts || prompts.length === 0) {
    list.innerHTML = '<div class="history-empty">Belum ada custom prompt.</div>';
    return;
  }

  prompts.forEach(prompt => {
    const isDefault = ['translate','explain','summarize','fix_writing','explain_code','review_code','describe_image','ocr','ask_ai'].includes(prompt.id);
    const item = document.createElement('div');
    item.className = 'prompt-item';
    item.innerHTML = `
      <div class="prompt-item-icon">${escapeHtml(prompt.icon)}</div>
      <div class="prompt-item-info">
        <div class="prompt-item-name">${escapeHtml(prompt.name)}</div>
        <div class="prompt-item-desc">${escapeHtml(prompt.description || (prompt.prompt_template.length > 80 ? prompt.prompt_template.substring(0, 80) + '…' : prompt.prompt_template))}</div>
      </div>
      <div class="prompt-item-types">
        ${prompt.content_types.map(t =>
          `<span class="prompt-type-tag">${escapeHtml(t)}</span>`
        ).join('')}
      </div>
      <div class="prompt-item-actions">
        <button class="btn btn-ghost btn-sm" data-act="edit" data-id="${escapeHtml(prompt.id)}" title="Edit">Edit</button>
        <button class="btn btn-ghost btn-sm" data-act="del" data-id="${escapeHtml(prompt.id)}" title="Hapus">Hapus</button>
      </div>
    `;
    // hint default prompts are editable but deletable too — backend allows; keep both
    list.appendChild(item);
  });

  list.querySelectorAll('[data-act="edit"]').forEach(btn => {
    btn.addEventListener('click', () => {
      const id = btn.dataset.id;
      const p = prompts.find(x => x.id === id);
      if (p) openPromptModal('edit', p);
    });
  });
  list.querySelectorAll('[data-act="del"]').forEach(btn => {
    btn.addEventListener('click', () => {
      const id = btn.dataset.id;
      const p = prompts.find(x => x.id === id);
      if (p) deletePromptById(id, p.name);
    });
  });
}

function bindPromptModalOnce() {
  if (window._promptModalBound) return;
  window._promptModalBound = true;
  document.getElementById('addPromptBtn')?.addEventListener('click', () => openPromptModal('create', null));
  document.getElementById('pmCancel')?.addEventListener('click', closePromptModal);
  document.getElementById('promptModalOverlay')?.addEventListener('click', (e) => {
    if (e.target.id === 'promptModalOverlay') closePromptModal();
  });
  document.getElementById('pmSave')?.addEventListener('click', submitPromptModal);
  // live hide warning when user fixes template
  document.getElementById('pmTemplate')?.addEventListener('input', () => {
    const v = document.getElementById('pmTemplate').value;
    document.getElementById('pmTemplateWarn').style.display = v.includes('{content}') ? 'none' : 'block';
  });
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && document.getElementById('promptModalOverlay')?.style.display !== 'none') {
      closePromptModal();
    }
  });
}

// --- History (search + pagination + bulk + markdown modal) ---
let historyOffset = 0;
const HISTORY_LIMIT = 50;
let historyQuery = '';
let historySelected = new Set();
let historyItemsCache = [];
let historyHasMore = true;

function updateHistoryCount() {
  const el = document.getElementById('historyCount');
  if (!el) return;
  const total = historyItemsCache.length;
  const sel = historySelected.size;
  el.textContent = `${total} item${total!==1?'s':''}${sel?` · ${sel} terpilih`:''}${historyQuery?` · filter: "${historyQuery}"`:''}`;
}

function bindHistoryToolbarOnce() {
  if (window._historyToolbarBound) return;
  window._historyToolbarBound = true;
  document.getElementById('historySearchBtn')?.addEventListener('click', () => {
    historyQuery = document.getElementById('historySearch').value.trim();
    loadHistory(true);
  });
  document.getElementById('historySearch')?.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      historyQuery = e.target.value.trim();
      loadHistory(true);
    }
  });
  document.getElementById('historySearchClearBtn')?.addEventListener('click', () => {
    document.getElementById('historySearch').value = '';
    historyQuery = '';
    loadHistory(true);
  });
  document.getElementById('historySelectAll')?.addEventListener('change', (e) => {
    const checked = e.target.checked;
    document.querySelectorAll('.history-select').forEach(cb => {
      cb.checked = checked;
      const id = parseInt(cb.dataset.id);
      if (checked) historySelected.add(id); else historySelected.delete(id);
    });
    updateHistoryCount();
  });
  document.getElementById('historyLoadMore')?.addEventListener('click', () => loadHistory(false));
  document.getElementById('historyExportBtn')?.addEventListener('click', async () => {
    if (historySelected.size === 0) { showToast('Pilih minimal satu item untuk diekspor', 'error'); return; }
    try {
      const ids = Array.from(historySelected);
      const md = await exportHistory(ids);
      const r = await window.rightClickAI.saveFileDialog({ defaultName: 'shortcut-ai-export.md', content: md });
      if (r && r.success) showToast(`Ekspor tersimpan: ${r.filePath}`);
    } catch (err) {
      showToast(err.message || 'Ekspor gagal', 'error');
    }
  });
  document.getElementById('historyDeleteSelectedBtn')?.addEventListener('click', async () => {
    if (historySelected.size === 0) { showToast('Pilih item yang akan dihapus', 'error'); return; }
    if (!confirm(`Hapus ${historySelected.size} item terpilih?`)) return;
    const ids = Array.from(historySelected);
    let ok = 0;
    for (const id of ids) {
      try { await deleteHistoryItem(id); ok++; } catch (_) {}
    }
    historySelected.clear();
    const sa = document.getElementById('historySelectAll');
    if (sa) sa.checked = false;
    showToast(`${ok} item dihapus`);
    await loadHistory(true);
  });
  document.getElementById('historyClearAllBtn')?.addEventListener('click', async () => {
    if (!confirm('Hapus SEMUA riwayat interaksi AI? Tindakan ini tidak dapat dibatalkan.')) return;
    try {
      await clearHistory();
      historySelected.clear();
      showToast('Riwayat dihapus');
      await loadHistory(true);
    } catch (e) {
      showToast(e.message || 'Gagal menghapus riwayat', 'error');
    }
  });
}

async function loadHistory(reset = true) {
  bindHistoryToolbarOnce();
  const historyList = document.getElementById('historyList');
  const loadMoreBtn = document.getElementById('historyLoadMore');
  if (!historyList) return;
  if (reset) {
    historyOffset = 0;
    historyItemsCache = [];
    historyHasMore = true;
    historyList.innerHTML = '<div class="history-loading">Loading history...</div>';
    if (loadMoreBtn) loadMoreBtn.style.display = 'none';
    const sa = document.getElementById('historySelectAll');
    if (sa) sa.checked = false;
  } else {
    if (!historyHasMore) return;
    historyOffset += HISTORY_LIMIT;
  }

  try {
    let items;
    if (historyQuery) {
      const r = await searchHistory(historyQuery, HISTORY_LIMIT);
      items = r.items || [];
      // search does not support offset yet — when searching, hide Load more if < limit
      historyHasMore = items.length === HISTORY_LIMIT;
    } else {
      const r = await getHistory(HISTORY_LIMIT, historyOffset);
      items = r.items || [];
      historyHasMore = items.length === HISTORY_LIMIT;
    }

    if (reset && items.length === 0) {
      const msg = historyQuery ? `Tidak ada hasil untuk "${escapeHtml(historyQuery)}".` : 'No interactions yet. Use the hotkey to trigger AI actions.';
      historyList.innerHTML = `<div class="history-empty">${msg}</div>`;
      if (loadMoreBtn) loadMoreBtn.style.display = 'none';
      historyItemsCache = [];
      updateHistoryCount();
      return;
    }

    if (reset) {
      historyList.innerHTML = '';
      historyItemsCache = [];
    }
    // keep cache for count & select-all
    historyItemsCache = reset ? items.slice() : historyItemsCache.concat(items);

    // render only the new page when appending
    const toRender = items;
    toRender.forEach(item => {
      const meta = ACTION_META[item.action_id] || { icon: '\u26A1', name: item.action_id };
      const preview = (item.content_preview || '').substring(0, 80);
      const date = item.created_at ? new Date(item.created_at).toLocaleString('id-ID', { dateStyle: 'short', timeStyle: 'short' }) : '';
      const checked = historySelected.has(item.id) ? 'checked' : '';

      const row = document.createElement('div');
      row.className = 'history-item';
      row.innerHTML = `
        <input type="checkbox" class="history-select" data-id="${item.id}" ${checked} style="flex-shrink:0;width:14px;height:14px;accent-color:var(--accent-primary);">
        <div class="history-item-icon">${meta.icon}</div>
        <div class="history-item-info">
          <div class="history-item-name">${escapeHtml(meta.name)}</div>
          <div class="history-item-preview">${escapeHtml(preview)}</div>
          <div class="history-item-meta">
            <span>${escapeHtml(date)}</span>
            <span class="badge" style="background:var(--bg-tertiary);color:var(--text-tertiary);font-size:9px;">${escapeHtml(item.provider || 'unknown')}</span>
          </div>
        </div>
        <div class="history-item-actions">
          <button class="btn btn-ghost btn-sm history-view-btn" data-id="${item.id}" title="Lihat respons lengkap">Lihat</button>
          <button class="btn btn-ghost btn-sm history-delete-btn" data-id="${item.id}" title="Hapus">Hapus</button>
        </div>
      `;
      historyList.appendChild(row);
    });

    // bind new rows
    historyList.querySelectorAll('.history-select').forEach(cb => {
      cb.addEventListener('click', (e) => e.stopPropagation());
      cb.addEventListener('change', () => {
        const id = parseInt(cb.dataset.id);
        if (cb.checked) historySelected.add(id); else historySelected.delete(id);
        updateHistoryCount();
        const sa = document.getElementById('historySelectAll');
        if (sa) {
          const all = historyList.querySelectorAll('.history-select');
          const allChecked = [...all].every(c => c.checked);
          sa.checked = allChecked && all.length > 0;
        }
      });
    });
    historyList.querySelectorAll('.history-view-btn').forEach(btn => {
      btn.addEventListener('click', async (e) => {
        e.stopPropagation();
        await viewHistoryItem(parseInt(btn.dataset.id));
      });
    });
    historyList.querySelectorAll('.history-delete-btn').forEach(btn => {
      btn.addEventListener('click', async (e) => {
        e.stopPropagation();
        await deleteHistoryItem(parseInt(btn.dataset.id));
        historySelected.delete(parseInt(btn.dataset.id));
        btn.closest('.history-item')?.remove();
        updateHistoryCount();
        if (historyList.children.length === 0) loadHistory(true);
      });
    });
    historyList.querySelectorAll('.history-item').forEach(row => {
      row.addEventListener('click', async (e) => {
        if (e.target.closest('input,button')) return;
        const cb = row.querySelector('.history-select');
        if (cb) await viewHistoryItem(parseInt(cb.dataset.id));
      });
    });

    if (loadMoreBtn) loadMoreBtn.style.display = historyHasMore ? 'block' : 'none';
    updateHistoryCount();
  } catch (err) {
    console.error('Failed to load history:', err);
    if (reset) historyList.innerHTML = '<div class="history-error">Gagal memuat riwayat. Coba buka ulang aplikasi.</div>';
    else showToast('Gagal memuat halaman berikutnya', 'error');
  }
}

function simpleMarkdownToHtml(md) {
  // minimal, safe: escape then handle code, bold, italic, lists, headers
  const esc = escapeHtml(md);
  // code blocks
  let html = esc.replace(/```(\w*)\n([\s\S]*?)```/g, (_, lang, code) => `<pre><code>${code}</code></pre>`);
  html = html.replace(/`([^`]+)`/g, '<code>$1</code>');
  html = html.replace(/^### (.+)$/gm, '<h3>$1</h3>');
  html = html.replace(/^## (.+)$/gm, '<h2>$1</h2>');
  html = html.replace(/^# (.+)$/gm, '<h1>$1</h1>');
  html = html.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  html = html.replace(/\*([^*]+)\*/g, '<em>$1</em>');
  html = html.replace(/^\- (.+)$/gm, '<li>$1</li>');
  html = html.replace(/(<li>.*<\/li>)/gs, '<ul>$1</ul>');
  // paragraphs: split by double newline
  html = html.split(/\n{2,}/).map(p => {
    const t = p.trim();
    if (!t) return '';
    if (/^<(h[1-3]|ul|pre|code)/.test(t)) return t;
    return `<p>${t.replace(/\n/g, '<br>')}</p>`;
  }).join('');
  return html;
}

async function viewHistoryItem(id) {
  try {
    const item = await getHistoryItem(id);
    const meta = ACTION_META[item.action_id] || { icon: '\u26A1', name: item.action_id };

    const modal = document.createElement('div');
    modal.className = 'history-modal-overlay';
    const mdHtml = simpleMarkdownToHtml(item.response || '');
    modal.innerHTML = `
      <div class="history-modal">
        <div class="history-modal-header">
          <span>${meta.icon} ${escapeHtml(meta.name)}</span>
          <span class="badge" style="background:var(--bg-tertiary);color:var(--text-tertiary);font-size:10px;">${escapeHtml(item.provider || 'unknown')} · ${escapeHtml(item.model || '')}</span>
          <button class="btn-icon history-modal-close">\u2715</button>
        </div>
        <div class="history-modal-preview">
          <strong>Input:</strong> ${escapeHtml(item.content || item.content_preview || '')}
          <div style="margin-top:6px;font-size:10px;color:var(--text-disabled);">${escapeHtml(item.created_at || '')}</div>
        </div>
        <div class="history-modal-content">${mdHtml || '<em style="color:var(--text-tertiary)">(kosong)</em>'}</div>
        <div style="display:flex;gap:8px;padding:10px 16px;border-top:1px solid var(--border-subtle);justify-content:flex-end;flex-wrap:wrap;">
          <button class="btn btn-ghost" id="hmCopy">Salin</button>
          <button class="btn btn-ghost" id="hmExport">Ekspor</button>
          <button class="btn btn-ghost" id="hmRerun" title="Jalankan ulang aksi ini">Re-run</button>
        </div>
      </div>
    `;

    document.body.appendChild(modal);

    if (item.action_id === 'follow_up') {
      modal.querySelector('#hmRerun').style.display = 'none';
    }

    const close = () => modal.remove();
    modal.querySelector('.history-modal-close').addEventListener('click', close);
    modal.addEventListener('click', (e) => { if (e.target === modal) close(); });
    modal.querySelector('#hmCopy').addEventListener('click', () => {
      window.rightClickAI.copyToClipboard(item.response || '');
      showToast('Jawaban disalin');
    });
    modal.querySelector('#hmExport').addEventListener('click', async () => {
      try {
        const md = await exportHistory([item.id]);
        const r = await window.rightClickAI.saveFileDialog({ defaultName: `shortcut-ai-${item.id}.md`, content: md });
        if (r && r.success) showToast(`Ekspor tersimpan`);
      } catch (e) { showToast(e.message || 'Ekspor gagal', 'error'); }
    });
    modal.querySelector('#hmRerun').addEventListener('click', () => {
      // Re-run via popup flow: close modal then trigger result window with same action/content.
      close();
      const content = item.content || item.content_preview || '';
      if (!content.trim()) {
        showToast('Konten asli tidak tersedia. Jalankan ulang lewat pintasan.', 'error');
        return;
      }
      window.rightClickAI.executeAction({
        action_id: item.action_id,
        content,
        image_base64: null,
        image_mime_type: null,
        target_lang: null,
        user_prompt: null,
      });
    });

  } catch (err) {
    showToast('Gagal memuat jawaban', 'error');
  }
}

// --- Hotkey Input ---
function setupHotkeyInput(inputId, settingsKey, fallback) {
  const input = document.getElementById(inputId);
  if (!input) return;
  let isRecording = false;
  const current = () => currentSettings[settingsKey] || fallback;

  input.addEventListener('click', () => {
    if (!isRecording) {
      isRecording = true;
      input.value = 'Tekan kombinasi tombol...';
      input.style.borderColor = 'var(--accent-primary)';
      input.style.boxShadow = '0 0 0 2px var(--accent-subtle)';
    }
  });

  input.addEventListener('keydown', async (e) => {
    if (!isRecording) return;
    e.preventDefault();

    if (e.key === 'Escape') {
      isRecording = false;
      input.value = current();
      input.style.borderColor = '';
      input.style.boxShadow = '';
      return;
    }

    const parts = [];
    if (e.ctrlKey || e.metaKey) parts.push('CommandOrControl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');

    const key = e.key;
    if (!['Control', 'Alt', 'Shift', 'Meta'].includes(key)) {
      parts.push(key.length === 1 ? key.toUpperCase() : key);
    }

    if (parts.length >= 2 && !['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) {
      const hotkey = parts.join('+');
      isRecording = false;
      input.value = hotkey;
      input.style.borderColor = '';
      input.style.boxShadow = '';

      try {
        await updateSettings({ [settingsKey]: hotkey });
        showToast(`Hotkey diperbarui: ${hotkey}`);
      } catch (err) {
        showToast(err.message || 'Hotkey tidak bisa didaftarkan', 'error');
        await loadSettings();
      }
    }
  });

  input.addEventListener('blur', () => {
    if (isRecording) {
      isRecording = false;
      input.value = current();
      input.style.borderColor = '';
      input.style.boxShadow = '';
    }
  });
}

// --- Toast ---
function showToast(message, type = 'success') {
  const toast = document.getElementById('toast');
  toast.textContent = message;
  toast.className = `toast show ${type}`;

  setTimeout(() => {
    toast.classList.remove('show');
  }, 3000);
}

function escapeHtml(text) {
  const div = document.createElement('div');
  div.textContent = text;
  return div.innerHTML;
}

// Expose for inline onclick handlers
window.setActiveProvider = setActiveProvider;
window.saveAndUseProvider = saveAndUseProvider;
window.testProviders = testProviders;
