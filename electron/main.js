/**
 * shortcutAI — Electron Main Process
 * 
 * Manages system tray, global hotkeys, window creation,
 * and clipboard reading for the AI assistant.
 */

const {
  app,
  BrowserWindow,
  Tray,
  Menu,
  globalShortcut,
  clipboard,
  nativeImage,
  ipcMain,
  screen,
  shell,
  dialog,
} = require('electron');
const path = require('path');
const fs = require('fs');
const os = require('os');
const http = require('http');
const { spawn, exec } = require('child_process');

// --- State ---
let tray = null;
let popupWindow = null;
let resultWindow = null;
let settingsWindow = null;
let backendProcess = null;
let isQuitting = false;
let isSpawningBackend = false;
let previousFocusedWindow = null;
let previousForegroundPid = null;
let popupCloseTimeout = null;

const BACKEND_URL = 'http://127.0.0.1:8765';
const DEFAULT_HOTKEY = 'CommandOrControl+Shift+Q';

// --- Auth token (persisted by the backend to ~/.rightclick-ai/auth_token) ---
const AUTH_TOKEN_FILE = path.join(
  process.env.RIGHTCLICK_AI_DATA || path.join(os.homedir(), '.rightclick-ai'),
  'auth_token'
);

function readAuthToken() {
  try {
    if (fs.existsSync(AUTH_TOKEN_FILE)) {
      const token = fs.readFileSync(AUTH_TOKEN_FILE, 'utf-8').trim();
      if (token) return token;
    }
  } catch (e) {
    console.warn('[Auth] Failed to read token file:', e.message);
  }
  return null;
}

// Authenticated GET → JSON helper (health endpoint is unauthenticated, API is not).
function httpGetJson(urlPath) {
  return new Promise((resolve, reject) => {
    const u = new URL(BACKEND_URL + urlPath);
    const headers = {};
    const token = readAuthToken();
    if (token) headers['X-Auth-Token'] = token;
    const req = http.get(
      { hostname: u.hostname, port: u.port, path: u.pathname + u.search, headers },
      (res) => {
        let body = '';
        res.on('data', (c) => (body += c));
        res.on('end', () => {
          try { resolve(JSON.parse(body)); }
          catch (e) { reject(e); }
        });
      }
    );
    req.on('error', reject);
    req.setTimeout(1000, () => { req.destroy(); reject(new Error('Timeout')); });
  });
}

// --- PowerShell helpers for OS-level paste into non-Electron windows ---
function runPowershell(scriptBody) {
  return new Promise((resolve) => {
    try {
      const b64 = Buffer.from(scriptBody, 'utf16le').toString('base64');
      exec(
        `powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand ${b64}`,
        { encoding: 'utf8', windowsHide: true, timeout: 8000 },
        (err, stdout) => {
          if (err) {
            console.error('[PS]', err.message);
            return resolve(null);
          }
          resolve((stdout || '').trim());
        }
      );
    } catch (e) {
      console.error('[PS] failed to run:', e.message);
      resolve(null);
    }
  });
}

function captureForegroundPid() {
  if (process.platform !== 'win32') return Promise.resolve(null);
  const script = [
    `Add-Type @'`,
    `using System;`,
    `using System.Runtime.InteropServices;`,
    `public class FgWin {`,
    `  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();`,
    `  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);`,
    `}`,
    `'@`,
    `$h = [FgWin]::GetForegroundWindow()`,
    `$pidOut = 0`,
    `[void][FgWin]::GetWindowThreadProcessId($h, [ref]$pidOut)`,
    `$pidOut`,
  ].join('\n');
  return runPowershell(script).then((s) => (s && /^\d+$/.test(s) ? parseInt(s, 10) : null));
}

function osPasteToPid(pid) {
  if (!pid || process.platform !== 'win32') return Promise.resolve(false);
  const script = [
    `$pidValue = ${pid}`,
    `$shell = New-Object -ComObject WScript.Shell`,
    `$ok = $shell.AppActivate($pidValue)`,
    `Start-Sleep -Milliseconds 250`,
    `if ($ok) { $shell.SendKeys('^v') }`,
    `Write-Output $ok`,
  ].join('\n');
  return runPowershell(script).then((s) => s === 'True');
}

