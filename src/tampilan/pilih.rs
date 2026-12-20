//! Layar depan (pilih mode) dan mode "Pilih & pindahkan sendiri":
//! pindai cepat semua foto dan video tanpa mengenali wajah, pilih sendiri,
//! lalu salin atau pindahkan ke satu folder di PC.

use super::*;

mod bersih;
pub(super) use bersih::Sidik;
use bersih::teks_alasan;
use std::os::windows::process::CommandExt;
use crate::logika::tanggal_lokal;
use crate::wajah::baca_minimal;

const FOTO: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif", "heic", "heif", "tif", "tiff"];
const VIDEO: &[&str] = &["mp4", "mov", "avi", "mkv", "3gp", "m4v", "webm", "wmv", "mpg", "mpeg"];
const BULAN: [&str; 12] = ["Januari", "Februari", "Maret", "April", "Mei", "Juni", "Juli", "Agustus", "September", "Oktober", "November", "Desember"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Beranda,
    Wajah,
    Pilih,
    Bersih,
}

#[derive(Clone)]
pub(super) struct Media {
    jalur: PathBuf,
    video: bool,
    ukuran: u64,
    waktu: std::time::SystemTime,
}

#[derive(Default)]
pub(super) struct Pilih {
    pub(super) folder: String,
    media: Vec<Media>,
    /// (judul bulan, rentang indeks di `media`)
    /// (judul bulan, indeks media yang tampil sesuai filter)
    kelompok: Vec<(String, Vec<usize>)>,
    /// filter: 0 semua, 1 foto saja, 2 video saja
    jenis: u8,
    dipilih: BTreeSet<usize>,
    jangkar: Option<usize>,
    lihat: Option<usize>,
    pratinjau: Option<(PathBuf, Option<TextureHandle>)>,
    /// zoom pratinjau: 1 = pas layar; geser = pergeseran gambar dari tengah; asli = resolusi foto asli
    zoom: f32,
    geser: egui::Vec2,
    asli: [f32; 2],
    pub(super) penuh: Option<(PathBuf, Option<TextureHandle>)>,
    memindai: bool,
    pub(super) tujuan: Option<PathBuf>,
    /// (akar disk, nama tampilan), dibaca sekali
    disk: Vec<(PathBuf, String)>,
    /// folder yang sedang dibuka di pohon, dan isi subfolder yang sudah dibaca
    buka: HashSet<PathBuf>,
    anak: HashMap<PathBuf, Vec<PathBuf>>,
    /// sedang mengetik nama folder baru: (folder induk, nama)
    buat: Option<(PathBuf, String)>,
    baru: Option<(PathBuf, f64)>,
    /// folder tujuan yang sudah digulir ke layar (supaya hanya digulir sekali saat berubah)
    tergulir: Option<PathBuf>,
    demo_aksi: bool,
    // ---- mode Bersih ----
    sidik: HashMap<PathBuf, Sidik>,
    /// pilihan tangan sendiri: jalur -> dihapus?
    manual: HashMap<PathBuf, bool>,
    /// foto yang disarankan disimpan di tiap kelompok
    unggul: HashSet<usize>,
    longgar: f32,
    memeriksa: bool,
    sidik_henti: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// kelompok yang sudah diputuskan "simpan semua" (diingat antar sesi), dan yang sedang tersembunyi karenanya
    disimpan: Option<HashSet<Vec<String>>>,
    tersembunyi: Vec<Vec<String>>,
    /// mode Bersihkan: 0 = Foto mirip, 1 = Foto kurang bagus
    bagian: usize,
    /// alasan tiap foto (bit = nomor KATEGORI), jumlah foto per kategori, kategori yang disembunyikan
    alasan: HashMap<usize, u16>,
    kat_jumlah: [usize; 12],
    kat_mati: u16,
    kat_siap: bool,
    /// foto yang diputuskan "simpan" satu per satu (diingat di foto_disimpan.bin)
    foto_disimpan: Option<HashSet<String>>,
    /// ada orang di foto? (hasil pendeteksi wajah), kemajuannya, dan pesan pemuatan model
    orang: HashMap<PathBuf, bool>,
    orang_henti: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// pencarian duplikat teliti: penghenti, kemajuan, hasil (kelompok jalur)
    dup_henti: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    dup_n: (usize, usize),
    dup_grup: Option<Vec<Vec<PathBuf>>>,
    orang_n: (usize, usize),
    pub(super) orang_pesan: String,
    /// tarik kotak: titik awal (koordinat isi daftar) dan pilihan sebelum menarik
    kotak: Option<(egui::Pos2, BTreeSet<usize>)>,
}

/// Satu baris di pohon folder tujuan.
enum Baris {
    Judul(&'static str),
    Folder { jalur: PathBuf, nama: String, dalam: usize, disk: bool },
    Slot { induk: PathBuf, dalam: usize },
    Ketik { dalam: usize },
}

/// Folder yang disembunyikan dari pohon: folder sistem Windows dan folder tersembunyi.
fn folder_terlihat(e: &std::fs::DirEntry) -> bool {
    let nama = e.file_name().to_string_lossy().to_lowercase();
    if nama.starts_with('$') || nama.starts_with('.') {
        return false;
    }
    const SISTEM: &[&str] =
        &["windows", "program files", "program files (x86)", "programdata", "recovery", "perflogs", "system volume information", "config.msi", "msocache", "appdata", "boot", "efi"];
    if SISTEM.contains(&nama.as_str()) {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // 0x2 tersembunyi, 0x4 sistem
        if e.metadata().is_ok_and(|m| m.file_attributes() & 0x6 != 0) {
            return false;
        }
    }
    true
}

fn subfolder(d: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d)
        .map(|it| it.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && folder_terlihat(e)).map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    v
}

/// Disk yang ada di PC ini, dengan labelnya, misalnya "Data (D:)".
fn daftar_disk() -> Vec<(PathBuf, String)> {
    (b'C'..=b'Z')
        .filter_map(|c| {
            let akar = PathBuf::from(format!("{}:\\", c as char));
            if !disk_lokal(c, &akar) {
                return None;
            }
            std::fs::metadata(&akar).ok()?;
            let label = label_disk(&akar).filter(|l| !l.is_empty()).unwrap_or_else(|| "Disk lokal".into());
            Some((akar, format!("{label} ({}:)", c as char)))
        })
        .collect()
}

#[cfg(windows)]
fn label_disk(akar: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn GetVolumeInformationW(akar: *const u16, nama: *mut u16, panjang: u32, seri: *mut u32, maks: *mut u32, sifat: *mut u32, fs: *mut u16, fs_panjang: u32) -> i32;
    }
    let jalur: Vec<u16> = akar.as_os_str().encode_wide().chain([0]).collect();
    let mut nama = [0u16; 261];
    // SAFETY: jalur diakhiri 0, buffer nama sepanjang yang disebutkan, penunjuk lain boleh null
    let ok = unsafe {
        GetVolumeInformationW(jalur.as_ptr(), nama.as_mut_ptr(), nama.len() as u32, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0)
    };
    (ok != 0).then(|| String::from_utf16_lossy(&nama[..nama.iter().position(|&c| c == 0).unwrap_or(0)]))
}

/// Disk yang ada dan bukan disk jaringan atau CD (keduanya bisa membuat aplikasi macet beberapa detik).
#[cfg(windows)]
fn disk_lokal(huruf: u8, akar: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(akar: *const u16) -> u32;
    }
    // SAFETY: tanpa argumen
    if unsafe { GetLogicalDrives() } & (1 << (huruf - b'A')) == 0 {
        return false;
    }
    let jalur: Vec<u16> = akar.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: jalur diakhiri 0. 2 = lepasan (flashdisk), 3 = disk tetap
    matches!(unsafe { GetDriveTypeW(jalur.as_ptr()) }, 2 | 3)
}

#[cfg(not(windows))]
fn disk_lokal(_: u8, _: &Path) -> bool {
    true
}

#[cfg(not(windows))]
fn label_disk(_: &Path) -> Option<String> {
    None
}

/// Nama folder yang boleh dipakai di Windows.
fn nama_sah(n: &str) -> bool {
    let n = n.trim();
    !n.is_empty() && !n.ends_with('.') && !n.chars().any(|c| "<>:\"/\\|?*".contains(c) || c.is_control())
}

/// Semua foto dan video di dalam folder (termasuk subfolder), terbaru dulu.
fn kumpulkan(folder: &Path) -> Vec<Media> {
    let mut hasil = vec![];
    let mut tumpuk = vec![folder.to_path_buf()];
    while let Some(d) = tumpuk.pop() {
        let Ok(isi) = std::fs::read_dir(&d) else { continue };
        for e in isi.flatten() {
            let p = e.path();
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                tumpuk.push(p);
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let video = VIDEO.contains(&ext.as_str());
            if video || FOTO.contains(&ext.as_str()) {
                hasil.push(Media { jalur: p, video, ukuran: m.len(), waktu: m.modified().unwrap_or(std::time::UNIX_EPOCH) });
            }
        }
    }
    urutkan(&mut hasil);
    hasil
}

fn urutkan(m: &mut [Media]) {
    m.sort_by(|a, b| b.waktu.cmp(&a.waktu).then_with(|| a.jalur.cmp(&b.jalur)));
}

