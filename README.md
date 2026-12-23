# ⚡ Shortcut AI

> Asisten AI yang menempel di desktop Windows. Sorot teks atau lihat layar, tekan pintasan, pilih aksi — jawaban muncul di widget mengambang, tanpa membuka browser.

![Rust](https://img.shields.io/badge/Rust-1.80%2B-orange)
![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB)
![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![License](https://img.shields.io/badge/License-GPL--3.0--or--later-green)
![Version](https://img.shields.io/badge/Version-1.0.5-amber)
![CI](https://github.com/gnwancode/shortcut-ai/actions/workflows/ci.yml/badge.svg)

Versi 1.0.5 memperbaiki daftar model OpenCode Go yang tidak muncul di
Pengaturan: pengecekan provider kini memakai satu request `/models` dengan
timeout lebih longgar (12 detik) plus fallback model, status mengambil sampai
80 model, dan tersedia dropdown pemilih model selain input manual. Fondasi
tetap **Rust + Tauri 2**, tanpa server HTTP lokal, tanpa Python/Node saat
runtime. Android tersedia terpisah di
[rilis Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

> **Unduh:** [Releases](https://github.com/gnwancode/shortcut-ai/releases) —
> installer NSIS/MSI dan portable exe. Build Windows belum ditandatangani;
> Windows SmartScreen akan menampilkan peringatan. Lihat [catatan SmartScreen](#instalasi).

## ✨ Fitur

### 🖥 Kapsul Layar

- `Ctrl+Shift+S` → baca **jendela aktif** (bukan seluruh desktop)
- UI Automation + OCR lokal + gambar layar hanya jika aksi butuh
- Panel menampilkan **apa yang dia lihat** sebelum dikirim
- Aksi: Jelaskan Layar, Ringkas, Cari Masalah, Saran Tindakan, Buat Balasan, Review Tampilan (perlu gambar), Tanya Layar, Terjemahkan Layar
- **Salin teks** layar yang sudah disamarkan tanpa memanggil model
- Denylist aplikasi (password manager, banking), penyamaran kunci API/email/kartu, indikator "tidak dikirim sampai kamu memilih"

### 📋 Aksi AI (clipboard)

- 🌐 Terjemahkan ke 14 bahasa · 📖 Jelaskan · 📝 Ringkas · ✍️ Perbaiki Tulisan
- 🐛 Jelaskan Kode · 🔍 Review Kode · 🖼️ Jelaskan Gambar · 📄 OCR
- 💬 Tanya AI + prompt kustom dengan `{content}`, `{target_lang}`, `{user_prompt}`

### 🎨 UX

- Keyboard-first: `1–9` pilih aksi, `/` fokus input, `Esc` tutup
- Onboarding provider saat pertama kali + tombol **Tes koneksi**
- **Follow-up + Ulangi** di jendela hasil
- Tempel otomatis hasil ke aplikasi asal
- Riwayat lokal dengan pencarian FTS5, ekspor Markdown, jalankan ulang
- **Retensi riwayat** 7/30/90 hari atau selamanya, plus hapus pratinjau
- Jawaban bertahap + tombol hentikan yang benar-benar membatalkan permintaan
- Sematkan jendela, tray, single instance

| Kapsul Layar | Popup clipboard | Hasil |
|---|---|---|
| ![Screen](docs/screenshots/screen.png) | ![Popup](docs/screenshots/popup.png) | ![Result](docs/screenshots/result.png) |

| Pengaturan — Layar | Pengaturan — Provider |
|---|---|
| ![Pengaturan layar](docs/screenshots/settings-screen.png) | ![Provider](docs/screenshots/settings-providers.png) |

## 🧠 AI Provider

| Provider | Tipe | Vision | Streaming |
|---|---|---|---|
| Ollama | Lokal, gratis | ✅ (tergantung model) | ✅ NDJSON |
| OpenAI | Cloud, BYOK | ✅ | ✅ SSE |
| Google Gemini | Cloud, BYOK | ✅ | ✅ SSE |
| Anthropic | Cloud, BYOK | ✅ | ✅ SSE |
| OpenRouter | Cloud, BYOK | ✅ | ✅ SSE |
| **OpenCode Go** | Cloud, BYOK | ✅ | ✅ SSE |

OpenCode Go memakai endpoint OpenAI-compatible `https://opencode.ai/zen/go/v1` dengan header `x-opencode-session` otomatis. Model bawaan: `claude-haiku-5-5` (murah, vision). Ganti model di **Pengaturan → Provider AI**. Status provider dibedakan menjadi **Siap**, **Belum ada kunci**, dan **Offline**; tombol **Tes koneksi** memeriksa ulang semuanya.

## 🏗 Arsitektur

```
crates/core/       config, prompt, deteksi konten, history (SQLite+FTS5),
                   Credential Manager + DPAPI, 6 provider (HTTP + SSE/NDJSON)
crates/context/    context engine: foreground window, UI Automation,
                   GDI capture, Windows OCR, privacy/redaction
src-tauri/         shell Tauri: tray, dua pintasan, window, clipboard,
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
| Pintasan → popup | 369-457 ms (spawn PowerShell) | **12-20 ms** |
| Dependensi runtime | 103 MB venv + 292 MB node_modules | **binary ±8.0 MB** |
| Installer | - | **±3.10 MB** (NSIS) · **±4.13 MB** (MSI) |

### Kapsul Layar (release)

| App | Sumber | Waktu konteks |
|---|---|---|
| Notepad | UIA | **117–187 ms** |
| Chrome | UIA halaman (foreground) | **±270 ms** |
| Chrome | OCR fallback | **±383 ms** |
| VS Code | OCR (Electron) | **±457 ms** |
| Explorer | UIA | **±420 ms** |

Catatan jujur: total RAM tetap didominasi WebView2 (runtime Chromium OS, sama seperti Electron). Keunggulan rewrite: startup ±10×, distribusi ±65× lebih kecil, proses Python 122 MB hilang, dan pintasan 20–30× lebih responsif. Angka bisa direproduksi dengan `scripts/benchmark.ps1` dan `cargo run -p shortcut-context --example probe`.

## 📥 Instalasi

Unduh dari [Releases](https://github.com/gnwancode/shortcut-ai/releases):

| Berkas | Kegunaan |
|---|---|
| `Shortcut.AI_1.0.5_x64-setup.exe` | Installer NSIS, per-user, tanpa admin |
| `Shortcut.AI_1.0.5_x64_en-US.msi` | Installer MSI untuk deployment terkelola |
| `shortcut-ai_1.0.5_x64-portable.zip` | Portable, ekstrak lalu jalankan |
| [Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2) | APK sideload untuk HP Android 12+ |

Build Windows **belum ditandatangani**. Saat pertama dijalankan, SmartScreen
dapat menampilkan **"Windows protected your PC"**:

1. Klik **More info**.
2. Klik **Run anyway**.

Verifikasi checksum SHA-256 yang tercantum di halaman release sebelum
menjalankan installer. Kode sumber tersedia publik sehingga build bisa
direproduksi sendiri.

## 🚀 Menjalankan

Prasyarat: **Windows 10/11** (WebView2 terpasang), **Rust 1.80+** bila build dari source.

```bat
start.bat
```

`start.bat` memakai `target\release\shortcut-ai.exe` bila ada, atau build release lebih dulu.

Manual:

```bash
cargo run --release -p shortcut-ai
```

Development:

```bat
dev.bat
```

Pintasan bawaan: `Ctrl+Shift+Q` (clipboard) dan `Ctrl+Shift+S` (layar). Pintasan global bersifat eksklusif — ganti di Pengaturan jika bentrok.

## 📦 Build installer

```bash
npx --yes @tauri-apps/cli@2 build
```

Hasil:

```
target/release/bundle/nsis/Shortcut AI_1.0.5_x64-setup.exe
target/release/bundle/msi/Shortcut AI_1.0.5_x64_en-US.msi
```

## 🔐 Keamanan

- **Tanpa server HTTP.** UI ↔ core lewat IPC Tauri.
- **CSP ketat** dan capability minimal.
- **Link output AI** hanya `http`, `https`, `mailto`; dibuka lewat shell OS, bukan child webview.
- **API key** di Windows Credential Manager (DPAPI), tidak pernah ditulis ke `config.json`.
- **Pembaruan bertanda tangan**: artifact diverifikasi dengan kunci publik minisign di aplikasi; checksum build tetap diterbitkan.
- **Kapsul Layar on-demand**: tidak ada tangkapan background; tangkapan hanya saat pintasan; tidak ada network sampai aksi dipilih.
- **Denylist app** + deteksi field password UIA + penyamaran API key/bearer/email/kartu (Luhn) **pada teks**; gambar layar untuk aksi vision dikirim apa adanya.
- **Prompt injection**: konteks layar dibungkus `<screen_context>` dan ditandai sebagai data tidak tepercaya; tidak bisa memicu tool otomatis.
- **Pratinjau layar** disimpan terenkripsi DPAPI maksimal **24 jam**, lalu dihapus otomatis; tidak ikut ekspor Markdown.

## 💾 Data & migrasi

Semua di `~/.shortcut-ai` (v1.0 memindahkan `~/.rightclick-ai` otomatis; override `SHORTCUT_AI_DATA`, nama lama `RIGHTCLICK_AI_DATA` masih dibaca):

| File | Kompatibilitas |
|---|---|
| `config.json` | Bentuk lama + field screen baru; API key tetap placeholder |
| `custom_prompts.json` | Prompt lama + 8 aksi layar baru (migrasi otomatis) |
| `history.db` | Skema lama + kolom `source/app/title/url` + tabel `screen_thumbs` |
| Credential Manager | Target `shortcut-ai` / `provider@shortcut-ai`; entri lama `rightclick-ai` dimigrasikan sekali (UTF-16LE) |
| `keys.json` + `.encryption_key` | Fernet lama didekripsi sekali lalu dipindah ke vault |

Tidak perlu memasukkan ulang kunci API. Riwayat layar menyimpan teks + metadata; pratinjau terenkripsi 24 jam.

Jika folder lama tidak bisa dipindahkan, v1.0 menyalin isinya dan membiarkan
folder lama sebagai cadangan. Log lama `RIGHTCLICK_AI_LOG` masih dibaca.

## 🧪 Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**78 test** mencakup: deteksi konten, prompt, migrasi config/history, FTS (termasuk paginasi offset), escaping wildcard, Fernet asli dari Python, Credential Manager UTF-16, DPAPI, pratinjau 24 jam, retensi riwayat, parser streaming semua provider (batas panjang baris), system message Anthropic/Gemini, pembersihan kredensial yang eksplisit, migrasi folder/credentials v1.0, migrasi copy prompt, dan kontrak IPC camelCase/snake_case.

Probe context engine:

```bash
cargo run -p shortcut-context --example probe -- --title Notepad
```

Detail teknis dan batasan: [docs/SCREEN_CONTEXT.md](docs/SCREEN_CONTEXT.md).

## 📂 Struktur

```
crates/core/          library Rust (UI-agnostic)
crates/context/       screen context engine + probe
src-tauri/            aplikasi Tauri + Win32 glue
src/                  frontend (pages, js, styles)
android/              aplikasi Android sideload (Kotlin + Compose)
docs/screenshots/     screenshot UI
docs/SCREEN_CONTEXT.md  desain, pengukuran, batasan
```

## 📱 Android (v1.2.2, sideload)

Bubble mengambang + MediaProjection + ML Kit OCR, tanpa Accessibility Service.
Kode, batasan, dan cara build ada di [android/README.md](android/README.md).
APK ditandatangani dan dipublikasikan lewat
[release Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

| Panel aksi | Vision / panel |
|---|---|
| ![Android panel](docs/screenshots/android-home.png) | ![Android vision](docs/screenshots/android-panel.png) |

## 📄 Lisensi

Kode sumber Shortcut AI dilisensikan di bawah **GNU General Public License
v3.0 atau lebih baru** (`GPL-3.0-or-later`). Lihat [LICENSE](LICENSE).

Nama, logo, ikon, dan wordmark "Shortcut AI" adalah aset brand dan **tidak**
diberikan lisensi merek oleh GPL. Build ulang boleh didistribusikan selama
kode sumber tersedia dan lisensi dipertahankan.

Lisensi dependensi pihak ketiga: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
