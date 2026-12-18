# Pengelompok Foto per Orang

[![Donasi lewat Sociabuzz](https://img.shields.io/badge/Donasi-Sociabuzz-ff5c6c?style=for-the-badge)](https://sociabuzz.com/ewrofficial/tribe)

Aplikasi PC untuk merapikan foto berdasarkan orang di dalamnya. Pilih folder foto, aplikasi mencari wajah dan mengumpulkan wajah yang mirip ke dalam satu kartu. Kamu tinggal mengetik nama di tiap kartu, lalu foto disalin atau dipindahkan ke folder dengan nama orang itu.

Semuanya berjalan di komputermu sendiri. Tidak ada foto yang diunggah ke internet.

![Tampilan aplikasi](tampilan.png)

## Fitur

- **Nama bebas.** Ketik nama siapa saja di kartu wajah. Nama tersimpan dan muncul lagi sebagai pilihan. Daftar nama bisa ditambah, diganti, atau dihapus lewat **Kelola daftar nama**.
- **Wajah yang sudah diberi nama dikenali otomatis** pada pindaian berikutnya. Kartu yang terisi sendiri diberi tanda *dikenali otomatis*, dan namanya tetap bisa kamu ubah.
- **Foto berisi beberapa orang** bisa diatur dengan dua cara:
  - *Folder tiap orang* (bawaan): foto Budi dan Sari masuk ke folder Budi **dan** folder Sari.
  - *Satu folder bersama*: foto berisi 2 orang atau lebih masuk ke satu folder yang namanya bisa kamu tentukan.
- **Salin atau Pindahkan.** Saat memindahkan foto bersama, foto aslinya pindah ke folder orang pertama dan folder lain mendapat salinan.
- **Kembalikan.** Setiap salin atau pindah dicatat, jadi bisa dibatalkan satu langkah demi satu langkah.
- **Cepat saat dipindai ulang.** Hasil pindaian disimpan, jadi hanya foto baru atau yang berubah yang dibaca lagi.
- Folder hasil (folder nama orang) tidak ikut dipindai ulang, jadi foto tidak terhitung dua kali.

## Cara pakai

1. Klik **Pilih folder**, lalu **Mulai pindai**.
2. Ketik nama di kotak tiap kartu lalu tekan Enter, atau pilih nama yang sudah ada. Klik **Lihat wajah** untuk memastikan isinya orang yang sama.
3. Cek **Folder tujuan** dan pilihan foto berisi beberapa orang di **Pengaturan**.
4. Klik **Salin** atau **Pindahkan**. Kalau ada yang salah, klik **Kembalikan**.

Kartu yang dibiarkan kosong tidak diproses. Kelompok dengan kurang dari 3 wajah disembunyikan supaya daftar tidak penuh orang yang hanya lewat.

## Pasang

Butuh Windows dan Python 3.11 atau lebih baru.

```
pip install insightface onnxruntime-gpu opencv-python pillow numpy customtkinter
python app.py
```

- Untuk kartu grafis NVIDIA, pasang juga library CUDA dari pip (`nvidia-cuda-runtime`, `nvidia-cublas`, `nvidia-cudnn-cu13`, `nvidia-cuda-nvrtc`). Aplikasi menambahkan foldernya ke PATH sendiri.
- Tanpa kartu grafis NVIDIA, pakai `onnxruntime` biasa sebagai ganti `onnxruntime-gpu`. Hasilnya sama, hanya lebih lambat.
- Saat pertama dijalankan, insightface mengunduh model wajah `buffalo_l` (sekitar 280 MB).

## File yang dibuat aplikasi

File ini berisi data pribadi dan tidak ikut diunggah ke GitHub (lihat `.gitignore`):

| File | Isi |
|---|---|
| `cache_wajah.pkl` | Hasil pindaian wajah per foto |
| `orang.pkl` | Daftar nama, contoh wajah tiap nama, dan pengaturan |
| `riwayat_salin.json` | Catatan salin/pindah untuk tombol Kembalikan |

## Tes

```
python tes.py
```

Menguji aturan folder, pengenalan nama, salin/pindah ke beberapa folder, dan Kembalikan (termasuk riwayat versi lama). Tes hanya memakai folder sementara.

## Batasan

- Hanya untuk PC (Windows). Belum ada versi HP.
- Foto yang dibaca: `.jpg`, `.jpeg`, `.png`, `.webp`. Video belum.
- Pengelompokan wajah tidak selalu sempurna. Satu orang bisa terpecah ke beberapa kartu (misalnya foto masa kecil dan dewasa); beri saja nama yang sama di kartu-kartu itu.
