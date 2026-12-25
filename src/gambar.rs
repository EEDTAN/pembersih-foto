//! Membaca gambar dan menghitung sidiknya: SHA-256 dari seluruh piksel (identik) dan pHash + warna (hampir sama).

use std::io::Cursor;
use std::path::Path;
use std::sync::Mutex;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, RgbImage, imageops};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq)]
pub enum Galat {
    /// file tidak bisa dibaca dari disk (drive lepas, izin): BUKAN berarti gambarnya rusak
    Disk(String),
    /// file terbaca, tetapi isinya tidak bisa dibuka sebagai gambar
    Rusak,
    /// format yang tidak dikenal app (misalnya HEIC yang diberi nama .jpg): dilewati, bukan rusak
    TakDikenal,
}

/// Baca file utuh. Dicoba tiga kali, satu file sekaligus, karena hard disk USB sering tersendat kalau dibaca berebutan.
pub fn baca_file(p: &Path) -> Result<Vec<u8>, Galat> {
    static GILIRAN: Mutex<()> = Mutex::new(());
    let mut galat = String::new();
    for k in 0..3 {
        if k > 0 {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        let _g = GILIRAN.lock().unwrap_or_else(|e| e.into_inner());
        match std::fs::read(p) {
            Ok(b) => return Ok(b),
            Err(e) => galat = e.to_string(),
        }
    }
    Err(Galat::Disk(galat))
}

/// Sidik satu foto untuk mode Duplikat.
#[derive(Clone, Serialize, Deserialize)]
pub struct Sidik {
    /// SHA-256 dari ukuran + semua piksel (sesudah diputar sesuai EXIF)
    pub piksel: [u8; 32],
    pub lebar: u32,
    pub tinggi: u32,
    /// pHash 256 bit
    pub hash: [u64; 4],
    /// abu-abu 64x64 dan warna 8x8
    pub abu: Vec<u8>,
    pub warna: Vec<u8>,
}

/// Beberapa gambar dalam satu file (animasi, TIFF banyak halaman): membandingkan gambar pertamanya saja bisa menipu.
fn banyak_gambar(b: &[u8]) -> bool {
    let kepala = &b[..b.len().min(4096)];
    let ada = |s: &[u8]| kepala.windows(s.len()).any(|w| w == s);
    b.starts_with(b"GIF8")
        || b.starts_with(b"II*\0")
        || b.starts_with(b"MM\0*")
        || (b.starts_with(b"RIFF") && ada(b"ANIM"))
        || (b.starts_with(b"\x89PNG") && ada(b"acTL"))
}

/// Buka gambar penuh, sudah diputar sesuai EXIF. Hasil: gambar dan profil warnanya.
fn buka(b: &[u8]) -> Result<(DynamicImage, Option<Vec<u8>>), Galat> {
    if b.get(4..8) == Some(b"ftyp") {
        return Err(Galat::TakDikenal);
    }
    let mut r = ImageReader::new(Cursor::new(b)).with_guessed_format().map_err(|_| Galat::Rusak)?;
    r.no_limits();
    let mut d = r.into_decoder().map_err(|_| Galat::Rusak)?;
    let icc = d.icc_profile().ok().flatten();
    let putar = d.orientation().unwrap_or(Orientation::NoTransforms);
    let mut g = DynamicImage::from_decoder(d).map_err(|_| Galat::Rusak)?;
    g.apply_orientation(putar);
    Ok((g, icc))
}

pub fn sidik(p: &Path) -> Result<Sidik, Galat> {
    let b = baca_file(p)?;
    // foto raksasa (misalnya 108 MP) dibuka satu per satu supaya memori tidak penuh
    static RAKSASA: Mutex<()> = Mutex::new(());
    let _g = (b.len() > 20_000_000).then(|| RAKSASA.lock().unwrap_or_else(|e| e.into_inner()));
    let (g, icc) = buka(&b)?;
    let (lebar, tinggi) = (g.width(), g.height());
    if lebar == 0 || tinggi == 0 {
        return Err(Galat::Rusak);
    }

    let mut h = Sha256::new();
    if banyak_gambar(&b) {
        h.update(b"file");
        h.update(&b);
    } else {
        h.update(lebar.to_le_bytes());
        h.update(tinggi.to_le_bytes());
        h.update(icc.unwrap_or_default());
        // format penyimpanan boleh beda (abu-abu, RGB, RGBA), warnanya tidak
        let c = g.color();
        if c.bytes_per_pixel() / c.channel_count() > 1 {
            h.update(b"16");
            for v in g.to_rgba16().as_raw() {
                h.update(v.to_le_bytes());
            }
        } else if c.has_alpha() && g.to_rgba8().pixels().any(|p| p[3] != 255) {
            h.update(b"rgba");
            h.update(g.to_rgba8().as_raw());
        } else {
            h.update(b"rgb");
            match &g {
                DynamicImage::ImageRgb8(x) => h.update(x.as_raw()),
                _ => h.update(g.to_rgb8().as_raw()),
            }
        }
    }
    let piksel = h.finalize().into();

    let kecil = g.thumbnail_exact(256, 256).to_rgb8();
    let (hash, abu, warna) = sidik_kecil(&kecil);
    Ok(Sidik { piksel, lebar, tinggi, hash, abu, warna })
}

fn terang(p: &image::Rgb<u8>) -> f32 {
    0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32
}

fn sidik_kecil(g: &RgbImage) -> ([u64; 4], Vec<u8>, Vec<u8>) {
    let s32 = imageops::thumbnail(g, 32, 32);
    let abu: Vec<f32> = s32.pixels().map(terang).collect();
    // DCT 2D, hanya 16x16 frekuensi terendah
    let cos: Vec<f32> = (0..16 * 32).map(|i| ((2 * (i % 32) + 1) as f32 * (i / 32) as f32 * std::f32::consts::PI / 64.0).cos()).collect();
    let mut baris = vec![0f32; 32 * 16];
    for y in 0..32 {
        for u in 0..16 {
            baris[y * 16 + u] = (0..32).map(|x| abu[y * 32 + x] * cos[u * 32 + x]).sum();
        }
    }
    let mut d = vec![0f32; 256];
    for v in 0..16 {
        for u in 0..16 {
            d[v * 16 + u] = (0..32).map(|y| baris[y * 16 + u] * cos[v * 32 + y]).sum();
        }
    }
    let mut urut = d[1..].to_vec();
    urut.sort_by(|a, b| a.total_cmp(b));
    let tengah = urut[urut.len() / 2];
    let mut hash = [0u64; 4];
    for (i, &v) in d.iter().enumerate() {
        if v > tengah {
            hash[i / 64] |= 1 << (i % 64);
        }
    }
    let abu64 = imageops::thumbnail(g, 64, 64).pixels().map(|p| terang(p).round() as u8).collect();
    (hash, abu64, imageops::thumbnail(g, 8, 8).into_raw())
}

/// Beda rata-rata dua gambar kecil (0-255).
pub fn beda(x: &[u8], y: &[u8]) -> f32 {
    x.iter().zip(y).map(|(&p, &q)| p.abs_diff(q) as f32).sum::<f32>() / x.len().max(1) as f32
}

/// Salinan foto yang sama walau dikecilkan atau dikompres ulang (misalnya lewat WhatsApp).
pub fn hampir_sama(a: &Sidik, b: &Sidik) -> bool {
    // salinan berjarak <= 8 bit, foto yang berbeda > 90 bit (diukur pada foto HP)
    let bit: u32 = (0..4).map(|i| (a.hash[i] ^ b.hash[i]).count_ones()).sum();
    if bit > 12 {
        return false;
    }
    let bentuk = |s: &Sidik| s.lebar as f32 / s.tinggi as f32;
    if (bentuk(a) / bentuk(b) - 1.0).abs() > 0.02 || beda(&a.warna, &b.warna) > 4.0 || beda(&a.abu, &b.abu) > 5.0 {
        return false;
    }
    // satu bagian yang jelas berbeda (mata tertutup, tulisan lain) = foto lain
    let mut blok = [0f32; 64];
    for i in 0..64 * 64 {
        blok[i / 512 * 8 + i % 64 / 8] += a.abu[i].abs_diff(b.abu[i]) as f32 / 64.0;
    }
    blok.iter().all(|&v| v <= 14.0)
}

/// Gambar yang diperkecil (sisi pendek minimal `sisi`), sudah diputar. JPEG langsung dibuka kecil, jadi jauh lebih cepat.
pub fn baca_kecil(b: &[u8], sisi: u32) -> Result<RgbImage, Galat> {
    if b.starts_with(&[0xFF, 0xD8])
        && let Some(g) = jpeg_kecil(b, sisi)
    {
        return Ok(g);
    }
    let g = buka(b)?.0;
    let k = sisi as f32 / g.width().min(g.height()).max(1) as f32;
    if k >= 1.0 {
        return Ok(rata_putih(&g));
    }
    Ok(rata_putih(&g.thumbnail_exact((g.width() as f32 * k).ceil() as u32, (g.height() as f32 * k).ceil() as u32)))
}

/// Bagian transparan digambar di atas putih, seperti saat dilihat orang.
fn rata_putih(g: &DynamicImage) -> RgbImage {
    if !g.color().has_alpha() {
        return g.to_rgb8();
    }
    let a = g.to_rgba8();
    RgbImage::from_fn(a.width(), a.height(), |x, y| {
        let p = a.get_pixel(x, y);
        let t = p[3] as u32;
        image::Rgb([0, 1, 2].map(|c| ((p[c] as u32 * t + 255 * (255 - t)) / 255) as u8))
    })
}

fn jpeg_kecil(b: &[u8], sisi: u32) -> Option<RgbImage> {
    let mut d = jpeg_decoder::Decoder::new(Cursor::new(b));
    d.read_info().ok()?;
    let i = d.info()?;
    let k = (sisi as f32 / i.width.min(i.height).max(1) as f32).min(1.0);
    d.scale((i.width as f32 * k).ceil() as u16, (i.height as f32 * k).ceil() as u16).ok()?;
    let raw = d.decode().ok()?;
    let i = d.info()?;
    let px = match i.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => raw,
        jpeg_decoder::PixelFormat::L8 => raw.iter().flat_map(|&v| [v, v, v]).collect(),
        _ => return None, // CMYK dan 16 bit: lewat jalur biasa
    };
    let mut g = DynamicImage::ImageRgb8(RgbImage::from_raw(i.width as u32, i.height as u32, px)?);
    g.apply_orientation(Orientation::from_exif(exif_angka(b, exif::Tag::Orientation).unwrap_or(1) as u8).unwrap_or(Orientation::NoTransforms));
    Some(g.into_rgb8())
}

