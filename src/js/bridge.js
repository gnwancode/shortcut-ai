/**
 * shortcutAI — Tauri bridge
 *
 * Exposes the same `window.rightClickAI` surface the Electron preload used, so
 * popup.js / result.js / settings.js stay unchanged. Everything goes through
 * Tauri commands; there is no HTTP server, token or CORS layer.
 */

(function () {
  const tauri = window.__TAURI__;
  if (!tauri) {
    console.error('[bridge] Tauri global API unavailable');
    return;
  }

  const invoke = tauri.core.invoke;
  const listen = tauri.event.listen;
  const call = (command, args) => invoke(command, args || {});

  window.rightClickAI = {
    // Legacy preload surface (no longer meaningful, kept for compatibility).
    getBackendUrl: () => 'tauri://local',
    getAuthToken: () => null,

    // Window actions
    closeWindow: () => call('close_window'),
    minimizeWindow: () => call('minimize_window'),
    togglePin: () => call('toggle_pin'),
    openSettings: () => call('open_settings'),

    // Clipboard
    copyToClipboard: (text) => call('copy_text', { text: String(text ?? '') }),
    pasteToActiveWindow: (text) => call('paste_text', { text: text ?? null }),

    // AI actions
    executeAction: (data) => call('execute_action', { data }),

    // Settings
    updateHotkey: (hotkey) => call('update_hotkey', { hotkey }),
    getAutoPaste: () => call('get_auto_paste'),

    // File dialog (returns the legacy { success, filePath } shape)
    saveFileDialog: async (opts) => {
      const path = await call('save_text_file', {
        defaultName: opts?.defaultName || 'rightclick-ai-result.md',
        content: opts?.content || '',
      });
      return path ? { success: true, filePath: path } : { success: false };
    },

    // Shell
    openExternal: (url) => call('open_external', { url: String(url ?? '') }),

    // Payload fallbacks (the event may fire before the listener is attached)
    getClipboardPayload: () => call('get_clipboard_payload'),
    getActionPayload: () => call('get_action_payload'),

    // Events
    onClipboardData: (callback) => {
      listen('clipboard-data', (event) => callback(event.payload));
    },
    onActionData: (callback) => {
      listen('action-request', (event) => callback(event.payload));
    },
    onPinState: (callback) => {
      listen('pin-state', (event) => callback(event.payload));
    },
    onSettingsChanged: (callback) => {
      listen('settings-changed', () => callback());
    },
  };
})();
