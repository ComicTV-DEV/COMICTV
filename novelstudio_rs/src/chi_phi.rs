//! Ước tính và sổ cái chi phí. Giá lấy từ nha_cung_cap.json; giá thiếu hoặc chưa xác minh -> chặn.

use crate::loi::{KetQua, Loi};
use serde_json::Value;
use std::collections::BTreeMap;

pub fn bang_gia<'a>(nha_cung_cap: &'a Value, ncc: &str, model: &str) -> KetQua<&'a Value> {
    let n = nha_cung_cap["nha_cung_cap"]
        .get(ncc)
        .ok_or_else(|| Loi::GiaChuaXacMinh(format!("không có nhà cung cấp '{ncc}'")))?;
    let g = n["bang_gia"]
        .get(model)
        .ok_or_else(|| Loi::GiaChuaXacMinh(format!("chưa có giá cho {ncc}/{model}")))?;
    if g["da_xac_minh"] != Value::Bool(true) {
        return Err(Loi::GiaChuaXacMinh(format!(
            "giá {ncc}/{model} chưa được xác minh (nguồn: {})",
            g["nguon"]
        )));
    }
    Ok(g)
}

/// USD theo giá mỗi triệu token. Giá cache thiếu -> tính cận trên an toàn.
pub fn usd_token(gia: &Value, vao: u64, ra: u64, cache_ghi: u64, cache_doc: u64) -> f64 {
    let gv = gia["input_usd_moi_trieu"].as_f64().unwrap_or(f64::NAN);
    let gr = gia["output_usd_moi_trieu"].as_f64().unwrap_or(f64::NAN);
    let gcg = gia["cache_ghi_usd_moi_trieu"].as_f64().unwrap_or(gv * 1.25);
    let gcd = gia["cache_doc_usd_moi_trieu"].as_f64().unwrap_or(gv);
    let usd =
        (vao as f64 * gv + ra as f64 * gr + cache_ghi as f64 * gcg + cache_doc as f64 * gcd) / 1e6;
    (usd * 1e6).round() / 1e6
}

pub fn usd_tu_usage(gia: &Value, usage: &Value) -> f64 {
    let n = |k: &str| usage[k].as_u64().unwrap_or(0);
    usd_token(
        gia,
        n("input_tokens"),
        n("output_tokens"),
        n("cache_creation_input_tokens"),
        n("cache_read_input_tokens"),
    )
}

pub fn uoc_tinh_token(so_ky_tu: usize, ky_tu_moi_token: f64) -> KetQua<u64> {
    if ky_tu_moi_token.is_nan() || ky_tu_moi_token <= 0.0 {
        return Err(Loi::GiaChuaXacMinh("thiếu hệ số ký tự/token".into()));
    }
    Ok((so_ky_tu as f64 / ky_tu_moi_token) as u64 + 1)
}

/// (đã chi thực tế, đang giữ chỗ chưa quyết toán) theo USD.
pub fn tong_chi_tu_nhat_ky(su_kien: &[Value]) -> (f64, f64) {
    let mut du_kien = BTreeMap::new();
    let mut thuc_te = BTreeMap::new();
    for e in su_kien {
        let khoa = (
            e["job_id"].as_str().unwrap_or_default().to_string(),
            e["du_lieu"]["lan_thu"].as_i64().unwrap_or(0),
        );
        let usd = e["du_lieu"]["usd"].as_f64();
        match e["loai"].as_str() {
            Some("chi_phi_du_kien") => {
                du_kien.insert(khoa, usd.unwrap_or(0.0));
            }
            // Chi phí thực tế chưa tính được (usd = null, vd. giá chưa xác minh) KHÔNG giải phóng
            // khoản tạm giữ: ngân sách vẫn tính số dự kiến cho tới khi đối soát xong (fail-closed).
            Some("chi_phi_thuc_te") => {
                if let Some(v) = usd {
                    thuc_te.insert(khoa, v);
                }
            }
            _ => {}
        }
    }
    let da_chi: f64 = thuc_te.values().sum();
    let giu: f64 = du_kien
        .iter()
        .filter(|(k, _)| !thuc_te.contains_key(*k))
        .map(|(_, v)| v)
        .sum();
    (da_chi, giu)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn gia_chua_xac_minh_bi_chan() {
        let ncc = json!({"nha_cung_cap": {"a": {"bang_gia": {"m": {"da_xac_minh": false, "nguon": "x"}}}}});
        assert!(bang_gia(&ncc, "a", "m").is_err());
        assert!(bang_gia(&ncc, "a", "khac").is_err());
    }

    #[test]
    fn tinh_usd_va_giu_cho() {
        let g = json!({"input_usd_moi_trieu": 2.0, "output_usd_moi_trieu": 10.0});
        assert_eq!(usd_token(&g, 1_000_000, 100_000, 0, 0), 3.0);
        let sk = vec![
            json!({"loai": "chi_phi_du_kien", "job_id": "j", "du_lieu": {"lan_thu": 1, "usd": 0.5}}),
            json!({"loai": "chi_phi_du_kien", "job_id": "j", "du_lieu": {"lan_thu": 2, "usd": 0.5}}),
            json!({"loai": "chi_phi_thuc_te", "job_id": "j", "du_lieu": {"lan_thu": 1, "usd": 0.3}}),
        ];
        assert_eq!(tong_chi_tu_nhat_ky(&sk), (0.3, 0.5));
    }

    #[test]
    fn chi_phi_chua_ro_van_giu_cho() {
        let sk = vec![
            json!({"loai": "chi_phi_du_kien", "job_id": "j", "du_lieu": {"lan_thu": 1, "usd": 0.5}}),
            json!({"loai": "chi_phi_thuc_te", "job_id": "j", "du_lieu": {"lan_thu": 1, "usd": null}}),
        ];
        assert_eq!(tong_chi_tu_nhat_ky(&sk), (0.0, 0.5));
    }
}
