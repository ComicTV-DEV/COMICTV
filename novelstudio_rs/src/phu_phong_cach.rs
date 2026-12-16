//! Phủ phong cách bằng AI lên animatic Blender cho các shot quan trọng (giai đoạn 5, TỐN TIỀN).
//!
//! Cách làm (không cần đưa video lên mạng, chỉ dùng hai API đã nối và đã có cổng):
//! 1. Lấy khung đầu và khung cuối của clip animatic từng shot bằng FFmpeg (0 đồng).
//! 2. Gemini vẽ lại từng khung theo phong cách phim (`wf4.phong_cach`) và ảnh tham chiếu nhân vật, giữ đúng
//!    bố cục, góc máy, vị trí và tư thế của bản Blender.
//! 3. Kling dựng clip từ khung đầu đã vẽ tới khung cuối đã vẽ (`image_tail`), lời nhắc lấy từ khối
//!    điện ảnh (chuyển động máy, diễn xuất), nên chuyển động máy đi đúng hướng animatic.
//!
//! Vì sao không dùng video-to-video (Kling Omni `refer_type: base`): API đó chỉ nhận video qua đường dẫn
//! công khai, tức phải tải bản dựng lên một máy chủ ngoài; giữ dữ liệu tác phẩm trên máy thì cách hai khung
//! này an toàn hơn và rẻ hơn.
//!
//! Chọn shot: `phim3d.phu_shot` (danh sách mã shot) nếu có, không thì các shot Claude đánh dấu `cao_trao`;
//! tối đa `phim3d.so_shot_phu_toi_da` (mặc định 3). Khung cuối (`image_tail`) mặc định chỉ với Kling `-pro`. Cần cả cổng `gemini_anh` và `kling` mở, giá đã xác minh,
//! ngân sách dự án. Animatic và cài đặt không đổi thì chạy lại dùng kết quả cũ (dấu vân tay của job).

use crate::adapter::BoChuyenDoi;
use crate::buoc_claude::chay_job;
use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use crate::du_an::DuAn;
use crate::dung_phim::CongCu;
use crate::gemini_anh::GeminiAnh;
use crate::hinh_anh;
use crate::kling::{Kling, tach_model};
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::doc_shots;
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, sha256_bytes, tao_slug};
use crate::trang_thai::Job;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const THU_MUC: &str = "12_dung_phim_va_render/phu_phong_cach";
pub const REL_KET_QUA: &str = "12_dung_phim_va_render/phu_phong_cach/tap01_phu_phong_cach.json";
/// Nhãn nguồn của phần hình 3D khi mọi shot animatic đều đã được phủ (hoặc thay bằng ảnh bước 5).
pub const NGUON: &str = "phu_phong_cach";
const GD_KHUNG: &str = "phu_phong_cach_khung";
const GD_CLIP: &str = "phu_phong_cach_clip";
const THAM_CHIEU_TOI_DA: usize = 3;

/// Shot nào được phủ: danh sách tay hoặc shot cao trào, giữ thứ tự kịch bản.
pub fn chon_shot(cfg: &CauHinh, shots: &[Value]) -> Vec<String> {
    let c = &cfg.chung["phim3d"];
    let toi_da = c["so_shot_phu_toi_da"].as_u64().unwrap_or(3) as usize;
    let tay: Vec<&str> = c["phu_shot"]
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

/// Shot animatic chưa phủ dựng bằng gì: "animatic" (xem thử, chặn xuất bản) hoặc "anh_buoc_5"
/// (ảnh Gemini của bước 5, Ken Burns: phim lai xuất bản được).
pub fn shot_chua_phu(cfg: &CauHinh) -> &'static str {
    match cfg.chung["phim3d"]["shot_chua_phu"].as_str() {
        Some("anh_buoc_5") => "anh_buoc_5",
        _ => "animatic",
    }
}

