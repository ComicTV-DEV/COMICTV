//! Trang Cài đặt và kiểm tra "sẵn sàng chạy thật".
//!
//! Cài đặt chỉ đổi lựa chọn sản xuất trong `01_cau_hinh/cau_hinh.json` (model, giọng, nhạc nền).
//! Cố ý KHÔNG có: mở/đóng cổng, đặt ngân sách, xác minh giá. Ba việc đó chỉ chủ dự án làm bằng dòng
//! lệnh, có hỏi xác nhận. Khóa API dán ở trang Kết nối API (`bang_dieu_khien::ghi_khoa`), chỉ ghi vào
//! tệp bí mật ngoài dự án và không bao giờ đọc ra.
//!
//! Sẵn sàng: với từng phần trả phí (Claude, Google TTS, Gemini, Kling) cho biết đơn giá đang ghi, đã xác
//! minh chưa, có khóa chưa (không đọc ra giá trị), cổng mở chưa, ước tính USD tối đa cho tập hiện tại,
//! và danh sách lệnh còn phải chạy. Không gửi gì ra ngoài.

use crate::cau_hinh::{CauHinh, TEP_CAU_HINH};
use crate::cong::{cong_ket_noi_ngoai, cong_quyen};
use crate::du_an::DuAn;
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{NHAC_THU_VIEN, ten_nhac_hop_le};
use crate::tien_ich::{doc_json, ghi_json_nguyen_tu};
use crate::{
    buoc_claude, chi_phi, claude, gemini_anh, google_tts, hinh_anh, kling, long_tieng, meshy,
};
use serde_json::{Map, Value, json};

/// Giọng tiếng Việt gợi ý (người dùng vẫn gõ được tên giọng khác cùng loại có giá).
const GIONG_GOI_Y: [&str; 10] = [
    "vi-VN-Standard-A",
    "vi-VN-Standard-B",
    "vi-VN-Standard-C",
    "vi-VN-Standard-D",
    "vi-VN-Wavenet-A",
    "vi-VN-Wavenet-B",
    "vi-VN-Wavenet-C",
    "vi-VN-Wavenet-D",
    "vi-VN-Neural2-A",
    "vi-VN-Neural2-D",
];

fn khoa_bang_gia(cfg: &CauHinh, ncc: &str) -> Vec<String> {
    cfg.nha_cung_cap["nha_cung_cap"][ncc]["bang_gia"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

/// Tệp nhạc anh đã chép vào thư viện (bỏ nhạc thử tự tạo).
fn ds_nhac(cfg: &CauHinh) -> Vec<String> {
    let thu_muc = cfg.duong_dan("thu_vien").join("nhac");
    let thu = NHAC_THU_VIEN.trim_start_matches("nhac/");
    let mut ds: Vec<String> = std::fs::read_dir(thu_muc)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|t| t != thu && ten_nhac_hop_le(t))
        .collect();
    ds.sort();
    ds
}

/// Giá trị đang dùng và các lựa chọn, cho trang Cài đặt.
pub fn doc(cfg: &CauHinh) -> Value {
    let (bible, kich_ban) = buoc_claude::model_cac_buoc(cfg);
    let (giong_dan, giong_thoai) = long_tieng::giong_dang_chon(cfg);
    let (anh, phong_cach) = hinh_anh::cau_hinh_anh(cfg);
    let wf4 = &cfg.chung["wf4"];
    let wf5 = &cfg.chung["wf5"];
    json!({
        "gia_tri": {
            "claude_bible": bible, "claude_kich_ban": kich_ban,
            "anh_model": anh, "phong_cach": phong_cach,
            "clip_model": hinh_anh::model_clip(cfg), "so_clip_toi_da": wf4["so_clip_toi_da"].as_u64().unwrap_or(3),
            "giong_dan": giong_dan, "giong_thoai": giong_thoai,
            "nhac_nen": wf5["nhac_nen"].as_str().unwrap_or(""),
            "am_luong_nhac": crate::quy_trinh::am_luong_nhac(cfg),
            "dung_3d": crate::dung_3d::bat(cfg),
            "phim3d_rong": crate::dung_3d::khung_render(cfg).rong,
            "phim3d_dong_co": crate::dung_3d::khung_render(cfg).dong_co,
            "phim3d_thiet_bi": crate::dung_3d::khung_render(cfg).thiet_bi,
            "meshy_model": crate::mo_hinh_3d::model(cfg),
            "shot_chua_phu": crate::phu_phong_cach::shot_chua_phu(cfg),
            "so_shot_phu_toi_da": cfg.chung["phim3d"]["so_shot_phu_toi_da"].as_u64().unwrap_or(3),
        },
        "lua_chon": {
            "claude": khoa_bang_gia(cfg, claude::NCC),
            "anh": khoa_bang_gia(cfg, gemini_anh::NCC),
            "clip": khoa_bang_gia(cfg, kling::NCC),
            "meshy": khoa_bang_gia(cfg, meshy::NCC),
            "giong": GIONG_GOI_Y,
            "nhac": ds_nhac(cfg),
        },
        "thu_muc_nhac": cfg.duong_dan("thu_vien").join("nhac").to_string_lossy(),
        "co_blender": crate::hang_phim::tim_blender(cfg).map(|(_, v)| v),
    })
}

fn chuoi<'a>(v: &'a Value, ten: &str) -> KetQua<&'a str> {
    v.as_str()
        .map(str::trim)
        .ok_or_else(|| Loi::CauHinh(format!("{ten} phải là chữ")))
}