fn detik(t: std::time::SystemTime) -> u64 {
    t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Foto dari HP sering bertanggal saat disalin; tanggal potret di EXIF lebih tepat.
/// Dibaca di belakang layar setelah daftar tampil, dan diingat di tanggal_media.bin
/// (jalur -> ukuran, tanggal file, tanggal potret) supaya lain kali hanya foto baru yang dibaca.
fn rapikan_tanggal(folder: &str, media: &[Media], k: &(impl Fn(Kabar) + Sync)) {
    use rayon::prelude::*;
    use std::sync::atomic::AtomicUsize;
    let berkas = crate::data::folder_data().join("tanggal_media.bin");
    let mut ingat: HashMap<String, (u64, u64, u64)> = std::fs::read(&berkas).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default();
    let foto: Vec<&Media> = media.iter().filter(|m| !m.video).collect();
    let total = foto.len();
    let sudah = AtomicUsize::new(0);
    let baru = AtomicUsize::new(0);
    let hasil: Vec<(&Media, String, u64)> = foto
        .par_iter()
        .map(|m| {
            let kunci = m.jalur.to_string_lossy().into_owned();
            let potret = match ingat.get(&kunci) {
                Some(&(u, t, p)) if u == m.ukuran && t == detik(m.waktu) => p,
                _ => {
                    baru.fetch_add(1, Ordering::Relaxed);
                    waktu_exif(&m.jalur).map_or(0, detik)
                }
            };
            let n = sudah.fetch_add(1, Ordering::Relaxed) + 1;
            if n % 200 == 0 && n < total {
                k(Kabar::TanggalJalan(folder.to_string(), n, total));
            }
            (*m, kunci, potret)
        })
        .collect();
    let mut beda = HashMap::new();
    for (m, kunci, potret) in hasil {
        if potret != 0 && potret != detik(m.waktu) {
            beda.insert(m.jalur.clone(), std::time::UNIX_EPOCH + std::time::Duration::from_secs(potret));
        }
        ingat.insert(kunci, (m.ukuran, detik(m.waktu), potret));
    }
    if baru.load(Ordering::Relaxed) > 0
        && let Ok(b) = bincode::serialize(&ingat)
    {
        let _ = std::fs::write(&berkas, b);
    }
    k(Kabar::Tanggal(folder.to_string(), beda));
}

/// Tanggal potret (DateTimeOriginal) dari 128 KB pertama file, diubah ke waktu UTC.
fn waktu_exif(p: &Path) -> Option<std::time::SystemTime> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = [0u8; 4];
    f.read_exact(&mut h[..2]).ok()?;
    let e = if h[..2] == [0xFF, 0xD8] {
        // JPEG: lompati segmen satu per satu sampai bagian EXIF (APP1), biasanya hanya beberapa KB pertama
        loop {
            f.read_exact(&mut h).ok()?;
            if h[0] != 0xFF {
                return None;
            }
            let panjang = u16::from_be_bytes([h[2], h[3]]) as usize;
            match h[1] {
                0xDA | 0xD9 => return None, // data gambar mulai: tidak ada EXIF
                _ if panjang < 2 => return None,
                0xE1 => {
                    let mut isi = vec![0; panjang - 2];
                    f.read_exact(&mut isi).ok()?;
                    if isi.starts_with(b"Exif\0\0") {
                        break exif::Reader::new().read_raw(isi.split_off(6)).ok()?;
                    }
                }
                _ => {
                    f.seek(SeekFrom::Current(panjang as i64 - 2)).ok()?;
                }
            }
        }
    } else {
        f.seek(SeekFrom::Start(0)).ok()?;
        let mut buf = Vec::with_capacity(64 * 1024);
        f.take(64 * 1024).read_to_end(&mut buf).ok()?;
        exif::Reader::new().read_from_container(&mut std::io::Cursor::new(buf)).ok()?
    };
    let f = e.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY).or_else(|| e.get_field(exif::Tag::DateTime, exif::In::PRIMARY))?;
    let exif::Value::Ascii(v) = &f.value else { return None };
    let d = exif::DateTime::from_ascii(v.first()?).ok()?;
    if d.year < 1990 || !(1..=12).contains(&d.month) || !(1..=31).contains(&d.day) {
        return None;
    }
    // hari sejak 1970 (days_from_civil)
    let (y, m) = if d.month <= 2 { (d.year as i64 - 1, d.month as i64 + 9) } else { (d.year as i64, d.month as i64 - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d.day as i64 - 1;
    let hari = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    let det = hari * 86400 + d.hour as i64 * 3600 + d.minute as i64 * 60 + d.second as i64 - crate::logika::zona_detik();
    u64::try_from(det).ok().map(|s| std::time::UNIX_EPOCH + std::time::Duration::from_secs(s))
}

fn cocok(m: &Media, jenis: u8) -> bool {
    match jenis {
        1 => !m.video,
        2 => m.video,
        _ => true,
    }
}

/// Kelompok per bulan, urut sesuai `media`, hanya yang cocok dengan filter. Bulan tanpa isi tidak muncul.
fn per_bulan(media: &[Media], jenis: u8) -> Vec<(String, Vec<usize>)> {
    let mut k: Vec<(String, Vec<usize>)> = vec![];
    let mut akhir = (0, 0);
    for (i, m) in media.iter().enumerate().filter(|(_, m)| cocok(m, jenis)) {
        let (y, b, _) = tanggal_lokal(m.waktu);
        match k.last_mut() {
            Some((_, r)) if akhir == (y, b) => r.push(i),
            _ => {
                k.push((format!("{} {y}", BULAN[(b - 1) as usize]), vec![i]));
                akhir = (y, b);
            }
        }
    }
    k
}

fn ukuran_teks(b: u64) -> String {
    let mb = b as f64 / 1_048_576.0;
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0).replace('.', ",")
    } else if mb >= 0.1 {
        format!("{mb:.1} MB").replace('.', ",")
    } else {
        format!("{} KB", (b / 1024).max(1))
    }
}

fn tanggal_teks(t: std::time::SystemTime) -> String {
    let (y, b, d) = tanggal_lokal(t);
    format!("{d} {} {y}", &BULAN[(b - 1) as usize][..3])
}

impl App {
    // ---------------- layar depan ----------------

    pub(super) fn ui_beranda(&mut self, ui: &mut Ui) {
        egui::CentralPanel::no_frame().frame(Frame::new().fill(BG)).show(ui, |ui| {
            let tinggi = ui.available_height();
            ui.vertical_centered(|ui| {
                ui.add_space((tinggi - 420.0).max(20.0) / 2.0);
                ui.label(t("Pengelompok Foto", 30.0, true, UNGU_TUA));
                ui.add_space(4.0);
                ui.label(t("Mau mengatur foto dengan cara apa?", 15.0, false, REDUP));
                ui.add_space(28.0);
                let lebar = ((ui.available_width() - 80.0 - 48.0) / 3.0).clamp(260.0, 340.0);
                ui.allocate_ui_with_layout(vec2(lebar * 3.0 + 48.0, 260.0), Layout::left_to_right(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    let kartu_mode = [
                        (Mode::Wajah, "Kelompokkan per wajah", "Aplikasi mengenali wajah di semua foto, lalu kamu tinggal memberi nama dan menyusun foldernya per orang."),
                        (Mode::Pilih, "Pilih & pindahkan sendiri", "Pilih sendiri foto dan video yang kamu mau, lalu salin atau pindahkan ke folder mana saja di PC ini."),
                        (Mode::Bersih, "Bersihkan foto mirip", "Temukan foto mirip dan foto kurang bagus, seperti buram atau gelap, lalu hapus ke Recycle Bin."),
                    ];
                    for (mode, judul, isi) in kartu_mode {
                        if self.kartu_beranda(ui, mode, judul, isi, lebar) {
                            self.masuk_mode(mode);
                        }
                    }
                });
            });
        });
    }

