# ⚡ Shortcut AI

> An AI assistant that lives on your Windows desktop. Select text or look at your screen, press a hotkey, pick an action — the answer appears in a floating widget, no browser required.

![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange)
![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB)
![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![License](https://img.shields.io/badge/License-MIT-green)
![Version](https://img.shields.io/badge/Version-0.6.0-amber)

Version 0.6.0 adds **follow-up in the result window**, configurable **history retention**, and the **Shortcut AI** brand polish. The foundation stays **Rust + Tauri 2**, with no local HTTP server and no Python/Node at runtime.

## Features

### 🖥 Context Capsule

- `Ctrl+Shift+S` reads the **active window** (not the whole desktop)
- UI Automation + local OCR + a screenshot only when an action needs pixels
- The panel shows **what it sees** before anything is sent
- Actions: Explain Screen, Summarize, Troubleshoot, Next Step, Draft Reply, Review UI (vision), Ask Screen
- App denylist (password managers, banking), API key/email/card redaction, "nothing is sent until you choose"

### 📋 Clipboard actions

- Translate into 14 languages, explain, summarize, fix writing
- Explain/review code, describe images, OCR
- Free-form Ask AI + custom prompts with `{content}`, `{target_lang}`, `{user_prompt}`

### 🎨 UX

- Keyboard-first: `1–9`, `/`, `Esc`
- First-run provider onboarding + **Test connection**
- **Follow-up + Regenerate** in the result window
- Auto-paste back into the source app
- Local history with FTS5 search, Markdown export, re-run
- **History retention** 7/30/90 days or forever, plus clear previews
- Streaming answers with real cancellation, pin, tray, single instance

## Architecture

```
crates/core/       config, prompts, detection, history (SQLite+FTS5),
                   Credential Manager + DPAPI, six providers (HTTP + SSE/NDJSON)
crates/context/    screen context: foreground window, UI Automation,
                   GDI capture, Windows OCR, privacy/redaction
src-tauri/         Tauri shell: tray, two hotkeys, windows, clipboard,
                   native paste (SendInput), IPC commands
src/               vanilla HTML/CSS/JS — no bundler
```

No TCP listener: the renderer calls Rust through Tauri IPC. No port, token file, CORS or `/docs`.

### Screen context chain

1. **UI Automation** — structured text/roles/values, ~40–130 ms, no OCR errors
2. **OCR** (`Windows.Media.Ocr`, local) — Electron, terminals, canvas, games
3. **Vision model** — the screenshot is attached only when the action needs it

Capture uses `BitBlt` (reliable for Chromium/GPU) with a `PrintWindow` fallback; the capsule excludes itself from captures (`WDA_EXCLUDEFROMCAPTURE`).

## Measured performance

| Metric | Python + Electron baseline | Rust + Tauri |
|---|---|---|
| App process (Rust) | 121.7 MB (Python backend alone) | **27.8–29 MB** |
| WebView2 runtime | Chromium in Electron (not measured) | **294–380 MB** (1–2 renderers) |
| Startup → tray ready | 5.4 s backend import | **0.51 s** warm · **0.72 s** first run |
| Hotkey → popup | 369–457 ms (PowerShell spawn) | **12–20 ms** |
| Runtime deps | 103 MB venv + 292 MB node_modules | **~6.6 MB binary** |
| Installer | — | **~2.46 MB** (NSIS) · **~3.33 MB** (MSI) |

### Context Capsule (release)

| App | Source | Context time |
|---|---|---|
| Notepad | UIA | **117–187 ms** |
| Chrome | page UIA (foreground) | **~270 ms** |
| Chrome | OCR fallback | **~383 ms** |
| VS Code | OCR (Electron) | **~457 ms** |
| Explorer | UIA | **~420 ms** |

Honest note: total RAM is still dominated by WebView2, the Chromium-based OS runtime Electron also uses. The rewrite wins on ~10× faster startup, ~65× smaller distribution, removing the 122 MB Python process, and 20–30× lower hotkey latency.

## Run

Requirements: **Windows 10/11** (WebView2 preinstalled) and **Rust 1.80+** to build.

```bat
start.bat
```

Manual:

```bash
cargo run --release -p rightclick-ai
```

Default hotkeys: `Ctrl+Shift+Q` (clipboard) and `Ctrl+Shift+S` (screen). Global shortcuts are exclusive — change them in Settings if they conflict.

## Build the installer

```bash
npx --yes @tauri-apps/cli@2 build
```

Outputs `target/release/bundle/nsis/Shortcut AI_0.6.0_x64-setup.exe` and `.../msi/Shortcut AI_0.6.0_x64_en-US.msi`.

## Security

- No local HTTP server; UI ↔ core uses Tauri IPC.
- Strict CSP and a minimal capability set.
- AI output links are limited to `http`, `https`, `mailto` and opened by the OS shell.
- API keys live in the **Windows Credential Manager** (DPAPI), never in `config.json`.
- **On-demand screen capture**: no background capture, no network until an action is chosen.
- **App denylist** + UIA password-field detection + API key/bearer/email/card redaction (Luhn).
- **Prompt injection**: screen content is wrapped in `<screen_context>` and marked as untrusted data; it cannot trigger tools automatically.
- **Screen thumbnails** are DPAPI-encrypted, kept at most **24 hours**, then deleted; never included in Markdown export.

## Data & migration

Everything stays in `~/.rightclick-ai` (the internal name is kept so the 0.4 → 0.5 upgrade does not lose data; override with `RIGHTCLICK_AI_DATA`).
`config.json` keeps the old shape plus the new screen fields; `custom_prompts.json` gains seven screen actions; `history.db` adds `source/app/title/url` and a `screen_thumbs` table. Existing API keys are read from the Credential Manager targets written by Python `keyring`, with a one-time Fernet migration.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**68 tests** cover detection, prompts, config/history migration, FTS, wildcard escaping, a real Python Fernet token, UTF-16 Credential Manager, DPAPI, 24-hour thumbnails, history retention, all provider stream parsers, Anthropic/Gemini system messages, explicit credential clearing, prompt-copy migration, and the camelCase/snake_case IPC contracts.

Context probe:

```bash
cargo run -p rightclick-context --example probe -- --title Notepad
```

Technical details and limitations: [docs/SCREEN_CONTEXT.md](docs/SCREEN_CONTEXT.md).

## Legacy

`backend/` (FastAPI) and `electron/` remain as reference and rollback. They are not used by `start.bat`. See [LEGACY.md](LEGACY.md).

## License

MIT
