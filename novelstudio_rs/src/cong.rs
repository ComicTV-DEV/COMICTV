//! Các cổng kiểm soát — TÁCH BIỆT và FAIL-CLOSED. Thiếu dữ liệu / sai / lỗi bất kỳ => KHÔNG đạt.
//! Đầu ra giả lập không bao giờ được phát hành. AI không tự cấp quyền, tự đặt ngưỡng hay tự duyệt.

use crate::cau_hinh::kiem_tra_trang_thai_cong;
use crate::tien_ich::{bay_gio_utc, doc_thoi_gian, la_so_khong_am};
use serde::Serialize;
use serde_json::Value;

pub const HANH_DONG_QUYEN: [&str; 6] = [
    "phan_tich_noi_bo",
    "tao_tai_san_noi_bo",
    "dung_giong",
    "dung_anh_tham_chieu",
    "phat_hanh_cong_khai",
    "kiem_tien",
];
pub const PHAM_VI_DUYET: [&str; 7] = [
    "qc",
    "phat_hanh",
    "retry",
    "go_chan",
    "thay_doi_canon",
    "uy_quyen_phat_hanh",
    "duyet_shot",
];
const NGUOI_CAM: [&str; 5] = ["ai:", "he_thong", "claude", "codex", "gia_lap"];

#[derive(Debug, Clone, Serialize)]
pub struct KetQuaCong {
    pub cong: String,
    pub dat: bool,
    pub ly_do: Vec<String>,
}

impl KetQuaCong {
    fn tu(cong: &str, ly_do: Vec<String>) -> Self {
        Self {
            cong: cong.into(),
            dat: ly_do.is_empty(),
            ly_do,
        }
    }
}

fn cong_hong(cong: &Value) -> Vec<String> {
    kiem_tra_trang_thai_cong(cong, None)
        .into_iter()
        .map(|x| format!("trạng thái cổng không hợp lệ: {x}"))
        .collect()
}

pub fn cong_ket_noi_ngoai(cong: &Value, ncc: &str, co_phi: bool) -> KetQuaCong {
    let loi = cong_hong(cong);
    if !loi.is_empty() {
        return KetQuaCong::tu("ket_noi_ngoai", loi);
    }
    let mut ly_do = vec![];
    if cong["EXTERNAL_API"] != "CONNECTED" {
        ly_do.push(format!("EXTERNAL_API = {}", cong["EXTERNAL_API"]));
    }
    if !cong["nha_cung_cap_duoc_phep"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x == ncc))
    {
        ly_do.push(format!("'{ncc}' không nằm trong nha_cung_cap_duoc_phep"));
    }
    if co_phi
        && !cong["MVP_EXTERNAL_API_BUDGET_USD"]
            .as_f64()
            .is_some_and(|x| x > 0.0)
    {
        ly_do.push(format!(
            "MVP_EXTERNAL_API_BUDGET_USD = {}",
            cong["MVP_EXTERNAL_API_BUDGET_USD"]
        ));
    }
    KetQuaCong::tu("ket_noi_ngoai", ly_do)
}

