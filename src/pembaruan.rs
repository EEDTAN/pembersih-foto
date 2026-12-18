//! Unduhan: model wajah (sekali saat pertama dipakai) dan pembaruan aplikasi dari GitHub.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::data::folder_model;
use crate::logika::{angka_versi, rapikan_catatan};
use crate::wajah::FILE_MODEL;

pub const VERSI: &str = env!("CARGO_PKG_VERSION");
const URL_MODEL: &str = "https://github.com/deepinsight/insightface/releases/download/model-zoo/buffalo_l.zip";
const URL_RILIS: &str = "https://api.github.com/repos/EEDTAN/pengelompok-wajah/releases/latest";

pub fn folder_update() -> PathBuf {
    std::env::temp_dir().join("PengelompokFoto-update")
}

/// Versi GPU membawa folder nvidia di samping .exe.
pub fn varian() -> &'static str {
    if crate::wajah::folder_program().join("nvidia").is_dir() { "GPU" } else { "CPU" }
}

pub fn model_ada() -> bool {
    FILE_MODEL.iter().all(|f| folder_model().join(f).exists())
}

fn ambil(url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    ureq::get(url)
        .header("User-Agent", "PengelompokFoto")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())
}

/// Salin isi unduhan ke file sambil melapor (sudah, total) tiap 1 MB. Mengembalikan (byte, sha256 hex).
fn unduh_ke(url: &str, file: &Path, lapor: &dyn Fn(u64, u64)) -> Result<(u64, String), String> {
    let mut r = ambil(url)?;
    let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0);
    let mut baca = r.body_mut().as_reader();
    let mut f = fs::File::create(file).map_err(|e| e.to_string())?;
    let (mut sudah, mut h, mut buf, mut lapor_lagi) = (0u64, Sha256::new(), vec![0u8; 1 << 16], 0u64);
    loop {
        let n = baca.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        h.update(&buf[..n]);
        sudah += n as u64;
        if sudah >= lapor_lagi {
            lapor(sudah, total);
            lapor_lagi = sudah + (1 << 20);
        }
    }
    let hex = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((sudah, hex))
}

/// Unduh dan ekstrak buffalo_l.zip. Diekstrak ke folder sementara dulu, supaya unduhan yang putus tidak meninggalkan model rusak.
pub fn unduh_model(lapor: &dyn Fn(u64, u64)) -> Result<(), String> {
    let model = folder_model();
    let induk = model.parent().unwrap();
    fs::create_dir_all(induk).map_err(|e| e.to_string())?;
    let part = induk.join("buffalo_l.zip.part");
    unduh_ke(URL_MODEL, &part, lapor)?;
    let baru = induk.join("buffalo_l.baru");
    let _ = fs::remove_dir_all(&baru);
    let mut z = zip::ZipArchive::new(fs::File::open(&part).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    z.extract(&baru).map_err(|e| e.to_string())?;
    let _ = fs::remove_dir_all(&model);
    fs::rename(&baru, &model).map_err(|e| e.to_string())?;
    let _ = fs::rename(&part, induk.join("buffalo_l.zip"));
    Ok(())
}

#[derive(Clone)]
pub struct InfoUpdate {
    pub versi: String,
    pub catatan: String,
    pub url: String,
    pub nama: String,
    pub ukuran: u64,
    pub digest: String,
}

/// Info rilis terbaru kalau lebih baru dari versi ini. Tanpa internet atau error apa pun: None.
pub fn cek_update() -> Option<InfoUpdate> {
    let url = std::env::var("PF_URL_RILIS").unwrap_or_else(|_| URL_RILIS.into());
    let teks = ambil(&url).ok()?.body_mut().read_to_string().ok()?;
    let r: serde_json::Value = serde_json::from_str(&teks).ok()?;
    let tag = r["tag_name"].as_str()?;
    if angka_versi(tag) <= angka_versi(VERSI) {
        return None;
    }
    let akhir = format!("-{}-Setup.exe", varian());
    let aset = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with(&akhir)))?;
    Some(InfoUpdate {
        versi: tag.trim_start_matches(['v', 'V']).into(),
        catatan: rapikan_catatan(r["body"].as_str().unwrap_or("")),
        url: aset["browser_download_url"].as_str()?.into(),
        nama: aset["name"].as_str()?.into(),
        ukuran: aset["size"].as_u64()?,
        digest: aset["digest"].as_str().unwrap_or("").into(),
    })
}

/// Unduh installer pembaruan ke folder Temp, cek ukuran dan SHA-256. Hasil: path installer.
pub fn unduh_update(info: &InfoUpdate, lapor: &dyn Fn(u64, u64)) -> Result<PathBuf, String> {
    let dir = folder_update();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tujuan = dir.join(&info.nama);
    let part = dir.join(format!("{}.part", info.nama));
    let (sudah, hex) = unduh_ke(&info.url, &part, &|s, _| lapor(s, info.ukuran))?;
    if sudah != info.ukuran {
        return Err(format!("unduhan tidak lengkap ({sudah} dari {} byte)", info.ukuran));
    }
    if let Some(d) = info.digest.strip_prefix("sha256:")
        && d != hex
    {
        return Err("file unduhan rusak (SHA-256 tidak cocok)".into());
    }
    fs::rename(&part, &tujuan).map_err(|e| e.to_string())?;
    Ok(tujuan)
}
