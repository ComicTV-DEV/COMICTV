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

/// USD thật của một phản hồi. Khi có model dự phòng, Anthropic báo từng lượt trong `usage.iterations`
/// (lượt bị từ chối cũng có thể bị tính tiền): cộng từng lượt theo giá model của lượt đó.
/// Lượt nào không rõ model hoặc chưa có giá xác minh -> lỗi, khoản tạm giữ được giữ nguyên (fail-closed).
/// Haiku 5.5 tính giá cao hơn (5x) khi prompt vượt 100.000 token
/// (https://platform.claude.com/docs/en/about-claude/pricing, tra 11/12/2026). Bảng giá chỉ có mức thường,
/// nên quá ngưỡng thì không tính được -> lỗi (ước tính bị chặn, chi phí thật giữ nguyên khoản tạm giữ).
pub const NGUONG_PROMPT_DAI: u64 = 100_000;

pub fn kiem_bac_gia(model: &str, token_vao: u64) -> KetQua<()> {
    if model.starts_with("claude-haiku-5-5") && token_vao > NGUONG_PROMPT_DAI {
        return Err(Loi::GiaChuaXacMinh(format!(
            "prompt {token_vao} token vượt {NGUONG_PROMPT_DAI}: {model} tính giá bậc cao chưa có trong bảng giá"
        )));
    }
    Ok(())
}

fn tong_vao(usage: &Value) -> u64 {
    [
        "input_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
    ]
    .iter()
    .map(|k| usage[k].as_u64().unwrap_or(0))
    .sum()
}

/// Usage phải có đủ bộ đếm tính tiền (input/output là số nguyên không âm; bộ đếm cache nếu có cũng vậy).
/// Thiếu hoặc sai -> lỗi, để khoản tạm giữ không bị giải phóng bằng một con số tính thiếu.
fn kiem_usage_du(usage: &Value) -> KetQua<()> {
    for k in ["input_tokens", "output_tokens"] {
        if usage[k].as_u64().is_none() {
            return Err(Loi::GiaChuaXacMinh(format!("usage thiếu bộ đếm {k}")));
        }
    }
    for k in ["cache_creation_input_tokens", "cache_read_input_tokens"] {
        if !usage[k].is_null() && usage[k].as_u64().is_none() {
            return Err(Loi::GiaChuaXacMinh(format!(
                "usage có bộ đếm {k} không hợp lệ"
            )));
        }
    }
    Ok(())
}

pub fn usd_phan_hoi(nha_cung_cap: &Value, ncc: &str, model: &str, usage: &Value) -> KetQua<f64> {
    match usage["iterations"].as_array() {
        Some(luot) if luot.len() > 1 => luot.iter().try_fold(0.0, |tong, l| {
            let m = l["model"].as_str().ok_or_else(|| {
                Loi::GiaChuaXacMinh("một lượt trong usage.iterations không ghi model".into())
            })?;
            kiem_usage_du(l)?;
            kiem_bac_gia(m, tong_vao(l))?;
            Ok(tong + usd_tu_usage(bang_gia(nha_cung_cap, ncc, m)?, l))
        }),
        _ => {
            kiem_usage_du(usage)?;
            kiem_bac_gia(model, tong_vao(usage))?;
            Ok(usd_tu_usage(bang_gia(nha_cung_cap, ncc, model)?, usage))
        }
    }
}

pub fn uoc_tinh_token(so_ky_tu: usize, ky_tu_moi_token: f64) -> KetQua<u64> {
    if ky_tu_moi_token.is_nan() || ky_tu_moi_token <= 0.0 {
        return Err(Loi::GiaChuaXacMinh("thiếu hệ số ký tự/token".into()));
    }
    Ok((so_ky_tu as f64 / ky_tu_moi_token) as u64 + 1)
}

