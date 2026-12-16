//! Tạo mô hình 3D nhân vật qua Meshy (giai đoạn 4, TỐN TIỀN: sau cổng `meshy`, ngân sách dự án, giá đã xác minh).
//!
//! Nguồn ảnh của mỗi nhân vật trong Character Bible (ưu tiên từ trên xuống):
//! 1. `phim.nhan_vat.<tên>.anh_3d`: ảnh một góc chính diện do người chọn (đường dẫn trong dự án);
//! 2. ảnh tham chiếu người chốt (`anh_tham_chieu`), dùng nguyên;
//! 3. tờ tham chiếu app vẽ (4 góc cạnh nhau): cắt lấy góc chính diện (1/4 bên trái) bằng ffmpeg.
//!
//! Nhân vật đã có mô hình do người chọn (`mo_hinh_3d`) thì bỏ qua. Kết quả ghi vào
//! `05_thu_vien_dung_chung/mo_hinh/` và mục lục; Character Bible tự dùng mô hình này cho animatic (người chọn
//! vẫn thắng). Ảnh và cài đặt không đổi thì chạy lại dùng kết quả cũ, không trả tiền hai lần.

use crate::adapter::BoChuyenDoi;
use crate::buoc_claude::chay_job;
use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::cong::cong_ket_noi_ngoai;
use crate::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use crate::du_an::DuAn;
use crate::dung_phim::CongCu;
use crate::loi::{KetQua, Loi};
use crate::meshy::{CREDIT_GAN_XUONG, MODEL_MAC_DINH, Meshy, NCC};
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, sha256_bytes, tao_slug};
use crate::trang_thai::Job;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use std::sync::Arc;

pub const THU_MUC: &str = "05_thu_vien_dung_chung/mo_hinh";
pub const REL_MUC_LUC: &str = "05_thu_vien_dung_chung/mo_hinh/muc_luc.json";
const GIAI_DOAN: &str = "mo_hinh_3d_nhan_vat";

pub fn model(cfg: &CauHinh) -> String {
    cfg.chung["phim3d"]["meshy_model"]
        .as_str()
        .unwrap_or(MODEL_MAC_DINH)
        .to_string()
}

pub fn bat(cfg: &CauHinh) -> bool {
    cong_ket_noi_ngoai(&cfg.cong, NCC, true).dat
}

/// Ảnh chính diện để gửi Meshy: (đường dẫn trong dự án, sha256). Cắt tờ 4 góc khi cần (0 đồng).
/// `cat = false` (chỉ ước tính): không ghi tệp; tờ chưa cắt thì trả sha của tờ gốc.
fn anh_nguon(cfg: &CauHinh, da: &DuAn, n: &Value, cat: bool) -> KetQua<Option<(String, String)>> {
    let ten = n["ten"].as_str().unwrap_or("");
    let doc = |rel: &str| -> KetQua<(String, String)> {
        let p = crate::duong_dan::giai_quyet(&da.thu_muc, rel, true)
            .map_err(|e| Loi::DuAn(format!("ảnh của {ten} ({rel}) không dùng được: {e}")))?;
        Ok((rel.to_string(), sha256_bytes(&std::fs::read(&p)?)))
    };
    if let Some(rel) = cfg.chung["phim"]["nhan_vat"][ten]["anh_3d"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return doc(rel).map(Some);
    }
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
    if rel.is_empty() || !da.p(&rel).is_ok_and(|p| p.is_file()) {
        return Ok(None);
    }
    if n["anh_tham_chieu_nguon"] != "tao_boi_app" {
        return doc(&rel).map(Some);
    }
    // Tờ tham chiếu app vẽ: trước | 3/4 | nghiêng | sau. Cắt lại chỉ khi ảnh nguồn đổi.
    let (_, sha_to) = doc(&rel)?;
    let slug = tao_slug(ten);
    let rel_cat = format!("{THU_MUC}/nguon/{slug}_truoc.png");
    let rel_ghi = format!("{THU_MUC}/nguon/{slug}_truoc.json");
    let ghi = da.p(&rel_ghi).ok().and_then(|p| doc_json(&p).ok());
    let con_dung = ghi.is_some_and(|g| g["sha256_to_tham_chieu"] == sha_to.as_str())
        && da.p(&rel_cat).is_ok_and(|p| p.is_file());
    if !con_dung && !cat {
        return Ok(Some((rel_cat, sha_to)));
    }
    if !con_dung {
        let ra = da.p(&rel_cat)?;
        std::fs::create_dir_all(ra.parent().expect("có thư mục cha"))?;
        CongCu::tim(cfg)?.ff(
            &[
                "-i".into(),
                da.p(&rel)?.to_string_lossy().into_owned(),
                "-vf".into(),
                "crop=iw/4:ih:0:0".into(),
                "-frames:v".into(),
                "1".into(),
                ra.to_string_lossy().into_owned(),
            ],
            None,
        )?;
        ghi_json_nguyen_tu(
            &da.p(&rel_ghi)?,
            &json!({"tu": rel, "sha256_to_tham_chieu": sha_to, "cat": "1/4 bên trái (góc chính diện)"}),
        )?;
    }
    doc(&rel_cat).map(Some)
}

