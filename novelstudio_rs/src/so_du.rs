//! Số dư tài khoản của từng nhà cung cấp trả phí và nút Nạp tiền (trang Kết nối API).
//!
//! Tra ngày 16/12/2026:
//! - Meshy có API đọc số dư miễn phí: `GET /openapi/v2/balance` (https://docs.meshy.ai/api/v2/balance.md),
//!   trả `balance` (credit), `monthly_credits`, `permanent_credits`, `monthly_resets_at`.
//! - Kling có API miễn phí `GET /account/costs?start_time&end_time` (ms), trả các gói tài nguyên với
//!   `remaining_quantity`/`total_quantity`/`status`; số liệu trễ tới 12 giờ, nên gọi tối đa 1 lần/giây
//!   (https://kling.ai/document-api/api/assets/account-usage.md).
//! - Claude, Gemini và Google Cloud TTS KHÔNG có API đọc số dư cho khóa API thường (Claude: số dư chỉ xem ở
//!   https://platform.claude.com/settings/billing). Với các nhà cung cấp này app hiện SỐ DƯ ƯỚC TÍNH: số dư
//!   chủ dự án tự ghi (đọc trên trang của nhà cung cấp) trừ đi chi phí app đã ghi trong nhật ký sau lúc ghi.
//!
//! An toàn: chỉ GET tới đúng máy chủ chính thức (hoặc 127.0.0.1 khi test), không theo chuyển hướng, khóa
//! chỉ nằm trong header, không ghi log; lỗi không bao giờ chứa khóa. Không có thanh toán trong app: nút
//! Nạp tiền chỉ mở trang chính thức của nhà cung cấp trong trình duyệt.

use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::du_an;
use crate::loi::{KetQua, Loi};
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu};
use crate::{claude, gemini_anh, google_tts, kling, meshy};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Ngưỡng cảnh báo mặc định (USD) khi chủ dự án chưa đặt ngưỡng riêng.
pub const NGUONG_MAC_DINH_USD: f64 = 2.0;
/// Kling: cảnh báo khi phần còn lại của các gói đang dùng dưới tỉ lệ này.
const TI_LE_CANH_BAO_KLING: f64 = 0.2;
/// Kết quả hỏi số dư được giữ lại trong khoảng này để không gọi lại mỗi lần mở trang.
const GIU_KET_QUA: Duration = Duration::from_secs(600);
/// Bấm Làm mới liên tục vẫn cách nhau tối thiểu chừng này (Kling xin tối đa 1 lần/giây).
const CACH_TOI_THIEU: Duration = Duration::from_secs(5);

/// Trang nạp tiền chính thức của từng nhà cung cấp.
pub fn trang_nap(ncc: &str) -> Option<&'static str> {
    Some(match ncc {
        claude::NCC => "https://platform.claude.com/settings/billing",
        gemini_anh::NCC | google_tts::NCC => "https://console.cloud.google.com/billing",
        kling::NCC => "https://kling.ai/dev/pricing",
        meshy::NCC => "https://www.meshy.ai/pricing",
        _ => return None,
    })
}

/// Nhà cung cấp có API đọc số dư thật không.
pub fn co_api_so_du(ncc: &str) -> bool {
    matches!(ncc, kling::NCC | meshy::NCC)
}

// ------------------------------------------------------------------ Số dư tự ghi

/// Tệp số dư tự ghi: cạnh tệp khóa, ngoài thư mục dự án (mặc định C:/NovelStudio_local/so_du.json).
pub fn tep_so_du(cfg: &CauHinh) -> KetQua<PathBuf> {
    cfg.thu_muc_cuc_bo()
        .map(|d| d.join("so_du.json"))
        .ok_or_else(|| Loi::CauHinh("không xác định được thư mục máy cục bộ để ghi số dư".into()))
}

