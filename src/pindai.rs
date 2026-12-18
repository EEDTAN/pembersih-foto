//! Memindai folder: cari semua foto, baca wajahnya (yang belum ada di cache), lalu kelompokkan wajah yang mirip.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::data::{Cache, Rekaman, WajahSimpan, simpan_cache};
use crate::wajah::{Gambar, Mesin, baca};

pub const EXT: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
pub const MIN_SKOR: f32 = 0.70; // skor deteksi wajah minimum
pub const MIN_LEBAR: f32 = 40.0; // lebar wajah minimum (foto dibaca setengah ukuran, jadi 80 piksel asli)
pub const AMBANG: f32 = 0.45; // kemiripan minimum untuk orang yang sama
pub const AMBANG_KENAL: f32 = 0.50; // kemiripan minimum untuk mengisi nama otomatis
pub const MIN_WAJAH_KELOMPOK: usize = 3; // kelompok yang lebih kecil disembunyikan

pub enum Pesan {
    Info(String),
    Unduh(u64, u64),
    Progres(usize, usize, String),
    Selesai(Box<Hasil>),
    Gagal(String),
}

pub struct Kelompok {
    pub n: usize,
    pub wajah: Vec<(PathBuf, [f32; 4])>,
    pub cent: Vec<f32>,
}

pub struct Hasil {
    pub kelompok: Vec<Kelompok>,
    pub foto_kelompok: Vec<(PathBuf, BTreeSet<usize>)>,
    pub tanpa_wajah: usize,
    pub tidak_jelas: usize,
    pub jumlah_foto: usize,
}

/// Nama file tanpa akhiran " (2)", " (3)", ... yang diberikan saat menyalin foto lain bernama sama,
/// jadi "IMG (2).jpg" dan "IMG.jpg" yang ukurannya sama dihitung satu foto.
fn nama_kunci(p: &Path) -> String {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let dasar = stem
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(stem.as_str(), |(d, _)| d);
    format!("{dasar}.{ext}")
}

/// Semua foto di folder sampai folder terdalam, plus jumlah foto kembar (nama file + ukuran sama) yang dihitung sekali.
pub fn daftar_foto(folder: &Path) -> (Vec<(PathBuf, (u64, i64))>, usize) {
    let mut hasil = vec![];
    let mut kunci = HashSet::new();
    let mut kembar = 0;
    let mut antre = vec![folder.to_path_buf()];
    while let Some(d) = antre.pop() {
        let Ok(isi) = std::fs::read_dir(&d) else { continue };
        let mut file = vec![];
        let mut sub = vec![];
        for e in isi.flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => sub.push(p),
                Ok(_) => file.push(p),
                Err(_) => {}
            }
        }
        // urut nama, dan "IMG.jpg" sebelum salinannya "IMG (2).jpg" supaya yang asli yang dipakai
        file.sort_by_cached_key(|p| (nama_kunci(p), p.as_os_str().len(), p.clone()));
        for p in file {
            let cocok = p.extension().is_some_and(|x| EXT.iter().any(|e| x.eq_ignore_ascii_case(e)));
            if !cocok {
                continue;
            }
            let Ok(m) = std::fs::metadata(&p) else { continue };
            if !kunci.insert((nama_kunci(&p), m.len())) {
                kembar += 1;
                continue;
            }
            let waktu = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
            hasil.push((p, (m.len(), waktu)));
        }
        // folder dalam diproses urut nama (dibalik karena tumpukan)
        sub.sort();
        antre.extend(sub.into_iter().rev());
    }
    (hasil, kembar)
}

