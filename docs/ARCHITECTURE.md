# Arsitektur Shortcut AI (native)

## Proses tunggal

Desktop v2.x adalah satu executable Rust (`apps/desktop`) yang memuat:

- `shortcut-core` (`crates/core`) — konfigurasi, prompt, deteksi konten, riwayat SQLCipher + FTS5, Credential Manager/DPAPI, dan enam provider HTTP/SSE.
- `shortcut-context` (`crates/context`) — foreground window, UI Automation, capture GDI, OCR Windows, redaksi privasi.
- UI **egui/eframe 0.38** dengan backend **wgpu DirectX 12** (fallback WARP tersedia di Windows).

Tidak ada WebView, HTML/JS, server HTTP, atau IPC web.

## Jendela & event loop

- Root viewport eframe berukuran 1×1 dan tersembunyi; ia hanya ditampilkan sesaat bila belum ada child viewport, lalu disembunyikan lagi.
- Jendela Pengaturan, Popup, Hasil, dan Kapsul Layar adalah **immediate viewport** egui yang digambar di atas root.
- Event dari thread latar (clipboard, capture, provider, streaming, update, tray/hotkey) masuk lewat `std::sync::mpsc` (`apps/desktop/src/events.rs`); `events::send` memanggil `Context::request_repaint()`.
- Chunk streaming di-coalesce (~30 fps) agar markdown tidak dirender ulang tiap token.
- Hotkey global memakai `global-hotkey`; tray memakai `tray-icon`; clipboard memakai `arboard`; dialog file memakai `rfd`.
- Instance kedua memberi sinyal named event Windows (`Local\ShortcutAiShowSettings`) agar instance pertama membuka Pengaturan.

## Kapsul layar (urutan capture)

1. Hotkey `Ctrl+Shift+S` membaca jendela foreground target.
2. Semua jendela Shortcut AI (popup, kapsul, Result yang di-pin) disembunyikan sebelum capture; worker memfokuskan target, memanggil `DwmFlush`, lalu mengekstrak UIA.
3. Worker mengambil piksel target dengan BitBlt + fallback PrintWindow **sebelum** jendela apa pun ditampilkan.
4. Setelah piksel aman, event `ScreenCaptured` memunculkan kapsul mode loading; OCR/redaksi berjalan di latar.
5. `ScreenReady`/`ScreenError`/`ScreenDenied` memperbarui kapsul. `WDA_EXCLUDEFROMCAPTURE` tetap dipasang sebagai lapisan tambahan.

## Tema & font

- `apps/desktop/src/theme.rs` menyimpan palet `DARK` (slate lembut) dan `LIGHT`, dengan aksesor fungsi (`theme::bg()`, `theme::text()`, dst.).
- Font sistem **Segoe UI** (plus Consolas untuk monospace dan Segoe UI Emoji) dimuat dari `%WINDIR%\Fonts` dengan fallback font default egui.
- Preferensi `theme` (`dark` | `light` | `system`) ada di `Settings`; `system` mengikuti tema Windows dan diperbarui saat berubah.

## Penyimpanan rahasia & riwayat

- Profil normal: API key + kunci DB disimpan di Windows Credential Manager (`shortcut-ai` / `provider@shortcut-ai`, UTF-16LE).
- Mode portable (`portable.flag` di samping exe): data di `.\data`; rahasia di `secrets.dat` terenkripsi DPAPI; autostart, migrasi kredensial mesin, dan updater otomatis dinonaktifkan.
- `history.db` memakai **SQLCipher 4** (build vendored OpenSSL). Kunci 256-bit acak (hex) dibuat sekali dan disimpan di vault. Database plaintext lama dimigrasi via `sqlcipher_export`, diverifikasi, lalu file plaintext dihapus.
- Thumbnail layar (maks. 24 jam) dienkripsi DPAPI terpisah sebelum masuk SQLite.

## Update

1. `update::spawn_check` mengambil `latest.json` dari GitHub Releases dan mem-parse versi, catatan rilis, URL, dan signature.
2. URL wajib `https://github.com/.../releases/download/...` berakhiran `.exe`/`.msi`; trusted comment minisign harus memuat `version:` yang sama dengan manifest.
3. Pengguna melihat versi + catatan rilis dan harus menekan **Unduh & Pasang**.
4. Installer diunduh (maks. 200 MB), diverifikasi terhadap public key minisign yang tertanam, lalu batch terpisah menunggu aplikasi keluar sebelum menjalankan installer senyap (`/S` atau `msiexec /qn`).

## Uninstall

- Installer NSIS per-user memasang ke `%LOCALAPPDATA%\Shortcut AI`, membuat shortcut Start Menu dan (opsional) Desktop, serta mendaftarkan uninstaller.
- Uninstaller menghentikan aplikasi berjalan, menghapus file program dan autostart, tetapi **tidak** menghapus data pribadi/kunci kecuali pengguna memilih Yes atau memanggil `uninstall.exe /S /PURGE=1`.
- Purge menjalankan `shortcut-ai.exe --uninstall-cleanup` untuk menghapus kredensial melalui API yang sama dengan aplikasi, lalu folder data.
