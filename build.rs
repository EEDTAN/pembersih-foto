// Ikon dan keterangan file .exe (terlihat di Explorer).
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("ikon.ico").set("FileDescription", "Pengelompok Foto per Orang").set("ProductName", "Pengelompok Foto");
        r.compile().expect("ikon .exe gagal dipasang");
    }
    println!("cargo:rerun-if-changed=ikon.ico");
}
