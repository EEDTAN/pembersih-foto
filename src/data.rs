//! Data aplikasi di %LOCALAPPDATA%\PengelompokFoto: nama orang, wajah yang sudah dikenal, susunan folder,
//! cache pindaian, dan riwayat salin. Data versi Python (orang.pkl) dipindahkan otomatis sekali.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::logika::{Folder, pecah_per_orang};

pub fn folder_data() -> PathBuf {
    let d = std::env::var_os("PF_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("PengelompokFoto"));
    let _ = fs::create_dir_all(&d);
    d
}

pub fn file_riwayat() -> PathBuf {
    folder_data().join("riwayat_salin.json")
}

pub fn folder_model() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".insightface").join("models").join("buffalo_l")
}

#[derive(Default, Serialize, Deserialize)]
pub struct Orang {
    pub nama: Vec<String>,
    pub susunan: Vec<Folder>,
    #[serde(skip)]
    pub wajah: HashMap<String, Vec<Vec<f32>>>, // contoh wajah (sudah dinormalkan) per nama, disimpan di wajah.bin
}

fn tulis_aman(file: &Path, isi: &[u8]) -> std::io::Result<()> {
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, isi)?;
    fs::rename(tmp, file)
}

impl Orang {
    pub fn muat() -> Orang {
        let d = folder_data();
        if let Ok(s) = fs::read_to_string(d.join("orang.json"))
            && let Ok(mut o) = serde_json::from_str::<Orang>(&s)
        {
            o.wajah = fs::read(d.join("wajah.bin")).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default();
            return o;
        }
        // pertama kali setelah pindah dari versi Python
        let o = fs::read(d.join("orang.pkl")).ok().and_then(|b| dari_pickle(&b)).unwrap_or_default();
        let _ = o.simpan();
        o
    }

    pub fn simpan(&self) -> std::io::Result<()> {
        tulis_aman(&folder_data().join("wajah.bin"), &bincode::serialize(&self.wajah).map_err(std::io::Error::other)?)?;
        self.simpan_susunan()
    }

    /// Hanya nama dan susunan folder (file kecil); dipakai saat mengatur folder.
    pub fn simpan_susunan(&self) -> std::io::Result<()> {
        tulis_aman(&folder_data().join("orang.json"), serde_json::to_string_pretty(self)?.as_bytes())
    }
}

// ---------------- cache pindaian ----------------

