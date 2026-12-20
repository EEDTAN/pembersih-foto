//! Mode "Bersihkan foto mirip": kelompokkan foto yang mirip (foto beruntun, pose sedikit beda,
//! kamera bergeser), sarankan satu yang disimpan, sisanya dihapus ke Recycle Bin.

use super::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use crate::data::{folder_model, muat_cache};
use crate::pembaruan::{model_ada, unduh_model};
use crate::wajah::{Gambar, baca_minimal};
use crate::wajah::putar;

/// "Sidik jari" kecil sebuah foto: pola terang-gelap 9x8 (dHash), warna rata-rata 2x2,
/// resolusi asli (untuk memilih yang terbaik), dan ukuran mutu untuk "Foto kurang bagus".
#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::tampilan) struct Sidik {
    pola: u64,
    warna: [u8; 12],
    pub(in crate::tampilan) lebar: u32,
    pub(in crate::tampilan) tinggi: u32,
    /// rata-rata dan simpangan terang (0-255), rata-rata kepekatan warna, bagian putih-pucat (0-255)
    terang: u8,
    kontras: u8,
    jenuh: u8,
    putih: u8,
    /// ketajaman tepi pada gambar 128 px (kecil = buram)
    tajam: f32,
    /// ada merek/model kamera di EXIF
    kamera: bool,
    /// file tidak bisa dibuka
    rusak: bool,
}

/// Baca bagian awal JPEG saja: isi EXIF (APP1) dan resolusi (SOF). Berhenti sebelum data gambar.
fn kepala_jpeg(p: &Path) -> Option<(Option<Vec<u8>>, u32, u32)> {
    use std::io::Read;
    let mut f = std::io::BufReader::new(std::fs::File::open(p).ok()?);
    let mut h = [0u8; 4];
    f.read_exact(&mut h[..2]).ok()?;
    if h[..2] != [0xFF, 0xD8] {
        return None;
    }
    let mut exif = None;
    loop {
        f.read_exact(&mut h).ok()?;
        if h[0] != 0xFF {
            return None;
        }
        let panjang = u16::from_be_bytes([h[2], h[3]]) as usize;
        if panjang < 2 {
            return None;
        }
        match h[1] {
            0xDA | 0xD9 => return None,
            // SOF: tinggi lalu lebar
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                let mut sof = [0u8; 5];
                f.read_exact(&mut sof).ok()?;
                let (t, l) = (u16::from_be_bytes([sof[1], sof[2]]) as u32, u16::from_be_bytes([sof[3], sof[4]]) as u32);
                return Some((exif, l, t));
            }
            0xE1 if exif.is_none() => {
                let mut isi = vec![0; panjang - 2];
                f.read_exact(&mut isi).ok()?;
                if isi.starts_with(b"Exif\0\0") {
                    exif = Some(isi.split_off(6));
                }
            }
            _ => {
                f.seek_relative(panjang as i64 - 2).ok()?;
            }
        }
    }
}

/// Gambar mini yang disimpan kamera di dalam EXIF (sekitar 160x120), sudah diputar sesuai orientasi.
fn gambar_mini(e: &exif::Exif) -> Option<Gambar> {
    let angka = |tag| e.get_field(tag, exif::In::THUMBNAIL).and_then(|f| f.value.get_uint(0)).map(|v| v as usize);
    let (awal, panjang) = (angka(exif::Tag::JPEGInterchangeFormat)?, angka(exif::Tag::JPEGInterchangeFormatLength)?);
    let data = e.buf().get(awal..awal + panjang)?;
    let im = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).ok()?.to_rgb8();
    if im.width() < 64 {
        return None;
    }
    let o = e.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)).unwrap_or(1);
    Some(putar(Gambar { w: im.width() as usize, h: im.height() as usize, px: im.into_raw() }, o))
}

fn hitung_sidik(p: &Path) -> Sidik {
    // cepat: JPEG dari kamera/HP punya gambar mini di dalamnya, cukup baca bagian awal file
    let kepala = kepala_jpeg(p);
    let (lebar, tinggi) = match &kepala {
        Some((_, l, t)) => (*l, *t),
        None => image::image_dimensions(p).unwrap_or((0, 0)),
    };
    let (mut kamera, mut mini) = (false, None);
    if let Some((Some(e), ..)) = kepala
        && let Ok(e) = exif::Reader::new().read_raw(e)
    {
        kamera = [exif::Tag::Make, exif::Tag::Model].iter().any(|&t| e.get_field(t, exif::In::PRIMARY).is_some());
        mini = gambar_mini(&e);
    }
    let Some(g) = mini.or_else(|| baca_minimal(p, 96)) else {
        return Sidik { lebar, tinggi, rusak: true, ..Default::default() };
    };
    // gambar mini 4:3 dari foto 16:9 diberi pita hitam: potong sesuai bentuk foto aslinya
    let g = potong_bentuk(g, lebar, tinggi);
    let abu = |g: &Gambar, i: usize| g.px[i * 3] as f32 * 0.299 + g.px[i * 3 + 1] as f32 * 0.587 + g.px[i * 3 + 2] as f32 * 0.114;
    let k = ubah_ukuran(&g, 9, 8);
    let mut pola = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            if abu(&k, y * 9 + x) > abu(&k, y * 9 + x + 1) {
                pola |= 1 << (y * 8 + x);
            }
        }
    }
    let w = ubah_ukuran(&g, 2, 2);
    let mut warna = [0u8; 12];
    warna.copy_from_slice(&w.px[..12]);
    // ukuran mutu pada gambar 128 px
    let s = 128.0 / g.w.max(g.h).max(1) as f32;
    let t = ubah_ukuran(&g, ((g.w as f32 * s) as usize).max(3), ((g.h as f32 * s) as usize).max(3));
    let n = (t.w * t.h) as f32;
    let (mut jum, mut jum2, mut jen, mut put) = (0f32, 0f32, 0f32, 0f32);
    for i in 0..t.w * t.h {
        let (r, g2, b) = (t.px[i * 3] as f32, t.px[i * 3 + 1] as f32, t.px[i * 3 + 2] as f32);
        let a = abu(&t, i);
        let kepekatan = r.max(g2).max(b) - r.min(g2).min(b);
        jum += a;
        jum2 += a * a;
        jen += kepekatan;
        if a > 170.0 && kepekatan < 40.0 {
            put += 1.0;
        }
    }
    let rata = jum / n;
    let kontras = (jum2 / n - rata * rata).max(0.0).sqrt();
    let mut lap = 0f64;
    for y in 1..t.h - 1 {
        for x in 1..t.w - 1 {
            let i = y * t.w + x;
            let l = 4.0 * abu(&t, i) - abu(&t, i - 1) - abu(&t, i + 1) - abu(&t, i - t.w) - abu(&t, i + t.w);
            lap += (l * l) as f64;
        }
    }
    let tajam = (lap / ((t.w - 2) * (t.h - 2)).max(1) as f64) as f32;
    let u8_ = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    Sidik {
        pola,
        warna,
        lebar,
        tinggi,
        terang: u8_(rata),
        kontras: u8_(kontras),
        jenuh: u8_(jen / n),
        putih: u8_(put / n * 255.0),
        tajam,
        kamera,
        rusak: false,
    }
}