    fn kartu_beranda(&self, ui: &mut Ui, mode: Mode, judul: &str, isi: &str, lebar: f32) -> bool {
        let (rect, resp) = ui.allocate_exact_size(vec2(lebar, 250.0), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let ctx = ui.ctx();
        let h = ctx.animate_bool_with_time(resp.id.with("sorot"), resp.hovered(), SEDANG);
        let tekan = ctx.animate_bool_with_time(resp.id.with("tekan"), resp.is_pointer_button_down_on(), 0.07);
        let r = rect.translate(vec2(0.0, -4.0 * h)).shrink(tekan * 3.0);
        let p = ui.painter();
        p.add(egui::Shadow { offset: [0, (4.0 + 6.0 * h) as i8], blur: (10.0 + 18.0 * h) as u8, spread: 0, color: UNGU.gamma_multiply(0.10 + 0.12 * h) }.as_shape(r, 24));
        p.rect(r, 24, KARTU, Stroke::new(1.5, warna(0xECE8F7).lerp_to_gamma(UNGU, h)), StrokeKind::Inside);
        // ikon
        let c = pos2(r.left() + 58.0, r.top() + 62.0);
        p.circle_filled(c, 32.0, UNGU_MUDA.lerp_to_gamma(UNGU_GARIS, h));
        match mode {
            Mode::Wajah => {
                p.circle_stroke(c, 15.0, Stroke::new(2.5, UNGU));
                p.circle_filled(c + vec2(-5.0, -4.0), 2.2, UNGU);
                p.circle_filled(c + vec2(5.0, -4.0), 2.2, UNGU);
                let senyum: Vec<_> = (0..=10).map(|k| c + vec2(-6.0 + 1.2 * k as f32, 4.0 + 2.6 * (std::f32::consts::PI * k as f32 / 10.0).sin())).collect();
                p.add(egui::Shape::line(senyum, Stroke::new(2.2, UNGU)));
            }
            Mode::Bersih => {
                // dua foto bertumpuk dan bintang kecil
                let a = Rect::from_center_size(c + vec2(-4.0, -3.0), vec2(22.0, 18.0));
                p.rect(a, 4, UNGU_MUDA, Stroke::new(2.0, UNGU), StrokeKind::Inside);
                let b = a.translate(vec2(7.0, 7.0));
                p.rect(b, 4, UNGU, Stroke::new(2.0, UNGU), StrokeKind::Inside);
                let m = b.center();
                let g = Stroke::new(2.0, Color32::WHITE);
                p.line_segment([m + vec2(-4.0, 0.0), m + vec2(-1.0, 3.0)], g);
                p.line_segment([m + vec2(-1.0, 3.0), m + vec2(4.0, -3.0)], g);
            }
            _ => {
                for (k, d) in [vec2(-8.0, -8.0), vec2(8.0, -8.0), vec2(-8.0, 8.0), vec2(8.0, 8.0)].into_iter().enumerate() {
                    let kotak = Rect::from_center_size(c + d, vec2(13.0, 13.0));
                    if k == 3 {
                        p.rect_filled(kotak, 4, UNGU);
                        let m = kotak.center();
                        let g = Stroke::new(2.0, Color32::WHITE);
                        p.line_segment([m + vec2(-3.5, 0.0), m + vec2(-1.0, 2.5)], g);
                        p.line_segment([m + vec2(-1.0, 2.5), m + vec2(3.5, -2.5)], g);
                    } else {
                        p.rect(kotak, 4, Color32::TRANSPARENT, Stroke::new(2.0, UNGU), StrokeKind::Inside);
                    }
                }
            }
        }
        p.text(pos2(r.left() + 28.0, r.top() + 116.0), Align2::LEFT_TOP, judul, huruf(19.0, true), TEKS);
        let g = ui.painter().layout(isi.to_owned(), huruf(13.0, false), REDUP, r.width() - 56.0);
        p.galley(pos2(r.left() + 28.0, r.top() + 148.0), g, REDUP);
        p.text(pos2(r.left() + 28.0 + 4.0 * h, r.bottom() - 26.0), Align2::LEFT_CENTER, "Mulai  →", huruf(14.0, true), UNGU);
        resp.clicked()
    }

    /// Tautan kecil kembali ke layar depan, di atas panel kiri kedua mode.
    pub(super) fn tautan_beranda(&mut self, ui: &mut Ui) {
        let bisa = self.proses.is_none() && !self.sibuk && !self.pl.memindai;
        if tombol_hidup(ui, t("←  Beranda", 13.0, true, UNGU), Color32::TRANSPARENT, UNGU_MUDA, 10, vec2(0.0, 30.0), bisa).clicked() {
            self.mode = Mode::Beranda;
            if let Some(h) = self.pl.sidik_henti.take() {
                h.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            self.henti_orang();
            self.pl.memeriksa = false;
        }
        ui.add_space(6.0);
    }

    // ---------------- pindai cepat ----------------

    fn pilih_sumber(&mut self) {
        let mut d = rfd::FileDialog::new();
        if !self.pl.folder.is_empty() {
            d = d.set_directory(&self.pl.folder);
        }
        if let Some(p) = d.pick_folder() {
            self.pl.folder = p.to_string_lossy().into();
            self.pindai_media();
        }
    }

    pub(super) fn pindai_media(&mut self) {
        if self.pl.folder.trim().is_empty() {
            return;
        }
        self.pl.memindai = true;
        self.status = "Membaca daftar foto dan video...".into();
        let folder = self.pl.folder.clone();
        let k = self.kirim();
        std::thread::spawn(move || {
            let jam = std::time::Instant::now();
            let m = kumpulkan(Path::new(&folder));
            let uji = std::env::var_os("PF_SHOT").is_some();
            if uji {
                eprintln!("daftar: {} file dalam {} ms", m.len(), jam.elapsed().as_millis());
            }
            k(Kabar::Media(folder.clone(), m.clone()));
            rapikan_tanggal(&folder, &m, &k);
            if uji {
                eprintln!("tanggal selesai dalam {} ms", jam.elapsed().as_millis());
            }
        });
    }

    pub(super) fn tanggal_jalan(&mut self, folder: &str, n: usize, total: usize) {
        if folder == self.pl.folder && !self.pl.memindai && self.mode != Mode::Bersih {
            self.status = format!("Merapikan urutan tanggal foto... {} dari {}. Foto sudah bisa dipilih.", ribuan(n), ribuan(total));
            self.progres = n as f32 / total.max(1) as f32;
        }
    }

    /// Tanggal potret sudah terbaca: urutkan ulang, pilihan dan pratinjau tetap pada file yang sama.
    pub(super) fn tanggal_siap(&mut self, folder: &str, beda: HashMap<PathBuf, std::time::SystemTime>) {
        if folder != self.pl.folder || self.pl.memindai {
            return;
        }
        self.progres = if self.pl.memeriksa { self.progres } else { 0.0 };
        let video = self.pl.media.iter().filter(|m| m.video).count();
        if self.mode == Mode::Bersih {
            // status dipegang pemeriksaan kemiripan
        } else {
        self.status = format!(
            "{} foto dan {} video ditemukan. Klik untuk melihat, lalu pilih yang mau dipindahkan.",
            ribuan(self.pl.media.len() - video),
            ribuan(video)
        );
        }
        if beda.is_empty() {
            return;
        }
        let pl = &mut self.pl;
        let jalur = |i: usize| pl.media.get(i).map(|m| m.jalur.clone());
        let dipilih: Vec<PathBuf> = pl.dipilih.iter().filter_map(|&i| jalur(i)).collect();
        let (lihat, jangkar) = (pl.lihat.and_then(jalur), pl.jangkar.and_then(jalur));
        for m in &mut pl.media {
            if let Some(&w) = beda.get(&m.jalur) {
                m.waktu = w;
            }
        }
        urutkan(&mut pl.media);
        let ix: HashMap<&PathBuf, usize> = pl.media.iter().enumerate().map(|(i, m)| (&m.jalur, i)).collect();
        pl.dipilih = dipilih.iter().filter_map(|p| ix.get(p).copied()).collect();
        pl.lihat = lihat.and_then(|p| ix.get(&p).copied());
        pl.jangkar = jangkar.and_then(|p| ix.get(&p).copied());
        self.susun();
    }

    pub(super) fn media_siap(&mut self, folder: String, media: Vec<Media>) {
        if folder != self.pl.folder {
            return;
        }
        let video = media.iter().filter(|m| m.video).count();
        self.status = if media.is_empty() {
            "Tidak ada foto atau video di folder ini.".into()
        } else {
            format!("{} foto dan {} video ditemukan. Klik untuk melihat, lalu pilih yang mau dipindahkan.", ribuan(media.len() - video), ribuan(video))
        };
        self.pl.media = media;
        self.henti_orang();
        self.pl.dipilih.clear();
        self.pl.jangkar = None;
        self.pl.lihat = None;
        self.pl.pratinjau = None;
        self.pl.memindai = false;
        self.susun();
        if self.mode == Mode::Bersih {
            self.pl.memeriksa = true;
            self.status = "Memeriksa kemiripan foto...".into();
            self.mulai_sidik();
        }
        if let Some(d) = &mut self.demo {
            d.siap = Some(std::time::Instant::now());
            if let Ok(v) = std::env::var("PF_DEMO_MEDIA") {
                let ix: Vec<usize> = v.split(',').filter_map(|x| x.trim().parse().ok()).filter(|&i| i < self.pl.media.len()).collect();
                self.pl.dipilih.extend(ix.iter().copied());
                if let Some(&i) = ix.first() {
                    self.lihat_media(i);
                }
            }
            // PF_DEMO_JENIS=1|2: pasang filter foto/video setelah PF_DEMO_MEDIA
            if let Some(j) = std::env::var("PF_DEMO_JENIS").ok().and_then(|v| v.parse().ok()) {
                self.atur_jenis(j);
            }
            // PF_DEMO_TUJUAN: buka pohon sampai folder ini dan jadikan tujuan; PF_DEMO_BUAT: lalu buat subfolder bernama ini
            if let Ok(t) = std::env::var("PF_DEMO_TUJUAN") {
                let t = PathBuf::from(t);
                self.pl.buka.extend(t.ancestors().skip(1).map(Path::to_path_buf));
                self.pl.buka.insert(t.clone());
                self.pl.tujuan = Some(t.clone());
                if let Ok(n) = std::env::var("PF_DEMO_BUAT") {
                    self.pl.buat = Some((t, n));
                    if std::env::var_os("PF_DEMO_KETIK").is_none() {
                        self.buat_folder_disk();
                    }
                }
                // PF_DEMO_AKSI=salin|pindah: langsung jalankan untuk pilihan PF_DEMO_MEDIA (sekali, tanpa jendela konfirmasi)
                if let (Ok(a), false) = (std::env::var("PF_DEMO_AKSI"), self.pl.demo_aksi) {
                    self.pl.demo_aksi = true;
                    let mode = if a == "pindah" { "pindah" } else { "salin" };
                    if let Some(t) = self.pl.tujuan.clone() {
                        self.jalankan_pilihan(mode, t);
                    }
                }
            }
        }
    }

    fn lihat_media(&mut self, i: usize) {
        if self.pl.lihat != Some(i) {
            self.pl.zoom = 1.0;
            self.pl.geser = egui::Vec2::ZERO;
            self.pl.penuh = None;
        }
        self.pl.lihat = Some(i);
        let m = &self.pl.media[i];
        if m.video {
            self.pl.pratinjau = None;
            return;
        }
        if self.pl.pratinjau.as_ref().is_some_and(|(p, _)| *p == m.jalur) {
            return;
        }
        let p = m.jalur.clone();
        self.pl.asli = image::image_dimensions(&p).map_or([0.0; 2], |(w, h)| [w as f32, h as f32]);
        self.pl.pratinjau = Some((p.clone(), None));
        let k = self.kirim();
        std::thread::spawn(move || {
            let img = baca_minimal(&p, 900).map(|g| {
                let s = (1100.0 / g.w as f32).min(1100.0 / g.h as f32).min(1.0);
                let (w, h) = (((g.w as f32 * s) as usize).max(1), ((g.h as f32 * s) as usize).max(1));
                gambar_ke(&if s < 1.0 { ubah_ukuran(&g, w, h) } else { g })
            });
            k(Kabar::Pratinjau(p, img));
        });
    }

    /// Muat foto resolusi penuh untuk zoom (sekali per foto), maksimal sebesar tekstur yang didukung kartu grafis.
    fn muat_penuh(&mut self, p: &Path) {
        if self.pl.penuh.as_ref().is_some_and(|(x, _)| x == p) {
            return;
        }
        self.pl.penuh = Some((p.to_path_buf(), None));
        let (p, k) = (p.to_path_buf(), self.kirim());
        let maks = self.ctx.input(|i| i.max_texture_side).min(8192);
        std::thread::spawn(move || {
            let img = std::fs::read(&p).ok().and_then(|data| {
                let im = image::load_from_memory(&data).ok()?.to_rgb8();
                let g = Gambar { w: im.width() as usize, h: im.height() as usize, px: im.into_raw() };
                let g = crate::wajah::putar(g, crate::wajah::orientasi(&data));
                let s = (maks as f32 / g.w.max(g.h) as f32).min(1.0);
                Some(gambar_ke(&if s < 1.0 { ubah_ukuran(&g, (g.w as f32 * s) as usize, (g.h as f32 * s) as usize) } else { g }))
            });
            k(Kabar::PratinjauPenuh(p, img));
        });
    }

    pub(super) fn pratinjau_media_siap(&mut self, p: &Path, img: &Option<ColorImage>) {
        if let Some((x, tex)) = self.pl.pratinjau.as_mut()
            && x == p
        {
            *tex = img.clone().map(|i| self.ctx.load_texture("pratinjau-media", i, TextureOptions::LINEAR));
            self.foto_muncul.insert(usize::MAX, waktu(&self.ctx));
        }
    }

    // ---------------- tampilan mode pilih ----------------

    pub(super) fn ui_pilih(&mut self, ui: &mut Ui) {
        egui::Panel::bottom("bawah-pilih")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 24, top: 4, bottom: 14 }))
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.bawah(ui));
        egui::Panel::left("kiri-pilih")
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 12, top: 14, bottom: 8 }))
            .exact_size(340.0)
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.kiri_pilih(ui));
        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 12, right: 24, top: 24, bottom: 8 }))
            .show(ui, |ui| self.kanan_pilih(ui));
    }

    fn kiri_pilih(&mut self, ui: &mut Ui) {
        ui.set_width(304.0);
        self.tautan_beranda(ui);
        let video = self.pl.media.iter().filter(|m| m.video).count();
        kartu(26).fill(UNGU_TUA).inner_margin(Margin::symmetric(20, 12)).show(ui, |ui| {
            ui.set_width(264.0);
            ui.vertical_centered(|ui| {
                let n = ui.ctx().animate_value_with_time(Id::unique("jumlah-pilih"), self.pl.dipilih.len() as f32, 0.3).round() as usize;
                ui.label(t(format!("{} dipilih", ribuan(n)), 30.0, true, Color32::WHITE));
                let sub = if self.pl.media.is_empty() {
                    "Belum ada folder yang dibuka".to_string()
                } else {
                    format!("dari {} foto  ·  {} video", ribuan(self.pl.media.len() - video), ribuan(video))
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
        kartu(22).inner_margin(Margin::symmetric(8, 10)).show(ui, |ui| {
            ui.set_width(288.0);
            ui.columns(4, |c| {
                for (k, (ikon, teks)) in [("⧉", "Salin"), ("➜", "Pindahkan"), ("↺", "Kembalikan"), ("▤", "Buka tujuan")].into_iter().enumerate() {
                    c[k].vertical_centered(|ui| {
                        if tombol_hidup(ui, t(ikon, 22.0, true, UNGU), UNGU_MUDA, UNGU_GARIS, 16, vec2(46.0, 46.0), true).clicked() {
                            match k {
                                0 => self.pindah_pilihan("salin"),
                                1 => self.pindah_pilihan("pindah"),
                                2 => self.kembalikan(),
                                _ => match &self.pl.tujuan {
                                    Some(d) => {
                                        let _ = std::process::Command::new("explorer").arg(d).spawn();
                                    }
                                    None => kabari("Folder tujuan", "Pilih dulu folder tujuan di bawah.", MessageLevel::Info),
                                },
                            }
                        }
                        ui.label(t(teks, 12.0, false, TEKS));
                    });
                }
            });
        });
        ui.add_space(10.0);
        kartu(22).inner_margin(Margin { left: 16, right: 10, top: 12, bottom: 10 }).show(ui, |ui| {
            ui.set_width(278.0);
            ui.set_min_height(ui.available_height() - 22.0);
            ui.label(t("Folder tujuan", 16.0, true, TEKS));
            ui.add_space(2.0);
            self.pohon_disk(ui);
        });
    }

    fn kanan_pilih(&mut self, ui: &mut Ui) {
        kartu(22).inner_margin(Margin { left: 20, right: 20, top: 18, bottom: 14 }).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let tinggi = ui.available_height();
            let lebar = ui.available_width();
            let kanan = (lebar * 0.5).clamp(280.0, 900.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.allocate_ui_with_layout(vec2(lebar - kanan - 16.0, tinggi), Layout::top_down(Align::Min), |ui| {
                    ui.set_min_size(vec2(lebar - kanan - 16.0, tinggi));
                    self.kolom_media(ui);
                });
                ui.allocate_ui_with_layout(vec2(kanan, tinggi), Layout::top_down(Align::Min), |ui| {
                    ui.set_min_size(vec2(kanan, tinggi));
                    Frame::new().fill(PANEL).corner_radius(18).inner_margin(Margin::same(14)).show(ui, |ui| {
                        // ukuran pasti: lebar kolom dikurangi tepi bingkai (14 kiri + 14 kanan)
                        ui.set_min_size(vec2(kanan - 28.0, tinggi - 28.0));
                        ui.set_max_width(kanan - 28.0);
                        self.kolom_pratinjau(ui);
                    });
                });
            });
        });
    }

    fn kolom_media(&mut self, ui: &mut Ui) {
        let total = self.pl.media.len();
        let tampak: Vec<usize> = self.pl.kelompok.iter().flat_map(|(_, r)| r.iter().copied()).collect();
        let bersih = self.mode == Mode::Bersih;
        ui.horizontal(|ui| {
            if bersih {
                let teks = ["Foto mirip".to_string(), "Foto kurang bagus".to_string()];
                if let Some(b) = segmen(ui, "bagian-bersih", &teks, self.pl.bagian) {
                    self.pl.bagian = b;
                    self.pl.kotak = None;
                    self.susun();
                }
            } else {
                ui.label(t("Foto & video", 16.0, true, TEKS));
            }
            if total > 0 && !bersih {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if tampak.is_empty() {
                        return;
                    }
                    let semua = tampak.iter().all(|i| self.pl.dipilih.contains(i));
                    if tombol_teks(ui, if semua { "Batal pilih semua" } else { "Pilih semua" }, 13.0, UNGU, UNGU_MUDA).clicked() {
                        if semua {
                            self.pl.dipilih.clear();
                        } else {
                            self.pl.dipilih.extend(tampak.iter().copied());
                        }
                    }
                });
            }
        });
        if total > 0 && !bersih {
            ui.add_space(4.0);
            let video = self.pl.media.iter().filter(|m| m.video).count();
            if let Some(j) = filter_jenis(ui, self.pl.jenis, [total, total - video, video]) {
                self.atur_jenis(j);
            }
            ui.add_space(4.0);
        }
        if total > 0 {
            ui.horizontal(|ui| {
                ui.label(t("Ukuran foto", 12.0, true, REDUP));
                let teks: Vec<String> = UKURAN_FOTO.iter().map(|(n, ..)| n.to_string()).collect();
                if let Some(u) = segmen(ui, "ukuran-foto", &teks, self.ukuran_foto) {
                    self.atur_ukuran_foto(u);
                }
            });
            ui.add_space(4.0);
        }
        let tampak: Vec<usize> = self.pl.kelompok.iter().flat_map(|(_, r)| r.iter().copied()).collect();
        let kurang = bersih && self.pl.bagian == 1;
        let bantuan = if kurang {
            "Foto yang disarankan dihapus, per alasan. Klik untuk melihat. Klik lingkaran di pojok, Ctrl+klik, atau tarik kotak untuk memilih."
        } else if bersih {
            "Foto bertanda merah akan dihapus. Klik untuk melihat. Klik lingkaran di pojok, Ctrl+klik, atau tarik kotak untuk memilih."
        } else {
            "Klik untuk melihat. Ctrl+klik, lingkaran di pojok, atau tarik kotak untuk memilih beberapa. Shift+klik untuk rentang."
        };
        ui.add(egui::Label::new(t(bantuan, 12.0, false, REDUP)).wrap());
        ui.add_space(8.0);
        if tampak.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                let teks = if self.pl.memindai {
                    "Membaca daftar foto dan video..."
                } else if kurang && self.pl.memeriksa {
                    "Memeriksa foto... hasil pertama segera muncul."
                } else if kurang && total > 0 {
                    "Tidak ada foto yang kurang bagus di kategori yang dicentang."
                } else if bersih && self.pl.memeriksa {
                    "Memeriksa kemiripan foto... kelompok pertama segera muncul."
                } else if bersih && total > 0 {
                    "Tidak ada foto yang mirip. Coba geser ke Longgar."
                } else if self.pl.folder.is_empty() {
                    "Klik  Buka folder foto  di kiri untuk mulai."
                } else if total > 0 && self.pl.jenis == 2 {
                    "Tidak ada video di folder ini."
                } else if total > 0 && self.pl.jenis == 1 {
                    "Tidak ada foto di folder ini."
                } else {
                    "Tidak ada foto atau video di folder ini."
                };
                ui.label(t(teks, 13.0, false, REDUP));
            });
            return;
        }
        // Ctrl+A pilih semua, Esc batal pilih (selama tidak sedang mengetik)
        let ctx = ui.ctx().clone();
        if ctx.memory(|m| m.focused().is_none()) && self.proses.is_none() {
            if !bersih && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                self.pl.dipilih.extend(tampak.iter().copied());
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.pl.dipilih.clear();
            }
        }

        let jarak = 6.0;
        let w = ui.available_width() - 12.0;
        // Ctrl + roda mouse di atas daftar: besar/kecilkan foto
        let zoom = ctx.input(|i| i.zoom_delta());
        if zoom != 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
            let id = Id::unique("ukuran-foto-roda");
            let terakhir = ctx.data(|d| d.get_temp::<f64>(id)).unwrap_or(0.0);
            let kini = ctx.input(|i| i.time);
            if kini - terakhir > 0.25 {
                ctx.data_mut(|d| d.insert_temp(id, kini));
                let u = if zoom > 1.0 { (self.ukuran_foto + 1).min(3) } else { self.ukuran_foto.saturating_sub(1) };
                self.atur_ukuran_foto(u);
            }
        }
        let kolom_kecil = ((w + jarak) / (112.0 + jarak)).floor().max(1.0);
        let kolom = kolom_kecil.powf((3 - self.ukuran_foto) as f32 / 3.0).round().max(1.0) as usize;
        let sisi = (w - jarak * (kolom - 1) as f32) / kolom as f32;
        let judul_h = 38.0;
        let tinggi_total: f32 = self.pl.kelompok.iter().map(|(_, r)| judul_h + r.len().div_ceil(kolom) as f32 * (sisi + jarak)).sum();
        let mut minta: Vec<PathBuf> = vec![];
        let mut klik: Option<(usize, bool, bool)> = None; // (indeks, ctrl/lingkaran, shift)
        let mut klik_bulan: Option<usize> = None;
        let mut klik_simpan: Option<usize> = None;
        let mods = ctx.input(|i| i.modifiers);
        let sekarang = waktu(&ctx);

        let mut kotak_pilih: Option<BTreeSet<usize>> = None;
        ScrollArea::vertical()
            .auto_shrink(false)
            .id_salt("media")
            .scroll_source(egui::scroll_area::ScrollSource { drag: egui::scroll_area::DragScroll::Never, ..Default::default() })
            .show_viewport(ui, |ui, vp| {
            ui.set_min_size(vec2(w, tinggi_total));
            let o = ui.max_rect().min;
            let latar = ui.interact(Rect::from_min_size(o, vec2(w, tinggi_total.max(vp.height()))), Id::unique("kotak-pilih"), Sense::drag());
            if latar.drag_started()
                && let Some(q) = latar.interact_pointer_pos()
            {
                let awal = if mods.command || mods.shift { self.pl.dipilih.clone() } else { BTreeSet::new() };
                self.pl.kotak = Some((pos2(q.x - o.x, q.y - o.y), awal));
            }
            if let Some((a, awal)) = self.pl.kotak.clone() {
                // baru dianggap menarik kotak setelah mouse bergeser; tekan-lepas di tempat tetap klik biasa
                if latar.dragged()
                    && let Some(q) = ctx.pointer_latest_pos()
                    && pos2(q.x - o.x, q.y - o.y).distance(a) > 6.0
                {
                    let b = pos2(q.x - o.x, q.y - o.y);
                    let r = Rect::from_two_pos(a, b);
                    // semua foto yang tersentuh kotak
                    let mut kena = awal.clone();
                    let mut gy = 0.0;
                    for (_, ix) in &self.pl.kelompok {
                        for (k, &i) in ix.iter().enumerate() {
                            let (bx, by) = ((k % kolom) as f32, (k / kolom) as f32);
                            let t = Rect::from_min_size(pos2(bx * (sisi + jarak), gy + judul_h + by * (sisi + jarak)), vec2(sisi, sisi));
                            if t.intersects(r) {
                                kena.insert(i);
                            }
                        }
                        gy += judul_h + ix.len().div_ceil(kolom) as f32 * (sisi + jarak);
                    }
                    kotak_pilih = Some(kena);
                    let layar = r.translate(o.to_vec2());
                    ui.painter().rect(layar, 4, UNGU.gamma_multiply(0.12), Stroke::new(1.5, UNGU.gamma_multiply(0.8)), StrokeKind::Inside);
                    // gulir sendiri di dekat tepi atas/bawah
                    let tepi = ui.clip_rect();
                    let dy = if q.y < tepi.top() + 30.0 { -(tepi.top() + 30.0 - q.y).min(60.0) } else if q.y > tepi.bottom() - 30.0 { (q.y - tepi.bottom() + 30.0).min(60.0) } else { 0.0 };
                    if dy != 0.0 {
                        ui.scroll_with_delta(vec2(0.0, -dy * 0.5));
                        ctx.request_repaint();
                    }
                }
                if !latar.dragged() {
                    self.pl.kotak = None;
                }
            }
            let mut y = 0.0;
            for (g, (judul, r)) in self.pl.kelompok.iter().enumerate() {
                let baris = r.len().div_ceil(kolom);
                let tinggi = judul_h + baris as f32 * (sisi + jarak);
                if y + tinggi < vp.top() || y > vp.bottom() {
                    y += tinggi;
                    continue;
                }
                // judul bulan + pilih semua bulan ini
                let p = ui.painter();
                let semua = r.iter().all(|i| self.pl.dipilih.contains(i));
                // judul dipotong dengan "…" kalau menabrak tombol di kanannya
                let jumlah = p.layout_no_wrap(format!("· {}", ribuan(r.len())), huruf(13.0, false), REDUP);
                let batas = w - if bersih && !kurang { 180.0 + 110.0 } else if bersih { 220.0 } else { 110.0 } - jumlah.size().x - 22.0;
                let jr = teks_pendek(p, o + vec2(2.0, y + judul_h / 2.0), judul, huruf(14.0, true), TEKS, batas);
                p.galley(pos2(jr.right() + 8.0, o.y + y + (judul_h - jumlah.size().y) / 2.0), jumlah, REDUP);
                let ada_hapus = r.iter().any(|i| self.pl.dipilih.contains(i));
                let teks = match (bersih, semua) {
                    (true, _) if ada_hapus => "Lepas pilihan",
                    (true, _) if kurang => "Pilih semua",
                    (true, _) => "Pilih yang bukan Terbaik",
                    (false, true) => "Batal pilih",
                    (false, false) => "Pilih bulan ini",
                };
                let lebar_t = if bersih && !kurang { 180.0 } else { 110.0 };
                let tr = Rect::from_min_size(o + vec2(w - lebar_t, y + 6.0), vec2(lebar_t, judul_h - 12.0));
                let tresp = ui.interact(tr, Id::unique(("pilih-bulan", g)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let h = ctx.animate_bool_with_time(tresp.id.with("sorot"), tresp.hovered(), CEPAT);
                ui.painter().rect_filled(tr, 8, UNGU_MUDA.gamma_multiply(h));
                ui.painter().text(tr.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, teks, huruf(12.0, true), UNGU);
                if tresp.clicked() {
                    klik_bulan = Some(g);
                }
                if bersih {
                    let sr = Rect::from_min_size(tr.left_top() - vec2(110.0, 0.0), vec2(104.0, tr.height()));
                    let sresp = ui.interact(sr, Id::unique(("simpan-kelompok", g)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    let h = ctx.animate_bool_with_time(sresp.id.with("sorot"), sresp.hovered(), CEPAT);
                    ui.painter().rect_filled(sr, 8, UNGU_MUDA.gamma_multiply(h));
                    ui.painter().text(sr.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, "Simpan semua", huruf(12.0, true), HIJAU);
                    if sresp.on_hover_text("Simpan semua foto di kelompok ini dan sembunyikan dari daftar").clicked() {
                        klik_simpan = Some(g);
                    }
                }
                for (k, &i) in r.iter().enumerate() {
                    let (bx, by) = ((k % kolom) as f32, (k / kolom) as f32);
                    let ty = y + judul_h + by * (sisi + jarak);
                    if ty + sisi < vp.top() || ty > vp.bottom() {
                        continue;
                    }
                    let rect = Rect::from_min_size(o + vec2(bx * (sisi + jarak), ty), vec2(sisi, sisi));
                    let resp = ui.interact(rect, Id::unique(("media", i)), Sense::click());
                    let m = &self.pl.media[i];
                    let pilih = self.pl.dipilih.contains(&i);
                    let h = ctx.animate_bool_with_time(resp.id.with("sorot"), resp.hovered(), CEPAT);
                    let s = ctx.animate_bool_with_time(resp.id.with("pilih"), pilih, CEPAT);
                    let p = ui.painter().with_clip_rect(ui.clip_rect());
                    let isi = rect.shrink(4.0 * s);
                    if m.video {
                        p.rect_filled(isi, 10, warna(0x2A2540));
                        let c = isi.center() - vec2(0.0, 8.0);
                        p.circle_filled(c, 17.0, Color32::from_white_alpha(40));
                        p.add(egui::Shape::convex_polygon(vec![c + vec2(-5.0, -8.0), c + vec2(9.0, 0.0), c + vec2(-5.0, 8.0)], Color32::WHITE, Stroke::NONE));
                        let nama = m.jalur.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        teks_pendek(&p, pos2(isi.left() + 8.0, isi.bottom() - 14.0), &nama, huruf(11.0, false), Color32::WHITE, isi.width() - 16.0);
                    } else {
                        match self.thumb.get(&m.jalur) {
                            Some(Some(tex)) => {
                                p.rect_filled(isi, 10, UNGU_MUDA);
                                let a = self.thumb_muncul.get(&m.jalur).map_or(1.0, |&t0| halus(((sekarang - t0) as f32 / 0.25).min(1.0)));
                                egui::Image::new(tex).corner_radius(10).tint(Color32::WHITE.gamma_multiply(a)).paint_at(ui, isi);
                            }
                            Some(None) => {
                                p.rect_filled(isi, 10, UNGU_MUDA);
                                let ext = m.jalur.extension().map(|x| x.to_string_lossy().to_uppercase()).unwrap_or_default();
                                p.text(isi.center(), Align2::CENTER_CENTER, ext, huruf(13.0, true), REDUP);
                            }
                            None => {
                                p.rect_filled(isi, 10, UNGU_MUDA);
                                minta.push(m.jalur.clone());
                            }
                        }
                    }
                    if h > 0.0 {
                        p.rect_filled(isi, 10, Color32::from_black_alpha((28.0 * h) as u8));
                    }
                    if self.pl.lihat == Some(i) {
                        p.rect(rect, 12, Color32::TRANSPARENT, Stroke::new(2.0, LILA), StrokeKind::Outside);
                    }
                    let aksen = if bersih { MERAH } else { UNGU };
                    if s > 0.0 {
                        if bersih {
                            p.rect_filled(isi, 10, Color32::from_white_alpha((110.0 * s) as u8));
                        }
                        p.rect(isi, 10, Color32::TRANSPARENT, Stroke::new(3.0, aksen.gamma_multiply(s)), StrokeKind::Inside);
                    }
                    if bersih && !pilih {
                        // saran saja: hijau = disarankan disimpan, abu-abu = disarankan dihapus
                        let (label, latar) = match (self.pl.unggul.contains(&i), kurang) {
                            (true, true) => ("★ Simpan".to_string(), HIJAU),
                            (true, false) => ("★ Terbaik".to_string(), HIJAU),
                            (false, true) => (teks_alasan(self.pl.alasan.get(&i).copied().unwrap_or(0) & !self.pl.kat_mati), Color32::from_black_alpha(150)),
                            (false, false) => ("Saran hapus".to_string(), Color32::from_black_alpha(150)),
                        };
                        let g = p.layout(label, huruf(11.0, true), Color32::WHITE, isi.width() - 26.0);
                        let lr = Rect::from_min_size(pos2(isi.left() + 6.0, isi.bottom() - 6.0 - g.size().y - 4.0), vec2(g.size().x + 14.0, g.size().y + 4.0));
                        p.rect_filled(lr, 10, latar);
                        p.galley(lr.center() - g.size() / 2.0, g, Color32::WHITE);
                    }
                    // lingkaran pilih di pojok kanan atas
                    let lc = pos2(isi.right() - 15.0, isi.top() + 15.0);
                    let tampak = s.max(h).max(if self.pl.dipilih.is_empty() && !bersih { 0.0 } else { 0.6 });
                    if tampak > 0.0 {
                        p.circle_filled(lc, 10.0, Color32::WHITE.lerp_to_gamma(aksen, s).gamma_multiply(tampak.max(0.9 * s)));
                        p.circle_stroke(lc, 10.0, Stroke::new(1.5, Color32::WHITE.gamma_multiply(tampak)));
                        if s > 0.0 {
                            let g = Stroke::new(2.0, Color32::WHITE.gamma_multiply(s));
                            let k = 0.5 + 0.5 * halus(s);
                            if bersih {
                                // tanda silang: akan dihapus
                                p.line_segment([lc + vec2(-3.5, -3.5) * k, lc + vec2(3.5, 3.5) * k], g);
                                p.line_segment([lc + vec2(-3.5, 3.5) * k, lc + vec2(3.5, -3.5) * k], g);
                            } else {
                                p.line_segment([lc + vec2(-4.0, 0.0) * k, lc + vec2(-1.0, 3.0) * k], g);
                                p.line_segment([lc + vec2(-1.0, 3.0) * k, lc + vec2(4.5, -3.0) * k], g);
                            }
                        }
                    }
                    if resp.clicked() {
                        let di_lingkaran = resp.interact_pointer_pos().is_some_and(|q| q.distance(lc) <= 14.0);
                        klik = Some((i, mods.command || di_lingkaran, mods.shift));
                    }
                    if resp.double_clicked() {
                        let _ = std::process::Command::new("explorer").arg(&m.jalur).spawn();
                    }
                }
                y += tinggi;
            }
        });

        if let Some(k) = kotak_pilih {
            self.pl.dipilih = k;
        }
        if let Some(g) = klik_simpan {
            self.simpan_kelompok(g);
        }
        if let Some(g) = klik_bulan {
            let r = self.pl.kelompok[g].1.clone();
            if bersih {
                if r.iter().any(|i| self.pl.dipilih.contains(i)) {
                    for i in &r {
                        self.pl.dipilih.remove(i);
                    }
                } else {
                    self.pl.dipilih.extend(r.iter().copied().filter(|i| !self.pl.unggul.contains(i)));
                }
            } else if r.iter().all(|i| self.pl.dipilih.contains(i)) {
                for i in &r {
                    self.pl.dipilih.remove(i);
                }
            } else {
                self.pl.dipilih.extend(r);
            }
        }
        if let Some((i, ctrl, shift)) = klik {
            match (shift, self.pl.jangkar) {
                _ if bersih && !ctrl && !shift => {}
                // urutan tampil = urutan indeks, jadi rentang cukup disaring dengan filter
                (true, Some(a)) => self.pl.dipilih.extend(tampak.iter().copied().filter(|&x| (a.min(i)..=a.max(i)).contains(&x))),
                _ if ctrl => {
                    if !self.pl.dipilih.remove(&i) {
                        self.pl.dipilih.insert(i);
                    }
                    self.pl.jangkar = Some(i);
                }
                _ => {
                    self.pl.dipilih.clear();
                    self.pl.dipilih.insert(i);
                    self.pl.jangkar = Some(i);
                }
            }
            self.lihat_media(i);
        }
        self.minta_thumb_untuk(minta);
    }

    /// Ganti filter. Pilihan pada file yang jadi tersembunyi dilepas, supaya yang diproses hanya yang terlihat.
    fn atur_jenis(&mut self, jenis: u8) {
        let pl = &mut self.pl;
        pl.jenis = jenis;
        pl.kelompok = per_bulan(&pl.media, jenis);
        let media = &pl.media;
        pl.dipilih.retain(|&i| cocok(&media[i], jenis));
        pl.jangkar = pl.jangkar.filter(|&i| cocok(&media[i], jenis));
        if pl.lihat.is_some_and(|i| !cocok(&media[i], jenis)) {
            pl.lihat = None;
            pl.pratinjau = None;
        }
    }

    fn kolom_pratinjau(&mut self, ui: &mut Ui) {
        ui.label(t("Pratinjau", 16.0, true, TEKS));
        let Some(i) = self.pl.lihat.filter(|&i| i < self.pl.media.len()) else {
            ui.label(t("Klik foto atau video untuk melihatnya di sini.", 12.0, false, REDUP));
            return;
        };
        ui.add_space(8.0);
        let m = self.pl.media[i].clone();
        let lebar = ui.min_rect().width().max(ui.available_width());
        let maks_tinggi = (ui.min_rect().bottom().max(ui.max_rect().bottom()) - ui.cursor().top() - 170.0).max(160.0);
        let ctx = ui.ctx().clone();
        if m.video {
            let (r, _) = ui.allocate_exact_size(vec2(lebar, (lebar * 0.62).min(maks_tinggi)), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 14, warna(0x2A2540));
            let c = r.center();
            p.circle_filled(c, 30.0, Color32::from_white_alpha(45));
            p.add(egui::Shape::convex_polygon(vec![c + vec2(-9.0, -14.0), c + vec2(15.0, 0.0), c + vec2(-9.0, 14.0)], Color32::WHITE, Stroke::NONE));
        } else {
            match self.pl.pratinjau.as_ref().filter(|(p, _)| *p == m.jalur).and_then(|(_, t)| t.clone()) {
                Some(tex) => {
                    let [w, h] = tex.resolution().map(|v| v as f32);
                    let s = (lebar / w).min(maks_tinggi / h);
                    let (r, resp) = ui.allocate_exact_size(vec2(lebar, h * s), Sense::click_and_drag());
                    // resolusi asli (sudah diputar sesuai bentuk gambar) untuk angka persen dan klik dua kali = 100%
                    let [a0, a1] = self.pl.asli;
                    let lebar_asli = if a0 <= 0.0 { w } else if (w >= h) == (a0 >= a1) { a0 } else { a1 };
                    let z100 = (lebar_asli / (w * s)).max(1.0);
                    let maks_zoom = (z100 * 4.0).max(4.0);
                    let tengah = r.center();
                    let zoom_ke = |pl: &mut Pilih, z: f32, titik: egui::Pos2| {
                        let z = z.clamp(1.0, maks_zoom);
                        let c = titik - tengah;
                        pl.geser = c - (c - pl.geser) * (z / pl.zoom);
                        pl.zoom = z;
                    };
                    if resp.hovered() {
                        let gulir = ui.input(|i| i.smooth_scroll_delta.y + (i.zoom_delta() - 1.0) * 400.0);
                        if gulir != 0.0 {
                            let titik = resp.hover_pos().unwrap_or(tengah);
                            let z = self.pl.zoom * (gulir * 0.002).exp();
                            zoom_ke(&mut self.pl, z, titik);
                        }
                    }
                    if resp.dragged() {
                        self.pl.geser += resp.drag_delta();
                    }
                    // PF_DEMO_ZOOM="z,dx,dy": zoom sekali setelah pratinjau tampil (uji)
                    if self.demo.is_some()
                        && let Some((z, dx, dy)) = std::env::var("PF_DEMO_ZOOM").ok().and_then(|v| {
                            let a: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                            Some((*a.first()?, *a.get(1)?, *a.get(2)?))
                        })
                        && !ui.ctx().data(|d| d.get_temp::<bool>(Id::unique("demo-zoom")).unwrap_or(false))
                    {
                        ui.ctx().data_mut(|d| d.insert_temp(Id::unique("demo-zoom"), true));
                        zoom_ke(&mut self.pl, z, tengah + vec2(dx, dy));
                    }
                    if resp.double_clicked() {
                        let z = if self.pl.zoom > 1.01 { 1.0 } else { z100 };
                        zoom_ke(&mut self.pl, z, resp.interact_pointer_pos().unwrap_or(tengah));
                    }
                    let tampil = vec2(w * s, h * s) * self.pl.zoom;
                    let batas = ((tampil - r.size()) / 2.0).max(egui::Vec2::ZERO);
                    self.pl.geser = self.pl.geser.clamp(-batas, batas);
                    if self.pl.zoom > 1.01 {
                        self.muat_penuh(&m.jalur);
                        ui.ctx().set_cursor_icon(if resp.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
                    }
                    let a = self.foto_muncul.get(&usize::MAX).map_or(1.0, |&t0| halus(kemajuan(&ctx, t0, 0.2)));
                    let penuh = self.pl.penuh.as_ref().filter(|(p, _)| *p == m.jalur).and_then(|(_, t)| t.clone());
                    let gambar = penuh.as_ref().unwrap_or(&tex);
                    let tampak = Rect::from_center_size(tengah + self.pl.geser, tampil);
                    if self.pl.zoom > 1.01 {
                        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                        p.rect_filled(r, 0, warna(0x1E1B2E));
                        p.image(gambar.id(), tampak, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    } else {
                        egui::Image::new(gambar).corner_radius(14).tint(Color32::WHITE.gamma_multiply(a)).paint_at(ui, tampak);
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if tombol_teks(ui, "−", 15.0, UNGU, UNGU_MUDA).on_hover_text("Perkecil").clicked() {
                            let z = self.pl.zoom / 1.25;
                            zoom_ke(&mut self.pl, z, tengah);
                        }
                        ui.label(t(format!("{:.0}%", self.pl.zoom / z100 * 100.0), 12.0, true, REDUP));
                        if tombol_teks(ui, "+", 15.0, UNGU, UNGU_MUDA).on_hover_text("Perbesar").clicked() {
                            let z = self.pl.zoom * 1.25;
                            zoom_ke(&mut self.pl, z, tengah);
                        }
                        if tombol_teks(ui, "Pas layar", 12.0, UNGU, UNGU_MUDA).clicked() {
                            self.pl.zoom = 1.0;
                            self.pl.geser = egui::Vec2::ZERO;
                        }
                        if tombol_teks(ui, "100%", 12.0, UNGU, UNGU_MUDA).clicked() {
                            zoom_ke(&mut self.pl, z100, tengah);
                        }
                        ui.label(t("Roda mouse = zoom, tarik = geser", 11.0, false, REDUP));
                    });
                }
                None => {
                    let gagal = self.pl.pratinjau.as_ref().is_some_and(|(p, t)| *p == m.jalur && t.is_none()) && self.thumb.get(&m.jalur).is_some_and(|x| x.is_none());
                    let (r, _) = ui.allocate_exact_size(vec2(lebar, (lebar * 0.75).min(maks_tinggi)), Sense::hover());
                    ui.painter().rect_filled(r, 14, UNGU_MUDA);
                    let teks = if gagal { "Pratinjau tidak tersedia untuk file ini.\nKlik Buka untuk melihatnya." } else { "Memuat..." };
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, teks, huruf(12.0, false), REDUP);
                    if !gagal {
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    }
                }
            }
        }
        ui.add_space(12.0);
        let nama = m.jalur.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        ui.add(egui::Label::new(t(nama, 14.0, true, TEKS)).wrap());
        let jenis = match self.pl.sidik.get(&m.jalur) {
            Some(s) if s.lebar > 0 => format!("{}×{}", s.lebar, s.tinggi),
            _ if m.video => "Video".into(),
            _ => "Foto".into(),
        };
        ui.label(t(format!("{jenis}  ·  {}  ·  {}", ukuran_teks(m.ukuran), tanggal_teks(m.waktu)), 12.0, false, REDUP));
        if let Some(d) = m.jalur.parent() {
            ui.add(egui::Label::new(t(d.to_string_lossy(), 11.0, false, REDUP)).wrap());
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let b1 = ((lebar - 8.0) * 0.4).floor();
            if tombol(ui, if m.video { "▶  Putar" } else { "Buka" }, true, b1).clicked() {
                let _ = std::process::Command::new("explorer").arg(&m.jalur).spawn();
            }
            if tombol(ui, "Lihat di folder", false, lebar - 8.0 - b1).clicked() {
                let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", m.jalur.display())).spawn();
            }
        });
    }

    // ---------------- salin / pindahkan pilihan ----------------

    fn pindah_pilihan(&mut self, mode: &'static str) {
        if self.pl.dipilih.is_empty() {
            kabari("Belum ada yang dipilih", "Pilih dulu foto atau video yang mau dipindahkan.", MessageLevel::Info);
            return;
        }
        let Some(tujuan) = self.pl.tujuan.clone() else {
            kabari("Folder tujuan", "Pilih dulu folder tujuan di kiri bawah.", MessageLevel::Info);
            return;
        };
        let n = self.pl.dipilih.len();
        let aksi = if mode == "pindah" { "Memindahkan" } else { "Menyalin" };
        if !tanya("Konfirmasi", &format!("{aksi} {n} file ke:\n{}\n\nBisa dikembalikan lewat 'Kembalikan'. Lanjut?", tujuan.display())) {
            return;
        }
        self.jalankan_pilihan(mode, tujuan);
    }

    fn jalankan_pilihan(&mut self, mode: &'static str, tujuan: PathBuf) {
        let plan: Vec<(PathBuf, Vec<PathBuf>)> = self.pl.dipilih.iter().map(|&i| (self.pl.media[i].jalur.clone(), vec![tujuan.clone()])).collect();
        let nama_tujuan = tujuan.to_string_lossy().into_owned();
        self.mulai_proses(mode, plan.len(), move |lapor| jalankan_dengan(&plan, mode, &file_riwayat(), &mut |i, foto, _| lapor(i, foto, &nama_tujuan)));
    }

    /// Setelah salin/pindah/kembalikan di mode ini: baca ulang daftar supaya sesuai isi folder sekarang.
    pub(super) fn segarkan_pilih(&mut self) {
        if matches!(self.mode, Mode::Pilih | Mode::Bersih) {
            self.pindai_media();
        }
    }

    // ---------------- pohon folder tujuan ----------------

    fn baris_pohon(&mut self) -> Vec<Baris> {
        if self.pl.disk.is_empty() {
            self.pl.disk = daftar_disk();
        }
        let mut v = vec![Baris::Judul("Akses cepat")];
        if let Some(rumah) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
            for (f, nama) in [("Desktop", "Desktop"), ("Pictures", "Gambar"), ("Videos", "Video"), ("Documents", "Dokumen"), ("Downloads", "Unduhan")] {
                let p = rumah.join(f);
                if p.is_dir() {
                    self.tambah_baris(&mut v, p, nama.into(), 0, false);
                }
            }
        }
        v.push(Baris::Judul("PC ini"));
        for (akar, nama) in self.pl.disk.clone() {
            self.tambah_baris(&mut v, akar, nama, 0, true);
        }
        v
    }

    fn tambah_baris(&mut self, v: &mut Vec<Baris>, jalur: PathBuf, nama: String, dalam: usize, disk: bool) {
        let buka = self.pl.buka.contains(&jalur);
        v.push(Baris::Folder { jalur: jalur.clone(), nama, dalam, disk });
        if buka {
            let anak = self.pl.anak.entry(jalur.clone()).or_insert_with(|| subfolder(&jalur)).clone();
            for a in anak {
                let n = a.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
                self.tambah_baris(v, a, n, dalam + 1, false);
            }
        }
        if self.pl.tujuan.as_ref() == Some(&jalur) {
            if self.pl.buat.as_ref().is_some_and(|(i, _)| *i == jalur) {
                v.push(Baris::Ketik { dalam: dalam + 1 });
            } else {
                v.push(Baris::Slot { induk: jalur, dalam: dalam + 1 });
            }
        }
    }

    fn pohon_disk(&mut self, ui: &mut Ui) {
        let (teks, warna_teks) = match &self.pl.tujuan {
            Some(d) => (format!("Tujuan:  {}", d.display()), UNGU),
            None => ("Belum ada folder tujuan.".to_string(), REDUP),
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
        teks_pendek(ui.painter(), r.left_center(), &teks, huruf(12.0, true), warna_teks, r.width());
        ui.add_space(4.0);
        let baris = self.baris_pohon();
        let ctx = ui.ctx().clone();
        let mut pilih: Option<(PathBuf, bool)> = None; // (folder, hanya buka/tutup)
        let mut mulai_buat: Option<PathBuf> = None;
        let mut selesai_buat: Option<bool> = None; // true = buat, false = batal
        ScrollArea::vertical().auto_shrink(false).id_salt("pohon-disk").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for b in &baris {
                match b {
                    Baris::Judul(j) => {
                        ui.add_space(6.0);
                        ui.label(t(*j, 11.0, true, REDUP));
                    }
                    Baris::Folder { jalur, nama, dalam, disk } => {
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let mut p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                        garis_pohon(&p, rect, *dalam);
                        let id = Id::unique(("disk", jalur));
                        let h = ctx.animate_bool_with_time(id.with("sorot"), resp.hovered(), CEPAT);
                        let terpilih = self.pl.tujuan.as_ref() == Some(jalur);
                        let s = ctx.animate_bool_with_time(id.with("pilih"), terpilih, SEDANG);
                        let mut turun = 0.0;
                        if let Some((j, m)) = &self.pl.baru
                            && j == jalur
                        {
                            let k = halus(kemajuan(&ctx, *m, 0.28));
                            p.multiply_opacity(k);
                            turun = (k - 1.0) * 10.0;
                        }
                        let rect = rect.translate(vec2(0.0, turun));
                        let kiri = rect.left() + *dalam as f32 * 22.0;
                        let isi = Rect::from_min_max(pos2(kiri, rect.top() + 1.0), pos2(rect.right() - 2.0, rect.bottom() - 1.0));
                        p.rect(isi, 9, UNGU_MUDA.gamma_multiply(h.max(s)), Stroke::new(1.0, UNGU.gamma_multiply(s)), StrokeKind::Inside);
                        // panah buka/tutup
                        let buka = self.pl.buka.contains(jalur);
                        let pa = pos2(kiri + 10.0, rect.center().y);
                        let panah = if buka {
                            vec![pa + vec2(-4.0, -2.0), pa + vec2(4.0, -2.0), pa + vec2(0.0, 3.0)]
                        } else {
                            vec![pa + vec2(-2.0, -4.0), pa + vec2(3.0, 0.0), pa + vec2(-2.0, 4.0)]
                        };
                        p.add(egui::Shape::convex_polygon(panah, REDUP, Stroke::NONE));
                        if *disk {
                            let d = Rect::from_center_size(pos2(kiri + 30.0, rect.center().y), vec2(18.0, 12.0));
                            p.rect_filled(d, 3, warna(0x8A8798));
                            p.circle_filled(pos2(d.right() - 4.0, d.center().y), 1.5, Color32::WHITE);
                        } else {
                            ikon_folder(&p, pos2(kiri + 21.0, rect.center().y));
                        }
                        teks_pendek(&p, pos2(kiri + 46.0, rect.center().y), nama, huruf(13.0, terpilih || *disk), TEKS, isi.right() - kiri - 52.0);
                        if terpilih && self.pl.tergulir.as_ref() != Some(jalur) {
                            resp.scroll_to_me(Some(Align::Center));
                            self.pl.tergulir = Some(jalur.clone());
                        }
                        if resp.clicked() {
                            let di_panah = resp.interact_pointer_pos().is_some_and(|q| q.x < kiri + 20.0);
                            pilih = Some((jalur.clone(), di_panah));
                        }
                    }
                    Baris::Slot { induk, dalam } => {
                        let nama = induk.file_name().map_or_else(|| induk.display().to_string(), |n| n.to_string_lossy().into_owned());
                        if slot(ui, *dalam, &format!("+   Buat folder di {nama}")).clicked() {
                            mulai_buat = Some(induk.clone());
                        }
                    }
                    Baris::Ketik { dalam } => {
                        let Some((_, nama)) = self.pl.buat.as_mut() else { continue };
                        ui.horizontal(|ui| {
                            ui.add_space(*dalam as f32 * 22.0);
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let id = Id::unique("nama-folder-baru");
                            let r = ui.add(TextEdit::singleline(nama).id(id).font(huruf(13.0, false)).desired_width(ui.available_width() - 110.0).margin(vec2(8.0, 6.0)));
                            if !r.has_focus() && !r.lost_focus() {
                                r.request_focus();
                            }
                            // Enter = buat, Esc = batal; klik di tempat lain tidak membatalkan
                            if r.lost_focus() {
                                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                    selesai_buat = Some(true);
                                } else if ui.input_mut(|i| i.consume_key(Default::default(), egui::Key::Escape)) {
                                    // dimakan di sini supaya daftar foto tidak ikut membatalkan pilihan
                                    selesai_buat = Some(false);
                                }
                            }
                            if tombol_teks(ui, "Buat", 12.0, UNGU, UNGU_MUDA).clicked() {
                                selesai_buat = Some(true);
                            }
                            if tombol_teks(ui, "Batal", 12.0, REDUP, UNGU_MUDA).clicked() {
                                selesai_buat = Some(false);
                            }
                        });
                    }
                }
            }
        });

        if let Some((j, hanya_panah)) = pilih {
            let buka = self.pl.buka.contains(&j);
            if hanya_panah || (buka && self.pl.tujuan.as_ref() == Some(&j)) {
                if buka {
                    self.pl.buka.remove(&j);
                } else {
                    self.pl.buka.insert(j.clone());
                }
            } else {
                self.pl.buka.insert(j.clone());
            }
            if !hanya_panah {
                // isi folder dibaca ulang saat dibuka lagi, supaya folder yang dibuat di luar aplikasi ikut muncul
                self.pl.anak.remove(&j);
                self.pl.buat = None;
                self.pl.tergulir = Some(j.clone());
                self.pl.tujuan = Some(j);
            }
        }
        if let Some(induk) = mulai_buat {
            self.pl.buat = Some((induk, "Folder baru".into()));
        }
        match selesai_buat {
            Some(true) => self.buat_folder_disk(),
            Some(false) => self.pl.buat = None,
            None => {}
        }
    }

    /// Buat folder baru di disk dari nama yang diketik, lalu jadikan tujuan.
    fn buat_folder_disk(&mut self) {
        let Some((induk, nama)) = self.pl.buat.take() else { return };
        let nama = nama.trim().to_string();
        if !nama_sah(&nama) {
            kabari("Nama folder", "Nama folder tidak boleh kosong atau memakai tanda  < > : \" / \\ | ? *", MessageLevel::Info);
            self.pl.buat = Some((induk, nama));
            return;
        }
        // nama sudah ada: tambah (2), (3), ...
        let mut jalur = induk.join(&nama);
        let mut k = 2;
        while jalur.exists() {
            jalur = induk.join(format!("{nama} ({k})"));
            k += 1;
        }
        match std::fs::create_dir(&jalur) {
            Ok(()) => {
                self.pl.anak.remove(&induk);
                self.pl.buka.insert(induk);
                self.pl.baru = Some((jalur.clone(), waktu(&self.ctx)));
                self.toast = Some((format!("✓  Folder \"{}\" dibuat", jalur.file_name().unwrap_or_default().to_string_lossy()), waktu(&self.ctx)));
                self.pl.tujuan = Some(jalur);
            }
            Err(e) => kabari("Tidak bisa membuat folder", &format!("{}\n\n{e}", jalur.display()), MessageLevel::Error),
        }
    }
}

