# Pengelompok Foto per Orang

[![Donasi lewat Sociabuzz](https://img.shields.io/badge/Donasi-Sociabuzz-ff5c6c?style=for-the-badge)](https://sociabuzz.com/ewrofficial/tribe)
[![Download](https://img.shields.io/github/v/release/EEDTAN/pengelompok-wajah?label=Download&style=for-the-badge&color=5B21D6)](https://github.com/EEDTAN/pengelompok-wajah/releases/latest)

Aplikasi Windows untuk merapikan foto berdasarkan orang di dalamnya. Pilih folder foto, lalu aplikasi mencari wajah dan mengumpulkan wajah yang mirip ke satu kartu. Kamu tinggal mengetik nama di tiap kartu, dan fotonya disalin atau dipindahkan ke folder bernama orang itu.

Semua proses berjalan di laptop atau PC-mu sendiri. Foto tidak pernah diunggah ke internet.

![Tampilan aplikasi](tampilan.png)

---

## Download

Ada dua versi. Hasil pengelompokannya sama persis, yang berbeda hanya kecepatan dan ukurannya.

| | **Versi Biasa (CPU)** | **Versi Kartu Grafis (GPU)** |
|---|---|---|
| File | [PengelompokFoto-1.2.0-CPU-Setup.exe](https://github.com/EEDTAN/pengelompok-wajah/releases/latest/download/PengelompokFoto-1.2.0-CPU-Setup.exe) | [PengelompokFoto-1.2.0-GPU-Setup.exe](https://github.com/EEDTAN/pengelompok-wajah/releases/latest/download/PengelompokFoto-1.2.0-GPU-Setup.exe) |
| Ukuran download | ± 90 MB | ± 980 MB |
| Ruang setelah dipasang | ± 340 MB | ± 1,8 GB |
| Bisa dipakai di | semua laptop/PC Windows 10 dan 11 (64-bit) | hanya laptop/PC dengan kartu grafis **NVIDIA** |
| Kecepatan memindai | normal | kira-kira 3–5 kali lebih cepat |

Semua file ada di halaman [Releases](https://github.com/EEDTAN/pengelompok-wajah/releases/latest).

### Saya pilih yang mana?

- **Kalau ragu, pilih Versi Biasa (CPU).** Versi ini jalan di semua laptop.
- Pilih **Versi Kartu Grafis** hanya kalau laptopmu punya kartu grafis NVIDIA dan kamu sering memindai ribuan foto.

**Cara cek apakah laptopmu punya kartu grafis NVIDIA:**
1. Tekan `Ctrl + Shift + Esc` untuk membuka **Task Manager**.
2. Klik tab **Performance** (ikon grafik di kiri).
3. Lihat daftar di kiri. Kalau ada **GPU** yang namanya berisi **NVIDIA** (misalnya *NVIDIA GeForce RTX 2050*), laptopmu bisa memakai Versi Kartu Grafis.

Kalau versi GPU dipasang di laptop tanpa kartu NVIDIA, aplikasinya tetap jalan, tapi memakai prosesor (sama lambatnya dengan versi biasa). Jadi tidak ada ruginya selain ukuran file yang besar.

---

## Cara memasang

1. Download salah satu file `Setup.exe` di atas.
2. Buka file yang sudah didownload (biasanya ada di folder **Downloads**).
3. **Kalau muncul layar biru "Windows protected your PC":**
   klik tulisan **More info**, lalu klik tombol **Run anyway**.
   Peringatan ini muncul karena aplikasinya baru dan belum punya sertifikat berbayar dari Microsoft, bukan karena berbahaya. Kode lengkapnya bisa dilihat di repo ini.
4. Jendela pemasangan muncul (berbahasa Inggris). Ikuti langkahnya:
   - **Select Destination Location**: biarkan saja, klik **Next**.
   - **Select Additional Tasks**: pilihan **Create a desktop shortcut** sudah tercentang (hilangkan centangnya kalau tidak mau ikon di Desktop), lalu klik **Next**.
   - **Ready to Install**: klik **Install**.
   - **Completing**: klik **Finish**. Aplikasinya langsung terbuka.
5. Selanjutnya aplikasi bisa dibuka dari ikon **Pengelompok Foto** di Desktop atau di menu Start.

Pemasangan tidak butuh izin administrator dan tidak perlu restart.

**Pindah versi** (misalnya dari CPU ke GPU): cukup pasang versi yang baru. Versi lama otomatis tergantikan, dan nama serta data pindaianmu tetap ada.

---

## Pembaruan otomatis

Mulai versi 1.1.0, setiap kali dibuka, aplikasi mengecek apakah ada versi baru di GitHub.

- **Tidak ada internet atau tidak ada versi baru:** tidak muncul apa-apa, aplikasi langsung bisa dipakai.
- **Ada versi baru:** muncul jendela **Pembaruan tersedia** yang berisi nomor versi baru, ukuran unduhan, dan daftar **Yang baru**.
  - Klik **Perbarui sekarang**: installer versi baru diunduh (ada progress bar), diperiksa supaya tidak rusak, lalu dipasang. Aplikasi menutup sendiri dan terbuka lagi dalam versi baru. Nama dan data pindaianmu tetap ada.
  - Klik **Nanti**: jendelanya ditutup dan aplikasi dipakai seperti biasa. Tawaran ini muncul lagi saat aplikasi dibuka berikutnya.
- Versi CPU diperbarui dengan versi CPU, versi GPU dengan versi GPU.

![Jendela pembaruan](pembaruan.png)

> Pengguna versi 1.0.0: versi itu belum punya pembaruan otomatis. Download dan pasang versi terbaru sekali secara manual. Setelah itu, pembaruan berikutnya otomatis.

---

## Pemakaian pertama: model wajah diunduh sekali

Saat pertama kali klik **Mulai pindai**, aplikasi mengunduh **model wajah** sekitar 290 MB. Model wajah adalah "otak" yang mengenali wajah. Di bagian bawah jendela terlihat tulisan *"Mengunduh model wajah (hanya sekali)"* beserta progress bar.

- Butuh internet **hanya untuk unduhan pertama ini**, biasanya 1–3 menit. Setelah itu aplikasi bisa dipakai tanpa internet.
- Kalau internet putus, klik **Mulai pindai** lagi untuk mengulang.
- Model disimpan di `C:\Users\<nama kamu>\.insightface\models\buffalo_l`.

---

## Cara memakai

1. **Pilih folder.** Klik **Pilih folder** di kotak ungu, lalu pilih folder berisi foto. **Semua folder di dalamnya ikut dipindai sampai yang paling dalam**, termasuk folder nama orang hasil salinan sebelumnya. Foto kembar (nama dan ukuran file sama, misalnya salinan di folder tiap orang) hanya dihitung sekali.
2. **Pindai.** Klik **Mulai pindai** dan tunggu progress bar penuh. Pindaian pertama paling lama. Pindaian berikutnya di folder yang sama jauh lebih cepat karena hanya foto baru yang dibaca.
3. **Beri nama.** Tiap kartu berisi satu orang. Ketik namanya di kotak kartu, lalu tekan **Enter**. Kamu juga bisa memilih nama yang sudah ada dari panah ▾.
   - Klik foto bulat atau **Lihat wajah** untuk memastikan isinya memang orang yang sama.
   - Kartu yang dibiarkan kosong tidak diproses.
   - Satu orang bisa muncul di beberapa kartu (misalnya foto waktu kecil dan sekarang). Beri saja nama yang sama.
4. **Atur tujuan.** Di **Pengaturan**, cek **Folder tujuan** (bawaannya sama dengan folder yang dipindai). Lalu pilih aturan untuk foto berisi beberapa orang:
   - **Folder tiap orang**: foto Budi dan Sari masuk ke folder *Budi* **dan** folder *Sari*.
   - **Satu folder bersama**: foto berisi 2 orang atau lebih masuk ke satu folder, dan namanya bisa kamu ketik sendiri.
5. **Proses.** Klik **Salin** (foto asli tetap di tempatnya) atau **Pindahkan** (foto asli dipindah).
6. **Salah? Klik Kembalikan.** Proses terakhir dibatalkan dan foto kembali seperti semula. Bisa diklik berkali-kali untuk mundur beberapa langkah.

**Lain kali lebih cepat:** wajah yang sudah pernah diberi nama akan **dikenali otomatis** di pindaian berikutnya. Kartunya terisi sendiri dengan tanda hijau *dikenali otomatis*, dan namanya tetap bisa kamu ganti.

**Kelola daftar nama** (kanan atas) dipakai untuk menambah, mengganti, atau menghapus nama.

---

## Susun folder sendiri (tab 2)

Tab ini boleh dilewati. Kalau tidak dipakai, setiap orang tetap mendapat foldernya sendiri.

Tab ini berguna kalau kamu ingin folder per keluarga. Misalnya ada foto Edo bersama istri dan anaknya. Tanpa susunan, foto itu disalin 3 kali ke folder Edo, Istri Edo, dan Anak Edo. Dengan susunan, foto itu cukup masuk sekali ke folder **Keluarga Edo**.

![Tab Susun folder](susun-folder.png)

1. Beri nama wajah dulu di tab **1. Beri nama**, lalu buka tab **2. Susun folder**.
2. Klik **+ Folder baru**, lalu ketik nama foldernya, misalnya *Keluarga Besar*.
3. Klik **+ Folder di dalamnya** untuk membuat folder di dalam folder, misalnya *Keluarga Edo* di dalam *Keluarga Besar*. Folder bisa bertingkat sedalam yang kamu mau.
4. Di **Siapa yang masuk ke sini?**, centang orang-orangnya, misalnya Edo, Istri Edo, dan Anak Edo.
5. Pilih isi foldernya:
   - **Campur jadi satu**: semua foto masuk ke satu folder, dan foto bersama hanya disalin sekali.
   - **Pisah per orang**: di dalam folder itu tiap orang punya folder sendiri, misalnya *Keluarga Kandung\Mama* dan *Keluarga Kandung\Papa*.
6. Kolom **Hasilnya nanti** menampilkan susunan akhir, jumlah foto di setiap folder, dan berapa foto dobel yang tidak jadi disalin.
7. Klik **Salin** atau **Pindahkan** seperti biasa.

Susunan ini disimpan dan dipakai lagi di pindaian berikutnya. Kalau ada foto berisi orang dari dua folder berbeda (misalnya Edo bersama Mama), foto itu masuk ke kedua folder supaya tidak hilang dari salah satunya.

---

## Pertanyaan umum

**Apakah fotoku dikirim ke internet?**
Tidak. Internet hanya dipakai sekali untuk mengunduh model wajah. Semua foto diproses di laptopmu.

**Apakah foto yang dipindai berubah?**
Tidak. Foto hanya dibaca. Foto baru disalin atau dipindah setelah kamu klik **Salin** atau **Pindahkan**, dan itu pun bisa dibatalkan dengan **Kembalikan**.

**Foto apa saja yang dibaca?**
`.jpg`, `.jpeg`, `.png`, dan `.webp`. Video belum didukung.

**Kenapa ada wajah yang tidak muncul?**
Wajah yang terlalu kecil, buram, atau menyamping dilewati supaya pengelompokannya tidak salah. Kelompok dengan kurang dari 3 wajah juga disembunyikan, supaya daftar tidak penuh orang yang hanya lewat di foto.

**Di mana data aplikasi disimpan?**
Di `C:\Users\<nama kamu>\AppData\Local\PengelompokFoto`:

| File | Isi |
|---|---|
| `cache_wajah.pkl` | hasil pindaian wajah, supaya pindai ulang lebih cepat |
| `orang.pkl` | daftar nama, contoh wajah tiap nama, dan pengaturan |
| `riwayat_salin.json` | catatan salin/pindah untuk tombol Kembalikan |

**Cara uninstall?**
Buka **Settings → Apps → Installed apps**, cari **Pengelompok Foto**, lalu klik **⋯ → Uninstall**. Foto dan folder hasilmu tidak ikut terhapus. Kalau ingin bersih total, hapus juga folder `AppData\Local\PengelompokFoto` dan `.insightface` di atas.

---

## Lisensi model wajah

Aplikasi ini memakai model wajah **buffalo_l** dari [InsightFace](https://github.com/deepinsight/insightface). Pembuatnya hanya mengizinkan model ini untuk **riset dan pemakaian non-komersial**. Karena itu modelnya tidak dimasukkan ke installer, melainkan diunduh langsung dari rilis resmi InsightFace saat pertama dipakai.

Aplikasi ini gratis. Jangan menjual aplikasi ini atau memakainya untuk layanan berbayar tanpa izin lisensi dari InsightFace.

---

## Untuk pengembang

Menjalankan dari kode (butuh Python 3.11+):

```
pip install insightface onnxruntime opencv-python pillow numpy customtkinter
python app.py
```

Untuk GPU, ganti `onnxruntime` dengan `onnxruntime-gpu` dan pasang `nvidia-cuda-runtime nvidia-cublas nvidia-cudnn-cu13 nvidia-cuda-nvrtc`.

Tes: `python tes.py` (menguji aturan folder, pengenalan nama, salin/pindah, dan Kembalikan di folder sementara).

Membangun installer (butuh `pyinstaller` dan [Inno Setup 6](https://jrsoftware.org/isinfo.php)):

```
python bangun.py
```

Versi CPU atau GPU dipilih otomatis dari `onnxruntime` yang terpasang di Python tersebut. Hasilnya ada di folder `rilis\`. Ikon dibuat dengan `python buat_ikon.py`.
