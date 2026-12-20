//! Mode "Bersihkan foto mirip": kelompokkan foto yang mirip (foto beruntun, pose sedikit beda,
//! kamera bergeser), sarankan satu yang disimpan, sisanya dihapus ke Recycle Bin.

use super::*;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use crate::wajah::putar;

/// "Sidik jari" kecil sebuah foto: pola terang-gelap 9x8 (dHash), warna rata-rata 2x2,
/// dan resolusi asli (untuk memilih yang terbaik).
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(in crate::tampilan) struct Sidik {
    pola: u64,
    warna: [u8; 12],
    pub(in crate::tampilan) lebar: u32,
    pub(in crate::tampilan) tinggi: u32,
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
fn gambar_mini(exif: Vec<u8>) -> Option<Gambar> {
    let e = exif::Reader::new().read_raw(exif).ok()?;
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

fn hitung_sidik(p: &Path) -> Option<Sidik> {
    // cepat: JPEG dari kamera/HP punya gambar mini di dalamnya, cukup baca bagian awal file
    let kepala = kepala_jpeg(p);
    let (g, lebar, tinggi) = match kepala {
        Some((Some(e), l, t)) => match gambar_mini(e) {
            Some(g) => (g, l, t),
            None => (baca_minimal(p, 96)?, l, t),
        },
        Some((None, l, t)) => (baca_minimal(p, 96)?, l, t),
        None => {
            let (l, t) = image::image_dimensions(p).unwrap_or((0, 0));
            (baca_minimal(p, 96)?, l, t)
        }
    };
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
    Some(Sidik { pola, warna, lebar, tinggi })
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

fn kelompok_mirip(media: &[Media], sidik: &HashMap<PathBuf, Sidik>, longgar: f32) -> Vec<(String, Vec<usize>, usize)> {
    let ada: Vec<(usize, &Sidik)> = media.iter().enumerate().filter(|(_, m)| !m.video).filter_map(|(i, m)| Some((i, sidik.get(&m.jalur)?))).collect();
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
        if self.mode != Mode::Bersih {
            pl.kelompok = per_bulan(&pl.media, pl.jenis);
            pl.unggul.clear();
            return;
        }
        let disimpan = pl.disimpan.get_or_insert_with(|| {
            std::fs::read(crate::data::folder_data().join("kelompok_disimpan.bin")).ok().and_then(|b| bincode::deserialize(&b).ok()).unwrap_or_default()
        });
        pl.tersembunyi.clear();
        let mut k = kelompok_mirip(&pl.media, &pl.sidik, pl.longgar);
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
            let berkas = crate::data::folder_data().join("sidik_foto3.bin");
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
                        _ => (p.clone(), hitung_sidik(p), true),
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
        if n < total {
            self.status = format!("Memeriksa kemiripan foto... {} dari {}. Ditemukan {} kelompok sejauh ini.", ribuan(n), ribuan(total), ribuan(grup));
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
            self.status = if grup == 0 {
                format!("{} foto diperiksa. Tidak ada foto yang mirip.", ribuan(total))
            } else {
                format!("{} foto diperiksa. Ditemukan {} kelompok foto mirip. Periksa dulu, lalu klik Hapus.", ribuan(total), ribuan(grup))
            };
        }
    }

    // ---------------- tampilan ----------------

    pub(in crate::tampilan) fn ui_bersih(&mut self, ui: &mut Ui) {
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
                let sub = if self.pl.media.is_empty() {
                    "Belum ada folder yang dibuka".to_string()
                } else if ukuran == 0 {
                    format!("{} kelompok foto mirip", ribuan(self.pl.kelompok.len()))
                } else {
                    format!("{}  ·  {} kelompok foto mirip", ukuran_teks(ukuran), ribuan(self.pl.kelompok.len()))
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
            ui.add_space(14.0);
            let n = self.pl.dipilih.len();
            let teks = if n == 0 { "Hapus".to_string() } else { format!("Hapus {} foto", ribuan(n)) };
            if tombol_hidup(ui, t(teks, 15.0, true, Color32::WHITE), MERAH, warna(0xD13438), 14, vec2(268.0, 46.0), n > 0 && self.proses.is_none()).clicked() {
                self.hapus_pilihan();
            }
            ui.add_space(6.0);
            ui.add(egui::Label::new(t("Foto dipindahkan ke Recycle Bin, jadi masih bisa dipulihkan dari sana.", 12.0, false, REDUP)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if tombol_teks(ui, "Pilih semua yang bukan Terbaik", 13.0, UNGU, UNGU_MUDA).clicked() {
                    self.pilih_bukan_terbaik();
                }
                if !self.pl.dipilih.is_empty() && tombol_teks(ui, "Lepas semua pilihan", 13.0, UNGU, UNGU_MUDA).clicked() {
                    self.pl.manual.clear();
                    self.susun();
                }
            });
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

    /// Hapus ke Recycle Bin: tombol Hapus di mode Bersihkan dan di mode Pilih & pindahkan.
    pub(super) fn hapus_pilihan(&mut self) {
        let daftar: Vec<PathBuf> = self.pl.dipilih.iter().filter_map(|&i| self.pl.media.get(i)).map(|m| m.jalur.clone()).collect();
        if daftar.is_empty() {
            return;
        }
        let ukuran: u64 = self.pl.dipilih.iter().filter_map(|&i| self.pl.media.get(i)).map(|m| m.ukuran).sum();
        // mode Bersihkan: kelompok yang semua fotonya ikut terhapus, beri tahu dulu
        let bersih = self.mode == Mode::Bersih;
        let habis = if bersih { self.pl.kelompok.iter().filter(|(_, ix)| ix.iter().all(|i| self.pl.dipilih.contains(i))).count() } else { 0 };
        let peringatan = if habis > 0 { format!("\n\nPerhatian: di {habis} kelompok, SEMUA fotonya ikut terhapus.") } else { String::new() };
        let (judul, satuan) = if bersih { ("Hapus foto", "foto") } else { ("Hapus", "file") };
        let demo = self.demo.is_some();
        if !demo && !tanya(judul, &format!("Pindahkan {} {satuan} ({}) ke Recycle Bin?{peringatan}", ribuan(daftar.len()), ukuran_teks(ukuran))) {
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
        let s = |pola: u64| Sidik { pola, warna: [0; 12], lebar: 0, tinggi: 0 };
        let daftar = [s(0), s(0xFFFF), s(1), s(0xFFFE)];
        let urut = urut_berantai(vec![0, 1, 2, 3], 0, |a| daftar[a]);
        assert_eq!(urut, vec![0, 2, 1, 3]);
    }
}
