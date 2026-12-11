//! Đối soát, quyết định retry, Retry-After — fail-closed. Không tự đặt số lần thử hay hạn chót.

use crate::tien_ich::{bay_gio_utc, doc_thoi_gian};
use serde_json::{Value, json};

pub const PRESENT: &str = "PRESENT";
pub const ABSENT_FINAL: &str = "ABSENT_FINAL";
pub const UNKNOWN: &str = "UNKNOWN";

#[derive(Debug, Clone)]
pub struct KetQuaDoiSoat {
    pub trang_thai: &'static str,
    pub phan_hoi: Option<Value>,
    pub bang_chung: Value,
    pub ghi_chu: String,
}

impl KetQuaDoiSoat {
    pub fn khong_ro(ghi_chu: impl Into<String>) -> Self {
        Self {
            trang_thai: UNKNOWN,
            phan_hoi: None,
            bang_chung: json!({}),
            ghi_chu: ghi_chu.into(),
        }
    }
    pub fn to_json(&self) -> Value {
        json!({"trang_thai": self.trang_thai, "bang_chung": self.bang_chung, "ghi_chu": self.ghi_chu})
    }
}

/// ABSENT_FINAL chỉ khi đủ: nguồn có thẩm quyền, bằng chứng bền vững, loại trừ chấp nhận muộn.
pub fn danh_gia_vang_mat(bc: &Value, nguon_hop_le: &[&str]) -> (&'static str, Vec<String>) {
    let mut thieu = vec![];
    if !bc["nguon_tham_quyen"]
        .as_str()
        .is_some_and(|n| nguon_hop_le.contains(&n))
    {
        thieu.push("nguồn không có thẩm quyền".to_string());
    }
    if !bc["ma_tham_chieu_ben_vung"]
        .as_str()
        .is_some_and(|s| !s.is_empty())
    {
        thieu.push("thiếu bằng chứng bền vững".into());
    }
    if bc["loai_tru_chap_nhan_muon"] != json!(true) {
        thieu.push("chưa loại trừ khả năng request muộn được chấp nhận".into());
    }
    (
        if thieu.is_empty() {
            ABSENT_FINAL
        } else {
            UNKNOWN
        },
        thieu,
    )
}

fn so_nguyen_duong(v: &Value) -> Option<i64> {
    v.as_i64().filter(|x| *x > 0).filter(|_| !v.is_boolean())
}

pub fn chinh_sach_retry_hop_le(cs: &Value) -> (bool, String) {
    let r = &cs["retry"];
    if r["trang_thai"] != "DA_CHOT" {
        return (false, "CHINH_SACH_RETRY_CHUA_CHOT".into());
    }
    for k in ["so_lan_toi_da", "han_chot_giay"] {
        if so_nguyen_duong(&r[k]).is_none() {
            return (
                false,
                format!("CHINH_SACH_RETRY_THIEU_{}", k.to_uppercase()),
            );
        }
    }
    (true, "OK".into())
}

pub fn quyet_dinh_retry(
    kq: &KetQuaDoiSoat,
    ma_phe_duyet: Option<&str>,
    cs: &Value,
    lan_da_dung: i64,
) -> (&'static str, String) {
    if kq.trang_thai == UNKNOWN {
        return ("outcome_unknown", "KHONG_DU_BANG_CHUNG_VANG_MAT".into());
    }
    if kq.trang_thai != ABSENT_FINAL {
        return ("blocked_review", "KHONG_PHAI_ABSENT_FINAL".into());
    }
    if ma_phe_duyet.is_none_or(str::is_empty) {
        return ("blocked_review", "THIEU_UY_QUYEN_RETRY".into());
    }
    let (ok, ma) = chinh_sach_retry_hop_le(cs);
    if !ok {
        return ("blocked_review", ma);
    }
    if lan_da_dung >= cs["retry"]["so_lan_toi_da"].as_i64().unwrap_or(0) {
        return ("blocked_review", "HET_SO_LAN_THU".into());
    }
    ("retry_wait", "DUOC_PHEP".into())
}

/// Số giây chờ hợp lệ, hoặc None. Hỗ trợ số giây và HTTP-date.
pub fn doc_retry_after(v: Option<&str>, bay_gio: Option<&str>) -> Option<i64> {
    let s = v?.trim();
    if s.is_empty() {
        return None;
    }
    if s.bytes().all(|b| b.is_ascii_digit()) {
        return s.parse().ok();
    }
    let t = chrono::DateTime::parse_from_rfc2822(s).ok()?;
    let hien_tai = doc_thoi_gian(bay_gio.unwrap_or(&bay_gio_utc()))?;
    Some((t - hien_tai).num_seconds().max(0))
}

pub fn quyet_dinh_429(
    retry_after: Option<&str>,
    cs: &Value,
) -> (&'static str, String, Option<i64>) {
    let Some(giay) = doc_retry_after(retry_after, None) else {
        return ("blocked_review", "RETRY_AFTER_THIEU_HOAC_SAI".into(), None);
    };
    let (ok, ma) = chinh_sach_retry_hop_le(cs);
    if !ok {
        return ("blocked_review", ma, Some(giay));
    }
    if giay > cs["retry"]["han_chot_giay"].as_i64().unwrap_or(0) {
        return ("blocked_review", "VUOT_HAN_CHOT".into(), Some(giay));
    }
    ("retry_wait", "RETRY_AFTER_HOP_LE".into(), Some(giay))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bang_chung_yeu_la_unknown() {
        let bc = json!({"nguon_tham_quyen": "x", "ma_tham_chieu_ben_vung": "r", "loai_tru_chap_nhan_muon": false});
        assert_eq!(danh_gia_vang_mat(&bc, &["x"]).0, UNKNOWN);
        let bc = json!({"nguon_tham_quyen": "x", "ma_tham_chieu_ben_vung": "r", "loai_tru_chap_nhan_muon": true});
        assert_eq!(danh_gia_vang_mat(&bc, &["x"]).0, ABSENT_FINAL);
    }

    #[test]
    fn chinh_sach_chua_chot_chan_retry() {
        let cs = json!({"retry": {"trang_thai": "CHUA_CHOT", "so_lan_toi_da": null}});
        let kq = KetQuaDoiSoat {
            trang_thai: ABSENT_FINAL,
            phan_hoi: None,
            bang_chung: json!({}),
            ghi_chu: String::new(),
        };
        assert_eq!(
            quyet_dinh_retry(&kq, Some("pd"), &cs, 1).0,
            "blocked_review"
        );
        assert_eq!(quyet_dinh_429(None, &cs).1, "RETRY_AFTER_THIEU_HOAC_SAI");
        assert_eq!(quyet_dinh_429(Some("30"), &cs).0, "blocked_review");
        let cs =
            json!({"retry": {"trang_thai": "DA_CHOT", "so_lan_toi_da": 2, "han_chot_giay": 600}});
        assert_eq!(quyet_dinh_429(Some("30"), &cs).0, "retry_wait");
        assert_eq!(
            quyet_dinh_retry(&kq, Some("pd"), &cs, 2).1,
            "HET_SO_LAN_THU"
        );
    }

    #[test]
    fn retry_after_ngay_http() {
        assert_eq!(
            doc_retry_after(
                Some("Wed, 21 Oct 2026 07:28:30 GMT"),
                Some("2026-10-21T07:28:00Z")
            ),
            Some(30)
        );
        assert_eq!(doc_retry_after(Some("-5"), None), None);
    }
}