// --- Single Instance Lock ---
const gotLock = app.requestSingleInstanceLock();
if (!gotLock) {
  app.quit();
}

app.on('second-instance', () => {
  // If user tries to open again, show settings
  createSettingsWindow();
});

// --- App Lifecycle ---
app.whenReady().then(async () => {
  // Start Python backend
  startBackend();

  // Wait for backend to be ready
  await waitForBackend(15000);

  // Create system tray
  createTray();

  // Load hotkey from settings, fallback to default
  await loadHotkeyFromSettings();

  // IPC handlers
  setupIPC();
  
  // Show settings on first launch (when no config file exists yet)
  const os = require('os');
  const configPath = path.join(os.homedir(), '.rightclick-ai', 'config.json');
  if (!fs.existsSync(configPath)) createSettingsWindow();
});

app.on('will-quit', () => {
  isQuitting = true;
  if (popupCloseTimeout) clearTimeout(popupCloseTimeout);
  globalShortcut.unregisterAll();
  stopBackend();
});

app.on('window-all-closed', (e) => {
  // Don't quit when all windows are closed — we live in the tray
  e.preventDefault();
});

// --- Hotkey from Settings ---
async function loadHotkeyFromSettings() {
  try {
    const data = await httpGetJson('/api/settings');
    const hotkey = data.hotkey || DEFAULT_HOTKEY;
    console.log(`[Hotkey] Loaded from settings: ${hotkey}`);
    registerHotkey(hotkey);
  } catch (err) {
    console.warn(`[Hotkey] Could not load from settings (${err.message}), using default`);
    registerHotkey(DEFAULT_HOTKEY);
  }
}

// --- Backend Management ---
function startBackend() {
  if (isSpawningBackend) return;
  const http = require('http');
  const checkReq = http.get(`${BACKEND_URL}/health`, (res) => {
    if (res.statusCode === 200) {
      console.log('[Backend] Already running externally, skipping spawn.');
      return;
    }
  });
  checkReq.on('error', () => {
    if (!isSpawningBackend) {
      isSpawningBackend = true;
      spawnBackend();
    }
  });
  checkReq.on('response', (res) => {
    if (res.statusCode !== 200) {
      checkReq.destroy();
      if (!isSpawningBackend) {
        isSpawningBackend = true;
        spawnBackend();
      }
    }
  });
  checkReq.setTimeout(1000, () => {
    checkReq.destroy();
    if (!isSpawningBackend) {
      isSpawningBackend = true;
      spawnBackend();
    }
  });
}

function spawnBackend() {
  isSpawningBackend = true;
  const backendDir = path.join(__dirname, '..', 'backend');
  const pythonExe = process.platform === 'win32' 
    ? path.join(backendDir, 'venv', 'Scripts', 'python.exe')
    : path.join(backendDir, 'venv', 'bin', 'python');

  console.log('[Backend] Starting Python backend...');

  backendProcess = spawn(pythonExe, ['main.py'], {
    cwd: backendDir,
    stdio: ['pipe', 'pipe', 'pipe'],
    env: { ...process.env },
  });

  backendProcess.stdout.on('data', (data) => {
    const text = data.toString().trim();
    console.log(`[Backend] ${text}`);
  });

  backendProcess.stderr.on('data', (data) => {
    console.error(`[Backend] ${data.toString().trim()}`);
  });

  backendProcess.on('close', (code) => {
    console.log(`[Backend] Process exited with code ${code}`);
    isSpawningBackend = false;
    if (!isQuitting && code !== 0) {
      console.log('[Backend] Restarting in 3s...');
      setTimeout(startBackend, 3000);
    }
  });
}

function stopBackend() {
  if (backendProcess) {
    console.log('[Backend] Stopping...');
    backendProcess.kill();
    backendProcess = null;
  }
}

