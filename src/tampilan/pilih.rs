//! Layar depan (pilih mode) dan mode "Pilih & pindahkan sendiri":
//! pindai cepat semua foto dan video tanpa mengenali wajah, pilih sendiri,
//! lalu salin atau pindahkan ke satu folder di PC.

use super::*;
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
    kelompok: Vec<(String, std::ops::Range<usize>)>,
    dipilih: BTreeSet<usize>,
    jangkar: Option<usize>,
    lihat: Option<usize>,
    pratinjau: Option<(PathBuf, Option<TextureHandle>)>,
    memindai: bool,
    pub(super) tujuan: Option<PathBuf>,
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
    hasil.sort_by(|a, b| b.waktu.cmp(&a.waktu).then_with(|| a.jalur.cmp(&b.jalur)));
    hasil
}

/// Kelompok per bulan (pakai tanggal ubah file), urut sesuai `media`.
fn per_bulan(media: &[Media]) -> Vec<(String, std::ops::Range<usize>)> {
    let mut k: Vec<(String, std::ops::Range<usize>)> = vec![];
    let mut akhir = (0, 0);
    for (i, m) in media.iter().enumerate() {
        let (y, b, _) = tanggal_lokal(m.waktu);
        match k.last_mut() {
            Some((_, r)) if akhir == (y, b) => r.end = i + 1,
            _ => {
                k.push((format!("{} {y}", BULAN[(b - 1) as usize]), i..i + 1));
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
                let lebar = 360.0;
                ui.allocate_ui_with_layout(vec2(lebar * 2.0 + 24.0, 260.0), Layout::left_to_right(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    let kartu_mode = [
                        (Mode::Wajah, "Kelompokkan per wajah", "Aplikasi mengenali wajah di semua foto, lalu kamu tinggal memberi nama dan menyusun foldernya per orang."),
                        (Mode::Pilih, "Pilih & pindahkan sendiri", "Pilih sendiri foto dan video yang kamu mau, lalu salin atau pindahkan ke folder mana saja di PC ini."),
                    ];
                    for (mode, judul, isi) in kartu_mode {
                        if self.kartu_beranda(ui, mode, judul, isi, lebar) {
                            self.mode = mode;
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
            let m = kumpulkan(Path::new(&folder));
            k(Kabar::Media(folder, m));
        });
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
        self.pl.kelompok = per_bulan(&media);
        self.pl.media = media;
        self.pl.dipilih.clear();
        self.pl.jangkar = None;
        self.pl.lihat = None;
        self.pl.pratinjau = None;
        self.pl.memindai = false;
        if let Some(d) = &mut self.demo {
            d.siap = Some(std::time::Instant::now());
            if let Ok(v) = std::env::var("PF_DEMO_MEDIA") {
                let ix: Vec<usize> = v.split(',').filter_map(|x| x.trim().parse().ok()).filter(|&i| i < self.pl.media.len()).collect();
                self.pl.dipilih.extend(ix.iter().copied());
                if let Some(&i) = ix.first() {
                    self.lihat_media(i);
                }
            }
        }
    }

    fn lihat_media(&mut self, i: usize) {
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
            .exact_size(436.0)
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.kiri_pilih(ui));
        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 12, right: 24, top: 24, bottom: 8 }))
            .show(ui, |ui| self.kanan_pilih(ui));
    }

    fn kiri_pilih(&mut self, ui: &mut Ui) {
        ui.set_width(400.0);
        self.tautan_beranda(ui);
        let video = self.pl.media.iter().filter(|m| m.video).count();
        kartu(26).fill(UNGU_TUA).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(360.0);
            ui.vertical_centered(|ui| {
                ui.label(t("Pilih & pindahkan sendiri", 14.0, false, LILA));
                let n = ui.ctx().animate_value_with_time(Id::unique("jumlah-pilih"), self.pl.dipilih.len() as f32, 0.3).round() as usize;
                ui.label(t(format!("{} dipilih", ribuan(n)), 34.0, true, Color32::WHITE));
                let sub = if self.pl.media.is_empty() {
                    "Belum ada folder yang dibuka".to_string()
                } else {
                    format!("dari {} foto  ·  {} video", ribuan(self.pl.media.len() - video), ribuan(video))
                };
                ui.label(t(sub, 13.0, false, LILA));
                if !self.pl.folder.is_empty() {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(t(&self.pl.folder, 12.0, false, Color32::WHITE)).wrap());
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 290.0) / 2.0);
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let bisa = !self.pl.memindai;
                    if tombol_hidup(ui, t("Buka folder foto", 14.0, true, Color32::WHITE), warna(0x4B23B0), warna(0x5E33CC), 14, vec2(140.0, 40.0), bisa).clicked() {
                        self.pilih_sumber();
                    }
                    let teks = if self.pl.memindai { "Membaca..." } else { "Muat ulang" };
                    let ada = bisa && !self.pl.folder.is_empty();
                    if tombol_hidup(ui, t(teks, 14.0, true, UNGU_TUA), Color32::WHITE, warna(0xEDE6FF), 14, vec2(140.0, 40.0), ada).clicked() {
                        self.pindai_media();
                    }
                });
            });
        });
        ui.add_space(12.0);
        kartu(22).inner_margin(Margin::symmetric(8, 12)).show(ui, |ui| {
            ui.set_width(384.0);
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
        ui.add_space(12.0);
        kartu(22).inner_margin(Margin { left: 16, right: 10, top: 14, bottom: 12 }).show(ui, |ui| {
            ui.set_width(374.0);
            ui.set_min_height(ui.available_height() - 26.0);
            ui.label(t("Folder tujuan", 16.0, true, TEKS));
            ui.label(t("Pilih satu folder di PC ini sebagai tujuan.", 12.0, false, REDUP));
            ui.add_space(6.0);
            self.pohon_disk(ui);
        });
    }

    fn kanan_pilih(&mut self, ui: &mut Ui) {
        kartu(22).inner_margin(Margin { left: 20, right: 20, top: 18, bottom: 14 }).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let tinggi = ui.available_height();
            let lebar = ui.available_width();
            let kanan = (lebar * 0.36).clamp(280.0, 420.0);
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
        ui.horizontal(|ui| {
            ui.label(t("Foto & video", 16.0, true, TEKS));
            if total > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let semua = self.pl.dipilih.len() == total;
                    if tombol_teks(ui, if semua { "Batal pilih semua" } else { "Pilih semua" }, 13.0, UNGU, UNGU_MUDA).clicked() {
                        if semua {
                            self.pl.dipilih.clear();
                        } else {
                            self.pl.dipilih.extend(0..total);
                        }
                    }
                });
            }
        });
        ui.add(egui::Label::new(t("Klik untuk melihat.  Ctrl+klik atau lingkaran di pojok untuk memilih beberapa.  Shift+klik untuk rentang.", 12.0, false, REDUP)).wrap());
        ui.add_space(8.0);
        if total == 0 {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                let teks = if self.pl.memindai {
                    "Membaca daftar foto dan video..."
                } else if self.pl.folder.is_empty() {
                    "Klik  Buka folder foto  di kiri untuk mulai."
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
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                self.pl.dipilih.extend(0..total);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.pl.dipilih.clear();
            }
        }

        let jarak = 6.0;
        let w = ui.available_width() - 12.0;
        let kolom = ((w + jarak) / (112.0 + jarak)).floor().max(1.0) as usize;
        let sisi = (w - jarak * (kolom - 1) as f32) / kolom as f32;
        let judul_h = 38.0;
        let tinggi_total: f32 = self.pl.kelompok.iter().map(|(_, r)| judul_h + r.len().div_ceil(kolom) as f32 * (sisi + jarak)).sum();
        let mut minta: Vec<PathBuf> = vec![];
        let mut klik: Option<(usize, bool, bool)> = None; // (indeks, ctrl/lingkaran, shift)
        let mut klik_bulan: Option<usize> = None;
        let mods = ctx.input(|i| i.modifiers);
        let sekarang = waktu(&ctx);

        ScrollArea::vertical().auto_shrink(false).id_salt("media").show_viewport(ui, |ui, vp| {
            ui.set_min_size(vec2(w, tinggi_total));
            let o = ui.max_rect().min;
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
                let semua = r.clone().all(|i| self.pl.dipilih.contains(&i));
                p.text(o + vec2(2.0, y + judul_h / 2.0), Align2::LEFT_CENTER, format!("{judul}"), huruf(14.0, true), TEKS);
                p.text(o + vec2(2.0 + 8.0 + ui.fonts_mut(|f| f.layout_no_wrap(judul.clone(), huruf(14.0, true), TEKS).size().x), y + judul_h / 2.0), Align2::LEFT_CENTER, format!("· {}", ribuan(r.len())), huruf(13.0, false), REDUP);
                let teks = if semua { "Batal pilih" } else { "Pilih bulan ini" };
                let tr = Rect::from_min_size(o + vec2(w - 110.0, y + 6.0), vec2(110.0, judul_h - 12.0));
                let tresp = ui.interact(tr, Id::unique(("pilih-bulan", g)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                let h = ctx.animate_bool_with_time(tresp.id.with("sorot"), tresp.hovered(), CEPAT);
                ui.painter().rect_filled(tr, 8, UNGU_MUDA.gamma_multiply(h));
                ui.painter().text(tr.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, teks, huruf(12.0, true), UNGU);
                if tresp.clicked() {
                    klik_bulan = Some(g);
                }
                for (k, i) in r.clone().enumerate() {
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
                    if s > 0.0 {
                        p.rect(isi, 10, Color32::TRANSPARENT, Stroke::new(3.0, UNGU.gamma_multiply(s)), StrokeKind::Inside);
                    }
                    // lingkaran pilih di pojok kanan atas
                    let lc = pos2(isi.right() - 15.0, isi.top() + 15.0);
                    let tampak = s.max(h).max(if self.pl.dipilih.is_empty() { 0.0 } else { 0.6 });
                    if tampak > 0.0 {
                        p.circle_filled(lc, 10.0, Color32::WHITE.lerp_to_gamma(UNGU, s).gamma_multiply(tampak.max(0.9 * s)));
                        p.circle_stroke(lc, 10.0, Stroke::new(1.5, Color32::WHITE.gamma_multiply(tampak)));
                        if s > 0.0 {
                            let g = Stroke::new(2.0, Color32::WHITE.gamma_multiply(s));
                            let k = 0.5 + 0.5 * halus(s);
                            p.line_segment([lc + vec2(-4.0, 0.0) * k, lc + vec2(-1.0, 3.0) * k], g);
                            p.line_segment([lc + vec2(-1.0, 3.0) * k, lc + vec2(4.5, -3.0) * k], g);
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

        if let Some(g) = klik_bulan {
            let r = self.pl.kelompok[g].1.clone();
            if r.clone().all(|i| self.pl.dipilih.contains(&i)) {
                r.for_each(|i| {
                    self.pl.dipilih.remove(&i);
                });
            } else {
                self.pl.dipilih.extend(r);
            }
        }
        if let Some((i, ctrl, shift)) = klik {
            match (shift, self.pl.jangkar) {
                (true, Some(a)) => self.pl.dipilih.extend(a.min(i)..=a.max(i)),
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
                    let (r, _) = ui.allocate_exact_size(vec2(lebar, h * s), Sense::hover());
                    let a = self.foto_muncul.get(&usize::MAX).map_or(1.0, |&t0| halus(kemajuan(&ctx, t0, 0.2)));
                    egui::Image::new(&tex).corner_radius(14).tint(Color32::WHITE.gamma_multiply(a)).paint_at(ui, Rect::from_center_size(r.center(), vec2(w * s, h * s)));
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
        ui.label(t(format!("{}  ·  {}  ·  {}", if m.video { "Video" } else { "Foto" }, ukuran_teks(m.ukuran), tanggal_teks(m.waktu)), 12.0, false, REDUP));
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
                let _ = std::process::Command::new("explorer").arg(format!("/select,{}", m.jalur.display())).spawn();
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
        let plan: Vec<(PathBuf, Vec<PathBuf>)> = self.pl.dipilih.iter().map(|&i| (self.pl.media[i].jalur.clone(), vec![tujuan.clone()])).collect();
        let nama_tujuan = tujuan.to_string_lossy().into_owned();
        self.mulai_proses(mode, plan.len(), move |lapor| jalankan_dengan(&plan, mode, &file_riwayat(), &mut |i, foto, _| lapor(i, foto, &nama_tujuan)));
    }

    /// Setelah salin/pindah/kembalikan di mode ini: baca ulang daftar supaya sesuai isi folder sekarang.
    pub(super) fn segarkan_pilih(&mut self) {
        if self.mode == Mode::Pilih {
            self.pindai_media();
        }
    }

    // ---------------- pohon disk (tahap 2) ----------------

    fn pohon_disk(&mut self, ui: &mut Ui) {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| ui.label(t("Daftar disk dan folder dibuat di tahap 2.", 12.0, false, REDUP)));
    }
}