pub fn pindai(folder: &Path, mesin: &mut Mesin, kirim: &(dyn Fn(Pesan) + Sync), cache: &mut Cache) -> Result<Hasil, String> {
    let (daftar, kembar) = daftar_foto(folder);
    let kunci = |p: &Path| p.to_string_lossy().to_string();
    let perlu: Vec<_> = daftar.iter().filter(|(p, sig)| cache.get(&kunci(p)).is_none_or(|c| c.sig != *sig)).cloned().collect();
    kirim(Pesan::Info(format!(
        "Dibaca: {} foto baru/berubah, {} dari cache{}",
        perlu.len(),
        daftar.len() - perlu.len(),
        if kembar > 0 { format!(", {kembar} foto kembar dihitung sekali.") } else { ".".into() }
    )));

    // foto berikutnya dibaca (di semua inti prosesor) sambil foto sekarang diproses mesin wajah
    const POTONG: usize = 16;
    let bagian: Vec<_> = perlu.chunks(POTONG).collect();
    let baca_bagian = |b: &[(PathBuf, (u64, i64))]| -> Vec<Option<Gambar>> {
        use rayon::prelude::*;
        b.par_iter().map(|(p, _)| baca(p)).collect()
    };
    let mut gambar = bagian.first().map(|b| baca_bagian(b)).unwrap_or_default();
    let mut n = 0;
    for (k, b) in bagian.iter().enumerate() {
        let (berikut, hasil) = rayon::join(
            || bagian.get(k + 1).map(|b| baca_bagian(b)),
            || -> Result<Vec<Rekaman>, String> {
                let mut out = vec![];
                for ((p, sig), g) in b.iter().zip(&gambar) {
                    n += 1;
                    kirim(Pesan::Progres(n, perlu.len(), p.file_name().unwrap_or_default().to_string_lossy().into()));
                    out.push(match g {
                        None => Rekaman { sig: *sig, gagal: true, wajah: vec![] },
                        Some(g) => Rekaman {
                            sig: *sig,
                            gagal: false,
                            wajah: mesin
                                .wajah(g)?
                                .into_iter()
                                .map(|w| WajahSimpan { bbox: w.bbox, skor: w.skor, emb: w.emb.iter().map(|&v| half::f16::from_f32(v)).collect() })
                                .collect(),
                        },
                    });
                }
                Ok(out)
            },
        );
        for ((p, _), r) in b.iter().zip(hasil?) {
            cache.insert(kunci(p), r);
        }
        gambar = berikut.unwrap_or_default();
        if k % 100 == 99 {
            let _ = simpan_cache(cache);
        }
    }
    simpan_cache(cache).map_err(|e| format!("Cache tidak bisa disimpan: {e}"))?;
    Ok(kelompokkan(daftar.iter().map(|(p, _)| p.clone()).collect(), cache))
}

/// Wajah dari seluruh foto dikelompokkan: wajah masuk ke kelompok yang rata-ratanya paling mirip.
pub fn kelompokkan(foto: Vec<PathBuf>, cache: &Cache) -> Hasil {
    let mut kelompok: Vec<Kelompok> = vec![];
    let mut foto_kelompok: HashMap<PathBuf, BTreeSet<usize>> = HashMap::new();
    let (mut tanpa_wajah, mut tidak_jelas) = (0, 0);
    let jumlah_foto = foto.len();
    for p in &foto {
        let Some(c) = cache.get(&p.to_string_lossy().to_string()) else { continue };
        if c.gagal {
            tidak_jelas += 1;
            continue;
        }
        if c.wajah.is_empty() {
            tanpa_wajah += 1;
            continue;
        }
        for w in &c.wajah {
            if w.skor < MIN_SKOR || w.bbox[2] - w.bbox[0] < MIN_LEBAR {
                tidak_jelas += 1;
                continue;
            }
            let emb: Vec<f32> = w.emb.iter().map(|v| v.to_f32()).collect();
            let mut terbaik = None;
            let mut skor_terbaik = f32::MIN;
            for (i, k) in kelompok.iter().enumerate() {
                let norma = k.cent.iter().map(|v| v * v).sum::<f32>().sqrt() + 1e-9;
                let s = k.cent.iter().zip(&emb).map(|(a, b)| a * b).sum::<f32>() / norma;
                if s > skor_terbaik {
                    skor_terbaik = s;
                    terbaik = Some(i);
                }
            }
            let idx = match terbaik {
                Some(i) if skor_terbaik >= AMBANG => {
                    let k = &mut kelompok[i];
                    let n = k.n as f32;
                    for (c, e) in k.cent.iter_mut().zip(&emb) {
                        *c = (*c * n + e) / (n + 1.0);
                    }
                    i
                }
                _ => {
                    kelompok.push(Kelompok { n: 0, wajah: vec![], cent: emb.clone() });
                    kelompok.len() - 1
                }
            };
            kelompok[idx].n += 1;
            kelompok[idx].wajah.push((p.clone(), w.bbox));
            foto_kelompok.entry(p.clone()).or_default().insert(idx);
        }
    }
    let mut fk: Vec<_> = foto_kelompok.into_iter().collect();
    fk.sort_by(|a, b| a.0.cmp(&b.0));
    Hasil { kelompok, foto_kelompok: fk, tanpa_wajah, tidak_jelas, jumlah_foto }
}

