//! Tiện ích dùng chung: thời gian, băm, slug, ghi file nguyên tử, JSON ổn định.

use crate::loi::{KetQua, Loi};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

/// RFC 3339 UTC, độ phân giải giây, hậu tố Z (giống bản Python).
pub fn bay_gio_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn doc_thoi_gian(s: &str) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(s).ok()
}

pub fn sha256_bytes(b: &[u8]) -> String {
    hex::encode(Sha256::digest(b))
}

pub fn sha256_chuoi(s: &str) -> String {
    sha256_bytes(s.as_bytes())
}

/// 'Lâm Phong' -> 'lam_phong'.
pub fn tao_slug(s: &str) -> String {
    let s = s.replace('đ', "d").replace('Đ', "D");
    let bo_dau: String = s
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .to_lowercase();
    let mut kq = String::new();
    let mut gach = false;
    for c in bo_dau.chars() {
        if c.is_ascii_alphanumeric() {
            kq.push(c);
            gach = false;
        } else if !gach {
            kq.push('_');
            gach = true;
        }
    }
    kq.trim_matches('_').to_string()
}

/// Tuần tự hóa ổn định: khóa sắp xếp, không khoảng trắng, giữ ký tự Unicode.
/// Khớp `json.dumps(sort_keys=True, separators=(',', ':'), ensure_ascii=False)` của bản Python
/// để nhật ký cũ vẫn kiểm băm được (serde_json::Map mặc định là BTreeMap nên khóa đã sắp xếp).
pub fn json_on_dinh(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).expect("Value luôn tuần tự hóa được")
}

pub fn doc_json(p: &Path) -> KetQua<Value> {
    let raw = fs::read(p)?;
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    serde_json::from_slice(raw).map_err(|e| Loi::CauHinh(format!("JSON hỏng {}: {e}", p.display())))
}

/// Ghi file tạm cùng thư mục -> fsync -> đổi tên. Không bao giờ để file đích dở dang.
pub fn ghi_byte_nguyen_tu(p: &Path, du_lieu: &[u8]) -> KetQua<()> {
    let thu_muc = p
        .parent()
        .ok_or_else(|| Loi::DuongDan(format!("không có thư mục cha: {}", p.display())))?;
    fs::create_dir_all(thu_muc)?;
    let mut tam = tempfile::Builder::new()
        .prefix(".tam_")
        .tempfile_in(thu_muc)?;
    tam.write_all(du_lieu)?;
    tam.as_file().sync_all()?;
    tam.persist(p).map_err(|e| Loi::Io(e.error))?;
    Ok(())
}

/// Ghi JSON (thụt lề 2, UTF-8) rồi đọc lại so byte (OneDrive từng cắt cụt file).
pub fn ghi_json_nguyen_tu(p: &Path, v: &Value) -> KetQua<()> {
    let du_lieu = serde_json::to_vec_pretty(v)?;
    ghi_byte_nguyen_tu(p, &du_lieu)?;
    if fs::read(p)? != du_lieu {
        return Err(Loi::Io(std::io::Error::other(format!(
            "ghi xong nhưng đọc lại không khớp: {}",
            p.display()
        ))));
    }
    Ok(())
}

pub fn ghi_van_ban_nguyen_tu(p: &Path, s: &str) -> KetQua<()> {
    ghi_byte_nguyen_tu(p, s.as_bytes())
}

/// Không bao giờ in bí mật: chỉ báo có/không và độ dài.
pub fn che_bi_mat(v: Option<&str>) -> String {
    match v {
        Some(s) if !s.is_empty() => format!("(đã đặt, {} ký tự)", s.chars().count()),
        _ => "(trống)".into(),
    }
}

/// Số hữu hạn, không âm (chặn NaN/vô cực).
pub fn la_so_khong_am(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_f64().is_some_and(|x| x.is_finite() && x >= 0.0),
        _ => false,
    }
}

pub fn so(v: &Value) -> Option<f64> {
    v.as_f64()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn slug_tieng_viet() {
        assert_eq!(tao_slug("Lâm Phong"), "lam_phong");
        assert_eq!(tao_slug("Đèn Lưu Ly!!"), "den_luu_ly");
        assert_eq!(tao_slug(""), "");
    }

    #[test]
    fn so_thuc_doc_lai_giu_nguyen() {
        // Tổng chi phí kiểu 1.2499449999999999: thiếu float_roundtrip thì đọc lại ra 1.249945,
        // băm bản ghi nhật ký lệch và nhật ký bị coi là hỏng.
        let v = json!({"usd": 0.1 + 0.2, "tong": 1.2499449999999999});
        let doc: Value = serde_json::from_slice(&json_on_dinh(&v)).unwrap();
        assert_eq!(json_on_dinh(&doc), json_on_dinh(&v));
    }

    #[test]
    fn json_on_dinh_sap_khoa_va_giu_unicode() {
        let v = json!({"b": 1, "a": "Đèn", "c": [true, null]});
        assert_eq!(
            String::from_utf8(json_on_dinh(&v)).unwrap(),
            r#"{"a":"Đèn","b":1,"c":[true,null]}"#
        );
    }

    #[test]
    fn ghi_nguyen_tu_tao_thu_muc() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a/b.json");
        ghi_json_nguyen_tu(&p, &json!({"x": 1})).unwrap();
        assert_eq!(doc_json(&p).unwrap()["x"], 1);
    }

    #[test]
    fn so_khong_am() {
        assert!(la_so_khong_am(&json!(0)));
        assert!(!la_so_khong_am(&json!(-1)));
        assert!(!la_so_khong_am(&json!("1")));
        assert!(!la_so_khong_am(&json!(true)));
    }
}