/// Có dùng khung cuối không (`phim3d.phu_khung_cuoi`). Mặc định chỉ với model Kling bản `-pro`: tài liệu
/// Kling không ghi rõ bản `-std` nhận `image_tail`, gửi sai thì mất tiền ảnh Gemini mà không có clip.
fn khung_cuoi(cfg: &CauHinh) -> bool {
    cfg.chung["phim3d"]["phu_khung_cuoi"]
        .as_bool()
        .unwrap_or_else(|| hinh_anh::model_clip(cfg).ends_with("-pro"))
}

/// Tên mục (cũng là tên tệp) gắn với chính request: request khác ra tệp khác, nên dùng lại job cũ
/// (không ghi lại tệp) không bao giờ trỏ nhầm sang tệp của một job khác.
fn muc_theo_rq(goc: &str, rq: &Value) -> String {
    format!("{goc}_{}", &sha256_bytes(rq.to_string().as_bytes())[..12])
}

pub fn bat(cfg: &CauHinh) -> bool {
    hinh_anh::dung_gemini(cfg) && hinh_anh::dung_kling(cfg)
}

/// Chuyển động máy (mã trong khối điện ảnh) -> lời nhắc tiếng Anh cho Kling.
fn may_tieng_anh(m: &str) -> &'static str {
    match m {
        "pan_trai" => "the camera pans left",
        "pan_phai" => "the camera pans right",
        "tilt_len" => "the camera tilts up",
        "tilt_xuong" => "the camera tilts down",
        "dolly_vao" => "the camera dollies in slowly",
        "dolly_ra" => "the camera dollies out slowly",
        "truck_trai" => "the camera trucks left",
        "truck_phai" => "the camera trucks right",
        "crane_len" => "the camera cranes up",
        "crane_xuong" => "the camera cranes down",
        "tracking" => "the camera tracks the character",
        "vong_quanh" => "the camera orbits around the subject",
        "zoom_vao" => "slow zoom in",
        "zoom_ra" => "slow zoom out",
        _ => "static camera",
    }
}

/// Độ dài clip Kling (5 hoặc 10 giây) theo độ dài shot.
fn giay_clip(shot: &Value) -> u64 {
    if shot["thoi_luong"].as_f64().unwrap_or(5.0) > 5.5 {
        10
    } else {
        5
    }
}

fn rel_khung_goc(ma: &str, dau: bool) -> String {
    format!(
        "{THU_MUC}/_khung_goc/{ma}_{}.png",
        if dau { "dau" } else { "cuoi" }
    )
}

fn muc_khung(ma: &str, dau: bool, rq: &Value) -> String {
    muc_theo_rq(&format!("{ma}_{}", if dau { "dau" } else { "cuoi" }), rq)
}

fn rel_khung_ve(muc: &str, duoi: &str) -> String {
    format!("{THU_MUC}/{muc}.{duoi}")
}

fn tim_khung_ve(da: &DuAn, muc: &str) -> KetQua<Option<String>> {
    for d in hinh_anh::DUOI_ANH {
        let rel = rel_khung_ve(muc, d);
        if da.p(&rel)?.is_file() {
            return Ok(Some(rel));
        }
    }
    Ok(None)
}

fn rel_clip(muc: &str) -> String {
    format!("{THU_MUC}/{muc}.mp4")
}

/// Clip animatic hiện hành của từng shot: (đường dẫn, dấu băm). Animatic tắt, chưa dựng hoặc cũ -> lỗi.
fn animatic(cfg: &CauHinh, da: &DuAn) -> KetQua<BTreeMap<String, (String, String)>> {
    let Some(clip) = crate::dung_3d::clip_neu_bat(cfg, da)? else {
        return Err(Loi::DuAn(
            "phủ phong cách cần animatic Blender: bật Dựng 3D (wf7.dung_3d) trong Cài đặt rồi bấm Dựng animatic 3D"
                .into(),
        ));
    };
    let kq = doc_json(&da.p(crate::dung_3d::REL_KET_QUA)?)?;
    Ok(kq["shots"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let ma = x["ma_shot"].as_str()?;
            Some((
                ma.to_string(),
                (clip.get(ma)?.clone(), x["bam"].as_str()?.to_string()),
            ))
        })
        .collect())
}

