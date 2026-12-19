//! Aturan folder, salin/pindah, dan kembalikan. Tanpa tampilan, supaya mudah dites.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Satu folder di susunan buatan pengguna.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub nama: String,
    #[serde(default)]
    pub isi: Vec<String>,
    #[serde(default)]
    pub anak: Vec<Folder>,
}

impl Folder {
    #[cfg(test)]
    pub fn baru(nama: &str, isi: &[&str]) -> Folder {
        Folder { nama: nama.into(), isi: isi.iter().map(|s| s.to_string()).collect(), anak: vec![] }
    }
}

fn gabung(induk: &str, nama: &str) -> String {
    if induk.is_empty() { nama.to_string() } else { format!("{induk}\\{nama}") }
}

/// Susunan -> {nama orang: [jalur folder]}.
pub fn peta_susunan(susunan: &[Folder]) -> BTreeMap<String, Vec<String>> {
    fn isi(daftar: &[Folder], induk: &str, peta: &mut BTreeMap<String, Vec<String>>) {
        for f in daftar {
            let j = gabung(induk, &f.nama);
            for n in &f.isi {
                peta.entry(n.clone()).or_default().push(j.clone());
            }
            isi(&f.anak, &j, peta);
        }
    }
    let mut peta = BTreeMap::new();
    isi(susunan, "", &mut peta);
    peta
}

/// Folder tujuan (relatif) untuk satu foto dari nama orang di dalamnya.
/// Hanya folder buatan pengguna; satu folder = satu salinan; orang tanpa folder tidak disalin.
pub fn folder_untuk(nama: &BTreeSet<String>, peta: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut hasil: Vec<String> = vec![];
    for n in nama {
        for j in peta.get(n).into_iter().flatten() {
            if !hasil.contains(j) {
                hasil.push(j.clone());
            }
        }
    }
    hasil
}

/// Semua folder di susunan, urut seperti susunannya.
#[cfg(test)]
pub fn jalur_susunan(susunan: &[Folder]) -> Vec<String> {
    fn isi(daftar: &[Folder], induk: &str, out: &mut Vec<String>) {
        for f in daftar {
            let j = gabung(induk, &f.nama);
            out.push(j.clone());
            isi(&f.anak, &j, out);
        }
    }
    let mut out = vec![];
    isi(susunan, "", &mut out);
    out
}

/// Isi folder dipindah ke subfolder per orang.
pub fn pecah_per_orang(f: &mut Folder) {
    for n in std::mem::take(&mut f.isi) {
        match f.anak.iter_mut().find(|a| a.nama == n) {
            Some(a) if !a.isi.contains(&n) => a.isi.push(n),
            Some(_) => {}
            None => f.anak.push(Folder { nama: n.clone(), isi: vec![n], anak: vec![] }),
        }
    }
}

/// Ganti (atau hapus kalau `baru` None) nama orang di seluruh susunan.
pub fn susunan_ganti_nama(susunan: &mut [Folder], lama: &str, baru: Option<&str>) {
    for f in susunan {
        if f.isi.iter().any(|x| x == lama) {
            f.isi.retain(|x| x != lama);
            if let Some(b) = baru
                && !f.isi.iter().any(|x| x == b)
            {
                f.isi.push(b.to_string());
            }
        }
        susunan_ganti_nama(&mut f.anak, lama, baru);
    }
}

/// Folder di alamat `jalan` (indeks anak dari akar).
pub fn simpul<'a>(susunan: &'a [Folder], jalan: &[usize]) -> Option<&'a Folder> {
    let (&i, sisa) = jalan.split_first()?;
    let f = susunan.get(i)?;
    if sisa.is_empty() { Some(f) } else { simpul(&f.anak, sisa) }
}

pub fn simpul_mut<'a>(susunan: &'a mut [Folder], jalan: &[usize]) -> Option<&'a mut Folder> {
    let (&i, sisa) = jalan.split_first()?;
    let f = susunan.get_mut(i)?;
    if sisa.is_empty() { Some(f) } else { simpul_mut(&mut f.anak, sisa) }
}

pub fn jalur_simpul(susunan: &[Folder], jalan: &[usize]) -> String {
    (1..=jalan.len()).filter_map(|k| simpul(susunan, &jalan[..k])).map(|f| f.nama.as_str()).collect::<Vec<_>>().join("\\")
}

/// Nama folder yang boleh dipakai Windows (None kalau tidak boleh).
pub fn rapikan_nama_folder(n: &str) -> Option<String> {
    let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = n.trim_matches(|c| c == '.' || c == ' ').to_string();
    (!n.is_empty() && !n.chars().any(|c| "\\/:*?\"<>|".contains(c))).then_some(n)
}

