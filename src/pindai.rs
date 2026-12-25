//! Memindai folder, mengelompokkan duplikat, dan memilah gambar tidak penting. Tidak ada tampilan di sini.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rayon::prelude::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::ai::{self, Mesin};
use crate::gambar::{self, Galat, Sidik, baca_file, beda, baca_kecil, hampir_sama};

const EXT: [&str; 8] = ["jpg", "jpeg", "png", "webp", "bmp", "gif", "tif", "tiff"];
const EXT_LAIN: [&str; 5] = ["heic", "heif", "avif", "dng", "raw"];

/// (ukuran file, waktu ubah dalam nanodetik): berubah berarti foto harus dibaca ulang
pub type Tanda = (u64, u64);

#[derive(Clone, Debug)]
pub struct Foto {
    pub jalur: PathBuf,
    pub tanda: Tanda,
}

pub fn folder_data() -> PathBuf {
    let d = std::env::var_os("PF_DATA").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("PembersihFoto")
    });
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn tanda(p: &Path) -> Option<Tanda> {
    let m = std::fs::metadata(p).ok()?;
    let w = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    Some((m.len(), w))
}

/// Semua foto sampai folder terdalam, dan jumlah file foto yang formatnya belum didukung.
pub fn daftar(akar: &Path) -> Result<(Vec<Foto>, usize), String> {
    std::fs::read_dir(akar).map_err(|e| format!("Folder tidak bisa dibuka: {e}"))?;
    let (mut hasil, mut lain, mut antre) = (vec![], 0, vec![akar.to_path_buf()]);
    while let Some(d) = antre.pop() {
        let Ok(isi) = std::fs::read_dir(&d) else { continue };
        for e in isi.flatten() {
            let (p, Ok(t)) = (e.path(), e.file_type()) else { continue };
            if t.is_dir() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n != "$recycle.bin" && n != "system volume information" {
                    antre.push(p);
                }
            } else if t.is_file()
                && let Some(x) = p.extension().map(|x| x.to_string_lossy().to_lowercase())
            {
                if EXT.contains(&x.as_str()) {
                    if let Some(tanda) = tanda(&p) {
                        hasil.push(Foto { jalur: p, tanda });
                    }
                } else if EXT_LAIN.contains(&x.as_str()) {
                    lain += 1;
                }
            }
        }
    }
    hasil.sort_by(|a, b| a.jalur.cmp(&b.jalur));
    Ok((hasil, lain))
}

// ---------------- cache ----------------

pub type Cache<T> = HashMap<PathBuf, (Tanda, T)>;

fn muat<T: DeserializeOwned>(nama: &str) -> Cache<T> {
    std::fs::read(folder_data().join(nama)).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default()
}

fn simpan<T: Serialize>(nama: &str, c: &Cache<T>) {
    let (f, tmp) = (folder_data().join(nama), folder_data().join(format!("{nama}.tmp")));
    if let Ok(b) = bincode::serialize(c)
        && std::fs::write(&tmp, b).is_ok()
    {
        let _ = std::fs::rename(tmp, f);
    }
}

/// Isi gambar menurut AI + ukuran mutu.
#[derive(Clone, Serialize, Deserialize)]
pub struct Isi {
    pub rusak: bool,
    pub vektor: Vec<f32>,
    pub buram: f32,
    pub terang: f32,
    pub kontras: f32,
    pub kamera: bool,
}

const FILE_SIDIK: &str = "sidik1.bin";
const FILE_ISI: &str = "isi1.bin";

#[derive(Default)]
pub struct Data {
    pub sidik: Cache<Sidik>,
    pub isi: Cache<Isi>,
}

impl Data {
    pub fn muat() -> Data {
        Data { sidik: muat(FILE_SIDIK), isi: muat(FILE_ISI) }
    }
    pub fn sidik(&self, f: &Foto) -> Option<&Sidik> {
        self.sidik.get(&f.jalur).filter(|x| x.0 == f.tanda).map(|x| &x.1)
    }
    pub fn isi(&self, f: &Foto) -> Option<&Isi> {
        self.isi.get(&f.jalur).filter(|x| x.0 == f.tanda).map(|x| &x.1)
    }
}