fn trong_danh_sach(cfg: &CauHinh, ncc: &str, gt: &str, ten: &str) -> KetQua<()> {
    if khoa_bang_gia(cfg, ncc).iter().any(|k| k == gt) {
        Ok(())
    } else {
        Err(Loi::CauHinh(format!(
            "{ten}: '{gt}' không có trong bảng giá {ncc}"
        )))
    }
}

fn kiem_giong(cfg: &CauHinh, gt: &str) -> KetQua<()> {
    let dung_dang = gt.len() <= 60
        && gt.starts_with("vi-VN-")
        && gt.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !dung_dang {
        return Err(Loi::CauHinh(format!(
            "giọng '{gt}' không hợp lệ (dạng vi-VN-Wavenet-A)"
        )));
    }
    let loai = google_tts::loai_giong(gt).map_err(|_| {
        Loi::CauHinh(format!(
            "giọng '{gt}' không thuộc loại có giá (Standard, Wavenet, Neural2, Chirp3-HD)"
        ))
    })?;
    trong_danh_sach(cfg, google_tts::NCC, loai, "loại giọng")
}

/// Ghi các mục được đổi vào cau_hinh.json. Chỉ nhận đúng các khóa của trang Cài đặt; một mục sai thì
/// không ghi gì. Trả về danh sách mục đã đổi.
pub fn luu(cfg: &CauHinh, thay: &Value) -> KetQua<Vec<String>> {
    let thay = thay
        .as_object()
        .ok_or_else(|| Loi::CauHinh("dữ liệu cài đặt phải là object".into()))?;
    let p = cfg.goc.join(TEP_CAU_HINH);
    let mut goc = doc_json(&p)?;
    let mut da_doi = vec![];
    for (k, v) in thay {
        let (muc, khoa, gt): (&str, &str, Value) = match k.as_str() {
            "claude_bible" | "claude_kich_ban" => {
                let s = chuoi(v, k)?;
                trong_danh_sach(cfg, claude::NCC, s, k)?;
                let muc = if k == "claude_bible" { "wf1" } else { "wf3" };
                (muc, "model", json!(s))
            }
            "anh_model" => {
                let s = chuoi(v, k)?;
                trong_danh_sach(cfg, gemini_anh::NCC, s, k)?;
                ("wf4", "model", json!(s))
            }
            "clip_model" => {
                let s = chuoi(v, k)?;
                trong_danh_sach(cfg, kling::NCC, s, k)?;
                ("wf4", "clip_model", json!(s))
            }
            "phong_cach" => {
                let s = chuoi(v, k)?;
                if s.is_empty() || s.chars().count() > 500 {
                    return Err(Loi::CauHinh("phong cách ảnh: 1-500 ký tự".into()));
                }
                ("wf4", "phong_cach", json!(s))
            }
            "so_clip_toi_da" => match v.as_u64() {
                Some(n) if n <= 10 => ("wf4", "so_clip_toi_da", json!(n)),
                _ => return Err(Loi::CauHinh("số clip tối đa: số nguyên 0-10".into())),
            },
            "giong_dan" | "giong_thoai" => {
                let s = chuoi(v, k)?;
                kiem_giong(cfg, s)?;
                ("wf5", k.as_str(), json!(s))
            }
            "nhac_nen" => {
                let s = chuoi(v, k)?;
                if !s.is_empty() && !ds_nhac(cfg).iter().any(|t| t == s) {
                    return Err(Loi::CauHinh(format!(
                        "không thấy tệp nhạc '{s}' trong thư mục nhạc"
                    )));
                }
                ("wf5", "nhac_nen", json!(s))
            }
            "am_luong_nhac" => match v.as_f64() {
                Some(x) if (0.05..=1.0).contains(&x) => ("wf5", "am_luong_nhac", json!(x)),
                _ => return Err(Loi::CauHinh("âm lượng nhạc: 0,05-1".into())),
            },
            "dung_3d" => match v.as_bool() {
                Some(b) => ("wf7", "dung_3d", json!(b)),
                _ => return Err(Loi::CauHinh("dựng 3D: true hoặc false".into())),
            },
            "phim3d_rong" => match v.as_u64() {
                Some(n) if [640, 960, 1280, 1920].contains(&n) => ("phim3d", "rong", json!(n)),
                _ => {
                    return Err(Loi::CauHinh(
                        "khung animatic: 640, 960, 1280 hoặc 1920".into(),
                    ));
                }
            },
            "phim3d_dong_co" => match v.as_str() {
                Some(s @ ("BLENDER_EEVEE" | "CYCLES")) => ("phim3d", "dong_co", json!(s)),
                _ => return Err(Loi::CauHinh("bộ render: BLENDER_EEVEE hoặc CYCLES".into())),
            },
            "phim3d_thiet_bi" => match v.as_str() {
                Some(s @ ("CPU" | "GPU")) => ("phim3d", "thiet_bi", json!(s)),
                _ => return Err(Loi::CauHinh("thiết bị render: CPU hoặc GPU".into())),
            },
            "shot_chua_phu" => match v.as_str() {
                Some(s @ ("animatic" | "anh_buoc_5")) => ("phim3d", "shot_chua_phu", json!(s)),
                _ => {
                    return Err(Loi::CauHinh(
                        "shot chưa phủ: animatic hoặc anh_buoc_5".into(),
                    ));
                }
            },
            "so_shot_phu_toi_da" => match v.as_u64() {
                Some(n) if n <= 40 => ("phim3d", "so_shot_phu_toi_da", json!(n)),
                _ => return Err(Loi::CauHinh("số shot phủ tối đa: 0-40".into())),
            },
            "meshy_model" => {
                let s = chuoi(v, k)?;
                trong_danh_sach(cfg, meshy::NCC, s, k)?;
                ("phim3d", "meshy_model", json!(s))
            }
            _ => {
                return Err(Loi::CauHinh(format!(
                    "mục '{k}' không đổi được ở trang Cài đặt"
                )));
            }
        };
        let o = goc
            .as_object_mut()
            .ok_or_else(|| Loi::CauHinh(format!("{TEP_CAU_HINH} hỏng: không phải object")))?;
        let m = o.entry(muc).or_insert_with(|| Value::Object(Map::new()));
        if !m.is_object() {
            *m = Value::Object(Map::new());
        }
        if m[khoa] != gt {
            m[khoa] = gt;
            da_doi.push(format!("{muc}.{khoa}"));
        }
    }
    if !da_doi.is_empty() {
        ghi_json_nguyen_tu(&p, &goc)?;
    }
    Ok(da_doi)
}