/// Tombol filter Semua / Foto / Video dengan latar ungu yang bergeser. Mengembalikan pilihan baru kalau diklik.
fn filter_jenis(ui: &mut Ui, jenis: u8, jumlah: [usize; 3]) -> Option<u8> {
    let teks: Vec<String> = ["Semua", "Foto", "Video"].iter().zip(jumlah).map(|(t, n)| format!("{t} ({})", ribuan(n))).collect();
    segmen(ui, "filter-jenis", &teks, jenis as usize).map(|k| k as u8)
}

/// Tombol pilihan berjejer dengan penanda ungu yang bergeser ke pilihan aktif.
fn segmen(ui: &mut Ui, nama: &str, teks: &[String], jenis: usize) -> Option<usize> {
    let lebar: Vec<f32> = teks.iter().map(|t| ui.fonts_mut(|f| f.layout_no_wrap(t.clone(), huruf(12.0, true), TEKS).size().x) + 20.0).collect();
    let (luar, _) = ui.allocate_exact_size(vec2(lebar.iter().sum::<f32>() + 6.0, 30.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(luar, 10, UNGU_MUDA);
    let mut kotak = vec![];
    let mut x = luar.left() + 3.0;
    for w in &lebar {
        kotak.push(Rect::from_min_size(pos2(x, luar.top() + 3.0), vec2(*w, luar.height() - 6.0)));
        x += w;
    }
    let ctx = ui.ctx().clone();
    let id = ui.scope_id().with(nama);
    let kiri = ctx.animate_value_with_time(id.with("x"), kotak[jenis].left(), SEDANG);
    let lb = ctx.animate_value_with_time(id.with("w"), kotak[jenis].width(), SEDANG);
    let mut hasil = None;
    for (k, r) in kotak.iter().enumerate() {
        let resp = ui.interact(*r, id.with(k), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let h = ctx.animate_bool_with_time(resp.id.with("sorot"), resp.hovered() && k != jenis, CEPAT);
        ui.painter().rect_filled(*r, 8, UNGU_GARIS.gamma_multiply(h * 0.7));
        if resp.clicked() && k != jenis {
            hasil = Some(k);
        }
    }
    let pil = Rect::from_min_size(pos2(kiri, luar.top() + 3.0), vec2(lb, luar.height() - 6.0));
    let p = ui.painter();
    p.rect_filled(pil, 8, UNGU);
    let putih = p.with_clip_rect(pil.intersect(p.clip_rect()));
    for (t, r) in teks.iter().zip(&kotak) {
        p.text(r.center(), Align2::CENTER_CENTER, t, huruf(12.0, true), UNGU);
        putih.text(r.center(), Align2::CENTER_CENTER, t, huruf(12.0, true), Color32::WHITE);
    }
    hasil
}
