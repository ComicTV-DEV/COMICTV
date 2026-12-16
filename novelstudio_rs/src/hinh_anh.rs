//! Giai đoạn 4: bước 5 (Hình) tạo ảnh keyframe thật bằng Gemini.
//!
//! Chỉ chạy khi chủ dự án đã mở cổng `gemini_anh`. Mỗi shot là một job của bộ điều phối (ước tính
//! trước, cổng quyền/chi phí/kết nối, lưu phản hồi, chạy lại cùng nội dung thì dùng lại, không trả
//! tiền hai lần). Prompt lấy `mo_ta_hinh` của kịch bản Claude (tiếng Anh, đã tả nhân vật theo
//! Visual Bible); kịch bản giả lập không có thì dùng lời dẫn.
//!
//! Giai đoạn 4b: khi cổng `kling` cũng mở, vài shot cao trào (Claude đánh dấu `cao_trao`, hoặc liệt kê
//! tay trong `wf4.clip_shot`; tối đa `wf4.so_clip_toi_da`) được Kling biến chính ảnh keyframe thành clip
//! 5 giây. Clip cần ảnh thật, nên chỉ chạy trong bước 5 thật (cổng Gemini mở).

use crate::adapter::BoChuyenDoi;
use crate::buoc_claude::chay_job;
use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::cong::cong_ket_noi_ngoai;
use crate::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use crate::du_an::DuAn;
use crate::gemini_anh::{GeminiAnh, NCC, model_hop_le, token_prompt_toi_da};
use crate::kling::{Kling, tach_model};
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{CAC_BUOC, TAP, doc_shots};
use crate::tien_ich::{ghi_json_nguyen_tu, sha256_bytes};
use crate::trang_thai::Job;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use std::sync::Arc;

const GIAI_DOAN: &str = "hinh_gemini";
const MODEL_MAC_DINH: &str = "gemini-3.1-flash-lite-image";
const PHONG_CACH_MAC_DINH: &str = "Cinematic digital illustration in a polished Chinese web-novel \
anime style, rich lighting, consistent character designs across shots.";
pub(crate) const DUOI_ANH: [&str; 3] = ["png", "jpg", "webp"];
const GIAI_DOAN_CLIP: &str = "clip_kling";
const CLIP_GIAY: u64 = 5;

/// Cổng đã mở cho Gemini chưa: công tắc DUY NHẤT giữa ảnh giả lập và ảnh thật.
pub fn dung_gemini(cfg: &CauHinh) -> bool {
    cong_ket_noi_ngoai(&cfg.cong, NCC, true).dat
}

/// `wf4` trong cau_hinh.json: model và câu mô tả phong cách chung cho mọi shot.
pub(crate) fn cau_hinh_anh(cfg: &CauHinh) -> (String, String) {
    let c = &cfg.chung["wf4"];
    (
        c["model"].as_str().unwrap_or(MODEL_MAC_DINH).to_string(),
        c["phong_cach"]
            .as_str()
            .unwrap_or(PHONG_CACH_MAC_DINH)
            .to_string(),
    )
}

