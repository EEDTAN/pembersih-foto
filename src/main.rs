#![windows_subsystem = "windows"]

mod data;
mod logika;
mod pembaruan;
mod pindai;
mod tampilan;
mod wajah;

use std::path::PathBuf;

/// `PengelompokFoto.exe --uji <folder> <hasil.txt>`: pindai tanpa jendela, untuk mengecek hasil build.
/// Memakai folder data sementara, jadi data pengguna tidak tersentuh.
fn uji_mandiri(folder: &str, hasil: &str) {
    let tmp = std::env::temp_dir().join(format!("pf-uji-{}", std::process::id()));
    // SAFETY: masih satu thread, sebelum apa pun membaca variabel lingkungan
    unsafe { std::env::set_var("PF_DATA", &tmp) };
    let teks = (|| -> Result<String, String> {
        if !pembaruan::model_ada() {
            pembaruan::unduh_model(&|_, _| {})?;
        }
        let mut m = wajah::Mesin::muat(&data::folder_model())?;
        let h = pindai::pindai(&PathBuf::from(folder), &mut m, &|_| {}, &mut Default::default())?;
        Ok(format!("OK mesin={} foto={} wajah={}", m.nama_mesin(), h.jumlah_foto, h.kelompok.iter().map(|k| k.n).sum::<usize>()))
    })()
    .unwrap_or_else(|e| format!("GAGAL {e}"));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::write(hasil, teks);
}

fn ikon() -> Option<eframe::egui::IconData> {
    let g = image::load_from_memory_with_format(include_bytes!("../ikon.ico"), image::ImageFormat::Ico).ok()?.to_rgba8();
    Some(eframe::egui::IconData { width: g.width(), height: g.height(), rgba: g.into_raw() })
}

fn main() -> eframe::Result {
    let a: Vec<String> = std::env::args().collect();
    if a.len() == 4 && a[1] == "--uji" {
        uji_mandiri(&a[2], &a[3]);
        return Ok(());
    }
    let mut vp = eframe::egui::ViewportBuilder::default()
        .with_title(format!("Pengelompok Foto per Orang {}", pembaruan::VERSI))
        .with_inner_size([1300.0, 760.0])
        .with_min_inner_size([1100.0, 660.0]);
    if let Some(i) = ikon() {
        vp = vp.with_icon(i);
    }
    eframe::run_native(
        "PengelompokFoto",
        eframe::NativeOptions { viewport: vp, ..Default::default() },
        Box::new(|cc| Ok(Box::new(tampilan::App::new(cc)))),
    )
}