/// Jalur tujuan untuk `src` di `folder`. None kalau foto yang sama (nama + ukuran) sudah ada.
/// Foto lain dengan nama file sama diberi nama "IMG (2).jpg".
pub fn tujuan_bebas(folder: &Path, src: &Path) -> Option<PathBuf> {
    let ukuran = fs::metadata(src).ok()?.len();
    let stem = src.file_stem()?.to_string_lossy().to_string();
    let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut dst = folder.join(format!("{stem}{ext}"));
    let mut n = 2;
    while let Ok(m) = fs::metadata(&dst) {
        if m.len() == ukuran {
            return None;
        }
        dst = folder.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    Some(dst)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Batch {
    pub waktu: String,
    pub mode: String,
    pub item: Vec<Vec<String>>, // [sumber, tujuan, jenis]; riwayat lama tanpa jenis
}

pub fn muat_riwayat(file: &Path) -> Vec<Batch> {
    fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn simpan_riwayat(file: &Path, r: &[Batch]) -> std::io::Result<()> {
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, serde_json::to_string_pretty(r)?)?;
    fs::rename(tmp, file)
}

pub fn waktu_sekarang() -> String {
    // waktu lokal ISO tanpa zona, seperti datetime.now().isoformat(timespec="seconds")
    use std::time::{SystemTime, UNIX_EPOCH};
    let det = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + zona_detik();
    let (hari, s) = (det.div_euclid(86400), det.rem_euclid(86400));
    let (y, m, d) = tanggal_dari_hari(hari);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
}

/// (tahun, bulan, tanggal) waktu lokal dari sebuah waktu file.
pub fn tanggal_lokal(t: std::time::SystemTime) -> (i64, i64, i64) {
    let det = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) + zona_detik();
    tanggal_dari_hari(det.div_euclid(86400))
}

/// Tanggal dari jumlah hari sejak 1970 (algoritma civil_from_days).
fn tanggal_dari_hari(hari: i64) -> (i64, i64, i64) {
    let z = hari + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

#[cfg(windows)]
pub fn zona_detik() -> i64 {
    #[repr(C)]
    struct Tzi {
        bias: i32,
        sisa: [u8; 168],
    }
    unsafe extern "system" {
        fn GetTimeZoneInformation(t: *mut Tzi) -> u32;
    }
    let mut t = Tzi { bias: 0, sisa: [0; 168] };
    // SAFETY: struct seukuran TIME_ZONE_INFORMATION (172 byte)
    let r = unsafe { GetTimeZoneInformation(&mut t) };
    // bias musim panas diabaikan: Indonesia tidak memakainya
    let _ = r;
    -(t.bias as i64) * 60
}

#[cfg(not(windows))]
pub fn zona_detik() -> i64 {
    0
}

/// plan: [(foto, [folder tujuan])]. mode "salin" atau "pindah".
/// Saat pindah, foto asli pindah ke folder pertama dan folder lain mendapat salinannya.
/// Mengembalikan (diproses, dilewati).
#[cfg(test)]
pub fn jalankan(plan: &[(PathBuf, Vec<PathBuf>)], mode: &str, riwayat: &Path) -> std::io::Result<(usize, usize)> {
    jalankan_dengan(plan, mode, riwayat, &mut |_, _, _| true)
}

/// Seperti `jalankan`, tapi `lapor(ke, foto, folder)` dipanggil sebelum tiap foto.
/// Kalau `lapor` mengembalikan false, proses berhenti di situ; yang sudah selesai tetap tercatat di riwayat.
pub fn jalankan_dengan(
    plan: &[(PathBuf, Vec<PathBuf>)],
    mode: &str,
    riwayat: &Path,
    lapor: &mut dyn FnMut(usize, &Path, &Path) -> bool,
) -> std::io::Result<(usize, usize)> {
    let mut batch = Batch { waktu: waktu_sekarang(), mode: mode.into(), item: vec![] };
    let (mut ok, mut lewat) = (0, 0);
    let mut hasil = Ok(());
    for (i, (src, folders)) in plan.iter().enumerate() {
        if !lapor(i, src, folders.first().map_or(src.as_path(), |f| f.as_path())) {
            break;
        }
        if !src.exists() {
            lewat += 1;
            continue;
        }
        let targets: Vec<PathBuf> = folders.iter().filter_map(|d| tujuan_bebas(d, src)).collect();
        if targets.is_empty() {
            lewat += 1;
            continue;
        }
        let mut asal = src.clone();
        let langkah = (|| -> std::io::Result<()> {
            for (n, dst) in targets.iter().enumerate() {
                fs::create_dir_all(dst.parent().unwrap())?;
                let s = src.to_string_lossy().to_string();
                let d = dst.to_string_lossy().to_string();
                if mode == "pindah" && n == 0 {
                    pindah(src, dst)?;
                    asal = dst.clone();
                    batch.item.push(vec![s, d, "pindah".into()]);
                } else {
                    fs::copy(&asal, dst)?;
                    salin_waktu(&asal, dst);
                    batch.item.push(vec![s, d, "salin".into()]);
                }
            }
            Ok(())
        })();
        if let Err(e) = langkah {
            hasil = Err(e);
            break;
        }
        ok += 1;
    }
    // yang sudah terjadi tetap dicatat walau ada yang gagal, supaya bisa dikembalikan
    if !batch.item.is_empty() {
        let mut r = muat_riwayat(riwayat);
        r.push(batch);
        simpan_riwayat(riwayat, &r)?;
    }
    hasil.map(|_| (ok, lewat))
}

fn pindah(src: &Path, dst: &Path) -> std::io::Result<()> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    // beda drive: salin lalu hapus aslinya
    fs::copy(src, dst)?;
    salin_waktu(src, dst);
    fs::remove_file(src)
}

/// Tanggal ubah ikut disalin, seperti shutil.copy2.
fn salin_waktu(src: &Path, dst: &Path) {
    if let (Ok(m), Ok(f)) = (fs::metadata(src), fs::OpenOptions::new().write(true).open(dst))
        && let Ok(t) = m.modified()
    {
        let _ = f.set_modified(t);
    }
}

/// Batalkan batch terakhir. Mengembalikan (berhasil, gagal).
#[cfg(test)]
pub fn kembalikan_terakhir(riwayat: &Path) -> std::io::Result<(usize, usize)> {
    kembalikan_terakhir_dengan(riwayat, &mut |_, _, _| true)
}

/// `lapor(ke, file, asal)` dipanggil sebelum tiap file; false = berhenti. File yang belum diproses tetap di riwayat.
pub fn kembalikan_terakhir_dengan(riwayat: &Path, lapor: &mut dyn FnMut(usize, &Path, &Path) -> bool) -> std::io::Result<(usize, usize)> {
    let mut r = muat_riwayat(riwayat);
    let Some(batch) = r.last_mut() else { return Ok((0, 0)) };
    let (mut ok, mut gagal) = (0, 0);
    let mut sisa = vec![];
    let semua = batch.item.clone();
    // dibalik: salinan dihapus dulu, baru foto yang dipindah dikembalikan
    for (k, (idx, item)) in semua.iter().enumerate().rev().enumerate() {
        let (src, dst) = (Path::new(&item[0]), Path::new(&item[1]));
        if !lapor(k, dst, src) {
            let mut s = semua[..=idx].to_vec();
            s.extend(sisa);
            sisa = s;
            break;
        }
        let jenis = item.get(2).map(String::as_str).unwrap_or(batch.mode.as_str());
        let langkah = || -> std::io::Result<()> {
            if !dst.exists() {
                return Err(std::io::ErrorKind::NotFound.into());
            }
            if jenis == "pindah" {
                if src.exists() {
                    return Err(std::io::ErrorKind::AlreadyExists.into());
                }
                if let Some(p) = src.parent() {
                    fs::create_dir_all(p)?;
                }
                pindah(dst, src)
            } else {
                let mut izin = fs::metadata(dst)?.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                izin.set_readonly(false);
                let _ = fs::set_permissions(dst, izin);
                fs::remove_file(dst)
            }
        };
        match langkah() {
            Ok(()) => ok += 1,
            Err(_) => {
                gagal += 1;
                sisa.insert(0, item.clone());
            }
        }
    }
    // riwayat hanya dihapus kalau semua berhasil; yang gagal atau belum diproses tetap tercatat
    if sisa.is_empty() {
        r.pop();
    } else {
        batch.item = sisa;
    }
    simpan_riwayat(riwayat, &r)?;
    Ok((ok, gagal))
}

pub fn angka_versi(v: &str) -> Vec<u32> {
    v.trim_start_matches(['v', 'V']).split('.').filter_map(|x| x.parse().ok()).collect()
}

/// Catatan rilis GitHub (markdown) jadi teks biasa untuk jendela pembaruan.
pub fn rapikan_catatan(teks: &str) -> String {
    let mut out = vec![];
    for baris in teks.lines() {
        let mut b = baris.trim().to_string();
        if b.is_empty() {
            continue;
        }
        if b.starts_with('|') {
            let sel: Vec<&str> = b.trim_matches('|').split('|').map(str::trim).collect();
            if sel.iter().all(|s| !s.is_empty() && s.chars().all(|c| "-: ".contains(c))) {
                continue; // garis pemisah tabel
            }
            b = sel.join("  ·  ");
        }
        b = b.trim_start_matches('#').trim().to_string();
        if let Some(x) = b.strip_prefix("- ").or_else(|| b.strip_prefix("* ")) {
            b = format!("•  {x}");
        }
        // [teks](link) -> teks
        while let Some(a) = b.find("](") {
            let Some(awal) = b[..a].rfind('[') else { break };
            let Some(akhir) = b[a..].find(')') else { break };
            b = format!("{}{}{}", &b[..awal], &b[awal + 1..a], &b[a + akhir + 1..]);
        }
        b = b.replace("**", "").replace('`', "");
        out.push(b);
    }
    out.join("\n")
}

#[cfg(test)]
mod tes {
    use super::*;

    fn set(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn contoh() -> Vec<Folder> {
        let mut besar = Folder::baru("Keluarga Besar", &[]);
        besar.anak = vec![Folder::baru("Keluarga Edo", &["Edo", "Istri", "Anak"]), Folder::baru("Kandung", &["Mama", "Papa"])];
        vec![besar]
    }

    #[test]
    fn aturan_folder() {
        let s = contoh();
        let p = peta_susunan(&s);
        let (edo, kandung) = ("Keluarga Besar\\Keluarga Edo", "Keluarga Besar\\Kandung");
        assert!(folder_untuk(&set(&[]), &p).is_empty());
        assert!(folder_untuk(&set(&["Budi"]), &p).is_empty());
        assert_eq!(folder_untuk(&set(&["Edo", "Istri", "Anak"]), &p), vec![edo]);
        assert_eq!(folder_untuk(&set(&["Edo", "Mama", "Papa", "Budi"]), &p), vec![edo, kandung]);
        assert_eq!(jalur_susunan(&s), vec!["Keluarga Besar", edo, kandung]);
        assert_eq!(jalur_simpul(&s, &[0, 1]), kandung);
    }

    #[test]
    fn ganti_nama_dan_per_orang() {
        let mut s = contoh();
        susunan_ganti_nama(&mut s, "Edo", Some("Kak Edo"));
        susunan_ganti_nama(&mut s, "Papa", None);
        assert_eq!(s[0].anak[0].isi, vec!["Istri", "Anak", "Kak Edo"]);
        assert_eq!(s[0].anak[1].isi, vec!["Mama"]);
        let mut f = Folder::baru("Kandung", &["Mama", "Papa"]);
        f.anak.push(Folder::baru("Mama", &[]));
        pecah_per_orang(&mut f);
        assert!(f.isi.is_empty());
        assert_eq!(f.anak, vec![Folder::baru("Mama", &["Mama"]), Folder::baru("Papa", &["Papa"])]);
        assert_eq!(rapikan_nama_folder("  Kel   Edo. "), Some("Kel Edo".into()));
        assert_eq!(rapikan_nama_folder("a/b"), None);
    }

    fn folder_tes(nama: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pf-tes-{nama}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn salin_nama_sama_dan_kembalikan() {
        let d = folder_tes("salin");
        let r = d.join("riwayat.json");
        for (sub, isi) in [("x", "satu"), ("y", "duaaa")] {
            fs::create_dir_all(d.join(sub)).unwrap();
            fs::write(d.join(sub).join("IMG.jpg"), isi).unwrap();
        }
        let gab = d.join("Gabung");
        let plan = vec![(d.join("x/IMG.jpg"), vec![gab.clone()]), (d.join("y/IMG.jpg"), vec![gab.clone()])];
        assert_eq!(jalankan(&plan, "salin", &r).unwrap(), (2, 0));
        let mut isi: Vec<_> = fs::read_dir(&gab).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        isi.sort();
        assert_eq!(isi, vec!["IMG (2).jpg", "IMG.jpg"]);
        assert_eq!(jalankan(&plan[1..], "salin", &r).unwrap(), (0, 1));
        assert_eq!(kembalikan_terakhir(&r).unwrap(), (2, 0));
        assert_eq!(fs::read_dir(&gab).unwrap().count(), 0);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn batal_di_tengah() {
        let d = folder_tes("batal");
        let r = d.join("riwayat.json");
        let plan: Vec<_> = (0..3)
            .map(|i| {
                let f = d.join(format!("{i}.jpg"));
                fs::write(&f, "x").unwrap();
                (f, vec![d.join("Tujuan")])
            })
            .collect();
        // berhenti sebelum foto ke-2: hanya 2 foto disalin dan tercatat
        assert_eq!(jalankan_dengan(&plan, "salin", &r, &mut |i, _, _| i < 2).unwrap(), (2, 0));
        assert_eq!(muat_riwayat(&r)[0].item.len(), 2);
        // kembalikan dibatalkan setelah 1 file: 1 file tersisa di riwayat
        assert_eq!(kembalikan_terakhir_dengan(&r, &mut |k, _, _| k < 1).unwrap(), (1, 0));
        assert_eq!(muat_riwayat(&r)[0].item.len(), 1);
        assert_eq!(kembalikan_terakhir(&r).unwrap(), (1, 0));
        assert!(muat_riwayat(&r).is_empty());
        assert_eq!(fs::read_dir(d.join("Tujuan")).unwrap().count(), 0);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn pindah_dua_folder_dan_riwayat_lama() {
        let d = folder_tes("pindah");
        let r = d.join("riwayat.json");
        let foto = d.join("a.jpg");
        fs::write(&foto, "isi").unwrap();
        let tujuan = vec![d.join("Budi"), d.join("Sari")];
        assert_eq!(jalankan(&[(foto.clone(), tujuan.clone())], "pindah", &r).unwrap(), (1, 0));
        assert!(!foto.exists());
        assert!(tujuan.iter().all(|t| fs::read_to_string(t.join("a.jpg")).unwrap() == "isi"));
        assert_eq!(jalankan(&[(foto.clone(), tujuan.clone())], "salin", &r).unwrap(), (0, 1));
        assert_eq!(kembalikan_terakhir(&r).unwrap(), (2, 0));
        assert!(foto.exists() && !tujuan.iter().any(|t| t.join("a.jpg").exists()));
        // riwayat versi lama: [sumber, tujuan] tanpa jenis, ditulis oleh versi Python
        fs::rename(&foto, tujuan[0].join("a.jpg")).unwrap();
        let lama = format!(
            "[{{\"waktu\": \"x\", \"mode\": \"pindah\", \"item\": [[{:?}, {:?}]]}}]",
            foto.to_string_lossy(),
            tujuan[0].join("a.jpg").to_string_lossy()
        );
        fs::write(&r, lama).unwrap();
        assert_eq!(kembalikan_terakhir(&r).unwrap(), (1, 0));
        assert!(foto.exists());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn versi_dan_catatan() {
        assert!(angka_versi("v1.10.0") > angka_versi("1.9.3") && angka_versi("1.9.3") > angka_versi("v1.0"));
        let c = rapikan_catatan("## Yang baru\n| File | Untuk |\n|---|---|\n| **A.exe** | semua |\n- Fitur `x`, lihat [README](https://x.y)");
        assert_eq!(c, "Yang baru\nFile  ·  Untuk\nA.exe  ·  semua\n•  Fitur x, lihat README");
        assert_eq!(waktu_sekarang().len(), 19);
    }

    /// Hitungan ulang setelah satu centang harus tetap cepat walau fotonya ribuan.
    #[test]
    fn hitung_ulang_cepat() {
        let nama: Vec<String> = (0..20).map(|i| format!("Orang {i}")).collect();
        let mut akar = Folder::baru("Keluarga", &[]);
        for k in nama.chunks(4) {
            let mut f = Folder::baru(&k[0], &[]);
            f.isi = k.to_vec();
            f.anak.push(Folder::baru("Sub", &[&k[1]]));
            akar.anak.push(f);
        }
        let susunan = vec![akar];
        let foto: Vec<BTreeSet<String>> = (0..10_000).map(|i| [&nama[i % 20], &nama[(i * 7) % 20]].into_iter().cloned().collect()).collect();
        let mulai = std::time::Instant::now();
        let peta = peta_susunan(&susunan);
        let total: usize = foto.iter().map(|n| folder_untuk(n, &peta).len()).sum();
        let lama = mulai.elapsed();
        assert!(total > 0);
        assert!(lama.as_millis() < 50, "10.000 foto butuh {lama:?}");
        eprintln!("10.000 foto, 20 nama: {lama:?}");
    }
}