/// Lấy khung đầu/cuối của clip animatic (0 đồng). Trả (đường dẫn, sha256).
fn cat_khung(cc: &CongCu, da: &DuAn, clip: &str, ma: &str, dau: bool) -> KetQua<(String, String)> {
    let rel = rel_khung_goc(ma, dau);
    let ra = da.p(&rel)?;
    std::fs::create_dir_all(ra.parent().expect("có thư mục cha"))?;
    let vao = da.p(clip)?.to_string_lossy().into_owned();
    let mut a: Vec<String> = vec![];
    if !dau {
        // Gần cuối clip; `-update 1` giữ khung cuối cùng đọc được.
        a.extend(["-sseof".into(), "-0.25".into()]);
    }
    a.extend(["-i".into(), vao]);
    if dau {
        a.extend(["-frames:v".into(), "1".into()]);
    } else {
        a.extend(["-update".into(), "1".into()]);
    }
    a.push(ra.to_string_lossy().into_owned());
    cc.ff(&a, None)?;
    let b = std::fs::read(&ra)?;
    Ok((rel, sha256_bytes(&b)))
}

/// Request Gemini vẽ lại một khung animatic theo phong cách phim. Khung gốc là ảnh kèm đầu tiên.
fn yeu_cau_khung(
    cfg: &CauHinh,
    shot: &Value,
    goc: &(String, String),
    tc: &BTreeMap<String, (String, String)>,
) -> Value {
    let (model, phong_cach) = hinh_anh::cau_hinh_anh(cfg);
    let mut kem = vec![json!({"ten": "layout", "tep": goc.0, "sha256": goc.1})];
    let mut ten_nv = vec![];
    for ten in shot["dien_anh"]["nhan_vat"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if let Some((rel, sha)) = tc.get(&tao_slug(ten))
            && ten_nv.len() < THAM_CHIEU_TOI_DA
        {
            kem.push(json!({"ten": ten, "tep": rel, "sha256": sha}));
            ten_nv.push(ten.to_string());
        }
    }
    let mo_ta = hinh_anh::mo_ta_shot(shot);
    let them = if ten_nv.is_empty() {
        String::new()
    } else {
        format!(
            " The other attached images are character reference sheets for: {}. Keep each character's face, hair, \
             body proportions and outfit identical to their sheet.",
            ten_nv.join(", ")
        )
    };
    let prompt = format!(
        "{phong_cach}\n\nThe FIRST attached image is a rough 3D layout render of one film shot (simple blocks and \
         grey models). Repaint it as the finished frame in the style above. Keep exactly the same composition, \
         camera angle, lens, framing, character positions, poses and light direction; replace the blocks with the \
         real characters, props and set.{them}\n\nScene: {mo_ta}\n\nWide 16:9 frame. Do not draw any text, \
         captions, letters, logos or watermarks."
    );
    json!({"model": model, "prompt": prompt, "aspectRatio": "16:9", "anh_tham_chieu": kem})
}