/// Potong gambar mini ke bentuk (perbandingan sisi) foto aslinya, kalau berbeda jelas.
fn potong_bentuk(g: Gambar, lebar: u32, tinggi: u32) -> Gambar {
    if lebar == 0 || tinggi == 0 {
        return g;
    }
    // gambar mini sudah diputar; sesuaikan arah ukuran asli
    let (aw, ah) = if (g.w >= g.h) == (lebar >= tinggi) { (lebar as f32, tinggi as f32) } else { (tinggi as f32, lebar as f32) };
    let (mut w, mut h) = (g.w, g.h);
    let h_seharusnya = g.w as f32 * ah / aw;
    if h_seharusnya < g.h as f32 * 0.92 {
        h = h_seharusnya.round().max(1.0) as usize;
    } else {
        let w_seharusnya = g.h as f32 * aw / ah;
        if w_seharusnya < g.w as f32 * 0.92 {
            w = w_seharusnya.round().max(1.0) as usize;
        }
    }
    if (w, h) == (g.w, g.h) {
        return g;
    }
    let (x0, y0) = ((g.w - w) / 2, (g.h - h) / 2);
    let mut px = Vec::with_capacity(w * h * 3);
    for y in y0..y0 + h {
        px.extend_from_slice(&g.px[(y * g.w + x0) * 3..(y * g.w + x0 + w) * 3]);
    }
    Gambar { w, h, px }
}

/// Tanda pengenal kelompok: daftar jalur fotonya, berurutan. Foto baru yang ikut masuk = kelompok baru.
fn kunci_kelompok(media: &[Media], ix: &[usize]) -> Vec<String> {
    let mut k: Vec<String> = ix.iter().map(|&i| media[i].jalur.to_string_lossy().into_owned()).collect();
    k.sort();
    k
}

/// `longgar` 0..1: makin besar, makin banyak foto dianggap mirip.
fn mirip(a: &Sidik, b: &Sidik, longgar: f32) -> bool {
    let (beda_pola, beda_warna) = beda(a, b);
    beda_pola <= 5.0 + 17.0 * longgar && beda_warna <= 10.0 + 30.0 * longgar
}

fn beda(a: &Sidik, b: &Sidik) -> (f32, f32) {
    let beda_pola = (a.pola ^ b.pola).count_ones() as f32;
    let beda_warna = a.warna.iter().zip(&b.warna).map(|(x, y)| (*x as f32 - *y as f32).abs()).sum::<f32>() / 12.0;
    (beda_pola, beda_warna)
}

