# ⚡ Shortcut AI

> Asisten AI yang menempel di desktop Windows. Sorot teks atau lihat layar, tekan pintasan, pilih aksi — jawaban muncul di jendela mengambang, tanpa membuka browser.

![Rust](https://img.shields.io/badge/Rust-1.95%2B-orange)
![egui](https://img.shields.io/badge/UI-egui%2Feframe%200.38-amber)
![Platform](https://img.shields.io/badge/Platform-Windows-blue)
![License](https://img.shields.io/badge/License-GPL--3.0--or--later-green)
![Version](https://img.shields.io/badge/Version-2.1.0-amber)
![CI](https://github.com/gnwancode/shortcut-ai/actions/workflows/ci.yml/badge.svg)

Versi **2.1.0** melanjutkan UI desktop **Rust native (eframe/egui + wgpu/DirectX 12)** tanpa
Tauri, WebView2, HTML, JavaScript, atau browser saat runtime. Rilis ini menambahkan tema
Gelap Lembut/Terang/Ikuti Sistem dengan font Segoe UI, enkripsi penuh `history.db` memakai
**SQLCipher**, konfirmasi sebelum update dipasang, mode portable yang benar-benar terisolasi,
perbaikan kapsul layar yang tidak lagi menutupi tangkapan, serta opsi bersihkan data saat
uninstall. Perbaikan daftar model **OpenCode Go** tetap dibawa. Android tersedia terpisah di
[rilis Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

> **Unduh:** [Releases](https://github.com/gnwancode/shortcut-ai/releases) —
> installer NSIS per-user dan portable zip. Build Windows belum ditandatangani;
> Windows SmartScreen akan menampilkan peringatan. Lihat [catatan SmartScreen](#instalasi).

## ✨ Fitur

### 🖥 Kapsul Layar

- `Ctrl+Shift+S` → baca **jendela aktif** (bukan seluruh desktop)
- UI Automation + OCR lokal + gambar layar hanya jika aksi butuh
- Panel menampilkan **apa yang dia lihat** sebelum dikirim
- Aksi: Jelaskan Layar, Ringkas, Cari Masalah, Saran Tindakan, Buat Balasan, Review Tampilan (perlu gambar), Tanya Layar, Terjemahkan Layar
- **Salin teks** layar yang sudah disamarkan tanpa memanggil model
- Denylist aplikasi (password manager, banking), penyamaran kunci API/email/kartu, indikator "tidak dikirim sampai kamu memilih"
- Kapsul mengecualikan dirinya dari tangkapan layar (`WDA_EXCLUDEFROMCAPTURE`)

### 📋 Aksi AI (clipboard)

- 🌐 Terjemahkan ke 14 bahasa · 📖 Jelaskan · 📝 Ringkas · ✍️ Perbaiki Tulisan
- 🐛 Jelaskan Kode · 🔍 Review Kode · 🖼️ Jelaskan Gambar · 📄 OCR
- 💬 Tanya AI + prompt kustom dengan `{content}`, `{target_lang}`, `{user_prompt}`

### 🎨 UX

- Keyboard-first: `1–9` pilih aksi, `/` fokus input, `Esc` tutup, `Ctrl+C` salin, `Ctrl+S` ekspor
- Tema **Gelap Lembut** (default), **Terang**, atau **Ikuti Sistem**; font Segoe UI dan ukuran teks yang lebih nyaman dibaca
- Onboarding provider saat pertama kali + tombol **Tes koneksi**; Base URL kustom + dropdown model dari daftar provider
- **Follow-up + Ulangi** di jendela hasil; **Jalankan ulang** aksi clipboard dari riwayat
- Tempel otomatis hasil ke aplikasi asal
- Drag & drop gambar ke popup, atau pilih file lewat tombol
- **Autostart saat login** (tersembunyi di tray)
- Riwayat lokal **terenkripsi SQLCipher** dengan pencarian FTS5, ekspor Markdown, detail + pratinjau
- **Retensi riwayat** 7/30/90 hari atau selamanya, plus hapus pratinjau
- Jawaban bertahap dengan markdown (heading, list, task list, tabel, blok kode ber-syntax-highlight, tautan aman) + tombol hentikan yang benar-benar membatalkan permintaan
- Kapsul layar mengambil gambar **sebelum** jendelanya muncul, sehingga tangkapan tidak pernah tertutup UI Shortcut AI sendiri
- Update menampilkan versi + catatan rilis dan menunggu konfirmasi **Unduh & Pasang**
- Sematkan jendela, tray, single instance (launch kedua membuka Pengaturan)

## 🧠 AI Provider

| Provider | Tipe | Vision | Streaming |
|---|---|---|---|
| Ollama | Lokal, gratis | ✅ (tergantung model) | ✅ NDJSON |
| OpenAI | Cloud, BYOK | ✅ | ✅ SSE |
| Google Gemini | Cloud, BYOK | ✅ | ✅ SSE |
| Anthropic | Cloud, BYOK | ✅ | ✅ SSE |
| OpenRouter | Cloud, BYOK | ✅ | ✅ SSE |
| **OpenCode Go** | Cloud, BYOK | ✅ | ✅ SSE |

OpenCode Go memakai endpoint OpenAI-compatible `https://opencode.ai/zen/go/v1` dengan header `x-opencode-session` otomatis. Model bawaan: `claude-haiku-5-5` (murah, vision). Ganti model di **Pengaturan → Provider AI**; daftar model diambil dari `/models` dan tersedia sebagai dropdown.

## 🏗 Arsitektur

```
crates/core/          config, prompt, deteksi konten, history (SQLite+FTS5),
                      Credential Manager + DPAPI, 6 provider (HTTP + SSE/NDJSON)
crates/context/       context engine: foreground window, UI Automation,
                      GDI capture, Windows OCR, privacy/redaction
apps/desktop/         aplikasi native Rust:
  src/lib.rs            bootstrap eframe + single-instance + cleanup
  src/app.rs            state, event loop, hotkey, tray, stream orchestration
  src/ui_popup.rs       popup clipboard + pemilih gambar + bahasa
  src/ui_screen.rs      kapsul layar
  src/ui_result.rs      jendela hasil streaming + follow-up + ekspor
  src/ui_settings.rs    pengaturan (umum, layar, provider, prompt, riwayat, tentang)
  src/theme.rs          tema slate gelap/terang, font Segoe UI
  src/markdown.rs       renderer markdown untuk egui + syntax highlight
  src/capture.rs        capture target (semua jendela aplikasi disembunyikan dulu)
  src/clipboard.rs      clipboard teks/gambar
  src/update.rs         updater: cek manifest → konfirmasi → unduh → verifikasi minisign
crates/core/            riwayat SQLCipher (SQLite + FTS5 terenkripsi), kredensial DPAPI/Credential Manager
installer/            skrip NSIS installer per-user + portable.flag
android/              aplikasi Android sideload (Kotlin + Compose + ML Kit)
```

**Tidak ada listener TCP, server lokal, IPC web, atau WebView.** UI dan core berada
dalam satu proses Rust; event dari thread latar dikirim lewat channel dan jendela
digambar sebagai immediate viewport egui di atas host 1×1 tersembunyi.

### Rantai konteks layar

1. **UI Automation** — teks/role/value terstruktur, ~40–130 ms, tanpa OCR error
2. **OCR** (`Windows.Media.Ocr`, lokal) — untuk Electron, terminal, canvas, game
3. **Vision model** — screenshot hanya dikirim kalau aksi memang butuh (mis. Review Tampilan)

Capture memakai `BitBlt` (andal untuk Chromium/GPU) dengan fallback `PrintWindow`, dan kapsul layar dikecualikan dari tangkapan.

## 📥 Instalasi

Unduh dari [Releases](https://github.com/gnwancode/shortcut-ai/releases):

| Berkas | Kegunaan |
|---|---|
| `Shortcut.AI_2.1.0_x64-setup.exe` | Installer NSIS, per-user, tanpa admin |
| `shortcut-ai_2.1.0_x64-portable.zip` | Portable: ekstrak, jalankan `shortcut-ai.exe`. Berisi `portable.flag` sehingga data + kunci tersimpan di `.\data` (terenkripsi DPAPI), bukan Credential Manager global |
| `latest.json` + `.sig` | Manifest pembaruan bertanda tangan minisign |
| [Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2) | APK sideload untuk HP Android 12+ |

Build Windows **belum ditandatangani**. Saat pertama dijalankan, SmartScreen
dapat menampilkan **"Windows protected your PC"**:

1. Klik **More info**.
2. Klik **Run anyway**.

Verifikasi checksum SHA-256 di `SHA256SUMS.txt` sebelum menjalankan installer.
Kode sumber tersedia publik sehingga build bisa direproduksi sendiri.

## 🚀 Menjalankan

Prasyarat runtime: **Windows 10/11** dengan DirectX 12 (GPU atau WARP). Untuk build dari source: **Rust 1.95+** dan **Perl** (dipakai `openssl-src` saat kompilasi SQLCipher/OpenSSL vendored). NSIS diperlukan hanya untuk membuat installer.

```bat
start.bat
```

`start.bat` memakai `target\release\shortcut-ai.exe` bila ada, atau build release lebih dulu.

Manual:

```bash
cargo run --release -p shortcut-ai
cargo run --release -p shortcut-ai -- --settings
```

Development:

```bat
dev.bat
```

Pintasan bawaan: `Ctrl+Shift+Q` (clipboard) dan `Ctrl+Shift+S` (layar). Pintasan global bersifat eksklusif — ganti di Pengaturan jika bentrok. Data, pengaturan, riwayat, dan kredensial dari v1.x tetap dipakai (format folder `%USERPROFILE%\.shortcut-ai` tidak berubah).

## 📦 Build installer

Butuh [NSIS 3](https://nsis.sourceforge.io/) (`makensis` ada di `PATH`) dan Perl (lihat di atas):

```powershell
cargo build --release --locked -p shortcut-ai
New-Item -ItemType Directory -Force dist | Out-Null
makensis /DVERSION=2.1.0 installer\shortcut-ai.nsi
```

Hasil: `dist\Shortcut.AI_2.1.0_x64-setup.exe`. Installer memilih komponen **Desktop shortcut**
(opsional), menghentikan instance lama sebelum mengganti file, dan mempertahankan data saat update.

**Uninstall:** data pribadi dan kunci API tidak dihapus kecuali kamu memilih **Yes** pada dialog
uninstall interaktif, atau menjalankan `uninstall.exe /S /PURGE=1` (silent purge). Tanpa opsi itu,
`/S` mempertahankan data seperti update biasa.

Workflow `.github/workflows/release.yml` (tag `vX.Y.Z`) menjalankan test, build release,
membuat installer NSIS, menandatanganinya dengan kunci minisign (`TAURI_SIGNING_PRIVATE_KEY`),
menulis `latest.json`, portable zip, `SHA256SUMS.txt`, lalu mempublikasikan GitHub Release.

## 🔐 Keamanan

- **Tanpa server HTTP / WebView.** UI native Rust, tanpa konten web atau IPC.
- **Link output AI** hanya `http`, `https`, `mailto`; dibuka lewat shell OS, bukan child webview.
- **API key** di Windows Credential Manager (DPAPI), tidak pernah ditulis ke `config.json`; mode portable menyimpannya dalam `secrets.dat` DPAPI di folder data portable.
- **Riwayat terenkripsi SQLCipher** dengan kunci 256-bit acak yang disimpan di Credential Manager/DPAPI. Database plaintext lama dimigrasikan sekali secara otomatis dan salinan plaintext dihapus.
- **Pembaruan bertanda tangan**: manifest harus berasal dari GitHub Releases proyek, versi di trusted comment minisign harus cocok dengan manifest, installer diverifikasi penuh sebelum dijalankan senyap setelah konfirmasi pengguna.
- **Log** dibersihkan otomatis setelah 14 hari; teks layar/prompt tidak ditulis ke log.
- **Kapsul Layar on-demand**: tidak ada tangkapan background; tangkapan hanya saat pintasan; tidak ada network sampai aksi dipilih.
- **Denylist app** + deteksi field password UIA + penyamaran API key/bearer/email/kartu (Luhn) **pada teks**; gambar layar untuk aksi vision dikirim apa adanya.
- **Prompt injection**: konteks layar dibungkus `<screen_context>` dan ditandai sebagai data tidak tepercaya; tidak bisa memicu tool otomatis.
- **Pratinjau layar** disimpan terenkripsi DPAPI maksimal **24 jam**, lalu dihapus otomatis; tidak ikut ekspor Markdown.

## 💾 Data & migrasi

Semua di `~/.shortcut-ai` (override `SHORTCUT_AI_DATA`, nama lama `RIGHTCLICK_AI_DATA` masih dibaca):

| File | Kompatibilitas |
|---|---|
| `config.json` | Bentuk lama + field screen; API key tetap placeholder |
| `custom_prompts.json` | Prompt lama + 8 aksi layar + prompt kustom |
| `history.db` | SQLCipher terenkripsi; skema lama + `source/app/title/url` + `screen_thumbs`; plaintext lama otomatis dimigrasikan |
| `secrets.dat` | Hanya mode portable: peta kredensial terenkripsi DPAPI (menggantikan Credential Manager) |
| Credential Manager | Target `shortcut-ai` / `provider@shortcut-ai`; migrasi sekali dari `rightclick-ai` / Python |
| `keys.json` + `.encryption_key` | Fernet lama didekripsi sekali lalu dipindah ke vault |

Tidak perlu memasukkan ulang kunci API. Riwayat layar menyimpan teks + metadata; pratinjau terenkripsi 24 jam.

## 🧪 Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**83 test** mencakup deteksi konten, prompt, migrasi config/history, FTS (termasuk paginasi offset), escaping wildcard, Fernet asli, Credential Manager UTF-16, DPAPI, pratinjau 24 jam, retensi riwayat, parser streaming semua provider, system message Anthropic/Gemini, pembersihan kredensial, migrasi folder/credentials v1.0, enkripsi SQLCipher + migrasi plaintext + penolakan kunci salah, verifikasi tanda tangan & versi minisign, serta penempatan jendela multi-monitor/DPI.

Probe context engine:

```bash
cargo run -p shortcut-context --example probe -- --title Notepad
```

Detail teknis dan batasan: [docs/SCREEN_CONTEXT.md](docs/SCREEN_CONTEXT.md).

## 📱 Android (v1.2.2, sideload)

Bubble mengambang + MediaProjection + ML Kit OCR, tanpa Accessibility Service. Kode, batasan, dan cara build ada di [android/README.md](android/README.md). APK ditandatangani dan dipublikasikan lewat [release Android v1.2.2](https://github.com/gnwancode/shortcut-ai/releases/tag/android-v1.2.2).

## 📄 Lisensi

Kode sumber Shortcut AI dilisensikan di bawah **GNU General Public License v3.0 atau lebih baru** (`GPL-3.0-or-later`). Lihat [LICENSE](LICENSE).

Nama, logo, ikon, dan wordmark "Shortcut AI" adalah aset brand dan **tidak** diberikan lisensi merek oleh GPL. Build ulang boleh didistribusikan selama kode sumber tersedia dan lisensi dipertahankan.

Lisensi dependensi pihak ketiga: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
