//! QA bằng AI thị giác (giai đoạn 3): Claude xem khung hình của từng shot, so với Character Bible,
//! ảnh tham chiếu nhân vật và khối điện ảnh, rồi báo lỗi THẤY ĐƯỢC (sai mặt, sai trang phục, sai ánh
//! sáng, bố cục lệch, mất liên tục), mỗi lỗi có vị trí trong khung và cách sửa.
//!
//! - TỐN TIỀN: chỉ chạy khi cổng `anthropic` mở, giá model đã xác minh và đủ ngân sách, qua cùng bộ điều
//!   phối (ước tính, tạm giữ, nhật ký) như các bước Claude khác. Cổng đóng thì báo lỗi, không giả lập:
//!   một "đánh giá hình" giả sẽ gây hiểu lầm.
//! - Ảnh chỉ ghi trong request dưới dạng đường dẫn + sha256; bộ chuyển đổi đọc ảnh lúc gửi. Ảnh không đổi
//!   thì chạy lại dùng kết quả cũ, không trả tiền lần hai.
//! - Kết quả là GỢI Ý cho người duyệt: hiện cạnh từng shot trong QA, không tự hạ điểm máy và không thay
//!   phê duyệt của người.

use crate::bible_phim;
use crate::buoc_claude::{
    bo_dieu_phoi, cau_hinh_buoc, chay_job, chuoi, doi_tuong, dung_claude, uoc_tinh_usd,
};
use crate::cau_hinh::CauHinh;
use crate::claude::NCC;
use crate::dieu_phoi::GiaiDoan;
use crate::du_an::DuAn;
use crate::hinh_anh;
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::CAC_BUOC;
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, sha256_bytes, tao_slug};
use crate::trang_thai::Job;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const THU_MUC: &str = "13_kiem_dinh_video/thi_giac";
pub const REL_TONG_HOP: &str = "13_kiem_dinh_video/tap01_qa_thi_giac.json";
const GIAI_DOAN: &str = "qa_thi_giac";
/// Tiêu chí AI chấm được từ một khung hình tĩnh (chuyển động, vật lý cần hình động: không chấm).
pub const TIEU_CHI_AI: [&str; 6] = [
    "hinh_anh",
    "anh_sang",
    "bo_cuc",
    "camera",
    "continuity",
    "cam_xuc",
];
const MUC_DO: [&str; 4] = ["P0", "P1", "P2", "P3"];
/// Tối đa ảnh tham chiếu gửi kèm một shot (cùng khung hình là 3 ảnh).
const THAM_CHIEU_TOI_DA: usize = 2;

const HE_THONG: &str = "Bạn là giám sát hình ảnh (QA) của một hãng phim hoạt hình. Ảnh 1 là khung hình của một shot. \
Các ảnh sau (nếu có) là ảnh tham chiếu nhân vật, tên ghi trong lời nhắc. So khung hình với mô tả shot, khối điện ảnh \
(cỡ cảnh, góc máy, ống kính, ánh sáng, bố cục) và Character Bible. Chỉ báo lỗi NHÌN THẤY trong ảnh: sai khuôn mặt, kiểu tóc, \
trang phục, màu sắc so với Bible; ánh sáng hoặc thời điểm sai; cỡ cảnh hoặc góc máy khác khối điện ảnh; bố cục lệch; \
chi tiết vô lý; cảm xúc nhân vật không khớp. Không đoán chuyển động hay vật lý (ảnh tĩnh). Mỗi lỗi ghi vị trí trong khung \
(ví dụ: góc trái trên, mặt nhân vật giữa khung), mức độ P0 (hỏng shot) đến P3 (nhỏ) và cách sửa cụ thể. \
Ảnh đúng thì để danh sách lỗi rỗng, không bịa lỗi. Trả lời bằng tiếng Việt.";

fn cau_hinh(cfg: &CauHinh) -> crate::buoc_claude::CauHinhBuoc {
    let mut c = cau_hinh_buoc(cfg, "qa_thi_giac", "claude-haiku-5-5", "low");
    c.max_tokens = cfg.chung["qa_thi_giac"]["max_tokens"]
        .as_u64()
        .unwrap_or(4000);
    c
}

fn schema() -> Value {
    let liet_ke = |ds: &[&str]| json!({"type": "string", "enum": ds});
    doi_tuong(json!({
        "tom_tat": chuoi(),
        "loi": {"type": "array", "items": doi_tuong(json!({
            "tieu_chi": liet_ke(&TIEU_CHI_AI), "muc_do": liet_ke(&MUC_DO),
            "vi_tri": chuoi(), "mo_ta": chuoi(), "de_xuat_sua": chuoi()}))}
    }))
}