fn doc_tep(cfg: &CauHinh) -> Value {
    tep_so_du(cfg)
        .ok()
        .filter(|p| p.is_file())
        .and_then(|p| doc_json(&p).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn so_hop_le(x: f64, ten: &str) -> KetQua<f64> {
    if !x.is_finite() || !(0.0..=1_000_000.0).contains(&x) {
        return Err(Loi::CauHinh(format!(
            "{ten} phải là số từ 0 đến 1.000.000 USD"
        )));
    }
    Ok(x)
}

/// Ghi số dư chủ dự án đọc được trên trang của nhà cung cấp (và ngưỡng cảnh báo, nếu có).
/// Từ lúc này, app trừ dần chi phí đã ghi trong nhật ký để ra số dư ước tính.
pub fn ghi_so_du(
    cfg: &CauHinh,
    ncc: &str,
    so_du_usd: f64,
    nguong_usd: Option<f64>,
) -> KetQua<Value> {
    if trang_nap(ncc).is_none() {
        return Err(Loi::CauHinh(format!("không có nhà cung cấp '{ncc}'")));
    }
    let so_du = so_hop_le(so_du_usd, "số dư")?;
    let mut tep = doc_tep(cfg);
    let nguong = match nguong_usd {
        Some(n) => so_hop_le(n, "ngưỡng cảnh báo")?,
        None => tep[ncc]["nguong_usd"]
            .as_f64()
            .unwrap_or(NGUONG_MAC_DINH_USD),
    };
    let muc = json!({"so_du_usd": so_du, "nguong_usd": nguong, "luc": bay_gio_utc()});
    tep[ncc] = muc.clone();
    let p = tep_so_du(cfg)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    ghi_json_nguyen_tu(&p, &tep)?;
    Ok(muc)
}

/// Chi phí theo nhà cung cấp trên mọi truyện, chỉ tính sự kiện từ lúc `tu` (ISO UTC) trở đi.
fn chi_moi_truyen(cfg: &CauHinh, tu: Option<&str>) -> (BTreeMap<String, f64>, Vec<String>) {
    let mut tong = BTreeMap::new();
    let mut loi = vec![];
    for r in du_an::ds_du_an(cfg) {
        match r.and_then(|da| da.nhat_ky.doc().map(|n| (da.project_id.clone(), n))) {
            Ok((ma, n)) => {
                if n.hong {
                    loi.push(format!("nhật ký {ma} hỏng một phần"));
                }
                for (k, v) in chi_phi::chi_theo_nha_cung_cap(&n.su_kien, tu) {
                    *tong.entry(k).or_insert(0.0) += v;
                }
            }
            Err(e) => loi.push(e.to_string()),
        }
    }
    (tong, loi)
}

fn tron(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0 + 0.0
}

/// Số dư ước tính của nhà cung cấp không có API: số tự ghi trừ chi phí app ghi sau lúc ghi.
fn uoc_tinh(cfg: &CauHinh, ncc: &str, tep: &Value) -> Value {
    let m = &tep[ncc];
    let Some(goc) = m["so_du_usd"].as_f64() else {
        return json!({"loai": "uoc_tinh", "trang_thai": "chua_ghi",
            "ghi_chu": "Nhà cung cấp này không có API đọc số dư. Mở trang nạp tiền, xem số dư rồi ghi vào đây để app trừ dần."});
    };
    let luc = m["luc"].as_str();
    let (chi, loi) = chi_moi_truyen(cfg, luc);
    let da_chi = chi.get(ncc).copied().unwrap_or(0.0);
    let con = goc - da_chi;
    let nguong = m["nguong_usd"].as_f64().unwrap_or(NGUONG_MAC_DINH_USD);
    json!({"loai": "uoc_tinh", "trang_thai": if con <= 0.0 { "het" } else if con < nguong { "sap_het" } else { "du" },
        "so_du_ghi_usd": goc, "luc_ghi": luc, "da_chi_sau_khi_ghi_usd": tron(da_chi),
        "con_lai_usd": tron(con), "nguong_usd": nguong, "loi": loi,
        "ghi_chu": "Ước tính: số dư anh ghi trừ chi phí app đã ghi sau lúc đó. Dùng ở chỗ khác (web, app khác) thì không trừ được, nên thỉnh thoảng ghi lại số dư thật."})
}

// ------------------------------------------------------------------ Hỏi số dư thật

/// Bộ nhớ đệm theo nhà cung cấp: (lúc hỏi, hash khóa, phản hồi thô, lúc hỏi dạng chữ).
type MucDem = (Instant, String, Result<Value, String>, String);
static BO_NHO: Mutex<Option<HashMap<String, MucDem>>> = Mutex::new(None);

fn tac_tu(goc_url: &str) -> ureq::Agent {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut b = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(20)));
    if goc_url.starts_with("http://127.0.0.1:") {
        b = b.proxy(None);
    }
    ureq::Agent::from(b.build())
}

