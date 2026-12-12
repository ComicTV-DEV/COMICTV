//! Giai đoạn 3: bước 6 (Lồng tiếng) đọc bằng giọng thật qua Google Cloud TTS.
//!
//! Chỉ chạy khi chủ dự án đã mở cổng `google_tts`. Mỗi shot là một job của bộ điều phối (ước tính
//! trước, cổng quyền/chi phí/kết nối, lưu phản hồi, chạy lại cùng nội dung thì dùng lại, không trả
//! tiền hai lần). Sau đó đo độ dài từng câu đọc, kéo dài shot nếu giọng dài hơn kịch bản, rồi ghép
//! thành một rãnh lời đọc và tạo phụ đề theo đúng mốc đó.

use crate::adapter::BoChuyenDoi;
use crate::buoc_claude::chay_job;
use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::cong::cong_ket_noi_ngoai;
use crate::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use crate::du_an::DuAn;
use crate::dung_phim::{CongCu, tao_srt};
use crate::google_tts::{GoogleTts, NCC, loai_giong, so_ky_tu};
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{CAC_BUOC, NHAC_THU_VIEN, TAP, dam_bao_nhac, doc_shots, moc_phu_de};
use crate::tien_ich::{ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu};
use crate::trang_thai::Job;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

const GIAI_DOAN: &str = "long_tieng_tts";
const REL_GIONG: &str = "10_am_thanh_va_long_tieng/tap01_giong_doc.wav";
const REL_PHU_DE: &str = "10_am_thanh_va_long_tieng/tap01_phu_de.srt";
/// Lời đọc bắt đầu 0,2 giây sau đầu shot; shot sau chồng 0,5 giây chuyển cảnh; chừa 0,1 giây nghỉ.
const DEM_SHOT_GIAY: f64 = 0.8;

/// Cổng đã mở cho Google TTS chưa: công tắc DUY NHẤT giữa giọng giả lập và giọng thật.
pub fn dung_tts(cfg: &CauHinh) -> bool {
    cong_ket_noi_ngoai(&cfg.cong, NCC, true).dat
}

struct CauHinhGiong {
    giong_dan: String,
    giong_thoai: String,
}

/// `wf5` trong cau_hinh.json; thiếu thì dùng giọng WaveNet nữ (rẻ, trong phần miễn phí hằng tháng).
fn cau_hinh_giong(cfg: &CauHinh) -> CauHinhGiong {
    let c = &cfg.chung["wf5"];
    let giong_dan = c["giong_dan"]
        .as_str()
        .unwrap_or("vi-VN-Wavenet-A")
        .to_string();
    CauHinhGiong {
        giong_thoai: c["giong_thoai"].as_str().unwrap_or(&giong_dan).to_string(),
        giong_dan,
    }
}

/// (giọng dẫn, giọng thoại) đang chọn.
pub(crate) fn giong_dang_chon(cfg: &CauHinh) -> (String, String) {
    let g = cau_hinh_giong(cfg);
    (g.giong_dan, g.giong_thoai)
}

/// Câu cần đọc của một shot: lời dẫn (bản Claude) hoặc phụ đề (bản giả lập). Chuẩn hóa NFC để
/// đếm ký tự (và tính tiền) đúng như Google đếm.
fn loi_doc(shot: &Value) -> String {
    shot["loi_dan"]
        .as_str()
        .or(shot["phu_de"].as_str())
        .unwrap_or("")
        .trim()
        .nfc()
        .collect()
}

/// `vi-VN-Wavenet-A` -> `vi-VN`.
fn ma_ngon_ngu(giong: &str) -> String {
    giong.splitn(3, '-').take(2).collect::<Vec<_>>().join("-")
}

/// (mã shot, request) cho mọi shot có lời. Giọng không rõ loại giá -> lỗi trước khi gửi gì.
fn yeu_cau(cfg: &CauHinh, shots: &[Value]) -> KetQua<Vec<(String, Value)>> {
    let g = cau_hinh_giong(cfg);
    let mut ds = vec![];
    for s in shots {
        let text = loi_doc(s);
        if text.is_empty() {
            continue;
        }
        let giong = if s["loai_loi"] == "thoai" {
            &g.giong_thoai
        } else {
            &g.giong_dan
        };
        let rq = json!({"model": loai_giong(giong)?, "input": {"text": text},
            "voice": {"languageCode": ma_ngon_ngu(giong), "name": giong},
            "audioConfig": {"audioEncoding": "MP3", "sampleRateHertz": 24000}});
        ds.push((s["ma_shot"].as_str().unwrap_or("S").to_string(), rq));
    }
    Ok(ds)
}