/// Request Kling dựng clip từ khung đầu (và khung cuối) đã vẽ.
fn yeu_cau_clip(
    model: &str,
    shot: &Value,
    dau: &(String, String),
    cuoi: Option<&(String, String)>,
) -> Value {
    let d = &shot["dien_anh"];
    let may = may_tieng_anh(d["chuyen_dong_may"].as_str().unwrap_or("tinh"));
    let dien: String = d["dien_xuat"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(200)
        .collect();
    let canh: String = hinh_anh::mo_ta_shot(shot).chars().take(300).collect();
    let mut rq = json!({"model": model, "anh": dau.0, "anh_sha256": dau.1, "duration": giay_clip(shot),
        "prompt": format!("Cinematic shot, {may}. {canh} Acting: {dien}. Keep characters consistent, smooth natural motion."),
        "negative_prompt": "text, captions, watermark, distorted faces, extra limbs, morphing, flicker"});
    if let Some(c) = cuoi {
        rq["anh_cuoi"] = json!(c.0);
        rq["anh_cuoi_sha256"] = json!(c.1);
    }
    rq
}

fn model_clip(cfg: &CauHinh) -> KetQua<String> {
    let m = hinh_anh::model_clip(cfg);
    if tach_model(&m).is_none() {
        return Err(Loi::CauHinh(format!(
            "wf4.clip_model '{m}' không hợp lệ (dạng <model>-std hoặc <model>-pro)"
        )));
    }
    Ok(m)
}

fn usd_clip(cfg: &CauHinh, model: &str, giay: u64) -> KetQua<f64> {
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, crate::kling::NCC, model)?;
    Ok(chi_phi::usd_token(gia, giay, 0, 0, 0))
}

/// Ước tính cho giao diện và `--uoc-tinh`, không gửi gì, không ghi tệp.
/// Ảnh tính theo prompt dài nhất có thể (khung gốc chưa cắt thì chưa biết sha, không ảnh hưởng giá).
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn) -> Value {
    let mut v = json!({"cong_mo": bat(cfg), "co_khoa_anh": crate::gemini_anh::co_khoa(cfg),
        "co_khoa_clip": crate::kling::co_khoa(cfg), "shot_chua_phu": shot_chua_phu(cfg)});
    let shots = match doc_shots(da) {
        Ok(s) => s,
        Err(e) => {
            v["loi"] = json!(e.to_string());
            return v;
        }
    };
    let chon = chon_shot(cfg, &shots);
    v["so_shot"] = json!(chon.len());
    v["shot"] = json!(chon);
    // Giá chưa xác minh không chặn việc xem số shot: báo riêng ở `loi_gia`.
    let gia = (|| -> KetQua<Value> {
        let model = model_clip(cfg)?;
        let tc = hinh_anh::tham_chieu_theo_ten(cfg, da)?;
        let so_khung = if khung_cuoi(cfg) { 2.0 } else { 1.0 };
        let mut usd = 0.0;
        for ma in &chon {
            let Some(sh) = shots.iter().find(|s| s["ma_shot"] == ma.as_str()) else {
                continue;
            };
            let rq = yeu_cau_khung(cfg, sh, &(String::new(), String::new()), &tc);
            usd += hinh_anh::uoc_tinh_usd(cfg, &rq)? * so_khung
                + usd_clip(cfg, &model, giay_clip(sh))?;
        }
        Ok(json!({"usd_toi_da": (usd * 1e4).ceil() / 1e4, "model_clip": model}))
    })();
    match gia {
        Ok(x) => {
            v["usd_toi_da"] = x["usd_toi_da"].clone();
            v["model_clip"] = x["model_clip"].clone();
        }
        Err(e) => v["loi_gia"] = json!(e.to_string()),
    }
    v
}

struct GiaiDoanKhung;

impl GiaiDoan for GiaiDoanKhung {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        hinh_anh::giai_ma(ph)
            .map(|_| ph.clone())
            .map_err(|e| vec![e])
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let muc = job.thong_tin["muc"].as_str().unwrap_or("x");
        let (duoi, b) = hinh_anh::giai_ma(kq).map_err(Loi::DieuPhoi)?;
        for d in hinh_anh::DUOI_ANH.iter().filter(|d| **d != duoi) {
            let cu = da.p(&rel_khung_ve(muc, d))?;
            if cu.is_file() {
                std::fs::remove_file(cu)?;
            }
        }
        let rel = rel_khung_ve(muc, duoi);
        let p = da.p(&rel)?;
        std::fs::create_dir_all(p.parent().expect("có thư mục cha"))?;
        let tam = p.with_extension(format!("{duoi}.tam"));
        std::fs::write(&tam, b)?;
        std::fs::rename(&tam, &p)?;
        Ok(json!({"tep": rel}))
    }
}