async function waitForBackend(timeoutMs = 15000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const http = require('http');
      await new Promise((resolve, reject) => {
        const req = http.get(`${BACKEND_URL}/health`, (res) => {
          if (res.statusCode === 200) resolve();
          else reject(new Error(`Status: ${res.statusCode}`));
        });
        req.on('error', reject);
        req.setTimeout(1000, () => { req.destroy(); reject(new Error('Timeout')); });
      });
      console.log('[Backend] Ready!');
      return true;
    } catch {
      await new Promise(r => setTimeout(r, 500));
    }
  }
  console.warn('[Backend] Timeout waiting for backend');
  return false;
}

// --- Tray ---
function createDefaultIcon() {
  // Create a 16x16 fallback icon programmatically
  const size = 16;
  const canvas = Buffer.alloc(size * size * 4);
  for (let i = 0; i < size * size; i++) {
    const x = i % size;
    const y = Math.floor(i / size);
    const dist = Math.sqrt((x - 8) ** 2 + (y - 8) ** 2);
    const alpha = dist < 7 ? 255 : 0;
    canvas[i * 4] = 139;     // R
    canvas[i * 4 + 1] = 92;  // G
    canvas[i * 4 + 2] = 246; // B
    canvas[i * 4 + 3] = alpha;
  }
  return nativeImage.createFromBuffer(canvas, { width: size, height: size });
}

function createTray() {
  const iconPath = path.join(__dirname, 'assets', 'icon.png');
  let trayIcon;

  try {
    trayIcon = nativeImage.createFromPath(iconPath);
    trayIcon = trayIcon.resize({ width: 16, height: 16 });
  } catch {
    trayIcon = createDefaultIcon();
  }

  tray = new Tray(trayIcon);
  tray.setToolTip('shortcutAI — Ctrl+Shift+Q');

  const contextMenu = Menu.buildFromTemplate([
    {
      label: '🧠 shortcutAI',
      enabled: false,
    },
    { type: 'separator' },
    {
      label: '⚙️ Settings',
      click: () => createSettingsWindow(),
    },
    {
      label: '🔄 Restart Backend',
      click: () => {
        stopBackend();
        startBackend();
      },
    },
    { type: 'separator' },
    {
      label: '❌ Quit',
      click: () => {
        isQuitting = true;
        app.quit();
      },
    },
  ]);

  tray.setContextMenu(contextMenu);

  tray.on('double-click', () => {
    createSettingsWindow();
  });
}

// --- Global Hotkey ---
function registerHotkey(hotkey) {
  try {
    globalShortcut.unregisterAll();
    const success = globalShortcut.register(hotkey, () => {
      onHotkeyPressed();
    });
    if (success) {
      console.log(`[Hotkey] Registered: ${hotkey}`);
    } else {
      console.error(`[Hotkey] Failed to register: ${hotkey}`);
    }
  } catch (err) {
    console.error(`[Hotkey] Error: ${err.message}`);
  }
}