/// Kiểm hợp đồng hồ sơ quyền (00_quan_ly/quyen_su_dung.json). Trả lỗi đầu tiên tìm thấy.
pub fn loi_ho_so_quyen(q: &Value) -> Option<String> {
    let m = q.as_object()?;
    let truong = [
        "phien_ban_hop_dong",
        "project_id",
        "phien_ban",
        "trang_thai",
        "pham_vi",
        "bang_chung",
        "nguoi_xac_nhan",
        "xac_nhan_luc",
        "het_han",
        "ghi_chu",
    ];
    if let Some(k) = truong.iter().find(|k| !m.contains_key(**k)) {
        return Some(format!("thiếu trường '{k}'"));
    }
    if let Some(k) = m.keys().find(|k| !truong.contains(&k.as_str())) {
        return Some(format!("trường lạ '{k}'"));
    }
    if q["phien_ban_hop_dong"] != "2.0"
        || !q["project_id"]
            .as_str()
            .is_some_and(crate::du_an::la_ma_du_an)
        || !q["phien_ban"].is_i64()
    {
        return Some("sai phiên bản hợp đồng / mã dự án / phiên bản".into());
    }
    if !["CHUA_RO", "DA_UY_QUYEN", "HAN_CHE", "TU_CHOI", "HET_HAN"]
        .contains(&q["trang_thai"].as_str().unwrap_or(""))
    {
        return Some("trang_thai không hợp lệ".into());
    }
    if !q["pham_vi"].as_array().is_some_and(|a| {
        a.iter()
            .all(|x| x.as_str().is_some_and(|s| HANH_DONG_QUYEN.contains(&s)))
    }) {
        return Some("pham_vi không hợp lệ".into());
    }
    let Some(bc) = q["bang_chung"].as_array() else {
        return Some("bang_chung phải là mảng".into());
    };
    for b in bc {
        let ok = b["ma_bang_chung"].as_str().is_some_and(|s| !s.is_empty())
            && b["project_id"]
                .as_str()
                .is_some_and(crate::du_an::la_ma_du_an)
            && [
                "hop_dong_chuyen_the",
                "giay_phep",
                "tu_xac_nhan_chu_du_an",
                "khac",
            ]
            .contains(&b["loai"].as_str().unwrap_or(""))
            && ["CHO_XAC_MINH", "DA_XAC_MINH", "BI_TU_CHOI"]
                .contains(&b["trang_thai"].as_str().unwrap_or(""));
        if !ok {
            return Some("bằng chứng sai cấu trúc".into());
        }
    }
    for k in ["xac_nhan_luc", "het_han"] {
        if !q[k].is_null() && q[k].as_str().and_then(doc_thoi_gian).is_none() {
            return Some(format!("{k} không phải thời gian RFC 3339"));
        }
    }
    None
}

pub fn cong_quyen(
    q: Option<&Value>,
    project_id: &str,
    hanh_dong: &str,
    bay_gio: Option<&str>,
) -> KetQuaCong {
    let c = "quyen";
    if !HANH_DONG_QUYEN.contains(&hanh_dong) {
        return KetQuaCong::tu(c, vec![format!("hành động lạ: {hanh_dong}")]);
    }
    let Some(q) = q else {
        return KetQuaCong::tu(c, vec!["không có hồ sơ quyền sử dụng".into()]);
    };
    if let Some(l) =
        loi_ho_so_quyen(q).or_else(|| (!q.is_object()).then(|| "không phải object".into()))
    {
        return KetQuaCong::tu(c, vec![format!("hồ sơ quyền sai hợp đồng: {l}")]);
    }
    let mut ly_do = vec![];
    if q["project_id"] != project_id {
        ly_do.push(format!(
            "hồ sơ quyền thuộc dự án khác ({})",
            q["project_id"]
        ));
    }
    if q["trang_thai"] != "DA_UY_QUYEN" {
        ly_do.push(format!("trạng thái quyền = {}", q["trang_thai"]));
    }
    if !q["pham_vi"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x == hanh_dong))
    {
        ly_do.push(format!("phạm vi không gồm '{hanh_dong}'"));
    }
    let bc = q["bang_chung"].as_array().cloned().unwrap_or_default();
    if !bc
        .iter()
        .any(|b| b["trang_thai"] == "DA_XAC_MINH" && b["project_id"] == project_id)
    {
        ly_do.push("không có bằng chứng đã xác minh thuộc đúng dự án".into());
    }
    let mut ma: Vec<&str> = bc
        .iter()
        .filter_map(|b| b["ma_bang_chung"].as_str())
        .collect();
    let n = ma.len();
    ma.sort();
    ma.dedup();
    if ma.len() != n {
        ly_do.push("trùng mã bằng chứng".into());
    }
    if !q["nguoi_xac_nhan"].as_str().is_some_and(|s| !s.is_empty()) {
        ly_do.push("thiếu người xác nhận".into());
    }
    if let Some(hh) = q["het_han"].as_str().and_then(doc_thoi_gian) {
        let bg = bay_gio.map(String::from).unwrap_or_else(bay_gio_utc);
        if doc_thoi_gian(&bg).is_some_and(|t| hh <= t) {
            ly_do.push("quyền đã hết hạn".into());
        }
    }
    KetQuaCong::tu(c, ly_do)
}