/// Nama dari wajah yang sudah pernah diberi nama, atau None kalau tidak ada yang cukup mirip.
pub fn kenali(cent: &[f32], dikenal: &HashMap<String, Vec<Vec<f32>>>) -> Option<String> {
    let norma = cent.iter().map(|v| v * v).sum::<f32>().sqrt() + 1e-9;
    let mut terbaik = None;
    let mut skor = AMBANG_KENAL;
    for (nama, contoh) in dikenal {
        for c in contoh {
            let s = c.iter().zip(cent).map(|(a, b)| a * b).sum::<f32>() / norma;
            if s >= skor {
                skor = s;
                terbaik = Some(nama.clone());
            }
        }
    }
    terbaik
}

/// Potongan wajah persegi (RGB) dengan sedikit ruang di sekitarnya.
pub fn potong(g: &Gambar, bbox: &[f32; 4], ukuran: usize) -> Gambar {
    let pad = (bbox[2] - bbox[0]) * 0.3;
    let x1 = (bbox[0] - pad).max(0.0) as usize;
    let y1 = (bbox[1] - pad).max(0.0) as usize;
    let x2 = ((bbox[2] + pad) as usize).min(g.w).max(x1 + 1);
    let y2 = ((bbox[3] + pad) as usize).min(g.h).max(y1 + 1);
    let (w, h) = (x2 - x1, y2 - y1);
    let mut px = Vec::with_capacity(w * h * 3);
    for y in y1..y2 {
        px.extend_from_slice(&g.px[(y * g.w + x1) * 3..(y * g.w + x2) * 3]);
    }
    crate::wajah::ubah_ukuran(&Gambar { w, h, px }, ukuran, ukuran)
}

#[cfg(test)]
mod tes {
    use super::*;

    #[test]
    fn foto_di_folder_dalam_dan_kembar() {
        let akar = std::env::temp_dir().join(format!("pf-tes-daftar-{}", std::process::id())).join("tgl 23");
        let _ = std::fs::remove_dir_all(&akar);
        for (sub, isi) in [("Pagi\\Kamera", "1"), ("Malam\\a\\b\\c", "22"), ("Budi", "333"), ("Sari", "333"), ("Sari", "4444")] {
            std::fs::create_dir_all(akar.join(sub)).unwrap();
            std::fs::write(akar.join(sub).join(format!("IMG_{}.JPG", isi.len())), isi).unwrap();
        }
        std::fs::write(akar.join("catatan.txt"), "bukan foto").unwrap();
        // salinan bernomor dari aplikasi: ukuran sama = kembar, ukuran beda = foto lain
        std::fs::write(akar.join("Budi").join("IMG_3 (2).JPG"), "333").unwrap();
        std::fs::write(akar.join("Budi").join("IMG_3 (3).JPG"), "999999").unwrap();
        let (daftar, kembar) = daftar_foto(&akar);
        let nama: Vec<String> = daftar.iter().map(|(p, _)| p.strip_prefix(&akar).unwrap().to_string_lossy().into()).collect();
        assert_eq!(nama, vec!["Budi\\IMG_3.JPG", "Budi\\IMG_3 (3).JPG", "Malam\\a\\b\\c\\IMG_2.JPG", "Pagi\\Kamera\\IMG_1.JPG", "Sari\\IMG_4.JPG"]);
        assert_eq!(kembar, 2);
        assert_eq!(nama_kunci(Path::new("a\\Foto (12).JPG")), "foto.jpg");
        assert_eq!(nama_kunci(Path::new("a\\Foto (x).jpg")), "foto (x).jpg");
        std::fs::remove_dir_all(akar.parent().unwrap()).unwrap();
    }

    #[test]
    fn kenali_nama() {
        let mut v = vec![0f32; 512];
        v[0] = 1.0;
        let mut w = vec![0f32; 512];
        w[1] = 1.0;
        let dikenal = HashMap::from([("Budi".to_string(), vec![v.clone()])]);
        assert_eq!(kenali(&v.iter().map(|x| x * 3.0).collect::<Vec<_>>(), &dikenal).as_deref(), Some("Budi"));
        assert_eq!(kenali(&w, &dikenal), None);
    }
}
