# Kapsul Layar (Context Capsule) — desain & batasan

Dokumen ini menjelaskan cara Shortcut AI membaca window aktif, apa yang dikirim ke
model, dan di mana batasnya. Prinsip utamanya satu: **konteks hanya diambil saat
kamu memintanya, dan tidak ada yang dikirim sampai kamu memilih aksi.**

## Alur

```
Ctrl+Shift+S
   │
   ├─ foreground window (GetForegroundWindow)
   │     └─ pid, process name, title, URL (bila tersedia)
   │
   ├─ denylist / window milik Shortcut AI  ──► tolak, tampilkan alasan
   │
   ├─ UI Automation (≤ 500 node, ≤ 16.000 char, budget ~300 ms, wait cap ~900 ms per pass)
   │
   ├─ capture window (BitBlt → PrintWindow) ──► piksel di memori
   │
   ├─ OCR lokal (Windows.Media.Ocr) bila teks UIA < 200 char
   │     atau browser tidak mengekspos Document
   │
   ├─ penyamaran rahasia + pratinjau 320 px (JPEG q60)
   │
   └─ capsule: app, judul, sumber teks, preview, pratinjau
         │
         └─ pilih aksi ──► teks konteks (selalu)
                          └─ JPEG 1280 px q80 (hanya aksi vision)
```

Tidak ada timer, hook keyboard, atau capture di background. Menutup capsule
membuang sesi; tidak ada yang tersimpan kecuali kamu menjalankan aksi.

## Sumber teks

| Sumber | Kapan dipakai | Catatan |
|---|---|---|
| **UI Automation** | Default, hampir semua app native | Terstruktur (nama, role, value), tanpa salah baca OCR. ~40–130 ms. |
| **OCR** | UIA kosong/terlalu pendek, browser tanpa Document, Electron, terminal, canvas, game | Windows.Media.Ocr lokal; tidak ada network. Butuh language pack (Indonesia/Inggris sudah umum). |
| **Tidak ada teks** | App tanpa aksesibilitas dan OCR gagal | Capsule tetap bisa memakai screenshot untuk aksi vision. |

Chrome/Edge hanya mengekspos teks halaman lewat UIA saat window foreground dan
aksesibilitas renderer aktif. Karena itu Shortcut AI membaca UIA **sebelum**
capsule mengambil fokus: target di-restore/di-foreground-kan, pohon UIA diambil,
baru capsule ditampilkan. Query pertama sering hanya mengaktifkan accessibility
tree Chromium, jadi untuk browser ada satu pass kedua setelah 120 ms bila
`Document` belum ditemukan. Bila tetap tidak ada, OCR dipilih walaupun toolbarnya
menghasilkan beberapa ratus karakter — toolbarnya bukan isi halaman.

Konten digabung dengan metadata:

```
Aplikasi: chrome.exe (Chrome)
Judul: Rencana Proyek Q1 2027
URL: https://example.com/plan
<screen_context>
...teks window...
</screen_context>
```

`<screen_context>` ditandai sebagai **data tidak tepercaya** di system prompt.
Model tidak punya tool, jadi teks di layar tidak bisa memicu aksi otomatis.

## Capture

- **BitBlt** dari window DC adalah jalur utama. Ini yang bekerja untuk
  Chromium/Electron/GPU dan hampir semua app Win32.
- **PrintWindow(PW_RENDERFULLCONTENT)** adalah fallback. Untuk sebagian window
  GPU hasilnya kosong; karena itu BitBlt dicoba lebih dulu.
- **Capsule disembunyikan sebelum piksel diambil.** Screenshot, OCR, dan
  pratinjau tidak pernah memuat capsule itu sendiri atau kotak hitam di area
  tempat capsule berada.
- Ukuran window dibatasi 8.000 px per sisi; window lebih besar ditolak.
- Capsule memakai `WDA_EXCLUDEFROMCAPTURE`, jadi ia tidak pernah ikut
  memotret dirinya sendiri.
- Window minimized/tidak terlihat bisa menghasilkan gambar kosong. Konteks teks
  UIA tetap tersedia bila app mengeksposnya.

## Privasi

### Denylist

Default: KeePass/KeePassXC, 1Password, Bitwarden, LastPass, Dashlane, Enpass,
RoboForm, `logonui.exe`, `lockapp.exe`, `credentialui.exe`, `consent.exe`, dan
`mstsc.exe` (Remote Desktop). Nama proses dicocokkan case-insensitive, dengan
atau tanpa `.exe`. Daftar bisa ditambah di Pengaturan → Layar, dan tombol
"Jangan lihat app ini" di capsule menambahkan app yang sedang aktif.

### Penyamaran

Berjalan sebelum teks disimpan atau dikirim (hanya teks; screenshot untuk aksi
vision tidak disamarkan):

