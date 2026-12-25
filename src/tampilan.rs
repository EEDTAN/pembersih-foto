//! Jendela aplikasi (egui): panel kiri untuk mode dan pilihan, kanan untuk foto.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex};

use eframe::egui::{
    self, Align, Align2, Color32, ColorImage, CornerRadius, FontFamily, FontId, Frame, Id, Layout, Margin, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

use crate::ai::Mesin;
use crate::gambar::{baca_file, baca_kecil};
use crate::hapus::{ada_recycle_bin, ke_recycle_bin};
use crate::pembaruan::{InfoUpdate, cek_update, folder_update, unduh_update};
use crate::pindai::{self, Data, Foto, KATEGORI, Lewat, Tingkat};

const fn warna(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
const BG: Color32 = warna(0xEEF0F8);
const KARTU: Color32 = warna(0xFFFFFF);
const UNGU: Color32 = warna(0x5B21D6);
const UNGU_SOROT: Color32 = warna(0x6E36EE);
const UNGU_MUDA: Color32 = warna(0xF1EBFF);
const UNGU_GARIS: Color32 = warna(0xE2D8FB);
const TEKS: Color32 = warna(0x1E1B2E);
const REDUP: Color32 = warna(0x6B687A);
const HIJAU: Color32 = warna(0x15803D);
const MERAH: Color32 = warna(0xD01440);
const MERAH_SOROT: Color32 = warna(0xE11D48);

/// lebar foto paling kecil; lebar sebenarnya mengikuti jendela supaya kolom terisi sampai tepi kanan
const KOTAK: f32 = 132.0;
const JARAK: f32 = 10.0;
const ISI: f32 = 8.0; // jarak tepi kotak kelompok ke isinya
const T_JUDUL: f32 = 48.0;
const T_NAMA: f32 = 32.0;
const MAKS_THUMB: usize = 300;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Duplikat,
    TidakPenting,
}

enum Kabar {
    Maju(&'static str, usize, usize),
    Pindai(PathBuf, Vec<Foto>, usize, Lewat, Result<(), String>),
    Grup(Tingkat, Option<Vec<Vec<usize>>>),
    Thumb(PathBuf, Option<ColorImage>),
    Besar(PathBuf, Option<ColorImage>),
    HapusSelesai(Vec<usize>, Vec<String>),
    Update(InfoUpdate),
    UpdateMaju(f32),
    UpdateSiap(Result<PathBuf, String>),
}

/// Satu kelompok di layar: nomor bagian, posisi kiri, lebar, dan jumlah kolom foto di dalamnya.
#[derive(Clone, Copy)]
struct Petak {
    b: usize,
    x: f32,
    lebar: f32,
    kolom: usize,
}

/// Kelompok-kelompok yang berdampingan dalam satu baris.
struct Baris {
    y: f32,
    tinggi: f32,
    /// tinggi gambar (tanpa nama file)
    foto: f32,
    petak: Vec<Petak>,
}

/// Susun kelompok berdampingan tanpa mengubah urutan. Baris yang tidak penuh dilebarkan sampai tepi kanan.
/// `isi` = banyaknya foto tiap kelompok, `min` = lebar judul paling kecil dalam kolom.
fn tata_letak(isi: &[usize], lebar: f32, min: usize) -> Vec<Baris> {
    let kolom = (((lebar + JARAK) / (KOTAK + 2.0 * ISI + JARAK)) as usize).max(1);
    let normal = (lebar + JARAK) / kolom as f32 - JARAK - 2.0 * ISI;
    let bentang = |n: usize| n.max(min).min(kolom);
    let (mut hasil, mut y, mut i) = (vec![], 0.0, 0);
    while i < isi.len() {
        let (awal, mut pakai) = (i, 0);
        while i < isi.len() && pakai + bentang(isi[i]) <= kolom {
            pakai += bentang(isi[i]);
            i += 1;
        }
        let satuan = (lebar + JARAK) / pakai as f32;
        // foto ikut membesar kalau barisnya dilebarkan, tetapi tidak sampai raksasa
        let foto = (satuan - JARAK - 2.0 * ISI).min(normal * 1.5);
        let (mut x, mut petak, mut garis) = (0.0, vec![], 0);
        for (b, &n) in isi.iter().enumerate().take(i).skip(awal) {
            let l = bentang(n) as f32 * satuan;
            let k = n.clamp(1, bentang(n));
            petak.push(Petak { b, x, lebar: l - JARAK, kolom: k });
            garis = garis.max(n.div_ceil(k));
            x += l;
        }
        let tinggi = T_JUDUL + garis as f32 * (foto + T_NAMA + JARAK) - JARAK + 2.0 * ISI;
        hasil.push(Baris { y, tinggi, foto, petak });
        y += tinggi + JARAK;
    }
    hasil
}

struct Bagian {
    judul: String,
    foto: Vec<usize>,
    kunci: String,
}

/// Antrean gambar kecil: yang terakhir diminta (sedang terlihat) dikerjakan dulu.
type Antrean = Arc<(Mutex<VecDeque<PathBuf>>, Condvar)>;

pub struct App {
    ctx: egui::Context,
    tx: Sender<Kabar>,
    rx: Receiver<Kabar>,
    data: Arc<Mutex<Data>>,
    mesin: Arc<Mutex<Option<Mesin>>>,
    mode: Mode,
    tingkat: Tingkat,
    folder: Option<PathBuf>,
    foto: Vec<Foto>,
    lain: usize,
    lewat: Lewat,
    /// yang sudah dipindai untuk folder ini: (sidik piksel, isi menurut AI)
    siap: (bool, bool),
    kerja: Option<(&'static str, usize, usize)>,
    henti: Arc<AtomicBool>,
    galat: Option<String>,
    /// hasil hitungan untuk daftar foto sekarang: kelompok per tingkat, dan kategori tiap foto
    grup: HashMap<Tingkat, Vec<Vec<usize>>>,
    kat: Option<Vec<Option<usize>>>,
    bagian: Vec<Bagian>,
    kat_mati: HashSet<usize>,
    jumlah_kat: [usize; KATEGORI.len()],
    terhapus: HashSet<usize>,
    dipilih: HashSet<usize>,
    abaikan: HashSet<String>,
    n_abaikan: usize,
    baris: Vec<Baris>,
    /// lebar daftar saat `baris` disusun; 0 = harus disusun ulang
    lebar: f32,
    ke_atas: bool,
    thumb: HashMap<PathBuf, (Option<TextureHandle>, u64)>,
    minta: HashSet<PathBuf>,
    antrean: Antrean,
    bingkai: u64,
    besar: Option<(usize, usize, Option<TextureHandle>)>,
    toast: Option<(String, f64)>,
    update: Option<(InfoUpdate, Option<f32>, String)>,
    shot: Option<(PathBuf, f64)>,
}

fn t(teks: impl Into<String>, ukuran: f32, tebal: bool, warna: Color32) -> RichText {
    RichText::new(teks).font(huruf(ukuran, tebal)).color(warna)
}

fn huruf(ukuran: f32, tebal: bool) -> FontId {
    FontId::new(ukuran, if tebal { FontFamily::Name("tebal".into()) } else { FontFamily::Proportional })
}

fn tombol_warna(ui: &mut Ui, teks: &str, isi: Color32, sorot: Color32, tulisan: Color32, lebar: f32, aktif: bool) -> egui::Response {
    let b = egui::Button::new(t(teks, 14.0, true, tulisan)).fill(isi).stroke(Stroke::NONE).corner_radius(12).min_size(vec2(lebar, 38.0));
    ui.add_enabled_ui(aktif, |ui| {
        ui.visuals_mut().widgets.hovered.weak_bg_fill = sorot;
        ui.add(b)
    })
    .inner
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn tombol(ui: &mut Ui, teks: &str, utama: bool, lebar: f32, aktif: bool) -> egui::Response {
    if utama {
        tombol_warna(ui, teks, UNGU, UNGU_SOROT, Color32::WHITE, lebar, aktif)
    } else {
        tombol_warna(ui, teks, UNGU_MUDA, UNGU_GARIS, UNGU, lebar, aktif)
    }
}

/// Kartu pilihan dengan judul dan keterangan (bisa dipakai lewat keyboard: Tab lalu Spasi).
fn kartu_pilihan(ui: &mut Ui, judul: &str, ket: &str, aktif: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, aktif, judul));
    let p = ui.painter();
    let sorot = r.hovered() || r.has_focus();
    p.rect(rect, 12, if aktif { UNGU_MUDA } else { KARTU }, Stroke::new(if aktif || sorot { 2.0 } else { 1.0 }, if aktif || sorot { UNGU } else { UNGU_GARIS }), StrokeKind::Inside);
    let c = pos2(rect.left() + 20.0, rect.center().y);
    p.circle_stroke(c, 7.0, Stroke::new(1.5, if aktif { UNGU } else { REDUP }));
    if aktif {
        p.circle_filled(c, 4.0, UNGU);
    }
    p.text(pos2(rect.left() + 38.0, rect.top() + 18.0), Align2::LEFT_CENTER, judul, huruf(14.0, true), TEKS);
    p.text(pos2(rect.left() + 38.0, rect.top() + 37.0), Align2::LEFT_CENTER, ket, huruf(11.5, false), REDUP);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn ukuran(b: u64) -> String {
    let mb = b as f64 / 1e6;
    let s = if mb >= 1000.0 { format!("{:.1} GB", mb / 1000.0) } else if mb >= 1.0 { format!("{mb:.1} MB") } else { format!("{:.0} KB", (b as f64 / 1e3).ceil()) };
    s.replace('.', ",")
}

fn tekstur(g: image::RgbImage) -> ColorImage {
    ColorImage::from_rgb([g.width() as usize, g.height() as usize], g.as_raw())
}

fn pasang_gaya(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let bawaan = fonts.families[&FontFamily::Proportional].clone();
    let (mut biasa, mut tebal) = (vec![], vec![]);
    for (nama, untuk_biasa, untuk_tebal) in [("segoeui.ttf", true, false), ("segoeuib.ttf", false, true), ("seguisym.ttf", true, true)] {
        if let Ok(b) = std::fs::read(dir.join(nama)) {
            fonts.font_data.insert(nama.into(), Arc::new(egui::FontData::from_owned(b)));
            if untuk_biasa {
                biasa.push(nama.to_string());
            }
            if untuk_tebal {
                tebal.push(nama.to_string());
            }
        }
    }
    biasa.extend(bawaan.clone());
    tebal.extend(bawaan);
    fonts.families.insert(FontFamily::Proportional, biasa);
    fonts.families.insert(FontFamily::Name("tebal".into()), tebal);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.hyperlink_color = UNGU;
    v.selection.bg_fill = UNGU;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(12);
        w.fg_stroke.color = TEKS;
    }
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, UNGU_GARIS);
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, UNGU);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.interaction.selectable_labels = false;
    });
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        pasang_gaya(&cc.egui_ctx);
        let (tx, rx) = channel();
        let env = |k: &str| std::env::var(k).ok().filter(|s| !s.is_empty());
        let app = App {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            data: Arc::new(Mutex::new(Data::muat())),
            mesin: Default::default(),
            // PF_SHOT/PF_FOLDER/PF_MODE/PF_TINGKAT/PF_PILIH: foto layar untuk mengecek tampilan tanpa mouse
            mode: if env("PF_MODE").as_deref() == Some("2") { Mode::TidakPenting } else { Mode::Duplikat },
            tingkat: match env("PF_TINGKAT").as_deref() {
                Some("2") => Tingkat::HampirSama,
                Some("3") => Tingkat::Mirip,
                _ => Tingkat::Identik,
            },
            folder: None,
            foto: vec![],
            lain: 0,
            lewat: Lewat::default(),
            siap: (false, false),
            kerja: None,
            henti: Default::default(),
            galat: None,
            grup: HashMap::new(),
            kat: None,
            bagian: vec![],
            kat_mati: HashSet::new(),
            jumlah_kat: [0; KATEGORI.len()],
            terhapus: HashSet::new(),
            dipilih: HashSet::new(),
            abaikan: pindai::muat_abaikan(),
            n_abaikan: 0,
            baris: vec![],
            lebar: 0.0,
            ke_atas: false,
            thumb: HashMap::new(),
            minta: HashSet::new(),
            antrean: Default::default(),
            bingkai: 0,
            besar: None,
            toast: None,
            update: None,
            shot: env("PF_SHOT").map(|s| (s.into(), f64::MAX)),
        };
        for _ in 0..3 {
            let (a, k) = (app.antrean.clone(), app.kirim());
            std::thread::spawn(move || {
                loop {
                    let p = {
                        let mut q = a.0.lock().unwrap();
                        while q.is_empty() {
                            q = a.1.wait(q).unwrap();
                        }
                        q.pop_back().unwrap()
                    };
                    let g = baca_file(&p).ok().and_then(|b| baca_kecil(&b, 285).ok()).map(|g| {
                        // sisi panjang 380 piksel; gambar tampil utuh, tidak dipotong
                        let k = 380.0 / g.width().max(g.height()) as f32;
                        let (w, h) = ((g.width() as f32 * k) as u32, (g.height() as f32 * k) as u32);
                        tekstur(if k < 1.0 { image::imageops::thumbnail(&g, w.max(1), h.max(1)) } else { g })
                    });
                    k(Kabar::Thumb(p, g));
                }
            });
        }
        // pembaruan hanya dicek di versi yang dipasang lewat installer
        if crate::ai::folder_program().join("unins000.exe").exists() || env("PF_CEK_UPDATE").is_some() {
            let k = app.kirim();
            std::thread::spawn(move || {
                let _ = std::fs::remove_dir_all(folder_update());
                if let Some(i) = cek_update() {
                    k(Kabar::Update(i));
                }
            });
        }
        let mut app = app;
        if let Some(f) = env("PF_FOLDER") {
            app.pilih_folder(f.into());
        }
        app
    }

    /// Uji tampilan tanpa mouse, hanya saat PF_SHOT diisi: jalankan aksi yang diminta, lalu foto layar.
    fn demo(&mut self) {
        let ada = |k: &str| std::env::var_os(k).is_some();
        if self.shot.is_none() || self.kerja.is_some() || self.bagian.is_empty() {
            return;
        }
        if ada("PF_PILIH") {
            self.pilih_saran();
        }
        if ada("PF_SIMPAN") {
            let m = std::time::Instant::now();
            self.sembunyikan(self.bagian[0].foto.clone());
            self.pesan(format!("Simpan semua: {:.2?}", m.elapsed()));
        }
        if ada("PF_BESAR") {
            self.buka_besar(0, 0);
        }
        if let Some(s) = &mut self.shot {
            s.1 = self.ctx.input(|i| i.time) + 1.5;
        }
    }

    fn kirim(&self) -> impl Fn(Kabar) + Send + Sync + Clone + 'static {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        move |k| {
            let _ = tx.send(k);
            ctx.request_repaint();
        }
    }

    fn pesan(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), self.ctx.input(|i| i.time) + 5.0));
    }

    fn pilih_folder(&mut self, f: PathBuf) {
        self.folder = Some(f);
        self.foto.clear();
        self.siap = (false, false);
        self.susun();
        self.pindai();
    }

    /// (perlu sidik piksel, perlu AI)
    fn perlu(&self) -> (bool, bool) {
        (self.mode == Mode::Duplikat, self.mode == Mode::TidakPenting || self.tingkat == Tingkat::Mirip)
    }

    fn sudah_siap(&self) -> bool {
        let p = self.perlu();
        (!p.0 || self.siap.0) && (!p.1 || self.siap.1)
    }

    fn ganti(&mut self) {
        self.galat = None;
        self.susun();
        if self.folder.is_some() && !self.sudah_siap() && self.kerja.is_none() {
            self.pindai();
        }
    }

    fn pindai(&mut self) {
        let Some(akar) = self.folder.clone() else { return };
        self.galat = None;
        self.kerja = Some(("Mencari foto", 0, 0));
        self.henti = Default::default();
        self.siap = (false, false);
        let (perlu, data, mesin, henti, k) = (self.perlu(), self.data.clone(), self.mesin.clone(), self.henti.clone(), self.kirim());
        std::thread::spawn(move || {
            let (mut foto, mut lain, mut lewat) = (vec![], 0, Lewat::default());
            let r = (|| -> Result<(), String> {
                (foto, lain) = pindai::daftar(&akar)?;
                let mut d = data.lock().unwrap_or_else(|e| e.into_inner());
                if perlu.0 {
                    lewat = pindai::baca_sidik(&akar, &foto, &mut d, &|a, b| k(Kabar::Maju("Membaca semua piksel", a, b)), &henti)?;
                }
                if perlu.1 {
                    let mut m = mesin.lock().unwrap_or_else(|e| e.into_inner());
                    let l = pindai::baca_isi(&akar, &foto, &mut d, &mut m, &|a, b| k(Kabar::Maju("Mengenali isi gambar", a, b)), &henti)?;
                    lewat = Lewat { disk: lewat.disk.max(l.disk), dikenal: lewat.dikenal.max(l.dikenal) };
                }
                Ok(())
            })();
            k(Kabar::Pindai(akar, foto, lain, lewat, r));
        });
    }

    fn terima(&mut self) {
        while let Ok(k) = self.rx.try_recv() {
            match k {
                Kabar::Maju(s, a, b) => {
                    if self.kerja.is_some() {
                        self.kerja = Some((s, a, b));
                    }
                }
                Kabar::Pindai(f, foto, lain, lewat, r) => {
                    self.kerja = None;
                    if self.folder.as_ref() != Some(&f) {
                        self.pindai();
                        continue;
                    }
                    (self.foto, self.lain, self.lewat) = (foto, lain, lewat);
                    self.terhapus.clear();
                    self.grup.clear();
                    self.kat = None;
                    match r {
                        Ok(()) => {
                            // tandai semua yang datanya lengkap; mode yang belum dipindai menyusul saat dibuka
                            let d = self.data.lock().unwrap_or_else(|e| e.into_inner());
                            let gagal = self.lewat.disk + self.lewat.dikenal;
                            self.siap = (
                                self.perlu().0 || self.foto.iter().filter(|f| d.sidik(f).is_none()).count() <= gagal,
                                self.perlu().1 || self.foto.iter().filter(|f| d.isi(f).is_none()).count() <= gagal,
                            );
                        }
                        Err(e) => self.galat = Some(e),
                    }
                    self.susun();
                    self.demo();
                }
                Kabar::Grup(t, g) => {
                    self.kerja = None;
                    match g {
                        Some(g) => {
                            self.grup.insert(t, g);
                            self.susun();
                            self.demo();
                        }
                        None => self.galat = Some("Dibatalkan.".into()),
                    }
                }
                Kabar::Thumb(p, g) => {
                    self.minta.remove(&p);
                    let x = g.map(|g| self.ctx.load_texture("thumb", g, TextureOptions::LINEAR));
                    self.thumb.insert(p, (x, self.bingkai));
                }
                Kabar::Besar(p, g) => {
                    if let Some((b, i, x)) = &mut self.besar
                        && self.bagian.get(*b).and_then(|b| b.foto.get(*i)).is_some_and(|&n| self.foto[n].jalur == p)
                    {
                        *x = g.map(|g| self.ctx.load_texture("besar", g, TextureOptions::LINEAR));
                    }
                }
                Kabar::HapusSelesai(ok, gagal) => {
                    self.kerja = None;
                    let b: u64 = ok.iter().map(|&i| self.foto[i].tanda.0).sum();
                    let mut s = format!("{} foto ({}) dipindahkan ke Recycle Bin.", ok.len(), ukuran(b));
                    if let Some(g) = gagal.first() {
                        s += &format!(" {} gagal: {g}", gagal.len());
                    }
                    self.terhapus.extend(ok);
                    self.susun_di_tempat();
                    self.pesan(s);
                }
                Kabar::Update(i) => self.update = Some((i, None, String::new())),
                Kabar::UpdateMaju(p) => {
                    if let Some(u) = &mut self.update {
                        u.1 = Some(p);
                    }
                }
                Kabar::UpdateSiap(r) => {
                    let hasil = r.and_then(|f| {
                        std::process::Command::new(f).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn().map_err(|e| e.to_string())
                    });
                    match (hasil, &mut self.update) {
                        (Ok(_), _) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        (Err(e), Some(u)) => (u.1, u.2) = (None, format!("Gagal: {e}")),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Susun ulang daftar di kanan sesuai mode. Pilihan dikosongkan supaya tidak ada foto terpilih yang tidak terlihat.
    /// Hitungan yang berat diingat di `grup` dan `kat` sampai folder dipindai lagi.
    fn susun(&mut self) {
        self.dipilih.clear();
        self.bagian.clear();
        self.besar = None;
        self.lebar = 0.0;
        self.ke_atas = true;
        self.n_abaikan = 0;
        self.jumlah_kat = Default::default();
        if !self.sudah_siap() {
            return;
        }
        if self.mode == Mode::Duplikat {
            let Some(grup) = self.grup.get(&self.tingkat) else {
                self.bandingkan();
                return;
            };
            for g in grup {
                let g: Vec<usize> = g.iter().copied().filter(|i| !self.terhapus.contains(i)).collect();
                if g.len() < 2 {
                    continue;
                }
                let kunci = pindai::kunci(&self.foto, &g);
                if self.abaikan.contains(&kunci) {
                    self.n_abaikan += 1;
                    continue;
                }
                self.bagian.push(Bagian { judul: String::new(), foto: g, kunci });
            }
        } else {
            if self.kat.is_none() {
                let d = self.data.lock().unwrap_or_else(|e| e.into_inner());
                self.kat = Some(self.foto.iter().map(|f| d.isi(f).and_then(|x| pindai::kategori(f, x))).collect());
            }
            let mut per: Vec<Vec<usize>> = vec![vec![]; KATEGORI.len()];
            for (i, k) in self.kat.iter().flatten().enumerate() {
                let Some(k) = *k else { continue };
                if self.terhapus.contains(&i) {
                    continue;
                }
                if self.abaikan.contains(&*self.foto[i].jalur.to_string_lossy()) {
                    self.n_abaikan += 1;
                } else {
                    per[k].push(i);
                }
            }
            for (k, g) in per.into_iter().enumerate() {
                self.jumlah_kat[k] = g.len();
                if !g.is_empty() && !self.kat_mati.contains(&k) {
                    self.bagian.push(Bagian { judul: KATEGORI[k].0.into(), foto: g, kunci: String::new() });
                }
            }
        }
    }

    /// Susun ulang tanpa mengubah posisi gulir dan pilihan yang masih terlihat.
    fn susun_di_tempat(&mut self) {
        let pilihan = std::mem::take(&mut self.dipilih);
        self.susun();
        self.ke_atas = false;
        self.dipilih = self.bagian.iter().flat_map(|b| &b.foto).copied().filter(|i| pilihan.contains(i)).collect();
    }

    /// Membandingkan ribuan foto bisa beberapa detik: dikerjakan di belakang layar.
    fn bandingkan(&mut self) {
        self.kerja = Some(("Membandingkan foto", 0, 0));
        self.henti = Default::default();
        let (foto, data, t, henti, k) = (self.foto.clone(), self.data.clone(), self.tingkat, self.henti.clone(), self.kirim());
        std::thread::spawn(move || {
            let d = data.lock().unwrap_or_else(|e| e.into_inner());
            let g = pindai::kelompok(&foto, &d, t, &henti);
            drop(d);
            k(Kabar::Grup(t, g));
        });
    }

    fn pilih_saran(&mut self) {
        let lompat = if self.mode == Mode::Duplikat { 1 } else { 0 };
        self.dipilih = self.bagian.iter().flat_map(|b| b.foto.iter().skip(lompat).copied()).collect();
    }

    fn klik_foto(&mut self, b: usize, i: usize) {
        if self.dipilih.remove(&i) {
            return;
        }
        if self.mode == Mode::Duplikat && self.bagian[b].foto.iter().all(|x| *x == i || self.dipilih.contains(x)) {
            self.pesan("Harus ada satu foto yang tersisa di tiap kelompok.");
            return;
        }
        self.dipilih.insert(i);
    }

    fn hapus(&mut self) {
        let grup: Vec<Vec<usize>> = self.bagian.iter().map(|b| b.foto.clone()).collect();
        let (aman, tolak) = pindai::boleh_hapus(&self.foto, &self.dipilih, (self.mode == Mode::Duplikat).then_some(&grup));
        let (aman, tanpa): (Vec<_>, Vec<_>) = aman.into_iter().partition(|&i| ada_recycle_bin(&self.foto[i].jalur));
        if !tanpa.is_empty() {
            MessageDialog::new()
                .set_level(MessageLevel::Warning)
                .set_title("Tidak ada Recycle Bin")
                .set_description("Flashdisk, kartu memori, dan drive jaringan tidak punya Recycle Bin, jadi foto di sana akan terhapus selamanya. Aplikasi ini tidak menghapusnya.\n\nSalin dulu fotonya ke hard disk, lalu bersihkan di sana.")
                .show();
        }
        if aman.is_empty() {
            if tolak > 0 {
                self.pesan("Foto berubah atau hilang sejak dipindai. Klik Pindai ulang dulu.");
            }
            return;
        }
        let b: u64 = aman.iter().map(|&i| self.foto[i].tanda.0).sum();
        let mut s = format!("Pindahkan {} foto ({}) ke Recycle Bin?\n\nFoto masih bisa dikembalikan dari Recycle Bin.", aman.len(), ukuran(b));
        if tolak > 0 {
            s += &format!("\n\n{tolak} foto lain dilewati karena berubah sejak dipindai.");
        }
        let ya = MessageDialog::new().set_level(MessageLevel::Warning).set_title("Hapus foto").set_description(s).set_buttons(MessageButtons::YesNo).show();
        if ya != MessageDialogResult::Yes {
            return;
        }
        self.kerja = Some(("Memindahkan ke Recycle Bin", 0, aman.len()));
        self.henti = Default::default();
        let (k, henti) = (self.kirim(), self.henti.clone());
        let daftar: Vec<(usize, PathBuf)> = aman.into_iter().map(|i| (i, self.foto[i].jalur.clone())).collect();
        std::thread::spawn(move || {
            let (mut ok, mut gagal) = (vec![], vec![]);
            for (n, (i, p)) in daftar.iter().enumerate() {
                if henti.load(Ordering::Relaxed) {
                    break;
                }
                match ke_recycle_bin(p) {
                    Ok(()) => ok.push(*i),
                    Err(e) => gagal.push(format!("{} ({e})", p.file_name().unwrap_or_default().to_string_lossy())),
                }
                k(Kabar::Maju("Memindahkan ke Recycle Bin", n + 1, daftar.len()));
            }
            k(Kabar::HapusSelesai(ok, gagal));
        });
    }

    // ---------------- panel kiri ----------------

    fn kiri(&mut self, ui: &mut Ui) {
        let sibuk = self.kerja.is_some();
        ui.label(t("Pembersih Foto", 24.0, true, TEKS));
        ui.add_space(6.0);
        ui.add_enabled_ui(!sibuk, |ui| {
            let l = (ui.available_width() - 8.0) / 2.0;
            ui.horizontal(|ui| {
                for (m, n) in [(Mode::Duplikat, "Duplikat"), (Mode::TidakPenting, "Tidak penting")] {
                    if tombol(ui, n, self.mode == m, l, true).clicked() && self.mode != m {
                        self.mode = m;
                        self.ganti();
                    }
                }
            });
            ui.add_space(8.0);
            match &self.folder {
                Some(f) => {
                    ui.add(egui::Label::new(t(f.to_string_lossy(), 12.5, false, REDUP)).truncate()).on_hover_text(f.to_string_lossy());
                    ui.horizontal(|ui| {
                        if tombol(ui, "Ganti folder", false, l, true).clicked() {
                            self.tanya_folder();
                        }
                        if tombol(ui, "Pindai ulang", false, l, true).clicked() {
                            self.pindai();
                        }
                    });
                }
                None => {
                    if tombol(ui, "Pilih folder foto", true, ui.available_width(), true).clicked() {
                        self.tanya_folder();
                    }
                }
            }
            ui.add_space(10.0);
            if self.mode == Mode::Duplikat {
                ui.label(t("Seberapa sama?", 14.0, true, TEKS));
                for (k, n, ket) in [
                    (Tingkat::Identik, "Identik", "Semua piksel sama, tanpa kecuali"),
                    (Tingkat::HampirSama, "Hampir sama", "Termasuk salinan WhatsApp, diperkecil"),
                    (Tingkat::Mirip, "Mirip", "Termasuk jepretan beruntun, pose beda"),
                ] {
                    if kartu_pilihan(ui, n, ket, self.tingkat == k) && self.tingkat != k {
                        self.tingkat = k;
                        self.ganti();
                    }
                }
            } else {
                ui.label(t("Yang dicari", 14.0, true, TEKS));
                for (k, (n, ket)) in KATEGORI.iter().enumerate() {
                    let mut nyala = !self.kat_mati.contains(&k);
                    let teks = if self.siap.1 { format!("{n}  ({})", self.jumlah_kat[k]) } else { n.to_string() };
                    if ui.checkbox(&mut nyala, t(teks, 13.5, false, TEKS)).on_hover_text(*ket).changed() {
                        if nyala { self.kat_mati.remove(&k) } else { self.kat_mati.insert(k) };
                        self.susun();
                    }
                }
            }
        });
        ui.add_space(4.0);
        if self.n_abaikan > 0 && ui.link(t(format!("Tampilkan lagi {} yang disembunyikan", self.n_abaikan), 12.5, false, UNGU)).clicked() {
            let foto: HashSet<String> = self.foto.iter().map(|f| f.jalur.to_string_lossy().into_owned()).collect();
            // hanya milik folder dan mode ini
            let dup = self.mode == Mode::Duplikat;
            self.abaikan.retain(|k| k.contains('|') != dup || !k.split('|').all(|j| foto.contains(j)));
            pindai::simpan_abaikan(&self.abaikan);
            self.susun();
        }
        let n = self.lain + self.lewat.dikenal;
        if n > 0 && !sibuk {
            ui.label(t(format!("{n} file dilewati: rusak atau formatnya belum didukung (misalnya HEIC)."), 12.0, false, REDUP));
        }
        if self.lewat.disk > 0 && !sibuk {
            ui.label(t(format!("{} foto gagal dibaca dari drive. Cek kabelnya, lalu pindai ulang.", self.lewat.disk), 12.0, false, MERAH));
        }

        // tombol aksi selalu di dasar panel
        ui.add_space((ui.available_height() - 86.0).max(0.0));
        let l = (ui.available_width() - 8.0) / 2.0;
        let ada = !self.dipilih.is_empty() && !sibuk;
        ui.horizontal(|ui| {
            let s = if self.mode == Mode::Duplikat { "Pilih semua saran" } else { "Pilih semua" };
            if tombol(ui, s, false, l, !self.bagian.is_empty() && !sibuk).clicked() {
                self.pilih_saran();
            }
            if tombol(ui, "Lepas semua", false, l, ada).clicked() {
                self.dipilih.clear();
            }
        });
        let b: u64 = self.dipilih.iter().map(|&i| self.foto[i].tanda.0).sum();
        let teks = if self.dipilih.is_empty() { "Hapus".into() } else { format!("Hapus {} foto ({})", self.dipilih.len(), ukuran(b)) };
        if ui.vertical_centered(|ui| tombol_warna(ui, &teks, MERAH, MERAH_SOROT, Color32::WHITE, ui.available_width(), ada)).inner.clicked() {
            self.hapus();
        }
    }

    fn tanya_folder(&mut self) {
        if let Some(f) = rfd::FileDialog::new().set_title("Pilih folder foto").pick_folder() {
            self.pilih_folder(f);
        }
    }

    // ---------------- daftar foto ----------------

    fn kanan(&mut self, ui: &mut Ui) {
        if let Some((s, a, b)) = self.kerja {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.36);
                ui.label(t(s, 20.0, true, TEKS));
                ui.label(t(if b > 0 { format!("{a} dari {b}") } else { "Sebentar...".into() }, 14.0, false, REDUP));
                ui.add_space(6.0);
                ui.add(egui::ProgressBar::new(a as f32 / b.max(1) as f32).desired_width(360.0).desired_height(10.0).fill(UNGU));
                ui.add_space(10.0);
                if tombol(ui, "Batal", false, 120.0, !self.henti.load(Ordering::Relaxed)).clicked() {
                    self.henti.store(true, Ordering::Relaxed);
                }
            });
            return;
        }
        if self.bagian.is_empty() {
            let (a, b) = if let Some(g) = &self.galat {
                ("Pemindaian berhenti", g.clone())
            } else if self.folder.is_none() {
                ("Pilih folder foto dulu", "Isi foldernya diperiksa sampai folder terdalam. Tidak ada foto yang dihapus tanpa persetujuanmu.".into())
            } else if !self.sudah_siap() {
                ("Folder ini belum dipindai untuk pilihan ini", "Klik Pindai ulang di kiri.".into())
            } else if self.mode == Mode::Duplikat {
                ("Tidak ada duplikat", format!("{} foto sudah diperiksa.", self.foto.len()))
            } else {
                ("Tidak ada yang perlu dibuang", format!("{} foto sudah diperiksa.", self.foto.len()))
            };
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.4);
                ui.label(t(a, 20.0, true, TEKS));
                ui.label(t(b, 14.0, false, REDUP));
            });
            return;
        }
        let n: usize = self.bagian.iter().map(|b| b.foto.len()).sum();
        if self.mode == Mode::Duplikat {
            let lebih: u64 = self.bagian.iter().flat_map(|b| &b.foto[1..]).map(|&i| self.foto[i].tanda.0).sum();
            ui.label(t(format!("{} kelompok, {} foto berlebih ({})", self.bagian.len(), n - self.bagian.len(), ukuran(lebih)), 18.0, true, TEKS));
        } else {
            ui.label(t(format!("{n} gambar mungkin tidak penting"), 18.0, true, TEKS));
        }
        ui.label(t("Klik foto untuk memilih, klik dua kali untuk melihat besar. AI dan saran bisa keliru, jadi periksa dulu.", 12.5, false, REDUP));
        ui.add_space(4.0);

        let lebar = (ui.available_width() - 14.0).floor();
        if lebar != self.lebar {
            self.lebar = lebar;
            let isi: Vec<usize> = self.bagian.iter().map(|b| b.foto.len()).collect();
            self.baris = tata_letak(&isi, lebar, 2);
        }
        let mut area = ScrollArea::vertical().auto_shrink(false);
        if std::mem::take(&mut self.ke_atas) {
            area = area.vertical_scroll_offset(0.0);
        }
        area.show_viewport(ui, |ui, vp| {
            ui.set_height(self.baris.last().map_or(0.0, |b| b.y + b.tinggi + JARAK));
            let asal = ui.min_rect().min;
            let mut aksi: Option<Box<dyn FnOnce(&mut App)>> = None;
            let awal = self.baris.partition_point(|b| b.y + b.tinggi < vp.top());
            let akhir = self.baris.partition_point(|b| b.y < vp.bottom());
            for n in awal..akhir {
                let (y, tinggi, foto) = (self.baris[n].y, self.baris[n].tinggi, self.baris[n].foto);
                for p in 0..self.baris[n].petak.len() {
                    let Petak { b, x, lebar, kolom } = self.baris[n].petak[p];
                    let r = Rect::from_min_size(asal + vec2(x, y), vec2(lebar, tinggi));
                    ui.painter().rect(r, 14, KARTU, Stroke::new(1.0, UNGU_GARIS), StrokeKind::Inside);
                    let judul = Rect::from_min_size(r.min + vec2(ISI + 2.0, ISI - 2.0), vec2(lebar - 2.0 * ISI - 2.0, T_JUDUL - 4.0));
                    if let Some(a) = self.judul(ui, judul, b) {
                        aksi = Some(a);
                    }
                    // hanya baris foto yang terlihat yang digambar
                    let (l, t) = ((lebar - 2.0 * ISI + JARAK) / kolom as f32, foto + T_NAMA + JARAK);
                    let atas = y + ISI + T_JUDUL;
                    let g1 = ((vp.top() - atas) / t).max(0.0) as usize;
                    let g2 = ((vp.bottom() - atas) / t).max(0.0).ceil() as usize;
                    for k in g1 * kolom..(g2 * kolom).min(self.bagian[b].foto.len()) {
                        let pos = asal + vec2(x + ISI + (k % kolom) as f32 * l, atas + (k / kolom) as f32 * t);
                        self.foto_kotak(ui, Rect::from_min_size(pos, vec2(l - JARAK, t - JARAK)), b, k);
                    }
                }
            }
            if let Some(a) = aksi {
                a(self);
            }
        });
    }

    fn judul(&mut self, ui: &mut Ui, r: Rect, b: usize) -> Option<Box<dyn FnOnce(&mut App)>> {
        let dup = self.mode == Mode::Duplikat;
        let g = &self.bagian[b];
        let judul = if dup { format!("Kelompok {}  ·  {} foto", b + 1, g.foto.len()) } else { format!("{}  ·  {}", g.judul, g.foto.len()) };
        let mut aksi: Option<Box<dyn FnOnce(&mut App)>> = None;
        let mut anak = ui.new_child(egui::UiBuilder::new().id_salt(("judul", b)).max_rect(r).layout(Layout::left_to_right(Align::Max)));
        anak.painter().text(r.min, Align2::LEFT_TOP, judul, huruf(15.0, true), TEKS);
        let mut link = |s: &str| anak.link(t(s, 13.0, false, UNGU)).clicked();
        if link(if dup { "Pilih saran" } else { "Pilih semua" }) {
            aksi = Some(Box::new(move |a| {
                let f = a.bagian[b].foto.clone();
                a.dipilih.remove(&f[0]);
                a.dipilih.extend(f.into_iter().skip(dup as usize));
            }));
        }
        if dup {
            if link("Simpan semua") {
                aksi = Some(Box::new(move |a| {
                    let f = a.bagian[b].foto.clone();
                    a.sembunyikan(f);
                }));
            }
        } else if g.foto.iter().any(|i| self.dipilih.contains(i)) && link("Yang dipilih ternyata penting") {
            aksi = Some(Box::new(move |a| {
                let f = a.bagian[b].foto.iter().copied().filter(|i| a.dipilih.contains(i)).collect();
                a.sembunyikan(f);
            }));
        }
        aksi
    }

    /// Jangan tawarkan lagi (diingat sampai "Tampilkan lagi" diklik). Hanya bagian yang berubah yang disentuh.
    /// Mode Duplikat: `foto` = satu kelompok utuh. Mode Tidak penting: foto mana saja.
    fn sembunyikan(&mut self, foto: Vec<usize>) {
        let foto: HashSet<usize> = foto.into_iter().collect();
        self.dipilih.retain(|i| !foto.contains(i));
        if self.mode == Mode::Duplikat {
            if let Some(b) = self.bagian.iter().position(|b| foto.contains(&b.foto[0])) {
                self.abaikan.insert(self.bagian.remove(b).kunci);
                self.n_abaikan += 1;
            }
        } else {
            self.abaikan.extend(foto.iter().map(|&i| self.foto[i].jalur.to_string_lossy().into_owned()));
            self.n_abaikan += foto.len();
            for b in &mut self.bagian {
                b.foto.retain(|i| !foto.contains(i));
                if let Some(k) = KATEGORI.iter().position(|k| k.0 == b.judul) {
                    self.jumlah_kat[k] = b.foto.len();
                }
            }
            self.bagian.retain(|b| !b.foto.is_empty());
        }
        self.lebar = 0.0; // baris disusun ulang pada gambar berikutnya
        pindai::simpan_abaikan(&self.abaikan);
    }

    fn foto_kotak(&mut self, ui: &mut Ui, r: Rect, b: usize, k: usize) {
        let i = self.bagian[b].foto[k];
        let f = self.foto[i].clone();
        let resp = ui.interact(r, Id::unique(("foto", i)), Sense::click());
        let dipilih = self.dipilih.contains(&i);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, dipilih, f.jalur.to_string_lossy()));
        let kotak = Rect::from_min_size(r.min, vec2(r.width(), r.height() - T_NAMA));
        let p = ui.painter().clone();
        p.rect_filled(r, 10, KARTU);
        p.rect_filled(kotak, 10, warna(0xE4E6F1));
        match self.thumb.get_mut(&f.jalur) {
            Some((x, pakai)) => {
                *pakai = self.bingkai;
                match x {
                    Some(x) => {
                        let s = x.resolution_vec2();
                        let s = s * (kotak.width() / s.x).min(kotak.height() / s.y);
                        egui::Image::new((x.id(), s)).corner_radius(6).paint_at(ui, Rect::from_center_size(kotak.center(), s));
                    }
                    None => {
                        p.text(kotak.center(), Align2::CENTER_CENTER, "Tidak bisa dibuka", huruf(12.0, false), REDUP);
                    }
                }
            }
            None => {
                p.rect_filled(kotak, 10, UNGU_MUDA);
                if self.minta.insert(f.jalur.clone()) {
                    let mut q = self.antrean.0.lock().unwrap();
                    q.push_back(f.jalur.clone());
                    // yang sudah lama lewat digulir tidak perlu dibuka
                    while q.len() > 80 {
                        if let Some(p) = q.pop_front() {
                            self.minta.remove(&p);
                        }
                    }
                    self.antrean.1.notify_one();
                }
            }
        }
        if dipilih {
            p.rect_filled(kotak, 10, Color32::from_rgba_unmultiplied(208, 20, 64, 40));
        }
        let garis = if dipilih { Stroke::new(3.0, MERAH) } else if resp.hovered() || resp.has_focus() { Stroke::new(2.0, UNGU) } else { Stroke::new(1.0, UNGU_GARIS) };
        p.rect_stroke(r, 10, garis, StrokeKind::Inside);
        // lencana di sudut: dipilih untuk dihapus, atau disarankan disimpan
        let lencana = if dipilih { Some(("Akan dihapus", MERAH)) } else if self.mode == Mode::Duplikat && k == 0 { Some(("★ Simpan", HIJAU)) } else { None };
        if let Some((s, w)) = lencana {
            let g = p.layout_no_wrap(s.into(), huruf(12.0, true), Color32::WHITE);
            let kr = Rect::from_min_size(kotak.min + vec2(7.0, 7.0), g.size() + vec2(14.0, 6.0));
            p.rect_filled(kr, 8, w);
            p.galley(kr.min + vec2(7.0, 3.0), g, Color32::WHITE);
        }
        let mut job = egui::text::LayoutJob::simple_singleline(f.jalur.file_name().unwrap_or_default().to_string_lossy().into(), huruf(11.5, false), TEKS);
        job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 14.0);
        let g = p.layout_job(job);
        p.galley(pos2(r.left() + 7.0, kotak.bottom() + 1.0), g, TEKS);
        let mut ket = ukuran(f.tanda.0);
        if self.mode == Mode::Duplikat
            && let Ok(d) = self.data.try_lock()
            && let Some(s) = d.sidik(&f)
        {
            ket = format!("{} × {}  ·  {ket}", s.lebar, s.tinggi);
        }
        p.text(pos2(r.left() + 7.0, r.bottom() - 3.0), Align2::LEFT_BOTTOM, ket, huruf(10.5, false), REDUP);

        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(f.jalur.to_string_lossy());
        if resp.double_clicked() {
            // klik pertama sudah mengubah pilihan: kembalikan
            self.klik_foto(b, i);
            self.buka_besar(b, k);
        } else if resp.clicked() {
            self.klik_foto(b, i);
        }
    }

    // ---------------- lihat besar ----------------

    fn buka_besar(&mut self, b: usize, k: usize) {
        let p = self.foto[self.bagian[b].foto[k]].jalur.clone();
        self.besar = Some((b, k, None));
        let kirim = self.kirim();
        std::thread::spawn(move || {
            let g = baca_file(&p).ok().and_then(|b| baca_kecil(&b, 1000).ok()).map(|g| {
                let m = g.width().max(g.height());
                // panorama panjang diperkecil supaya muat di kartu grafis
                if m > 4096 { image::imageops::thumbnail(&g, (g.width() * 4096 / m).max(1), (g.height() * 4096 / m).max(1)) } else { g }
            });
            kirim(Kabar::Besar(p, g.map(tekstur)));
        });
    }

    fn jendela_besar(&mut self, ctx: &egui::Context) {
        let Some((b, k, x)) = self.besar.clone() else { return };
        let (n, i) = (self.bagian[b].foto.len(), self.bagian[b].foto[k]);
        let layar = ctx.content_rect().size();
        let (mut tutup, mut ke) = (false, None);
        let m = egui::Modal::new(Id::unique("besar")).frame(Frame::new().fill(KARTU).corner_radius(16).inner_margin(14)).show(ctx, |ui| {
            let maks = vec2(layar.x - 90.0, layar.y - 150.0);
            ui.set_width(maks.x);
            ui.add(egui::Label::new(t(self.foto[i].jalur.to_string_lossy(), 13.0, false, TEKS)).truncate());
            let (r, _) = ui.allocate_exact_size(maks, Sense::hover());
            ui.painter().rect_filled(r, 10, BG);
            match &x {
                Some(x) => {
                    let s = x.resolution_vec2();
                    let z = (r.width() / s.x).min(r.height() / s.y).min(2.0);
                    egui::Image::new((x.id(), s * z)).paint_at(ui, Rect::from_center_size(r.center(), s * z));
                }
                None => {
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, "Membuka...", huruf(14.0, false), REDUP);
                }
            }
            ui.horizontal(|ui| {
                if tombol(ui, "‹ Sebelumnya", false, 120.0, k > 0).clicked() || (k > 0 && ui.input(|i| i.key_pressed(egui::Key::ArrowLeft))) {
                    ke = Some(k.wrapping_sub(1));
                }
                if tombol(ui, "Berikutnya ›", false, 120.0, k + 1 < n).clicked() || (k + 1 < n && ui.input(|i| i.key_pressed(egui::Key::ArrowRight))) {
                    ke = Some(k + 1);
                }
                ui.label(t(format!("{} dari {n}", k + 1), 13.0, false, REDUP));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    tutup = tombol(ui, "Tutup", true, 100.0, true).clicked();
                    if tombol(ui, if self.dipilih.contains(&i) { "Batal hapus" } else { "Pilih untuk dihapus" }, false, 170.0, true).clicked() {
                        self.klik_foto(b, i);
                    }
                });
            });
        });
        if tutup || m.should_close() {
            self.besar = None;
        } else if let Some(k) = ke {
            self.buka_besar(b, k);
        }
    }

    fn jendela_update(&mut self, ctx: &egui::Context) {
        let Some((info, maju, galat)) = self.update.clone() else { return };
        let (mut nanti, mut mulai) = (false, false);
        egui::Modal::new(Id::unique("update")).frame(Frame::new().fill(KARTU).corner_radius(16).inner_margin(20)).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(t(format!("Versi {} tersedia", info.versi), 20.0, true, TEKS));
            ui.label(t(format!("Ukuran unduhan {}.", ukuran(info.ukuran)), 13.0, false, REDUP));
            if !galat.is_empty() {
                ui.label(t(&galat, 13.0, false, MERAH));
            }
            ui.add_space(8.0);
            if let Some(p) = maju {
                ui.add(egui::ProgressBar::new(p).desired_height(10.0).fill(UNGU));
            } else {
                ui.horizontal(|ui| {
                    nanti = tombol(ui, "Nanti", false, 120.0, true).clicked();
                    mulai = tombol(ui, "Perbarui sekarang", true, ui.available_width(), true).clicked();
                });
            }
        });
        if nanti {
            self.update = None;
        } else if mulai {
            self.update = Some((info.clone(), Some(0.0), String::new()));
            let k = self.kirim();
            std::thread::spawn(move || {
                let r = unduh_update(&info, &|p| k(Kabar::UpdateMaju(p)));
                k(Kabar::UpdateSiap(r));
            });
        }
    }

    fn rapikan_thumb(&mut self) {
        if self.thumb.len() > MAKS_THUMB {
            let batas = self.bingkai.saturating_sub(2);
            let mut lama: Vec<(u64, PathBuf)> = self.thumb.iter().filter(|x| x.1.1 < batas).map(|(p, x)| (x.1, p.clone())).collect();
            lama.sort();
            for (_, p) in lama.into_iter().take(self.thumb.len() - MAKS_THUMB * 3 / 4) {
                self.thumb.remove(&p);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.bingkai += 1;
        self.terima();
        let ctx = ui.ctx().clone();
        egui::Panel::left("kiri")
            .frame(Frame::new().fill(KARTU).inner_margin(Margin::same(18)))
            .exact_size(330.0)
            .show_separator_line(false)
            .resizable(false)
            .show(ui, |ui| self.kiri(ui));
        egui::CentralPanel::no_frame()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 20, right: 8, top: 16, bottom: 0 }))
            .show(ui, |ui| self.kanan(ui));
        self.jendela_besar(&ctx);
        self.jendela_update(&ctx);
        self.rapikan_thumb();

        let kini = ctx.input(|i| i.time);
        if let Some((s, sampai)) = &self.toast {
            if kini < *sampai {
                egui::Area::new(Id::unique("toast")).anchor(Align2::CENTER_BOTTOM, vec2(165.0, -24.0)).order(egui::Order::Foreground).show(&ctx, |ui| {
                    Frame::new().fill(TEKS).corner_radius(12).inner_margin(Margin::symmetric(18, 12)).show(ui, |ui| ui.label(t(s, 14.0, false, Color32::WHITE)));
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            } else {
                self.toast = None;
            }
        }
        if let Some((f, kapan)) = self.shot.clone() {
            if kini >= kapan {
                self.shot = None;
                let c = ctx.clone();
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |g| simpan_layar(&c, &f, &g))));
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

fn simpan_layar(ctx: &egui::Context, f: &Path, g: &ColorImage) {
    let px: Vec<u8> = g.pixels().iter().flat_map(|c| c.to_array()).collect();
    let _ = image::save_buffer(f, &px, g.width() as u32, g.height() as u32, image::ColorType::Rgba8);
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

#[cfg(test)]
mod tes {
    use super::*;

    #[test]
    fn baris_terisi_sampai_tepi_kanan() {
        let isi = [2, 3, 1, 2, 40, 2, 5, 2, 2, 7, 1];
        for lebar in [580.0, 900.0, 1160.0, 1900.0] {
            let b = tata_letak(&isi, lebar, 2);
            let urut: Vec<usize> = b.iter().flat_map(|b| b.petak.iter().map(|p| p.b)).collect();
            assert_eq!(urut, (0..isi.len()).collect::<Vec<_>>(), "semua kelompok tampil sekali dan berurutan");
            for b in &b {
                let p = b.petak.last().unwrap();
                assert!((p.x + p.lebar - lebar).abs() < 0.1);
                // foto terakhir tiap kelompok muat di dalam kotaknya
                for p in &b.petak {
                    let garis = isi[p.b].div_ceil(p.kolom) as f32;
                    assert!(T_JUDUL + garis * (b.foto + T_NAMA + JARAK) <= b.tinggi + JARAK);
                    assert!((p.lebar - 2.0 * ISI + JARAK) / p.kolom as f32 - JARAK >= 130.0);
                }
            }
            assert!(b.windows(2).all(|b| b[0].y + b[0].tinggi < b[1].y));
        }
    }
}