pub fn cong_chi_phi(
    uoc_tinh: &Value,
    cong: &Value,
    ngan_sach_du_an: f64,
    da_dung: f64,
    da_dung_toan_cuc: f64,
) -> KetQuaCong {
    let c = "chi_phi";
    if !la_so_khong_am(uoc_tinh) {
        return KetQuaCong::tu(c, vec!["không có ước tính chi phí hợp lệ".into()]);
    }
    let loi = cong_hong(cong);
    if !loi.is_empty() {
        return KetQuaCong::tu(c, loi);
    }
    let u = uoc_tinh.as_f64().unwrap_or(f64::INFINITY);
    let toan_cuc = cong["MVP_EXTERNAL_API_BUDGET_USD"].as_f64().unwrap_or(0.0);
    let tran = cong["tran_chi_phi_moi_cong_viec_usd"]
        .as_f64()
        .unwrap_or(0.0);
    let mut ly_do = vec![];
    if toan_cuc <= 0.0 {
        ly_do.push(format!("ngân sách API ngoài = USD {toan_cuc}"));
    }
    if tran <= 0.0 || u > tran {
        ly_do.push(format!(
            "vượt trần mỗi công việc (ước {u:.4} > trần {tran})"
        ));
    }
    // Ngân sách chung tính trên mọi dự án; ngân sách dự án tính trên riêng dự án này.
    let con_lai = (toan_cuc - da_dung_toan_cuc).min(ngan_sach_du_an - da_dung);
    if u > con_lai {
        ly_do.push(format!(
            "vượt ngân sách còn lại (ước {u:.4} > còn {con_lai:.4})"
        ));
    }
    KetQuaCong::tu(c, ly_do)
}

pub fn nguoi_hop_le(nguoi: &str) -> bool {
    let n = nguoi.trim().to_lowercase();
    n.chars().count() >= 2 && !NGUOI_CAM.iter().any(|c| n.starts_with(c))
}

pub fn loi_phe_duyet(pd: &Value) -> Option<String> {
    let ok = pd["ma_phe_duyet"].as_str().is_some_and(|s| !s.is_empty())
        && pd["project_id"]
            .as_str()
            .is_some_and(crate::du_an::la_ma_du_an)
        && pd["doi_tuong"].as_str().is_some_and(|s| !s.is_empty())
        && pd["sha256_doi_tuong"]
            .as_str()
            .is_some_and(|s| s.len() == 64)
        && PHAM_VI_DUYET.contains(&pd["pham_vi"].as_str().unwrap_or(""))
        && pd["nguoi_duyet"].as_str().is_some_and(nguoi_hop_le)
        && pd["luc"].as_str().and_then(doc_thoi_gian).is_some();
    (!ok).then(|| "phê duyệt sai hợp đồng (người duyệt phải là con người)".into())
}

pub fn cong_phe_duyet(
    pd: Option<&Value>,
    project_id: &str,
    doi_tuong: &str,
    sha: &str,
    pham_vi: &str,
) -> KetQuaCong {
    let c = "phe_duyet";
    let Some(pd) = pd else {
        return KetQuaCong::tu(c, vec!["chưa có phê duyệt của người".into()]);
    };
    if let Some(l) = loi_phe_duyet(pd) {
        return KetQuaCong::tu(c, vec![l]);
    }
    let mut ly_do = vec![];
    if pd["project_id"] != project_id {
        ly_do.push("phê duyệt thuộc dự án khác".into());
    }
    if pd["doi_tuong"] != doi_tuong {
        ly_do.push("phê duyệt cho đối tượng khác".into());
    }
    if pd["sha256_doi_tuong"] != sha {
        ly_do.push("đối tượng đã thay đổi sau khi duyệt (hash khác)".into());
    }
    if pd["pham_vi"] != pham_vi {
        ly_do.push(format!(
            "phạm vi duyệt là {}, cần '{pham_vi}'",
            pd["pham_vi"]
        ));
    }
    KetQuaCong::tu(c, ly_do)
}

