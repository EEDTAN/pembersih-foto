//! Jendela aplikasi (egui). Tampilan mengikuti versi Python 1.3: kolom kiri ungu, tab "1. Beri nama" dan "2. Susun folder".
//! Semua hitungan berat (rencana salin, jumlah foto per folder) hanya dihitung ulang saat data berubah, bukan tiap frame.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align, Align2, Button, Color32, ColorImage, CornerRadius, FontFamily, FontId, Frame, Id, Layout, Margin, RichText, Rect,
    ScrollArea, Sense, Stroke, StrokeKind, TextEdit, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

use crate::data::{Orang, file_riwayat, folder_model, muat_cache};
use crate::logika::{
    Folder, folder_untuk, jalankan_dengan, jalur_simpul, kembalikan_terakhir_dengan, muat_riwayat, pecah_per_orang, peta_susunan,
    rapikan_nama_folder, simpul, simpul_mut,
};
use crate::pembaruan::{InfoUpdate, VERSI, cek_update, folder_update, model_ada, unduh_model, unduh_update};
use crate::pindai::{Hasil, MIN_WAJAH_KELOMPOK, Pesan, kenali, pindai, potong};
use crate::wajah::{Gambar, Mesin, baca, baca_minimal, ubah_ukuran};

mod pilih;
use pilih::{Media, Mode, Pilih};

const fn warna(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
const BG: Color32 = warna(0xEEF0F8);
const KARTU: Color32 = warna(0xFFFFFF);
const UNGU: Color32 = warna(0x5B21D6);
const UNGU_TUA: Color32 = warna(0x2E0B7A);
const UNGU_MUDA: Color32 = warna(0xF1EBFF);
const UNGU_GARIS: Color32 = warna(0xE2D8FB);
const LILA: Color32 = warna(0xC9B8FF);
const TEKS: Color32 = warna(0x1E1B2E);
const REDUP: Color32 = warna(0x8A8798);
const HIJAU: Color32 = warna(0x16A34A);
const MERAH: Color32 = warna(0xE11D48);
const PANEL: Color32 = warna(0xF8F7FC);
const KUNING: Color32 = warna(0xFFC24B);
const KUNING_TUA: Color32 = warna(0xF2AE2E);

const MAKS_CONTOH: usize = 30; // contoh wajah yang diingat per nama
const WAJAH_PER_HALAMAN: usize = 60; // wajah per halaman di jendela Lihat wajah
const PER_HALAMAN: usize = 40; // kartu orang yang ditampilkan sekaligus
const KARAKTER_TERLARANG: &str = "\\/:*?\"<>|";

enum Kabar {
    P(Pesan),
    Wajah(u64, usize, ColorImage),
    Potongan(u64, Vec<(ColorImage, PathBuf)>),
    Pratinjau(PathBuf, Option<ColorImage>),
    /// foto pratinjau resolusi penuh (dimuat saat di-zoom)
    PratinjauPenuh(PathBuf, Option<ColorImage>),
    Thumb(PathBuf, Option<ColorImage>),
    Update(InfoUpdate),
    UnduhUpdate(u64, u64),
    UpdateSiap(Result<PathBuf, String>),
    ProsesSelesai(Result<(usize, usize), String>),
    /// hasil pindai cepat mode Pilih: (folder, media)
    Media(String, Vec<Media>),
    /// tanggal pemotretan sedang dibaca: (folder, sudah, total)
    TanggalJalan(String, usize, usize),
    /// tanggal pemotretan yang berbeda dari tanggal file
    Tanggal(String, HashMap<PathBuf, std::time::SystemTime>),
    /// sidik foto mode Bersih: (folder, potongan hasil, sudah, total)
    Sidik(String, Vec<(PathBuf, pilih::Sidik)>, usize, usize),
    /// hasil periksa "ada orang" per foto: (folder, isi, selesai, total)
    Orang(String, Vec<(PathBuf, bool)>, usize, usize),
    OrangPesan(String),
    /// pencarian duplikat: (folder, selesai, total, kelompok kalau sudah selesai)
    Dup(String, usize, usize, Option<Vec<Vec<PathBuf>>>),
}

/// Salin / pindah / kembalikan yang sedang berjalan di belakang layar.
struct Proses {
    mode: &'static str, // "salin", "pindah", "kembalikan"
    total: usize,
    mulai: f64,
    /// (sudah selesai, nama file, tujuan) — diisi oleh thread pekerja
    info: Arc<Mutex<(usize, String, String)>>,
    batal: Arc<AtomicBool>,
    /// waktu selesai, untuk memudarkan layar proses
    selesai: Option<f64>,
}

enum Aksi {
    Pilih(Vec<usize>),
    TambahFolder(Option<Vec<usize>>),
    HapusFolder(Vec<usize>),
    PerOrang(Vec<usize>),
    GantiNamaFolder(Vec<usize>, String),
    Centang(Vec<usize>, String, bool),
    BeriNama(usize, String),
    Lihat(usize),
}

/// Angka turunan dari hasil pindai + nama + susunan. Dihitung ulang hanya saat salah satunya berubah.
#[derive(Default)]
struct Turunan {
    ada_hasil: bool,
    foto_per_nama: HashMap<String, usize>,
    hitung: HashMap<String, usize>,     // jalur folder -> jumlah foto
    rencana: Vec<(PathBuf, Vec<String>)>, // foto -> folder relatif
    lama: usize,                        // jumlah salinan kalau tiap orang disalin sendiri-sendiri
    lepas: Vec<String>,                 // nama yang tidak masuk folder mana pun
    contoh: Vec<PathBuf>,               // contoh foto di folder terpilih
    foto_dipilih: usize,
}

struct Lihat {
    i: usize,
    isian: String,
    pot: Vec<(TextureHandle, PathBuf)>,
    pos: usize,
    memuat: bool,
    angkatan: u64,
    pratinjau: Option<(PathBuf, Option<TextureHandle>)>,
}

struct Kelola {
    baru: String,
    ganti: Option<(String, String)>,
}

struct Update {
    info: InfoUpdate,
    status: String,
    progres: Option<f32>,
    sibuk: bool,
    gagal: bool,
}

pub struct App {
    ctx: egui::Context,
    tx: Sender<Kabar>,
    rx: Receiver<Kabar>,
    mesin: Arc<Mutex<Option<Mesin>>>,
    orang: Orang,
    folder: String,
    base: String,
    tujuan_otomatis: String,
    status: String,
    info: String,
    progres: f32,
    sibuk: bool,
    hasil: Option<Hasil>,
    angkatan: u64,
    angkatan_lihat: u64,
    nama: Vec<String>,
    isian: Vec<String>,
    otomatis: HashSet<usize>,
    tampil: Vec<usize>,
    jumlah_tampil: usize,
    foto_profil: HashMap<usize, TextureHandle>,
    tab2: bool,
    pilih: Option<Vec<usize>>,
    nama_folder: String,
    fokus_nama_folder: bool,
    tur: Turunan,
    kotor: bool,
    thumb: HashMap<PathBuf, Option<TextureHandle>>,
    thumb_minta: HashSet<PathBuf>,
    lihat: Option<Lihat>,
    kelola: Option<Kelola>,
    update: Option<Update>,
    aksi: Vec<Aksi>,
    demo: Option<Demo>,
    // gerak kecil: kapan sesuatu muncul/berubah (detik, jam egui)
    folder_baru: Option<(Vec<usize>, f64)>,
    kilat: HashMap<usize, f64>,
    foto_muncul: HashMap<usize, f64>,
    thumb_muncul: HashMap<PathBuf, f64>,
    /// ukuran kotak foto di mode Pilih/Bersih: 0 Kecil .. 3 Sangat besar (diingat di ukuran_foto.txt)
    ukuran_foto: usize,
    toast: Option<(String, f64)>,
    proses: Option<Proses>,
    mode: Mode,
    pl: Pilih,
    /// folder foto yang terakhir dipindai di sesi ini (huruf kecil, tanpa garis miring di akhir)
    folder_pindai: Option<String>,
}

/// Mode uji, hanya lewat variabel lingkungan PF_DEMO_*: pindai folder, isi nama kartu, pilih folder,
/// lalu simpan foto layar ke PF_SHOT dan tutup. Dipakai untuk mengecek tampilan tanpa menggerakkan mouse.
struct Demo {
    nama: Vec<String>,
    pilih: Option<Vec<usize>>,
    lihat: bool,
    tambah: Vec<Option<Vec<usize>>>,
    shot: Option<PathBuf>,
    mulai_pindai: bool,
    // PF_DEMO_FILM: setelah siap, jalankan beberapa gerak sekaligus lalu ambil foto layar tiap frame
    film: Option<(std::time::Instant, usize)>,
    siap: Option<std::time::Instant>,
    klik_tahap: u8,
    /// jumlah frame tambahan dari PF_DEMO_ESC / PF_DEMO_GULIR yang sudah dikirim
    ekstra: u32,
    proses_dimulai: bool,
    pindai_kedua: bool,
}

impl Demo {
    fn dari_env() -> Option<Demo> {
        let v = |k: &str| std::env::var(k).ok().filter(|s| !s.is_empty());
        v("PF_SHOT")?;
        Some(Demo {
            nama: v("PF_DEMO_NAMA").map(|s| s.split(',').map(str::to_string).collect()).unwrap_or_default(),
            pilih: v("PF_DEMO_PILIH").map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()),
            lihat: v("PF_DEMO_LIHAT").is_some(),
            // "0,0,0;0,0" = buat folder di [0,0,0] lalu di [0,0]; "-" = folder baru di akar
            tambah: v("PF_DEMO_TAMBAH")
                .map(|s| s.split(';').map(|j| (j != "-").then(|| j.split(',').filter_map(|x| x.parse().ok()).collect())).collect())
                .unwrap_or_default(),
            shot: v("PF_SHOT").map(PathBuf::from),
            mulai_pindai: v("PF_DEMO_FOLDER").is_some(),
            film: None,
            klik_tahap: 0,
            ekstra: 0,
            proses_dimulai: false,
            pindai_kedua: false,
            siap: None,
        })
    }
}

// ---------------- bantuan tampilan ----------------

fn t(teks: impl Into<String>, ukuran: f32, tebal: bool, warna: Color32) -> RichText {
    let r = RichText::new(teks).size(ukuran).color(warna);
    if tebal { r.family(FontFamily::Name("tebal".into())) } else { r }
}

fn huruf(ukuran: f32, tebal: bool) -> FontId {
    FontId::new(ukuran, if tebal { FontFamily::Name("tebal".into()) } else { FontFamily::Proportional })
}

// ---------------- gerak kecil ----------------
// Semua gerak singkat (0,1-0,25 detik) supaya terasa halus tanpa membuat aplikasi lambat.

const CEPAT: f32 = 0.12;
/// Ukuran foto di daftar: (nama, lebar kotak minimal, resolusi gambar kecil)
/// (nama, resolusi gambar kecil). Jumlah kolom: Kecil = sebanyak muat, Sangat besar = 1, di antaranya bertingkat rata.
const UKURAN_FOTO: [(&str, usize); 4] = [("Kecil", 144), ("Sedang", 280), ("Besar", 400), ("Sangat besar", 600)];
const SEDANG: f32 = 0.22;
const UNGU_SOROT: Color32 = warna(0x6E36EE);