/// (slug, tên, request).
type YeuCau = (String, String, Value);

/// (slug, tên, request) cho mỗi nhân vật cần tạo mô hình; kèm danh sách nhân vật thiếu ảnh.
fn yeu_cau(cfg: &CauHinh, da: &DuAn, cat: bool) -> KetQua<(Vec<YeuCau>, Vec<String>)> {
    let m = model(cfg);
    if !crate::meshy::model_hop_le(&m) {
        return Err(Loi::CauHinh(format!(
            "phim3d.meshy_model '{m}' không hợp lệ"
        )));
    }
    let credit = cfg.nha_cung_cap["nha_cung_cap"][NCC]["bang_gia"][&m]["credit_moi_mo_hinh"]
        .as_u64()
        .unwrap_or(30);
    let chot = &cfg.chung["phim"]["nhan_vat"];
    let (mut ds, mut thieu) = (vec![], vec![]);
    for (ma, b) in crate::bible_phim::dung(cfg, da)? {
        if ma != "nhan_vat" {
            continue;
        }
        for n in b["nhan_vat"].as_array().into_iter().flatten() {
            let ten = n["ten"].as_str().unwrap_or("").trim().to_string();
            if ten.is_empty() {
                continue;
            }
            // Người đã chọn mô hình thì không tạo thay.
            if chot[&ten]["mo_hinh_3d"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
            {
                continue;
            }
            let Some((anh, sha)) = anh_nguon(cfg, da, n, cat)? else {
                thieu.push(ten);
                continue;
            };
            let xuong = match chot[&ten]["loai_xuong"].as_str().unwrap_or("biped") {
                "quadruped" | "bon_chan" => "quadruped",
                "khong" => "khong",
                _ => "biped",
            };
            let cao = n["chieu_cao_cm"]
                .as_f64()
                .map_or(170, |c| c.round().clamp(30.0, 400.0) as u64);
            ds.push((
                tao_slug(&ten),
                ten.clone(),
                json!({"model": m, "anh": anh, "anh_sha256": sha, "ten": ten, "gan_xuong": xuong,
                    "chieu_cao_cm": cao, "credit_mo_hinh": credit}),
            ));
        }
    }
    Ok((ds, thieu))
}

/// USD tối đa một nhân vật (mô hình + gắn xương). Giá chưa xác minh -> lỗi.
fn uoc_tinh_usd(cfg: &CauHinh, rq: &Value) -> KetQua<f64> {
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, NCC, rq["model"].as_str().unwrap_or(""))?;
    let credit = rq["credit_mo_hinh"].as_u64().unwrap_or(30)
        + if rq["gan_xuong"] == "khong" {
            0
        } else {
            CREDIT_GAN_XUONG
        };
    Ok(chi_phi::usd_token(gia, credit, 0, 0, 0))
}