struct GiaiDoanClip;

impl GiaiDoan for GiaiDoanClip {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        hinh_anh::giai_ma_clip(ph)
            .map(|_| ph.clone())
            .map_err(|e| vec![e])
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let rel = rel_clip(job.thong_tin["muc"].as_str().unwrap_or("x"));
        let p = da.p(&rel)?;
        std::fs::create_dir_all(p.parent().expect("có thư mục cha"))?;
        let b = hinh_anh::giai_ma_clip(kq).map_err(Loi::DieuPhoi)?;
        let tam = p.with_extension("mp4.tam");
        std::fs::write(&tam, b)?;
        std::fs::rename(&tam, &p)?;
        Ok(json!({"tep": rel}))
    }
}

/// Phủ phong cách cho các shot đã chọn (gửi Gemini rồi Kling). Cổng `gemini_anh` và `kling` phải mở.
pub fn tao(cfg: &CauHinh, da: &DuAn, bao: &mut dyn FnMut(String)) -> KetQua<Value> {
    if !bat(cfg) {
        return Err(Loi::DuAn(
            "phủ phong cách tốn tiền và cần cả cổng gemini_anh lẫn cổng kling mở: dán khóa ở trang Kết nối API rồi mở cổng bằng lệnh ở đó"
                .into(),
        ));
    }
    let anim = animatic(cfg, da)?;
    let shots = doc_shots(da)?;
    let chon = chon_shot(cfg, &shots);
    if chon.is_empty() {
        return Err(Loi::DuAn(
            "chưa có shot nào để phủ: kịch bản không có shot cao trào, hoặc ghi danh sách vào phim3d.phu_shot"
                .into(),
        ));
    }
    let thieu: Vec<&str> = chon
        .iter()
        .filter(|m| !anim.contains_key(*m))
        .map(String::as_str)
        .collect();
    if !thieu.is_empty() {
        return Err(Loi::DuAn(format!(
            "shot {} chưa có animatic: bấm Dựng animatic 3D trước",
            thieu.join(", ")
        )));
    }
    let model = model_clip(cfg)?;
    let tc = hinh_anh::tham_chieu_theo_ten(cfg, da)?;
    let cc = CongCu::tim(cfg)?;
    let cuoi = khung_cuoi(cfg);

    // Cắt khung và lập mọi request TRƯỚC khi gửi gì: giá chưa xác minh thì dừng, chưa tốn đồng nào.
    let mut viec = vec![];
    for ma in &chon {
        let sh = shots
            .iter()
            .find(|s| s["ma_shot"] == ma.as_str())
            .expect("shot đã chọn có trong kịch bản");
        let (clip, bam) = &anim[ma];
        let goc_dau = cat_khung(&cc, da, clip, ma, true)?;
        let goc_cuoi = if cuoi {
            Some(cat_khung(&cc, da, clip, ma, false)?)
        } else {
            None
        };
        let rq_dau = yeu_cau_khung(cfg, sh, &goc_dau, &tc);
        let rq_cuoi = goc_cuoi.as_ref().map(|g| yeu_cau_khung(cfg, sh, g, &tc));
        let usd_anh = hinh_anh::uoc_tinh_usd(cfg, &rq_dau)?;
        let usd_c = usd_clip(cfg, &model, giay_clip(sh))?;
        viec.push((ma.clone(), sh, bam.clone(), rq_dau, rq_cuoi, usd_anh, usd_c));
    }

    let mut bdp = BoDieuPhoi::new(cfg, da);
    let anh: Arc<dyn BoChuyenDoi> =
        Arc::new(GeminiAnh::tu_cau_hinh(cfg)?.voi_du_an(da.thu_muc.clone()));
    let kl: Arc<dyn BoChuyenDoi> = Arc::new(Kling::tu_cau_hinh(cfg, da.thu_muc.clone())?);
    bdp.bo_chuyen_doi.insert(crate::gemini_anh::NCC.into(), anh);
    bdp.bo_chuyen_doi.insert(crate::kling::NCC.into(), kl);
    bdp.giai_doan
        .insert(GD_KHUNG.into(), Arc::new(GiaiDoanKhung));
    bdp.giai_doan.insert(GD_CLIP.into(), Arc::new(GiaiDoanClip));

    let n = viec.len();
    let (mut ket, mut tong) = (vec![], 0.0);
    for (i, (ma, sh, bam, rq_dau, rq_cuoi, usd_anh, usd_c)) in viec.into_iter().enumerate() {
        let ve = |muc: String, rq: Value| -> KetQua<(String, String, String)> {
            let job = chay_job(
                &bdp,
                crate::gemini_anh::NCC,
                GD_KHUNG,
                &muc,
                "tao_tai_san_noi_bo",
                rq,
                usd_anh,
            )?;
            let rel = tim_khung_ve(da, &muc)?
                .ok_or_else(|| Loi::DuAn(format!("job {job} xong nhưng không thấy khung {muc}")))?;
            let sha = sha256_bytes(&std::fs::read(da.p(&rel)?)?);
            Ok((rel, sha, job))
        };
        bao(format!(
            "Phủ phong cách {}/{n}: vẽ lại khung shot {ma}",
            i + 1
        ));
        let (dau, sha_dau, job_dau) = ve(muc_khung(&ma, true, &rq_dau), rq_dau)?;
        let ket_cuoi = match rq_cuoi {
            Some(rq) => Some(ve(muc_khung(&ma, false, &rq), rq)?),
            None => None,
        };
        tong += usd_anh * if ket_cuoi.is_some() { 2.0 } else { 1.0 };
        bao(format!(
            "Phủ phong cách {}/{n}: Kling dựng clip shot {ma} (có thể mất vài phút)",
            i + 1
        ));
        let cuoi_ref = ket_cuoi.as_ref().map(|(r, s, _)| (r.clone(), s.clone()));
        let rq = yeu_cau_clip(&model, sh, &(dau.clone(), sha_dau), cuoi_ref.as_ref());
        let muc_clip = muc_theo_rq(&ma, &rq);
        let job_clip = chay_job(
            &bdp,
            crate::kling::NCC,
            GD_CLIP,
            &muc_clip,
            "tao_tai_san_noi_bo",
            rq,
            usd_c,
        )?;
        tong += usd_c;
        let clip = rel_clip(&muc_clip);
        if !da.p(&clip)?.is_file() {
            return Err(Loi::DuAn(format!(
                "job {job_clip} xong nhưng không thấy clip của {ma}"
            )));
        }
        ket.push(json!({"ma_shot": ma, "bam_animatic": bam, "khung_dau": dau,
            "khung_cuoi": ket_cuoi.as_ref().map(|k| k.0.clone()), "clip": clip,
            "job_khung": [job_dau, ket_cuoi.map(|k| k.2)], "job_clip": job_clip,
            "uoc_tinh_usd": usd_anh * if cuoi { 2.0 } else { 1.0 } + usd_c}));
    }
    ghi_json_nguyen_tu(
        &da.p(REL_KET_QUA)?,
        &json!({"nguon_tao": NGUON, "luc": bay_gio_utc(), "model_anh": hinh_anh::cau_hinh_anh(cfg).0,
            "model_clip": model, "shots": ket, "uoc_tinh_toi_da_usd": tong,
            "ghi_chu": "Clip AI phủ lên animatic Blender. Người xem lại từng shot rồi duyệt; shot sai thì sửa kịch bản/Bible, dựng lại animatic rồi phủ lại."}),
    )?;
    Ok(
        json!({"so_shot": ket.len(), "shots": ket, "uoc_tinh_toi_da_usd": tong,
        "ghi_chu": "Bấm Dựng phim để thay animatic của các shot này bằng clip đã phủ."}),
    )
}