/// Urutkan isi kelompok: yang terbaik dulu, lalu selalu foto yang paling mirip dengan foto sebelumnya,
/// supaya foto yang hampir kembar berjejer.
fn urut_berantai(mut sisa: Vec<usize>, awal: usize, sidik: impl Fn(usize) -> Sidik) -> Vec<usize> {
    sisa.retain(|&a| a != awal);
    let mut hasil = vec![awal];
    while !sisa.is_empty() {
        let akhir = sidik(*hasil.last().unwrap());
        let (k, _) = sisa
            .iter()
            .enumerate()
            .map(|(k, &a)| {
                let (p, w) = beda(&akhir, &sidik(a));
                (k, p + w / 2.0)
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .unwrap();
        hasil.push(sisa.swap_remove(k));
    }
    hasil
}

/// Foto hanya dibandingkan dengan foto yang diambil berdekatan (30 menit, paling banyak 40 foto ke depan),
/// supaya foto di tempat yang mirip tapi hari berbeda tidak dicampur, dan tetap cepat untuk puluhan ribu foto.
const JEDA_DETIK: u64 = 30 * 60;
const TETANGGA: usize = 40;

fn kelompok_mirip(media: &[Media], sidik: &HashMap<PathBuf, Sidik>, longgar: f32, lewati: &HashSet<String>) -> Vec<(String, Vec<usize>, usize)> {
    let ada: Vec<(usize, &Sidik)> = media
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.video && !lewati.contains(m.jalur.to_string_lossy().as_ref()))
        .filter_map(|(i, m)| Some((i, sidik.get(&m.jalur).filter(|s| !s.rusak)?)))
        .collect();
    let mut induk: Vec<usize> = (0..ada.len()).collect();
    fn akar(induk: &mut [usize], mut x: usize) -> usize {
        while induk[x] != x {
            induk[x] = induk[induk[x]];
            x = induk[x];
        }
        x
    }
    for a in 0..ada.len() {
        let ta = detik(media[ada[a].0].waktu);
        for b in a + 1..(a + 1 + TETANGGA).min(ada.len()) {
            // media urut dari yang terbaru, jadi jarak waktu makin jauh
            if ta.abs_diff(detik(media[ada[b].0].waktu)) > JEDA_DETIK {
                break;
            }
            if mirip(ada[a].1, ada[b].1, longgar) {
                let (x, y) = (akar(&mut induk, a), akar(&mut induk, b));
                induk[y] = x;
            }
        }
    }
    let mut grup: HashMap<usize, Vec<usize>> = HashMap::new();
    for a in 0..ada.len() {
        let r = akar(&mut induk, a);
        grup.entry(r).or_default().push(a);
    }
    let mut hasil: Vec<(String, Vec<usize>, usize)> = grup
        .into_values()
        .filter(|g| g.len() >= 2)
        .map(|g| {
            // yang disarankan disimpan: resolusi terbesar, lalu file terbesar.
            // (ketajaman sengaja tidak dipakai: foto hasil edit atau kompresi terbaca "lebih tajam" dari aslinya)
            let unggul = *g.iter().max_by_key(|&&a| (ada[a].1.lebar as u64 * ada[a].1.tinggi as u64, media[ada[a].0].ukuran)).unwrap_or(&g[0]);
            let terbaru = g.iter().map(|&a| ada[a].0).min().unwrap();
            let ix: Vec<usize> = urut_berantai(g, unggul, |a| *ada[a].1).into_iter().map(|a| ada[a].0).collect();
            (tanggal_teks(media[terbaru].waktu), ix, ada[unggul].0)
        })
        .collect();
    hasil.sort_by_key(|(_, ix, _)| *ix.iter().min().unwrap());
    hasil
}

/// Kategori "Foto kurang bagus" (nama panjang, label pendek). Foto tampil di kategori pertama yang cocok.
pub(in crate::tampilan) const KATEGORI: [(&str, &str); 12] = [
    ("Kembar persis", "Kembar"),
    ("File rusak", "Rusak"),
    ("Hampir polos", "Polos"),
    ("Buram", "Buram"),
    ("Terlalu gelap", "Gelap"),
    ("Terlalu terang", "Terang"),
    ("Tangkapan layar", "Tangkapan layar"),
    ("Kiriman WhatsApp", "WhatsApp"),
    ("Dokumen atau struk", "Dokumen"),
    ("Resolusi kecil", "Resolusi kecil"),
    ("Gambar unduhan", "Tanpa data kamera"),
    ("Tanpa orang", "Tanpa orang"),
];
pub(in crate::tampilan) const TANPA_ORANG: usize = 11;
// ponytail: ambang tetap hasil uji foto HP; geser kalau terlalu banyak/sedikit yang tersaring
const AMBANG_BURAM: f32 = 100.0;

/// Label pendek semua alasan sebuah foto, misalnya "Buram · Gelap".
pub(in crate::tampilan) fn teks_alasan(bit: u16) -> String {
    (0..12).filter(|k| bit & (1 << k) != 0).map(|k| KATEGORI[k].1).collect::<Vec<_>>().join(" · ")
}

/// Alasan sebuah foto disarankan dihapus (selain kembar), sebagai bit nomor KATEGORI.
fn alasan_foto(m: &Media, s: &Sidik, orang: Option<bool>) -> u16 {
    if s.rusak {
        // HEIC, TIFF, BMP, GIF memang tidak bisa dibaca aplikasi ini: jangan dicap rusak
        let bisa_dibaca = m.jalur.extension().is_some_and(|e| crate::pindai::EXT.contains(&e.to_string_lossy().to_lowercase().as_str()));
        return if bisa_dibaca { 1 << 1 } else { 0 };
    }
    let jalur = m.jalur.to_string_lossy().to_lowercase();
    let file = m.jalur.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let png = file.ends_with(".png");
    // PNG tanpa data kamera berbentuk layar (memanjang, misalnya 9:19 di HP atau 16:9 di PC)
    let bentuk_layar = s.lebar.min(s.tinggi) > 0 && s.lebar.max(s.tinggi) as f32 / s.lebar.min(s.tinggi) as f32 >= 1.6;
    let layar = ["screenshot", "screen_shot", "screencapture", "tangkapan layar", "tangkapan_layar"].iter().any(|k| jalur.contains(k)) || (png && !s.kamera && bentuk_layar);
    let wa = jalur.contains("whatsapp") || (file.starts_with("img-") && file.contains("-wa"));
    let sisi = s.lebar.max(s.tinggi);
    let mut a = 0u16;
    for (k, ya) in [
        (2, s.kontras < 10),
        (3, s.kontras >= 10 && s.tajam < AMBANG_BURAM && !layar),
        (4, s.terang < 35),
        (5, s.terang > 225),
        (6, layar),
        (7, wa),
        (8, s.putih > 165 && s.jenuh < 20 && s.kontras > 50),
        (9, sisi > 0 && sisi < 1000),
        (10, !s.kamera && !layar && !wa),
        (TANPA_ORANG, orang == Some(false)),
    ] {
        if ya {
            a |= 1 << k;
        }
    }
    a
}

/// Susun "Foto kurang bagus": kelompok per kategori, foto yang disarankan disimpan (salinan kembar), alasan per foto,
/// dan jumlah foto per kategori.
#[allow(clippy::type_complexity)]
fn kategori_kurang(
    media: &[Media],
    sidik: &HashMap<PathBuf, Sidik>,
    orang: &HashMap<PathBuf, bool>,
    mati: u16,
    lewati: &HashSet<String>,
) -> (Vec<(String, Vec<usize>)>, HashSet<usize>, HashMap<usize, u16>, [usize; 12]) {
    let foto: Vec<(usize, &Sidik)> = media
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.video && !lewati.contains(m.jalur.to_string_lossy().as_ref()))
        .filter_map(|(i, m)| Some((i, sidik.get(&m.jalur)?)))
        .collect();
    let mut alasan: HashMap<usize, u16> = HashMap::new();
    let mut unggul = HashSet::new();
    // kembar persis: ukuran file, pola, warna, dan resolusi sama; salinan dengan jalur terpendek disimpan
    let mut kembar: HashMap<(u64, u64, [u8; 12], u32, u32), Vec<usize>> = HashMap::new();
    for &(i, s) in &foto {
        if !s.rusak {
            kembar.entry((media[i].ukuran, s.pola, s.warna, s.lebar, s.tinggi)).or_default().push(i);
        }
    }
    let mut grup_kembar: Vec<Vec<usize>> = kembar.into_values().filter(|g| g.len() >= 2).collect();
    for g in &mut grup_kembar {
        g.sort_by_key(|&i| (media[i].jalur.as_os_str().len(), i));
        unggul.insert(g[0]);
        for &i in &g[1..] {
            alasan.insert(i, 1);
        }
    }
    for &(i, s) in &foto {
        if unggul.contains(&i) {
            continue;
        }
        let a = alasan_foto(&media[i], s, orang.get(&media[i].jalur).copied());
        if a != 0 {
            *alasan.entry(i).or_insert(0) |= a;
        }
    }
    let mut jumlah = [0usize; 12];
    for a in alasan.values() {
        for (k, j) in jumlah.iter_mut().enumerate() {
            if a & (1 << k) != 0 {
                *j += 1;
            }
        }
    }
    let mut isi: Vec<Vec<usize>> = vec![vec![]; 12];
    if mati & 1 == 0 {
        grup_kembar.sort_by_key(|g| g[0]);
        for g in &grup_kembar {
            isi[0].extend(g);
        }
    } else {
        unggul.clear();
    }
    for (&i, &a) in &alasan {
        let tampil = a & !mati & !1;
        if tampil == 0 || (a & 1 != 0 && mati & 1 == 0) {
            continue;
        }
        isi[tampil.trailing_zeros() as usize].push(i);
    }
    let kelompok = isi
        .into_iter()
        .enumerate()
        .filter(|(_, ix)| !ix.is_empty())
        .map(|(k, mut ix)| {
            if k != 0 {
                ix.sort();
            }
            (KATEGORI[k].0.to_string(), ix)
        })
        .collect();
    (kelompok, unggul, alasan, jumlah)
}

