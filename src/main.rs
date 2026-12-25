#![windows_subsystem = "windows"]

mod ai;
mod gambar;
mod hapus;
mod pembaruan;
mod pindai;
mod tampilan;
#[cfg(test)]
mod tes;

use std::path::Path;

/// `PembersihFoto.exe --uji <folder> <hasil.txt>`: pindai tanpa jendela dan tanpa menghapus apa pun, untuk mengecek hasil build.
fn uji_mandiri(folder: &str, hasil: &str) {
    use pindai::*;
    let tmp = std::env::temp_dir().join(format!("pf-uji-{}", std::process::id()));
    // SAFETY: masih satu thread, sebelum apa pun membaca variabel lingkungan
    unsafe { std::env::set_var("PF_DATA", &tmp) };
    let teks = (|| -> Result<String, String> {
        let (akar, henti) = (Path::new(folder), Default::default());
        let (foto, _) = daftar(akar)?;
        let mut d = Data::default();
        let t = std::time::Instant::now();
        baca_sidik(akar, &foto, &mut d, &|_, _| {}, &henti)?;
        let t1 = t.elapsed();
        baca_isi(akar, &foto, &mut d, &mut None, &|_, _| {}, &henti)?;
        let mut o = format!("OK foto={} sidik={t1:.1?} total={:.1?}\n", foto.len(), t.elapsed());
        let nama = |i: usize| foto[i].jalur.strip_prefix(akar).unwrap_or(&foto[i].jalur).display().to_string();
        for t in [Tingkat::Identik, Tingkat::HampirSama, Tingkat::Mirip] {
            for g in kelompok(&foto, &d, t, &henti).unwrap_or_default() {
                o += &format!("{t:?}: {}\n", g.iter().map(|&i| nama(i)).collect::<Vec<_>>().join(" | "));
            }
        }
        for (i, f) in foto.iter().enumerate() {
            if let Some(k) = d.isi(f).and_then(|x| kategori(f, x)) {
                o += &format!("{}: {}\n", KATEGORI[k].0, nama(i));
            }
        }
        Ok(o)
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
        .with_title(format!("Pembersih Foto {}", pembaruan::VERSI))
        .with_inner_size([1240.0, 760.0])
        .with_min_inner_size([960.0, 640.0]);
    if let Some(i) = ikon() {
        vp = vp.with_icon(i);
    }
    eframe::run_native(
        "PembersihFoto",
        eframe::NativeOptions { viewport: vp, ..Default::default() },
        Box::new(|cc| Ok(Box::new(tampilan::App::new(cc)))),
    )
}