/// Melambat di akhir (cubic out).
fn halus(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Kemajuan 0..1 sejak `mulai` selama `lama` detik. Selama belum selesai, layar digambar ulang.
fn kemajuan(ctx: &egui::Context, mulai: f64, lama: f32) -> f32 {
    let k = ((ctx.input(|i| i.time) - mulai) as f32 / lama).clamp(0.0, 1.0);
    if k < 1.0 {
        ctx.request_repaint();
    }
    k
}

fn waktu(ctx: &egui::Context) -> f64 {
    ctx.input(|i| i.time)
}

/// Tombol yang warnanya berubah pelan saat disorot dan sedikit mengecil saat ditekan.
fn tombol_hidup(ui: &mut Ui, teks: RichText, isi: Color32, sorot: Color32, radius: u8, ukuran: egui::Vec2, aktif: bool) -> egui::Response {
    let g = egui::WidgetText::from(teks).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let ukuran = ukuran.max(g.size() + vec2(24.0, 12.0));
    let (rect, resp) = ui.allocate_exact_size(ukuran, if aktif { Sense::click() } else { Sense::hover() });
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let h = ctx.animate_bool_with_time(resp.id.with("sorot"), aktif && resp.hovered(), CEPAT);
        let tekan = ctx.animate_bool_with_time(resp.id.with("tekan"), aktif && resp.is_pointer_button_down_on(), 0.07);
        let r = rect.shrink(tekan * 2.0);
        let mut p = ui.painter().clone();
        if !aktif {
            p.multiply_opacity(0.55);
        }
        p.rect_filled(r, radius, isi.lerp_to_gamma(sorot, h));
        p.galley(r.center() - g.size() / 2.0, g, TEKS);
    }
    if aktif { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

fn tombol(ui: &mut Ui, teks: &str, utama: bool, lebar: f32) -> egui::Response {
    let (isi, sorot, warna) = if utama { (UNGU, UNGU_SOROT, Color32::WHITE) } else { (UNGU_MUDA, UNGU_GARIS, UNGU) };
    tombol_hidup(ui, t(teks, 14.0, true, warna), isi, sorot, 14, vec2(lebar, 40.0), true)
}

/// Tombol teks tanpa latar (latar muncul pelan saat disorot).
fn tombol_teks(ui: &mut Ui, teks: &str, ukuran: f32, warna: Color32, sorot: Color32) -> egui::Response {
    tombol_hidup(ui, t(teks, ukuran, true, warna), Color32::TRANSPARENT, sorot, 10, vec2(0.0, 30.0), true)
}

fn kartu(radius: u8) -> Frame {
    Frame::new().fill(KARTU).corner_radius(radius)
}

fn ikon_folder(p: &egui::Painter, kiri_tengah: egui::Pos2) {
    let (w, h) = (18.0, 14.0);
    let atas = kiri_tengah.y - h / 2.0;
    let x = kiri_tengah.x;
    p.rect_filled(Rect::from_min_size(pos2(x, atas), vec2(w * 0.45, h * 0.45)), 2, KUNING_TUA);
    p.rect_filled(Rect::from_min_size(pos2(x, atas + h * 0.18), vec2(w, h * 0.82)), 3, KUNING);
}

/// Teks satu baris; kalau lebih panjang dari `lebar`, dipotong dengan "…". Mengembalikan kotak teksnya.
fn teks_pendek(p: &egui::Painter, kiri_tengah: egui::Pos2, teks: &str, font: FontId, warna: Color32, lebar: f32) -> Rect {
    let mut job = egui::text::LayoutJob::simple_singleline(teks.to_string(), font, warna);
    job.wrap = egui::text::TextWrapping::truncate_at_width(lebar.max(10.0));
    let g = p.layout_job(job);
    let pos = pos2(kiri_tengah.x, kiri_tengah.y - g.size().y / 2.0);
    let r = Rect::from_min_size(pos, g.size());
    p.galley(pos, g, warna);
    r
}

fn garis_pohon(p: &egui::Painter, rect: Rect, dalam: usize) {
    for d in 0..dalam {
        let x = rect.left() + 12.0 + d as f32 * 22.0;
        p.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(2.0, UNGU_GARIS));
    }
}

fn ribuan(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (k, c) in s.chars().enumerate() {
        if k > 0 && (s.len() - k) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn tanya(judul: &str, isi: &str) -> bool {
    MessageDialog::new().set_title(judul).set_description(isi).set_buttons(MessageButtons::YesNo).show() == MessageDialogResult::Yes
}

fn kabari(judul: &str, isi: &str, level: MessageLevel) {
    MessageDialog::new().set_title(judul).set_description(isi).set_level(level).show();
}

fn gambar_ke(g: &Gambar) -> ColorImage {
    ColorImage::from_rgb([g.w, g.h], &g.px)
}

/// Potongan persegi di tengah foto, untuk contoh foto.
fn foto_kecil(p: &Path, ukuran: usize) -> Option<ColorImage> {
    let g = baca_minimal(p, ukuran as u16)?;
    let s = g.w.min(g.h);
    let (x0, y0) = ((g.w - s) / 2, (g.h - s) / 2);
    let mut px = Vec::with_capacity(s * s * 3);
    for y in y0..y0 + s {
        px.extend_from_slice(&g.px[(y * g.w + x0) * 3..(y * g.w + x0 + s) * 3]);
    }
    Some(gambar_ke(&ubah_ukuran(&Gambar { w: s, h: s, px }, ukuran, ukuran)))
}

/// Kotak nama yang bisa diketik atau dipilih dari daftar. Mengembalikan nama saat selesai diketik/dipilih.
fn kotak_nama(ui: &mut Ui, id: Id, isian: &mut String, daftar: &[String], lebar: f32) -> Option<String> {
    let mut hasil = None;
    ui.allocate_ui_with_layout(vec2(lebar, 34.0), Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let r = ui.add(
            TextEdit::singleline(isian)
                .id(id)
                .font(huruf(13.0, true))
                .text_color(TEKS)
                .align(Align2::CENTER_CENTER)
                .hint_text(t("Ketik nama", 13.0, false, REDUP))
                .desired_width(lebar - 34.0)
                .margin(Margin::symmetric(8, 7)),
        );
        if r.lost_focus() {
            hasil = Some(isian.clone());
        }
        ui.menu_button(t("▾", 14.0, true, UNGU), |ui| {
            ui.set_min_width(160.0);
            if daftar.is_empty() {
                ui.label(t("Belum ada nama", 12.0, false, REDUP));
            }
            ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for n in daftar {
                    if ui.add(Button::new(t(n, 13.0, false, TEKS)).frame_when_inactive(false).min_size(vec2(150.0, 26.0))).clicked() {
                        *isian = n.clone();
                        hasil = Some(n.clone());
                        ui.close();
                    }
                }
            });
        });
    });
    hasil
}

