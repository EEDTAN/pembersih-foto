# Pengelompok Foto per Orang

[![Donasi lewat Sociabuzz](https://img.shields.io/badge/Donasi-Sociabuzz-ff5c6c?style=for-the-badge)](https://sociabuzz.com/ewrofficial/tribe)
[![Download](https://img.shields.io/github/v/release/EEDTAN/pengelompok-wajah?label=Download&style=for-the-badge&color=5B21D6)](https://github.com/EEDTAN/pengelompok-wajah/releases/latest)

Aplikasi Windows untuk merapikan foto berdasarkan orang di dalamnya. Pilih folder foto, lalu aplikasi mencari wajah dan mengumpulkan wajah yang mirip ke satu kartu. Kamu tinggal mengetik nama di tiap kartu, menyusun folder sendiri (boleh bertingkat, misalnya *Keluarga Besar\Keluarga Edo*), lalu fotonya disalin atau dipindahkan ke folder itu.

Semua proses berjalan di laptop atau PC-mu sendiri. Foto tidak pernah diunggah ke internet.

Mulai versi 1.4.0, aplikasi ini ditulis ulang dengan **Rust**. Tampilannya sama, tapi jauh lebih ringan: klik, centang, dan membuat folder langsung terasa, dan installer versi biasa sekarang hanya sekitar 11 MB. Versi 1.5.0 menambahkan gerak-gerak kecil yang halus: tombol, tab, kotak centang, dan folder baru bergerak pelan, dan setelah menyalin muncul pemberitahuan kecil yang hilang sendiri. Versi 1.6.0 menjalankan Salin, Pindahkan, dan Kembalikan di belakang layar dengan layar proses penuh: ada kemajuan, foto yang sedang diproses, perkiraan sisa waktu, dan tombol Batal. Aplikasi tidak lagi menjadi "Not Responding". Versi 1.7.0 menambahkan layar depan dengan dua pilihan: mengelompokkan foto per wajah seperti biasa, atau **memilih dan memindahkan foto dan video sendiri** ke folder mana saja di PC.

![Tampilan aplikasi](tampilan.png)

---

## Download

Ada dua versi. Hasil pengelompokannya sama persis, yang berbeda hanya kecepatan dan ukurannya.

| | **Versi Biasa (CPU)** | **Versi Kartu Grafis (GPU)** |
|---|---|---|
| File | [PengelompokFoto-1.9.2-CPU-Setup.exe](https://github.com/EEDTAN/pengelompok-wajah/releases/latest/download/PengelompokFoto-1.9.2-CPU-Setup.exe) | [PengelompokFoto-1.9.2-GPU-Setup.exe](https://github.com/EEDTAN/pengelompok-wajah/releases/latest/download/PengelompokFoto-1.9.2-GPU-Setup.exe) |
| Ukuran download | ± 11 MB | ± 870 MB |
| Ruang setelah dipasang | ± 35 MB | ± 1,4 GB |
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
>
> Pengguna versi 1.1.0 sampai 1.3.0: cukup klik **Perbarui sekarang**. Daftar nama dan susunan foldermu ikut pindah ke versi Rust. Hanya hasil pindaian lama yang tidak terbawa, jadi pindaian pertama setelah pembaruan akan selama memindai dari nol. Pindaian berikutnya kembali cepat.

---

## Pemakaian pertama: model wajah diunduh sekali

Saat pertama kali klik **Mulai pindai**, aplikasi mengunduh **model wajah** sekitar 290 MB. Model wajah adalah "otak" yang mengenali wajah. Di bagian bawah jendela terlihat tulisan *"Mengunduh model wajah (hanya sekali)"* beserta progress bar.

- Butuh internet **hanya untuk unduhan pertama ini**, biasanya 1–3 menit. Setelah itu aplikasi bisa dipakai tanpa internet.
- Kalau internet putus, klik **Mulai pindai** lagi untuk mengulang.
- Model disimpan di `C:\Users\<nama kamu>\.insightface\models\buffalo_l`.

---

## Cara memakai

Saat dibuka, aplikasi menampilkan layar depan dengan tiga kartu. Klik **Kelompokkan per wajah** untuk cara di bawah ini, **Pilih & pindahkan sendiri** untuk memilih foto satu per satu (caranya ada di [bagian ini](#pilih--pindahkan-sendiri)), atau **Bersihkan foto mirip** untuk membuang foto yang hampir sama (caranya ada di [bagian ini](#bersihkan-foto-mirip)). Tautan **← Beranda** di kiri atas membawamu kembali ke layar depan.

![Layar depan](beranda.png)

1. **Pilih folder.** Klik **Pilih folder** di kotak ungu, lalu pilih folder berisi foto. **Semua folder di dalamnya ikut dipindai sampai yang paling dalam**, termasuk folder nama orang hasil salinan sebelumnya. Foto kembar (nama dan ukuran file sama, misalnya salinan di folder tiap orang) hanya dihitung sekali. Salinan yang diberi nomor oleh aplikasi, misalnya `IMG_1234 (2).jpg`, juga dikenali sebagai kembar kalau ukurannya sama.
2. **Pindai.** Klik **Mulai pindai** dan tunggu progress bar penuh. Pindaian pertama paling lama. Pindaian berikutnya di folder yang sama jauh lebih cepat karena hanya foto baru yang dibaca.
3. **Beri nama.** Tiap kartu berisi satu orang. Ketik namanya di kotak kartu, lalu tekan **Enter**. Kamu juga bisa memilih nama yang sudah ada dari panah ▾.
   - Klik foto bulat atau **Lihat wajah** untuk memastikan isinya memang orang yang sama.
   - Kartu yang dibiarkan kosong tidak diproses.
   - Satu orang bisa muncul di beberapa kartu (misalnya foto waktu kecil dan sekarang). Beri saja nama yang sama.
4. **Susun folder.** Buka tab **2. Susun folder** dan buat folder tujuannya. Caranya ada di bagian berikut.
5. **Proses.** Klik **Salin** (foto asli tetap di tempatnya) atau **Pindahkan** (foto asli dipindah).
6. **Salah? Klik Kembalikan.** Proses terakhir dibatalkan dan foto kembali seperti semula. Bisa diklik berkali-kali untuk mundur beberapa langkah.

**Lain kali lebih cepat:** wajah yang sudah pernah diberi nama akan **dikenali otomatis** di pindaian berikutnya. Kartunya terisi sendiri dengan tanda hijau *dikenali otomatis*, dan namanya tetap bisa kamu ganti.

**Kelola daftar nama** (kanan atas) dipakai untuk menambah, mengganti, atau menghapus nama.

---

## Susun folder sendiri (tab 2)

Mulai versi 1.3.0, folder tidak dibuat otomatis lagi. Kamu sendiri yang menentukan foldernya, dan **foto hanya disalin ke folder yang kamu buat**. Orang yang belum dimasukkan ke folder mana pun tidak disalin, dan namanya tampil di kotak kuning **Tidak disalin**.

![Tab Susun folder](susun-folder.png)

1. Beri nama wajah dulu di tab **1. Beri nama**, lalu buka tab **2. Susun folder**.
2. Di kolom **Susunan folder**, klik **+ Buat folder baru** lalu ketik namanya, misalnya *Keluarga Besar*.
3. Klik sebuah folder. Muncul kotak **+ Buat folder di …** untuk folder itu **dan untuk setiap folder di atasnya**, masing-masing di ujung isi foldernya. Jadi kalau kamu sedang di *Keluarga Besar\Keluarga Edo* dan ingin membuat *Keluarga Rina* di *Keluarga Besar*, langsung klik **+ Buat folder di Keluarga Besar** tanpa perlu klik folder induknya dulu. Folder bisa bertingkat sedalam yang kamu mau.
4. Di kolom **Atur folder**, ganti nama folder atau klik **Hapus**. Di **Siapa yang masuk ke sini?**, centang orang-orangnya, misalnya Edo, Istri Edo, dan Anak Edo. Daftar ini hanya berisi nama yang kamu tulis di kartu tab 1 dan **belum punya folder**. Nama yang sudah dicentang di folder lain disembunyikan supaya daftarnya makin pendek; klik folder tempat nama itu berada untuk melihat atau melepas centangnya. Satu folder per orang sudah cukup, karena foto bersama (misalnya kamu dengan Mama) otomatis disalin ke folder setiap orang di foto itu. Nama yang tercentang tapi tidak ada di pindaian sekarang tampil dengan keterangan *tidak ada di pindaian ini*.
   - Satu folder berisi beberapa orang: foto mereka bersama **hanya disalin sekali** ke folder itu, tidak dobel.
   - Ingin tiap orang punya folder sendiri? Klik **⚡ Pecah jadi folder per orang**. Isi folder itu langsung dibuatkan subfolder per orang, misalnya *Keluarga Kandung\Mama* dan *Keluarga Kandung\Papa*.
5. Kolom **Hasilnya nanti** menampilkan:
   - **Folder tujuan (akar)** dengan jalur lengkap. Klik **Ganti** untuk memilih tempat lain. Bawaannya sama dengan folder yang dipindai.
   - Susunan folder akhir beserta jumlah foto di tiap folder. Folder yang sedang kamu atur diberi warna.
   - **Contoh foto** yang akan masuk ke folder yang dipilih. Klik fotonya untuk membuka.
   - Jumlah foto yang akan disalin dan berapa foto dobel yang dihemat.
6. Klik **Salin** atau **Pindahkan** di kotak kiri.

Mulai versi 1.6.0, susunan ini hanya berlaku selama aplikasi terbuka. Setiap aplikasi dibuka lagi, dan setiap kali kamu memindai folder foto yang berbeda, daftar folder mulai kosong (memindai ulang folder yang sama tidak mengosongkannya), jadi kamu tidak perlu menghapus folder lama satu per satu. Nama wajah tetap diingat. Kalau ada foto berisi orang dari dua folder berbeda (misalnya Edo bersama Mama), foto itu masuk ke kedua folder supaya tidak hilang dari salah satunya.

> Pengguna versi lama: susunan yang dulu memakai pilihan **Pisah per orang** otomatis diubah menjadi subfolder per orang, jadi hasilnya tetap sama. Kalau dulu kamu tidak memakai tab ini, buat foldernya dulu sebelum klik Salin.

---

## Pilih & pindahkan sendiri

Mulai versi 1.7.0. Cara ini tidak memakai pengenalan wajah, jadi foto langsung tampil tanpa menunggu pindaian. Cocok untuk merapikan banyak foto dan video ke folder pilihanmu sendiri.

1. Di layar depan, klik **Pilih & pindahkan sendiri**, lalu klik **Buka folder foto**. Semua foto dan video di folder itu, termasuk di subfoldernya, tampil per bulan. Bulannya diambil dari tanggal pemotretan yang tersimpan di foto. Kalau tanggal itu tidak ada, dipakai tanggal file. Mulai versi 1.7.2, daftar langsung tampil walaupun isinya puluhan ribu file. Tanggal pemotretan dirapikan di belakang layar sambil kamu sudah bisa memilih, dan diingat supaya folder yang sama terbuka seketika lain kali.
2. Pilih foto dan video yang mau dipindah, caranya mirip di File Explorer:
   - **Klik** untuk melihatnya di kolom **Pratinjau** sebelah kanan sekaligus memilih hanya itu.
   - **Ctrl+klik** atau klik lingkaran di pojok gambar untuk menambah atau melepas pilihan.
   - **Shift+klik** untuk memilih satu rentang.
   - **Pilih bulan ini**, **Pilih semua**, atau **Ctrl+A** untuk memilih banyak sekaligus. **Esc** melepas semua pilihan.
   - **Tarik kotak** dengan mouse untuk memilih semua foto yang tersentuh kotak, seperti di File Explorer (mulai versi 1.9.0). Tahan **Ctrl** sambil menarik untuk menambah ke pilihan yang sudah ada. Daftar ikut bergulir sendiri saat mouse mendekati tepi atas atau bawah. Cara ini juga berlaku di mode Bersihkan foto.
   - Tombol **Semua · Foto · Video** di samping judul menyaring yang tampil (mulai versi 1.7.1). Pilihan hanya berlaku untuk yang terlihat: saat filter diganti, file yang jadi tersembunyi otomatis dilepas dari pilihan.
   - Foto terlalu kecil? Pilih **Ukuran foto**: **Kecil · Sedang · Besar · Sangat besar**, atau tahan **Ctrl** sambil memutar roda mouse di atas daftar (mulai versi 1.8.4). Pilihan ini juga berlaku di mode Bersihkan foto mirip dan diingat saat aplikasi dibuka lagi.
   - Di **Pratinjau**, putar roda mouse di atas foto untuk zoom ke titik di bawah kursor, seperti di aplikasi Foto Windows. Tarik untuk menggeser, klik dua kali untuk berganti antara pas layar dan 100%. Di bawah foto juga ada tombol **− / + / Pas layar / 100%** (mulai versi 1.8.5).
   - Video ditandai ▶. Di Pratinjau ada tombol **▶ Putar** untuk memutarnya di pemutar video bawaan Windows.
3. Di kotak **Folder tujuan**, klik folder tujuannya. Isinya folder asli di PC-mu: Desktop, Gambar, Video, Dokumen, Unduhan, dan semua disk (C:, D:, flashdisk). Folder sistem Windows tidak ditampilkan.
4. Butuh folder baru? Klik **+ Buat folder di …** di bawah folder yang dipilih, ketik namanya, lalu tekan **Enter**. Folder itu langsung dibuat di disk dan menjadi tujuan.
5. Klik **Salin** atau **Pindahkan**. Prosesnya memakai layar proses yang sama, lengkap dengan tombol **Batal**. Salah pindah? Klik **Kembalikan**.

## Bersihkan foto mirip

Mulai versi 1.8.0. Cara ini mencari foto yang hampir sama, misalnya foto beruntun, pose sedikit berbeda, atau kamera bergeser sedikit. Fotonya tidak harus kembar persis. Video tidak ikut diperiksa.

1. Di layar depan, klik **Bersihkan foto mirip**, lalu klik **Buka folder foto**. Foto yang mirip langsung dikumpulkan per kelompok, dan kelompok pertama muncul sambil pemeriksaan berjalan. Aplikasi cukup membaca gambar mini yang tersimpan di dalam foto, jadi ribuan foto selesai dalam hitungan detik. Hasilnya diingat supaya folder yang sama terbuka seketika lain kali.
2. Foto hanya dibandingkan dengan foto yang diambil dalam 30 menit berdekatan.
3. Aplikasi hanya memberi saran dan tidak memilih apa pun sendiri. Di tiap kelompok, foto dengan resolusi terbesar diberi tanda hijau **★ Terbaik**. Kalau resolusinya sama, yang ditandai file yang paling besar. Foto lain diberi tanda abu-abu **Saran hapus**. Mulai versi 1.8.1, semua foto belum terpilih saat folder dibuka. Mulai versi 1.8.3, foto Terbaik ada paling kiri, diikuti foto yang paling mirip dengannya, jadi foto yang hampir kembar selalu berjejer.
4. Klik foto untuk melihatnya di **Pratinjau**, lengkap dengan resolusi dan ukuran filenya. Klik lingkaran di pojok foto untuk memilihnya. Foto yang dipilih diberi tanda merah ✕, artinya akan dihapus. Tombol **Pilih yang bukan Terbaik** di judul kelompok memilih semua foto bersaran hapus di kelompok itu. Tombol **Pilih semua yang bukan Terbaik** di panel kiri melakukannya untuk semua kelompok sekaligus, dan **Lepas semua pilihan** membatalkannya.
   - Semua foto di sebuah kelompok mau disimpan? Klik **Simpan semua** di judul kelompok. Kelompok itu hilang dari daftar dan tidak muncul lagi saat folder dibuka lain kali, kecuali ada foto baru yang mirip (mulai versi 1.8.2). Keliru? Klik **Tampilkan lagi N kelompok yang disimpan** di panel kiri.
5. Geser **Seberapa mirip?** ke **Longgar** supaya foto dengan pose atau sudut yang lebih berbeda ikut dikelompokkan, atau ke **Ketat** untuk yang benar-benar mirip saja.
6. Klik **Hapus N foto**. Aplikasi bertanya dulu, dan memberi peringatan kalau ada kelompok yang semua fotonya ikut terhapus. Foto dipindahkan ke **Recycle Bin**, jadi masih bisa dipulihkan dari sana.
7. Mau menyimpan beberapa foto saja? Pilih fotonya, lalu klik **Simpan yang dipilih** di panel kiri. Foto itu hilang dari daftar dan tidak disarankan lagi. Klik **Tampilkan lagi N foto yang disimpan** untuk memunculkannya kembali (mulai versi 1.9.0).

### Foto kurang bagus

Mulai versi 1.9.0. Di atas daftar ada pilihan **Foto mirip · Foto kurang bagus**. Bagian **Foto kurang bagus** mengumpulkan foto yang mungkin lebih baik dihapus, per alasan. Aplikasi hanya memberi saran dan tidak memilih apa pun sendiri. Setiap foto diberi label alasannya. Foto yang cocok dengan beberapa alasan tampil sekali saja, di kategori pertama, dan labelnya menyebut semua alasan.

| Kategori | Cara aplikasi menduganya |
|---|---|
| Duplikat | Gambarnya sama, walaupun ukuran file, resolusi, nama, folder, atau tanggalnya berbeda. Contohnya salinan yang dikecilkan, kiriman ulang WhatsApp, atau hasil simpan ulang sebagai PNG. Salinan dengan resolusi terbesar diberi tanda hijau **★ Simpan**. |
| File rusak | File tidak bisa dibuka. |
| Hampir polos | Hampir satu warna saja, misalnya lensa tertutup atau foto di dalam saku. |
| Buram | Tepi-tepi di foto tidak tajam. |
| Terlalu gelap / Terlalu terang | Hampir seluruh foto gelap atau putih. |
| Tangkapan layar | Nama file berisi "Screenshot", atau PNG tanpa data kamera berbentuk layar. |
| Kiriman WhatsApp | Nama file seperti `IMG-20240101-WA0001`, atau ada di folder WhatsApp. |
| Dokumen atau struk | Sebagian besar putih pucat dengan tulisan gelap. Ini perkiraan kasar. |
| Resolusi kecil | Sisi terpanjang kurang dari 1000 piksel. |
| Gambar unduhan | Tidak ada data kamera (merek dan model HP) di dalam foto, misalnya gambar dari internet atau media sosial. |
| Tanpa orang | Pendeteksi wajah tidak menemukan wajah. |

- Centang atau lepas kategori di panel kiri untuk menampilkan atau menyembunyikannya. Angka di sampingnya jumlah fotonya.
- **Duplikat** diperiksa dengan teliti (mulai versi 1.9.2). Setiap foto dibaca dari gambar aslinya, lalu semua foto dibandingkan satu sama lain tanpa melihat tanggal. Pasangan yang mirip diperiksa ulang lebih detail supaya foto yang hanya mirip tidak ikut. Pemeriksaan pertama memakan waktu, kira-kira 1–2 menit untuk 5.000 foto HP, dan kemajuannya tampil di samping kategori. Hasilnya diingat, jadi lain kali hanya foto baru yang dibaca. Foto beruntun yang diambil di detik yang sama tanpa gerakan ikut dihitung duplikat karena isinya memang nyaris sama. Foto yang dipotong (crop), diberi filter berat, atau ditempeli tulisan tidak dianggap duplikat.
- **Tanpa orang** tersembunyi dulu karena pemeriksaannya lebih lama. Begitu dicentang, aplikasi memeriksa wajah di belakang layar dan kemajuannya tampil di samping kategori. Hasilnya diingat. Kalau folder itu pernah dipindai di mode Kelompokkan per wajah, hasil pindaian itu langsung dipakai. Batasnya: orang yang membelakangi kamera, wajah yang sangat kecil, atau wajah tertutup ikut terhitung "tanpa orang".
- Tombol **Simpan semua** di judul kategori menyimpan semua foto di kategori itu, dan **Pilih semua** memilih semuanya untuk dihapus.
- Semua ini hanya perkiraan. Periksa dulu fotonya di Pratinjau sebelum klik **Hapus**.

---

## Pertanyaan umum

**Apakah fotoku dikirim ke internet?**
Tidak. Internet hanya dipakai sekali untuk mengunduh model wajah. Semua foto diproses di laptopmu.

**Apakah foto yang dipindai berubah?**
Tidak. Foto hanya dibaca. Foto baru disalin atau dipindah setelah kamu klik **Salin** atau **Pindahkan**, dan itu pun bisa dibatalkan dengan **Kembalikan**.

**Foto apa saja yang dibaca?**
Untuk pengelompokan wajah: `.jpg`, `.jpeg`, `.png`, dan `.webp`. Di **Pilih & pindahkan sendiri**, video (misalnya `.mp4` dan `.mov`) juga ikut tampil dan bisa dipindahkan.

**Kenapa ada wajah yang tidak muncul?**
Wajah yang terlalu kecil, buram, atau menyamping dilewati supaya pengelompokannya tidak salah. Kelompok dengan kurang dari 3 wajah juga disembunyikan, supaya daftar tidak penuh orang yang hanya lewat di foto.

**Di mana data aplikasi disimpan?**
Di `C:\Users\<nama kamu>\AppData\Local\PengelompokFoto`:

| File | Isi |
|---|---|
| `cache_wajah.bin` | hasil pindaian wajah, supaya pindai ulang lebih cepat |
| `orang.json` | daftar nama dan susunan folder |
| `wajah.bin` | contoh wajah tiap nama, untuk mengenali wajah otomatis |
| `riwayat_salin.json` | catatan salin/pindah untuk tombol Kembalikan |

File `orang.pkl` dan `cache_wajah.pkl` berasal dari versi 1.3.0 ke bawah. Isi `orang.pkl` sudah dipindahkan otomatis, dan `cache_wajah.pkl` tidak dipakai lagi, jadi keduanya boleh dihapus.

**Cara uninstall?**
Buka **Settings → Apps → Installed apps**, cari **Pengelompok Foto**, lalu klik **⋯ → Uninstall**. Foto dan folder hasilmu tidak ikut terhapus. Kalau ingin bersih total, hapus juga folder `AppData\Local\PengelompokFoto` dan `.insightface` di atas.

---

## Lisensi model wajah

Aplikasi ini memakai model wajah **buffalo_l** dari [InsightFace](https://github.com/deepinsight/insightface). Pembuatnya hanya mengizinkan model ini untuk **riset dan pemakaian non-komersial**. Karena itu modelnya tidak dimasukkan ke installer, melainkan diunduh langsung dari rilis resmi InsightFace saat pertama dipakai.

Aplikasi ini gratis. Jangan menjual aplikasi ini atau memakainya untuk layanan berbayar tanpa izin lisensi dari InsightFace.

---

## Untuk pengembang

Aplikasi ini ditulis dengan Rust ([egui](https://github.com/emilk/egui) untuk tampilan, [ort](https://github.com/pykeio/ort) untuk menjalankan model wajah). Kodenya ada di folder `src/`:

| File | Isi |
|---|---|
| `wajah.rs` | membaca foto, mendeteksi wajah, dan membuat ciri wajah |
| `pindai.rs` | memindai folder dan mengelompokkan wajah |
| `logika.rs` | susunan folder, salin/pindah, dan Kembalikan |
| `data.rs` | menyimpan nama, susunan, dan cache (termasuk memindahkan data versi Python) |
| `pembaruan.rs` | unduh model dan pembaruan otomatis |
| `tampilan.rs` | semua tampilan aplikasi |

Menjalankan dari kode (butuh [Rust](https://rustup.rs)):

```
cargo run --release
```

Aplikasi butuh `onnxruntime.dll` di samping file .exe, atau isi variabel `PF_ORT_DIR` dengan folder yang berisi DLL itu. DLL-nya bisa diambil dari paket pip `onnxruntime`, atau dari `onnxruntime-gpu` beserta folder paket `nvidia-*` untuk versi GPU.

Tes: `cargo test`.

Membangun installer CPU dan GPU (butuh [Inno Setup 6](https://jrsoftware.org/isinfo.php) dan Python dengan `onnxruntime` / `onnxruntime-gpu` sebagai sumber DLL):

```
python bangun.py
```

Isi `PF_UJI_FOTO` dengan folder beberapa foto agar tiap build dicoba memindai dulu. Hasilnya ada di folder `rilis\`. Ikon dibuat dengan `python buat_ikon.py`.
