//! Ghi thời điểm dựng exe (giây Unix) để app hiện "bản dựng lúc ..." cho anh biết đang chạy bản nào,
//! và gắn logo ComicTV làm biểu tượng file NovelStudio.exe khi dựng cho Windows.
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let giay = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    println!("cargo:rustc-env=NOVELSTUDIO_DUNG_LUC={giay}");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=tai_nguyen");
    gan_bieu_tuong();
}

/// Biên dịch tai_nguyen/novelstudio.rc bằng windres (mingw) rồi nối vào exe.
fn gan_bieu_tuong() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu")
    {
        return;
    }
    let goc = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let ra = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join("bieu_tuong.o");
    let windres = std::env::var("WINDRES").unwrap_or_else(|_| "x86_64-w64-mingw32-windres".into());
    let ok = Command::new(&windres)
        .current_dir(goc.join("tai_nguyen"))
        .args(["novelstudio.rc", "-O", "coff", "-o"])
        .arg(&ra)
        .status()
        .is_ok_and(|s| s.success());
    if ok {
        println!("cargo:rustc-link-arg-bins={}", ra.display());
    } else {
        println!("cargo:warning=không chạy được {windres}: exe sẽ không có biểu tượng logo");
    }
}