pub fn pasang_gaya(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let mut muat = |nama: &str, file: &str| {
        let ada = std::fs::read(dir.join(file)).ok().map(|b| fonts.font_data.insert(nama.into(), Arc::new(egui::FontData::from_owned(b))));
        ada.is_some()
    };
    let biasa = muat("segoe", "segoeui.ttf");
    let tebal = muat("segoe-tebal", "segoeuib.ttf");
    let simbol = muat("simbol", "seguisym.ttf");
    let mut urutan_biasa = vec![];
    let mut urutan_tebal = vec![];
    if biasa {
        urutan_biasa.push("segoe".to_string());
    }
    if tebal {
        urutan_tebal.push("segoe-tebal".to_string());
    } else if biasa {
        urutan_tebal.push("segoe".to_string());
    }
    if simbol {
        urutan_biasa.push("simbol".into());
        urutan_tebal.push("simbol".into());
    }
    let bawaan = fonts.families[&FontFamily::Proportional].clone();
    urutan_biasa.extend(bawaan.iter().cloned());
    urutan_tebal.extend(bawaan);
    fonts.families.insert(FontFamily::Proportional, urutan_biasa);
    fonts.families.insert(FontFamily::Name("tebal".into()), urutan_tebal);
    ctx.set_fonts(fonts);

    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.window_stroke = Stroke::new(1.0, UNGU_GARIS);
    v.window_corner_radius = CornerRadius::same(18);
    v.extreme_bg_color = Color32::WHITE;
    v.selection.bg_fill = UNGU_GARIS;
    v.selection.stroke = Stroke::new(1.0, UNGU);
    v.hyperlink_color = UNGU;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(12);
        w.fg_stroke.color = TEKS;
    }
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, UNGU_GARIS);
    v.widgets.inactive.weak_bg_fill = UNGU_MUDA;
    v.widgets.hovered.weak_bg_fill = UNGU_GARIS;
    v.widgets.hovered.bg_fill = UNGU_GARIS;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, warna(0xCBB9F7));
    v.widgets.active.weak_bg_fill = UNGU_GARIS;
    v.widgets.open.weak_bg_fill = UNGU_MUDA;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, UNGU_GARIS);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.scroll.bar_width = 8.0;
        s.interaction.selectable_labels = false;
    });
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        pasang_gaya(&cc.egui_ctx);
        let (tx, rx) = channel();
        let mut orang = Orang::muat();
        // susunan folder hanya untuk satu sesi: tiap aplikasi dibuka, daftar folder mulai kosong lagi.
        // Nama wajah, folder tujuan, dan riwayat Kembalikan tetap disimpan. (Demo tangkapan layar memakai susunan contoh.)
        if !orang.susunan.is_empty() && std::env::var_os("PF_SHOT").is_none() {
            orang.susunan.clear();
            let _ = orang.simpan_susunan();
        }
        let pilih = (!orang.susunan.is_empty()).then(|| vec![0]);
        let nama_folder = orang.susunan.first().map(|f| f.nama.clone()).unwrap_or_default();
        let mut app = App {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            mesin: Arc::new(Mutex::new(None)),
            orang,
            folder: String::new(),
            base: String::new(),
            tujuan_otomatis: String::new(),
            status: "Pilih folder foto, lalu klik Mulai pindai.".into(),
            info: String::new(),
            progres: 0.0,
            sibuk: false,
            hasil: None,
            angkatan: 0,
            angkatan_lihat: 0,
            nama: vec![],
            isian: vec![],
            otomatis: HashSet::new(),
            tampil: vec![],
            jumlah_tampil: 0,
            foto_profil: HashMap::new(),
            tab2: false,
            pilih,
            nama_folder,
            fokus_nama_folder: false,
            tur: Turunan::default(),
            kotor: true,
            thumb: HashMap::new(),
            thumb_minta: HashSet::new(),
            folder_baru: None,
            kilat: HashMap::new(),
            foto_muncul: HashMap::new(),
            thumb_muncul: HashMap::new(),
            ukuran_foto: std::fs::read_to_string(crate::data::folder_data().join("ukuran_foto.txt"))
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .or_else(|| std::env::var("PF_DEMO_UKURAN").ok()?.parse().ok())
                .unwrap_or(0usize)
                .min(3),
            toast: None,
            proses: None,
            folder_pindai: None,
            // layar depan saat dibuka; demo tangkapan layar langsung ke mode yang diminta (bawaan: wajah)
            mode: match (std::env::var_os("PF_SHOT").is_some(), std::env::var("PF_DEMO_MODE").as_deref()) {
                (false, _) | (true, Ok("beranda")) => Mode::Beranda,
                (true, Ok("pilih")) => Mode::Pilih,
                (true, Ok("bersih")) => Mode::Bersih,
                _ => Mode::Wajah,
            },
            pl: Pilih::default(),
            lihat: None,
            kelola: None,
            update: None,
            aksi: vec![],
            demo: Demo::dari_env(),
        };
        // cek pembaruan hanya di versi yang dipasang lewat installer (atau saat dites dengan PF_CEK_UPDATE=1)
        let terpasang = crate::wajah::folder_program().join("unins000.exe").exists();
        if terpasang || std::env::var_os("PF_CEK_UPDATE").is_some() {
            std::thread::spawn(|| {
                // installer pembaruan yang sudah terpasang dihapus (ditunda, menunggu installernya selesai)
                std::thread::sleep(std::time::Duration::from_secs(30));
                let _ = std::fs::remove_dir_all(folder_update());
            });
            let k = app.kirim();
            std::thread::spawn(move || {
                if let Some(info) = cek_update() {
                    k(Kabar::Update(info));
                }
            });
        }
        if let Some(d) = &mut app.demo {
            app.folder = std::env::var("PF_DEMO_FOLDER").unwrap_or_default();
            app.pl.folder = app.folder.clone();
            app.tab2 = std::env::var("PF_DEMO_TAB").is_ok_and(|t| t == "2");
            if !d.mulai_pindai {
                d.siap = Some(std::time::Instant::now());
            }
            if let Some(j) = d.pilih.clone() {
                app.pilih_simpul(Some(j));
            }
            if std::env::var_os("PF_DEMO_KELOLA").is_some() {
                app.kelola = Some(Kelola { baru: String::new(), ganti: None });
            }
        }
        app
    }

    fn jalankan_demo(&mut self) {
        let Some(d) = &mut self.demo else { return };
        if d.mulai_pindai {
            d.mulai_pindai = false;
            match self.mode {
                Mode::Pilih | Mode::Bersih => self.pindai_media(),
                _ => self.mulai(),
            }
            return;
        }
        let Some(siap) = d.siap else { return };
        if !d.tambah.is_empty() {
            let j = d.tambah.remove(0);
            self.aksi.push(Aksi::TambahFolder(j));
            return;
        }
        // PF_DEMO_FOLDER2: setelah pindaian pertama selesai, pindai folder ini (uji susunan saat ganti folder)
        if let Some(f2) = std::env::var("PF_DEMO_FOLDER2").ok().filter(|_| !d.pindai_kedua) {
            d.pindai_kedua = true;
            d.siap = None;
            self.folder = f2;
            self.mulai();
            return;
        }
        // PF_DEMO_PROSES=1: proses tiruan 412 foto (tanpa menyentuh file) untuk memotret layar proses
        if std::env::var_os("PF_DEMO_PROSES").is_some() && !d.proses_dimulai {
            d.proses_dimulai = true;
            self.mulai_proses("pindah", 412, |lapor| {
                let mut n = 0;
                for i in 0..412 {
                    if !lapor(i, Path::new(&format!("IMG_{:04}.jpg", 2000 + i)), "Keluarga Besar / Keluarga Kandung / Edwar") {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(25));
                    n += 1;
                }
                Ok((n, 0))
            });
            return;
        }
        if std::env::var_os("PF_DEMO_BATAL").is_some() && siap.elapsed().as_secs_f32() > 3.0 && let Some(p) = &self.proses {
            p.batal.store(true, Ordering::Relaxed);
        }
        // PF_DEMO_TUNGGU: detik sebelum foto layar (bawaan 4)
        if siap.elapsed().as_secs_f32() < std::env::var("PF_DEMO_TUNGGU").ok().and_then(|v| v.parse().ok()).unwrap_or(4.0) {
            self.ctx.request_repaint_after(std::time::Duration::from_millis(200));
            return;
        }
        if std::env::var_os("PF_DEMO_FILM").is_some() {
            let Some(dasar) = d.shot.clone() else { return };
            let (mulai, k) = d.film.get_or_insert((std::time::Instant::now(), 0));
            let umur = mulai.elapsed().as_secs_f32();
            if *k == 0 {
                self.tab2 = !self.tab2;
                self.toast = Some(("✓  22 foto disalin".into(), waktu(&self.ctx)));
                if let Some(j) = self.pilih.clone() {
                    self.aksi.push(Aksi::TambahFolder(Some(j.clone())));
                }
                self.kilat.insert(self.tampil.first().copied().unwrap_or(0), waktu(&self.ctx));
            }
            let akhir = umur > 0.6;
            let file = dasar.with_file_name(format!("{}-{:02}.png", dasar.file_stem().unwrap_or_default().to_string_lossy(), k));
            *k += 1;
            if akhir {
                d.shot = None;
            }
            let ctx = self.ctx.clone();
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
                let rgba: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                let _ = image::save_buffer(&file, &rgba, img.width() as u32, img.height() as u32, image::ColorType::Rgba8);
                if akhir {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ctx.request_repaint();
            })));
            self.ctx.request_repaint();
            return;
        }
        let Some(file) = d.shot.take() else { return };
        let ctx = self.ctx.clone();
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |img| {
            let rgba: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
            let _ = image::save_buffer(&file, &rgba, img.width() as u32, img.height() as u32, image::ColorType::Rgba8);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        })));
    }

    fn demo_setelah_pindai(&mut self) {
        let Some(d) = &mut self.demo else { return };
        let nama = std::mem::take(&mut d.nama);
        let lihat = d.lihat;
        d.siap = Some(std::time::Instant::now());
        for (k, n) in nama.iter().enumerate() {
            if let Some(&i) = self.tampil.get(k)
                && !n.is_empty()
            {
                self.beri_nama(i, n);
            }
        }
        if lihat && let Some(&i) = self.tampil.first() {
            self.buka_lihat(i);
        }
    }

    fn kirim(&self) -> impl Fn(Kabar) + Send + Sync + Clone + 'static {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        move |k| {
            let _ = tx.send(k);
            ctx.request_repaint();
        }
    }

    fn simpan_orang(&self) {
        self.lapor_simpan(self.orang.simpan());
    }

    fn simpan_susunan(&self) {
        self.lapor_simpan(self.orang.simpan_susunan());
    }

    fn lapor_simpan(&self, r: std::io::Result<()>) {
        if let Err(e) = r {
            self.ctx.request_repaint();
            kabari("Gagal menyimpan", &format!("Data tidak bisa disimpan: {e}"), MessageLevel::Error);
        }
    }

    // ---------------- pesan dari thread lain ----------------

    fn terima(&mut self) {
        while let Ok(k) = self.rx.try_recv() {
            match k {
                Kabar::ProsesSelesai(h) => self.proses_selesai(h),
                Kabar::Media(f, m) => self.media_siap(f, m),
                Kabar::TanggalJalan(f, n, total) => self.tanggal_jalan(&f, n, total),
                Kabar::Tanggal(f, t) => self.tanggal_siap(&f, t),
                Kabar::Sidik(f, isi, n, total) => self.sidik_masuk(&f, isi, n, total),
                Kabar::Orang(f, isi, n, total) => self.orang_masuk(&f, isi, n, total),
                Kabar::Dup(f, n, total, g) => self.dup_masuk(&f, n, total, g),
                Kabar::OrangPesan(s) => {
                    self.pl.orang_pesan = s.clone();
                    self.status = s;
                }
                Kabar::P(Pesan::Progres(i, total, nama)) => {
                    self.progres = i as f32 / total.max(1) as f32;
                    self.status = format!("Memindai {i}/{total}: {nama}");
                }
                Kabar::P(Pesan::Unduh(s, total)) => {
                    self.progres = if total > 0 { s as f32 / total as f32 } else { 0.0 };
                    self.status = format!(
                        "Mengunduh model wajah (hanya sekali): {:.0}{}",
                        s as f64 / 1e6,
                        if total > 0 { format!(" dari {:.0} MB", total as f64 / 1e6) } else { " MB".into() }
                    );
                }
                Kabar::P(Pesan::Info(s)) => self.info = s,
                Kabar::P(Pesan::Selesai(h)) => {
                    self.sibuk = false;
                    self.tampil_hasil(*h);
                    self.demo_setelah_pindai();
                }
                Kabar::P(Pesan::Gagal(e)) => {
                    self.sibuk = false;
                    self.status = "Gagal.".into();
                    kabari("Gagal", &e, MessageLevel::Error);
                }
                Kabar::Wajah(angkatan, i, img) => {
                    if angkatan == self.angkatan {
                        let tex = self.ctx.load_texture(format!("profil-{i}"), img, TextureOptions::LINEAR);
                        self.foto_profil.insert(i, tex);
                        self.foto_muncul.insert(i, waktu(&self.ctx));
                    }
                }
                Kabar::Potongan(angkatan, pot) => {
                    if let Some(l) = self.lihat.as_mut().filter(|l| l.angkatan == angkatan) {
                        for (img, p) in pot {
                            let tex = self.ctx.load_texture("potongan", img, TextureOptions::LINEAR);
                            l.pot.push((tex, p));
                        }
                        l.memuat = false;
                        if l.pratinjau.is_none()
                            && let Some((_, p)) = l.pot.first()
                        {
                            let p = p.clone();
                            self.muat_pratinjau(p);
                        }
                    }
                }
                Kabar::PratinjauPenuh(p, img) => {
                    if let Some((x, tex)) = self.pl.penuh.as_mut()
                        && *x == p
                    {
                        *tex = img.map(|i| self.ctx.load_texture("pratinjau-penuh", i, TextureOptions::LINEAR));
                    }
                }
                Kabar::Pratinjau(p, img) => {
                    self.pratinjau_media_siap(&p, &img);
                    if let Some(l) = self.lihat.as_mut()
                        && l.pratinjau.as_ref().is_some_and(|(x, _)| *x == p)
                    {
                        let tex = img.map(|i| self.ctx.load_texture("pratinjau", i, TextureOptions::LINEAR));
                        l.pratinjau = Some((p, tex));
                    }
                }
                Kabar::Thumb(p, img) => {
                    // gambar kecil seukuran lama (ukuran foto baru diganti): buang dan minta ulang
                    if let Some(i) = &img
                        && i.resolution()[0] != self.sisi_thumb()
                        && matches!(self.mode, Mode::Pilih | Mode::Bersih)
                    {
                        self.thumb_minta.remove(&p);
                        continue;
                    }
                    let tex = img.map(|i| self.ctx.load_texture("thumb", i, TextureOptions::LINEAR));
                    self.thumb_muncul.insert(p.clone(), waktu(&self.ctx));
                    self.thumb.insert(p, tex);
                }
                Kabar::Update(info) => {
                    self.update = Some(Update {
                        info,
                        status: "Nama dan data pindaianmu tetap aman setelah diperbarui.".into(),
                        progres: None,
                        sibuk: false,
                        gagal: false,
                    })
                }
                Kabar::UnduhUpdate(s, total) => {
                    if let Some(u) = &mut self.update {
                        u.progres = Some(s as f32 / total.max(1) as f32);
                        u.status = format!("Mengunduh {:.0} dari {:.0} MB...", s as f64 / 1e6, total as f64 / 1e6);
                    }
                }
                Kabar::UpdateSiap(r) => {
                    if let Some(u) = &mut self.update {
                        match r {
                            Ok(file) => {
                                u.status = "Memasang pembaruan. Aplikasi akan terbuka lagi sendiri.".into();
                                // installer berjalan tanpa wizard, lalu membuka aplikasi lagi (lihat installer.iss)
                                let _ = std::process::Command::new(file).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn();
                                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            Err(_) => {
                                u.sibuk = false;
                                u.gagal = true;
                                u.progres = None;
                                u.status = "Gagal mengunduh. Cek internet lalu coba lagi.".into();
                            }
                        }
                    }
                }
            }
        }
    }

    // ---------------- pilih folder & pindai ----------------

    fn pilih_folder(&mut self) {
        let mut d = rfd::FileDialog::new();
        if !self.folder.is_empty() {
            d = d.set_directory(&self.folder);
        }
        if let Some(p) = d.pick_folder() {
            self.folder = p.to_string_lossy().into();
            let f = self.folder.clone();
            self.sinkron_tujuan(&f);
        }
    }

    /// Tujuan ikut folder yang dipindai, kecuali kamu sudah memilih tujuan lain sendiri.
    fn sinkron_tujuan(&mut self, folder: &str) {
        if self.base.trim().is_empty() || self.base == self.tujuan_otomatis {
            self.base = folder.into();
            self.tujuan_otomatis = folder.into();
        }
    }

    fn pilih_base(&mut self) {
        let mut d = rfd::FileDialog::new();
        if !self.base.is_empty() {
            d = d.set_directory(&self.base);
        }
        if let Some(p) = d.pick_folder() {
            self.base = p.to_string_lossy().into();
        }
    }

    fn buka_tujuan(&self) {
        let d = self.base.trim();
        if !d.is_empty() && Path::new(d).is_dir() {
            let _ = std::process::Command::new("explorer").arg(d).spawn();
        } else {
            kabari("Folder tujuan", "Pilih folder tujuan dulu.", MessageLevel::Info);
        }
    }

    fn mulai(&mut self) {
        if self.sibuk {
            return;
        }
        if self.folder.trim().is_empty() {
            self.pilih_folder();
            if self.folder.trim().is_empty() {
                return;
            }
        }
        let folder = PathBuf::from(self.folder.trim());
        if !folder.is_dir() {
            kabari("Folder tidak ada", &folder.to_string_lossy(), MessageLevel::Error);
            return;
        }
        // pindai folder foto yang berbeda dari sebelumnya = mulai dari susunan folder kosong.
        // Pindai ulang folder yang sama (misalnya setelah Salin) tetap memakai susunan yang ada.
        let kunci = self.folder.trim().trim_end_matches(['\\', '/']).to_lowercase();
        if self.folder_pindai.as_ref().is_some_and(|f| *f != kunci) && !self.orang.susunan.is_empty() {
            self.orang.susunan.clear();
            self.pilih_simpul(None);
            self.simpan_susunan();
        }
        self.folder_pindai = Some(kunci);
        let f = self.folder.clone();
        self.sinkron_tujuan(&f);
        self.status = "Memuat model pengenal wajah...".into();
        self.progres = 0.0;
        self.sibuk = true;
        let k = self.kirim();
        let mesin = self.mesin.clone();
        std::thread::spawn(move || {
            let hasil = (|| -> Result<Hasil, String> {
                let mut m = mesin.lock().map_err(|e| e.to_string())?;
                if m.is_none() {
                    if !model_ada() {
                        unduh_model(&|s, total| k(Kabar::P(Pesan::Unduh(s, total)))).map_err(|e| {
                            format!(
                                "Model wajah belum bisa diunduh. Pastikan laptop tersambung ke internet, lalu klik Mulai pindai lagi.\n\nDetail: {e}"
                            )
                        })?;
                    }
                    k(Kabar::P(Pesan::Info("Memuat model wajah...".into())));
                    let baru = Mesin::muat(&folder_model())?;
                    k(Kabar::P(Pesan::Info(format!("Pengenal wajah memakai: {}", baru.nama_mesin()))));
                    *m = Some(baru);
                }
                let mut cache = muat_cache();
                let kp = k.clone();
                pindai(&folder, m.as_mut().unwrap(), &move |p| kp(Kabar::P(p)), &mut cache)
            })();
            k(Kabar::P(match hasil {
                Ok(h) => Pesan::Selesai(Box::new(h)),
                Err(e) => Pesan::Gagal(e),
            }));
        });
    }

    fn tampil_hasil(&mut self, h: Hasil) {
        self.angkatan += 1;
        let mut tampil: Vec<usize> = (0..h.kelompok.len()).filter(|&i| h.kelompok[i].n >= MIN_WAJAH_KELOMPOK).collect();
        tampil.sort_by_key(|&i| std::cmp::Reverse(h.kelompok[i].n));
        // isi nama otomatis untuk wajah yang sudah pernah diberi nama
        self.nama = vec![String::new(); h.kelompok.len()];
        self.otomatis.clear();
        for &i in &tampil {
            if let Some(n) = kenali(&h.kelompok[i].cent, &self.orang.wajah) {
                self.nama[i] = n;
                self.otomatis.insert(i);
            }
        }
        self.isian = self.nama.clone();
        self.foto_profil.clear();
        self.lihat = None;
        // foto profil tiap kartu dibuat di thread lain, tampilan tidak menunggu
        let tugas: Vec<(usize, PathBuf, [f32; 4])> =
            tampil.iter().filter_map(|&i| h.kelompok[i].wajah.first().map(|(p, b)| (i, p.clone(), *b))).collect();
        let (k, angkatan) = (self.kirim(), self.angkatan);
        std::thread::spawn(move || {
            use rayon::prelude::*;
            tugas.par_iter().for_each(|(i, p, b)| {
                if let Some(g) = baca(p) {
                    k(Kabar::Wajah(angkatan, *i, gambar_ke(&potong(&g, b, 144))));
                }
            });
        });
        self.progres = 0.0;
        self.status = format!(
            "Selesai. Beri nama tiap kartu, lalu buat foldernya di tab 2. Susun folder.{}",
            if self.otomatis.is_empty() { String::new() } else { format!(" {} orang dikenali otomatis.", self.otomatis.len()) }
        );
        self.info = format!(
            "Kelompok kecil (< {MIN_WAJAH_KELOMPOK} wajah) disembunyikan: {}  ·  Tanpa wajah: {}  ·  Wajah tidak jelas: {} (dibiarkan)",
            h.kelompok.len() - tampil.len(),
            h.tanpa_wajah,
            h.tidak_jelas
        );
        self.jumlah_tampil = tampil.len().min(PER_HALAMAN);
        self.tampil = tampil;
        self.hasil = Some(h);
        self.kotor = true;
    }

    // ---------------- nama ----------------

    fn beri_nama(&mut self, i: usize, nilai: &str) {
        let nilai = nilai.split_whitespace().collect::<Vec<_>>().join(" ");
        if nilai == self.nama[i] {
            self.isian[i] = nilai;
            return;
        }
        if nilai.chars().any(|c| KARAKTER_TERLARANG.contains(c)) {
            kabari("Nama tidak bisa dipakai", "Nama tidak boleh berisi \\ / : * ? \" < > |", MessageLevel::Warning);
            self.isian[i] = self.nama[i].clone();
            return;
        }
        self.nama[i] = nilai.clone();
        self.isian[i] = nilai.clone();
        self.otomatis.remove(&i);
        if !nilai.is_empty() {
            self.kilat.insert(i, waktu(&self.ctx));
        }
        if let Some(l) = self.lihat.as_mut().filter(|l| l.i == i) {
            l.isian = nilai.clone();
        }
        if !nilai.is_empty() && !self.orang.nama.contains(&nilai) {
            self.orang.nama.push(nilai);
            self.simpan_orang();
        }
        self.kotor = true;
    }

    fn ganti_nama_orang(&mut self, lama: &str, baru: &str) -> bool {
        let baru = baru.split_whitespace().collect::<Vec<_>>().join(" ");
        if baru.is_empty() || baru == lama || baru.chars().any(|c| KARAKTER_TERLARANG.contains(c)) {
            return baru == lama;
        }
        if self.orang.nama.contains(&baru) {
            kabari("Nama sudah ada", &format!("\"{baru}\" sudah ada di daftar."), MessageLevel::Info);
            return false;
        }
        if let Some(x) = self.orang.nama.iter_mut().find(|x| *x == lama) {
            *x = baru.clone();
        }
        if let Some(w) = self.orang.wajah.remove(lama) {
            self.orang.wajah.insert(baru.clone(), w);
        }
        crate::logika::susunan_ganti_nama(&mut self.orang.susunan, lama, Some(&baru));
        self.simpan_orang();
        for (n, isi) in self.nama.iter_mut().zip(self.isian.iter_mut()) {
            if n == lama {
                *n = baru.clone();
                *isi = baru.clone();
            }
        }
        self.kotor = true;
        true
    }

    fn hapus_nama_orang(&mut self, n: &str) {
        if !tanya(
            "Hapus nama",
            &format!("Hapus \"{n}\" dari daftar? Wajah yang diingat untuk nama ini juga dilupakan. Folder dan foto yang sudah ada tidak dihapus."),
        ) {
            return;
        }
        self.orang.nama.retain(|x| x != n);
        self.orang.wajah.remove(n);
        crate::logika::susunan_ganti_nama(&mut self.orang.susunan, n, None);
        self.simpan_orang();
        for (x, isi) in self.nama.iter_mut().zip(self.isian.iter_mut()) {
            if x == n {
                x.clear();
                isi.clear();
            }
        }
        self.kotor = true;
    }

    // ---------------- hitungan turunan ----------------

    fn hitung_turunan(&mut self) {
        let peta = peta_susunan(&self.orang.susunan);
        let mut t = Turunan::default();
        if let Some(h) = &self.hasil {
            t.ada_hasil = self.nama.iter().any(|n| !n.is_empty());
            for (p, ids) in &h.foto_kelompok {
                let nama: BTreeSet<String> = ids.iter().map(|&i| &self.nama[i]).filter(|n| !n.is_empty()).cloned().collect();
                for n in &nama {
                    *t.foto_per_nama.entry(n.clone()).or_default() += 1;
                    t.lama += peta.get(n).map_or(0, Vec::len);
                }
                let fs = folder_untuk(&nama, &peta);
                for f in &fs {
                    *t.hitung.entry(f.clone()).or_default() += 1;
                }
                if !fs.is_empty() {
                    t.rencana.push((p.clone(), fs));
                }
            }
        }
        let semua: Vec<String> = if t.ada_hasil {
            let mut lihat = HashSet::new();
            self.nama.iter().filter(|n| !n.is_empty() && lihat.insert(n.as_str())).cloned().collect()
        } else {
            self.orang.nama.clone()
        };
        t.lepas = semua.into_iter().filter(|n| !peta.contains_key(n)).collect();
        if let Some(j) = self.pilih.as_ref().filter(|j| simpul(&self.orang.susunan, j).is_some()) {
            let jalur = jalur_simpul(&self.orang.susunan, j);
            let foto: Vec<&PathBuf> = t.rencana.iter().filter(|(_, fs)| fs.contains(&jalur)).map(|(p, _)| p).collect();
            t.foto_dipilih = foto.len();
            t.contoh = foto.into_iter().take(8).cloned().collect();
        }
        self.tur = t;
    }

    // ---------------- folder ----------------

    fn daftar_mut(&mut self, induk: Option<&[usize]>) -> Option<&mut Vec<Folder>> {
        match induk {
            None => Some(&mut self.orang.susunan),
            Some(j) => simpul_mut(&mut self.orang.susunan, j).map(|f| &mut f.anak),
        }
    }

    fn pilih_simpul(&mut self, j: Option<Vec<usize>>) {
        self.nama_folder = j.as_ref().and_then(|j| simpul(&self.orang.susunan, j)).map(|f| f.nama.clone()).unwrap_or_default();
        self.pilih = j;
        self.kotor = true;
    }

    fn jalankan_aksi(&mut self) {
        for a in std::mem::take(&mut self.aksi) {
            match a {
                Aksi::Pilih(j) => self.pilih_simpul(Some(j)),
                Aksi::TambahFolder(induk) => {
                    let Some(daftar) = self.daftar_mut(induk.as_deref()) else { continue };
                    let ada: HashSet<String> = daftar.iter().map(|x| x.nama.clone()).collect();
                    let (mut nama, mut n) = ("Folder baru".to_string(), 2);
                    while ada.contains(&nama) {
                        nama = format!("Folder baru {n}");
                        n += 1;
                    }
                    daftar.push(Folder { nama, isi: vec![], anak: vec![] });
                    let mut j = induk.unwrap_or_default();
                    j.push(daftar.len() - 1);
                    self.folder_baru = Some((j.clone(), waktu(&self.ctx)));
                    self.simpan_susunan();
                    self.pilih_simpul(Some(j));
                    self.fokus_nama_folder = true;
                }
                Aksi::HapusFolder(j) => {
                    let Some(f) = simpul(&self.orang.susunan, &j) else { continue };
                    if !tanya(
                        "Hapus folder",
                        &format!(
                            "Hapus \"{}\" beserta folder di dalamnya dari susunan?\nFoto dan folder yang sudah ada di komputer tidak ikut terhapus.",
                            f.nama
                        ),
                    ) {
                        continue;
                    }
                    let (induk, i) = (j[..j.len() - 1].to_vec(), j[j.len() - 1]);
                    if let Some(d) = self.daftar_mut((!induk.is_empty()).then_some(&induk[..])) {
                        d.remove(i);
                    }
                    self.simpan_susunan();
                    let baru = if !induk.is_empty() {
                        Some(induk)
                    } else {
                        (!self.orang.susunan.is_empty()).then(|| vec![0])
                    };
                    self.pilih_simpul(baru);
                }
                Aksi::PerOrang(j) => {
                    if let Some(f) = simpul_mut(&mut self.orang.susunan, &j) {
                        pecah_per_orang(f);
                        self.simpan_susunan();
                        self.kotor = true;
                    }
                }
                Aksi::GantiNamaFolder(j, teks) => {
                    let Some(lama) = simpul(&self.orang.susunan, &j).map(|f| f.nama.clone()) else { continue };
                    let aktif = self.pilih.as_ref() == Some(&j);
                    match rapikan_nama_folder(&teks) {
                        Some(n) if n == lama => {
                            if aktif {
                                self.nama_folder = n;
                            }
                        }
                        Some(n) => {
                            if let Some(f) = simpul_mut(&mut self.orang.susunan, &j) {
                                f.nama = n.clone();
                            }
                            if aktif {
                                self.nama_folder = n;
                            }
                            self.simpan_susunan();
                            self.kotor = true;
                        }
                        None => {
                            if aktif {
                                self.nama_folder = lama;
                            }
                            kabari(
                                "Nama folder tidak bisa dipakai",
                                "Nama folder tidak boleh kosong atau berisi \\ / : * ? \" < > |",
                                MessageLevel::Warning,
                            );
                        }
                    }
                }
                Aksi::Centang(j, n, on) => {
                    if let Some(f) = simpul_mut(&mut self.orang.susunan, &j) {
                        f.isi.retain(|x| *x != n);
                        if on {
                            f.isi.push(n);
                        }
                        self.simpan_susunan();
                        self.kotor = true;
                    }
                }
                Aksi::BeriNama(i, v) => self.beri_nama(i, &v),
                Aksi::Lihat(i) => self.buka_lihat(i),
            }
        }
    }

    // ---------------- salin / pindah ----------------

    fn rencana(&self) -> Vec<(PathBuf, Vec<PathBuf>)> {
        let base = PathBuf::from(self.base.trim());
        self.tur.rencana.iter().map(|(p, fs)| (p.clone(), fs.iter().map(|f| base.join(f)).collect())).collect()
    }

    /// Simpan wajah kelompok yang sudah diberi nama, supaya pindaian berikutnya mengenalinya.
    fn ingat_wajah(&mut self) {
        let Some(h) = &self.hasil else { return };
        for (i, n) in self.nama.iter().enumerate() {
            if n.is_empty() {
                continue;
            }
            let c = &h.kelompok[i].cent;
            let norma = c.iter().map(|v| v * v).sum::<f32>().sqrt() + 1e-9;
            let c: Vec<f32> = c.iter().map(|v| v / norma).collect();
            let lama = self.orang.wajah.entry(n.clone()).or_default();
            if lama.iter().any(|x| x.iter().zip(&c).map(|(a, b)| a * b).sum::<f32>() > 0.95) {
                continue; // wajah ini sudah diingat
            }
            lama.push(c);
            if lama.len() > MAKS_CONTOH {
                lama.drain(..lama.len() - MAKS_CONTOH);
            }
        }
        self.simpan_orang();
    }

    fn terapkan(&mut self, mode: &str) {
        if self.hasil.is_none() {
            kabari("Belum ada hasil", "Pindai folder foto dulu.", MessageLevel::Info);
            return;
        }
        if self.base.trim().is_empty() {
            kabari("Pilih folder tujuan", "Pilih dulu folder tujuan.", MessageLevel::Info);
            return;
        }
        let plan = self.rencana();
        if plan.is_empty() {
            kabari(
                "Belum ada yang disalin",
                "Foto hanya disalin ke folder yang kamu buat sendiri.\n\nBuka tab 2. Susun folder, buat folder, lalu centang siapa saja yang masuk.",
                MessageLevel::Info,
            );
            return;
        }
        let salinan: usize = plan.iter().map(|(_, f)| f.len()).sum();
        let aksi = if mode == "pindah" { "memindahkan" } else { "menyalin" };
        let tambahan = if salinan > plan.len() {
            format!(" (total {salinan} file karena sebagian foto masuk ke beberapa folder)")
        } else {
            String::new()
        };
        if !tanya("Konfirmasi", &format!("Akan {aksi} {} foto{tambahan}. Bisa dikembalikan lewat 'Kembalikan'. Lanjut?", plan.len())) {
            return;
        }
        self.ingat_wajah();
        let mode: &'static str = if mode == "pindah" { "pindah" } else { "salin" };
        let base = PathBuf::from(self.base.trim());
        self.mulai_proses(mode, plan.len(), move |lapor| {
            jalankan_dengan(&plan, mode, &file_riwayat(), &mut |i, foto, folder| {
                let tujuan = folder.strip_prefix(&base).unwrap_or(folder);
                lapor(i, foto, &tujuan.to_string_lossy().replace('\\', " / "))
            })
        });
    }

    /// Jalankan pekerjaan berat di thread lain supaya jendela tetap hidup, sambil menampilkan layar proses.
    fn mulai_proses<F>(&mut self, mode: &'static str, total: usize, kerja: F)
    where
        F: FnOnce(&mut dyn FnMut(usize, &Path, &str) -> bool) -> std::io::Result<(usize, usize)> + Send + 'static,
    {
        let info = Arc::new(Mutex::new((0, String::new(), String::new())));
        let batal = Arc::new(AtomicBool::new(false));
        let (i2, b2, kirim) = (info.clone(), batal.clone(), self.kirim());
        std::thread::spawn(move || {
            let hasil = kerja(&mut |i, file, tujuan| {
                let nama = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                *i2.lock().unwrap() = (i, nama, tujuan.to_owned());
                !b2.load(Ordering::Relaxed)
            });
            kirim(Kabar::ProsesSelesai(hasil.map_err(|e| e.to_string())));
        });
        self.proses = Some(Proses { mode, total, mulai: waktu(&self.ctx), info, batal, selesai: None });
    }

    fn proses_selesai(&mut self, hasil: Result<(usize, usize), String>) {
        self.proses_selesai_isi(hasil);
        self.segarkan_pilih();
    }

    fn proses_selesai_isi(&mut self, hasil: Result<(usize, usize), String>) {
        let Some(p) = self.proses.as_mut() else { return };
        p.selesai = Some(waktu(&self.ctx));
        let (mode, batal) = (p.mode, p.batal.load(Ordering::Relaxed));
        let sekarang = waktu(&self.ctx);
        let kata = match mode {
            "pindah" => "dipindahkan",
            "kembalikan" => "dikembalikan",
            "hapus" => "dipindah ke Recycle Bin",
            _ => "disalin",
        };
        let satuan = if mode == "kembalikan" { "file" } else { "foto" };
        match hasil {
            Ok((ok, _)) if mode == "hapus" => {
                let awal = if batal { "Dibatalkan  ·  " } else { "✓  " };
                self.status = format!("{ok} foto {kata}. Kalau ada yang keliru, pulihkan dari Recycle Bin.");
                self.toast = Some((format!("{awal}{ok} foto {kata}"), sekarang));
            }
            Ok((ok, _)) if batal => {
                self.status = format!("Dibatalkan. {ok} {satuan} sudah {kata}; bisa dikembalikan lewat Kembalikan.");
                self.toast = Some((format!("Dibatalkan  ·  {ok} {satuan} sudah {kata}"), sekarang));
            }
            Ok((ok, gagal)) if mode == "kembalikan" => {
                if gagal == 0 {
                    self.toast = Some((format!("↺  {ok} file dikembalikan"), sekarang));
                } else {
                    kabari("Kembalikan", &format!("Berhasil: {ok}\nGagal: {gagal}"), MessageLevel::Info);
                }
            }
            Ok((ok, lewat)) => {
                self.status = format!("Selesai: {ok} foto diproses, {lewat} dilewati (sudah ada). Pindai ulang untuk memperbarui daftar.");
                let lewat = if lewat > 0 { format!("  ·  {lewat} dilewati karena sudah ada") } else { String::new() };
                self.toast = Some((format!("✓  {ok} foto {kata}{lewat}"), sekarang));
            }
            Err(e) if mode == "kembalikan" => kabari("Kembalikan", &format!("Gagal: {e}"), MessageLevel::Error),
            Err(e) => kabari("Gagal", &format!("Sebagian foto gagal diproses: {e}\nYang sudah selesai bisa dikembalikan."), MessageLevel::Error),
        }
    }

    /// Layar penuh selama proses: lingkaran berputar, kemajuan, file yang sedang diproses, sisa waktu, tombol Batal.
    fn layar_proses(&mut self, ctx: &egui::Context) {
        let Some(p) = &self.proses else { return };
        let sekarang = waktu(ctx);
        let pudar = match p.selesai {
            Some(m) => {
                let k = kemajuan(ctx, m, 0.25);
                if k >= 1.0 {
                    self.proses = None;
                    return;
                }
                1.0 - k
            }
            None => halus(kemajuan(ctx, p.mulai, 0.2)),
        };
        ctx.request_repaint();
        let (selesai, nama, tujuan) = p.info.lock().unwrap().clone();
        let selesai = if p.selesai.is_some() { p.total } else { selesai };
        let umur = (sekarang - p.mulai) as f32;
        let judul = match p.mode {
            "pindah" => "Memindahkan foto…",
            "kembalikan" => "Mengembalikan file…",
            "hapus" => "Memindahkan ke Recycle Bin…",
            _ => "Menyalin foto…",
        };
        let satuan = if p.mode == "kembalikan" { "file" } else { "foto" };
        let dibatalkan = p.batal.load(Ordering::Relaxed);
        let mut klik_batal = false;

        // lapisan gelap penuh yang menahan semua klik ke aplikasi di belakangnya
        egui::Area::new(Id::unique("proses-latar"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(0.0, 0.0))
            .fade_in(false)
            .show(ctx, |ui| {
                let layar = ctx.content_rect();
                ui.allocate_rect(layar, Sense::click_and_drag());
                ui.painter().rect_filled(layar, 0, Color32::from_black_alpha((120.0 * pudar) as u8));
            });
        egui::Area::new(Id::unique("proses-kartu"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, (1.0 - pudar) * 12.0))
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_opacity(pudar);
                Frame::new()
                    .fill(KARTU)
                    .corner_radius(24)
                    .inner_margin(Margin::symmetric(36, 30))
                    .shadow(egui::Shadow { offset: [0, 12], blur: 40, spread: 0, color: Color32::from_black_alpha(60) })
                    .show(ui, |ui| {
                        ui.set_width(440.0);
                        ui.vertical_centered(|ui| {
                            // lingkaran berputar: busur ungu yang memanjang-memendek di atas cincin muda
                            let (r, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                            let pt = ui.painter();
                            pt.circle_stroke(r.center(), 26.0, Stroke::new(5.0, UNGU_MUDA));
                            let putar = umur as f64 * 5.0;
                            let panjang = 1.2 + 0.9 * (umur as f64 * 2.4).sin();
                            let titik: Vec<_> = (0..=32)
                                .map(|k| {
                                    let a = putar + panjang * k as f64 / 32.0;
                                    r.center() + vec2(a.cos() as f32, a.sin() as f32) * 26.0
                                })
                                .collect();
                            pt.add(egui::Shape::line(titik, Stroke::new(5.0, UNGU)));
                            ui.add_space(14.0);
                            ui.label(t(if dibatalkan { "Membatalkan…" } else { judul }, 20.0, true, TEKS));
                            ui.add_space(6.0);
                            let persen = selesai as f32 / p.total.max(1) as f32;
                            ui.label(t(format!("{} dari {} {satuan}  ·  {:.0}%", ribuan(selesai), ribuan(p.total), persen * 100.0), 13.0, false, REDUP));
                            ui.add_space(14.0);
                            let bar = ctx.animate_value_with_time(Id::unique("proses-bar"), persen, 0.25);
                            ui.add(egui::ProgressBar::new(bar).desired_height(10.0).fill(UNGU).corner_radius(5));
                            ui.add_space(14.0);
                            let lebar = ui.available_width();
                            let baris = if nama.is_empty() { " ".to_owned() } else if tujuan.is_empty() { nama } else { format!("{nama}  →  {tujuan}") };
                            let (r, _) = ui.allocate_exact_size(vec2(lebar, 18.0), Sense::hover());
                            teks_pendek(ui.painter(), pos2(r.left(), r.center().y), &baris, huruf(12.0, false), TEKS, lebar);
                            ui.add_space(4.0);
                            // perkiraan sisa waktu dari kecepatan sejauh ini
                            let sisa = if selesai >= 3 && umur > 1.0 && selesai < p.total {
                                let detik = (p.total - selesai) as f32 * umur / selesai as f32;
                                if detik < 60.0 {
                                    format!("sekitar {} detik lagi", (detik.ceil() as u32).max(1))
                                } else {
                                    format!("sekitar {} menit lagi", (detik / 60.0).ceil() as u32)
                                }
                            } else {
                                "menghitung sisa waktu…".into()
                            };
                            ui.label(t(sisa, 12.0, false, REDUP));
                            ui.add_space(20.0);
                            ui.add_enabled_ui(!dibatalkan, |ui| {
                                klik_batal = tombol_hidup(ui, t("Batal", 14.0, true, UNGU), UNGU_MUDA, UNGU_GARIS, 14, vec2(140.0, 40.0), !dibatalkan).clicked();
                            });
                            ui.add_space(8.0);
                            let catatan = if dibatalkan {
                                "Menunggu foto yang sedang diproses selesai, supaya tidak ada file yang rusak."
                            } else {
                                "Kalau dibatalkan, yang sudah selesai bisa dikembalikan lewat Kembalikan."
                            };
                            ui.label(t(catatan, 11.0, false, REDUP));
                        });
                    });
            });
        if klik_batal {
            p.batal.store(true, Ordering::Relaxed);
        }
    }

    fn kembalikan(&mut self) {
        let r = muat_riwayat(&file_riwayat());
        let Some(b) = r.last() else {
            kabari("Tidak ada riwayat", "Belum ada salin atau pindah yang bisa dikembalikan.", MessageLevel::Info);
            return;
        };
        if !tanya("Kembalikan", &format!("Kembalikan batch terakhir ({}, {} file, mode: {})?", b.waktu, b.item.len(), b.mode)) {
            return;
        }
        let total = b.item.len();
        self.mulai_proses("kembalikan", total, move |lapor| {
            kembalikan_terakhir_dengan(&file_riwayat(), &mut |k, file, asal| {
                let folder = asal.parent().and_then(|p| p.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                lapor(k, file, &folder)
            })
        });
    }

    // ---------------- jendela Lihat wajah ----------------

    fn buka_lihat(&mut self, i: usize) {
        self.angkatan_lihat += 1;
        self.lihat = Some(Lihat { i, isian: self.nama[i].clone(), pot: vec![], pos: 0, memuat: false, angkatan: self.angkatan_lihat, pratinjau: None });
        self.lagi_wajah();
    }

    fn lagi_wajah(&mut self) {
        let k = self.kirim();
        let (Some(l), Some(h)) = (self.lihat.as_mut(), &self.hasil) else { return };
        let wajah = &h.kelompok[l.i].wajah;
        let bagian: Vec<(PathBuf, [f32; 4])> = wajah[l.pos..(l.pos + WAJAH_PER_HALAMAN).min(wajah.len())].to_vec();
        l.pos += bagian.len();
        l.memuat = true;
        let angkatan = l.angkatan;
        std::thread::spawn(move || {
            use rayon::prelude::*;
            // satu foto bisa berisi beberapa wajah dari kelompok yang sama: dibaca sekali per foto
            let mut per_foto: Vec<(PathBuf, Vec<[f32; 4]>)> = vec![];
            for (p, b) in bagian {
                match per_foto.last_mut() {
                    Some((x, v)) if *x == p => v.push(b),
                    _ => per_foto.push((p, vec![b])),
                }
            }
            let pot: Vec<(ColorImage, PathBuf)> = per_foto
                .par_iter()
                .flat_map_iter(|(p, bs)| {
                    let g = baca(p);
                    bs.iter().filter_map(move |b| g.as_ref().map(|g| (gambar_ke(&potong(g, b, 96)), p.clone()))).collect::<Vec<_>>()
                })
                .collect();
            k(Kabar::Potongan(angkatan, pot));
        });
    }

    fn muat_pratinjau(&mut self, p: PathBuf) {
        let Some(l) = self.lihat.as_mut() else { return };
        l.pratinjau = Some((p.clone(), None));
        let k = self.kirim();
        std::thread::spawn(move || {
            let img = baca(&p).map(|g| {
                let s = (1240.0 / g.w as f32).min(1120.0 / g.h as f32).min(1.0);
                let (w, h) = (((g.w as f32 * s) as usize).max(1), ((g.h as f32 * s) as usize).max(1));
                gambar_ke(&if s < 1.0 { ubah_ukuran(&g, w, h) } else { g })
            });
            k(Kabar::Pratinjau(p, img));
        });
    }

    fn minta_thumb(&mut self) {
        self.minta_thumb_untuk(self.tur.contoh.clone());
    }

    /// Muat gambar kecil yang belum ada, di belakang layar. `perlu` = yang sedang tampak di layar.
    fn minta_thumb_untuk(&mut self, perlu: Vec<PathBuf>) {
        // ponytail: batas kasar 1500 gambar kecil; yang tidak tampak dibuang dan dimuat ulang saat digulir lagi
        if self.thumb.len() > 1500 && !perlu.is_empty() {
            let tetap: HashSet<&PathBuf> = perlu.iter().chain(self.tur.contoh.iter()).collect();
            // yang dibuang boleh diminta lagi; yang masih dalam perjalanan tetap tercatat supaya tidak dibaca dua kali
            let (minta, muncul) = (&mut self.thumb_minta, &mut self.thumb_muncul);
            self.thumb.retain(|p, _| {
                let tetap = tetap.contains(p);
                if !tetap {
                    minta.remove(p);
                    muncul.remove(p);
                }
                tetap
            });
        }
        let belum: Vec<PathBuf> = perlu.into_iter().filter(|p| !self.thumb.contains_key(p) && !self.thumb_minta.contains(p)).collect();
        if belum.is_empty() {
            return;
        }
        self.thumb_minta.extend(belum.iter().cloned());
        let k = self.kirim();
        let sisi = self.sisi_thumb();
        std::thread::spawn(move || {
            use rayon::prelude::*;
            belum.par_iter().for_each(|p| k(Kabar::Thumb(p.clone(), foto_kecil(p, sisi))));
        });
    }

    /// Resolusi gambar kecil: mode wajah tetap 144, daftar foto mengikuti Ukuran foto.
    fn sisi_thumb(&self) -> usize {
        if matches!(self.mode, Mode::Pilih | Mode::Bersih) { UKURAN_FOTO[self.ukuran_foto].1 } else { 144 }
    }

    pub(super) fn atur_ukuran_foto(&mut self, u: usize) {
        if u == self.ukuran_foto {
            return;
        }
        self.ukuran_foto = u;
        self.thumb.clear();
        self.thumb_minta.clear();
        self.thumb_muncul.clear();
        let _ = std::fs::write(crate::data::folder_data().join("ukuran_foto.txt"), u.to_string());
    }
}

// ---------------- gambar tampilan ----------------

impl eframe::App for App {
    /// PF_DEMO_KLIK="x,y": 2 detik setelah demo siap, klik kiri di titik itu (untuk uji tanpa mouse).
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some(d) = &mut self.demo else { return };
        let Some(siap) = d.siap else { return };
        let umur = siap.elapsed().as_secs_f32();
        // PF_DEMO_GULIR="x,y": gulir ke bawah di titik itu selama 1-3 detik; PF_DEMO_ESC: tekan Esc sekali di detik 2
        if let Some(pos) = std::env::var("PF_DEMO_GULIR").ok().and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some(pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
        }) && (1.0..3.0).contains(&umur)
        {
            raw.events.push(egui::Event::PointerMoved(pos));
            raw.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, -400.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Default::default(),
            });
            self.ctx.request_repaint();
        }
        if std::env::var_os("PF_DEMO_ESC").is_some() && umur >= 2.0 && d.ekstra == 0 {
            d.ekstra = 1;
            raw.events.push(egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
            self.ctx.request_repaint();
        }
        // PF_DEMO_SERET="x1,y1,x2,y2": tekan di A pada detik 2, geser ke B, lepas di detik 2,8
        if let Some(a) = std::env::var("PF_DEMO_SERET").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect::<Vec<_>>())
            && a.len() == 4
        {
            let (p1, p2) = (pos2(a[0], a[1]), pos2(a[2], a[3]));
            let tombol = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            if umur >= 2.0 && d.ekstra < 10 {
                if d.ekstra == 0 {
                    raw.events.push(egui::Event::PointerMoved(p1));
                    raw.events.push(tombol(p1, true));
                }
                d.ekstra += 1;
                let k = d.ekstra as f32 / 9.0;
                raw.events.push(egui::Event::PointerMoved(p1 + (p2 - p1) * k.min(1.0)));
                if d.ekstra == 10 {
                    raw.events.push(tombol(p2, false));
                }
                self.ctx.request_repaint_after(std::time::Duration::from_millis(60));
            }
            return;
        }
        if d.klik_tahap >= 2 || umur < 2.0 {
            return;
        }
        let Some(pos) = std::env::var("PF_DEMO_KLIK").ok().and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some(pos2(x.trim().parse().ok()?, y.trim().parse().ok()?))
        }) else {
            return;
        };
        let tekan = d.klik_tahap == 0;
        if tekan {
            raw.events.push(egui::Event::PointerMoved(pos));
        }
        raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: tekan, modifiers: Default::default() });
        d.klik_tahap += 1;
        self.ctx.request_repaint();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.terima();
        self.jalankan_demo();
        if self.kotor {
            self.hitung_turunan();
            self.kotor = false;
        }
        if self.tab2 && self.mode == Mode::Wajah {
            self.minta_thumb();
        }
        let ctx = ui.ctx().clone();

        match self.mode {
            Mode::Beranda => self.ui_beranda(ui),
            Mode::Pilih => self.ui_pilih(ui),
            Mode::Bersih => self.ui_bersih(ui),
            Mode::Wajah => {
                egui::Panel::bottom("bawah")
                    .frame(Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 24, top: 4, bottom: 14 }))
                    .show_separator_line(false)
                    .resizable(false)
                    .show(ui, |ui| self.bawah(ui));
                egui::Panel::left("kiri")
                    .frame(Frame::new().fill(BG).inner_margin(Margin { left: 24, right: 12, top: 14, bottom: 8 }))
                    .exact_size(436.0)
                    .show_separator_line(false)
                    .resizable(false)
                    .show(ui, |ui| self.kiri(ui));
                egui::CentralPanel::no_frame()
                    .frame(Frame::new().fill(BG).inner_margin(Margin { left: 12, right: 24, top: 24, bottom: 8 }))
                    .show(ui, |ui| self.kanan(ui));
            }
        }

        self.jendela_lihat(&ctx);
        self.jendela_kelola(&ctx);
        self.jendela_update(&ctx);
        // menutup jendela di tengah proses: tahan dulu, batalkan dengan aman (foto yang sedang diproses diselesaikan)
        if let Some(p) = &self.proses
            && p.selesai.is_none()
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            p.batal.store(true, Ordering::Relaxed);
        }
        self.layar_proses(&ctx);
        self.tampil_toast(&ctx);
        self.jalankan_aksi();
        if self.kotor {
            ctx.request_repaint();
        }
    }
}

