//! Mengenali jenis gambar dengan CLIP ViT-B/32: vektor gambar dibandingkan dengan vektor kalimat di kata.bin.
//! Caranya mengikuti "Junk Sweep" di Facet (github.com/ncoevoet/facet, MIT): gambar baru dianggap tidak penting kalau
//! lebih mirip kalimat "tangkapan layar", "struk", dst. daripada semua kalimat "foto biasa", dengan selisih yang cukup.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use image::{RgbImage, imageops};
use ort::session::Session;
use ort::value::Tensor;

pub const SISI: u32 = 224;
pub const DIM: usize = 512;
/// urutan kategori di kata.bin; yang terakhir (5) = foto biasa
pub const FOTO_BIASA: usize = 5;

pub fn folder_program() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default()
}

pub struct Mesin(Session);

impl Mesin {
    pub fn muat() -> Result<Mesin, String> {
        static ENV: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();
        let dir = std::env::var_os("PF_ORT_DIR").map(PathBuf::from).unwrap_or_else(folder_program);
        let env = ENV
            .get_or_init(|| {
                ort::init_from(dir.join("onnxruntime.dll"))
                    .map_err(|e| format!("onnxruntime.dll tidak bisa dimuat: {e}"))?
                    .with_name("PembersihFoto")
                    .build()
                    .map_err(|e| e.to_string())
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let file = std::env::var_os("PF_MODEL").map(PathBuf::from).unwrap_or_else(|| folder_program().join("clip.onnx"));
        let s = Session::builder(env).and_then(|mut b| b.commit_from_file(&file)).map_err(|e| format!("Model AI tidak bisa dimuat: {e}"))?;
        Ok(Mesin(s))
    }

    /// Vektor (panjang 1) untuk tiap gambar 224x224.
    pub fn vektor(&mut self, g: &[RgbImage]) -> Result<Vec<Vec<f32>>, String> {
        const RATA: [f32; 3] = [0.48145466, 0.4578275, 0.40821073];
        const SIMPANG: [f32; 3] = [0.26862954, 0.261_302_6, 0.275_777_1];
        let n = (SISI * SISI) as usize;
        let mut data = vec![0f32; g.len() * 3 * n];
        for (k, g) in g.iter().enumerate() {
            for (i, p) in g.pixels().enumerate() {
                for c in 0..3 {
                    data[(k * 3 + c) * n + i] = (p[c] as f32 / 255.0 - RATA[c]) / SIMPANG[c];
                }
            }
        }
        let jalan = || -> ort::Result<Vec<Vec<f32>>> {
            let masuk = Tensor::from_array(([g.len(), 3, SISI as usize, SISI as usize], data))?;
            let keluar = self.0.run(ort::inputs![masuk])?;
            let (_, e) = keluar["image_embeds"].try_extract_tensor::<f32>()?;
            Ok(e.chunks(DIM)
                .map(|v| {
                    let p = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
                    v.iter().map(|x| x / p).collect()
                })
                .collect())
        };
        jalan().map_err(|e| e.to_string())
    }
}

/// Seluruh gambar dipaskan ke 224x224 (tidak ada bagian yang dipotong).
pub fn siapkan(g: &RgbImage) -> RgbImage {
    imageops::resize(g, SISI, SISI, imageops::FilterType::Triangle)
}

/// Delapan jumlah terpisah supaya prosesor bisa menghitung delapan angka sekaligus.
pub fn titik(a: &[f32], b: &[f32]) -> f32 {
    let mut j = [0f32; 8];
    for (x, y) in a.chunks_exact(8).zip(b.chunks_exact(8)) {
        for k in 0..8 {
            j[k] += x[k] * y[k];
        }
    }
    j.iter().sum()
}

/// Jenis bukan-foto yang paling cocok (0 layar, 1 dokumen, 2 struk, 3 meme, 4 slide) dan selisihnya terhadap "foto biasa".
pub fn jenis(v: &[f32]) -> (usize, f32) {
    static KATA: OnceLock<Vec<(usize, Vec<f32>)>> = OnceLock::new();
    let kata = KATA.get_or_init(|| {
        include_bytes!("kata.bin")
            .chunks(1 + DIM * 4)
            .map(|b| (b[0] as usize, b[1..].chunks(4).map(|x| f32::from_le_bytes([x[0], x[1], x[2], x[3]])).collect()))
            .collect()
    });
    let mut nilai = [f32::MIN; FOTO_BIASA + 1];
    for (k, w) in kata {
        nilai[*k] = nilai[*k].max(titik(v, w));
    }
    let k = (0..FOTO_BIASA).max_by(|&a, &b| nilai[a].total_cmp(&nilai[b])).unwrap();
    (k, nilai[k] - nilai[FOTO_BIASA])
}