/// Pindahkan file ke Recycle Bin (bisa dipulihkan).
#[cfg(windows)]
fn ke_tempat_sampah(p: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[repr(C)]
    struct Op {
        hwnd: isize,
        fungsi: u32,
        dari: *const u16,
        ke: *const u16,
        bendera: u16,
        batal: i32,
        peta: *mut std::ffi::c_void,
        judul: *const u16,
    }
    unsafe extern "system" {
        fn SHFileOperationW(op: *mut Op) -> i32;
    }
    // daftar jalur diakhiri dua nol
    let jalur: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    // FO_DELETE = 3; FOF_SILENT 0x4 | FOF_NOCONFIRMATION 0x10 | FOF_ALLOWUNDO 0x40 | FOF_NOERRORUI 0x400
    let mut op = Op { hwnd: 0, fungsi: 3, dari: jalur.as_ptr(), ke: std::ptr::null(), bendera: 0x454, batal: 0, peta: std::ptr::null_mut(), judul: std::ptr::null() };
    // SAFETY: struct sesuai SHFILEOPSTRUCTW, jalur hidup selama panggilan
    let r = unsafe { SHFileOperationW(&mut op) };
    if r == 0 && op.batal == 0 { Ok(()) } else { Err(std::io::Error::other(format!("kode {r}"))) }
}

#[cfg(not(windows))]
fn ke_tempat_sampah(p: &Path) -> std::io::Result<()> {
    std::fs::remove_file(p)
}

impl App {
    /// Masuk ke mode dari layar depan. Pilih dan Bersih memakai daftar foto yang sama.
    pub(in crate::tampilan) fn masuk_mode(&mut self, mode: Mode) {
        let ganti = self.mode != mode;
        self.mode = mode;
        if !ganti || mode == Mode::Wajah {
            return;
        }
        self.pl.dipilih.clear();
        self.pl.jangkar = None;
        self.pl.manual.clear();
        self.susun();
        if mode == Mode::Bersih && !self.pl.media.is_empty() {
            self.mulai_sidik();
        }
    }

    /// Susun ulang kelompok sesuai mode: per bulan (Pilih) atau per kemiripan (Bersih).
    pub(super) fn susun(&mut self) {
        let pl = &mut self.pl;
        if pl.longgar == 0.0 {
            pl.longgar = std::env::var("PF_DEMO_LONGGAR").ok().and_then(|v| v.parse().ok()).unwrap_or(0.5);
        }
        if !pl.kat_siap {
            pl.kat_siap = true;
            pl.kat_mati = std::env::var("PF_DEMO_KATMATI").ok().and_then(|v| v.parse().ok()).unwrap_or(1 << TANPA_ORANG);
            pl.bagian = std::env::var("PF_DEMO_BAGIAN").ok().and_then(|v| v.parse().ok()).unwrap_or(0).min(1);
        }
        let lewati = pl.foto_disimpan.get_or_insert_with(|| {
            std::fs::read(crate::data::folder_data().join("foto_disimpan.bin")).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default()
        });
        if self.mode != Mode::Bersih {
            pl.kelompok = per_bulan(&pl.media, pl.jenis);
            pl.unggul.clear();
            return;
        }
        let disimpan = pl.disimpan.get_or_insert_with(|| {
            std::fs::read(crate::data::folder_data().join("kelompok_disimpan.bin")).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default()
        });
        pl.tersembunyi.clear();
        if pl.bagian == 1 {
            let (k, unggul, alasan, jumlah) = kategori_kurang(&pl.media, &pl.sidik, &pl.orang, pl.kat_mati, lewati);
            pl.unggul = unggul;
            pl.alasan = alasan;
            pl.kat_jumlah = jumlah;
            pl.dipilih.clear();
            for (_, ix) in &k {
                for &i in ix {
                    if pl.manual.get(&pl.media[i].jalur).copied().unwrap_or(false) {
                        pl.dipilih.insert(i);
                    }
                }
            }
            pl.kelompok = k;
            return;
        }
        let mut k = kelompok_mirip(&pl.media, &pl.sidik, pl.longgar, lewati);
        k.retain(|(_, ix, _)| {
            let kunci = kunci_kelompok(&pl.media, ix);
            let simpan = disimpan.contains(&kunci);
            if simpan {
                pl.tersembunyi.push(kunci);
            }
            !simpan
        });
        pl.dipilih.clear();
        pl.unggul.clear();
        for (_, ix, unggul) in &k {
            pl.unggul.insert(*unggul);
            for &i in ix {
                // aplikasi hanya memberi saran; yang dihapus hanya yang dipilih sendiri
                let hapus = pl.manual.get(&pl.media[i].jalur).copied().unwrap_or(false);
                if hapus {
                    pl.dipilih.insert(i);
                }
            }
        }
        pl.kelompok = k.into_iter().map(|(j, ix, _)| (j, ix)).collect();
    }