fn goi_get(goc_url: &str, duong: &str, khoa: &str) -> Result<Value, String> {
    let mut tl = tac_tu(goc_url)
        .get(format!("{goc_url}{duong}"))
        .header("authorization", &format!("Bearer {khoa}"))
        .header("content-type", "application/json")
        .call()
        .map_err(|e| format!("không kết nối được: {e}"))?;
    let ma = tl.status().as_u16();
    let than = tl
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("đọc phản hồi lỗi: {e}"))?;
    match ma {
        200 => serde_json::from_str(&than).map_err(|_| "phản hồi không phải JSON".to_string()),
        401 | 403 => Err(format!(
            "HTTP {ma}: khóa sai, hết hạn hoặc không có quyền xem số dư"
        )),
        429 => Err("HTTP 429: hỏi quá nhanh, thử lại sau ít phút".into()),
        _ => Err(format!("HTTP {ma}")),
    }
}

fn goc_url(bien_test: &str, chinh_thuc: &str, hop_le: fn(&str) -> bool) -> Result<String, String> {
    let u = std::env::var(bien_test).unwrap_or_else(|_| chinh_thuc.into());
    if hop_le(&u) {
        Ok(u)
    } else {
        Err(format!(
            "{bien_test} chỉ được là http://127.0.0.1:<cổng> (dùng để test)"
        ))
    }
}

/// Đọc phản hồi số dư Meshy. `usd_moi_credit` lấy từ bảng giá (ước lượng), `credit_moi_mo_hinh` để quy ra số nhân vật.
pub fn doc_meshy(
    v: &Value,
    usd_moi_credit: f64,
    credit_moi_mo_hinh: u64,
    nguong_usd: f64,
) -> Value {
    let Some(credit) = v["balance"].as_f64() else {
        return json!({"loai": "api", "trang_thai": "loi", "loi": "phản hồi Meshy thiếu balance"});
    };
    let usd = credit * usd_moi_credit;
    let moi = (credit_moi_mo_hinh + meshy::CREDIT_GAN_XUONG).max(1) as f64;
    json!({"loai": "api", "trang_thai": if credit <= 0.0 { "het" } else if usd < nguong_usd { "sap_het" } else { "du" },
        "con_lai": credit, "don_vi": "credit", "con_lai_usd": tron(usd), "nguong_usd": nguong_usd,
        "chi_tiet": {"credit_hang_thang": v["monthly_credits"], "credit_vinh_vien": v["permanent_credits"], "lam_moi_luc_ms": v["monthly_resets_at"]},
        "du_cho": format!("khoảng {} nhân vật 3D (đã gắn xương)", (credit / moi).floor()),
        "ghi_chu": "Số dư thật từ Meshy. Quy ra USD theo đơn giá trong bảng giá (ước lượng)."})
}