/// Ước tính cho giao diện, không gửi gì.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn) -> Value {
    let base =
        json!({"model": model(cfg), "cong_mo": bat(cfg), "co_khoa": crate::meshy::co_khoa(cfg)});
    let (ds, thieu) = match yeu_cau(cfg, da, false) {
        Ok(x) => x,
        Err(e) => {
            let mut v = base;
            v["loi"] = json!(e.to_string());
            return v;
        }
    };
    let mut v = base;
    v["so_nhan_vat"] = json!(ds.len());
    v["nhan_vat"] = json!(ds.iter().map(|(_, t, _)| t.clone()).collect::<Vec<_>>());
    v["thieu_anh"] = json!(thieu);
    match ds
        .iter()
        .map(|(_, _, r)| uoc_tinh_usd(cfg, r))
        .collect::<KetQua<Vec<f64>>>()
    {
        Ok(u) => v["usd_toi_da"] = json!((u.iter().sum::<f64>() * 1e4).ceil() / 1e4),
        Err(e) => v["loi_gia"] = json!(e.to_string()),
    }
    v
}

fn giai_ma(ph: &Value, k: &str) -> Result<Option<Vec<u8>>, String> {
    let Some(a) = ph[k].as_str() else {
        return Ok(None);
    };
    let b = B64
        .decode(a)
        .map_err(|e| format!("{k}: dữ liệu không phải base64: {e}"))?;
    if !b.starts_with(b"glTF") {
        return Err(format!("{k}: không phải tệp GLB"));
    }
    Ok(Some(b))
}

const TEP: [(&str, &str); 3] = [
    ("glb", ""),
    ("glb_xuong", "_xuong"),
    ("glb_di_bo", "_di_bo"),
];

struct GiaiDoanMoHinh;

impl GiaiDoan for GiaiDoanMoHinh {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        if ph["glb"].is_null() {
            return Err(vec!["thiếu mô hình GLB".into()]);
        }
        let loi: Vec<String> = TEP
            .iter()
            .filter_map(|(k, _)| giai_ma(ph, k).err())
            .collect();
        if loi.is_empty() {
            Ok(ph.clone())
        } else {
            Err(loi)
        }
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let slug = job.thong_tin["muc"].as_str().unwrap_or("x");
        let mut tep = json!({});
        for (k, duoi) in TEP {
            let rel = format!("{THU_MUC}/{slug}{duoi}.glb");
            let p = da.p(&rel)?;
            match giai_ma(kq, k).map_err(Loi::DieuPhoi)? {
                Some(b) => {
                    std::fs::create_dir_all(p.parent().expect("có thư mục cha"))?;
                    let tam = p.with_extension("glb.tam");
                    std::fs::write(&tam, b)?;
                    std::fs::rename(&tam, &p)?;
                    tep[k] = json!(rel);
                }
                // Lần này không có tệp đó (vd. gắn xương hỏng): bỏ tệp của lần trước, kẻo dùng nhầm mô hình cũ.
                None if p.is_file() => std::fs::remove_file(&p)?,
                None => {}
            }
        }
        Ok(json!({"tep": tep, "ghi_chu_xuong": kq["ghi_chu_xuong"]}))
    }
}

