//! Máy trạng thái job, tái dựng từ nhật ký. Cạnh và điều kiện giữ đúng như bản Python.
//!
//! Quy tắc cứng: dispatching chỉ sau dispatch_intent đã ghi bền; KHÔNG có cạnh outcome_unknown -> gửi lại;
//! rời blocked_review/recovery_review cần phê duyệt người; retry cần ABSENT_FINAL + phê duyệt + chính sách đã chốt.

use crate::loi::{KetQua, Loi};
use serde_json::Value;
use std::collections::BTreeMap;

pub const KET_THUC: [&str; 4] = ["accepted", "cancelled", "failed_content", "failed_service"];
const CAN_NGUOI_DUYET: [&str; 2] = ["blocked_review", "recovery_review"];

pub fn cac_canh(tu: &str) -> Option<&'static [&'static str]> {
    Some(match tu {
        "queued" => &["preparing", "cancelled", "blocked_review"],
        "preparing" => &[
            "dispatch_intent",
            "failed_content",
            "blocked_review",
            "cancelled",
        ],
        "dispatch_intent" => &[
            "dispatching",
            "cancel_requested",
            "blocked_review",
            "recovery_review",
        ],
        "dispatching" => &[
            "response_saved",
            "retry_wait",
            "outcome_unknown",
            "failed_service",
            "failed_content",
            "blocked_review",
            "recovery_review",
        ],
        "response_saved" => &["validating", "blocked_review", "recovery_review"],
        "validating" => &["merged", "failed_content", "blocked_review"],
        "merged" => &["qa_pending", "accepted", "blocked_review"],
        "qa_pending" => &["accepted", "failed_content", "blocked_review"],
        "outcome_unknown" => &["reconciling", "blocked_review", "recovery_review"],
        "reconciling" => &[
            "response_saved",
            "retry_wait",
            "outcome_unknown",
            "blocked_review",
            "cancelled",
            "recovery_review",
        ],
        "retry_wait" => &["dispatch_intent", "blocked_review", "cancelled"],
        "cancel_requested" => &["reconciling", "recovery_review"],
        "blocked_review" => &["queued", "reconciling", "cancelled"],
        "recovery_review" => &["blocked_review", "reconciling", "cancelled"],
        "accepted" | "cancelled" | "failed_content" | "failed_service" => &[],
        _ => return None,
    })
}

fn co(nc: &Value, k: &str) -> bool {
    match nc.get(k) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        _ => true,
    }
}

