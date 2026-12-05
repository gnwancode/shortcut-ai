# ⚡ shortcutAI

> Asisten AI yang menempel di desktop Windows. Sorot teks atau lihat layar, tekan hotkey, pilih aksi — jawaban muncul di widget mengambang, tanpa membuka browser.

![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange)
![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB)
![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![License](https://img.shields.io/badge/License-MIT-green)
![Version](https://img.shields.io/badge/Version-0.4.0-amber)

Versi 0.4.0: **Rust + Tauri 2**, tanpa server HTTP lokal, tanpa Python/Node saat runtime, plus **Context Capsule** — asisten yang bisa membaca window aktif saat kamu minta.

## ✨ Fitur

### 🖥 Context Capsule (baru)

- `Ctrl+Shift+S` → baca **window aktif** (bukan seluruh desktop)
- UI Automation + OCR lokal + screenshot hanya jika aksi butuh
- Panel menampilkan **apa yang dia lihat** sebelum dikirim
- Aksi: Jelaskan Layar, Ringkas, Cari Masalah, Langkah Berikutnya, Buat Balasan, Review Tampilan (vision), Tanya Layar
- Denylist app (password manager, banking), redaksi API key/email/kartu, indikator "tidak dikirim sampai kamu pilih"

### 📋 Aksi AI (clipboard)

- 🌐 Terjemahkan ke 14 bahasa · 📖 Jelaskan · 📝 Ringkas · ✍️ Perbaiki Tulisan
- 🐛 Jelaskan Kode · 🔍 Review Kode · 🖼️ Jelaskan Gambar · 📄 OCR
- 💬 Tanya AI + custom prompt dengan `{content}`, `{target_lang}`, `{user_prompt}`

### 🎨 UX

- Keyboard-first: `1–9` pilih aksi, `/` fokus input, `Esc` tutup
- Auto-paste hasil ke aplikasi asal
- Riwayat lokal dengan pencarian FTS5, export Markdown, re-run
- Streaming + tombol stop yang benar-benar membatalkan request
- Pin window, tray, single instance

| Context Capsule | Popup clipboard | Hasil |
|---|---|---|
| ![Screen](docs/screenshots/screen.png) | ![Popup](docs/screenshots/popup.png) | ![Result](docs/screenshots/result.png) |

| Settings — Layar | Settings — Provider |
|---|---|
| ![Screen settings](docs/screenshots/settings-screen.png) | ![Providers](docs/screenshots/settings-providers.png) |

## 🧠 AI Provider

| Provider | Tipe | Vision | Streaming |
|---|---|---|---|
| Ollama | Lokal, gratis | ✅ (tergantung model) | ✅ NDJSON |
| OpenAI | Cloud, BYOK | ✅ | ✅ SSE |
| Google Gemini | Cloud, BYOK | ✅ | ✅ SSE |
| Anthropic | Cloud, BYOK | ✅ | ✅ SSE |
| OpenRouter | Cloud, BYOK | ✅ | ✅ SSE |
| **OpenCode Go** | Cloud, BYOK | ✅ | ✅ SSE |

OpenCode Go memakai endpoint OpenAI-compatible `https://opencode.ai/zen/go/v1` dengan header `x-opencode-session` otomatis. Model default: `claude-haiku-5-5` (murah, vision). Ganti model di Settings → Provider AI.

## 🏗 Arsitektur

```
crates/core/       config, prompt, deteksi konten, history (SQLite+FTS5),
                   Credential Manager + DPAPI, 6 provider (HTTP + SSE/NDJSON)
crates/context/    context engine: foreground window, UI Automation,
                   GDI capture, Windows OCR, privacy/redaction
src-tauri/         shell Tauri: tray, 2 hotkey, window, clipboard,
                   paste native (SendInput), command IPC
src/               HTML/CSS/JS vanilla — tanpa bundler
```

Tidak ada listener TCP. Renderer memanggil command Rust lewat IPC Tauri; tidak ada port, token file, CORS, atau `/docs`.

### Rantai konteks layar

1. **UI Automation** — teks/role/value terstruktur, ~40–130 ms, tanpa OCR error
2. **OCR** (`Windows.Media.Ocr`, lokal) — untuk Electron, terminal, canvas, game
3. **Vision model** — screenshot hanya dikirim kalau aksi memang butuh (mis. Review Tampilan)

Capture memakai `BitBlt` (andal untuk Chromium/GPU) dengan fallback `PrintWindow`, dan capsule di-exclude dari screenshot (`WDA_EXCLUDEFROMCAPTURE`).

## 📊 Performa (terukur di mesin pengembangan)

| Metrik | Baseline Python + Electron | Rust + Tauri |
|---|---|---|
| Proses aplikasi (Rust) | 121.7 MB (Python saja) | **27.8–29 MB** |
| Runtime WebView2 | Chromium Electron (tidak diukur) | 294–380 MB (1–2 renderer) |
| Startup → tray siap | 5.4 s import backend | **0.51 s** warm · **0.72 s** first run |
| Hotkey → popup | 369–457 ms (spawn PowerShell) | **12–20 ms** |
| Dependensi runtime | 103 MB venv + 292 MB node_modules | **binary ±7 MB** |
| Installer | — | **±2.5 MB** (NSIS) · **±4.1 MB** (MSI) |

### Context Capsule (release)

| App | Sumber | Waktu konteks |
|---|---|---|
| Notepad | UIA | **117–187 ms** |
| Chrome | UIA halaman (foreground) | **±270 ms** |
| Chrome | OCR fallback | **±383 ms** |
| VS Code | OCR (Electron) | **±457 ms** |
| Explorer | UIA | **±420 ms** |

Catatan jujur: total RAM tetap didominasi WebView2 (runtime Chromium OS, sama seperti Electron). Keunggulan rewrite: startup ±10×, distribusi ±65× lebih kecil, proses Python 122 MB hilang, dan hotkey 20–30× lebih responsif. Angka bisa direproduksi dengan `scripts/benchmark.ps1` dan `cargo run -p rightclick-context --example probe`.

## 🚀 Menjalankan

Prasyarat: **Windows 10/11** (WebView2 terpasang), **Rust 1.80+** bila build dari source.

```bat
start.bat
```

`start.bat` memakai `target\release\rightclick-ai.exe` bila ada, atau build release lebih dulu.

Manual:

```bash
cargo run --release -p rightclick-ai
```

Development:

```bat
dev.bat
```

Hotkey default: `Ctrl+Shift+Q` (clipboard) dan `Ctrl+Shift+S` (layar). Global shortcut bersifat eksklusif — ganti di Settings jika bentrok.

## 📦 Build installer

```bash
npx --yes @tauri-apps/cli@2 build
```

Hasil:

```
target/release/bundle/nsis/shortcutAI_0.4.0_x64-setup.exe
target/release/bundle/msi/shortcutAI_0.4.0_x64_en-US.msi
```

## 🔐 Keamanan

- **Tanpa server HTTP.** UI ↔ core lewat IPC Tauri.
- **CSP ketat** dan capability minimal.
- **Link output AI** hanya `http`, `https`, `mailto`; dibuka lewat shell OS, bukan child webview.
- **API key** di Windows Credential Manager (DPAPI), tidak pernah ditulis ke `config.json`.
- **Context Capsule on-demand**: tidak ada capture background; capture hanya saat hotkey; tidak ada network sampai aksi dipilih.
- **Denylist app** + deteksi field password UIA + redaksi API key/bearer/email/kartu (Luhn).
- **Prompt injection**: konteks layar dibungkus `<screen_context>` dan ditandai sebagai data tidak tepercaya; tidak bisa memicu tool otomatis.
- **Thumbnail layar** disimpan terenkripsi DPAPI maksimal **24 jam**, lalu dihapus otomatis; tidak ikut export Markdown.

## 💾 Data & migrasi

Semua di `~/.rightclick-ai` (override `RIGHTCLICK_AI_DATA`):

| File | Kompatibilitas |
|---|---|
| `config.json` | Bentuk lama + field screen baru; API key tetap placeholder |
| `custom_prompts.json` | Prompt lama + 7 aksi layar baru (migrasi otomatis) |
| `history.db` | Skema lama + kolom `source/app/title/url` + tabel `screen_thumbs` |
| Credential Manager | Target `rightclick-ai` / `provider@rightclick-ai` (UTF-16LE) |
| `keys.json` + `.encryption_key` | Fernet lama didekripsi sekali lalu dipindah ke vault |

Tidak perlu input ulang API key. Riwayat layar menyimpan teks + metadata; thumbnail terenkripsi 24 jam.

## 🧪 Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**66 test** mencakup: deteksi konten, prompt, migrasi config/history, FTS, escaping wildcard, Fernet asli dari Python, Credential Manager UTF-16, DPAPI, thumbnail 24 jam, parser streaming semua provider, system message Anthropic/Gemini, pembersihan credential yang eksplisit, dan kontrak IPC camelCase/snake_case.

Probe context engine:

```bash
cargo run -p rightclick-context --example probe -- --title Notepad
```

Detail teknis dan batasan: [docs/SCREEN_CONTEXT.md](docs/SCREEN_CONTEXT.md).

## 📂 Struktur

```
crates/core/          library Rust (UI-agnostic)
crates/context/       screen context engine + probe
src-tauri/            aplikasi Tauri + Win32 glue
src/                  frontend (pages, js, styles)
docs/screenshots/     screenshot UI
docs/SCREEN_CONTEXT.md  desain, pengukuran, batasan
AUDIT.md              audit baseline Python/Electron
LEGACY.md             implementasi lama
```

## 🗂 Legacy

`backend/` (FastAPI) dan `electron/` (Electron) dipertahankan sebagai referensi dan rollback. Tidak dipakai oleh `start.bat` versi ini. Lihat [LEGACY.md](LEGACY.md).

## 📄 Lisensi

MIT
