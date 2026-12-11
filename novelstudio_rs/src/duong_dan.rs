//! An toàn đường dẫn: mọi đường dẫn nghiệp vụ là TƯƠNG ĐỐI kiểu 'a/b/c' và phải nằm trong thư mục gốc.
//!
//! Chặn: '..', đường dẫn tuyệt đối, ổ đĩa, UNC, tên thiết bị Windows, ':' (luồng dữ liệu ẩn),
//! symlink/junction (Rust coi junction là symlink). Placeholder OneDrive không phải liên kết nên được phép.

use crate::loi::{KetQua, Loi};
use crate::tien_ich::ghi_byte_nguyen_tu;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const DO_DAI_TOI_DA: usize = 400;

fn la_ten_thiet_bi(ten: &str) -> bool {
    let goc = ten.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(
        goc.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ((goc.starts_with("COM") || goc.starts_with("LPT"))
        && goc.len() == 4
        && goc.as_bytes()[3].is_ascii_digit())
}

/// Kiểm tra từ vựng. Trả danh sách lỗi (rỗng = hợp lệ).
pub fn loi_tuong_doi(rel: &str) -> Vec<String> {
    let mut loi = Vec::new();
    if rel.is_empty() {
        return vec!["đường dẫn rỗng".into()];
    }
    if rel.chars().count() > DO_DAI_TOI_DA {
        loi.push(format!("dài quá {DO_DAI_TOI_DA} ký tự"));
    }
    if rel.contains('\\') {
        loi.push("dùng dấu '\\' - chỉ chấp nhận '/'".into());
    }
    if rel.starts_with('/') {
        loi.push("đường dẫn tuyệt đối hoặc UNC".into());
    }
    if rel.contains(':') {
        loi.push("chứa ':' (ổ đĩa / luồng dữ liệu ẩn)".into());
    }
    if rel
        .chars()
        .any(|c| (c as u32) < 0x20 || "<>\"|?*".contains(c))
    {
        loi.push("chứa ký tự điều khiển hoặc ký tự cấm".into());
    }
    for phan in rel.split('/') {
        if phan.is_empty() || phan == "." || phan == ".." {
            loi.push("thành phần rỗng/'.'/'..'".into());
            break;
        }
        if phan.ends_with('.') || phan.ends_with(' ') {
            loi.push(format!(
                "thành phần '{phan}' kết thúc bằng dấu chấm/khoảng trắng"
            ));
        }
        if la_ten_thiet_bi(phan) {
            loi.push(format!("tên thiết bị Windows '{phan}'"));
        }
    }
    loi
}

fn la_lien_ket(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

fn chuan_goc(goc: &Path) -> KetQua<PathBuf> {
    dunce_canon(goc)
        .map_err(|e| Loi::DuongDan(format!("không mở được thư mục gốc {}: {e}", goc.display())))
}

/// canonicalize nhưng bỏ tiền tố \\?\ trên Windows để so sánh và hiển thị dễ đọc.
pub fn dunce_canon(p: &Path) -> std::io::Result<PathBuf> {
    let c = fs::canonicalize(p)?;
    #[cfg(windows)]
    {
        let s = c.to_string_lossy();
        if let Some(r) = s.strip_prefix(r"\\?\") {
            if !r.starts_with("UNC\\") {
                return Ok(PathBuf::from(r));
            }
        }
    }
    Ok(c)
}

/// Đường dẫn tuyệt đối an toàn bên trong `goc`.
pub fn giai_quyet(goc: &Path, rel: &str, phai_ton_tai: bool) -> KetQua<PathBuf> {
    let loi = loi_tuong_doi(rel);
    if !loi.is_empty() {
        return Err(Loi::DuongDan(format!("'{rel}': {}", loi.join("; "))));
    }
    let goc_that = chuan_goc(goc)?;
    let mut hien_tai = goc_that.clone();
    for phan in rel.split('/') {
        hien_tai.push(phan);
        if la_lien_ket(&hien_tai) {
            return Err(Loi::DuongDan(format!("'{rel}' đi qua symlink/junction")));
        }
    }
    if hien_tai.exists() {
        let that = dunce_canon(&hien_tai)?;
        if !that.starts_with(&goc_that) {
            return Err(Loi::DuongDan(format!("'{rel}' thoát khỏi thư mục gốc")));
        }
    } else if phai_ton_tai {
        return Err(Loi::DuongDan(format!("không tồn tại: {rel}")));
    }
    Ok(hien_tai)
}

/// Tuyệt đối -> tương đối dạng '/', kiểm tra nằm trong gốc.
pub fn tuong_doi_hoa(goc: &Path, tuyet_doi: &Path) -> KetQua<String> {
    let goc_that = chuan_goc(goc)?;
    let that = dunce_canon(tuyet_doi)?;
    let r = that
        .strip_prefix(&goc_that)
        .map_err(|_| Loi::DuongDan(format!("nằm ngoài thư mục gốc: {}", tuyet_doi.display())))?;
    Ok(r.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/"))
}

pub struct BamTep {
    pub sha256: String,
    pub size: u64,
    pub noi_dung: Option<Vec<u8>>,
}

/// Băm SHA-256 + kích thước từ chính handle đã mở; kiểm lại đường dẫn thật sau khi đọc.
pub fn bam_tep(goc: &Path, rel: &str, giu_noi_dung: bool) -> KetQua<BamTep> {
    let p = giai_quyet(goc, rel, true)?;
    let md = fs::symlink_metadata(&p)?;
    if !md.is_file() {
        return Err(Loi::DuongDan(format!("không phải file thường: {rel}")));
    }
    let mut f = fs::File::open(&p)?;
    let mut h = Sha256::new();
    let mut n = 0u64;
    let mut giu = Vec::new();
    let mut khoi = vec![0u8; 1 << 20];
    loop {
        let k = f.read(&mut khoi)?;
        if k == 0 {
            break;
        }
        h.update(&khoi[..k]);
        n += k as u64;
        if giu_noi_dung {
            giu.extend_from_slice(&khoi[..k]);
        }
    }
    if !dunce_canon(&p)?.starts_with(chuan_goc(goc)?) {
        return Err(Loi::DuongDan(format!(
            "đường dẫn thoát khỏi gốc sau khi đọc: {rel}"
        )));
    }
    Ok(BamTep {
        sha256: hex::encode(h.finalize()),
        size: n,
        noi_dung: giu_noi_dung.then_some(giu),
    })
}

pub fn doc_tep(goc: &Path, rel: &str) -> KetQua<(Vec<u8>, String, u64)> {
    let b = bam_tep(goc, rel, true)?;
    Ok((b.noi_dung.unwrap_or_default(), b.sha256, b.size))
}

pub fn ghi_tep(goc: &Path, rel: &str, du_lieu: &[u8]) -> KetQua<PathBuf> {
    let p = giai_quyet(goc, rel, false)?;
    ghi_byte_nguyen_tu(&p, du_lieu)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tu_choi_duong_dan_nguy_hiem() {
        for xau in [
            "../a",
            "/etc/x",
            "C:/x",
            "a\\b",
            "a/../b",
            "CON",
            "a/nul.txt",
            "a:b",
            "a/",
            "x/ten. ",
        ] {
            assert!(!loi_tuong_doi(xau).is_empty(), "phải từ chối {xau}");
        }
        assert!(loi_tuong_doi("01_tai_lieu_goc/chuong/chuong_00001.txt").is_empty());
        assert!(loi_tuong_doi("console/a.txt").is_empty());
    }

    #[test]
    fn ghi_va_bam() {
        let d = tempfile::tempdir().unwrap();
        ghi_tep(d.path(), "x/y.txt", "Đèn".as_bytes()).unwrap();
        let b = bam_tep(d.path(), "x/y.txt", true).unwrap();
        assert_eq!(b.size, 5);
        assert_eq!(b.sha256, crate::tien_ich::sha256_chuoi("Đèn"));
        assert!(giai_quyet(d.path(), "x/khong_co.txt", true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn chan_symlink() {
        let d = tempfile::tempdir().unwrap();
        let ngoai = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(ngoai.path(), d.path().join("lk")).unwrap();
        assert!(giai_quyet(d.path(), "lk/a.txt", false).is_err());
    }
}