// --- Hotkey Action ---
async function onHotkeyPressed() {
  console.log('[Hotkey] Triggered!');

  // Close existing popup if open
  if (popupWindow && !popupWindow.isDestroyed()) {
    popupWindow.close();
    popupWindow = null;
    return; // Toggle behavior
  }

  // Read clipboard — text + image (bitmap) + copied image file (Explorer)
  let text = clipboard.readText() || '';
  let image = clipboard.readImage();
  let hasImage = !image.isEmpty();

  let imageBase64 = null;
  let imageMimeType = null;

  // Helper: mime from extension
  const mimeFromExt = (p) => {
    const ext = String(path.extname(p || '')).toLowerCase();
    if (ext === '.jpg' || ext === '.jpeg') return 'image/jpeg';
    if (ext === '.webp') return 'image/webp';
    if (ext === '.gif') return 'image/gif';
    if (ext === '.bmp') return 'image/bmp';
    return 'image/png';
  };

  const toResizedBase64 = (ni) => {
    let cur = ni;
    try {
      const sz = cur.getSize();
      if (sz.width > 1280 || sz.height > 1280) {
        const r = 1280 / Math.max(sz.width, sz.height);
        cur = cur.resize({ width: Math.round(sz.width * r), height: Math.round(sz.height * r), quality: 'good' });
      }
    } catch (_) {}
    // Compress: if PNG > ~1.2MB, try JPEG
    try {
      const pngBuf = cur.toPNG();
      if (pngBuf.length > 1_200_000) {
        const jpgBuf = cur.toJPEG(82);
        if (jpgBuf.length < pngBuf.length) return { b64: jpgBuf.toString('base64'), mime: 'image/jpeg' };
      }
      return { b64: pngBuf.toString('base64'), mime: 'image/png' };
    } catch (_) {
      return { b64: cur.toPNG().toString('base64'), mime: 'image/png' };
    }
  };

  if (hasImage) {
    const r = toResizedBase64(image);
    imageBase64 = r.b64;
    imageMimeType = r.mime;
  } else {
    // Try to detect a copied image *file* (Explorer: Ctrl+C on a .png/.jpg)
    let filePath = null;
    // 1) FileNameW buffer (CF_HDROP)
    try {
      const buf = clipboard.readBuffer('FileNameW');
      if (buf && buf.length) {
        const s = buf.toString('utf16le').replace(/\0/g, '').trim();
        // FileNameW may contain multiple null-separated paths; take first
        const first = s.split('\n')[0].trim().replace(/^\0+|\0+$/g, '');
        if (first && fs.existsSync(first)) filePath = first;
      }
    } catch (_) {}
    // 2) Fallback: clipboard text is a path (e.g. "C:\...\img.png")
    if (!filePath && text) {
      const maybe = text.trim().split('\n')[0].trim().replace(/^"|"$/g, '');
      if (/^([A-Za-z]:\\|\/)/.test(maybe) && /\.(png|jpe?g|webp|gif|bmp)$/i.test(maybe) && fs.existsSync(maybe)) {
        filePath = maybe;
        text = ''; // don't send path as text
      }
    }
    if (filePath) {
      try {
        const extOk = /\.(png|jpe?g|webp|gif|bmp)$/i.test(filePath);
        const stat = fs.statSync(filePath);
        if (extOk && stat.size <= 8 * 1024 * 1024) {
          const buf = fs.readFileSync(filePath);
          const ni = nativeImage.createFromBuffer(buf);
          if (!ni.isEmpty()) {
            const r = toResizedBase64(ni);
            imageBase64 = r.b64;
            imageMimeType = mimeFromExt(filePath);
            // If original was jpeg/webp, prefer that mime (already resized, JPEG bytes)
            if (r.mime === 'image/jpeg' && /jpe?g|webp/i.test(filePath)) imageMimeType = r.mime;
            hasImage = true;
          }
        }
      } catch (e) {
        console.warn('[Clipboard] failed to load image file', filePath, e.message);
      }
    }
  }

  if (!text.trim() && !hasImage) {
    console.log('[Hotkey] Clipboard empty, ignoring');
    return;
  }

  // Track previously focused window for auto-paste
  previousFocusedWindow = BrowserWindow.getFocusedWindow();
  // For non-Electron apps, remember the foreground PID so we can OS-paste later.
  previousForegroundPid = await captureForegroundPid();

  // Get cursor position
  const cursorPoint = screen.getCursorScreenPoint();
  openPopup(text, hasImage, imageBase64, imageMimeType, cursorPoint.x, cursorPoint.y);
}