/// Tạo mô hình 3D cho mọi nhân vật cần (gửi Meshy). Cổng `meshy` phải mở.
pub fn tao(cfg: &CauHinh, da: &DuAn, bao: &mut dyn FnMut(String)) -> KetQua<Value> {
    if !bat(cfg) {
        return Err(Loi::DuAn(
            "cổng meshy đang đóng: tạo mô hình 3D tốn tiền. Dán khóa Meshy ở trang Kết nối API rồi mở cổng bằng lệnh ở đó."
                .into(),
        ));
    }
    let (ds, thieu) = yeu_cau(cfg, da, true)?;
    if ds.is_empty() {
        return Err(Loi::DuAn(if thieu.is_empty() {
            "không có nhân vật nào cần tạo mô hình (mọi nhân vật đã có mô hình do anh chọn)".into()
        } else {
            format!(
                "chưa có ảnh để tạo mô hình cho: {}. Vẽ ảnh tham chiếu trước, hoặc ghi phim.nhan_vat.<tên>.anh_3d",
                thieu.join(", ")
            )
        }));
    }
    // Kiểm giá trước khi gửi gì (giá chưa xác minh -> dừng, chưa tốn đồng nào).
    let usd: Vec<f64> = ds
        .iter()
        .map(|(_, _, r)| uoc_tinh_usd(cfg, r))
        .collect::<KetQua<_>>()?;
    let api: Arc<dyn BoChuyenDoi> = Arc::new(Meshy::tu_cau_hinh(cfg, da.thu_muc.clone())?);
    let mut bdp = BoDieuPhoi::new(cfg, da);
    bdp.bo_chuyen_doi.insert(NCC.into(), api);
    bdp.giai_doan
        .insert(GIAI_DOAN.into(), Arc::new(GiaiDoanMoHinh));
    let mut ket = vec![];
    let n = ds.len();
    // Mục lục giữ nhân vật của các lần trước; ghi sau MỖI nhân vật xong, để một nhân vật lỗi giữa chừng
    // không làm mất mô hình đã trả tiền của nhân vật khác.
    let mut muc_luc: Vec<Value> = da
        .p(REL_MUC_LUC)
        .ok()
        .and_then(|p| doc_json(&p).ok())
        .and_then(|v| v["nhan_vat"].as_array().cloned())
        .unwrap_or_default();
    for (i, ((slug, ten, rq), u)) in ds.into_iter().zip(usd).enumerate() {
        bao(format!(
            "Meshy {}/{n}: tạo mô hình {ten} (có thể mất vài phút)",
            i + 1
        ));
        let job_id = chay_job(&bdp, NCC, GIAI_DOAN, &slug, "tao_tai_san_noi_bo", rq, u)?;
        let rel = |duoi: &str| {
            let r = format!("{THU_MUC}/{slug}{duoi}.glb");
            da.p(&r).is_ok_and(|p| p.is_file()).then_some(r)
        };
        let goc = rel("").ok_or_else(|| {
            Loi::DuAn(format!(
                "job {job_id} xong nhưng không thấy mô hình của {ten}"
            ))
        })?;
        let xuong = rel("_xuong");
        let muc = json!({"ten": ten, "tep": xuong.clone().unwrap_or(goc.clone()), "tep_goc": goc,
            "tep_xuong": xuong, "tep_di_bo": rel("_di_bo"), "job_id": job_id, "uoc_tinh_usd": u});
        muc_luc.retain(|m| m["ten"] != ten.as_str());
        muc_luc.push(muc.clone());
        ghi_json_nguyen_tu(
            &da.p(REL_MUC_LUC)?,
            &json!({"nguon_tao": NCC, "model": model(cfg), "luc": bay_gio_utc(), "nhan_vat": muc_luc,
                "ghi_chu": "Mô hình Meshy theo ảnh tham chiếu. Animatic dùng 'tep' (bản có xương, đứng yên); nhân vật có phim.nhan_vat.<tên>.dong_tac thì dùng 'tep_di_bo' (có động tác đi). Mô hình nào sai: sửa ảnh (phim.nhan_vat.<tên>.anh_3d) rồi tạo lại, hoặc chọn tệp của anh ở phim.nhan_vat.<tên>.mo_hinh_3d."}),
        )?;
        ket.push(muc);
    }
    Ok(
        json!({"so_mo_hinh": ket.len(), "nhan_vat": ket, "thieu_anh": thieu,
        "ghi_chu": "Bấm Dựng animatic 3D để thấy nhân vật thật trong cảnh."}),
    )
}