    /// Hitung sidik semua foto di belakang layar (yang sudah pernah dihitung diambil dari ingatan).
    pub(super) fn mulai_sidik(&mut self) {
        if let Some(h) = self.pl.sidik_henti.take() {
            h.store(true, Ordering::Relaxed);
        }
        let henti = Arc::new(AtomicBool::new(false));
        self.pl.sidik_henti = Some(henti.clone());
        let foto: Vec<(PathBuf, u64, u64)> =
            self.pl.media.iter().filter(|m| !m.video && !self.pl.sidik.contains_key(&m.jalur)).map(|m| (m.jalur.clone(), m.ukuran, detik(m.waktu))).collect();
        let total = self.pl.media.iter().filter(|m| !m.video).count();
        let sudah = total - foto.len();
        let (folder, k) = (self.pl.folder.clone(), self.kirim());
        std::thread::spawn(move || {
            use rayon::prelude::*;
            let jam = std::time::Instant::now();
            let berkas = crate::data::folder_data().join("sidik_foto4.bin");
            let mut ingat: HashMap<String, (u64, u64, Sidik)> = std::fs::read(&berkas).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default();
            let mut baru = 0;
            let mut n = sudah;
            // per potong supaya kelompok pertama cepat tampil, dan berhenti kalau folder diganti
            for potong in foto.chunks(256) {
                if henti.load(Ordering::Relaxed) {
                    return;
                }
                let hasil: Vec<(PathBuf, Option<Sidik>, bool)> = potong
                    .par_iter()
                    .map(|(p, u, t)| match ingat.get(p.to_string_lossy().as_ref()) {
                        Some(&(u2, t2, s)) if u2 == *u && t2 == *t => (p.clone(), Some(s), false),
                        _ => (p.clone(), Some(hitung_sidik(p)), true),
                    })
                    .collect();
                let mut kirim = vec![];
                for ((p, s, dihitung), (_, u, t)) in hasil.into_iter().zip(potong) {
                    if let Some(s) = s {
                        if dihitung {
                            ingat.insert(p.to_string_lossy().into_owned(), (*u, *t, s));
                            baru += 1;
                        }
                        kirim.push((p, s));
                    }
                }
                n += potong.len();
                k(Kabar::Sidik(folder.clone(), kirim, n, total));
            }
            if baru > 0
                && let Ok(b) = bincode::serialize(&ingat)
            {
                let _ = std::fs::write(&berkas, b);
            }
            if std::env::var_os("PF_SHOT").is_some() {
                eprintln!("sidik: {} foto ({baru} baru) dalam {} ms", total, jam.elapsed().as_millis());
                if std::env::var_os("PF_DEMO_SIDIK_KELUAR").is_some() {
                    std::process::exit(0);
                }
            }
            k(Kabar::Sidik(folder, vec![], total, total));
        });
    }

    pub(in crate::tampilan) fn sidik_masuk(&mut self, folder: &str, isi: Vec<(PathBuf, Sidik)>, n: usize, total: usize) {
        if folder != self.pl.folder || self.mode != Mode::Bersih {
            return;
        }
        self.pl.sidik.extend(isi);
        self.pl.memeriksa = n < total;
        self.susun();
        let grup = self.pl.kelompok.len();
        let kurang: usize = self.pl.kelompok.iter().map(|(_, ix)| ix.len()).sum::<usize>() - self.pl.unggul.len();
        if n < total {
            self.status = if self.pl.bagian == 1 {
                format!("Memeriksa foto... {} dari {}. Ditemukan {} foto kurang bagus sejauh ini.", ribuan(n), ribuan(total), ribuan(kurang))
            } else {
                format!("Memeriksa kemiripan foto... {} dari {}. Ditemukan {} kelompok sejauh ini.", ribuan(n), ribuan(total), ribuan(grup))
            };
            self.progres = n as f32 / total.max(1) as f32;
        } else {
            // PF_DEMO_SIMPAN=1: tekan "Simpan semua" di kelompok pertama (uji)
            if self.demo.is_some() && std::env::var_os("PF_DEMO_SIMPAN").is_some() && !self.pl.demo_aksi {
                self.pl.demo_aksi = true;
                self.simpan_kelompok(0);
            }
            // PF_DEMO_HAPUS=1: langsung hapus saran setelah selesai (sekali; hanya untuk folder uji)
            if self.demo.is_some() && std::env::var_os("PF_DEMO_HAPUS").is_some() && !self.pl.demo_aksi {
                self.pl.demo_aksi = true;
                self.pilih_bukan_terbaik();
                self.hapus_pilihan();
            }
            self.progres = 0.0;
            self.status = if self.pl.bagian == 1 {
                format!("{} foto diperiksa. {} foto disarankan dihapus. Periksa dulu, lalu klik Hapus.", ribuan(total), ribuan(kurang))
            } else if grup == 0 {
                format!("{} foto diperiksa. Tidak ada foto yang mirip.", ribuan(total))
            } else {
                format!("{} foto diperiksa. Ditemukan {} kelompok foto mirip. Periksa dulu, lalu klik Hapus.", ribuan(total), ribuan(grup))
            };
        }
    }

    pub(super) fn henti_orang(&mut self) {
        if let Some(h) = self.pl.orang_henti.take() {
            h.store(true, Ordering::Relaxed);
        }
        self.pl.orang_n = (0, 0);
        self.pl.orang_pesan.clear();
    }