impl App {
    /// Kotak kecil di bawah yang naik pelan, tampil beberapa detik, lalu memudar. Klik untuk menutup.
    fn tampil_toast(&mut self, ctx: &egui::Context) {
        let Some((teks, mulai)) = self.toast.clone() else { return };
        const LAMA: f32 = 4.0;
        let umur = (waktu(ctx) - mulai) as f32;
        if umur >= LAMA {
            self.toast = None;
            return;
        }
        ctx.request_repaint();
        let masuk = halus(umur / 0.25);
        let a = masuk.min(((LAMA - umur) / 0.35).min(1.0));
        let tutup = egui::Area::new(Id::unique("toast"))
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -78.0 + (1.0 - masuk) * 18.0))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                Frame::new()
                    .fill(TEKS)
                    .corner_radius(16)
                    .inner_margin(Margin::symmetric(20, 11))
                    .shadow(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(50) })
                    .show(ui, |ui| ui.label(t(teks, 13.0, true, Color32::WHITE)))
                    .response
                    .interact(Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            })
            .inner;
        if tutup {
            self.toast = None;
        }
    }

    fn bawah(&mut self, ui: &mut Ui) {
        let progres = ui.ctx().animate_value_with_time(Id::unique("progres"), self.progres, 0.25);
        ui.add(egui::ProgressBar::new(progres).desired_height(8.0).fill(UNGU).corner_radius(4));
        ui.add_space(2.0);
        ui.label(t(&self.status, 13.0, false, TEKS));
        ui.label(t(&self.info, 12.0, false, REDUP));
    }

    fn kiri(&mut self, ui: &mut Ui) {
        ui.set_width(400.0);
        self.tautan_beranda(ui);
        kartu(26).fill(UNGU_TUA).inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
            ui.set_width(360.0);
            ui.vertical_centered(|ui| {
                ui.label(t("Pengelompok Foto", 14.0, false, LILA));
                let n = self.hasil.as_ref().map_or(0, |h| h.jumlah_foto) as f32;
                let n = ui.ctx().animate_value_with_time(Id::unique("jumlah-foto"), n, 0.6).round() as usize;
                ui.label(t(format!("{} foto", ribuan(n)), 34.0, true, Color32::WHITE));
                let dinamai: HashSet<&String> = self.nama.iter().filter(|n| !n.is_empty()).collect();
                let sub = if self.tampil.is_empty() {
                    "Belum ada folder yang dipindai".to_string()
                } else {
                    format!("{} wajah berbeda  ·  {} orang diberi nama", self.tampil.len(), dinamai.len())
                };
                ui.label(t(sub, 13.0, false, LILA));
                if !self.folder.is_empty() {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(t(&self.folder, 12.0, false, Color32::WHITE)).wrap());
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 290.0) / 2.0);
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let bisa = !self.sibuk;
                    if tombol_hidup(ui, t("Pilih folder", 14.0, true, Color32::WHITE), warna(0x4B23B0), warna(0x5E33CC), 14, vec2(140.0, 40.0), bisa).clicked() {
                        self.pilih_folder();
                    }
                    let teks = if self.sibuk { "Memindai..." } else { "Mulai pindai" };
                    if tombol_hidup(ui, t(teks, 14.0, true, UNGU_TUA), Color32::WHITE, warna(0xEDE6FF), 14, vec2(140.0, 40.0), bisa).clicked() {
                        self.mulai();
                    }
                });
            });
        });
        ui.add_space(12.0);
        // aksi cepat
        kartu(22).inner_margin(Margin::symmetric(8, 12)).show(ui, |ui| {
            ui.set_width(384.0);
            ui.columns(4, |c| {
                for (k, (ikon, teks)) in [("⧉", "Salin"), ("➜", "Pindahkan"), ("↺", "Kembalikan"), ("▤", "Buka folder")].into_iter().enumerate() {
                    c[k].vertical_centered(|ui| {
                        if tombol_hidup(ui, t(ikon, 22.0, true, UNGU), UNGU_MUDA, UNGU_GARIS, 16, vec2(46.0, 46.0), true).clicked() {
                            match k {
                                0 => self.terapkan("salin"),
                                1 => self.terapkan("pindah"),
                                2 => self.kembalikan(),
                                _ => self.buka_tujuan(),
                            }
                        }
                        ui.label(t(teks, 12.0, false, TEKS));
                    });
                }
            });
        });
    }

    fn kanan(&mut self, ui: &mut Ui) {
        kartu(22).inner_margin(Margin { left: 24, right: 24, top: 20, bottom: 16 }).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.horizontal(|ui| {
                // latar ungu tab aktif meluncur ke tab yang diklik
                let (lebar, jarak) = (148.0, 2.0);
                let (rect, _) = ui.allocate_exact_size(vec2(lebar * 2.0 + jarak + 6.0, 38.0), Sense::hover());
                let isi = rect.shrink(3.0);
                let x = ui.ctx().animate_value_with_time(Id::unique("tab-geser"), if self.tab2 { 1.0 } else { 0.0 }, SEDANG);
                let x = x * x * (3.0 - 2.0 * x);
                let p = ui.painter();
                p.rect_filled(rect, 12, UNGU_MUDA);
                let kotak = |k: f32| Rect::from_min_size(pos2(isi.left() + k * (lebar + jarak), isi.top()), vec2(lebar, isi.height()));
                for k in 0..2 {
                    let r = kotak(k as f32);
                    let resp = ui.interact(r, Id::unique(("tab", k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    let h = ui.ctx().animate_bool_with_time(resp.id.with("sorot"), resp.hovered() && self.tab2 != (k == 1), CEPAT);
                    p.rect_filled(r, 10, UNGU_GARIS.gamma_multiply(h * 0.7));
                    if resp.clicked() {
                        self.tab2 = k == 1;
                    }
                }
                let pil = kotak(x);
                p.rect_filled(pil, 10, UNGU);
                // tulisan ungu di luar latar, putih di bagian yang tertutup latar
                let putih = p.with_clip_rect(pil.intersect(p.clip_rect()));
                for (k, teks) in ["1. Beri nama", "2. Susun folder"].into_iter().enumerate() {
                    let c = kotak(k as f32).center();
                    p.text(c, Align2::CENTER_CENTER, teks, huruf(14.0, true), UNGU);
                    putih.text(c, Align2::CENTER_CENTER, teks, huruf(14.0, true), Color32::WHITE);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !self.tampil.is_empty() {
                        let sudah = self.tampil.iter().filter(|&&i| !self.nama[i].is_empty()).count();
                        Frame::new().fill(UNGU_MUDA).corner_radius(12).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                            ui.label(t(format!("{sudah}/{} kartu diberi nama", self.tampil.len()), 13.0, true, UNGU));
                        });
                    }
                    if tombol_teks(ui, "Kelola daftar nama", 13.0, UNGU, UNGU_MUDA).clicked() {
                        self.kelola = Some(Kelola { baru: String::new(), ganti: None });
                    }
                });
            });
            ui.add_space(8.0);
            if self.tab2 { self.papan(ui) } else { self.daftar_kartu(ui) }
        });
    }

    // ---------------- tab 1: kartu wajah ----------------

    fn daftar_kartu(&mut self, ui: &mut Ui) {
        if self.tampil.is_empty() {
            ui.add_space(110.0);
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 48.0, UNGU_MUDA);
                ui.painter().text(r.center(), Align2::CENTER_CENTER, "☺", huruf(54.0, true), UNGU);
                ui.add_space(10.0);
                ui.label(t("Belum ada wajah", 18.0, true, TEKS));
                ui.label(t("Pilih folder foto lalu klik Mulai pindai.\nWajah yang mirip akan dikumpulkan jadi satu kartu.", 13.0, false, REDUP));
            });
            return;
        }
        ScrollArea::vertical().auto_shrink(false).id_salt("kartu").show(ui, |ui| {
            let jarak = 16.0;
            let lebar = ((ui.available_width() - jarak * 3.0) / 4.0).floor();
            let daftar: Vec<usize> = self.tampil[..self.jumlah_tampil].to_vec();
            for baris in daftar.chunks(4) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = jarak;
                    for &i in baris {
                        self.satu_kartu(ui, i, lebar);
                    }
                });
                ui.add_space(jarak - 6.0);
            }
            let sisa = self.tampil.len() - self.jumlah_tampil;
            if sisa > 0 {
                ui.vertical_centered(|ui| {
                    if tombol(ui, &format!("Tampilkan {} kartu lagi ({sisa} tersisa)", sisa.min(PER_HALAMAN)), false, 300.0).clicked() {
                        self.jumlah_tampil = (self.jumlah_tampil + PER_HALAMAN).min(self.tampil.len());
                    }
                });
                ui.add_space(12.0);
            }
        });
    }

    fn satu_kartu(&mut self, ui: &mut Ui, i: usize, lebar: f32) {
        let n = self.hasil.as_ref().map_or(0, |h| h.kelompok[i].n);
        let ctx = ui.ctx().clone();
        let mut siap = Frame::new().fill(PANEL).stroke(Stroke::new(1.0, warna(0xECE8F7))).corner_radius(20).inner_margin(Margin::symmetric(14, 14)).begin(ui);
        {
            let ui = &mut siap.content_ui;
            ui.set_width(lebar - 30.0);
            ui.vertical_centered(|ui| {
                let (r, resp) = ui.allocate_exact_size(vec2(72.0, 72.0), Sense::click());
                ui.painter().circle_filled(r.center(), 36.0, UNGU_MUDA);
                if let Some(tex) = self.foto_profil.get(&i) {
                    let a = self.foto_muncul.get(&i).map_or(1.0, |&m| halus(kemajuan(&ctx, m, 0.3)));
                    egui::Image::new(tex).corner_radius(36).tint(Color32::WHITE.gamma_multiply(a)).paint_at(ui, r);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.aksi.push(Aksi::Lihat(i));
                }
                ui.label(t(format!("{n} wajah"), 12.0, false, REDUP));
                if let Some(v) = kotak_nama(ui, Id::unique(("nama", i)), &mut self.isian[i], &self.orang.nama, lebar - 30.0) {
                    self.aksi.push(Aksi::BeriNama(i, v));
                }
                ui.label(t(if self.otomatis.contains(&i) { "dikenali otomatis" } else { " " }, 11.0, false, HIJAU));
                if tombol_teks(ui, "Lihat wajah", 12.0, UNGU, UNGU_MUDA).clicked() {
                    self.aksi.push(Aksi::Lihat(i));
                }
            });
        }
        let luar = siap.frame.fill_rect(siap.content_ui.min_rect());
        let h = ctx.animate_bool_with_time(Id::unique(("kartu-sorot", i)), ui.rect_contains_pointer(luar), SEDANG);
        siap.frame.shadow = egui::Shadow { offset: [0, (2.0 + 4.0 * h) as i8], blur: (14.0 * h) as u8, spread: 0, color: UNGU.gamma_multiply(0.16 * h) };
        siap.frame.stroke = Stroke::new(1.0, warna(0xECE8F7).lerp_to_gamma(UNGU_GARIS, h));
        if let Some(&m) = self.kilat.get(&i) {
            let k = kemajuan(&ctx, m, 0.9);
            if k >= 1.0 {
                self.kilat.remove(&i);
            } else {
                let sisa = 1.0 - halus(k);
                siap.frame.stroke = Stroke::new(1.0 + 1.5 * sisa, siap.frame.stroke.color.lerp_to_gamma(HIJAU, sisa));
            }
        }
        siap.end(ui);
    }

    // ---------------- tab 2: susun folder ----------------

    fn papan(&mut self, ui: &mut Ui) {
        let tinggi = ui.available_height();
        ui.columns(3, |c| {
            for (k, (judul, sub)) in
                [("Susunan folder", "Klik folder untuk mengaturnya."), ("Atur folder", "Kosong lagi saat aplikasi dibuka atau folder foto diganti."), ("Hasilnya nanti", "Isi folder tujuan setelah disalin.")]
                    .into_iter()
                    .enumerate()
            {
                let ui = &mut c[k];
                Frame::new().fill(PANEL).corner_radius(18).inner_margin(Margin { left: 14, right: 10, top: 14, bottom: 12 }).show(ui, |ui| {
                    ui.set_min_height(tinggi - 26.0);
                    ui.set_width(ui.available_width());
                    ui.label(t(judul, 16.0, true, TEKS));
                    ui.with_layout(Layout::top_down(Align::Min), |ui| ui.label(t(sub, 12.0, false, REDUP)));
                    ui.add_space(4.0);
                    // ui.columns memakai tata letak rata kiri-kanan; teks panjang jadi renggang, jadi dikembalikan ke rata kiri
                    ui.with_layout(Layout::top_down(Align::Min), |ui| match k {
                        0 => self.kolom_pohon(ui),
                        1 => self.kolom_atur(ui),
                        _ => self.kolom_hasil(ui),
                    });
                });
            }
        });
    }

    fn kolom_pohon(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().auto_shrink(false).id_salt("pohon").show(ui, |ui| {
            // didaftarkan pertama, jadi folder dan tombol di atasnya tetap menang saat diklik
            let latar = ui.interact(ui.clip_rect(), Id::unique("pohon-latar"), Sense::click());
            ui.spacing_mut().item_spacing.y = 2.0;
            if self.orang.susunan.is_empty() {
                ui.add_space(14.0);
                ui.vertical_centered(|ui| {
                    ui.label(t("Belum ada folder.\nKlik + Buat folder baru di bawah.\n\nFoto hanya disalin ke folder\nyang kamu buat sendiri.", 12.0, false, REDUP));
                });
                ui.add_space(10.0);
            }
            let susunan = std::mem::take(&mut self.orang.susunan);
            self.tulis_pohon(ui, &susunan, &mut vec![]);
            self.orang.susunan = susunan;
            if slot(ui, 0, "+   Buat folder baru").clicked() {
                self.aksi.push(Aksi::TambahFolder(None));
            }
            // klik tempat kosong (di luar folder dan tombol) = lepas pilihan folder
            if latar.clicked() {
                self.pilih_simpul(None);
            }
        });
    }

    /// Pohon folder. Folder terpilih dan semua induknya mendapat tombol "+ Buat folder di ..." di akhir isinya,
    /// jadi folder baru bisa dibuat di tingkat mana pun tanpa memilih induknya dulu.
    fn tulis_pohon(&mut self, ui: &mut Ui, daftar: &[Folder], jalan: &mut Vec<usize>) {
        let dalam = jalan.len();
        for (i, f) in daftar.iter().enumerate() {
            jalan.push(i);
            let pilih = self.pilih.as_deref() == Some(&jalan[..]);
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            let mut p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            garis_pohon(&p, rect, dalam);
            let ctx = ui.ctx().clone();
            let id = Id::unique(("pohon", jalan.clone()));
            let h = ctx.animate_bool_with_time(id.with("sorot"), resp.hovered(), CEPAT);
            let s = ctx.animate_bool_with_time(id.with("pilih"), pilih, SEDANG);
            // folder yang baru dibuat masuk dari atas sambil memudar
            let mut turun = 0.0;
            if let Some((j, m)) = &self.folder_baru
                && j == jalan
            {
                let k = halus(kemajuan(&ctx, *m, 0.28));
                p.multiply_opacity(k);
                turun = (k - 1.0) * 10.0;
            }
            let rect = rect.translate(vec2(0.0, turun));
            let p = &p;
            let kiri = rect.left() + dalam as f32 * 22.0;
            let isi = Rect::from_min_max(pos2(kiri, rect.top() + 1.0), pos2(rect.right() - 2.0, rect.bottom() - 1.0));
            p.rect(isi, 10, UNGU_MUDA.gamma_multiply(h.max(s)), Stroke::new(1.0, UNGU.gamma_multiply(s)), StrokeKind::Inside);
            ikon_folder(p, pos2(kiri + 10.0, rect.center().y));
            let r = teks_pendek(p, pos2(kiri + 36.0, rect.center().y), &f.nama, huruf(13.0, pilih || dalam == 0), TEKS, rect.right() - kiri - 46.0);
            if !f.isi.is_empty() && r.right() + 70.0 < rect.right() {
                p.text(pos2(r.right() + 8.0, rect.center().y), Align2::LEFT_CENTER, format!("·  {} orang", f.isi.len()), huruf(12.0, false), REDUP);
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.aksi.push(Aksi::Pilih(jalan.clone()));
            }
            self.tulis_pohon(ui, &f.anak, jalan);
            let induk_terpilih = self.pilih.as_ref().is_some_and(|x| x.starts_with(jalan));
            if induk_terpilih && slot(ui, dalam + 1, &format!("+   Buat folder di {}", f.nama)).clicked() {
                self.aksi.push(Aksi::TambahFolder(Some(jalan.clone())));
            }
            jalan.pop();
        }
    }

    fn kolom_atur(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().auto_shrink(false).id_salt("atur").show(ui, |ui| {
            let Some(j) = self.pilih.clone().filter(|j| simpul(&self.orang.susunan, j).is_some()) else {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| ui.label(t("Klik sebuah folder di kiri,\natau buat folder baru.", 12.0, false, REDUP)));
                return;
            };
            ui.label(t("Nama folder", 13.0, true, TEKS));
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if tombol_teks(ui, "Hapus", 13.0, MERAH, warna(0xFDE7EC)).clicked() {
                        self.aksi.push(Aksi::HapusFolder(j.clone()));
                    }
                    let id = Id::unique("nama-folder");
                    let r = ui.add(
                        TextEdit::singleline(&mut self.nama_folder)
                            .id(id)
                            .font(huruf(14.0, false))
                            .text_color(TEKS)
                            .desired_width(ui.available_width())
                            .margin(Margin::symmetric(10, 8)),
                    );
                    if self.fokus_nama_folder {
                        self.fokus_nama_folder = false;
                        r.request_focus();
                        if let Some(mut st) = TextEdit::load_state(ui.ctx(), id) {
                            let semua = egui::text_selection::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(self.nama_folder.chars().count()),
                            );
                            st.cursor.set_char_range(Some(semua));
                            TextEdit::store_state(ui.ctx(), id, st);
                        }
                    }
                    if r.lost_focus() {
                        self.aksi.push(Aksi::GantiNamaFolder(j.clone(), self.nama_folder.clone()));
                    }
                });
            });
            ui.add_space(10.0);
            ui.label(t("Siapa yang masuk ke sini?", 13.0, true, TEKS));
            // nama dari kartu tab 1 yang ada di folder ini atau belum punya folder;
            // yang sudah di folder lain disembunyikan (fotonya tetap ikut lewat folder itu)
            let f = simpul(&self.orang.susunan, &j).unwrap();
            let mut daftar: Vec<String> = vec![];
            let mut ada_nama = false;
            for n in self.nama.iter().filter(|n| !n.is_empty()) {
                ada_nama = true;
                if !daftar.contains(n) && (f.isi.contains(n) || self.tur.lepas.contains(n)) {
                    daftar.push(n.clone());
                }
            }
            let di_kartu = daftar.len();
            daftar.extend(f.isi.iter().filter(|n| !self.nama.contains(n)).cloned());
            if !ada_nama {
                ui.label(t("Beri nama wajah dulu di tab 1. Beri nama.", 12.0, false, REDUP));
            } else if daftar.is_empty() {
                ui.label(t("Semua nama sudah punya folder. Klik foldernya\nuntuk melihat atau mengubah isinya.", 12.0, false, REDUP));
            }
            for (i, n) in daftar.iter().enumerate() {
                let on = f.isi.contains(n);
                let jumlah = self.tur.foto_per_nama.get(n).copied().unwrap_or(0);
                let teks = if i >= di_kartu {
                    format!("{n}   ·  tidak ada di pindaian ini")
                } else if jumlah > 0 {
                    format!("{n}   ·  {jumlah} foto")
                } else {
                    n.clone()
                };
                if centang(ui, n, on, &teks).clicked() {
                    self.aksi.push(Aksi::Centang(j.clone(), n.clone(), !on));
                }
            }
            let ket = if f.isi.is_empty() {
                "Belum ada orang di folder ini. Folder ini bisa juga hanya berisi folder lain.".to_string()
            } else if self.hasil.is_some() {
                format!("{} foto masuk ke folder ini. Foto berisi beberapa orang di atas hanya disalin sekali.", self.tur.foto_dipilih)
            } else {
                "Foto berisi beberapa orang di atas hanya disalin sekali ke folder ini.".to_string()
            };
            ui.add_space(6.0);
            ui.add(egui::Label::new(t(ket, 12.0, false, REDUP)).wrap());
            if f.isi.len() > 1 {
                ui.add_space(6.0);
                if tombol(ui, "⚡  Pecah jadi folder per orang", false, ui.available_width()).clicked() {
                    self.aksi.push(Aksi::PerOrang(j.clone()));
                }
            }
        });
    }

    fn kolom_hasil(&mut self, ui: &mut Ui) {
        // folder akar: jalur lengkap, bisa diganti
        Frame::new().fill(KARTU).stroke(Stroke::new(1.0, UNGU_GARIS)).corner_radius(14).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(22.0, 30.0), Sense::hover());
                ikon_folder(ui.painter(), pos2(r.left(), r.center().y));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if tombol_teks(ui, "Ganti", 12.0, UNGU, UNGU_GARIS).clicked() {
                        self.pilih_base();
                    }
                    ui.vertical(|ui| {
                        ui.label(t("Folder tujuan (akar)", 11.0, false, REDUP));
                        let base = self.base.trim();
                        let teks = if base.is_empty() {
                            "Belum dipilih (ikut folder yang dipindai)".to_string()
                        } else {
                            format!("{}\\", base.trim_end_matches(['\\', '/']).replace('/', "\\"))
                        };
                        ui.add(egui::Label::new(t(teks, 12.0, false, TEKS)).wrap());
                    });
                });
            });
        });
        ui.add_space(4.0);
        let tinggi_ringkas = 64.0;
        ScrollArea::vertical().auto_shrink(false).max_height(ui.available_height() - tinggi_ringkas).id_salt("hasil").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            self.tulis_hasil(ui, &self.orang.susunan, "", 0, &mut vec![]);
            if !self.tur.lepas.is_empty() {
                ui.add_space(8.0);
                Frame::new().fill(warna(0xFFF4E0)).corner_radius(10).inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(t(format!("Tidak disalin (belum masuk folder): {}", self.tur.lepas.join(", ")), 12.0, false, warna(0x9A5B00))).wrap());
                });
            }
            let contoh = self.tur.contoh.clone();
            if let (false, Some(f)) = (contoh.is_empty(), self.pilih.as_ref().and_then(|j| simpul(&self.orang.susunan, j))) {
                ui.add_space(12.0);
                ui.label(t(format!("Contoh foto di {}", f.nama), 13.0, true, TEKS));
                let lebar = ((ui.available_width() - 18.0) / 4.0).min(64.0);
                for baris in contoh.chunks(4) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for p in baris {
                            let (r, resp) = ui.allocate_exact_size(vec2(lebar, lebar), Sense::click());
                            match self.thumb.get(p) {
                                Some(Some(tex)) => {
                                    ui.painter().rect_filled(r, 8, UNGU_MUDA);
                                    let a = self.thumb_muncul.get(p).map_or(1.0, |&m| halus(kemajuan(ui.ctx(), m, 0.3)));
                                    egui::Image::new(tex).corner_radius(8).tint(Color32::WHITE.gamma_multiply(a)).paint_at(ui, r);
                                }
                                _ => {
                                    ui.painter().rect_filled(r, 8, UNGU_MUDA);
                                }
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                let _ = std::process::Command::new("explorer").arg(p).spawn();
                            }
                        }
                    });
                }
            }
        });
        let teks = if self.orang.susunan.is_empty() {
            "Belum ada folder. Foto hanya disalin ke\nfolder yang kamu buat sendiri.".to_string()
        } else if self.tur.ada_hasil {
            let baru: usize = self.tur.hitung.values().sum();
            let tampak = ui.ctx().animate_value_with_time(Id::unique("akan-disalin"), baru as f32, 0.35).round() as usize;
            let mut s = format!("Akan disalin: {tampak} foto ke {} folder", self.tur.hitung.len());
            if self.tur.lama > baru {
                s += &format!("\nHemat {} foto dobel", self.tur.lama - baru);
            }
            s
        } else {
            "Pindai foto dan beri nama dulu untuk\nmelihat jumlah fotonya.".to_string()
        };
        ui.add_space(6.0);
        Frame::new().fill(UNGU_MUDA).corner_radius(12).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(t(teks, 12.0, false, TEKS));
        });
    }

    fn tulis_hasil(&self, ui: &mut Ui, daftar: &[Folder], induk: &str, dalam: usize, jalan: &mut Vec<usize>) {
        for (i, f) in daftar.iter().enumerate() {
            jalan.push(i);
            let j = if induk.is_empty() { f.nama.clone() } else { format!("{induk}\\{}", f.nama) };
            let sorot = self.pilih.as_deref() == Some(&jalan[..]);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
            let p = &ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            garis_pohon(p, rect, dalam);
            let kiri = rect.left() + dalam as f32 * 22.0;
            if sorot {
                p.rect_filled(Rect::from_min_max(pos2(kiri, rect.top() + 1.0), pos2(rect.right() - 2.0, rect.bottom() - 1.0)), 8, UNGU_GARIS);
            }
            ikon_folder(p, pos2(kiri + 10.0, rect.center().y));
            let n = self.tur.hitung.get(&j).filter(|_| self.tur.ada_hasil);
            let sisa = if n.is_some() { 110.0 } else { 46.0 };
            teks_pendek(p, pos2(kiri + 36.0, rect.center().y), &f.nama, huruf(13.0, sorot || dalam == 0), TEKS, rect.right() - kiri - sisa);
            if let Some(n) = n {
                p.text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, format!("{n} foto"), huruf(12.0, false), REDUP);
            }
            self.tulis_hasil(ui, &f.anak, &j, dalam + 1, jalan);
            jalan.pop();
        }
    }

    // ---------------- jendela tambahan ----------------

    fn jendela_lihat(&mut self, ctx: &egui::Context) {
        let Some(l) = &mut self.lihat else { return };
        let Some(h) = &self.hasil else { return };
        let k = &h.kelompok[l.i];
        let mut buka = true;
        let judul = format!("{} · {} wajah", if l.isian.is_empty() { "Wajah tanpa nama" } else { &self.nama[l.i] }, k.n);
        let mut aksi = vec![];
        let mut lagi = false;
        let mut pratinjau = None;
        egui::Window::new(t(judul, 15.0, true, TEKS))
            .id(Id::unique("lihat"))
            .open(&mut buka)
            .collapsible(false)
            .resizable(false)
            .frame(Frame::window(&ctx.global_style()).fill(BG).inner_margin(16))
            .show(ctx, |ui| {
                ui.horizontal_top(|ui| {
                    kartu(22).inner_margin(16).show(ui, |ui| {
                        ui.set_width(420.0);
                        ui.set_height(520.0);
                        ui.vertical(|ui| {
                            ui.label(t("Ini siapa?", 18.0, true, TEKS));
                            if let Some(v) = kotak_nama(ui, Id::unique("lihat-nama"), &mut l.isian, &self.orang.nama, 420.0) {
                                aksi.push(Aksi::BeriNama(l.i, v));
                            }
                            ui.add_space(4.0);
                            ui.label(t("Klik wajah untuk melihat fotonya.", 12.0, false, REDUP));
                            ui.label(t(format!("Menampilkan {} dari {} wajah", l.pot.len(), k.n), 12.0, true, UNGU));
                            let ada_tombol = l.pos < k.wajah.len() || l.memuat;
                            let tinggi = ui.available_height() - if ada_tombol { 44.0 } else { 0.0 };
                            ScrollArea::vertical().auto_shrink(false).max_height(tinggi).id_salt("lihat-grid").show(ui, |ui| {
                                for baris in l.pot.chunks(4) {
                                    ui.horizontal(|ui| {
                                        for (tex, p) in baris {
                                            let (r, resp) = ui.allocate_exact_size(vec2(96.0, 96.0), Sense::click());
                                            egui::Image::new(tex).corner_radius(10).paint_at(ui, r);
                                            if l.pratinjau.as_ref().is_some_and(|(x, _)| x == p) {
                                                ui.painter().rect_stroke(r, 10, Stroke::new(2.0, UNGU), StrokeKind::Inside);
                                            }
                                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                                pratinjau = Some(p.clone());
                                            }
                                        }
                                    });
                                }
                            });
                            if ada_tombol {
                                let teks = if l.memuat {
                                    "Memuat wajah...".to_string()
                                } else {
                                    format!("Tampilkan {} lagi", WAJAH_PER_HALAMAN.min(k.wajah.len() - l.pos))
                                };
                                let b = Button::new(t(teks, 12.0, true, UNGU)).fill(UNGU_MUDA).stroke(Stroke::NONE).corner_radius(12).min_size(vec2(420.0, 34.0));
                                if ui.add_enabled(!l.memuat, b).clicked() {
                                    lagi = true;
                                }
                            }
                        });
                    });
                    kartu(22).inner_margin(16).show(ui, |ui| {
                        ui.set_width(600.0);
                        ui.set_height(520.0);
                        ui.vertical_centered(|ui| {
                            let maks = vec2(600.0, 480.0);
                            match &l.pratinjau {
                                Some((_, Some(tex))) => {
                                    let ukuran = tex.resolution_vec2();
                                    let s = (maks.x / ukuran.x).min(maks.y / ukuran.y).min(1.0);
                                    ui.add_space((maks.y - ukuran.y * s) / 2.0);
                                    ui.add(egui::Image::new(tex).fit_to_exact_size(ukuran * s).corner_radius(8));
                                    ui.add_space((maks.y - ukuran.y * s) / 2.0);
                                }
                                Some((_, None)) => {
                                    ui.add_space(maks.y / 2.0 - 10.0);
                                    ui.label(t("Memuat foto...", 14.0, false, REDUP));
                                    ui.add_space(maks.y / 2.0 - 10.0);
                                }
                                None => {
                                    ui.add_space(maks.y / 2.0 - 10.0);
                                    ui.label(t("Pratinjau foto muncul di sini", 14.0, false, REDUP));
                                    ui.add_space(maks.y / 2.0 - 10.0);
                                }
                            }
                            if let Some((p, _)) = &l.pratinjau {
                                ui.add(egui::Label::new(t(p.to_string_lossy(), 11.0, false, REDUP)).truncate());
                            }
                        });
                    });
                });
            });
        self.aksi.extend(aksi);
        if !buka {
            self.lihat = None;
            return;
        }
        if lagi {
            self.lagi_wajah();
        }
        if let Some(p) = pratinjau {
            self.muat_pratinjau(p);
        }
    }

    fn jendela_kelola(&mut self, ctx: &egui::Context) {
        let Some(kel) = &mut self.kelola else { return };
        let mut buka = true;
        let (mut tambah, mut hapus, mut simpan_ganti) = (None, None, None);
        egui::Window::new(t("Daftar nama", 15.0, true, TEKS))
            .id(Id::unique("kelola"))
            .open(&mut buka)
            .collapsible(false)
            .default_size([440.0, 560.0])
            .frame(Frame::window(&ctx.global_style()).fill(BG).inner_margin(14))
            .show(ctx, |ui| {
                kartu(22).inner_margin(18).show(ui, |ui| {
                    ui.set_width(400.0);
                    ui.label(t("Daftar nama", 18.0, true, TEKS));
                    ui.label(t("Nama juga dipakai sebagai nama folder.", 12.0, false, REDUP));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let r = ui.add(
                            TextEdit::singleline(&mut kel.baru)
                                .hint_text(t("Nama baru, misalnya Budi", 13.0, false, REDUP))
                                .font(huruf(13.0, false))
                                .desired_width(300.0)
                                .margin(Margin::symmetric(10, 8)),
                        );
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if tombol(ui, "Tambah", true, 90.0).clicked() || enter {
                            tambah = Some(kel.baru.clone());
                        }
                    });
                    ui.add_space(8.0);
                    ScrollArea::vertical().max_height(400.0).auto_shrink(false).show(ui, |ui| {
                        if self.orang.nama.is_empty() {
                            ui.add_space(20.0);
                            ui.vertical_centered(|ui| ui.label(t("Belum ada nama. Ketik di atas, atau langsung\nketik nama di kartu wajah.", 13.0, false, REDUP)));
                        }
                        for n in &self.orang.nama {
                            Frame::new().fill(PANEL).corner_radius(14).inner_margin(Margin::symmetric(12, 6)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.set_min_height(30.0);
                                    match &mut kel.ganti {
                                        Some((lama, isian)) if lama == n => {
                                            let r = ui.add(TextEdit::singleline(isian).font(huruf(13.0, false)).desired_width(220.0));
                                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) || tombol_teks(ui, "Simpan", 12.0, UNGU, UNGU_GARIS).clicked() {
                                                simpan_ganti = Some((lama.clone(), isian.clone()));
                                            }
                                            if tombol_teks(ui, "Batal", 12.0, REDUP, UNGU_MUDA).clicked() {
                                                kel.ganti = None;
                                            }
                                        }
                                        _ => {
                                            ui.label(t(n, 14.0, true, TEKS));
                                            let dikenal = self.orang.wajah.get(n).map_or(0, Vec::len);
                                            if dikenal > 0 {
                                                ui.label(t(format!("{dikenal} contoh wajah"), 11.0, false, REDUP));
                                            }
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if tombol_teks(ui, "Hapus", 12.0, MERAH, warna(0xFDE7EC)).clicked() {
                                                    hapus = Some(n.clone());
                                                }
                                                if ui.add(Button::new(t("Ganti", 12.0, true, UNGU)).fill(UNGU_MUDA).stroke(Stroke::NONE).corner_radius(10).min_size(vec2(64.0, 30.0))).clicked() {
                                                    kel.ganti = Some((n.clone(), n.clone()));
                                                }
                                            });
                                        }
                                    }
                                });
                            });
                            ui.add_space(2.0);
                        }
                    });
                });
            });
        if !buka {
            self.kelola = None;
            return;
        }
        if let Some(n) = tambah {
            let n = n.split_whitespace().collect::<Vec<_>>().join(" ");
            if !n.is_empty() && !n.chars().any(|c| KARAKTER_TERLARANG.contains(c)) {
                if !self.orang.nama.contains(&n) {
                    self.orang.nama.push(n);
                    self.simpan_orang();
                    self.kotor = true;
                }
                if let Some(k) = &mut self.kelola {
                    k.baru.clear();
                }
            }
        }
        if let Some((lama, baru)) = simpan_ganti
            && self.ganti_nama_orang(&lama, &baru)
            && let Some(k) = &mut self.kelola
        {
            k.ganti = None;
        }
        if let Some(n) = hapus {
            self.hapus_nama_orang(&n);
        }
    }

    fn jendela_update(&mut self, ctx: &egui::Context) {
        let k = self.kirim();
        let Some(u) = &mut self.update else { return };
        let (mut nanti, mut mulai) = (false, false);
        egui::Modal::new(Id::unique("update")).frame(kartu(22).inner_margin(16)).show(ctx, |ui| {
            ui.set_width(480.0);
            kartu(20).fill(UNGU_TUA).inner_margin(14).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    ui.label(t("Pembaruan tersedia", 13.0, false, LILA));
                    ui.label(t(format!("Versi {}", u.info.versi), 28.0, true, Color32::WHITE));
                    ui.label(t(format!("Versi kamu sekarang {VERSI}  ·  unduhan {:.0} MB", u.info.ukuran as f64 / 1e6), 12.0, false, LILA));
                });
            });
            ui.add_space(8.0);
            ui.label(t("Yang baru", 15.0, true, TEKS));
            Frame::new().fill(warna(0xF7F5FD)).corner_radius(14).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    let catatan = if u.info.catatan.is_empty() { "Perbaikan dan peningkatan." } else { &u.info.catatan };
                    ui.add(egui::Label::new(t(catatan, 13.0, false, TEKS)).wrap());
                });
            });
            ui.label(t(&u.status, 12.0, false, if u.gagal { MERAH } else { REDUP }));
            if let Some(p) = u.progres {
                ui.add(egui::ProgressBar::new(p).desired_height(8.0).fill(UNGU).corner_radius(4));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!u.sibuk, |ui| {
                    if tombol(ui, "Nanti", false, 140.0).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        nanti = true;
                    }
                    let teks = if u.sibuk {
                        "Mengunduh..."
                    } else if u.gagal {
                        "Coba lagi"
                    } else {
                        "Perbarui sekarang"
                    };
                    if tombol(ui, teks, true, ui.available_width()).clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        mulai = true;
                    }
                });
            });
        });
        if nanti {
            self.update = None;
        } else if mulai {
            u.sibuk = true;
            u.gagal = false;
            u.progres = Some(0.0);
            let info = u.info.clone();
            std::thread::spawn(move || {
                let k2 = k.clone();
                let r = unduh_update(&info, &move |s, total| k2(Kabar::UnduhUpdate(s, total)));
                k(Kabar::UpdateSiap(r));
            });
        }
    }
}