/// USD của một request theo giá niêm yết (không trừ phần miễn phí). Giá chưa xác minh -> lỗi.
fn uoc_tinh_usd(cfg: &CauHinh, rq: &Value) -> KetQua<f64> {
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, NCC, rq["model"].as_str().unwrap_or(""))?;
    Ok(chi_phi::usd_token(gia, so_ky_tu(rq), 0, 0, 0))
}

fn rel_clip(ma_shot: &str) -> String {
    format!("10_am_thanh_va_long_tieng/tts/{ma_shot}.mp3")
}

fn giai_ma(ph: &Value) -> Result<Vec<u8>, String> {
    let a = ph["audioContent"].as_str().ok_or("thiếu audioContent")?;
    let b = B64
        .decode(a)
        .map_err(|e| format!("audioContent không phải base64: {e}"))?;
    if b.len() < 100 {
        return Err(format!("âm thanh quá ngắn ({} byte)", b.len()));
    }
    Ok(b)
}

struct GiaiDoanTts;

impl GiaiDoan for GiaiDoanTts {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        giai_ma(ph).map(|_| ph.clone()).map_err(|e| vec![e])
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let rel = rel_clip(job.thong_tin["muc"].as_str().unwrap_or("x"));
        let p = da.p(&rel)?;
        std::fs::create_dir_all(p.parent().expect("có thư mục cha"))?;
        let du_lieu = giai_ma(kq).map_err(Loi::DieuPhoi)?;
        let tam = p.with_extension("mp3.tam");
        std::fs::write(&tam, du_lieu)?;
        std::fs::rename(&tam, &p)?;
        Ok(json!({"tep": rel}))
    }
}

/// Độ dài mới của shot: đủ cho câu đọc, không ngắn hơn kịch bản.
fn thoi_luong_moi(goc: f64, giay_doc: Option<f64>) -> f64 {
    let can = giay_doc.map_or(0.0, |g| g + DEM_SHOT_GIAY);
    (goc.max(can) * 10.0).ceil() / 10.0
}

/// Mốc bắt đầu từng shot trên dòng thời gian (shot sau chồng 0,5 giây chuyển cảnh).
fn moc_bat_dau(thoi_luong: &[f64]) -> Vec<f64> {
    let mut t = 0.0;
    thoi_luong
        .iter()
        .enumerate()
        .map(|(i, d)| {
            let bd = if i == 0 { t } else { t - 0.5 };
            t = bd + d;
            bd
        })
        .collect()
}

