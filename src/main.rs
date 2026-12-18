mod data;
mod logika;
mod pindai;
mod wajah;

use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() == 4 && a[1] == "--banding" {
        // alat uji: tulis hasil deteksi + sidik wajah tiap foto ke JSON
        let model = PathBuf::from(std::env::var("USERPROFILE").unwrap()).join(".insightface/models/buffalo_l");
        let mut m = wajah::Mesin::muat(&model).unwrap();
        eprintln!("mesin: {}", m.nama_mesin());
        let mut out = vec![];
        let mut daftar: Vec<_> = std::fs::read_dir(&a[2]).unwrap().flatten().map(|e| e.path()).collect();
        daftar.sort();
        for p in daftar {
            let g = wajah::baca(&p).unwrap();
            let t = std::time::Instant::now();
            let w = m.wajah(&g).unwrap();
            eprintln!("{} {}x{} {} wajah {:?}", p.display(), g.w, g.h, w.len(), t.elapsed());
            out.push(serde_json::json!({"file": p.file_name().unwrap().to_string_lossy(), "w": g.w, "h": g.h,
                "wajah": w.iter().map(|f| serde_json::json!({"bbox": f.bbox, "skor": f.skor, "emb": f.emb})).collect::<Vec<_>>()}));
        }
        std::fs::write(&a[3], serde_json::to_string(&out).unwrap()).unwrap();
    }
}