/// Foto yang tidak bisa dinilai: tidak pernah disarankan untuk dihapus.
#[derive(Default, Clone, Debug)]
pub struct Lewat {
    pub disk: usize,
    pub dikenal: usize,
}

const POTONG: usize = 32;

/// Jalankan `kerja` untuk tiap potongan foto. Drive yang terlepas di tengah jalan menghentikan pemindaian.
fn per_potong(
    akar: &Path,
    perlu: &[Foto],
    lapor: &(dyn Fn(usize, usize) + Sync),
    henti: &AtomicBool,
    mut kerja: impl FnMut(&[Foto], &(dyn Fn() + Sync)) -> Result<(), String>,
) -> Result<(), String> {
    let n = AtomicUsize::new(0);
    lapor(0, perlu.len());
    for b in perlu.chunks(POTONG) {
        if henti.load(Ordering::Relaxed) {
            return Err("Dibatalkan.".into());
        }
        kerja(b, &|| lapor(n.fetch_add(1, Ordering::Relaxed) + 1, perlu.len()))?;
        if !akar.is_dir() {
            return Err("Folder foto tiba-tiba tidak bisa dibuka. Cek kabel atau drive-nya, lalu pindai lagi.".into());
        }
    }
    Ok(())
}

/// Tahap 1: sidik seluruh piksel.
pub fn baca_sidik(akar: &Path, foto: &[Foto], d: &mut Data, lapor: &(dyn Fn(usize, usize) + Sync), henti: &AtomicBool) -> Result<Lewat, String> {
    let perlu: Vec<Foto> = foto.iter().filter(|f| d.sidik(f).is_none()).cloned().collect();
    let mut lewat = Lewat::default();
    let r = per_potong(akar, &perlu, lapor, henti, |b, maju| {
        let hasil: Vec<_> = b.par_iter().map(|f| { let s = gambar::sidik(&f.jalur); maju(); s }).collect();
        for (f, s) in b.iter().zip(hasil) {
            match s {
                Ok(s) => drop(d.sidik.insert(f.jalur.clone(), (f.tanda, s))),
                Err(Galat::Disk(_)) => lewat.disk += 1,
                Err(_) => lewat.dikenal += 1,
            }
        }
        Ok(())
    });
    if !perlu.is_empty() {
        simpan(FILE_SIDIK, &d.sidik); // hasil sejauh ini tetap dipakai walau dibatalkan
    }
    r.map(|_| lewat)
}

/// Tahap 2: isi gambar menurut AI.
pub fn baca_isi(akar: &Path, foto: &[Foto], d: &mut Data, mesin: &mut Option<Mesin>, lapor: &(dyn Fn(usize, usize) + Sync), henti: &AtomicBool) -> Result<Lewat, String> {
    let perlu: Vec<Foto> = foto.iter().filter(|f| d.isi(f).is_none()).cloned().collect();
    let mut lewat = Lewat::default();
    if perlu.is_empty() {
        return Ok(lewat);
    }
    if mesin.is_none() {
        *mesin = Some(Mesin::muat()?);
    }
    let m = mesin.as_mut().unwrap();
    let r = per_potong(akar, &perlu, lapor, henti, |b, maju| {
        let siap: Vec<_> = b
            .par_iter()
            .map(|f| {
                let r = baca_file(&f.jalur).and_then(|b| Ok((ai::siapkan(&baca_kecil(&b, 448)?), gambar::dari_kamera(&b))));
                maju();
                r
            })
            .collect();
        let gb: Vec<_> = siap.iter().filter_map(|s| s.as_ref().ok().map(|s| s.0.clone())).collect();
        let mut vektor = Vec::with_capacity(gb.len());
        for p in gb.chunks(8) {
            vektor.extend(m.vektor(p)?);
        }
        let mut vektor = vektor.into_iter();
        for (f, s) in b.iter().zip(siap) {
            let isi = match s {
                Ok((g, kamera)) => {
                    let (terang, kontras) = gambar::terang_kontras(&g);
                    Isi { rusak: false, vektor: vektor.next().ok_or("hasil AI tidak lengkap")?, buram: gambar::keburaman(&g), terang, kontras, kamera }
                }
                Err(Galat::Rusak) => Isi { rusak: true, vektor: vec![], buram: 0.0, terang: 0.0, kontras: 0.0, kamera: false },
                Err(Galat::Disk(_)) => {
                    lewat.disk += 1;
                    continue;
                }
                Err(Galat::TakDikenal) => {
                    lewat.dikenal += 1;
                    continue;
                }
            };
            d.isi.insert(f.jalur.clone(), (f.tanda, isi));
        }
        Ok(())
    });
    simpan(FILE_ISI, &d.isi);
    r.map(|_| lewat)
}