- API key / token: pola `sk-…`, `oc_sk_…`, `ghp_…`, `xoxb-…`, JWT, bearer
- Email
- Nomor kartu yang lolos **Luhn** (bukan semua angka 16 digit)
- Field password UIA tidak pernah diambil; nilainya diganti `[REDACTED]`

Penyamaran bersifat konservatif dan bisa dimatikan di Pengaturan. Untuk password
manager, denylist adalah lapisan pertama dan utama.

### Riwayat

Riwayat skema v3 menyimpan teks, aksi, provider/model, `source`, `app`, `title`,
`url`, dan waktu. Pratinjau disimpan terpisah di tabel `screen_thumbs`:

- dienkripsi **DPAPI** (per user Windows),
- hanya bila `store_screen_thumb` aktif,
- kedaluwarsa **24 jam**, dibersihkan saat startup dan tiap jam,
- tidak pernah ikut ekspor Markdown.

Screenshot penuh **tidak** disimpan; ia hanya hidup di memori selama sesi
capsule dan dibuang setelah aksi selesai.

## Vision

Aksi yang butuh piksel (mis. **Review Tampilan**) mengirim screenshot penuh
sebagai JPEG 1280 px q80. Aksi teks tidak pernah mengirim gambar. JPEG penuh
baru di-encode saat aksi vision dipilih, sehingga aksi teks tetap ~150–450 ms.

Model default di OpenCode Go adalah `claude-haiku-5-5` (vision, murah). Provider
lain memakai model vision masing-masing; Ollama tergantung model yang dipasang.

## Aksi

| Aksi | Butuh vision | Isi |
|---|---|---|
| Jelaskan Layar | tidak | Ringkasan konteks dan tujuan window |
| Ringkas Layar | tidak | Poin-poin penting |
| Cari Masalah | tidak | Error/gejala dan langkah perbaikan |
| Saran Tindakan | tidak | Saran aksi konkret |
| Buat Balasan | tidak | Draf balasan sesuai konteks |
| Review Tampilan | **ya** | Hierarki visual, kontras, spacing, aksesibilitas |
| Tanya Layar | opsional | Pertanyaan bebas; pengguna bisa meminta vision |

## Performa terukur (release, mesin pengembangan)

| App | Sumber | Waktu konteks |
|---|---|---|
| Notepad | UIA | 117–187 ms |
| Chrome | UIA halaman (foreground) | ±270 ms |
| Chrome | OCR fallback | ±383 ms |
| VS Code | OCR (Electron) | ±457 ms |
| Explorer | UIA | ±420 ms |

Angka ini termasuk foreground lookup, UIA, capture, penyamaran, pratinjau, dan
encode. Waktu model terpisah dan tergantung provider.

Reproduksi:

```bash
cargo run -p shortcut-context --example probe -- --title Notepad
cargo run -p shortcut-context --example probe -- --title Chrome --force-ocr
```

## Batasan yang diketahui

- **Bukan OCR sempurna.** Teks miring, font kecil, dan background ramai bisa
  salah baca. UIA selalu diutamakan bila tersedia.
- **App elevated.** Bila Shortcut AI tidak berjalan elevated, UIA ke app admin
  bisa ditolak. Capture biasanya tetap bekerja.
- **Game / canvas / video.** Tidak ada teks UIA; OCR hanya membaca teks yang
  terlihat, bukan isi internal.
- **Window tertutup/off-screen.** Bisa menghasilkan gambar kosong. Posisi
  multi-monitor dengan koordinat negatif didukung selama window terlihat.
- **Pintasan global bersifat eksklusif.** `Ctrl+Shift+S` adalah Save As di banyak
  app; ganti di Pengaturan bila bentrok. Pintasan layar divalidasi agar tidak sama
  dengan pintasan clipboard. Saat capsule sedang fokus, pintasan yang sama
  menutupnya; tombol **Coba lagi** membaca ulang window target tanpa perlu
  memindahkan fokus.
- **Satu window.** Tidak ada capture seluruh desktop, multi-window, atau
  riwayat layar berjalan.
- **Tidak ada klik otomatis.** Model hanya menghasilkan teks; tidak ada tool
  yang bisa menggerakkan mouse/keyboard.

## Kode

```
crates/context/src/foreground.rs   window, pid, title, URL
crates/context/src/uia.rs          UI Automation traversal
crates/context/src/capture.rs      BitBlt/PrintWindow + JPEG
crates/context/src/ocr.rs          Windows.Media.Ocr
crates/context/src/privacy.rs      denylist + penyamaran
crates/context/src/context.rs      orkestrasi + pilihan sumber teks
crates/context/src/model.rs        tipe data bersama
apps/desktop/src/capture.rs        orkestrasi capture + kirim ke core
apps/desktop/src/ui_screen.rs      UI kapsul layar native (egui)
```

Tes: `cargo test --workspace` (termasuk penyamaran nomor kartu (Luhn), denylist,
pemilihan OCR vs UIA, pratinjau, paginasi riwayat, batas baris SSE, dan
verifikasi tanda tangan update).