/// Đơn giá dễ đọc theo đơn vị của từng nhà cung cấp.
fn don_gia(ncc: &str, g: &Value) -> String {
    let vao = g["input_usd_moi_trieu"].as_f64().unwrap_or(f64::NAN);
    let ra = g["output_usd_moi_trieu"].as_f64().unwrap_or(f64::NAN);
    match ncc {
        claude::NCC => format!("${vao} vào / ${ra} ra mỗi 1 triệu token"),
        google_tts::NCC => format!("${vao} mỗi 1 triệu ký tự"),
        gemini_anh::NCC => format!("${} mỗi ảnh", vao / 1e6),
        kling::NCC => format!("${} mỗi giây clip", vao / 1e6),
        meshy::NCC => format!(
            "${} mỗi credit, {} credit mỗi mô hình (+{} gắn xương)",
            vao / 1e6,
            g["credit_moi_mo_hinh"].as_u64().unwrap_or(0),
            meshy::CREDIT_GAN_XUONG
        ),
        _ => format!("{vao} / {ra}"),
    }
}

pub(crate) fn muc_gia(cfg: &CauHinh, ncc: &str, model: &str) -> Value {
    let g = &cfg.nha_cung_cap["nha_cung_cap"][ncc]["bang_gia"][model];
    if g.is_null() {
        return json!({"model": model, "don_gia": "chưa có giá", "da_xac_minh": false});
    }
    json!({"model": model, "don_gia": don_gia(ncc, g), "da_xac_minh": g["da_xac_minh"] == true,
        "nguon": g["nguon"]})
}