pub fn buoc_long_tieng_that(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let shots = doc_shots(da)?;
    let ds = yeu_cau(cfg, &shots)?;
    if ds.is_empty() {
        return Err(Loi::DuAn("kịch bản không có câu nào để đọc".into()));
    }
    let cc = CongCu::tim(cfg)?;
    let api: Arc<dyn BoChuyenDoi> = Arc::new(GoogleTts::tu_cau_hinh(cfg)?);
    let mut bdp = BoDieuPhoi::new(cfg, da);
    bdp.bo_chuyen_doi.insert(NCC.into(), api);
    bdp.giai_doan
        .insert(GIAI_DOAN.into(), Arc::new(GiaiDoanTts));
    let (mut tong_usd, mut tong_ky_tu, mut jobs) = (0.0, 0, vec![]);
    let mut giay_doc = std::collections::BTreeMap::new();
    for (ma, rq) in ds {
        let usd = uoc_tinh_usd(cfg, &rq)?;
        tong_usd += usd;
        tong_ky_tu += so_ky_tu(&rq);
        let giong = rq["voice"]["name"].clone();
        let job_id = chay_job(&bdp, NCC, GIAI_DOAN, &ma, "tao_tai_san_noi_bo", rq, usd)?;
        let g = cc.thong_tin(&da.p(&rel_clip(&ma))?)?.thoi_luong;
        if g <= 0.0 {
            return Err(Loi::DuAn(format!("không đo được độ dài câu đọc của {ma}")));
        }
        jobs.push(json!({"ma_shot": ma, "job_id": job_id, "giong": giong, "giay_doc": g, "uoc_tinh_usd": usd}));
        giay_doc.insert(ma, g);
    }

    // Kéo dài shot theo giọng thật, rồi tính phụ đề và rãnh lời đọc theo cùng mốc thời gian.
    let ma_shot = |s: &Value| s["ma_shot"].as_str().unwrap_or("S").to_string();
    let thoi_luong: Vec<f64> = shots
        .iter()
        .map(|s| {
            thoi_luong_moi(
                s["thoi_luong"].as_f64().unwrap_or(3.0),
                giay_doc.get(&ma_shot(s)).copied(),
            )
        })
        .collect();
    let shots_moi: Vec<Value> = shots
        .iter()
        .zip(&thoi_luong)
        .map(|(s, d)| {
            let mut s = s.clone();
            s["thoi_luong"] = json!(d);
            s
        })
        .collect();
    let (cau, tong) = moc_phu_de(&shots_moi);
    ghi_van_ban_nguyen_tu(&da.p(REL_PHU_DE)?, &tao_srt(&cau))?;

    let bat_dau = moc_bat_dau(&thoi_luong);
    let (mut args, mut loc, mut nhan) = (vec![], String::new(), String::new());
    let mut k = 0;
    for (s, bd) in shots.iter().zip(&bat_dau) {
        let ma = ma_shot(s);
        if !giay_doc.contains_key(&ma) {
            continue;
        }
        args.extend([
            "-i".into(),
            da.p(&rel_clip(&ma))?.to_string_lossy().into_owned(),
        ]);
        let ms = ((bd + 0.2) * 1000.0).round() as u64;
        loc.push_str(&format!("[{k}:a]aresample=48000,adelay={ms}[a{k}];"));
        nhan.push_str(&format!("[a{k}]"));
        k += 1;
    }
    loc.push_str(&format!(
        "{nhan}amix=inputs={k}:normalize=0:dropout_transition=0,apad[ra]"
    ));
    args.extend([
        "-filter_complex".into(),
        loc,
        "-map".into(),
        "[ra]".into(),
        "-t".into(),
        format!("{:.2}", tong + 0.5),
        "-ac".into(),
        "2".into(),
        "-ar".into(),
        "48000".into(),
        da.p(REL_GIONG)?.to_string_lossy().into_owned(),
    ]);
    cc.ff(&args, None)?;
    dam_bao_nhac(cfg, &cc)?;

    let dong_shot: Vec<Value> = shots
        .iter()
        .zip(&thoi_luong)
        .map(|(s, d)| json!({"ma_shot": s["ma_shot"], "loi": loi_doc(s), "thoi_luong": d}))
        .collect();
    let g = cau_hinh_giong(cfg);
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[5].moc)?,
        &json!({"tap": TAP, "nguon_tao": "google_tts", "giong_dan": g.giong_dan, "giong_thoai": g.giong_thoai,
            "loi_doc": REL_GIONG, "phu_de": REL_PHU_DE, "nhac": format!("@thu_vien/{NHAC_THU_VIEN}"),
            "thoi_luong_giay": tong, "shots": dong_shot, "jobs": jobs,
            "so_ky_tu": tong_ky_tu, "uoc_tinh_toi_da_usd": tong_usd,
            "ghi_chu": "Giọng Google TTS. Độ dài shot đã kéo theo lời đọc; sửa kịch bản thì chạy lại bước này."}),
    )?;
    Ok(
        json!({"che_do": "google_tts", "giong": g.giong_dan, "so_cau": jobs.len(), "so_ky_tu": tong_ky_tu,
        "uoc_tinh_toi_da_usd": tong_usd, "thoi_luong_giay": (tong * 10.0).round() / 10.0}),
    )
}