    /// Periksa "ada orang" di semua foto di belakang layar dengan pendeteksi wajah. Hasil pindai wajah
    /// (mode Kelompokkan per wajah) dan hasil periksa sebelumnya dipakai ulang.
    fn mulai_orang(&mut self) {
        let henti = Arc::new(AtomicBool::new(false));
        self.pl.orang_henti = Some(henti.clone());
        let semua: Vec<PathBuf> = self.pl.media.iter().filter(|m| !m.video).map(|m| m.jalur.clone()).collect();
        let foto: Vec<PathBuf> = semua.iter().filter(|p| !self.pl.orang.contains_key(*p) && !self.pl.sidik.get(*p).is_some_and(|s| s.rusak)).cloned().collect();
        let total = foto.len();
        if total == 0 {
            return;
        }
        self.pl.orang_n = (0, total);
        let (folder, k, mesin) = (self.pl.folder.clone(), self.kirim(), self.mesin.clone());
        std::thread::spawn(move || {
            use rayon::prelude::*;
            let berkas = crate::data::folder_data().join("orang_foto.bin");
            let hasil = (|| -> Result<(), String> {
                let mut ingat: HashMap<String, (u64, i64, bool)> = std::fs::read(&berkas).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default();
                let tanda = |p: &Path| -> Option<(u64, i64)> {
                    let m = std::fs::metadata(p).ok()?;
                    Some((m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64))
                };
                let mut perlu = vec![];
                let mut kirim = vec![];
                {
                    let wajah = muat_cache();
                    for p in foto {
                        let Some(sig) = tanda(&p) else { continue };
                        let kunci = p.to_string_lossy().into_owned();
                        if let Some(r) = wajah.get(&kunci).filter(|r| r.sig == sig && !r.gagal) {
                            kirim.push((p, !r.wajah.is_empty()));
                        } else if let Some(&(_, _, o)) = ingat.get(&kunci).filter(|x| (x.0, x.1) == sig) {
                            kirim.push((p, o));
                        } else {
                            perlu.push((p, sig, kunci));
                        }
                    }
                }
                let mut n = kirim.len();
                k(Kabar::Orang(folder.clone(), kirim, n, total));
                if perlu.is_empty() {
                    return Ok(());
                }
                let mut m = mesin.lock().map_err(|e| e.to_string())?;
                if m.is_none() {
                    if !model_ada() {
                        k(Kabar::OrangPesan("Mengunduh model wajah (sekali saja)...".into()));
                        unduh_model(&|_, _| {})?;
                    }
                    k(Kabar::OrangPesan("Memuat model wajah...".into()));
                    *m = Some(crate::wajah::Mesin::muat(&folder_model())?);
                }
                let mesin = m.as_mut().unwrap();
                for (c, potong) in perlu.chunks(16).enumerate() {
                    if henti.load(Ordering::Relaxed) {
                        break;
                    }
                    let gambar: Vec<Option<Gambar>> = potong.par_iter().map(|(p, ..)| baca_minimal(p, 480)).collect();
                    let mut kirim = vec![];
                    for ((p, sig, kunci), g) in potong.iter().zip(gambar) {
                        // foto yang tidak terbaca tidak disarankan sebagai "tanpa orang"
                        let ada = match g {
                            Some(g) => mesin.ada_wajah(&g)?,
                            None => true,
                        };
                        ingat.insert(kunci.clone(), (sig.0, sig.1, ada));
                        kirim.push((p.clone(), ada));
                    }
                    n += potong.len();
                    k(Kabar::Orang(folder.clone(), kirim, n, total));
                    if c % 16 == 15
                        && let Ok(b) = bincode::serialize(&ingat)
                    {
                        let _ = std::fs::write(&berkas, b);
                    }
                }
                if let Ok(b) = bincode::serialize(&ingat) {
                    let _ = std::fs::write(&berkas, b);
                }
                Ok(())
            })();
            if let Err(e) = hasil {
                k(Kabar::OrangPesan(format!("Pemeriksaan orang di foto gagal: {e}")));
            }
        });
    }

    pub(in crate::tampilan) fn orang_masuk(&mut self, folder: &str, isi: Vec<(PathBuf, bool)>, n: usize, total: usize) {
        if folder != self.pl.folder || self.mode != Mode::Bersih || self.pl.orang_henti.is_none() {
            return;
        }
        self.pl.orang.extend(isi);
        self.pl.orang_n = (n, total);
        self.pl.orang_pesan.clear();
        if self.pl.bagian == 1 {
            self.susun();
        }
        if n >= total {
            self.pl.orang_n = (0, 0);
            self.status = format!("Selesai memeriksa orang di {} foto.", ribuan(total));
        } else {
            self.status = format!("Memeriksa orang di foto... {} dari {}.", ribuan(n), ribuan(total));
        }
    }

    /// Foto yang diputuskan "simpan": tidak disarankan lagi, diingat antar sesi.
    fn simpan_foto(&mut self, ix: &[usize]) {
        let jalur: Vec<PathBuf> = ix.iter().filter_map(|&i| self.pl.media.get(i)).map(|m| m.jalur.clone()).collect();
        let d = self.pl.foto_disimpan.get_or_insert_default();
        for p in &jalur {
            d.insert(p.to_string_lossy().into_owned());
            self.pl.manual.remove(p);
        }
        self.simpan_ingatan_foto();
        self.susun();
    }

    fn simpan_ingatan_foto(&self) {
        if let Some(d) = &self.pl.foto_disimpan
            && let Ok(b) = bincode::serialize(d)
        {
            let _ = std::fs::write(crate::data::folder_data().join("foto_disimpan.bin"), b);
        }
    }

    // ---------------- tampilan ----------------