fn kiem(ph: &Value) -> Result<(), Vec<String>> {
    let mut loi = vec![];
    if !ph["tom_tat"].is_string() {
        loi.push("thiếu tom_tat".to_string());
    }
    match ph["loi"].as_array() {
        None => loi.push("thiếu danh sách loi".into()),
        Some(ds) => {
            for (i, l) in ds.iter().enumerate() {
                if !l["tieu_chi"]
                    .as_str()
                    .is_some_and(|t| TIEU_CHI_AI.contains(&t))
                {
                    loi.push(format!("lỗi {i}: tieu_chi lạ {}", l["tieu_chi"]));
                }
                if !l["muc_do"].as_str().is_some_and(|t| MUC_DO.contains(&t)) {
                    loi.push(format!("lỗi {i}: muc_do lạ {}", l["muc_do"]));
                }
                if l["mo_ta"].as_str().is_none_or(|t| t.trim().is_empty()) {
                    loi.push(format!("lỗi {i}: thiếu mo_ta"));
                }
            }
        }
    }
    if loi.is_empty() { Ok(()) } else { Err(loi) }
}

fn rel_tho(ma: &str) -> String {
    format!("{THU_MUC}/claude/{}.json", tao_slug(ma))
}

pub fn rel_shot(ma: &str) -> String {
    format!("{THU_MUC}/{}.json", tao_slug(ma))
}

struct GiaiDoanThiGiac;

impl GiaiDoan for GiaiDoanThiGiac {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        kiem(ph).map(|_| ph.clone())
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let rel = rel_tho(job.thong_tin["muc"].as_str().unwrap_or("x"));
        ghi_json_nguyen_tu(&da.p(&rel)?, kq)?;
        Ok(json!({"tep": rel}))
    }
}

fn khoi_anh(rel: &str, sha: &str) -> Value {
    json!({"type": "image", "source": {"type": "tep_du_an", "tep": rel, "sha256": sha}})
}

/// (mã shot, sha256 khung hình, request) cho mọi shot có hình ở bước 5.
fn yeu_cau(cfg: &CauHinh, da: &DuAn) -> KetQua<Vec<(String, String, String, Value)>> {
    let kb = doc_json(&da.p(CAC_BUOC[3].moc)?)
        .map_err(|_| Loi::DuAn("chưa có kịch bản (bước 4)".into()))?;
    let anh = hinh_anh::anh_theo_shot(da).map_err(|_| {
        Loi::DuAn("chưa có hình của các shot (bước 5): chạy bước 5 trước khi kiểm hình".into())
    })?;
    let mut nv_bible: BTreeMap<String, Value> = BTreeMap::new();
    for (ma, b) in bible_phim::dung(cfg, da)? {
        if ma == "nhan_vat" {
            for n in b["nhan_vat"].as_array().into_iter().flatten() {
                if let Some(t) = n["ten"].as_str() {
                    nv_bible.insert(t.trim().to_string(), n.clone());
                }
            }
        }
    }
    let tham_chieu = hinh_anh::tham_chieu_theo_ten(cfg, da)?;
    let c = cau_hinh(cfg);
    let mut ds = vec![];
    for sh in kb["shots"].as_array().into_iter().flatten() {
        let Some(ma) = sh["ma_shot"].as_str() else {
            continue;
        };
        let Some(rel) = anh.get(ma) else { continue };
        let Ok(b) = std::fs::read(da.p(rel)?) else {
            continue;
        };
        if crate::claude::mime_anh(&b).is_none() {
            continue;
        }
        let sha = sha256_bytes(&b);
        let ten: Vec<String> = sh["dien_anh"]["nhan_vat"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
            .collect();
        let bible: Vec<&Value> = ten.iter().filter_map(|t| nv_bible.get(t)).collect();
        let mut khoi = vec![];
        let mut ten_tc = vec![];
        let mut anh_tc = vec![];
        for t in &ten {
            if ten_tc.len() >= THAM_CHIEU_TOI_DA {
                break;
            }
            if let Some((r, h)) = tham_chieu.get(&tao_slug(t)) {
                ten_tc.push(t.clone());
                anh_tc.push(khoi_anh(r, h));
            }
        }
        let mut gon = sh.clone();
        if let Some(o) = gon.as_object_mut() {
            o.retain(|k, _| {
                [
                    "ma_shot",
                    "mo_ta_hinh",
                    "loi_dan",
                    "phu_de",
                    "dien_anh",
                    "canh",
                ]
                .contains(&k.as_str())
            });
        }
        let nd = format!(
            "Shot cần kiểm (JSON):\n{}\n\nCharacter Bible của nhân vật trong shot (JSON):\n{}\n\n{}",
            serde_json::to_string(&gon)?,
            serde_json::to_string(&bible)?,
            if ten_tc.is_empty() {
                "Không có ảnh tham chiếu: chỉ so với mô tả.".to_string()
            } else {
                format!(
                    "Ảnh 2 trở đi là ảnh tham chiếu theo thứ tự: {}.",
                    ten_tc.join(", ")
                )
            }
        );
        khoi.push(json!({"type": "text", "text": nd}));
        khoi.push(khoi_anh(rel, &sha));
        khoi.extend(anh_tc);
        let rq = json!({"model": c.model, "max_tokens": c.max_tokens, "system": HE_THONG,
            "messages": [{"role": "user", "content": khoi}],
            "output_config": {"effort": c.effort, "format": {"type": "json_schema", "schema": schema()}}});
        ds.push((ma.to_string(), rel.clone(), sha, rq));
    }
    if ds.is_empty() {
        return Err(Loi::DuAn(
            "không có shot nào có hình đọc được (PNG, JPEG, WebP) ở bước 5".into(),
        ));
    }
    Ok(ds)
}

/// Ước tính (không gửi gì): số shot, USD tối đa, cổng.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn) -> Value {
    let cong = dung_claude(cfg);
    match yeu_cau(cfg, da) {
        Err(e) => json!({"so_shot": 0, "cong_mo": cong, "ly_do": e.to_string()}),
        Ok(ds) => {
            let mut usd = 0.0;
            let mut loi_gia = None;
            for (_, _, _, rq) in &ds {
                match uoc_tinh_usd(cfg, rq) {
                    Ok(u) => usd += u,
                    Err(e) => loi_gia = Some(e.to_string()),
                }
            }
            json!({"so_shot": ds.len(), "model": cau_hinh(cfg).model, "cong_mo": cong,
                "usd_toi_da": ((usd * 1e4).ceil() / 1e4).max(0.0), "loi_gia": loi_gia})
        }
    }
}