/// Clip đã phủ của từng shot mà animatic hiện hành còn khớp (dấu băm), kèm danh sách shot đã phủ nhưng
/// animatic đổi sau đó. Shot cũ KHÔNG dùng clip phủ (lùi về khối hoặc ảnh bước 5, xem thử vẫn dựng được 0 đồng);
/// bước Dựng phim ghi danh sách này để người biết cần phủ lại. Chưa phủ lần nào -> rỗng.
pub fn clip_theo_shot(
    cfg: &CauHinh,
    da: &DuAn,
    anim: &BTreeMap<String, String>,
) -> KetQua<(BTreeMap<String, String>, Vec<String>)> {
    let p = da.p(REL_KET_QUA)?;
    if !p.is_file() {
        return Ok((BTreeMap::new(), vec![]));
    }
    let kq = doc_json(&p)?;
    let bam_hien: BTreeMap<String, String> =
        doc_json(&da.p(crate::dung_3d::REL_KET_QUA)?)?["shots"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| Some((x["ma_shot"].as_str()?.into(), x["bam"].as_str()?.into())))
            .collect();
    let chon = chon_shot(cfg, &doc_shots(da)?);
    let (mut ds, mut cu) = (BTreeMap::new(), vec![]);
    for x in kq["shots"].as_array().into_iter().flatten() {
        let (Some(ma), Some(clip)) = (x["ma_shot"].as_str(), x["clip"].as_str()) else {
            continue;
        };
        // Shot không còn trong kịch bản hoặc không còn được chọn: bỏ qua (không dùng).
        if !anim.contains_key(ma) || !chon.iter().any(|c| c == ma) {
            continue;
        }
        if bam_hien.get(ma).map(String::as_str) == x["bam_animatic"].as_str()
            && da.p(clip)?.is_file()
        {
            ds.insert(ma.to_string(), clip.to_string());
        } else {
            cu.push(ma.to_string());
        }
    }
    Ok((ds, cu))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn do_dai_clip_theo_shot() {
        assert_eq!(giay_clip(&json!({"thoi_luong": 4.0})), 5);
        assert_eq!(giay_clip(&json!({"thoi_luong": 5.5})), 5);
        assert_eq!(giay_clip(&json!({"thoi_luong": 7.2})), 10);
        assert_eq!(giay_clip(&json!({})), 5);
    }

    #[test]
    fn may_co_loi_nhac_cho_moi_ma() {
        for m in crate::dien_anh::ma_chuyen_dong_may() {
            let s = may_tieng_anh(m);
            assert!(!s.is_empty());
            if m != "tinh" {
                assert_ne!(s, "static camera", "{m}");
            }
        }
    }

    #[test]
    fn ten_tep_theo_request() {
        let a = json!({"anh_sha256": "1"});
        let b = json!({"anh_sha256": "2"});
        assert_ne!(muc_theo_rq("C01S01", &a), muc_theo_rq("C01S01", &b));
        assert_eq!(muc_theo_rq("C01S01", &a), muc_theo_rq("C01S01", &a));
        assert!(muc_khung("C01S01", true, &a).starts_with("C01S01_dau_"));
    }

    #[test]
    fn clip_kem_khung_cuoi_khi_co() {
        let sh = json!({"thoi_luong": 8.0, "mo_ta_hinh": "a hero", "dien_anh": {"chuyen_dong_may": "dolly_vao", "dien_xuat": "smiles"}});
        let dau = ("a.png".to_string(), "s1".to_string());
        let cuoi = ("b.png".to_string(), "s2".to_string());
        let rq = yeu_cau_clip("kling-v3-std", &sh, &dau, Some(&cuoi));
        assert_eq!(rq["duration"], 10);
        assert_eq!(rq["anh_cuoi"], "b.png");
        assert_eq!(rq["anh_cuoi_sha256"], "s2");
        assert!(rq["prompt"].as_str().unwrap().contains("dollies in"));
        let rq = yeu_cau_clip("kling-v3-std", &sh, &dau, None);
        assert!(rq.get("anh_cuoi").is_none());
    }
}