    pub(in crate::tampilan) fn ui_bersih(&mut self, ui: &mut Ui) {
        if self.pl.bagian == 1 && self.pl.kat_mati & (1 << TANPA_ORANG) == 0 && !self.pl.memeriksa && self.pl.orang_henti.is_none() && !self.pl.media.is_empty() {
            self.mulai_orang();
        }
        egui::Panel::bottom("bawah-bersih")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 24, top: 4, bottom: 14 }))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.bawah(ui));
        egui::Panel::left("kiri-bersih")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 12, top: 14, bottom: 8 }))
            .exact_size(340.0)
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.kiri_bersih(ui));
        // klik tangan sendiri dicatat, supaya tidak tertimpa saran saat kelompok disusun ulang
        let sebelum = self.pl.dipilih.clone();
        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 12, right: 24, top: 24, bottom: 8 }))
            .show(ui, |ui| self.kanan_pilih(ui));
        if sebelum != self.pl.dipilih {
            for &i in sebelum.symmetric_difference(&self.pl.dipilih) {
                if let Some(m) = self.pl.media.get(i) {
                    self.pl.manual.insert(m.jalur.clone(), self.pl.dipilih.contains(&i));
                }
            }
        }
    }

    fn kiri_bersih(&mut self, ui: &mut Ui) {
        ui.set_width(304.0);
        self.tautan_beranda(ui);
        let ukuran: u64 = self.pl.dipilih.iter().filter_map(|&i| self.pl.media.get(i)).map(|m| m.ukuran).sum();
        kartu(26).fill(UNGU_TUA).inner_margin(Margin::symmetric(20, 12)).show(ui, |ui| {
            ui.set_width(264.0);
            ui.vertical_centered(|ui| {
                let n = ui.ctx().animate_value_with_time(Id::unique("jumlah-hapus"), self.pl.dipilih.len() as f32, 0.3).round() as usize;
                ui.label(t(format!("{} akan dihapus", ribuan(n)), 30.0, true, Color32::WHITE));
                let jumlah = if self.pl.bagian == 1 {
                    let n: usize = self.pl.kelompok.iter().map(|(_, ix)| ix.len()).sum::<usize>() - self.pl.unggul.len();
                    format!("{} foto kurang bagus", ribuan(n))
                } else {
                    format!("{} kelompok foto mirip", ribuan(self.pl.kelompok.len()))
                };
                let sub = if self.pl.media.is_empty() {
                    "Belum ada folder yang dibuka".to_string()
                } else if ukuran == 0 {
                    jumlah
                } else {
                    format!("{}  ·  {jumlah}", ukuran_teks(ukuran))
                };
                ui.label(t(sub, 13.0, false, LILA));
                if !self.pl.folder.is_empty() {
                    ui.add_space(2.0);
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                    let lebar = r.width();
                    let g = ui.painter().layout_no_wrap(self.pl.folder.clone(), huruf(12.0, false), Color32::WHITE);
                    let x = r.center().x - g.size().x.min(lebar) / 2.0;
                    teks_pendek(ui.painter(), pos2(x, r.center().y), &self.pl.folder, huruf(12.0, false), Color32::WHITE, lebar);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 254.0) / 2.0);
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let bisa = !self.pl.memindai;
                    if tombol_hidup(ui, t("Buka folder foto", 14.0, true, Color32::WHITE), warna(0x4B23B0), warna(0x5E33CC), 14, vec2(122.0, 40.0), bisa).clicked() {
                        self.pilih_sumber();
                    }
                    let teks = if self.pl.memindai { "Membaca..." } else { "Muat ulang" };
                    let ada = bisa && !self.pl.folder.is_empty();
                    if tombol_hidup(ui, t(teks, 14.0, true, UNGU_TUA), Color32::WHITE, warna(0xEDE6FF), 14, vec2(122.0, 40.0), ada).clicked() {
                        self.pindai_media();
                    }
                });
            });
        });
        ui.add_space(10.0);
        kartu(22).inner_margin(Margin { left: 18, right: 18, top: 14, bottom: 16 }).show(ui, |ui| {
            ui.set_width(268.0);
            if self.pl.bagian == 1 {
                ui.label(t("Kategori", 16.0, true, TEKS));
                ui.add(egui::Label::new(t("Centang kategori yang mau ditampilkan. Ini hanya perkiraan, periksa dulu sebelum menghapus.", 12.0, false, REDUP)).wrap());
                ui.add_space(4.0);
                let baris_bawah = 2.0 * (!self.pl.dipilih.is_empty()) as u8 as f32 + self.pl.foto_disimpan.as_ref().is_some_and(|d| !d.is_empty()) as u8 as f32;
                let tinggi = (ui.available_height() - 150.0 - 30.0 * baris_bawah).clamp(90.0, 420.0);
                ScrollArea::vertical().id_salt("kategori").max_height(tinggi).auto_shrink([false, true]).show(ui, |ui| {
                    for (k, (nama, _)) in KATEGORI.iter().enumerate() {
                        let on = self.pl.kat_mati & (1 << k) == 0;
                        let teks = if k == TANPA_ORANG && self.pl.orang_n.1 > 0 {
                            format!("{nama} (memeriksa {}/{})", ribuan(self.pl.orang_n.0), ribuan(self.pl.orang_n.1))
                        } else {
                            format!("{nama} ({})", ribuan(self.pl.kat_jumlah[k]))
                        };
                        if centang(ui, nama, on, &teks).clicked() {
                            self.pl.kat_mati ^= 1 << k;
                            self.susun();
                        }
                    }
                });
                if !self.pl.orang_pesan.is_empty() {
                    ui.add(egui::Label::new(t(self.pl.orang_pesan.clone(), 11.0, false, REDUP)).wrap());
                }
            } else {
                ui.label(t("Seberapa mirip?", 16.0, true, TEKS));
                ui.add(egui::Label::new(t("Geser ke Longgar supaya foto dengan pose atau sudut yang lebih berbeda ikut dikelompokkan.", 12.0, false, REDUP)).wrap());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(t("Ketat", 12.0, true, REDUP));
                    ui.spacing_mut().slider_width = 140.0;
                    let mut l = self.pl.longgar;
                    if ui.add(egui::Slider::new(&mut l, 0.05..=1.0).show_value(false)).changed() {
                        self.pl.longgar = l;
                        self.susun();
                    }
                    ui.label(t("Longgar", 12.0, true, REDUP));
                });
            }
            ui.add_space(14.0);
            let n = self.pl.dipilih.len();
            let teks = if n == 0 { "Hapus".to_string() } else { format!("Hapus {} foto", ribuan(n)) };
            if tombol_hidup(ui, t(teks, 15.0, true, Color32::WHITE), MERAH, warna(0xD13438), 14, vec2(268.0, 46.0), n > 0 && self.proses.is_none()).clicked() {
                self.hapus_pilihan();
            }
            ui.add_space(6.0);
            ui.add(egui::Label::new(t("Foto dipindahkan ke Recycle Bin, jadi masih bisa dipulihkan dari sana.", 12.0, false, REDUP)).wrap());
            ui.add_space(8.0);
            let semua = if self.pl.bagian == 1 { "Pilih semua yang tampil" } else { "Pilih semua yang bukan Terbaik" };
            if tombol_teks(ui, semua, 13.0, UNGU, UNGU_MUDA).clicked() {
                self.pilih_bukan_terbaik();
            }
            if !self.pl.dipilih.is_empty() {
                if tombol_teks(ui, "Simpan yang dipilih", 13.0, HIJAU, UNGU_MUDA).on_hover_text("Foto ini tidak disarankan lagi dan hilang dari daftar").clicked() {
                    let ix: Vec<usize> = self.pl.dipilih.iter().copied().collect();
                    self.simpan_foto(&ix);
                }
                if tombol_teks(ui, "Lepas semua pilihan", 13.0, UNGU, UNGU_MUDA).clicked() {
                    self.pl.manual.clear();
                    self.susun();
                }
            }
            let simpan_foto: Vec<PathBuf> = match &self.pl.foto_disimpan {
                Some(d) if !d.is_empty() => self.pl.media.iter().filter(|m| d.contains(m.jalur.to_string_lossy().as_ref())).map(|m| m.jalur.clone()).collect(),
                _ => vec![],
            };
            if !simpan_foto.is_empty() && tombol_teks(ui, &format!("Tampilkan lagi {} foto yang disimpan", ribuan(simpan_foto.len())), 13.0, UNGU, UNGU_MUDA).clicked() {
                if let Some(d) = &mut self.pl.foto_disimpan {
                    for p in &simpan_foto {
                        d.remove(p.to_string_lossy().as_ref());
                    }
                }
                self.simpan_ingatan_foto();
                self.susun();
            }
            let n = self.pl.tersembunyi.len();
            if n > 0 && tombol_teks(ui, &format!("Tampilkan lagi {} kelompok yang disimpan", ribuan(n)), 13.0, UNGU, UNGU_MUDA).clicked() {
                if let Some(d) = &mut self.pl.disimpan {
                    for k in &self.pl.tersembunyi {
                        d.remove(k);
                    }
                }
                self.simpan_ingatan_kelompok();
                self.susun();
            }
        });
    }

    /// "Simpan semua": kelompok ini sudah diputuskan, sembunyikan dan ingat.
    pub(super) fn simpan_kelompok(&mut self, g: usize) {
        let Some((_, ix)) = self.pl.kelompok.get(g) else { return };
        if self.pl.bagian == 1 {
            let ix = ix.clone();
            self.simpan_foto(&ix);
            return;
        }
        for &i in ix {
            self.pl.manual.remove(&self.pl.media[i].jalur);
        }
        let kunci = kunci_kelompok(&self.pl.media, ix);
        self.pl.disimpan.get_or_insert_default().insert(kunci);
        self.simpan_ingatan_kelompok();
        self.susun();
    }

    fn simpan_ingatan_kelompok(&self) {
        if let Some(d) = &self.pl.disimpan
            && let Ok(b) = bincode::serialize(d)
        {
            let _ = std::fs::write(crate::data::folder_data().join("kelompok_disimpan.bin"), b);
        }
    }

    fn pilih_bukan_terbaik(&mut self) {
        for (_, ix) in &self.pl.kelompok {
            for &i in ix {
                if !self.pl.unggul.contains(&i) {
                    self.pl.manual.insert(self.pl.media[i].jalur.clone(), true);
                }
            }
        }
        self.susun();
    }

    fn hapus_pilihan(&mut self) {
        let daftar: Vec<PathBuf> = self.pl.dipilih.iter().filter_map(|&i| self.pl.media.get(i)).map(|m| m.jalur.clone()).collect();
        if daftar.is_empty() {
            return;
        }
        let ukuran: u64 = self.pl.dipilih.iter().filter_map(|&i| self.pl.media.get(i)).map(|m| m.ukuran).sum();
        // kelompok yang semua fotonya ikut terhapus: beri tahu dulu
        let peringatan = if self.pl.bagian == 1 {
            // foto kurang bagus: yang penting salinan "★ Simpan" dari foto kembar
            let simpan = self.pl.unggul.iter().filter(|i| self.pl.dipilih.contains(i)).count();
            if simpan > 0 { format!("\n\nPerhatian: {simpan} foto bertanda ★ Simpan ikut terhapus. Itu salinan yang disarankan disimpan.") } else { String::new() }
        } else {
            let habis = self.pl.kelompok.iter().filter(|(_, ix)| ix.iter().all(|i| self.pl.dipilih.contains(i))).count();
            if habis > 0 { format!("\n\nPerhatian: di {habis} kelompok, SEMUA fotonya ikut terhapus.") } else { String::new() }
        };
        let demo = self.demo.is_some();
        if !demo && !tanya("Hapus foto", &format!("Pindahkan {} foto ({}) ke Recycle Bin?{peringatan}", ribuan(daftar.len()), ukuran_teks(ukuran))) {
            return;
        }
        let total = daftar.len();
        self.mulai_proses("hapus", total, move |lapor| {
            let mut ok = 0;
            for (i, p) in daftar.iter().enumerate() {
                if !lapor(i, p, "Recycle Bin") {
                    break;
                }
                if ke_tempat_sampah(p).is_ok() {
                    ok += 1;
                }
            }
            Ok((ok, 0))
        });
    }
}

