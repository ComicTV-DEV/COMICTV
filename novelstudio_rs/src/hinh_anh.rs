//! Giai đoạn 4: bước 5 (Hình) tạo ảnh keyframe thật bằng Gemini.
//!
//! Chỉ chạy khi chủ dự án đã mở cổng `gemini_anh`. Mỗi shot là một job của bộ điều phối (ước tính
//! trước, cổng quyền/chi phí/kết nối, lưu phản hồi, chạy lại cùng nội dung thì dùng lại, không trả
//! tiền hai lần). Prompt lấy `mo_ta_hinh` của kịch bản Claude (tiếng Anh, đã tả nhân vật theo
//! Visual Bible); kịch bản giả lập không có thì dùng lời dẫn.

use crate::adapter::BoChuyenDoi;
use crate::buoc_claude::chay_job;
use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::cong::cong_ket_noi_ngoai;
use crate::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use crate::du_an::DuAn;
use crate::gemini_anh::{GeminiAnh, NCC, model_hop_le};
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{CAC_BUOC, TAP, doc_shots};
use crate::tien_ich::ghi_json_nguyen_tu;
use crate::trang_thai::Job;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use std::sync::Arc;

const GIAI_DOAN: &str = "hinh_gemini";
const MODEL_MAC_DINH: &str = "gemini-3.1-flash-lite-image";
const PHONG_CACH_MAC_DINH: &str = "Cinematic digital illustration in a polished Chinese web-novel \
anime style, rich lighting, consistent character designs across shots.";
const DUOI_ANH: [&str; 3] = ["png", "jpg", "webp"];

/// Cổng đã mở cho Gemini chưa: công tắc DUY NHẤT giữa ảnh giả lập và ảnh thật.
pub fn dung_gemini(cfg: &CauHinh) -> bool {
    cong_ket_noi_ngoai(&cfg.cong, NCC, true).dat
}

/// `wf4` trong cau_hinh.json: model và câu mô tả phong cách chung cho mọi shot.
fn cau_hinh_anh(cfg: &CauHinh) -> (String, String) {
    let c = &cfg.chung["wf4"];
    (
        c["model"].as_str().unwrap_or(MODEL_MAC_DINH).to_string(),
        c["phong_cach"]
            .as_str()
            .unwrap_or(PHONG_CACH_MAC_DINH)
            .to_string(),
    )
}

fn mo_ta_shot(shot: &Value) -> String {
    ["mo_ta_hinh", "loi_dan", "phu_de", "chu"]
        .iter()
        .filter_map(|k| shot[k].as_str())
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("")
        .chars()
        .take(2000)
        .collect()
}

/// (mã shot, request) cho mọi shot. Model sai dạng -> lỗi trước khi gửi gì.
fn yeu_cau(cfg: &CauHinh, shots: &[Value]) -> KetQua<Vec<(String, Value)>> {
    let (model, phong_cach) = cau_hinh_anh(cfg);
    if !model_hop_le(&model) {
        return Err(Loi::CauHinh(format!(
            "wf4.model '{model}' không hợp lệ (chỉ chữ thường, số, dấu chấm, gạch ngang)"
        )));
    }
    let mut ds = vec![];
    for s in shots {
        let mo_ta = mo_ta_shot(s);
        if mo_ta.is_empty() {
            continue;
        }
        let prompt = format!(
            "{phong_cach}\n\nScene: {mo_ta}\n\nWide 16:9 frame. Do not draw any text, captions, letters, logos or watermarks."
        );
        let rq = json!({"model": model, "prompt": prompt, "aspectRatio": "16:9"});
        ds.push((s["ma_shot"].as_str().unwrap_or("S").to_string(), rq));
    }
    Ok(ds)
}

/// USD của một ảnh theo giá niêm yết. Giá chưa xác minh -> lỗi.
fn uoc_tinh_usd(cfg: &CauHinh, rq: &Value) -> KetQua<f64> {
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, NCC, rq["model"].as_str().unwrap_or(""))?;
    Ok(chi_phi::usd_token(gia, 1, 0, 0, 0))
}

fn rel_anh(da: &DuAn, ma_shot: &str, duoi: &str) -> String {
    format!(
        "09_tai_san_hinh_anh/da_duyet/{}_{ma_shot}_keyframe.{duoi}",
        da.project_id
    )
}

/// Ảnh đã lưu của shot (một trong các đuôi), nếu có.
fn tim_anh(da: &DuAn, ma_shot: &str) -> KetQua<Option<String>> {
    for d in DUOI_ANH {
        let rel = rel_anh(da, ma_shot, d);
        if da.p(&rel)?.is_file() {
            return Ok(Some(rel));
        }
    }
    Ok(None)
}

/// Giải mã ảnh và nhận dạng theo byte đầu (không tin mime khai báo). Trả (đuôi, byte).
fn giai_ma(ph: &Value) -> Result<(&'static str, Vec<u8>), String> {
    let a = ph["data"].as_str().ok_or("thiếu dữ liệu ảnh")?;
    let b = B64
        .decode(a)
        .map_err(|e| format!("dữ liệu ảnh không phải base64: {e}"))?;
    let duoi = if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        "png"
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "jpg"
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "webp"
    } else {
        return Err("ảnh không phải PNG, JPEG hay WebP".into());
    };
    if b.len() < 1000 {
        return Err(format!("ảnh quá nhỏ ({} byte)", b.len()));
    }
    Ok((duoi, b))
}

struct GiaiDoanAnh;

