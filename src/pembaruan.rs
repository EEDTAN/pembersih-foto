//! Pembaruan aplikasi dari GitHub Releases.

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

pub const VERSI: &str = env!("CARGO_PKG_VERSION");
const URL_RILIS: &str = "https://api.github.com/repos/EEDTAN/pembersih-foto/releases/latest";

pub fn folder_update() -> PathBuf {
    std::env::temp_dir().join("PembersihFoto-update")
}

fn ambil(url: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
    ureq::get(url)
        .header("User-Agent", "PembersihFoto")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())
}

fn angka_versi(v: &str) -> Vec<u32> {
    v.trim_start_matches(['v', 'V']).split('.').filter_map(|x| x.parse().ok()).collect()
}

#[derive(Clone)]
pub struct InfoUpdate {
    pub versi: String,
    url: String,
    nama: String,
    pub ukuran: u64,
    digest: String,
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
    let a = r["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("-Setup.exe") && !n.contains(['/', '\\'])))?;
    Some(InfoUpdate {
        versi: tag.trim_start_matches(['v', 'V']).into(),
        url: a["browser_download_url"].as_str()?.into(),
        nama: a["name"].as_str()?.into(),
        ukuran: a["size"].as_u64()?,
        // tanpa SHA-256 dari GitHub, installernya tidak dijalankan
        digest: a["digest"].as_str()?.strip_prefix("sha256:")?.into(),
    })
}

/// Unduh installer ke folder Temp, cek ukuran dan SHA-256. Hasil: path installer.
pub fn unduh_update(info: &InfoUpdate, lapor: &dyn Fn(f32)) -> Result<PathBuf, String> {
    let dir = folder_update();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (tujuan, part) = (dir.join(&info.nama), dir.join("unduhan.part"));
    let mut r = ambil(&info.url)?;
    let mut baca = r.body_mut().as_reader();
    let mut f = fs::File::create(&part).map_err(|e| e.to_string())?;
    let (mut sudah, mut h, mut buf) = (0u64, Sha256::new(), vec![0u8; 1 << 18]);
    loop {
        let n = baca.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        h.update(&buf[..n]);
        sudah += n as u64;
        lapor(sudah as f32 / info.ukuran.max(1) as f32);
    }
    drop(f);
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if sudah != info.ukuran || hex != info.digest {
        return Err("file unduhan rusak".into());
    }
    fs::rename(&part, &tujuan).map_err(|e| e.to_string())?;
    Ok(tujuan)
}