function openPopup(text, hasImage, imageBase64, imageMimeType, cursorX, cursorY) {
  const display = screen.getDisplayNearestPoint({ x: cursorX, y: cursorY });

  // Calculate popup position (near cursor, but within screen bounds)
  const popupWidth = 320;
  const popupHeight = 420;

  let x = cursorX - 10;
  let y = cursorY + 10;

  // Keep within screen bounds
  const bounds = display.workArea;
  if (x + popupWidth > bounds.x + bounds.width) {
    x = bounds.x + bounds.width - popupWidth - 10;
  }
  if (y + popupHeight > bounds.y + bounds.height) {
    y = cursorY - popupHeight - 10;
  }
  if (x < bounds.x) x = bounds.x + 10;
  if (y < bounds.y) y = bounds.y + 10;

  // Create popup window
  popupWindow = new BrowserWindow({
    width: popupWidth,
    height: popupHeight,
    x: Math.round(x),
    y: Math.round(y),
    frame: false,
    transparent: true,
    resizable: false,
    alwaysOnTop: true,
    skipTaskbar: true,
    show: false,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });

  popupWindow.loadFile(path.join(__dirname, 'src', 'pages', 'popup.html'));

  popupWindow.once('ready-to-show', () => {
    popupWindow.show();
    popupWindow.focus();
    // Send clipboard data to renderer
    popupWindow.webContents.send('clipboard-data', {
      text,
      imageBase64,
      imageMimeType,
      hasImage,
    });
  });

  // Close popup when it loses focus — with longer delay
  popupWindow.on('blur', () => {
    schedulePopupClose();
  });

  popupWindow.on('closed', () => {
    popupWindow = null;
  });
}

function schedulePopupClose() {
  if (popupCloseTimeout) clearTimeout(popupCloseTimeout);

  popupCloseTimeout = setTimeout(() => {
    // Don't close if result window is open
    if (resultWindow && !resultWindow.isDestroyed()) {
      console.log('[Popup] Result window open, not closing popup');
      popupCloseTimeout = null;
      return;
    }

    if (popupWindow && !popupWindow.isDestroyed() && !popupWindow.isFocused()) {
      // Check if mouse is over the popup bounds
      const popupBounds = popupWindow.getBounds();
      const cursorPoint = screen.getCursorScreenPoint();
      const isOverPopup = cursorPoint.x >= popupBounds.x && cursorPoint.x <= popupBounds.x + popupBounds.width &&
                          cursorPoint.y >= popupBounds.y && cursorPoint.y <= popupBounds.y + popupBounds.height;

      if (isOverPopup) {
        console.log('[Popup] Mouse over popup, deferring close');
        schedulePopupClose(); // Re-schedule
        return;
      }

      popupWindow.close();
    }
    popupCloseTimeout = null;
  }, 800);
}

// --- Result Window ---
function createResultWindow(actionData) {
  // Close existing popup
  if (popupWindow && !popupWindow.isDestroyed()) {
    popupWindow.close();
  }

  const cursorPoint = screen.getCursorScreenPoint();
  const display = screen.getDisplayNearestPoint(cursorPoint);

  const resultWidth = 520;
  const resultHeight = 450;

  let x = cursorPoint.x - resultWidth / 2;
  let y = cursorPoint.y + 20;

  const bounds = display.workArea;
  if (x + resultWidth > bounds.x + bounds.width) x = bounds.x + bounds.width - resultWidth - 10;
  if (y + resultHeight > bounds.y + bounds.height) y = cursorPoint.y - resultHeight - 20;
  if (x < bounds.x) x = bounds.x + 10;
  if (y < bounds.y) y = bounds.y + 10;

  // Close existing result window
  if (resultWindow && !resultWindow.isDestroyed()) {
    resultWindow.close();
  }

  resultWindow = new BrowserWindow({
    width: resultWidth,
    height: resultHeight,
    x: Math.round(x),
    y: Math.round(y),
    frame: false,
    transparent: true,
    resizable: true,
    alwaysOnTop: true,
    skipTaskbar: true,
    minWidth: 320,
    minHeight: 200,
    show: false,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });

  resultWindow.loadFile(path.join(__dirname, 'src', 'pages', 'result.html'));

  resultWindow.once('ready-to-show', () => {
    resultWindow.show();
    resultWindow.focus();
    resultWindow.webContents.send('action-data', actionData);
  });

  resultWindow.on('closed', () => {
    resultWindow = null;
  });

  // Also schedule close when result window blurs (with popup check)
  resultWindow.on('blur', () => {
    // Don't auto-close result window on blur — user might want to read
  });
}

