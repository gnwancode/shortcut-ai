# ⚡ shortcutAI

> Asisten AI yang menempel di desktop Windows. Sorot teks, tekan hotkey, pilih aksi — jawaban muncul di widget mengambang, tanpa membuka browser.

![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange)
![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB)
![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![License](https://img.shields.io/badge/License-MIT-green)
![Version](https://img.shields.io/badge/Version-0.3.0-amber)

Versi 0.3.0 adalah penulisan ulang penuh: **Rust + Tauri 2**, tanpa server HTTP lokal, tanpa Python, tanpa Node saat runtime.

## ✨ Fitur

- 🌐 **Terjemahkan** ke 14 bahasa
- 📖 **Jelaskan** dengan bahasa sederhana
- 📝 **Ringkas** teks panjang
- ✍️ **Perbaiki tulisan** (grammar & tone)
- 🐛 **Jelaskan kode** dan 🔍 **Review kode**
- 🖼️ **Jelaskan gambar** + 📄 **OCR**
- 💬 **Tanya AI** dengan prompt bebas
- ⚙️ **Custom prompt** dengan template `{content}`, `{target_lang}`, `{user_prompt}`
- 📜 **Riwayat** lokal dengan pencarian FTS5, export Markdown, dan re-run
- ⌨️ **Keyboard-first**: `1–9` pilih aksi, `/` fokus input, `Esc` tutup
- 📋 **Auto-paste** hasil kembali ke aplikasi asal
- 📌 **Pin window** agar hasil tetap di atas
- ⚡ **Streaming** dengan tombol stop yang benar-benar membatalkan request

| Popup | Hasil |
|---|---|
| ![Popup](docs/screenshots/popup.png) | ![Result](docs/screenshots/result.png) |

| Settings — Umum | Settings — Provider |
|---|---|
| ![General](docs/screenshots/settings-general.png) | ![Providers](docs/screenshots/settings-providers.png) |

## 🏗 Arsitektur

```
crates/core/     Rust murni: config, prompt, deteksi konten, history (SQLite+FTS5),
                 Credential Manager, dan 5 provider (OpenAI, OpenRouter, Anthropic,
                 Gemini, Ollama) lewat HTTP + streaming SSE/NDJSON
src-tauri/       Shell Tauri: tray, global hotkey, window, clipboard,
                 paste native (SendInput), command IPC
src/             HTML/CSS/JS vanilla — tanpa bundler, tanpa framework
```

Tidak ada listener TCP. Renderer memanggil command Rust lewat IPC Tauri, sehingga
tidak ada port lokal, token file, CORS, atau endpoint `/docs` yang perlu diamankan.

## 📊 Performa (terukur di mesin pengembangan)

| Metrik | Baseline Python + Electron | Rust + Tauri |
|---|---|---|
| Proses aplikasi (Rust) | 121.7 MB (backend Python saja) | **27.8–29 MB** |
| Runtime WebView2 | Chromium Electron (tidak diukur) | **294–380 MB** (1–2 renderer) |
| Startup → tray siap | 5.4 s import backend | **0.51 s** (warm) · **0.72 s** (first run) |
| Hotkey → popup tampil | 369–457 ms (spawn PowerShell) + popup | **12–20 ms** (IPC → window) |
| Dependensi runtime | 103 MB venv + 292 MB node_modules | **binary 6.07 MB** |
| Paste ke aplikasi lain | PowerShell `AppActivate` + SendKeys (~400 ms) | `SetForegroundWindow` + `SendInput` (~5 ms) |

Catatan jujur: total RAM tetap didominasi WebView2 — runtime OS yang sama-sama
berbasis Chromium seperti Electron. Keunggulan rewrite ada di **startup ±10×
lebih cepat**, **distribusi ~65× lebih kecil** (6 MB vs ±395 MB dependensi),
**hilangnya proses Python 122 MB**, dan **hotkey 20–30× lebih responsif**.
Angka di atas bisa direproduksi dengan `scripts/benchmark.ps1`.

## 🚀 Menjalankan

Prasyarat: **Windows 10/11** (WebView2 sudah terpasang), **Rust 1.80+** bila build dari source.

```bat
start.bat
```

`start.bat` memakai `target\release\rightclick-ai.exe` bila sudah ada, atau
meng-compile release lebih dulu (sekali saja).

Manual:

```bash
cargo run --release -p rightclick-ai
```

Development (debug + console log):

```bat
dev.bat
```

## 📦 Build installer

```bash
npx --yes @tauri-apps/cli@2 build
```

Hasil:

```
target/release/bundle/nsis/shortcutAI_0.3.0_x64-setup.exe   (2.32 MB)
target/release/bundle/msi/shortcutAI_0.3.0_x64_en-US.msi    (3.90 MB)
```

## 🔐 Keamanan

- **Tidak ada server HTTP.** Seluruh komunikasi UI ↔ core lewat IPC Tauri.
- **CSP ketat** (`default-src 'self'`, tanpa remote script) dan capability minimal.
- **Link dari output AI divalidasi**: hanya `http`, `https`, `mailto`; dibuka lewat
  shell OS, bukan child webview. `javascript:`, `file:`, dan `data:` ditolak.
- **API key** disimpan di **Windows Credential Manager** (dilindungi DPAPI) dan
  tidak pernah ditulis ke `config.json`.
- **History** tersimpan lokal di SQLite (`~/.rightclick-ai/history.db`). Catatan:
  isi riwayat tidak dienkripsi — gunakan "Hapus semua" bila perlu.
- Render Markdown meng-escape HTML lebih dulu dan memakai `textContent` untuk
  data dari prompt, sehingga prompt yang diimpor tidak bisa menyuntik skrip.

## 💾 Data & migrasi

Semua data tetap di `~/.rightclick-ai` (bisa dipindah dengan `RIGHTCLICK_AI_DATA`):

| File | Kompatibilitas |
|---|---|
| `config.json` | Bentuk sama dengan versi Python |
| `custom_prompts.json` | Sama, 9 prompt default identik |
| `history.db` | Skema sama; migrasi otomatis menambah kolom `content` + index FTS5 |
| Credential Manager | Membaca target `rightclick-ai` dan `provider@rightclick-ai` (UTF-16LE) |
| `keys.json` + `.encryption_key` | Fallback Fernet lama didekripsi sekali lalu dipindah ke vault |

Tidak perlu input ulang API key. Bila sebuah key tidak bisa dibaca (mis. vault
dibersihkan), cukup isi sekali di **Settings → Provider AI**.

## 🧠 Provider

| Provider | Tipe | Vision | Streaming |
|---|---|---|---|
| Ollama | Lokal, gratis | ✅ (tergantung model) | ✅ NDJSON |
| OpenAI | Cloud, BYOK | ✅ | ✅ SSE |
| Google Gemini | Cloud, BYOK | ✅ | ✅ SSE |
| Anthropic | Cloud, BYOK | ✅ | ✅ SSE |
| OpenRouter | Cloud, BYOK | ✅ | ✅ SSE |

## 🧪 Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Test mencakup 45 kasus: deteksi konten, resolusi prompt, migrasi config/history,
FTS, escaping wildcard, Fernet legacy (token asli dari Python), Credential Manager
roundtrip UTF-16, dan parser streaming semua provider (mock HTTP), termasuk
pembatalan request.

CI: `.github/workflows/ci.yml` (fmt, clippy, test, release build di `windows-latest`).

## 📂 Struktur

```
crates/core/          library Rust (UI-agnostic)
src-tauri/            aplikasi Tauri + Win32 glue
src/                  frontend (pages, js, styles)
docs/screenshots/     screenshot UI
AUDIT.md              audit baseline Python/Electron + perbaikannya
LEGACY.md             catatan implementasi lama
```

## 🗂 Legacy

`backend/` (FastAPI) dan `electron/` (Electron) dipertahankan sebagai referensi
dan jalur mundur. Keduanya **tidak dipakai** oleh `start.bat` versi ini.
Lihat [LEGACY.md](LEGACY.md).

## 📄 Lisensi

MIT