fn exif_angka(b: &[u8], tag: exif::Tag) -> Option<u32> {
    let e = exif::Reader::new().read_from_container(&mut Cursor::new(b)).ok()?;
    e.get_field(tag, exif::In::PRIMARY)?.value.get_uint(0)
}

/// Ada data pemotretan (lama rana) di EXIF: gambar ini pasti hasil jepretan kamera, bukan tangkapan layar.
pub fn dari_kamera(b: &[u8]) -> bool {
    exif::Reader::new()
        .read_from_container(&mut Cursor::new(b))
        .is_ok_and(|e| e.get_field(exif::Tag::ExposureTime, exif::In::PRIMARY).is_some())
}

/// Tingkat keburaman 0-1 (Crété-Roffet 2007, cara yang sama dengan `blur_effect` di scikit-image): gambar diburamkan
/// sekali lagi, lalu dilihat berapa banyak tepi yang hilang. Foto yang sudah buram hampir tidak berubah.
/// Latar polos tidak berpengaruh. Masukan: gambar 224x224.
pub fn keburaman(g: &RgbImage) -> f32 {
    let (w, h) = (g.width() as usize, g.height() as usize);
    let abu: Vec<f32> = g.pixels().map(terang).collect();
    let arah = |n: usize, m: usize, ambil: &dyn Fn(usize, usize) -> f32| {
        // n = panjang searah garis, m = banyaknya garis
        let (mut asli, mut hilang) = (0f32, 0f32);
        for j in 2..m - 2 {
            let garis: Vec<f32> = (0..n).map(|i| ambil(i, j)).collect();
            let rata: Vec<f32> = (0..n as isize)
                .map(|i| (i - 5..=i + 5).map(|k| garis[k.clamp(0, n as isize - 1) as usize]).sum::<f32>() / 11.0)
                .collect();
            for i in 2..n - 3 {
                let d = (garis[i + 1] - garis[i]).abs();
                asli += d;
                hilang += (d - (rata[i + 1] - rata[i]).abs()).max(0.0);
            }
        }
        1.0 - hilang / asli.max(1.0)
    };
    arah(w, h, &|i, j| abu[j * w + i]).max(arah(h, w, &|i, j| abu[i * w + j]))
}

/// (rata-rata terang, simpangan) 0-255
pub fn terang_kontras(g: &RgbImage) -> (f32, f32) {
    let n = (g.width() * g.height()).max(1) as f32;
    let (a, b) = g.pixels().map(terang).fold((0f32, 0f32), |(a, b), v| (a + v, b + v * v));
    (a / n, (b / n - (a / n) * (a / n)).max(0.0).sqrt())
}
