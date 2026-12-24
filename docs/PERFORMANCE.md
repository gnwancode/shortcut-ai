# Performa

## Cara mengukur

```powershell
cargo build --release --locked -p shortcut-ai
powershell -ExecutionPolicy Bypass -File scripts\benchmark.ps1
```

Script menjalankan build release dengan `SHORTCUT_AI_DATA` sementara, mencatat waktu sampai
jendela Pengaturan siap, RSS/private memory setelah ~0,8 dtk, jumlah thread/handle, dan ukuran
binary. Jalankan beberapa kali; gunakan median.

## Baseline lokal (desktop pengembangan)

Diukur pada Windows 11, build release native v2.x, backend wgpu DX12:

| Metrik | Nilai |
|---|---|
| Ukuran `shortcut-ai.exe` | 13,7 MB (v2.1, termasuk SQLCipher + OpenSSL) |
| Startup → jendela Pengaturan | **0,93 dtk** (run hangat) · **1,23 dtk** (run dingin) pada v2.1 |
| RSS setelah jendela terbuka | 212,7 MB |
| Private memory | 508,6 MB (reservasi allocator GPU/DX12) |
| Thread / handle | 29–30 / ±620 |

Diukur dengan `scripts/benchmark.ps1` pada 24 Des 2026 untuk build release v2.1.0 di mesin
pengembangan (Windows 11, VM dengan GPU Intel + NVIDIA, backend wgpu DX12). RSS tetap
didominasi oleh inisialisasi perangkat wgpu/DX12; angka dapat berbeda antar mesin/driver.
Jalankan script di atas pada mesin target sebelum mengutip angka di materi rilis.

## Optimasi yang sudah diterapkan (v2.1)

- Chunk streaming di-coalesce ~30 fps (mengurangi render ulang markdown per token).
- Kapsul layar mengambil piksel sebelum jendela ditampilkan; OCR/redaksi berjalan di thread
  worker sementara kapsul menampilkan loading.
- Status provider, update, streaming, dan operasi clipboard tetap di luar UI thread.
- Sisa peluang optimasi: lazy-load font sistem, mengurangi fitur eframe yang tidak terpakai,
  memindahkan query/ekspor riwayat SQLite besar ke Tokio blocking task, dan profiling alokasi
  wgpu saat startup.