#[derive(Clone, Serialize, Deserialize)]
pub struct WajahSimpan {
    pub bbox: [f32; 4],
    pub skor: f32,
    pub emb: Vec<half::f16>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Rekaman {
    pub sig: (u64, i64),
    pub gagal: bool,
    pub wajah: Vec<WajahSimpan>,
}

pub type Cache = HashMap<String, Rekaman>;

pub fn muat_cache() -> Cache {
    fs::read(folder_data().join("cache_wajah.bin")).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default()
}

pub fn simpan_cache(c: &Cache) -> std::io::Result<()> {
    tulis_aman(&folder_data().join("cache_wajah.bin"), &bincode::serialize(c).map_err(std::io::Error::other)?)
}

// ---------------- pembaca pickle (data versi Python) ----------------

#[derive(Clone, Debug)]
enum Nilai {
    Kosong,
    Bool(bool),
    Int(i64),
    Float,
    Teks(String),
    Byte(Vec<u8>),
    Tuple(Vec<Nilai>),
    List(std::rc::Rc<std::cell::RefCell<Vec<Nilai>>>),
    Dict(std::rc::Rc<std::cell::RefCell<Vec<(Nilai, Nilai)>>>),
    Global(String),
    Objek(std::rc::Rc<std::cell::RefCell<(String, Vec<Nilai>, Option<Nilai>)>>), // (fungsi, argumen, state)
    Tanda,
}

impl Nilai {
    fn teks(&self) -> Option<String> {
        if let Nilai::Teks(s) = self { Some(s.clone()) } else { None }
    }
    fn daftar(&self) -> Vec<Nilai> {
        match self {
            Nilai::List(l) => l.borrow().clone(),
            Nilai::Tuple(t) => t.clone(),
            _ => vec![],
        }
    }
    fn ambil(&self, kunci: &str) -> Option<Nilai> {
        let Nilai::Dict(d) = self else { return None };
        d.borrow().iter().find(|(k, _)| k.teks().as_deref() == Some(kunci)).map(|(_, v)| v.clone())
    }
}

/// Mesin pickle kecil: cukup untuk orang.pkl (dict, list, teks, bool, dan array numpy float32).
fn urai_pickle(b: &[u8]) -> Option<Nilai> {
    let mut i = 0usize;
    let mut tumpuk: Vec<Nilai> = vec![];
    let mut memo: HashMap<u32, Nilai> = HashMap::new();
    let baca = |i: &mut usize, n: usize| -> Option<&[u8]> {
        let s = b.get(*i..*i + n)?;
        *i += n;
        Some(s)
    };
    let le = |s: &[u8]| s.iter().rev().fold(0u64, |a, &v| (a << 8) | v as u64);
    let sampai_tanda = |t: &mut Vec<Nilai>| -> Option<Vec<Nilai>> {
        let p = t.iter().rposition(|v| matches!(v, Nilai::Tanda))?;
        let isi = t.split_off(p + 1);
        t.pop();
        Some(isi)
    };
    loop {
        let op = *b.get(i)?;
        i += 1;
        match op {
            0x80 => i += 1,
            0x95 => i += 8,
            b'.' => return tumpuk.pop(),
            b'(' => tumpuk.push(Nilai::Tanda),
            b'}' => tumpuk.push(Nilai::Dict(Default::default())),
            b']' => tumpuk.push(Nilai::List(Default::default())),
            b')' => tumpuk.push(Nilai::Tuple(vec![])),
            b'N' => tumpuk.push(Nilai::Kosong),
            0x88 => tumpuk.push(Nilai::Bool(true)),
            0x89 => tumpuk.push(Nilai::Bool(false)),
            b'K' => tumpuk.push(Nilai::Int(le(baca(&mut i, 1)?) as i64)),
            b'M' => tumpuk.push(Nilai::Int(le(baca(&mut i, 2)?) as i64)),
            b'J' => tumpuk.push(Nilai::Int(le(baca(&mut i, 4)?) as u32 as i32 as i64)),
            0x8a => {
                let n = le(baca(&mut i, 1)?) as usize;
                let s = baca(&mut i, n)?;
                let mut v = le(s) as i64;
                if n > 0 && n < 8 && s[n - 1] & 0x80 != 0 {
                    v -= 1i64 << (8 * n);
                }
                tumpuk.push(Nilai::Int(v));
            }
            b'G' => {
                baca(&mut i, 8)?;
                tumpuk.push(Nilai::Float)
            },
            0x8c | b'X' | 0x8d => {
                let n = le(baca(&mut i, match op { 0x8c => 1, b'X' => 4, _ => 8 })?) as usize;
                tumpuk.push(Nilai::Teks(String::from_utf8_lossy(baca(&mut i, n)?).into_owned()));
            }
            b'C' | b'B' | 0x8e | 0x96 => {
                let n = le(baca(&mut i, match op { b'C' => 1, b'B' => 4, _ => 8 })?) as usize;
                tumpuk.push(Nilai::Byte(baca(&mut i, n)?.to_vec()));
            }
            0x94 => {
                let n = memo.len() as u32;
                memo.insert(n, tumpuk.last()?.clone());
            }
            b'q' | b'r' => {
                let n = le(baca(&mut i, if op == b'q' { 1 } else { 4 })?) as u32;
                memo.insert(n, tumpuk.last()?.clone());
            }
            b'h' | b'j' => {
                let n = le(baca(&mut i, if op == b'h' { 1 } else { 4 })?) as u32;
                tumpuk.push(memo.get(&n)?.clone());
            }
            b'a' => {
                let v = tumpuk.pop()?;
                if let Nilai::List(l) = tumpuk.last()? {
                    l.borrow_mut().push(v);
                }
            }
            b'e' => {
                let isi = sampai_tanda(&mut tumpuk)?;
                if let Nilai::List(l) = tumpuk.last()? {
                    l.borrow_mut().extend(isi);
                }
            }
            b's' => {
                let v = tumpuk.pop()?;
                let k = tumpuk.pop()?;
                if let Nilai::Dict(d) = tumpuk.last()? {
                    d.borrow_mut().push((k, v));
                }
            }
            b'u' => {
                let isi = sampai_tanda(&mut tumpuk)?;
                if let Nilai::Dict(d) = tumpuk.last()? {
                    let mut d = d.borrow_mut();
                    for p in isi.chunks(2) {
                        if let [k, v] = p {
                            d.push((k.clone(), v.clone()));
                        }
                    }
                }
            }
            b't' => {
                let isi = sampai_tanda(&mut tumpuk)?;
                tumpuk.push(Nilai::Tuple(isi));
            }
            0x85..=0x87 => {
                let n = (op - 0x84) as usize;
                let isi = tumpuk.split_off(tumpuk.len().checked_sub(n)?);
                tumpuk.push(Nilai::Tuple(isi));
            }
            0x93 => {
                let nama = tumpuk.pop()?.teks()?;
                let modul = tumpuk.pop()?.teks()?;
                tumpuk.push(Nilai::Global(format!("{modul}.{nama}")));
            }
            b'c' => {
                let akhir1 = b[i..].iter().position(|&c| c == b'\n')? + i;
                let akhir2 = b[akhir1 + 1..].iter().position(|&c| c == b'\n')? + akhir1 + 1;
                let g = format!("{}.{}", String::from_utf8_lossy(&b[i..akhir1]), String::from_utf8_lossy(&b[akhir1 + 1..akhir2]));
                i = akhir2 + 1;
                tumpuk.push(Nilai::Global(g));
            }
            b'R' | 0x81 => {
                let arg = tumpuk.pop()?.daftar();
                let Nilai::Global(f) = tumpuk.pop()? else { return None };
                tumpuk.push(Nilai::Objek(std::rc::Rc::new(std::cell::RefCell::new((f, arg, None)))));
            }
            b'b' => {
                let state = tumpuk.pop()?;
                if let Nilai::Objek(o) = tumpuk.last()? {
                    o.borrow_mut().2 = Some(state);
                }
            }
            _ => return None, // opcode lain tidak dipakai orang.pkl
        }
    }
}

/// Array numpy float32 2 dimensi -> baris-baris vektor.
fn array_numpy(v: &Nilai) -> Option<Vec<Vec<f32>>> {
    let Nilai::Objek(o) = v else { return None };
    let o = o.borrow();
    let (bentuk, data) = if o.0.ends_with("_reconstruct") {
        let st = o.2.as_ref()?.daftar();
        (st.get(1)?.daftar(), st.get(4)?.clone())
    } else if o.0.ends_with("_frombuffer") {
        (o.1.get(2)?.daftar(), o.1.first()?.clone())
    } else {
        return None;
    };
    let Nilai::Byte(data) = data else { return None };
    let bentuk: Vec<usize> = bentuk.iter().filter_map(|x| if let Nilai::Int(n) = x { Some(*n as usize) } else { None }).collect();
    let kolom = *bentuk.last()?;
    if kolom == 0 || data.len() != bentuk.iter().product::<usize>() * 4 {
        return None;
    }
    let angka: Vec<f32> = data.chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    Some(angka.chunks(kolom).map(<[f32]>::to_vec).collect())
}

fn folder_pickle(v: &Nilai) -> Option<Folder> {
    let mut f = Folder {
        nama: v.ambil("nama")?.teks()?,
        isi: v.ambil("isi").map(|x| x.daftar().iter().filter_map(Nilai::teks).collect()).unwrap_or_default(),
        anak: v.ambil("anak").map(|x| x.daftar().iter().filter_map(folder_pickle).collect()).unwrap_or_default(),
    };
    // versi 1.2: folder "pisah per orang" jadi subfolder per orang
    if matches!(v.ambil("pisah"), Some(Nilai::Bool(true))) {
        pecah_per_orang(&mut f);
    }
    Some(f)
}

fn dari_pickle(b: &[u8]) -> Option<Orang> {
    let akar = urai_pickle(b)?;
    let mut o = Orang {
        nama: akar.ambil("nama").map(|x| x.daftar().iter().filter_map(Nilai::teks).collect()).unwrap_or_default(),
        susunan: akar.ambil("susunan").map(|x| x.daftar().iter().filter_map(folder_pickle).collect()).unwrap_or_default(),
        wajah: HashMap::new(),
    };
    if let Some(Nilai::Dict(d)) = akar.ambil("wajah") {
        for (k, v) in d.borrow().iter() {
            if let (Some(n), Some(a)) = (k.teks(), array_numpy(v)) {
                o.wajah.insert(n, a);
            }
        }
    }
    Some(o)
}

#[cfg(test)]
mod tes {
    use super::*;

    /// Dibuat dengan Python + numpy (protokol 4 dan 5), seperti orang.pkl versi lama.
    #[test]
    fn pickle_versi_python() {
        for f in ["tes/orang-p4.pkl", "tes/orang-p5.pkl"] {
            let o = dari_pickle(&fs::read(f).unwrap()).unwrap();
            assert_eq!(o.nama, vec!["Budi", "Sari Ayu"]);
            assert_eq!(o.wajah["Budi"].len(), 2);
            assert_eq!(o.wajah["Budi"][1][3], 0.5);
            assert_eq!(o.wajah["Sari Ayu"][0].len(), 512);
            assert_eq!(o.susunan.len(), 1);
            assert_eq!(o.susunan[0].nama, "Keluarga");
            assert!(o.susunan[0].isi.is_empty());
            assert_eq!(o.susunan[0].anak[0], Folder::baru("Budi", &["Budi"]));
        }
    }
}

#[cfg(test)]
#[test]
#[ignore]
fn baca_pkl_dari_env() {
    let o = dari_pickle(&fs::read(std::env::var("PF_PKL").unwrap()).unwrap()).unwrap();
    eprintln!("nama {:?} wajah {:?} susunan {}", o.nama, o.wajah.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>(), o.susunan.len());
}
