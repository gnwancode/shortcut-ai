# Audit — shortcutAI v0.2.0 (baseline Python + Electron)

Tanggal: 2026-12-05 · Branch: `rust-rewrite` · Commit baseline: `32f0f66`

## Metrik terukur (sebelum rewrite)

| Metrik | Hasil | Metode |
|---|---|---|
| Import backend Python (cold) | 5.4 s | `python -c "import main"` |
| RSS proses backend | 121.7 MB (private 109.3 MB) | `Get-Process` |
| Ambil foreground PID per hotkey | 369–457 ms | 3× PowerShell `EncodedCommand` |
| `backend/venv` | 102.8 MB | ukuran folder |
| `electron/node_modules` | 291.8 MB | ukuran folder |
| Test suite | 28 passed (5.1 s) | `pytest backend/tests` |

## Temuan

### Tinggi

1. **Child window mewarisi preload bridge** — `electron/main.js` tidak memasang
   `setWindowOpenHandler`. Link `target="_blank"` dari output AI membuka jendela
   baru yang mewarisi `preload.js`, sehingga halaman eksternal dapat memanggil
   `window.rightClickAI.*` (`executeAction`, `saveFileDialog`, clipboard).
2. **XSS via skema URL pada markdown** — `result.js::renderMarkdown` meng-escape
   HTML lalu menyisipkan `href` apa adanya; `[x](javascript:...)` dari output
   model dapat dieksekusi saat diklik.
3. **Tidak ada CSP** di `popup.html`, `result.html`, `settings.html`.
4. **XSS via innerHTML** — `popup.js::renderActions` menyisipkan
   `name`/`icon`/`description` prompt dengan `innerHTML`.
5. **Permukaan HTTP lokal** — `backend/main.py`:
   - CORS `allow_origins=["*"]` (regresi dari `["null"]`).
   - Token disimpan di `~/.rightclick-ai/auth_token` (dibaca proses lokal mana pun).
   - `/docs` dan `/openapi.json` **tidak terautentikasi** (diverifikasi: 200 tanpa
     token; `/api/settings` 403). Klaim README bahwa docs butuh token salah.

### Sedang

6. **Auto-paste tidak pernah menyalin hasil** — `result.js` memanggil
   `pasteToActiveWindow()` tanpa menulis hasil ke clipboard lebih dulu, sehingga
   yang di-paste adalah isi clipboard lama (teks sumber).
7. **Deteksi konten false positive** — prosa ber-indentasi diklasifikasi `code`
   (diverifikasi), aksi teks hilang dari popup.
8. **Re-run History memakai potongan 500 karakter** — `save_interaction` menyimpan
   `content_preview[:500]`, tombol Re-run mengirim nilai itu sebagai konten.
9. **Cancel streaming tidak membatalkan request provider** — token tetap terbakar.
10. **Render markdown tiap chunk = O(N²)** — stutter pada jawaban panjang.
11. **API key fallback Fernet menyimpan kunci di folder yang sama** dengan
    ciphertext (`~/.rightclick-ai/.encryption_key` + `keys.json`).
12. **`config.json` ditulis non-atomik** — crash saat write dapat mengorupsi config.
13. **Pencarian history** memakai `LIKE` tanpa escape `%`/`_`, tanpa FTS.

### Rendah

14. Perbandingan token tidak constant-time (`!=`).
15. Bucket rate-limiter tidak pernah dibersihkan (pertumbuhan memori).
16. `_RATE_LIMITED_ROUTES` dibangun ulang setiap request.
17. Path first-launch mengabaikan `RIGHTCLICK_AI_DATA` (`main.js:168`).
18. Versi `0.2.0` hardcoded di 4 tempat.
19. `requirements.txt` mencampur dependensi test.
20. Test rate-limit tidak menguji rate limit (`test_api.py:199`).
21. Test mem-patoki `sys.modules` global (`test_actions.py:15-18`).
22. Test integrasi menjalankan server uvicorn nyata (rawan port conflict).
23. Tidak ada packaging (electron-builder tidak terpasang) dan tidak ada CI.

## Perbaikan yang ditargetkan pada rewrite Rust + Tauri

| Temuan | Rencana |
|---|---|
| 1–4 | Hapus server HTTP, CSP ketat, whitelist skema `http/https/mailto`, render via `textContent`, navigasi eksternal lewat `ShellExecuteW` tervalidasi |
| 5 | Hilang seluruhnya: IPC Tauri, tanpa listener TCP, tanpa token file, tanpa CORS |
| 6 | `paste_text(text)` menulis clipboard lalu `SendInput` Ctrl+V ke window target |
| 7 | Skoring deteksi baru: sinyal struktural wajib + ambang lebih tinggi |
| 8 | Kolom `content` penuh + migrasi `content = content_preview` untuk baris lama |
| 9 | `CancellationToken` per request; drop response menutup koneksi provider |
| 10 | Throttle render (`requestAnimationFrame`, ~30 fps) + render final saat selesai |
| 11 | Migrasi otomatis ke Windows Credential Manager (DPAPI); Fernet hanya dibaca sekali |
| 12 | Tulis atomik: temp file + `fsync` + `rename` |
| 13 | FTS5 + escape query, fallback LIKE yang di-escape |
| 14–22 | Selesai oleh arsitektur baru / test Rust |
| 23 | `cargo tauri build` (NSIS + MSI) + GitHub Actions |

## Hasil rewrite (terukur)

| Metrik | Baseline | Rust + Tauri |
|---|---|---|
| Proses aplikasi | 121.7 MB (Python saja) | 27.8–29 MB |
| WebView2 | Chromium Electron (tidak diukur) | 294–380 MB (1–2 renderer) |
| Startup → tray siap | 5.4 s (import) | 0.51 s warm · 0.72 s first run |
| Hotkey → popup | 369–457 ms (PowerShell) + popup | 12–20 ms (release: 24.6 ms termasuk capture clipboard) |
| Binary | 103 MB venv + 292 MB node_modules | 6.07 MB |
| Installer | — | 2.32 MB (NSIS) · 3.90 MB (MSI) |
| Test | 28 (Python) | 45 (Rust, termasuk wire-level provider + Credential Manager) |

Verifikasi end-to-end pada build release: clipboard Windows asli → popup →
deteksi "Kode" → 3 aksi; streaming Ollama (server tiruan) → render markdown →
riwayat tersimpan; semua halaman webview tanpa exception (CDP).

Catatan: total RAM tetap didominasi WebView2 (runtime Chromium OS, sama seperti
Electron). Keunggulan utama: startup ±10×, distribusi ±65× lebih kecil, proses
Python 122 MB hilang, hotkey 20–30× lebih responsif, dan permukaan serangan HTTP
lokal hilang sepenuhnya.