/// Đọc phản hồi `/account/costs` của Kling: cộng phần còn lại của các gói đang dùng (status online).
pub fn doc_kling(v: &Value) -> Value {
    if v["code"].as_i64() != Some(0) || !v["data"]["resource_pack_subscribe_infos"].is_array() {
        if v["code"].as_i64() == Some(0) {
            return json!({"loai": "api", "trang_thai": "loi", "loi": "phản hồi Kling không có danh sách gói tài nguyên"});
        }
        return json!({"loai": "api", "trang_thai": "loi",
            "loi": format!("Kling báo lỗi {}: {}", v["code"], v["message"].as_str().unwrap_or(""))});
    }
    let goi: Vec<&Value> = v["data"]["resource_pack_subscribe_infos"]
        .as_array()
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let dang_dung: Vec<&&Value> = goi.iter().filter(|g| g["status"] == "online").collect();
    let con: f64 = dang_dung
        .iter()
        .filter_map(|g| g["remaining_quantity"].as_f64())
        .sum();
    let tong: f64 = dang_dung
        .iter()
        .filter_map(|g| g["total_quantity"].as_f64())
        .sum();
    let trang_thai = if con <= 0.0 {
        "het"
    } else if tong > 0.0 && con < tong * TI_LE_CANH_BAO_KLING {
        "sap_het"
    } else {
        "du"
    };
    json!({"loai": "api", "trang_thai": trang_thai, "con_lai": tron(con), "tong": tron(tong), "don_vi": "đơn vị gói",
        "goi": goi.iter().map(|g| json!({"ten": g["resource_pack_name"], "con_lai": g["remaining_quantity"],
            "tong": g["total_quantity"], "trang_thai": g["status"], "het_han_ms": g["invalid_time"]})).collect::<Vec<_>>(),
        "ghi_chu": format!("Số dư thật từ Kling (trễ tới 12 giờ). Cảnh báo khi còn dưới {}% các gói đang dùng.", (TI_LE_CANH_BAO_KLING * 100.0) as u32)})
}

/// Hỏi máy chủ, trả phản hồi thô (đã kiểm HTTP 200 và JSON).
fn hoi_tho(ncc: &str, khoa: &str) -> Result<Value, String> {
    match ncc {
        meshy::NCC => goc_url(
            meshy::BIEN_URL_TEST,
            meshy::URL_CHINH_THUC,
            meshy::url_hop_le,
        )
        .and_then(|u| goi_get(&u, "/openapi/v2/balance", khoa)),
        _ => goc_url(
            kling::BIEN_URL_TEST,
            kling::URL_CHINH_THUC,
            kling::url_hop_le,
        )
        .and_then(|u| {
            let den = chrono::Utc::now().timestamp_millis();
            let tu = den - 365 * 24 * 3600 * 1000;
            goi_get(
                &u,
                &format!("/account/costs?start_time={tu}&end_time={den}"),
                khoa,
            )
        }),
    }
}

/// Diễn giải phản hồi thô theo cấu hình và ngưỡng HIỆN TẠI (đổi ngưỡng thì thấy ngay, không chờ hỏi lại).
fn dien_giai(cfg: &CauHinh, ncc: &str, tho: &Result<Value, String>, tep: &Value) -> Value {
    match tho {
        Err(e) => json!({"loai": "api", "trang_thai": "loi", "loi": e}),
        Ok(v) if ncc == meshy::NCC => {
            let model = crate::mo_hinh_3d::model(cfg);
            let g = &cfg.nha_cung_cap["nha_cung_cap"][ncc]["bang_gia"][&model];
            let usd_moi_credit = g["input_usd_moi_trieu"].as_f64().unwrap_or(0.02 * 1e6) / 1e6;
            let credit = g["credit_moi_mo_hinh"].as_u64().unwrap_or(30);
            let nguong = tep[ncc]["nguong_usd"]
                .as_f64()
                .unwrap_or(NGUONG_MAC_DINH_USD);
            doc_meshy(v, usd_moi_credit, credit, nguong)
        }
        Ok(v) => doc_kling(v),
    }
}

fn so_du_api(cfg: &CauHinh, ncc: &str, khoa: Option<String>, lam_moi: bool, tep: &Value) -> Value {
    let Some(khoa) = khoa else {
        return json!({"loai": "api", "trang_thai": "chua_co_khoa", "ghi_chu": "Dán khóa API để app tự đọc số dư."});
    };
    // Khóa đổi thì không dùng kết quả của khóa cũ (so bằng hash, không giữ khóa trong bộ nhớ đệm).
    let dau_khoa = crate::tien_ich::sha256_chuoi(&khoa);
    let mut bn = BO_NHO.lock().unwrap_or_else(|e| e.into_inner());
    let bn = bn.get_or_insert_with(HashMap::new);
    if let Some((luc, dk, tho, luc_hoi)) = bn.get(ncc)
        && *dk == dau_khoa
    {
        let tuoi = luc.elapsed();
        if tuoi < CACH_TOI_THIEU || (!lam_moi && tuoi < GIU_KET_QUA && tho.is_ok()) {
            let mut v = dien_giai(cfg, ncc, tho, tep);
            v["luc_hoi"] = json!(luc_hoi);
            return v;
        }
    }
    let tho = hoi_tho(ncc, &khoa);
    let luc_hoi = bay_gio_utc();
    let mut v = dien_giai(cfg, ncc, &tho, tep);
    v["luc_hoi"] = json!(luc_hoi);
    bn.insert(ncc.to_string(), (Instant::now(), dau_khoa, tho, luc_hoi));
    v
}