/// Tổng (đã chi, đang giữ) của mọi dự án KHÁC dự án `tru_ma`, để áp ngân sách API chung toàn máy.
/// Dự án không đọc được nhật ký -> lỗi (không đoán là 0).
pub fn tong_chi_du_an_khac(cfg: &crate::cau_hinh::CauHinh, tru_ma: &str) -> KetQua<(f64, f64)> {
    let mut tong = (0.0, 0.0);
    for da in crate::du_an::ds_du_an(cfg) {
        let da = da?;
        if da.project_id == tru_ma {
            continue;
        }
        let (c, g) = tong_chi_tu_nhat_ky(&da.nhat_ky.doc()?.su_kien);
        tong.0 += c;
        tong.1 += g;
    }
    Ok(tong)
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

/// Chi phí (đã chi thực tế + đang giữ chỗ) theo nhà cung cấp, chỉ tính sự kiện chi phí có `luc` từ `tu`
/// (chuỗi ISO UTC cùng dạng `bay_gio_utc`) trở đi. Nhà cung cấp lấy từ sự kiện `dispatch_intent` của job.
/// Dùng để trừ dần số dư ước tính của nhà cung cấp không có API đọc số dư.
pub fn chi_theo_nha_cung_cap(su_kien: &[Value], tu: Option<&str>) -> BTreeMap<String, f64> {
    let mut ncc_cua_job: BTreeMap<String, String> = BTreeMap::new();
    for e in su_kien {
        if e["loai"] == "dispatch_intent"
            && let (Some(j), Some(n)) =
                (e["job_id"].as_str(), e["du_lieu"]["nha_cung_cap"].as_str())
        {
            ncc_cua_job.insert(j.to_string(), n.to_string());
        }
    }
    // Một lượt gửi (job, lần thử) thuộc về mốc theo lúc GỬI (chi phí dự kiến được ghi ngay trước khi gửi),
    // không theo lúc ghi chi phí thực tế: lượt gửi trước mốc đã nằm trong số dư anh đọc được.
    let khoa = |e: &Value| {
        (
            e["job_id"].as_str().unwrap_or_default().to_string(),
            e["du_lieu"]["lan_thu"].as_i64().unwrap_or(0),
        )
    };
    let mut luc_gui: BTreeMap<(String, i64), String> = BTreeMap::new();
    for e in su_kien {
        if matches!(
            e["loai"].as_str(),
            Some("chi_phi_du_kien" | "chi_phi_thuc_te")
        ) {
            let l = e["luc"].as_str().unwrap_or_default().to_string();
            let cu = luc_gui.entry(khoa(e)).or_insert_with(|| l.clone());
            if e["loai"] == "chi_phi_du_kien" || l < *cu {
                *cu = l;
            }
        }
    }
    let mut theo_ncc: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for e in su_kien {
        if !matches!(
            e["loai"].as_str(),
            Some("chi_phi_du_kien" | "chi_phi_thuc_te")
        ) {
            continue;
        }
        let sau_moc = tu.is_none_or(|t| luc_gui.get(&khoa(e)).is_some_and(|l| l.as_str() >= t));
        if !sau_moc {
            continue;
        }
        if let Some(n) = e["job_id"].as_str().and_then(|j| ncc_cua_job.get(j)) {
            theo_ncc.entry(n.clone()).or_default().push(e.clone());
        }
    }
    theo_ncc
        .into_iter()
        .map(|(n, ds)| {
            let (c, g) = tong_chi_tu_nhat_ky(&ds);
            (n, c + g)
        })
        .collect()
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
    fn cong_ca_luot_bi_tu_choi_khi_co_du_phong() {
        let g = |i: f64, o: f64| json!({"input_usd_moi_trieu": i, "output_usd_moi_trieu": o, "da_xac_minh": true});
        let ncc =
            json!({"nha_cung_cap": {"a": {"bang_gia": {"m1": g(2.0, 10.0), "m2": g(1.0, 5.0)}}}});
        let mot = json!({"input_tokens": 1_000_000, "output_tokens": 0});
        assert_eq!(usd_phan_hoi(&ncc, "a", "m1", &mot).unwrap(), 2.0);
        let hai = json!({"input_tokens": 1_000_000, "output_tokens": 0, "iterations": [
            {"type": "message", "model": "m1", "input_tokens": 1_000_000, "output_tokens": 100_000},
            {"type": "fallback_message", "model": "m2", "input_tokens": 1_000_000, "output_tokens": 0}]});
        assert_eq!(usd_phan_hoi(&ncc, "a", "m2", &hai).unwrap(), 4.0);
        let la = json!({"iterations": [{"model": "m1"}, {"model": "m9"}]});
        assert!(usd_phan_hoi(&ncc, "a", "m1", &la).is_err());
        let ncc_h = json!({"nha_cung_cap": {"a": {"bang_gia": {"claude-haiku-5-5": g(0.1, 0.5)}}}});
        let dai =
            json!({"input_tokens": 90_000, "cache_read_input_tokens": 20_000, "output_tokens": 0});
        assert!(usd_phan_hoi(&ncc_h, "a", "claude-haiku-5-5", &dai).is_err());
        let thieu = json!({"iterations": [{"model": "m1"}, {"input_tokens": 1}]});
        assert!(usd_phan_hoi(&ncc, "a", "m1", &thieu).is_err());
        // Thiếu bộ đếm tính tiền -> không tính (giữ khoản tạm giữ), không coi là 0.
        assert!(usd_phan_hoi(&ncc, "a", "m1", &json!({"input_tokens": 5})).is_err());
        let sai = json!({"input_tokens": 5, "output_tokens": 1, "cache_read_input_tokens": "x"});
        assert!(usd_phan_hoi(&ncc, "a", "m1", &sai).is_err());
    }

    #[test]
    fn chi_phi_chua_ro_van_giu_cho() {
        let sk = vec![
            json!({"loai": "chi_phi_du_kien", "job_id": "j", "du_lieu": {"lan_thu": 1, "usd": 0.5}}),
            json!({"loai": "chi_phi_thuc_te", "job_id": "j", "du_lieu": {"lan_thu": 1, "usd": null}}),
        ];
        assert_eq!(tong_chi_tu_nhat_ky(&sk), (0.0, 0.5));
    }
    #[test]
    fn chi_theo_nha_cung_cap_tu_moc() {
        let sk = vec![
            json!({"loai": "dispatch_intent", "job_id": "a", "du_lieu": {"nha_cung_cap": "anthropic"}}),
            json!({"loai": "dispatch_intent", "job_id": "b", "du_lieu": {"nha_cung_cap": "gemini_anh"}}),
            json!({"loai": "chi_phi_du_kien", "job_id": "a", "luc": "2026-12-01T00:00:00Z", "du_lieu": {"lan_thu": 1, "usd": 0.5}}),
            json!({"loai": "chi_phi_thuc_te", "job_id": "a", "luc": "2026-12-01T00:00:05Z", "du_lieu": {"lan_thu": 1, "usd": 0.3}}),
            json!({"loai": "chi_phi_du_kien", "job_id": "a", "luc": "2026-12-10T00:00:00Z", "du_lieu": {"lan_thu": 2, "usd": 0.7}}),
            json!({"loai": "chi_phi_du_kien", "job_id": "b", "luc": "2026-12-10T00:00:00Z", "du_lieu": {"lan_thu": 1, "usd": 0.2}}),
            json!({"loai": "chi_phi_thuc_te", "job_id": "b", "luc": "2026-12-10T00:00:01Z", "du_lieu": {"lan_thu": 1, "usd": 0.1}}),
        ];
        let tat_ca = chi_theo_nha_cung_cap(&sk, None);
        assert!((tat_ca["anthropic"] - 1.0).abs() < 1e-9);
        assert!((tat_ca["gemini_anh"] - 0.1).abs() < 1e-9);
        let tu = chi_theo_nha_cung_cap(&sk, Some("2026-12-05T00:00:00Z"));
        assert!((tu["anthropic"] - 0.7).abs() < 1e-9);
        assert!((tu["gemini_anh"] - 0.1).abs() < 1e-9);
        // Gửi trước mốc, chi phí thực tế ghi sau mốc: đã nằm trong số dư đọc được, không trừ lại.
        let tu = chi_theo_nha_cung_cap(&sk, Some("2026-12-10T00:00:00Z"));
        assert!((tu["gemini_anh"] - 0.1).abs() < 1e-9);
        let tu = chi_theo_nha_cung_cap(&sk, Some("2026-12-10T00:00:01Z"));
        assert!(!tu.contains_key("gemini_anh"), "{tu:?}");
    }
}