/// Độ dài shot do bước 6 tính theo giọng thật, nếu có. Kịch bản đổi sau khi lồng tiếng
/// (khác mã shot hoặc lời) -> lỗi, để không dựng phim với lời đọc lệch hình.
pub fn thoi_luong_khop(lt: &Value, shots: &[Value]) -> KetQua<Option<Vec<f64>>> {
    let Some(ds) = lt["shots"].as_array() else {
        return Ok(None);
    };
    let khop = ds.len() == shots.len()
        && ds
            .iter()
            .zip(shots)
            .all(|(a, s)| a["ma_shot"] == s["ma_shot"] && a["loi"] == loi_doc(s).as_str());
    if !khop {
        return Err(Loi::DuAn(
            "kịch bản đã đổi sau khi lồng tiếng: chạy lại bước 6 \"Lồng tiếng\" trước khi dựng phim"
                .into(),
        ));
    }
    Ok(Some(
        ds.iter()
            .map(|a| a["thoi_luong"].as_f64().unwrap_or(3.0))
            .collect(),
    ))
}

/// Ước tính cho giao diện, trước khi bấm Chạy. Không gửi gì đi.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn) -> Value {
    uoc_tinh_voi(cfg, da, false)
}

/// `bo_qua_cong`: ước tính cả khi cổng đóng (trang Cài đặt, lệnh `san-sang`), không gửi gì đi.
pub fn uoc_tinh_voi(cfg: &CauHinh, da: &DuAn, bo_qua_cong: bool) -> Value {
    if !bo_qua_cong && !dung_tts(cfg) {
        return json!({"che_do": "gia_lap"});
    }
    let kq = doc_shots(da).and_then(|s| yeu_cau(cfg, &s)).and_then(|ds| {
        let usd = ds
            .iter()
            .map(|(_, r)| uoc_tinh_usd(cfg, r))
            .sum::<KetQua<f64>>()?;
        let ky_tu: u64 = ds.iter().map(|(_, r)| so_ky_tu(r)).sum();
        Ok(json!({"so_cau": ds.len(), "so_ky_tu": ky_tu, "usd_toi_da": (usd * 1e4).ceil() / 1e4}))
    });
    let mut v = kq.unwrap_or_else(|e| json!({"loi": e.to_string()}));
    v["che_do"] = json!("google_tts");
    v["giong"] = json!(cau_hinh_giong(cfg).giong_dan);
    v["co_khoa"] = json!(crate::google_tts::co_khoa(cfg));
    v["ngan_sach_du_an"] = json!(da.ngan_sach_usd());
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keo_dai_shot_theo_giong() {
        assert_eq!(thoi_luong_moi(3.0, None), 3.0);
        assert_eq!(thoi_luong_moi(3.0, Some(1.5)), 3.0);
        assert_eq!(thoi_luong_moi(3.0, Some(4.03)), 4.9);
    }

    #[test]
    fn moc_bat_dau_tru_chong_canh() {
        assert_eq!(moc_bat_dau(&[3.0, 4.0, 2.0]), vec![0.0, 2.5, 6.0]);
    }

    #[test]
    fn ngon_ngu_tu_ten_giong() {
        assert_eq!(ma_ngon_ngu("vi-VN-Wavenet-A"), "vi-VN");
        assert_eq!(ma_ngon_ngu("vi-VN-Chirp3-HD-Achernar"), "vi-VN");
    }

    #[test]
    fn kich_ban_doi_thi_khong_dung_do_dai_cu() {
        let shots = vec![json!({"ma_shot": "C01S01", "loi_dan": "Xin chào.", "thoi_luong": 3.0})];
        let lt = json!({"shots": [{"ma_shot": "C01S01", "loi": "Xin chào.", "thoi_luong": 4.2}]});
        assert_eq!(thoi_luong_khop(&lt, &shots).unwrap(), Some(vec![4.2]));
        let doi = vec![json!({"ma_shot": "C01S01", "loi_dan": "Tạm biệt.", "thoi_luong": 3.0})];
        assert!(thoi_luong_khop(&lt, &doi).is_err());
        assert_eq!(thoi_luong_khop(&json!({}), &shots).unwrap(), None);
    }

    #[test]
    fn giai_ma_am_thanh() {
        assert!(giai_ma(&json!({"audioContent": "!!"})).is_err());
        assert!(giai_ma(&json!({"audioContent": B64.encode([1u8; 10])})).is_err());
        assert_eq!(
            giai_ma(&json!({"audioContent": B64.encode([1u8; 200])}))
                .unwrap()
                .len(),
            200
        );
    }
}
