//! `cargo test`: memakai gambar buatan di folder sementara, tidak menyentuh foto pengguna.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage, imageops};

use crate::gambar::{Galat, hampir_sama, keburaman, sidik};
use crate::pindai::*;

fn folder(nama: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pembersih-tes-{}-{nama}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("sub")).unwrap();
    d
}

/// Pemandangan buatan: gradasi, lingkaran, dan bintik; `benih` lain = gambar lain.
fn pemandangan(benih: u32) -> RgbImage {
    let mut g = RgbImage::from_fn(800, 600, |x, y| Rgb([(x * 200 / 800) as u8, (y * 200 / 600) as u8, ((x + y) * benih % 97) as u8 + 60]));
    let mut a = benih.wrapping_mul(2_654_435_761);
    for _ in 0..25 {
        a = a.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (cx, cy, r) = ((a >> 8) % 800, (a >> 16) % 600, 20 + (a >> 24) % 70);
        let w = Rgb([(a >> 3) as u8, (a >> 11) as u8, (a >> 19) as u8]);
        for y in cy.saturating_sub(r)..(cy + r).min(600) {
            for x in cx.saturating_sub(r)..(cx + r).min(800) {
                if x.abs_diff(cx).pow(2) + y.abs_diff(cy).pow(2) < r * r {
                    g.put_pixel(x, y, w);
                }
            }
        }
    }
    g
}

fn jpeg(g: &RgbImage, mutu: u8) -> Vec<u8> {
    let mut b = vec![];
    JpegEncoder::new_with_quality(&mut b, mutu).encode_image(g).unwrap();
    b
}

fn nama(foto: &[Foto], g: &[usize]) -> Vec<String> {
    let mut n: Vec<_> = g.iter().map(|&i| foto[i].jalur.file_name().unwrap().to_string_lossy().into_owned()).collect();
    n.sort();
    n
}