impl GiaiDoan for GiaiDoanAnh {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        giai_ma(ph).map(|_| ph.clone()).map_err(|e| vec![e])
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let ma = job.thong_tin["muc"].as_str().unwrap_or("x");
        let (duoi, du_lieu) = giai_ma(kq).map_err(Loi::DieuPhoi)?;
        // Ảnh cũ đuôi khác (đổi model) phải bỏ, để bước dựng phim không lấy nhầm.
        for d in DUOI_ANH.iter().filter(|d| **d != duoi) {
            let cu = da.p(&rel_anh(da, ma, d))?;
            if cu.is_file() {
                std::fs::remove_file(cu)?;
            }
        }
        let rel = rel_anh(da, ma, duoi);
        let p = da.p(&rel)?;
        std::fs::create_dir_all(p.parent().expect("có thư mục cha"))?;
        let tam = p.with_extension(format!("{duoi}.tam"));
        std::fs::write(&tam, du_lieu)?;
        std::fs::rename(&tam, &p)?;
        Ok(json!({"tep": rel}))
    }
}

pub fn buoc_hinh_that(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let shots = doc_shots(da)?;
    let ds = yeu_cau(cfg, &shots)?;
    if ds.len() != shots.len() {
        return Err(Loi::DuAn(
            "có shot không có mô tả hình hay lời dẫn nào để vẽ: sửa kịch bản rồi chạy lại".into(),
        ));
    }
    let api: Arc<dyn BoChuyenDoi> = Arc::new(GeminiAnh::tu_cau_hinh(cfg)?);
    let mut bdp = BoDieuPhoi::new(cfg, da);
    bdp.bo_chuyen_doi.insert(NCC.into(), api);
    bdp.giai_doan
        .insert(GIAI_DOAN.into(), Arc::new(GiaiDoanAnh));
    let (model, _) = cau_hinh_anh(cfg);
    let (mut tong_usd, mut tai_san) = (0.0, vec![]);
    for (ma, rq) in ds {
        let usd = uoc_tinh_usd(cfg, &rq)?;
        tong_usd += usd;
        let job_id = chay_job(&bdp, NCC, GIAI_DOAN, &ma, "tao_tai_san_noi_bo", rq, usd)?;
        let anh = tim_anh(da, &ma)?.ok_or_else(|| {
            Loi::DuAn(format!(
                "job {job_id} xong nhưng không thấy ảnh của {ma}: chạy lại bước 5"
            ))
        })?;
        tai_san.push(json!({"ma_shot": ma, "anh": anh, "job_id": job_id, "uoc_tinh_usd": usd}));
    }
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[4].moc)?,
        &json!({"tap": TAP, "nguon_tao": NCC, "model": model, "tai_san": tai_san,
            "uoc_tinh_toi_da_usd": tong_usd,
            "ghi_chu": "Ảnh Gemini, cần người xem lại. Sửa mô tả hình trong kịch bản rồi chạy lại bước này để vẽ lại shot đó."}),
    )?;
    Ok(
        json!({"che_do": NCC, "model": model, "so_anh": tai_san.len(), "uoc_tinh_toi_da_usd": tong_usd}),
    )
}

/// Ảnh của từng shot theo kết quả bước 5 (ảnh thật hoặc giả lập). Không có mục -> None.
pub fn anh_theo_shot(da: &DuAn) -> KetQua<std::collections::BTreeMap<String, String>> {
    let p = da.p(CAC_BUOC[4].moc)?;
    let v = crate::tien_ich::doc_json(&p)?;
    Ok(v["tai_san"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| Some((t["ma_shot"].as_str()?.into(), t["anh"].as_str()?.into())))
        .collect())
}

/// Ước tính cho giao diện, trước khi bấm Chạy. Không gửi gì đi.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn) -> Value {
    if !dung_gemini(cfg) {
        return json!({"che_do": "gia_lap"});
    }
    let kq = doc_shots(da).and_then(|s| yeu_cau(cfg, &s)).and_then(|ds| {
        let usd = ds
            .iter()
            .map(|(_, r)| uoc_tinh_usd(cfg, r))
            .sum::<KetQua<f64>>()?;
        Ok(json!({"so_anh": ds.len(), "usd_toi_da": (usd * 1e4).ceil() / 1e4}))
    });
    let mut v = kq.unwrap_or_else(|e| json!({"loi": e.to_string()}));
    v["che_do"] = json!(NCC);
    v["model"] = json!(cau_hinh_anh(cfg).0);
    v["co_khoa"] = json!(crate::gemini_anh::co_khoa(cfg));
    v["ngan_sach_du_an"] = json!(da.ngan_sach_usd());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mo_ta_uu_tien_mo_ta_hinh() {
        let s = json!({"mo_ta_hinh": " a cat ", "loi_dan": "Mèo."});
        assert_eq!(mo_ta_shot(&s), "a cat");
        let s = json!({"mo_ta_hinh": "", "loi_dan": "Mèo."});
        assert_eq!(mo_ta_shot(&s), "Mèo.");
        assert_eq!(mo_ta_shot(&json!({})), "");
    }

    #[test]
    fn nhan_dang_anh_theo_byte() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(2000, 0);
        let (d, b) = giai_ma(&json!({"data": B64.encode(&png)})).unwrap();
        assert_eq!((d, b.len()), ("png", 2000));
        let mut jpg = vec![0xFF, 0xD8, 0xFF];
        jpg.resize(2000, 0);
        assert_eq!(
            giai_ma(&json!({"data": B64.encode(&jpg)})).unwrap().0,
            "jpg"
        );
        assert!(giai_ma(&json!({"data": B64.encode([0u8; 2000])})).is_err());
        assert!(giai_ma(&json!({"data": B64.encode(&png[..100])})).is_err());
        assert!(giai_ma(&json!({"data": "!!"})).is_err());
    }
}