pub fn cong_qc(
    phieu_loi: &[Value],
    diem: Option<f64>,
    chinh_sach: &Value,
    nguoi_da_duyet_qc: bool,
) -> KetQuaCong {
    let mut ly_do = vec![];
    for p in phieu_loi {
        if p["trang_thai"] == "MO" && (p["muc_do"] == "P0" || p["muc_do"] == "P1") {
            ly_do.push(format!(
                "lỗi {} mở: {}",
                p["muc_do"].as_str().unwrap_or(""),
                p["mo_ta"].as_str().unwrap_or("")
            ));
        }
    }
    let qc = &chinh_sach["qc_noi_dung"];
    let nguong = if qc["trang_thai"] == "DA_CHOT" {
        qc["nguong_diem"].as_f64()
    } else {
        None
    };
    if !nguoi_da_duyet_qc {
        match (nguong, diem) {
            (None, _) => {
                ly_do.push("ngưỡng QC chưa được chủ dự án chốt và chưa có người duyệt".into())
            }
            (Some(n), Some(d)) if d >= n => {}
            (Some(n), d) => ly_do.push(format!("điểm QC {d:?} < ngưỡng {n}")),
        }
    }
    KetQuaCong::tu("qc", ly_do)
}

pub fn cong_phat_hanh(cong: &Value, cac_cong: &[&KetQuaCong], nguon_tao: &str) -> KetQuaCong {
    let mut ly_do = cong_hong(cong);
    // Đóng mặc định: chỉ nhãn "that" mới qua; "gia_lap", "khong_ro" hay nhãn lạ đều chặn.
    if nguon_tao != "that" {
        ly_do.push(format!(
            "nguồn video là '{nguon_tao}', chưa phải sản phẩm thật - không phát hành"
        ));
    }
    if cong["STAGING_PILOT"] != "AUTHORIZED" {
        ly_do.push(format!("STAGING_PILOT = {}", cong["STAGING_PILOT"]));
    }
    for k in cac_cong {
        if !k.dat {
            ly_do.push(format!("cổng {} chưa đạt", k.cong));
        }
    }
    KetQuaCong::tu("phat_hanh", ly_do)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cau_hinh::cong_dong_hoan_toan;
    use serde_json::json;

    fn quyen_tot() -> Value {
        json!({"phien_ban_hop_dong": "2.0", "project_id": "NV001", "phien_ban": 1, "trang_thai": "DA_UY_QUYEN",
            "pham_vi": ["phan_tich_noi_bo"], "bang_chung": [{"ma_bang_chung": "BC1", "project_id": "NV001",
            "loai": "tu_xac_nhan_chu_du_an", "mo_ta": "", "tep": null, "sha256_tep": null, "trang_thai": "DA_XAC_MINH"}],
            "nguoi_xac_nhan": "Trí", "xac_nhan_luc": "2026-12-11T00:00:00Z", "het_han": null, "ghi_chu": ""})
    }

    #[test]
    fn cong_dong_chan_ket_noi_va_chi_phi() {
        let c = cong_dong_hoan_toan();
        assert!(!cong_ket_noi_ngoai(&c, "anthropic", true).dat);
        assert!(!cong_chi_phi(&json!(0.01), &c, 5.0, 0.0, 0.0).dat);
        assert!(!cong_chi_phi(&json!(f64::NAN), &c, 5.0, 0.0, 0.0).dat);
    }

    #[test]
    fn ngan_sach_chung_tinh_ca_du_an_khac() {
        let mut c = cong_dong_hoan_toan();
        c["EXTERNAL_API"] = json!("CONNECTED");
        c["nha_cung_cap_duoc_phep"] = json!(["anthropic"]);
        c["MVP_EXTERNAL_API_BUDGET_USD"] = json!(1.0);
        c["tran_chi_phi_moi_cong_viec_usd"] = json!(0.5);
        c["lich_su"]
            .as_array_mut()
            .unwrap()
            .push(json!({"viec": "mo-api", "nguoi": "Chu Du An",
            "nha_cung_cap": "anthropic", "ngan_sach_usd": 1.0, "tran_moi_job_usd": 0.5}));
        assert!(cong_hong(&c).is_empty(), "{:?}", cong_hong(&c));
        assert!(cong_chi_phi(&json!(0.3), &c, 5.0, 0.0, 0.6).dat);
        assert!(!cong_chi_phi(&json!(0.3), &c, 5.0, 0.0, 0.8).dat);
    }

    #[test]
    fn quyen_mac_dinh_chua_ro_bi_chan_va_ho_so_tot_dat() {
        assert!(!cong_quyen(None, "NV001", "phan_tich_noi_bo", None).dat);
        let q = quyen_tot();
        assert!(cong_quyen(Some(&q), "NV001", "phan_tich_noi_bo", None).dat);
        assert!(!cong_quyen(Some(&q), "NV001", "phat_hanh_cong_khai", None).dat);
        assert!(!cong_quyen(Some(&q), "NV002", "phan_tich_noi_bo", None).dat);
        let mut h = q.clone();
        h["het_han"] = json!("2026-01-01T00:00:00Z");
        assert!(!cong_quyen(Some(&h), "NV001", "phan_tich_noi_bo", None).dat);
        let mut la = q;
        la["truong_la"] = json!(1);
        assert!(!cong_quyen(Some(&la), "NV001", "phan_tich_noi_bo", None).dat);
    }

    #[test]
    fn ai_khong_tu_duyet_va_gia_lap_khong_phat_hanh() {
        assert!(!nguoi_hop_le("claude"));
        assert!(!nguoi_hop_le("AI:bot"));
        assert!(nguoi_hop_le("Trí"));
        let dat = KetQuaCong {
            cong: "x".into(),
            dat: true,
            ly_do: vec![],
        };
        assert!(!cong_phat_hanh(&cong_dong_hoan_toan(), &[&dat], "gia_lap").dat);
    }

    #[test]
    fn phat_hanh_chi_nhan_nguon_that() {
        let mut c = cong_dong_hoan_toan();
        c["STAGING_PILOT"] = json!("AUTHORIZED");
        let dat = KetQuaCong {
            cong: "x".into(),
            dat: true,
            ly_do: vec![],
        };
        let co_ly_do_nguon = |n: &str| {
            cong_phat_hanh(&c, &[&dat], n)
                .ly_do
                .iter()
                .any(|l| l.contains("nguồn"))
        };
        // Nguồn không rõ hay nhãn lạ: chặn như giả lập (trước đây lọt qua).
        assert!(co_ly_do_nguon("khong_ro"));
        assert!(co_ly_do_nguon(""));
        assert!(co_ly_do_nguon("gia_lap"));
        assert!(!co_ly_do_nguon("that"));
    }

    #[test]
    fn qc_chua_chot_can_nguoi() {
        let cs = json!({"qc_noi_dung": {"trang_thai": "CHUA_CHOT"}});
        assert!(!cong_qc(&[], Some(9.0), &cs, false).dat);
        assert!(cong_qc(&[], None, &cs, true).dat);
        let p0 = json!({"trang_thai": "MO", "muc_do": "P0", "mo_ta": "hỏng"});
        assert!(!cong_qc(&[p0], None, &cs, true).dat);
    }
}
