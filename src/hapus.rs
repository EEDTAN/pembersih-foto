//! Menghapus lewat Recycle Bin. Kalau Recycle Bin tidak tersedia, file tidak dihapus sama sekali.

use std::path::{Component, Path};

#[cfg(windows)]
fn lebar(p: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.encode_wide().chain([0, 0]).collect()
}

/// Recycle Bin hanya ada di drive tetap (termasuk hard disk USB). Flashdisk, kartu memori, dan drive jaringan
/// menghapus file selamanya.
#[cfg(windows)]
pub fn ada_recycle_bin(p: &Path) -> bool {
    unsafe extern "system" {
        fn GetDriveTypeW(akar: *const u16) -> u32;
    }
    let Some(Component::Prefix(d)) = p.components().next() else { return false };
    let mut akar = d.as_os_str().to_os_string();
    akar.push("\\");
    // SAFETY: teks diakhiri nol dan hidup selama panggilan. 3 = DRIVE_FIXED
    unsafe { GetDriveTypeW(lebar(&akar).as_ptr()) == 3 }
}

#[cfg(windows)]
pub fn ke_recycle_bin(p: &Path) -> Result<(), String> {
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
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHFileOperationW(op: *mut Op) -> i32;
    }
    if !ada_recycle_bin(p) {
        return Err("drive ini tidak punya Recycle Bin".into());
    }
    let jalur = lebar(p.as_os_str());
    // FO_DELETE = 3; SILENT 0x4 | NOCONFIRMATION 0x10 | ALLOWUNDO 0x40 | NOERRORUI 0x400 |
    // WANTNUKEWARNING 0x4000 (Windows bertanya dulu kalau file terpaksa dihapus selamanya)
    let mut op =
        Op { hwnd: 0, fungsi: 3, dari: jalur.as_ptr(), ke: std::ptr::null(), bendera: 0x4454, batal: 0, peta: std::ptr::null_mut(), judul: std::ptr::null() };
    // SAFETY: struct sesuai SHFILEOPSTRUCTW (64-bit), jalur diakhiri dua nol dan hidup selama panggilan
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.batal != 0 {
        return Err(format!("Windows menolak (kode {r})"));
    }
    if p.exists() { Err("file masih ada".into()) } else { Ok(()) }
}

#[cfg(not(windows))]
pub fn ke_recycle_bin(_: &Path) -> Result<(), String> {
    Err("hanya didukung di Windows".into())
}