/// Số dư của mọi nhà cung cấp trong `ds` (mã, tên biến khóa). Meshy và Kling hỏi thật (miễn phí);
/// các nhà cung cấp còn lại là số dư ước tính. Mỗi mục có `trang_nap` để mở trang nạp tiền.
pub fn tat_ca(cfg: &CauHinh, ds: &[(&str, String)], lam_moi: bool) -> Value {
    let tep = doc_tep(cfg);
    let mut kq = serde_json::Map::new();
    for (ncc, bien) in ds {
        let mut v = if co_api_so_du(ncc) {
            so_du_api(cfg, ncc, cfg.doc_bi_mat(bien), lam_moi, &tep)
        } else {
            uoc_tinh(cfg, ncc, &tep)
        };
        v["trang_nap"] = json!(trang_nap(ncc));
        v["so_du_tu_ghi"] = tep[*ncc].clone();
        kq.insert(ncc.to_string(), v);
    }
    Value::Object(kq)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_meshy_quy_doi() {
        let v = json!({"balance": 70, "monthly_credits": 50, "permanent_credits": 20, "monthly_resets_at": null});
        let r = doc_meshy(&v, 0.02, 30, 2.0);
        assert_eq!(r["con_lai"], json!(70.0));
        assert_eq!(r["con_lai_usd"], json!(1.4));
        assert_eq!(r["trang_thai"], "sap_het");
        assert!(r["du_cho"].as_str().unwrap().contains("khoảng 2 "));
        assert_eq!(
            doc_meshy(&json!({"balance": 0}), 0.02, 30, 2.0)["trang_thai"],
            "het"
        );
        assert_eq!(
            doc_meshy(&json!({"balance": 1000}), 0.02, 30, 2.0)["trang_thai"],
            "du"
        );
        assert_eq!(doc_meshy(&json!({}), 0.02, 30, 2.0)["trang_thai"], "loi");
    }

    #[test]
    fn doc_kling_chi_tinh_goi_dang_dung() {
        let v = json!({"code": 0, "data": {"code": 0, "resource_pack_subscribe_infos": [
            {"resource_pack_name": "A", "total_quantity": 100.0, "remaining_quantity": 10.0, "status": "online"},
            {"resource_pack_name": "B", "total_quantity": 50.0, "remaining_quantity": 50.0, "status": "expired"}]}});
        let r = doc_kling(&v);
        assert_eq!(r["con_lai"], json!(10.0));
        assert_eq!(r["tong"], json!(100.0));
        assert_eq!(r["trang_thai"], "sap_het");
        assert_eq!(r["goi"].as_array().unwrap().len(), 2);
        assert_eq!(
            doc_kling(&json!({"code": 0, "data": {"resource_pack_subscribe_infos": []}}))["trang_thai"],
            "het"
        );
        // Phản hồi lạ: báo lỗi, không báo "hết tiền".
        assert_eq!(
            doc_kling(&json!({"code": 0, "data": {}}))["trang_thai"],
            "loi"
        );
        assert_eq!(doc_kling(&json!({"data": null}))["trang_thai"], "loi");
        assert_eq!(
            doc_kling(&json!({"code": 1201, "message": "x"}))["trang_thai"],
            "loi"
        );
    }

    #[test]
    fn moi_nha_cung_cap_co_trang_nap() {
        for n in [
            claude::NCC,
            gemini_anh::NCC,
            google_tts::NCC,
            kling::NCC,
            meshy::NCC,
        ] {
            assert!(trang_nap(n).unwrap().starts_with("https://"));
        }
        assert!(trang_nap("la").is_none());
    }
}