// --- Settings Window ---
function createSettingsWindow() {
  if (settingsWindow && !settingsWindow.isDestroyed()) {
    settingsWindow.focus();
    return;
  }

  settingsWindow = new BrowserWindow({
    width: 900,
    height: 650,
    frame: false,
    transparent: false,
    resizable: true,
    show: false,
    backgroundColor: '#0d0d0d',
    minWidth: 700,
    minHeight: 500,
    webPreferences: {
      preload: path.join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
    },
  });

  settingsWindow.loadFile(path.join(__dirname, 'src', 'pages', 'settings.html'));

  settingsWindow.once('ready-to-show', () => {
    settingsWindow.show();
    settingsWindow.focus();
  });

  settingsWindow.on('closed', () => {
    settingsWindow = null;
  });
}

// --- IPC Handlers ---
function setupIPC() {
  // Execute AI action
  ipcMain.on('execute-action', (event, actionData) => {
    createResultWindow(actionData);
  });

  // Copy to clipboard
  ipcMain.on('copy-to-clipboard', (event, text) => {
    clipboard.writeText(text);
  });

  // Paste to previously focused window (or OS-level paste for non-Electron apps)
  ipcMain.on('paste-to-active-window', async () => {
    if (previousFocusedWindow && !previousFocusedWindow.isDestroyed()) {
      previousFocusedWindow.focus();
      previousFocusedWindow.webContents.paste();
      console.log('[AutoPaste] Pasted to previous window');
      return;
    }
    if (previousForegroundPid) {
      const ok = await osPasteToPid(previousForegroundPid);
      console.log(`[AutoPaste] OS paste to pid=${previousForegroundPid} -> ${ok}`);
      return;
    }
    console.log('[AutoPaste] No previous target to paste to');
  });

  // Close window
  ipcMain.on('close-window', (event) => {
    const win = BrowserWindow.fromWebContents(event.sender);
    if (win) win.close();
  });

  // Minimize window
  ipcMain.on('minimize-window', (event) => {
    const win = BrowserWindow.fromWebContents(event.sender);
    if (win) win.minimize();
  });

  // Open settings
  ipcMain.on('open-settings', () => {
    createSettingsWindow();
  });

  // Get backend URL
  ipcMain.handle('get-backend-url', () => {
    return BACKEND_URL;
  });

  // Get auth token (persisted by backend — no longer depends on stdout parsing)
  ipcMain.handle('get-auth-token', () => {
    return readAuthToken();
  });

  // Pin/unpin window
  ipcMain.on('toggle-pin', (event) => {
    const win = BrowserWindow.fromWebContents(event.sender);
    if (win) {
      const isOnTop = win.isAlwaysOnTop();
      win.setAlwaysOnTop(!isOnTop);
      event.reply('pin-state', !isOnTop);
    }
  });

  // Update hotkey
  ipcMain.on('update-hotkey', (event, newHotkey) => {
    registerHotkey(newHotkey);
  });

  // Save file dialog for export
  ipcMain.handle('save-file-dialog', async (event, { defaultName, content }) => {
    const win = BrowserWindow.fromWebContents(event.sender);
    const result = await dialog.showSaveDialog(win, {
      title: 'Export Result',
      defaultPath: defaultName || 'rightclick-ai-result.md',
      filters: [
        { name: 'Markdown', extensions: ['md'] },
        { name: 'Text Files', extensions: ['txt'] },
        { name: 'All Files', extensions: ['*'] },
      ],
    });

    if (!result.canceled && result.filePath) {
      fs.writeFileSync(result.filePath, content, 'utf-8');
      return { success: true, filePath: result.filePath };
    }
    return { success: false };
  });

  // Get auto-paste setting
  ipcMain.handle('get-auto-paste', async () => {
    try {
      const data = await httpGetJson('/api/settings');
      return data.auto_paste || false;
    } catch {
      return false;
    }
  });
}