/// Bản sao cấu hình coi mọi giá là đã xác minh: CHỈ để ước tính khi giá chưa xác minh, không dùng để gửi.
fn cfg_uoc_tinh(cfg: &CauHinh) -> CauHinh {
    let mut c = cfg.clone();
    if let Some(ds) = c.nha_cung_cap["nha_cung_cap"].as_object_mut() {
        for n in ds.values_mut() {
            if let Some(bg) = n["bang_gia"].as_object_mut() {
                for g in bg.values_mut() {
                    g["da_xac_minh"] = json!(true);
                }
            }
        }
    }
    c
}

/// Làm tròn lên 4 chữ số (cận trên), bỏ sai số dấu phẩy động để 1,632 không thành 1,6321.
fn lam_tron_len(x: f64) -> f64 {
    ((x * 1e4) - 1e-6).ceil() / 1e4
}

fn so_usd(v: &Value) -> Option<f64> {
    v["usd_toi_da"].as_f64()
}

/// Kiểm tra sẵn sàng chạy thật một tập của dự án `da`. Không gửi gì ra ngoài, không đọc ra khóa.
pub fn san_sang(cfg: &CauHinh, da: &DuAn) -> Value {
    let cu = cfg_uoc_tinh(cfg);
    let (bible, kich_ban) = buoc_claude::model_cac_buoc(cfg);
    let (giong_dan, giong_thoai) = long_tieng::giong_dang_chon(cfg);
    let (anh, _) = hinh_anh::cau_hinh_anh(cfg);
    let clip = hinh_anh::model_clip(cfg);

    let mut uc = buoc_claude::uoc_tinh_voi(&cu, da, true);
    // Kịch bản cần Visual Bible thật mới dựng được request: trước đó dùng ước lượng thô theo số chữ.
    if uc["kich_ban"]["usd_toi_da"].is_null()
        && let Ok(u) = buoc_claude::uoc_luong_tho_kich_ban(&cu, da)
    {
        uc["kich_ban"] = json!({"usd_toi_da": lam_tron_len(u), "uoc_luong_tho": true});
    }
    let mut ut = long_tieng::uoc_tinh_voi(&cu, da, true);
    let mut ua = hinh_anh::uoc_tinh_voi(&cu, da, true);
    let gia_don_vi = |ncc: &str, model: &str| {
        chi_phi::bang_gia(&cu.nha_cung_cap, ncc, model)
            .ok()
            .and_then(|g| g["input_usd_moi_trieu"].as_f64())
            .map(|x| x / 1e6)
    };
    // Chưa có kịch bản: ước lượng thô theo preset (độ dài tập tối đa × số shot mỗi phút tối đa).
    if let Ok(p) = cfg.preset(None) {
        let giay = p["do_dai_tap_giay"][1].as_f64().unwrap_or(360.0);
        let so_shot = (p["shot_moi_phut"][1].as_f64().unwrap_or(8.0) * giay / 60.0).ceil();
        // Chưa biết câu nào là lời dẫn hay lời thoại: tính mọi câu theo giọng đắt hơn.
        let gia_giong = [&giong_dan, &giong_thoai]
            .iter()
            .map(|g| {
                google_tts::loai_giong(g)
                    .ok()
                    .and_then(|l| gia_don_vi(google_tts::NCC, l))
            })
            .collect::<Option<Vec<f64>>>()
            .and_then(|v| v.into_iter().reduce(f64::max));
        if ut["usd_toi_da"].is_null()
            && let Some(g) = gia_giong
        {
            // ~18 ký tự lời đọc mỗi giây là nhanh hơn giọng đọc thường: cận trên.
            ut = json!({"usd_toi_da": lam_tron_len(g * giay * 18.0), "uoc_luong_tho": true});
        }
        if ua["usd_toi_da"].is_null()
            && let Some(g) = gia_don_vi(gemini_anh::NCC, &anh)
        {
            ua["usd_toi_da"] = json!(lam_tron_len(g * so_shot));
            ua["uoc_luong_tho"] = json!(true);
            ua["loi"] = Value::Null;
        }
    }
    let loi_uoc = |v: &Value| v["loi"].as_str().map(String::from);

    let mut gia_tts = vec![];
    for g in [&giong_dan, &giong_thoai] {
        let loai = google_tts::loai_giong(g).map_or("?", |l| l);
        let mut m = muc_gia(cfg, google_tts::NCC, loai);
        m["giong"] = json!(g);
        if !gia_tts.contains(&m) {
            gia_tts.push(m);
        }
    }
    let phan = vec![
        (
            "Viết Visual Bible và kịch bản (Claude)",
            "bước 2 và 4",
            claude::NCC,
            vec![
                muc_gia(cfg, claude::NCC, &bible),
                muc_gia(cfg, claude::NCC, &kich_ban),
            ],
            claude::co_khoa(cfg),
            claude::ten_bien_khoa(cfg),
            [&uc["bible"], &uc["kich_ban"]]
                .iter()
                .map(|v| so_usd(v))
                .sum::<Option<f64>>(),
            loi_uoc(&uc["bible"]).or(loi_uoc(&uc["kich_ban"])),
            uc["kich_ban"]["uoc_luong_tho"] == true,
        ),
        (
            "Lồng tiếng (Google Cloud TTS)",
            "bước 6",
            google_tts::NCC,
            gia_tts,
            google_tts::co_khoa(cfg),
            google_tts::ten_bien_khoa(cfg),
            so_usd(&ut),
            loi_uoc(&ut),
            ut["uoc_luong_tho"] == true,
        ),
        (
            "Ảnh keyframe (Gemini)",
            "bước 5",
            gemini_anh::NCC,
            vec![muc_gia(cfg, gemini_anh::NCC, &anh)],
            gemini_anh::co_khoa(cfg),
            gemini_anh::ten_bien_khoa(cfg),
            so_usd(&ua),
            loi_uoc(&ua),
            ua["uoc_luong_tho"] == true,
        ),
        (
            "Clip cảnh cao trào (Kling, tùy chọn)",
            "bước 5",
            kling::NCC,
            vec![muc_gia(cfg, kling::NCC, &clip)],
            kling::co_khoa(cfg),
            kling::ten_bien_khoa(cfg),
            so_usd(&ua["clip"]),
            loi_uoc(&ua["clip"]),
            false,
        ),
    ];

    let mut viec = vec![];
    // Bước 2 cần quyền phân tích; các bước sau cần quyền tạo tài sản (như kiem_dau_vao của quy trình).
    let ho_so = da.ho_so_quyen();
    for (hanh_dong, ten) in [
        ("phan_tich_noi_bo", "phân tích truyện"),
        ("tao_tai_san_noi_bo", "tạo hình, giọng, video"),
    ] {
        let q = cong_quyen(ho_so.as_ref(), &da.project_id, hanh_dong, None);
        if !q.dat {
            viec.push(format!(
                "Khai quyền sử dụng truyện trong app (thẻ \"Quyền sử dụng\", quyền {ten}): {}",
                q.ly_do.join("; ")
            ));
        }
    }
    let mut ds = vec![];
    let mut cong_dong = vec![];
    let mut tong = 0.0;
    let mut tong_du = true;
    for (ten, buoc, ncc, gia, co_khoa, bien, usd, loi, tho) in phan {
        let cong = cong_ket_noi_ngoai(&cfg.cong, ncc, true);
        // Kling chỉ là tùy chọn khi cổng Kling đóng; cổng mở thì bước 5 sẽ làm clip, nên thiếu khóa
        // hay giá chưa xác minh là việc bắt buộc.
        let tuy_chon = ncc == kling::NCC && !cong.dat;
        if !tuy_chon {
            match usd {
                Some(u) => tong += u,
                None => tong_du = false,
            }
        }
        if !tuy_chon && usd.is_none() {
            viec.push(format!(
                "Chưa ước tính được {ten}: {}",
                loi.as_deref().unwrap_or("thiếu dữ liệu")
            ));
        }
        for g in &gia {
            if g["da_xac_minh"] != true {
                let model = g["model"].as_str().unwrap_or("");
                let them = if ncc == claude::NCC {
                    String::new()
                } else {
                    format!(" --nha-cung-cap {ncc}")
                };
                let lenh = format!("NovelStudio.exe xac-minh-gia {model}{them}");
                if !viec.iter().any(|v: &String| v.contains(&lenh)) {
                    viec.push(format!(
                        "{}Đối chiếu giá rồi chạy: {lenh}",
                        if tuy_chon { "(Kling) " } else { "" }
                    ));
                }
            }
        }
        if !co_khoa {
            viec.push(format!(
                "{}Dán khóa {bien} ở trang Kết nối API (app ghi vào {})",
                if tuy_chon { "(Kling) " } else { "" },
                cfg.tep_bi_mat().display()
            ));
        }
        if !cong.dat {
            cong_dong.push((tuy_chon, ncc));
        }
        ds.push(
            json!({"ten": ten, "buoc": buoc, "nha_cung_cap": ncc, "tuy_chon": tuy_chon,
            "gia": gia, "co_khoa": co_khoa, "bien_khoa": bien, "cong_mo": cong.dat,
            "uoc_tinh_usd": usd.map(lam_tron_len), "loi_uoc_tinh": loi, "uoc_luong_tho": tho}),
        );
    }
    // Việc đắt nhất (một lần gửi) phải lọt trần mỗi việc của cổng, không thì cổng chi phí chặn giữa chừng.
    let viec_lon_nhat = [
        uc["bible"]["usd_lan_lon_nhat"].as_f64(),
        uc["kich_ban"]["usd_toi_da"].as_f64(),
        ua["usd_lan_lon_nhat"]
            .as_f64()
            .or(gia_don_vi(gemini_anh::NCC, &anh)),
        // Clip chỉ tính khi đã mở cổng Kling (phần tùy chọn).
        gia_don_vi(kling::NCC, &clip)
            .map(|g| g * 5.0)
            .filter(|_| cong_ket_noi_ngoai(&cfg.cong, kling::NCC, true).dat),
    ]
    .into_iter()
    .flatten()
    .fold(0.0, f64::max);
    // Trần 1 USD đủ cho một clip Kling (~0,42) và kịch bản (~0,2); việc lớn hơn thì nâng theo.
    let tran_goi_y = ((viec_lon_nhat * 1.2 * 10.0).ceil() / 10.0).max(1.0);
    // Mỗi lần mở cổng ghi đè ngân sách chung và trần mỗi việc: gợi ý cùng một bộ số cho mọi nhà cung cấp.
    let goi_y = (tong * 2.0).ceil().max(5.0);
    for (tuy_chon, ncc) in cong_dong {
        viec.push(format!(
            "{}Mở cổng: NovelStudio.exe cong mo-api --nha-cung-cap {ncc} --ngan-sach-usd {goi_y} --tran-moi-viec-usd {tran_goi_y}",
            if tuy_chon { "(Kling) " } else { "" }
        ));
    }
    let da_chi = da
        .nhat_ky
        .doc()
        .map(|n| chi_phi::tong_chi_tu_nhat_ky(&n.su_kien))
        .unwrap_or((0.0, 0.0));
    // `+ 0.0` đổi -0 thành 0 cho dễ đọc.
    let da_chi = (da_chi.0 + 0.0, da_chi.1 + 0.0);
    let ngan_sach = da.ngan_sach_usd();
    let tong = lam_tron_len(tong);
    if ngan_sach - da_chi.0 - da_chi.1 < tong {
        viec.push(format!(
            "Đặt ngân sách dự án đủ cho ước tính (≥ {tong} USD): NovelStudio.exe ngan-sach {} <USD>",
            da.project_id
        ));
    }
    let chung = cfg.cong["MVP_EXTERNAL_API_BUDGET_USD"]
        .as_f64()
        .unwrap_or(0.0);
    let tran = cfg.cong["tran_chi_phi_moi_cong_viec_usd"]
        .as_f64()
        .unwrap_or(0.0);
    if cfg.cong["EXTERNAL_API"] == "CONNECTED" {
        // Ngân sách chung tính trên mọi dự án: trừ phần đã chi và đang giữ của dự án này lẫn dự án khác.
        let khac =
            chi_phi::tong_chi_du_an_khac(cfg, &da.project_id).unwrap_or((f64::INFINITY, 0.0));
        let con_lai = chung - khac.0 - khac.1 - da_chi.0 - da_chi.1;
        if con_lai < tong {
            viec.push(format!(
                "Ngân sách chung của cổng còn {} USD, thấp hơn ước tính {tong} USD: mở cổng lại với --ngan-sach-usd lớn hơn (đã dùng tính cả các dự án)",
                lam_tron_len(con_lai.max(0.0))
            ));
        }
        if tran < viec_lon_nhat {
            viec.push(format!(
                "Trần mỗi việc của cổng ({tran} USD) thấp hơn việc đắt nhất (~{} USD): mở cổng lại với --tran-moi-viec-usd {tran_goi_y}",
                lam_tron_len(viec_lon_nhat)
            ));
        }
    }
    json!({
        "du_an": da.project_id,
        "san_sang": viec.iter().all(|v| v.starts_with("(Kling)")),
        "phan": ds,
        "tong_uoc_tinh_usd": tong, "tong_du_phan": tong_du,
        "ghi_chu_uoc_tinh": "Cận trên; Kling chỉ được tính khi đã mở cổng Kling. Mục ghi \"ước lượng thô\" tính theo độ dài tập tối đa vì chưa có kịch bản Claude; chạy xong bước 4 thì bấm kiểm tra lại để có số sát hơn. Google TTS có 4 triệu ký tự miễn phí mỗi tháng nhưng app vẫn tính giá niêm yết.",
        "ngan_sach_du_an": ngan_sach, "da_chi_du_an": da_chi.0, "dang_giu_du_an": da_chi.1,
        "cong": {"trang_thai": cfg.cong["EXTERNAL_API"], "ngan_sach_chung_usd": chung, "tran_moi_viec_usd": tran,
            "nha_cung_cap_duoc_phep": cfg.cong["nha_cung_cap_duoc_phep"]},
        "viec_can_lam": viec,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn don_gia_theo_don_vi() {
        let g = json!({"input_usd_moi_trieu": 34000.0, "output_usd_moi_trieu": 0.5});
        assert_eq!(don_gia(gemini_anh::NCC, &g), "$0.034 mỗi ảnh");
        let g = json!({"input_usd_moi_trieu": 2.0, "output_usd_moi_trieu": 10.0});
        assert_eq!(
            don_gia(claude::NCC, &g),
            "$2 vào / $10 ra mỗi 1 triệu token"
        );
    }
}