#[cfg(test)]
mod tes {
    use super::*;

    #[test]
    fn foto_paling_mirip_berjejer() {
        // 0 dan 1 hampir kembar, 0xFFFF dan 0xFFFE hampir kembar: pasangan harus bersebelahan
        let s = |pola: u64| Sidik { pola, ..Default::default() };
        let daftar = [s(0), s(0xFFFF), s(1), s(0xFFFE)];
        let urut = urut_berantai(vec![0, 1, 2, 3], 0, |a| daftar[a]);
        assert_eq!(urut, vec![0, 2, 1, 3]);
    }

    #[test]
    fn kategori_foto_kurang_bagus() {
        let m = |n: &str| Media { jalur: PathBuf::from(n), video: false, ukuran: 500, waktu: std::time::UNIX_EPOCH };
        let media = [m("a.jpg"), m("x/a.jpg"), m("gelap.jpg"), m("bagus.jpg"), m("IMG-20240101-WA0001.jpg")];
        let baik = Sidik { pola: 7, lebar: 4000, tinggi: 3000, terang: 120, kontras: 50, jenuh: 60, tajam: 2000.0, kamera: true, ..Default::default() };
        let sidik: HashMap<PathBuf, Sidik> = media
            .iter()
            .enumerate()
            .map(|(i, x)| (x.jalur.clone(), if i == 2 { Sidik { terang: 20, pola: 9, ..baik } } else if i >= 3 { Sidik { pola: i as u64, ..baik } } else { baik }))
            .collect();
        let (k, unggul, alasan, jumlah) = kategori_kurang(&media, &sidik, &HashMap::new(), 1 << TANPA_ORANG, &HashSet::new());
        let nama: Vec<&str> = k.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(nama, ["Kembar persis", "Terlalu gelap", "Kiriman WhatsApp"]);
        assert_eq!(k[0].1, vec![0, 1]);
        assert!(unggul.contains(&0) && !alasan.contains_key(&3));
        assert_eq!((jumlah[0], jumlah[4], jumlah[7]), (1, 1, 1));
        // foto yang disimpan tidak disarankan lagi
        let lewati: HashSet<String> = ["gelap.jpg".to_string()].into();
        let (k, ..) = kategori_kurang(&media, &sidik, &HashMap::new(), 1 << TANPA_ORANG, &lewati);
        assert!(k.iter().all(|(n, _)| n != "Terlalu gelap"));
    }

    /// Cetak ukuran mutu semua foto di PF_UJI_KURANG (untuk mengatur ambang): cargo test cetak_mutu -- --ignored --nocapture
    #[test]
    #[ignore]
    fn cetak_mutu() {
        let f = std::env::var("PF_UJI_KURANG").unwrap();
        for e in std::fs::read_dir(f).unwrap().flatten() {
            if e.path().is_file() {
                let s = hitung_sidik(&e.path());
                println!("{:<34} terang {:>3} kontras {:>3} jenuh {:>3} putih {:>3} tajam {:>7.1} kamera {} rusak {} {}x{}", e.file_name().to_string_lossy(), s.terang, s.kontras, s.jenuh, s.putih, s.tajam, s.kamera, s.rusak, s.lebar, s.tinggi);
            }
        }
    }
}
