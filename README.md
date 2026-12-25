# Pembersih Foto

[![Donasi lewat Sociabuzz](https://img.shields.io/badge/Donasi-Sociabuzz-ff5c6c?style=for-the-badge)](https://sociabuzz.com/ewrofficial/tribe)
[![Download](https://img.shields.io/github/v/release/EEDTAN/pembersih-foto?label=Download&style=for-the-badge&color=5B21D6)](https://github.com/EEDTAN/pembersih-foto/releases/latest)

Aplikasi Windows untuk membuang foto duplikat dan gambar yang tidak penting. Semua foto diperiksa di komputermu sendiri dan tidak pernah diunggah.

![Mode Duplikat](duplikat.png)

## Mode 1: Duplikat

Yang dibandingkan adalah isi gambarnya. Nama file tidak dipakai sama sekali.

| Pilihan | Yang ditemukan |
|---|---|
| **Identik** | Gambar yang semua pikselnya sama. Beda satu piksel saja sudah tidak masuk. Nama, folder, dan tanggalnya boleh berbeda. |
| **Hampir sama** | Ditambah salinan yang dikecilkan atau dikompres ulang, misalnya kiriman WhatsApp. |
| **Mirip** | Ditambah foto berbeda dengan adegan yang sama, misalnya jepretan beruntun atau pose yang sedikit berubah. |

Di tiap kelompok, foto dengan resolusi terbesar diberi tanda **★ Simpan**. Kalau resolusinya sama, dipilih file yang paling besar. Aplikasi selalu menyisakan minimal satu foto per kelompok.

## Mode 2: Tidak penting

![Mode Tidak penting](tidak-penting.png)

AI melihat isi gambar, lalu mengumpulkan yang tampaknya bukan foto kenangan: tangkapan layar, dokumen dan catatan, struk dan tagihan, meme, slide presentasi, foto buram, gambar polos atau gelap, dan file rusak.

AI bisa keliru. Hasilnya hanya saran, jadi periksa dulu sebelum menghapus. Kalau ada yang ternyata penting, pilih gambarnya lalu klik **Yang dipilih ternyata penting** supaya tidak ditawarkan lagi.

## Cara memakai

1. Download `PembersihFoto-…-Setup.exe` dari halaman [Releases](https://github.com/EEDTAN/pembersih-foto/releases/latest), lalu pasang. Kalau muncul layar biru "Windows protected your PC", klik **More info**, lalu **Run anyway**. Layar itu muncul karena aplikasinya belum punya sertifikat berbayar.
2. Klik **Pilih folder foto**. Isinya diperiksa sampai folder terdalam.
3. Klik foto yang mau dibuang, atau pakai **Pilih saran**. Klik dua kali untuk melihat foto lebih besar.
4. Klik **Hapus**. Foto pindah ke Recycle Bin dan masih bisa dikembalikan dari sana.

Tidak ada foto yang terpilih atau terhapus otomatis. Foto di flashdisk, kartu memori, dan drive jaringan tidak akan dihapus, karena di sana tidak ada Recycle Bin.

Kebutuhan: Windows 10 atau 11 (64-bit). Kartu grafis khusus tidak diperlukan. Format yang dibaca: JPG, PNG, WebP, BMP, GIF, dan TIFF. HEIC belum didukung.

## Cara kerjanya

- **Identik**: gambar dibuka penuh dan diputar sesuai data EXIF, lalu dibuat SHA-256 dari ukuran, profil warna, dan semua pikselnya. Animasi dan TIFF dibandingkan seluruh isi filenya.
- **Hampir sama**: pHash 256 bit mencari calon, seperti di [Czkawka](https://github.com/qarmin/czkawka) dan [imagededup](https://github.com/idealo/imagededup). Calon itu diperiksa lagi per bagian gambar, supaya foto dengan satu bagian yang berbeda tidak ikut masuk.
- **Mirip**: vektor gambar dari CLIP ViT-B/32 ditambah kecocokan warna. Chat dan dokumen dikecualikan karena selalu tampak mirip walau tulisannya lain.
- **Tidak penting**: caranya mengikuti fitur Junk Sweep di [Facet](https://github.com/ncoevoet/facet). Gambar baru masuk kalau jauh lebih cocok dengan kalimat seperti "tangkapan layar" atau "struk" daripada dengan "foto biasa". Foto buram dinilai dengan metode Crété-Roffet.

## Membangun sendiri

Butuh [Rust](https://rustup.rs), Python dengan paket `onnxruntime`, dan [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```
cargo test
python bangun.py
```

Lisensi karya pihak lain yang dipakai ada di [PIHAK-KETIGA.txt](PIHAK-KETIGA.txt).