/// Baris tombol "+ Buat folder ..." bergaris tipis, dengan garis pohon sesuai tingkatnya.
fn slot(ui: &mut Ui, dalam: usize, teks: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let p = ui.painter();
    garis_pohon(p, rect, dalam);
    let kiri = rect.left() + dalam as f32 * 22.0;
    let isi = Rect::from_min_max(pos2(kiri, rect.top() + 3.0), pos2(rect.right() - 2.0, rect.bottom() - 3.0));
    let h = ui.ctx().animate_bool_with_time(Id::unique(("slot", teks)), resp.hovered(), CEPAT);
    p.rect(isi, 10, UNGU_MUDA.gamma_multiply(h), Stroke::new(1.0, warna(0xD9CFF5).lerp_to_gamma(UNGU, h * 0.6)), StrokeKind::Inside);
    let lebar = isi.width() - 20.0;
    let r = teks_pendek(p, pos2(isi.left() + 10.0 + 3.0 * h, isi.center().y), teks, huruf(12.0, false), REDUP.lerp_to_gamma(UNGU, h), lebar);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.width() >= lebar - 1.0 { resp.on_hover_text(teks) } else { resp }
}

/// Kotak centang ungu dengan teks. `kunci` (nama orang) menjaga geraknya tetap pada orang yang sama.
fn centang(ui: &mut Ui, kunci: &str, on: bool, teks: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    let ctx = ui.ctx();
    let id = ui.scope_id().with(("centang", kunci));
    let k = ctx.animate_bool_with_time(id, on, 0.16);
    let h = ctx.animate_bool_with_time(id.with("sorot"), resp.hovered(), CEPAT);
    let p = ui.painter();
    p.rect_filled(rect, 8, UNGU_MUDA.gamma_multiply(h * 0.8));
    let kotak = Rect::from_center_size(pos2(rect.left() + 11.0, rect.center().y), vec2(18.0, 18.0));
    let tepi = warna(0xC9B8F5).lerp_to_gamma(UNGU, h.max(k));
    p.rect(kotak, 6, Color32::WHITE.lerp_to_gamma(UNGU, k), Stroke::new(1.5, tepi), StrokeKind::Inside);
    if k > 0.0 {
        // tanda centang membesar dari tengah
        let c = kotak.center();
        let s = 0.4 + 0.6 * halus(k);
        let garis = Stroke::new(2.0, Color32::WHITE.gamma_multiply(k));
        p.line_segment([c + vec2(-4.5, 0.0) * s, c + vec2(-1.0, 3.5) * s], garis);
        p.line_segment([c + vec2(-1.0, 3.5) * s, c + vec2(5.0, -3.5) * s], garis);
    }
    p.text(pos2(rect.left() + 30.0, rect.center().y), Align2::LEFT_CENTER, teks, huruf(13.0, false), TEKS);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}