pub(crate) fn mo_ta_shot(shot: &Value) -> String {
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

/// Ảnh tham chiếu dùng được cho từng nhân vật (khóa = slug tên): (đường dẫn trong dự án, sha256).
/// Lấy từ Character Bible: ảnh người chốt (`phim.nhan_vat.<tên>.anh_tham_chieu`, đường dẫn trong dự án)
/// hoặc ảnh app đã tạo. Tệp không còn thì bỏ qua (không gửi ảnh thiếu).
pub(crate) fn tham_chieu_theo_ten(
    cfg: &CauHinh,
    da: &DuAn,
) -> KetQua<std::collections::BTreeMap<String, (String, String)>> {
    let mut m = std::collections::BTreeMap::new();
    for (ma, b) in crate::bible_phim::dung(cfg, da)? {
        if ma != "nhan_vat" {
            continue;
        }
        for n in b["nhan_vat"].as_array().into_iter().flatten() {
            let rel = match &n["anh_tham_chieu"] {
                Value::String(s) => s.trim().to_string(),
                Value::Array(a) => a
                    .iter()
                    .find_map(|x| x.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string(),
                _ => String::new(),
            };
            if rel.is_empty() {
                continue;
            }
            let Ok(p) = crate::duong_dan::giai_quyet(&da.thu_muc, &rel, true) else {
                continue;
            };
            let Ok(b) = std::fs::read(&p) else {
                continue;
            };
            m.insert(
                crate::tien_ich::tao_slug(n["ten"].as_str().unwrap_or("")),
                (rel, sha256_bytes(&b)),
            );
        }
    }
    Ok(m)
}

/// Tối đa số ảnh tham chiếu gửi kèm một shot (giữ request nhỏ, đủ cho cảnh đối thoại 3 người).
const THAM_CHIEU_TOI_DA: usize = 3;

/// (mã shot, request) cho mọi shot. Model sai dạng -> lỗi trước khi gửi gì.
/// Shot có nhân vật đã có ảnh tham chiếu (Character Bible) thì gửi kèm ảnh để giữ đúng mặt, tóc, trang phục.
fn yeu_cau(cfg: &CauHinh, da: &DuAn, shots: &[Value]) -> KetQua<Vec<(String, Value)>> {
    let (model, phong_cach) = cau_hinh_anh(cfg);
    if !model_hop_le(&model) {
        return Err(Loi::CauHinh(format!(
            "wf4.model '{model}' không hợp lệ (chỉ chữ thường, số, dấu chấm, gạch ngang)"
        )));
    }
    let tc = tham_chieu_theo_ten(cfg, da)?;
    let mut ds = vec![];
    for s in shots {
        let mo_ta = mo_ta_shot(s);
        if mo_ta.is_empty() {
            continue;
        }
        let mut kem = vec![];
        for ten in s["dien_anh"]["nhan_vat"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if let Some((rel, sha)) = tc.get(&crate::tien_ich::tao_slug(ten))
                && kem.len() < THAM_CHIEU_TOI_DA
            {
                kem.push(json!({"ten": ten, "tep": rel, "sha256": sha}));
            }
        }
        let them = if kem.is_empty() {
            String::new()
        } else {
            let ten: Vec<&str> = kem.iter().filter_map(|k| k["ten"].as_str()).collect();
            format!(
                "\n\nThe attached reference sheets show the exact look of: {}. Keep each character's face, hair, \
                 body proportions and outfit identical to their reference sheet.",
                ten.join(", ")
            )
        };
        let prompt = format!(
            "{phong_cach}\n\nScene: {mo_ta}{them}\n\nWide 16:9 frame. Do not draw any text, captions, letters, logos or watermarks."
        );
        let mut rq = json!({"model": model, "prompt": prompt, "aspectRatio": "16:9"});
        if !kem.is_empty() {
            rq["anh_tham_chieu"] = json!(kem);
        }
        ds.push((s["ma_shot"].as_str().unwrap_or("S").to_string(), rq));
    }
    Ok(ds)
}

/// USD của một ảnh theo giá niêm yết, cộng token prompt (cận trên theo số byte). Giá chưa xác minh -> lỗi.
pub(crate) fn uoc_tinh_usd(cfg: &CauHinh, rq: &Value) -> KetQua<f64> {
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, NCC, rq["model"].as_str().unwrap_or(""))?;
    Ok(chi_phi::usd_token(gia, 1, token_prompt_toi_da(rq), 0, 0))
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
pub(crate) fn giai_ma(ph: &Value) -> Result<(&'static str, Vec<u8>), String> {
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

/// Ghi ảnh Gemini đã kiểm vào dự án: keyframe của shot, hoặc ảnh tham chiếu nhân vật (`tham_chieu`).
struct GiaiDoanAnh {
    tham_chieu: bool,
}

impl GiaiDoanAnh {
    fn rel(&self, da: &DuAn, ma: &str, duoi: &str) -> String {
        if self.tham_chieu {
            format!("{}/{ma}.{duoi}", crate::bible_phim::THU_MUC_THAM_CHIEU)
        } else {
            rel_anh(da, ma, duoi)
        }
    }
}

impl GiaiDoan for GiaiDoanAnh {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        giai_ma(ph).map(|_| ph.clone()).map_err(|e| vec![e])
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let ma = job.thong_tin["muc"].as_str().unwrap_or("x");
        let (duoi, du_lieu) = giai_ma(kq).map_err(Loi::DieuPhoi)?;
        // Ảnh cũ đuôi khác (đổi model) phải bỏ, để bước dựng phim không lấy nhầm.
        for d in DUOI_ANH.iter().filter(|d| **d != duoi) {
            let cu = da.p(&self.rel(da, ma, d))?;
            if cu.is_file() {
                std::fs::remove_file(cu)?;
            }
        }
        let rel = self.rel(da, ma, duoi);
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
    let ds = yeu_cau(cfg, da, &shots)?;
    if ds.len() != shots.len() {
        return Err(Loi::DuAn(
            "có shot không có mô tả hình hay lời dẫn nào để vẽ: sửa kịch bản rồi chạy lại".into(),
        ));
    }
    let chon = if dung_kling(cfg) {
        chon_shot_clip(cfg, &shots)
    } else {
        vec![]
    };
    let api: Arc<dyn BoChuyenDoi> =
        Arc::new(GeminiAnh::tu_cau_hinh(cfg)?.voi_du_an(da.thu_muc.clone()));
    let mut bdp = BoDieuPhoi::new(cfg, da);
    bdp.bo_chuyen_doi.insert(NCC.into(), api);
    bdp.giai_doan.insert(
        GIAI_DOAN.into(),
        Arc::new(GiaiDoanAnh { tham_chieu: false }),
    );
    if !chon.is_empty() {
        // Kiểm khóa và giá Kling TRƯỚC khi vẽ ảnh, để thiếu gì thì biết ngay, chưa tốn đồng nào.
        uoc_tinh_clip_usd(cfg)?;
        let k: Arc<dyn BoChuyenDoi> = Arc::new(Kling::tu_cau_hinh(cfg, da.thu_muc.clone())?);
        bdp.bo_chuyen_doi.insert(crate::kling::NCC.into(), k);
        bdp.giai_doan
            .insert(GIAI_DOAN_CLIP.into(), Arc::new(GiaiDoanClip));
    }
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
    let mut so_clip = 0;
    for t in tai_san.iter_mut() {
        let ma = t["ma_shot"].as_str().unwrap_or("").to_string();
        let Some(shot) = shots.iter().find(|s| s["ma_shot"] == ma.as_str()) else {
            continue;
        };
        if !chon.contains(&ma) {
            continue;
        }
        let rq = yeu_cau_clip(cfg, da, shot, t["anh"].as_str().unwrap_or(""))?;
        let usd = uoc_tinh_clip_usd(cfg)?;
        tong_usd += usd;
        let job_id = chay_job(
            &bdp,
            crate::kling::NCC,
            GIAI_DOAN_CLIP,
            &ma,
            "tao_tai_san_noi_bo",
            rq,
            usd,
        )?;
        t["clip"] = json!(rel_clip(da, &ma));
        t["clip_job_id"] = json!(job_id);
        t["clip_uoc_tinh_usd"] = json!(usd);
        so_clip += 1;
    }
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[4].moc)?,
        &json!({"tap": TAP, "nguon_tao": NCC, "model": model, "tai_san": tai_san,
            "clip_model": if so_clip > 0 { json!(model_clip(cfg)) } else { Value::Null },
            "uoc_tinh_toi_da_usd": tong_usd,
            "ghi_chu": "Ảnh Gemini, cần người xem lại. Sửa mô tả hình trong kịch bản rồi chạy lại bước này để vẽ lại shot đó."}),
    )?;
    Ok(
        json!({"che_do": NCC, "model": model, "so_anh": tai_san.len(), "so_clip": so_clip, "uoc_tinh_toi_da_usd": tong_usd}),
    )
}

// ------------------------------------------------------------------ Ảnh tham chiếu nhân vật (giai đoạn 2)

const GIAI_DOAN_THAM_CHIEU: &str = "tham_chieu_nhan_vat";

/// Request tạo tờ tham chiếu (turnaround 4 góc) cho từng nhân vật trong Character Bible chưa có ảnh do
/// người chốt. Trả (id nhân vật, tên, request). Prompt chỉ lấy các trường ngoại hình của Bible, nên đổi
/// ngoại hình là ra request mới (vẽ lại), còn chạy lại không đổi gì thì dùng lại, không trả tiền hai lần.
fn yeu_cau_tham_chieu(cfg: &CauHinh, da: &DuAn) -> KetQua<Vec<(String, String, Value)>> {
    let (model, phong_cach) = cau_hinh_anh(cfg);
    if !model_hop_le(&model) {
        return Err(Loi::CauHinh(format!(
            "wf4.model '{model}' không hợp lệ (chỉ chữ thường, số, dấu chấm, gạch ngang)"
        )));
    }
    let chot = &cfg.chung["phim"]["nhan_vat"];
    let mut ds = vec![];
    for (ma, b) in crate::bible_phim::dung(cfg, da)? {
        if ma != "nhan_vat" {
            continue;
        }
        for n in b["nhan_vat"].as_array().into_iter().flatten() {
            let ten = n["ten"].as_str().unwrap_or("").trim().to_string();
            let id = n["id"].as_str().unwrap_or("").to_string();
            if ten.is_empty() || id.is_empty() {
                continue;
            }
            // Người đã chốt ảnh thì không vẽ thay.
            if chot[&ten]["anh_tham_chieu"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
            {
                continue;
            }
            let chu = |v: &Value| -> String {
                match v {
                    Value::String(s) => s.trim().to_string(),
                    Value::Number(x) => x.to_string(),
                    Value::Array(a) => a
                        .iter()
                        .map(|x| match x {
                            Value::String(s) => s.clone(),
                            o => o["mo_ta"].as_str().unwrap_or("").to_string(),
                        })
                        .filter(|s| !s.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join("; "),
                    _ => String::new(),
                }
            };
            let ngoai_hinh = chu(&n["ngoai_hinh_chuan"]);
            if ngoai_hinh.is_empty() {
                continue;
            }
            let mut mo_ta = format!("Character: {ten}. Appearance: {ngoai_hinh}.");
            for (nhan, k) in [
                ("Outfit", "trang_phuc"),
                ("Key identity colors", "mau_nhan_dang"),
                ("Fixed features that never change", "dac_diem_khong_doi"),
                ("Height in cm", "chieu_cao_cm"),
                ("Head-to-body ratio", "chieu_cao_dau"),
                ("Age", "tuoi"),
            ] {
                let v = chu(&n[k]);
                if !v.is_empty() {
                    mo_ta.push_str(&format!(" {nhan}: {v}."));
                }
            }
            let mo_ta: String = mo_ta.chars().take(2500).collect();
            let prompt = format!(
                "{phong_cach}\n\nCharacter reference sheet (turnaround) of ONE character, drawn four times side by side: \
                 front view, three-quarter view, side profile, back view. Full body, neutral standing pose, plain \
                 light-grey studio background, even soft lighting. {mo_ta} Keep exactly the same face, hair, body \
                 proportions and outfit in all four views.\n\nDo not draw any text, labels, letters or watermarks."
            );
            ds.push((
                id,
                ten,
                json!({"model": model, "prompt": prompt, "aspectRatio": "16:9"}),
            ));
        }
    }
    Ok(ds)
}

/// Ước tính tạo ảnh tham chiếu (không gửi gì): số nhân vật cần vẽ và USD tối đa.
pub fn uoc_tinh_tham_chieu(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let ds = yeu_cau_tham_chieu(cfg, da)?;
    let usd: f64 = ds
        .iter()
        .map(|(_, _, r)| uoc_tinh_usd(cfg, r))
        .collect::<KetQua<Vec<_>>>()?
        .iter()
        .sum();
    Ok(
        json!({"so_nhan_vat": ds.len(), "nhan_vat": ds.iter().map(|(_, t, _)| t.clone()).collect::<Vec<_>>(),
        "usd_toi_da": ((usd * 1e4).ceil() / 1e4).max(0.0), "cong_mo": dung_gemini(cfg)}),
    )
}

/// Vẽ ảnh tham chiếu cho nhân vật trong Character Bible bằng Gemini (TỐN TIỀN: chỉ khi cổng gemini_anh mở,
/// giá đã xác minh, đủ ngân sách; mỗi nhân vật là một job có ước tính và nhật ký như bước 5).
/// Ảnh ghi vào `tham_chieu/<id>.png`; Character Bible tự nhận; bước 5 gửi kèm ảnh khi vẽ shot có nhân vật đó.
pub fn tao_tham_chieu(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    if !dung_gemini(cfg) {
        return Err(Loi::DuAn(
            "cổng gemini_anh đang đóng: ảnh tham chiếu dùng Gemini (tốn tiền). Mở cổng như bước 5 rồi chạy lại."
                .into(),
        ));
    }
    let ds = yeu_cau_tham_chieu(cfg, da)?;
    if ds.is_empty() {
        return Err(Loi::DuAn(
            "không có nhân vật nào cần vẽ: Character Bible chưa có ngoại hình, hoặc mọi nhân vật đã có ảnh người chốt"
                .into(),
        ));
    }
    let api: Arc<dyn BoChuyenDoi> = Arc::new(GeminiAnh::tu_cau_hinh(cfg)?);
    let mut bdp = BoDieuPhoi::new(cfg, da);
    bdp.bo_chuyen_doi.insert(NCC.into(), api);
    bdp.giai_doan.insert(
        GIAI_DOAN_THAM_CHIEU.into(),
        Arc::new(GiaiDoanAnh { tham_chieu: true }),
    );
    let mut ket = vec![];
    let mut tong = 0.0;
    for (id, ten, rq) in ds {
        let usd = uoc_tinh_usd(cfg, &rq)?;
        tong += usd;
        let job_id = chay_job(
            &bdp,
            NCC,
            GIAI_DOAN_THAM_CHIEU,
            &id,
            "tao_tai_san_noi_bo",
            rq,
            usd,
        )?;
        let anh = DUOI_ANH
            .iter()
            .map(|d| format!("{}/{id}.{d}", crate::bible_phim::THU_MUC_THAM_CHIEU))
            .find(|r| da.p(r).is_ok_and(|p| p.is_file()))
            .ok_or_else(|| {
                Loi::DuAn(format!(
                    "job {job_id} xong nhưng không thấy ảnh tham chiếu của {ten}"
                ))
            })?;
        ket.push(json!({"id": id, "ten": ten, "anh": anh, "job_id": job_id, "uoc_tinh_usd": usd}));
    }
    ghi_json_nguyen_tu(
        &da.p(crate::bible_phim::REL_MUC_LUC_THAM_CHIEU)?,
        &json!({"nguon_tao": NCC, "model": cau_hinh_anh(cfg).0, "nhan_vat": ket,
            "ghi_chu": "Ảnh tham chiếu do Gemini vẽ theo Character Bible. Người xem lại; ảnh nào sai thì chốt ngoại hình trong Cài đặt (phim.nhan_vat) rồi vẽ lại, hoặc đặt ảnh của anh vào phim.nhan_vat.<tên>.anh_tham_chieu."}),
    )?;
    Ok(json!({"so_anh": ket.len(), "uoc_tinh_toi_da_usd": tong, "nhan_vat": ket}))
}
// ------------------------------------------------------------------ Clip Kling (giai đoạn 4b)

/// Cổng Kling đã mở chưa. Chỉ có tác dụng khi bước 5 chạy ảnh thật.
pub fn dung_kling(cfg: &CauHinh) -> bool {
    cong_ket_noi_ngoai(&cfg.cong, crate::kling::NCC, true).dat
}

pub(crate) fn model_clip(cfg: &CauHinh) -> String {
    cfg.chung["wf4"]["clip_model"]
        .as_str()
        .unwrap_or("kling-v3-std")
        .to_string()
}

/// Mã các shot làm clip: danh sách tay `wf4.clip_shot` nếu có, không thì các shot Claude đánh dấu
/// `cao_trao`; giữ thứ tự kịch bản, tối đa `wf4.so_clip_toi_da` (mặc định 3).
fn chon_shot_clip(cfg: &CauHinh, shots: &[Value]) -> Vec<String> {
    let c = &cfg.chung["wf4"];
    let toi_da = c["so_clip_toi_da"].as_u64().unwrap_or(3) as usize;
    let tay: Vec<&str> = c["clip_shot"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    shots
        .iter()
        .filter(|s| {
            let ma = s["ma_shot"].as_str().unwrap_or("");
            if tay.is_empty() {
                s["cao_trao"] == true
            } else {
                tay.contains(&ma)
            }
        })
        .filter_map(|s| s["ma_shot"].as_str().map(String::from))
        .take(toi_da)
        .collect()
}

fn yeu_cau_clip(cfg: &CauHinh, da: &DuAn, shot: &Value, anh: &str) -> KetQua<Value> {
    let model = model_clip(cfg);
    if tach_model(&model).is_none() {
        return Err(Loi::CauHinh(format!(
            "wf4.clip_model '{model}' không hợp lệ (dạng <model>-std hoặc <model>-pro, vd. kling-v3-std)"
        )));
    }
    let byte = std::fs::read(da.p(anh)?)?;
    let canh: String = mo_ta_shot(shot).chars().take(380).collect();
    Ok(
        json!({"model": model, "anh": anh, "anh_sha256": sha256_bytes(&byte), "duration": CLIP_GIAY,
        "prompt": format!("Subtle cinematic motion that brings this still to life: {canh}"),
        "negative_prompt": "text, captions, watermark, distorted faces, extra limbs, morphing"}),
    )
}

fn uoc_tinh_clip_usd(cfg: &CauHinh) -> KetQua<f64> {
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, crate::kling::NCC, &model_clip(cfg))?;
    Ok(chi_phi::usd_token(gia, CLIP_GIAY, 0, 0, 0))
}

fn rel_clip(da: &DuAn, ma_shot: &str) -> String {
    format!(
        "09_tai_san_hinh_anh/clip/{}_{ma_shot}_clip.mp4",
        da.project_id
    )
}

pub(crate) fn giai_ma_clip(ph: &Value) -> Result<Vec<u8>, String> {
    let a = ph["mp4"].as_str().ok_or("thiếu dữ liệu clip")?;
    let b = B64
        .decode(a)
        .map_err(|e| format!("dữ liệu clip không phải base64: {e}"))?;
    if b.len() < 1000 || b.get(4..8) != Some(b"ftyp") {
        return Err("clip không phải file MP4".into());
    }
    Ok(b)
}

struct GiaiDoanClip;

impl GiaiDoan for GiaiDoanClip {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        giai_ma_clip(ph).map(|_| ph.clone()).map_err(|e| vec![e])
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let rel = rel_clip(da, job.thong_tin["muc"].as_str().unwrap_or("x"));
        let p = da.p(&rel)?;
        std::fs::create_dir_all(p.parent().expect("có thư mục cha"))?;
        let du_lieu = giai_ma_clip(kq).map_err(Loi::DieuPhoi)?;
        let tam = p.with_extension("mp4.tam");
        std::fs::write(&tam, du_lieu)?;
        std::fs::rename(&tam, &p)?;
        Ok(json!({"tep": rel}))
    }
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

/// Clip Kling của từng shot theo kết quả bước 5 (chỉ shot có clip).
pub fn clip_theo_shot(da: &DuAn) -> KetQua<std::collections::BTreeMap<String, String>> {
    let v = crate::tien_ich::doc_json(&da.p(CAC_BUOC[4].moc)?)?;
    Ok(v["tai_san"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| Some((t["ma_shot"].as_str()?.into(), t["clip"].as_str()?.into())))
        .collect())
}

/// Ước tính cho giao diện, trước khi bấm Chạy. Không gửi gì đi.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn) -> Value {
    uoc_tinh_voi(cfg, da, false)
}

/// `bo_qua_cong`: ước tính cả khi cổng đóng (trang Cài đặt, lệnh `san-sang`), không gửi gì đi.
/// Clip tính theo các shot sẽ làm clip trong kịch bản hiện có.
pub fn uoc_tinh_voi(cfg: &CauHinh, da: &DuAn, bo_qua_cong: bool) -> Value {
    if !bo_qua_cong && !dung_gemini(cfg) {
        return json!({"che_do": "gia_lap"});
    }
    let kq = doc_shots(da)
        .and_then(|s| yeu_cau(cfg, da, &s))
        .and_then(|ds| {
            let tung: Vec<f64> = ds
                .iter()
                .map(|(_, r)| uoc_tinh_usd(cfg, r))
                .collect::<KetQua<_>>()?;
            let usd: f64 = tung.iter().sum();
            // Ảnh đắt nhất (giá ảnh + token prompt): để so với trần mỗi việc của cổng.
            let lon_nhat = tung.iter().copied().fold(0.0, f64::max);
            Ok(
                json!({"so_anh": ds.len(), "usd_toi_da": (usd * 1e4).ceil() / 1e4,
            "usd_lan_lon_nhat": (lon_nhat * 1e4).ceil() / 1e4}),
            )
        });
    let mut v = kq.unwrap_or_else(|e| json!({"loi": e.to_string()}));
    v["che_do"] = json!(NCC);
    v["model"] = json!(cau_hinh_anh(cfg).0);
    v["co_khoa"] = json!(crate::gemini_anh::co_khoa(cfg));
    if bo_qua_cong || dung_kling(cfg) {
        let so = doc_shots(da)
            .map(|s| chon_shot_clip(cfg, &s).len())
            .unwrap_or(0);
        v["clip"] = match uoc_tinh_clip_usd(cfg) {
            Ok(usd) => json!({"so_clip": so, "usd_toi_da": ((usd * so as f64) * 1e4).ceil() / 1e4,
                "model": model_clip(cfg), "co_khoa": crate::kling::co_khoa(cfg)}),
            Err(e) => json!({"so_clip": so, "loi": e.to_string()}),
        };
    }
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