// ---------------- mode 1: duplikat ----------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tingkat {
    /// seluruh piksel sama
    Identik,
    /// foto yang sama, tetapi dikecilkan atau dikompres ulang
    HampirSama,
    /// foto berbeda dengan adegan yang sama (jepretan beruntun, pose sedikit beda)
    Mirip,
}

// ponytail: ambang tetap hasil ukur pada 694 foto HP; jadikan penggeser kalau ternyata perlu disetel orang
const AMBANG_MIRIP: f32 = 0.93;
/// AI hanya melihat isi; susunan warnanya juga harus mendekati
const BEDA_WARNA_MIRIP: f32 = 40.0;

/// Kelompok berisi nomor foto; yang pertama adalah yang disarankan disimpan.
/// Tiap foto dibandingkan dengan foto pertama kelompok, jadi kelompok tidak merambat ke foto yang makin berbeda.
/// None kalau dihentikan.
pub fn kelompok(foto: &[Foto], d: &Data, t: Tingkat, henti: &AtomicBool) -> Option<Vec<Vec<usize>>> {
    let mut urut: Vec<(usize, &Sidik)> = foto.iter().enumerate().filter_map(|(i, f)| Some((i, d.sidik(f)?))).collect();
    // terbaik dulu: resolusi, lalu ukuran file (data paling lengkap), lalu yang paling lama, lalu nama terpendek
    urut.sort_by_key(|(i, s)| {
        let f = &foto[*i];
        (std::cmp::Reverse((s.lebar as u64 * s.tinggi as u64, f.tanda.0)), f.tanda.1, f.jalur.as_os_str().len(), *i)
    });
    let mut grup: Vec<Vec<usize>> = vec![];
    let mut nomor: HashMap<[u8; 32], usize> = HashMap::new();
    let mut ketua: Vec<(&Sidik, Option<&Isi>, bool)> = vec![];
    for (i, s) in urut {
        if henti.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(&g) = nomor.get(&s.piksel) {
            grup[g].push(i);
            continue;
        }
        let isi = if t == Tingkat::Mirip { d.isi(&foto[i]).filter(|x| !x.vektor.is_empty()) } else { None };
        // chat, notifikasi, dan dokumen selalu tampak mirip padahal tulisannya lain: harus hampir sama
        let tulisan = isi.is_some_and(|x| ai::jenis(&x.vektor).1 > 0.0);
        let cocok = (t != Tingkat::Identik)
            .then(|| {
                ketua
                    .par_iter()
                    .enumerate()
                    .filter_map(|(g, (k, kisi, ktulisan))| {
                        if hampir_sama(s, k) {
                            return Some((g, 2.0));
                        }
                        let n = ai::titik(&isi?.vektor, &(*kisi)?.vektor);
                        (!tulisan && !ktulisan && n >= AMBANG_MIRIP && beda(&s.warna, &k.warna) <= BEDA_WARNA_MIRIP).then_some((g, n))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
            })
            .flatten();
        let g = cocok.map_or_else(
            || {
                grup.push(vec![]);
                ketua.push((s, isi, tulisan));
                grup.len() - 1
            },
            |(g, _)| g,
        );
        grup[g].push(i);
        nomor.insert(s.piksel, g);
    }
    grup.retain(|g| g.len() > 1);
    grup.sort_by_key(|g| g.iter().min().copied());
    Some(grup)
}

// ---------------- mode 2: tidak penting ----------------

pub const KATEGORI: [(&str, &str); 8] = [
    ("Tangkapan layar", "Isi layar HP atau komputer"),
    ("Dokumen & catatan", "Kertas, surat, tulisan tangan"),
    ("Struk & tagihan", "Struk belanja, nota, tagihan"),
    ("Meme", "Gambar lucu dengan tulisan"),
    ("Slide presentasi", "Halaman PowerPoint dan sejenisnya"),
    ("Buram", "Seluruh gambar tidak fokus"),
    ("Polos atau gelap", "Hampir satu warna atau hitam"),
    ("File rusak", "Isinya tidak bisa dibuka"),
];

/// Kategori tidak penting untuk satu foto. None = foto biasa.
pub fn kategori(f: &Foto, x: &Isi) -> Option<usize> {
    if x.rusak {
        return Some(7);
    }
    if x.kontras < 8.0 || x.terang < 12.0 {
        return Some(6);
    }
    let (k, selisih) = ai::jenis(&x.vektor);
    // Yang dinilai tetap isi gambarnya; nama "Screenshot" hanya menurunkan ambang sedikit.
    let nama = f.jalur.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let bernama = k == 0 && (nama.contains("screenshot") || nama.contains("tangkapan layar"));
    // tangkapan layar, meme, dan slide tidak punya data pemotretan
    let mustahil = x.kamera && matches!(k, 0 | 3 | 4);
    if !mustahil && selisih >= if bernama { 0.0 } else { 0.018 } {
        return Some(k);
    }
    (x.buram >= 0.47).then_some(5)
}

// ---------------- yang diabaikan pengguna ----------------

pub fn muat_abaikan() -> HashSet<String> {
    std::fs::read(folder_data().join("abaikan.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn simpan_abaikan(a: &HashSet<String>) {
    let _ = std::fs::write(folder_data().join("abaikan.json"), serde_json::to_vec(a).unwrap_or_default());
}

/// Kunci sekelompok foto: berubah kalau ada anggota baru, jadi kelompoknya ditanyakan lagi.
pub fn kunci(foto: &[Foto], g: &[usize]) -> String {
    let mut j: Vec<_> = g.iter().map(|&i| foto[i].jalur.to_string_lossy()).collect();
    j.sort();
    j.join("|")
}

// ---------------- menghapus ----------------

/// Foto yang aman dihapus. Ditolak kalau filenya berubah sejak dipindai, atau kalau (di mode Duplikat)
/// tidak ada lagi foto lain di kelompoknya yang tersisa di disk.
pub fn boleh_hapus(foto: &[Foto], dipilih: &HashSet<usize>, grup: Option<&[Vec<usize>]>) -> (Vec<usize>, usize) {
    let utuh = |i: usize| tanda(&foto[i].jalur) == Some(foto[i].tanda);
    let mut tolak: HashSet<usize> = dipilih.iter().copied().filter(|&i| !utuh(i)).collect();
    for g in grup.unwrap_or_default() {
        if !g.iter().any(|&i| !dipilih.contains(&i) && utuh(i)) {
            tolak.extend(g.iter().filter(|i| dipilih.contains(i)));
        }
    }
    let mut aman: Vec<usize> = dipilih.iter().copied().filter(|i| !tolak.contains(i)).collect();
    aman.sort();
    (aman, tolak.len())
}