/// Chạy QA thị giác cho mọi shot có hình. TỐN TIỀN (cổng anthropic).
pub fn chay(cfg: &CauHinh, da: &DuAn, bao: &mut dyn FnMut(String)) -> KetQua<Value> {
    if !dung_claude(cfg) {
        return Err(Loi::DuAn(
            "cổng anthropic đang đóng: kiểm hình bằng AI dùng Claude (tốn tiền). Mở cổng như bước 2 rồi chạy lại."
                .into(),
        ));
    }
    let ds = yeu_cau(cfg, da)?;
    // Kiểm giá và tổng trước: thiếu giá thì dừng trước khi gửi bất kỳ shot nào.
    let mut tong = 0.0;
    for (_, _, _, rq) in &ds {
        tong += uoc_tinh_usd(cfg, rq)?;
    }
    bao(format!(
        "Kiểm hình {} shot bằng AI, tối đa ~{:.4} USD",
        ds.len(),
        tong
    ));
    let mut bdp = bo_dieu_phoi(cfg, da)?;
    bdp.giai_doan
        .insert(GIAI_DOAN.into(), Arc::new(GiaiDoanThiGiac));
    let n = ds.len();
    let mut ket = vec![];
    for (i, (ma, rel, sha, rq)) in ds.into_iter().enumerate() {
        let usd = uoc_tinh_usd(cfg, &rq)?;
        let model = rq["model"].clone();
        let job = chay_job(&bdp, NCC, GIAI_DOAN, &ma, "phan_tich_noi_bo", rq, usd)?;
        let kq = doc_json(&da.p(&rel_tho(&ma))?)?;
        let v = json!({"ma_shot": ma, "anh": rel, "anh_sha256": sha, "model": model, "job_id": job,
            "nguon_tao": "claude", "tom_tat": kq["tom_tat"], "loi": kq["loi"], "luc": bay_gio_utc()});
        ghi_json_nguyen_tu(&da.p(&rel_shot(&ma))?, &v)?;
        let so_loi = kq["loi"].as_array().map_or(0, Vec::len);
        bao(format!("Shot {ma} ({}/{n}): {so_loi} lỗi", i + 1));
        ket.push(json!({"ma_shot": ma, "so_loi": so_loi, "job_id": job}));
    }
    let tong_hop = json!({"luc": bay_gio_utc(), "so_shot": ket.len(), "uoc_tinh_toi_da_usd": tong, "shots": ket,
        "ghi_chu": "Gợi ý của AI thị giác cho người duyệt. Không tự hạ điểm máy, không thay phê duyệt của người."});
    ghi_json_nguyen_tu(&da.p(REL_TONG_HOP)?, &tong_hop)?;
    Ok(tong_hop)
}

/// Kết quả AI của một shot nếu còn khớp đúng khung hình hiện tại (ảnh đổi thì kết quả cũ không còn giá trị).
pub fn ket_qua_shot(da: &DuAn, ma: &str, anh: Option<&String>) -> Option<Value> {
    let v = doc_json(&da.p(&rel_shot(ma)).ok()?).ok()?;
    let sha = sha256_bytes(&std::fs::read(da.p(anh?).ok()?).ok()?);
    (v["anh_sha256"] == sha.as_str() && v["anh"] == anh?.as_str()).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kiem_phan_hoi() {
        assert!(kiem(&json!({"tom_tat": "ổn", "loi": []})).is_ok());
        let e = kiem(
            &json!({"tom_tat": "x", "loi": [{"tieu_chi": "vat_ly", "muc_do": "P9", "mo_ta": ""}]}),
        )
        .unwrap_err();
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(kiem(&json!({"loi": []})).is_err());
    }

    #[test]
    fn schema_chi_tieu_chi_nhin_duoc() {
        let s = schema().to_string();
        assert!(s.contains("hinh_anh") && !s.contains("vat_ly") && !s.contains("chuyen_dong"));
    }
}