pub fn kiem_chuyen(tu: &str, den: &str, nc: &Value) -> KetQua<()> {
    let e = |m: String| Err(Loi::ChuyenTrangThai(m));
    let Some(canh) = cac_canh(tu) else {
        return e(format!("trạng thái lạ: {tu}"));
    };
    if cac_canh(den).is_none() {
        return e(format!("trạng thái lạ: {den}"));
    }
    if KET_THUC.contains(&tu) {
        return e(format!("job đã kết thúc ({tu}), không hồi sinh sang {den}"));
    }
    if !canh.contains(&den) {
        return e(format!("không có cạnh {tu} -> {den}"));
    }
    if den == "dispatching" && !co(nc, "intent_seq_da_ghi") {
        return e("chưa ghi bền dispatch_intent, cấm gửi".into());
    }
    if CAN_NGUOI_DUYET.contains(&tu) && !co(nc, "ma_phe_duyet") {
        return e(format!("rời {tu} cần phê duyệt của người (ma_phe_duyet)"));
    }
    if tu == "reconciling" {
        let kq = nc.get("ket_qua_doi_soat").and_then(Value::as_str);
        if den == "response_saved" && kq != Some("PRESENT") {
            return e("reconciling -> response_saved cần kết quả PRESENT".into());
        }
        if (den == "retry_wait" || den == "cancelled") && kq != Some("ABSENT_FINAL") {
            return e(format!(
                "reconciling -> {den} cần ABSENT_FINAL có bằng chứng"
            ));
        }
        if den == "retry_wait"
            && !(co(nc, "ma_phe_duyet_retry") && co(nc, "chinh_sach_retry_hop_le"))
        {
            return e("retry_wait cần phê duyệt retry + chính sách retry đã chốt".into());
        }
    }
    // Chỉ HTTP 429 có Retry-After hợp lệ (máy chủ xác nhận CHƯA xử lý) mới đi thẳng sang chờ gửi lại.
    if tu == "dispatching"
        && den == "retry_wait"
        && !(nc.get("ma_429").and_then(Value::as_str) == Some("RETRY_AFTER_HOP_LE")
            && co(nc, "chinh_sach_retry_hop_le")
            && co(nc, "gui_lai_sau"))
    {
        return e("dispatching -> retry_wait chỉ cho 429 có Retry-After hợp lệ + chính sách retry đã chốt".into());
    }
    if tu == "retry_wait" && den == "dispatch_intent" && !co(nc, "chinh_sach_retry_hop_le") {
        return e("gửi lại cần chính sách retry đã chốt".into());
    }
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct Job {
    pub job_id: String,
    pub trang_thai: String,
    pub thong_tin: Value,
    pub lan_thu: i64,
    pub intent_seq: Option<u64>,
    pub phan_hoi: Option<(String, String)>,
    pub so_chuyen: usize,
    pub van_de: Vec<String>,
}

pub fn tai_dung_jobs(su_kien: &[Value]) -> BTreeMap<String, Job> {
    let mut jobs: BTreeMap<String, Job> = BTreeMap::new();
    for e in su_kien {
        let Some(jid) = e["job_id"].as_str() else {
            continue;
        };
        let d = &e["du_lieu"];
        let seq = e["seq"].as_u64().unwrap_or_default();
        match e["loai"].as_str().unwrap_or_default() {
            "tao_cong_viec" => {
                let j = jobs.entry(jid.into()).or_default();
                j.job_id = jid.into();
                j.thong_tin = d.clone();
                j.trang_thai = "queued".into();
                j.so_chuyen = 1;
            }
            loai => {
                let Some(j) = jobs.get_mut(jid) else { continue };
                match loai {
                    "chuyen_trang_thai" => {
                        let tu = d["tu"].as_str().unwrap_or_default();
                        let den = d["den"].as_str().unwrap_or_default();
                        if tu != j.trang_thai {
                            j.van_de.push(format!(
                                "seq {seq}: ghi tu={tu} nhưng trạng thái đang là {}",
                                j.trang_thai
                            ));
                            j.trang_thai = "recovery_review".into();
                            continue;
                        }
                        let nc = d.get("ngu_canh").cloned().unwrap_or(Value::Null);
                        if let Err(l) = kiem_chuyen(tu, den, &nc) {
                            j.van_de.push(format!("seq {seq}: {l}"));
                            j.trang_thai = "recovery_review".into();
                            continue;
                        }
                        j.trang_thai = den.into();
                        j.so_chuyen += 1;
                    }
                    "dispatch_intent" => {
                        j.lan_thu = d["lan_thu"].as_i64().unwrap_or_default();
                        j.intent_seq = Some(seq);
                    }
                    "phan_hoi_da_luu" => {
                        j.phan_hoi = Some((
                            d["duong_dan"].as_str().unwrap_or_default().into(),
                            d["sha256"].as_str().unwrap_or_default().into(),
                        ));
                    }
                    _ => {}
                }
            }
        }
    }
    jobs
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn khong_co_canh_gui_lai_tu_unknown() {
        assert!(kiem_chuyen("outcome_unknown", "dispatch_intent", &json!({})).is_err());
        assert!(
            kiem_chuyen(
                "outcome_unknown",
                "dispatching",
                &json!({"intent_seq_da_ghi": 1})
            )
            .is_err()
        );
    }

    #[test]
    fn dispatching_can_intent_va_ket_thuc_khong_hoi_sinh() {
        assert!(kiem_chuyen("dispatch_intent", "dispatching", &json!({})).is_err());
        assert!(
            kiem_chuyen(
                "dispatch_intent",
                "dispatching",
                &json!({"intent_seq_da_ghi": 3})
            )
            .is_ok()
        );
        assert!(kiem_chuyen("accepted", "queued", &json!({})).is_err());
    }

    #[test]
    fn roi_review_can_phe_duyet_va_retry_can_chinh_sach() {
        assert!(kiem_chuyen("blocked_review", "queued", &json!({})).is_err());
        assert!(kiem_chuyen("blocked_review", "queued", &json!({"ma_phe_duyet": "pd_1"})).is_ok());
        assert!(
            kiem_chuyen(
                "reconciling",
                "retry_wait",
                &json!({"ket_qua_doi_soat": "ABSENT_FINAL"})
            )
            .is_err()
        );
        assert!(
            kiem_chuyen(
                "reconciling",
                "response_saved",
                &json!({"ket_qua_doi_soat": "UNKNOWN"})
            )
            .is_err()
        );
        assert!(kiem_chuyen("retry_wait", "dispatch_intent", &json!({})).is_err());
    }
}
