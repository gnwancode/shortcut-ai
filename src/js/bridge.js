/**
 * Shortcut AI — Tauri bridge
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
    openSettings: (section) => call('open_settings', { section: section ?? null }),
    getSettingsSection: () => call('get_settings_section'),
    openDataDir: () => call('open_data_dir'),
    clearScreenThumbs: () => call('clear_screen_thumbs'),

    // Clipboard
    copyToClipboard: (text) => call('copy_text', { text: String(text ?? '') }),
    pasteToActiveWindow: (text) => call('paste_text', { text: text ?? null }),

    // AI actions
    executeAction: (data) => call('execute_action', { data }),

    // Settings
    getAutoPaste: () => call('get_auto_paste'),
    checkAndInstallUpdate: () => call('check_and_install_update'),

    // File dialog (returns the legacy { success, filePath } shape)
    saveFileDialog: async (opts) => {
      const path = await call('save_text_file', {
        defaultName: opts?.defaultName || 'shortcut-ai-result.md',
        content: opts?.content || '',
      });
      return path ? { success: true, filePath: path } : { success: false };
    },

    // Shell
    openExternal: (url) => call('open_external', { url: String(url ?? '') }),

    // Context Capsule
    openScreen: () => call('open_screen'),
    getScreenContext: () => call('get_screen_context'),
    getScreenActions: () => call('get_screen_actions'),
    copyScreenText: () => call('copy_screen_text'),
    getScreenNotice: () => call('get_screen_notice'),
    getScreenActionPayload: () => call('get_screen_action_payload'),
    executeScreenAction: (opts) =>
      call('execute_screen_action', {
        sessionId: opts?.sessionId,
        actionId: opts?.actionId,
        userPrompt: opts?.userPrompt ?? null,
        includeImage: !!opts?.includeImage,
      }),
    denyScreenApp: (app) => call('deny_screen_app', { appName: String(app ?? '') }),
    closeScreen: () => call('close_screen'),
    retryScreen: () => call('retry_screen'),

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
    onSettingsSection: (callback) => {
      listen('settings-section', (event) => callback(event.payload));
    },
    onScreenLoading: (callback) => {
      listen('screen-loading', (event) => callback(event.payload));
    },
    onScreenContext: (callback) => {
      listen('screen-context', (event) => callback(event.payload));
    },
    onScreenError: (callback) => {
      listen('screen-error', (event) => callback(event.payload));
    },
    onScreenDenied: (callback) => {
      listen('screen-denied', (event) => callback(event.payload));
    },
    onScreenAction: (callback) => {
      listen('screen-action', (event) => callback(event.payload));
    },
    onUpdateProgress: (callback) => {
      listen('update-progress', (event) => callback(event.payload));
    },
  };
})();