#[test]
fn identik_menilai_piksel_bukan_nama() {
    let d = folder("identik");
    let g = pemandangan(3);
    let asli = jpeg(&g, 92);
    std::fs::write(d.join("IMG_1.jpg"), &asli).unwrap();
    // piksel sama, tetapi nama, folder, dan data di dalam file berbeda (komentar JPEG disisipkan)
    let mut beda_data = asli[..2].to_vec();
    beda_data.extend([0xFF, 0xFE, 0, 6, b'h', b'a', b'l', b'o']);
    beda_data.extend(&asli[2..]);
    std::fs::write(d.join("sub/liburan.jpg"), &beda_data).unwrap();
    // nama sama persis, gambar lain
    std::fs::write(d.join("sub/IMG_1.jpg"), jpeg(&pemandangan(4), 92)).unwrap();
    // satu piksel berbeda satu tingkat
    g.save(d.join("a.png")).unwrap();
    let mut h = g.clone();
    h.get_pixel_mut(799, 599)[2] ^= 1;
    h.save(d.join("b.png")).unwrap();
    // dikompres ulang
    std::fs::write(d.join("wa.jpg"), jpeg(&imageops::resize(&g, 400, 300, imageops::FilterType::Triangle), 60)).unwrap();

    let (foto, _) = daftar(&d).unwrap();
    assert_eq!(foto.len(), 6);
    let mut data = Data::default();
    for f in &foto {
        data.sidik.insert(f.jalur.clone(), (f.tanda, sidik(&f.jalur).unwrap()));
    }
    let k = kelompok(&foto, &data, Tingkat::Identik, &Default::default()).unwrap();
    assert_eq!(k.len(), 1);
    assert_eq!(nama(&foto, &k[0]), ["IMG_1.jpg", "liburan.jpg"]);

    let k = kelompok(&foto, &data, Tingkat::HampirSama, &Default::default()).unwrap();
    assert_eq!(k.len(), 1);
    assert_eq!(nama(&foto, &k[0]), ["IMG_1.jpg", "a.png", "b.png", "liburan.jpg", "wa.jpg"]);
    assert!(!foto[k[0][0]].jalur.ends_with("wa.jpg"), "yang resolusinya kecil tidak boleh jadi saran simpan");
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn animasi_dengan_gambar_pertama_sama_bukan_duplikat() {
    use image::{Delay, Frame, codecs::gif::GifEncoder};
    let d = folder("gif");
    let bingkai = |n| Frame::from_parts(image::DynamicImage::ImageRgb8(imageops::thumbnail(&pemandangan(n), 80, 60)).to_rgba8(), 0, 0, Delay::from_numer_denom_ms(100, 1));
    for (n, akhir) in [("a.gif", 6), ("b.gif", 7)] {
        GifEncoder::new(std::fs::File::create(d.join(n)).unwrap()).encode_frames([bingkai(5), bingkai(akhir)]).unwrap();
    }
    assert_ne!(sidik(&d.join("a.gif")).unwrap().piksel, sidik(&d.join("b.gif")).unwrap().piksel);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn bagian_kecil_yang_berbeda_bukan_hampir_sama() {
    let d = folder("bagian");
    let g = pemandangan(8);
    let mut h = g.clone();
    for y in 200..290 {
        for x in 300..420 {
            h.put_pixel(x, y, Rgb([255, 255, 255]));
        }
    }
    g.save(d.join("a.png")).unwrap();
    h.save(d.join("b.png")).unwrap();
    assert!(!hampir_sama(&sidik(&d.join("a.png")).unwrap(), &sidik(&d.join("b.png")).unwrap()));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn drive_bermasalah_tidak_dianggap_rusak() {
    let d = folder("galat");
    std::fs::write(d.join("rusak.jpg"), b"\xFF\xD8ini bukan foto").unwrap();
    std::fs::write(d.join("heic.jpg"), b"\0\0\0\x18ftypheic\0\0\0\0").unwrap();
    assert!(matches!(sidik(&d.join("rusak.jpg")), Err(Galat::Rusak)));
    assert!(matches!(sidik(&d.join("heic.jpg")), Err(Galat::TakDikenal)));
    assert!(matches!(sidik(Path::new("Z:/tidak/ada.jpg")), Err(Galat::Disk(_))));
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn buram_terdeteksi() {
    let g = imageops::thumbnail(&pemandangan(9), 224, 224);
    let b = imageops::blur(&g, 4.0);
    assert!(keburaman(&g) < 0.47, "{}", keburaman(&g));
    assert!(keburaman(&b) >= 0.47, "{}", keburaman(&b));
}

#[test]
fn selalu_ada_yang_tersisa() {
    let d = folder("sisa");
    for n in ["a.jpg", "b.jpg", "c.jpg"] {
        std::fs::write(d.join(n), b"x").unwrap();
    }
    let (foto, _) = daftar(&d).unwrap();
    let grup = [vec![0, 1, 2]];
    let pilih = |v: &[usize]| v.iter().copied().collect::<HashSet<_>>();
    assert_eq!(boleh_hapus(&foto, &pilih(&[1, 2]), Some(&grup)), (vec![1, 2], 0));
    assert_eq!(boleh_hapus(&foto, &pilih(&[0, 1, 2]), Some(&grup)), (vec![], 3));
    // foto yang mau disimpan ternyata sudah hilang: yang lain jangan dihapus
    std::fs::remove_file(d.join("a.jpg")).unwrap();
    assert_eq!(boleh_hapus(&foto, &pilih(&[1, 2]), Some(&grup)), (vec![], 2));
    // foto yang berubah sejak dipindai tidak dihapus
    std::fs::write(d.join("b.jpg"), b"foto baru").unwrap();
    assert_eq!(boleh_hapus(&foto, &pilih(&[1, 2]), None), (vec![2], 1));
    std::fs::remove_dir_all(d).unwrap();
}

/// Meninggalkan satu file kecil di Recycle Bin: `cargo test -- --ignored`
#[test]
#[ignore]
fn hapus_ke_recycle_bin() {
    let d = folder("bin");
    let f = d.join("uji pembersih foto ü.jpg");
    std::fs::write(&f, b"uji").unwrap();
    crate::hapus::ke_recycle_bin(&f).unwrap();
    assert!(!f.exists());
    assert!(!crate::hapus::ada_recycle_bin(Path::new(r"\\server\bagi\a.jpg")));
    std::fs::remove_dir_all(d).unwrap();
}

/// Lama pengelompokan 10.000 foto yang semuanya berbeda (kasus terberat): `cargo test --release -- --ignored --nocapture lama_`
#[test]
#[ignore]
fn lama_mengelompokkan() {
    let mut a = 1u32;
    let mut acak = || {
        a ^= a << 13;
        a ^= a >> 17;
        a ^= a << 5;
        a
    };
    let (mut foto, mut data) = (vec![], Data::default());
    for i in 0..10_000u64 {
        let f = Foto { jalur: format!("D:/x/{i}.jpg").into(), tanda: (i, 0) };
        let mut piksel = [0; 32];
        piksel[..8].copy_from_slice(&i.to_le_bytes());
        let s = crate::gambar::Sidik {
            piksel,
            lebar: 4000,
            tinggi: 3000,
            hash: std::array::from_fn(|_| (acak() as u64) << 32 | acak() as u64),
            abu: vec![128; 4096],
            warna: (0..192).map(|_| 100 + (acak() % 50) as u8).collect(),
        };
        let mut v: Vec<f32> = (0..512).map(|_| (acak() % 1000) as f32 - 500.0).collect();
        let p = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        v.iter_mut().for_each(|x| *x /= p);
        data.sidik.insert(f.jalur.clone(), (f.tanda, s));
        data.isi.insert(f.jalur.clone(), (f.tanda, Isi { rusak: false, vektor: v, buram: 0.0, terang: 100.0, kontras: 50.0, kamera: true }));
        foto.push(f);
    }
    for t in [Tingkat::Identik, Tingkat::HampirSama, Tingkat::Mirip] {
        let m = std::time::Instant::now();
        assert!(kelompok(&foto, &data, t, &Default::default()).unwrap().is_empty());
        println!("{t:?}: {:.2?}", m.elapsed());
    }
}
