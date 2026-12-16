//! 9 bước làm một tập phim. Giai đoạn 1 chỉ có chế độ GIẢ LẬP: 0 đồng, không gọi mạng.
//! Mỗi bước ghi đầu ra vào đúng thư mục dự án và một sự kiện vào nhật ký; chạy lại an toàn.
//! Đầu ra giả lập mang `nguon_tao = "gia_lap"`; video chỉ mang "that" khi kịch bản, hình, lồng tiếng
//! đều thật, và cổng xuất bản chặn mọi nhãn khác "that".

use crate::adapter::GiaLap;
use crate::buoc_claude;
use crate::cau_hinh::CauHinh;
use crate::cong::{cong_phat_hanh, cong_phe_duyet, cong_qc, cong_quyen};
use crate::dien_anh;
use crate::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use crate::du_an::DuAn;
use crate::dung_phim::{BoDungPhim, CongCu, KyVong, kiem_tra_video, tao_srt, tim_font};
use crate::hinh_anh;
use crate::loi::{KetQua, Loi};
use crate::long_tieng;
use crate::qa_phim;
use crate::tien_ich::{
    bay_gio_utc, doc_json, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu, sha256_chuoi,
};
use crate::trang_thai::Job;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, LazyLock};

pub const TAP: &str = "tap01";
/// Giai đoạn 1: một tập giả lập dựng từ tối đa 3 chương đầu.
pub const SO_CHUONG_MOI_TAP: usize = 3;

#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Buoc {
    pub so: usize,
    pub ma: &'static str,
    pub ten: &'static str,
    pub mo_ta: &'static str,
    /// File đánh dấu bước đã xong (tương đối trong dự án).
    pub moc: &'static str,
}

pub const CAC_BUOC: [Buoc; 9] = [
    Buoc {
        so: 1,
        ma: "nhap",
        ten: "Nhập truyện",
        mo_ta: "Đọc PDF/DOCX/TXT, tách chương vào 01_tai_lieu_goc.",
        moc: "01_tai_lieu_goc/chuong",
    },
    Buoc {
        so: 2,
        ma: "bible",
        ten: "Visual Bible",
        mo_ta: "Claude đọc từng chương: nhân vật, ngoại hình, bối cảnh, đạo cụ. Cổng Claude đóng thì giả lập (đếm tên riêng).",
        moc: "03_so_tay_the_gioi/visual_bible_gia_lap.json",
    },
    Buoc {
        so: 3,
        ma: "nhan_vat",
        ten: "Nhân vật",
        mo_ta: "Hồ sơ nhân vật và ảnh mốc (giả lập: ảnh nền màu có tên).",
        moc: "04_ho_so_nhan_vat/ho_so/danh_sach.json",
    },
    Buoc {
        so: 4,
        ma: "kich_ban",
        ten: "Kịch bản",
        mo_ta: "Claude viết kịch bản: shot, lời dẫn, thoại, mô tả hình. Cổng Claude đóng thì giả lập (cắt câu trong truyện).",
        moc: "08_storyboard_va_shot_list/tap01_shot_list.json",
    },
    Buoc {
        so: 5,
        ma: "hinh",
        ten: "Hình/clip",
        mo_ta: "Ảnh keyframe cho từng shot (giả lập: ảnh nền màu có chữ).",
        moc: "09_tai_san_hinh_anh/tap01_tai_san.json",
    },
    Buoc {
        so: 6,
        ma: "long_tieng",
        ten: "Lồng tiếng",
        mo_ta: "Giọng đọc + phụ đề SRT + nhạc nền (giả lập: tín hiệu thử, không phải giọng người).",
        moc: "10_am_thanh_va_long_tieng/tap01_long_tieng.json",
    },
    Buoc {
        so: 7,
        ma: "dung_phim",
        ten: "Dựng phim",
        mo_ta: "FFmpeg dựng bản 16:9 và 9:16 có phụ đề.",
        moc: "12_dung_phim_va_render/tap01/render_manifest.json",
    },
    Buoc {
        so: 8,
        ma: "kiem_dinh",
        ten: "Kiểm định",
        mo_ta: "QC kỹ thuật: khung đen, đứng hình, im lặng, độ to.",
        moc: "13_kiem_dinh_video/tap01_phieu_loi.json",
    },
    Buoc {
        so: 9,
        ma: "xuat_ban",
        ten: "Xuất bản",
        mo_ta: "Đánh giá cổng phát hành. Không tự đăng. Bản giả lập luôn bị chặn.",
        moc: "14_ban_xuat_ban/tap01/danh_gia_phat_hanh.json",
    },
];

#[derive(Debug, Clone, serde::Serialize)]
pub struct TrangThaiBuoc {
    #[serde(flatten)]
    pub buoc: Buoc,
    /// chua_chay | xong | can_chay_lai (bước trước mới hơn)
    pub trang_thai: &'static str,
    pub luc: Option<String>,
}

fn moc_thoi_gian(da: &DuAn, b: &Buoc) -> Option<std::time::SystemTime> {
    let p = da.p(b.moc).ok()?;
    if b.ma == "nhap" {
        return (!da.chuong_nguon().is_empty())
            .then(|| p.metadata().and_then(|m| m.modified()).ok())
            .flatten();
    }
    p.metadata().and_then(|m| m.modified()).ok()
}

pub fn trang_thai(da: &DuAn) -> Vec<TrangThaiBuoc> {
    let mut truoc: Option<std::time::SystemTime> = None;
    CAC_BUOC
        .iter()
        .map(|b| {
            let t = moc_thoi_gian(da, b);
            let tt = match (t, truoc) {
                (None, _) => "chua_chay",
                (Some(t), Some(tr)) if tr > t => "can_chay_lai",
                _ => "xong",
            };
            if t.is_some() {
                truoc = t.max(truoc);
            }
            TrangThaiBuoc {
                buoc: *b,
                trang_thai: tt,
                luc: t.map(|t| {
                    chrono::DateTime::<chrono::Utc>::from(t)
                        .format("%Y-%m-%dT%H:%M:%SZ")
                        .to_string()
                }),
            }
        })
        .collect()
}

pub(crate) fn can_xong(da: &DuAn, ma: &str) -> KetQua<()> {
    let b = CAC_BUOC
        .iter()
        .find(|b| b.ma == ma)
        .expect("mã bước cố định");
    if moc_thoi_gian(da, b).is_none() {
        return Err(Loi::DuAn(format!(
            "cần chạy bước {} \"{}\" trước",
            b.so, b.ten
        )));
    }
    Ok(())
}

pub(crate) fn chuong_cua_tap(da: &DuAn) -> KetQua<Vec<(String, String)>> {
    let ds = da.chuong_nguon();
    if ds.is_empty() {
        return Err(Loi::DuAn(
            "dự án chưa có chương nào: chạy bước 1 Nhập truyện".into(),
        ));
    }
    ds.iter()
        .take(SO_CHUONG_MOI_TAP)
        .map(|c| Ok((c.clone(), da.doc_chuong(c)?.0)))
        .collect()
}

/// Cổng chung cho mọi bước dùng nội dung truyện (fail-closed), chạy lại ở MỖI bước
/// vì quyền có thể bị thu hồi hoặc nguồn bị sửa sau bước trước:
/// 1. nguồn trong 01_tai_lieu_goc phải khớp manifest lúc nhập;
/// 2. hồ sơ quyền phải còn cho phép hành động của bước.
pub(crate) fn kiem_dau_vao(da: &DuAn, ma: &str) -> KetQua<()> {
    let (khop, lech, thieu, thua) = crate::du_an::kiem_manifest_nguon(da)?;
    if !khop {
        return Err(Loi::DuAn(format!(
            "nguồn truyện trong 01_tai_lieu_goc đã đổi so với lúc nhập (sửa: {lech:?}, mất: {thieu:?}, thêm: {thua:?}). Khôi phục file gốc rồi chạy lại."
        )));
    }
    let hanh_dong = if ma == "bible" {
        "phan_tich_noi_bo"
    } else {
        "tao_tai_san_noi_bo"
    };
    let q = cong_quyen(da.ho_so_quyen().as_ref(), &da.project_id, hanh_dong, None);
    if !q.dat {
        return Err(Loi::DuAn(format!(
            "chưa đủ hồ sơ quyền cho bước này ({hanh_dong}): {}. Điền ở mục Quyền sử dụng.",
            q.ly_do.join("; ")
        )));
    }
    Ok(())
}

/// Chạy một bước theo mã. Trả tóm tắt để hiện cho người dùng.
pub fn chay_buoc(cfg: &CauHinh, da: &DuAn, ma: &str) -> KetQua<Value> {
    if ma != "nhap" && CAC_BUOC.iter().any(|b| b.ma == ma) {
        kiem_dau_vao(da, ma)?;
    }
    // Bước 2 và 4 dùng Claude thật khi (và chỉ khi) chủ dự án đã mở cổng anthropic.
    let claude = matches!(ma, "bible" | "kich_ban") && buoc_claude::dung_claude(cfg);
    // Bước 6 dùng Google TTS thật khi (và chỉ khi) chủ dự án đã mở cổng google_tts.
    let tts = ma == "long_tieng" && long_tieng::dung_tts(cfg);
    // Bước 5 dùng Gemini thật khi (và chỉ khi) chủ dự án đã mở cổng gemini_anh.
    let anh = ma == "hinh" && hinh_anh::dung_gemini(cfg);
    let kq = match ma {
        "bible" if claude => buoc_claude::buoc_bible(cfg, da)?,
        "kich_ban" if claude => buoc_claude::buoc_kich_ban(cfg, da)?,
        "bible" => buoc_bible(cfg, da)?,
        "nhan_vat" => buoc_nhan_vat(cfg, da)?,
        "kich_ban" => buoc_kich_ban(da)?,
        "hinh" if anh => hinh_anh::buoc_hinh_that(cfg, da)?,
        "hinh" => buoc_hinh(cfg, da)?,
        "long_tieng" if tts => long_tieng::buoc_long_tieng_that(cfg, da)?,
        "long_tieng" => buoc_long_tieng(cfg, da)?,
        "dung_phim" => buoc_dung_phim(cfg, da)?,
        "kiem_dinh" => buoc_kiem_dinh(cfg, da)?,
        "xuat_ban" => buoc_xuat_ban(cfg, da)?,
        "nhap" => {
            return Err(Loi::DuAn(
                "bước Nhập truyện cần chọn file: dùng nút Nhập truyện".into(),
            ));
        }
        _ => return Err(Loi::DuAn(format!("bước lạ: {ma}"))),
    };
    da.nhat_ky.ghi(
        "buoc_xong",
        json!({"buoc": ma, "che_do": if claude { "claude" } else if tts { "google_tts" } else if anh { "gemini_anh" } else { "gia_lap" }, "tom_tat": kq}),
        None,
        None,
    )?;
    Ok(kq)
}

/// Chạy lần lượt mọi bước còn thiếu hoặc cần chạy lại (từ bước 2).
pub fn chay_tat_ca(
    cfg: &CauHinh,
    da: &DuAn,
    mut bao: impl FnMut(&Buoc, &KetQua<Value>),
) -> KetQua<()> {
    can_xong(da, "nhap")?;
    for b in CAC_BUOC.iter().skip(1) {
        let kq = chay_buoc(cfg, da, b.ma);
        bao(b, &kq);
        kq?;
    }
    Ok(())
}

// ------------------------------------------------------------------ 2. Visual Bible (giả lập)

static TEN_RIENG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(\p{Lu}\p{Ll}+(?:\s\p{Lu}\p{Ll}+){1,2})\b").expect("regex cố định")
});

/// Tên riêng: cụm 2-3 từ viết hoa chữ đầu, không đứng đầu câu.
pub(crate) fn dem_ten_rieng(van_ban: &str) -> BTreeMap<String, u64> {
    let mut dem = BTreeMap::new();
    for m in TEN_RIENG.find_iter(van_ban) {
        let truoc = van_ban[..m.start()].trim_end();
        let dau_cau =
            truoc.is_empty() || truoc.ends_with(['.', '!', '?', '“', '"', ':', '…', '\n']);
        if !dau_cau && !m.as_str().starts_with("Chương") {
            *dem.entry(m.as_str().to_string()).or_insert(0) += 1;
        }
    }
    dem
}

struct GiaiDoanBible;

impl GiaiDoan for GiaiDoanBible {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        if ph["ten_rieng"].is_object() {
            Ok(ph.clone())
        } else {
            Err(vec!["thiếu ten_rieng".into()])
        }
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let muc = job.thong_tin["muc"].as_str().unwrap_or("x");
        let rel = format!(
            "03_so_tay_the_gioi/gia_lap/{}.json",
            muc.trim_end_matches(".txt")
        );
        ghi_json_nguyen_tu(&da.p(&rel)?, kq)?;
        Ok(json!({"tep": rel}))
    }
}

fn buoc_bible(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let chuong = chuong_cua_tap(da)?;
    // Quyền đã kiểm ở kiem_dau_vao, TRƯỚC khi tạo job: job bị chặn chỉ rời được khi người duyệt gỡ.
    let van_ban: BTreeMap<String, String> = chuong.iter().cloned().collect();
    // Adapter giả lập "trả lời" bằng phép đếm tên riêng ngay trên máy: không gửi gì ra ngoài.
    let bcd = Arc::new(GiaLap::new(move |yc| {
        let muc = yc["payload"]["muc"].as_str().unwrap_or("");
        json!({"ten_rieng": dem_ten_rieng(van_ban.get(muc).map(String::as_str).unwrap_or(""))})
    }));
    let mut bdp = BoDieuPhoi::new(cfg, da);
    bdp.giai_doan
        .insert("bible_gia_lap".into(), Arc::new(GiaiDoanBible));
    bdp.bo_chuyen_doi.insert("gia_lap".into(), bcd.clone());
    let mut tong: BTreeMap<String, (u64, String)> = BTreeMap::new();
    let mut jobs = vec![];
    for (ten, nd) in &chuong {
        let payload = json!({"muc": ten, "sha256_chuong": sha256_chuoi(nd), "ghi_chu": "giả lập - không gửi nội dung đi đâu"});
        let (job_id, _) = bdp.tao_cong_viec(
            "bible_gia_lap",
            ten,
            &payload,
            "gia_lap",
            "gia_lap",
            "phan_tich_noi_bo",
            0.0,
            None,
        )?;
        let tt = bdp.chay(&job_id)?;
        jobs.push(json!({"chuong": ten, "job_id": job_id, "trang_thai": tt}));
        if tt != "accepted" {
            return Err(Loi::DieuPhoi(format!(
                "job {job_id} dừng ở '{tt}': xem nhật ký (thường do hồ sơ quyền chưa đủ)"
            )));
        }
        let kq = doc_json(&da.p(&format!(
            "03_so_tay_the_gioi/gia_lap/{}.json",
            ten.trim_end_matches(".txt")
        ))?)?;
        for (t, n) in kq["ten_rieng"].as_object().into_iter().flatten() {
            let e = tong.entry(t.clone()).or_insert((0, ten.clone()));
            e.0 += n.as_u64().unwrap_or(0);
        }
    }
    let mut nv: Vec<(String, (u64, String))> =
        tong.into_iter().filter(|(_, (n, _))| *n >= 2).collect();
    nv.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(&b.0)));
    let nhan_vat: Vec<Value> = nv
        .iter()
        .take(8)
        .enumerate()
        .map(|(i, (ten, (n, c)))| json!({"id": format!("nv_{:02}", i + 1), "ten": ten, "so_lan_xuat_hien": n, "xuat_hien_dau": c}))
        .collect();
    let bible = json!({"loai": "visual_bible", "nguon_tao": "gia_lap", "project_id": da.project_id, "tao_luc": bay_gio_utc(),
        "chuong": chuong.iter().map(|(c, _)| c).collect::<Vec<_>>(), "nhan_vat": nhan_vat, "jobs": jobs,
        "ghi_chu": "GIẢ LẬP: chỉ đếm cụm từ viết hoa. Giai đoạn 2 dùng Claude để đọc hiểu ngoại hình, bối cảnh, đạo cụ."});
    ghi_json_nguyen_tu(&da.p(CAC_BUOC[1].moc)?, &bible)?;
    Ok(
        json!({"so_chuong": chuong.len(), "so_nhan_vat": nhan_vat.len(), "so_lan_gui_gia_lap": bcd.dem_gui(),
        "nhan_vat": nhan_vat.iter().map(|n| n["ten"].clone()).collect::<Vec<_>>()}),
    )
}

// ------------------------------------------------------------------ ảnh giả lập bằng FFmpeg

fn mau_tu_chuoi(s: &str) -> (String, String) {
    let h = sha256_chuoi(s);
    let c = |i: usize| -> u8 { u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) };
    (
        format!("0x{:02x}{:02x}{:02x}", c(0) / 3, c(2) / 3, c(4) / 3),
        format!(
            "0x{:02x}{:02x}{:02x}",
            96 + c(6) / 2,
            64 + c(8) / 2,
            64 + c(10) / 2
        ),
    )
}

/// Ảnh nền chuyển màu có dòng chữ, tạo bằng FFmpeg (không bản quyền bên thứ ba).
fn anh_gia_lap(cc: &CongCu, font: &Path, ra: &Path, rong: u32, cao: u32, chu: &str) -> KetQua<()> {
    let tam = tempfile::tempdir()?;
    std::fs::write(tam.path().join("chu.txt"), chu)?;
    if let Some(d) = ra.parent() {
        std::fs::create_dir_all(d)?;
    }
    let (c0, c1) = mau_tu_chuoi(chu);
    let fp = format!(
        "fontfile='{}'",
        font.to_string_lossy()
            .replace('\\', "/")
            .replace(':', "\\:")
    );
    let a: Vec<String> = vec![
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        format!(
            "gradients=s={rong}x{cao}:c0={c0}:c1={c1}:x0=0:y0=0:x1={rong}:y1={cao}:nb_colors=2:speed=0.00001:duration=1"
        ),
        "-frames:v".into(),
        "1".into(),
        "-vf".into(),
        format!(
            "drawtext={fp}:textfile=chu.txt:fontcolor=white@0.9:fontsize={}:x=50:y=40:borderw=2:bordercolor=black@0.5",
            cao / 30
        ),
        ra.to_string_lossy().into_owned(),
    ];
    cc.ff(&a, Some(tam.path()))?;
    Ok(())
}

// ------------------------------------------------------------------ 3. Nhân vật

fn buoc_nhan_vat(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    can_xong(da, "bible")?;
    let bible = doc_json(&da.p(CAC_BUOC[1].moc)?)?;
    let cc = CongCu::tim(cfg)?;
    let font = tim_font(cfg)?;
    let mut ds = vec![];
    for nv in bible["nhan_vat"].as_array().into_iter().flatten() {
        let id = nv["id"].as_str().unwrap_or("nv");
        let ten = nv["ten"].as_str().unwrap_or("?");
        let rel_anh = format!("04_ho_so_nhan_vat/tham_chieu_goc/{id}_gia_lap.png");
        anh_gia_lap(
            &cc,
            &font,
            &da.p(&rel_anh)?,
            768,
            1024,
            &format!("{ten} (giả lập)"),
        )?;
        let co_mo_ta = bible["nguon_tao"] == "claude";
        let ho_so = json!({"id": id, "ten": ten, "nguon_tao": "gia_lap", "nguon_mo_ta": bible["nguon_tao"],
            "xuat_hien_dau": nv["xuat_hien_dau"], "vai_tro": nv.get("vai_tro"), "ngoai_hinh": nv.get("ngoai_hinh"),
            "trang_phuc": nv.get("trang_phuc"), "tinh_cach": nv.get("tinh_cach"), "anh_tham_chieu": rel_anh,
            "ghi_chu": if co_mo_ta { "Mô tả do Claude đọc truyện, cần người duyệt. Ảnh mốc vẫn giả lập (giai đoạn 4)." }
                else { "Chưa có mô tả ngoại hình: mở cổng Claude rồi chạy lại bước 2 để điền." }});
        ghi_json_nguyen_tu(
            &da.p(&format!("04_ho_so_nhan_vat/ho_so/{id}.json"))?,
            &ho_so,
        )?;
        ds.push(ho_so);
    }
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[2].moc)?,
        &json!({"nguon_tao": "gia_lap", "nhan_vat": ds}),
    )?;
    Ok(json!({"so_ho_so": ds.len()}))
}

// ------------------------------------------------------------------ 4. Kịch bản

/// Lời dẫn cho một shot: các câu đầu của đoạn, tối đa khoảng 160 ký tự; câu quá dài cắt ở ranh giới từ.
fn cau_ngan(doan: &str) -> String {
    let mut kq = String::new();
    for cau in doan.split_inclusive(['.', '!', '?', '…']) {
        if kq.chars().count() + cau.chars().count() > 160 && !kq.is_empty() {
            break;
        }
        kq.push_str(cau);
    }
    let kq = kq.trim();
    if kq.chars().count() <= 160 {
        return kq.to_string();
    }
    let mut ra = String::new();
    for tu in kq.split_whitespace() {
        if ra.chars().count() + tu.chars().count() + 1 > 158 {
            break;
        }
        if !ra.is_empty() {
            ra.push(' ');
        }
        ra.push_str(tu);
    }
    format!("{ra}…")
}

/// Chia câu thành các dòng phụ đề ≤ 80 ký tự theo ranh giới từ (mỗi dòng hiện tối đa 2 hàng trên màn hình).
fn chia_phu_de(cau: &str) -> Vec<String> {
    let mut ds: Vec<String> = vec![];
    let mut dang = String::new();
    for tu in cau.split_whitespace() {
        if !dang.is_empty() && dang.chars().count() + tu.chars().count() + 1 > 80 {
            ds.push(std::mem::take(&mut dang));
        }
        if !dang.is_empty() {
            dang.push(' ');
        }
        dang.push_str(tu);
    }
    if !dang.is_empty() {
        ds.push(dang);
    }
    ds
}

fn buoc_kich_ban(da: &DuAn) -> KetQua<Value> {
    let chuong = chuong_cua_tap(da)?;
    let chuyen_dong = ["zoom_in", "pan_phai", "zoom_out", "pan_trai"];
    let mut shots = vec![];
    let mut kich_ban = format!(
        "# Kịch bản {TAP} (giả lập)\n\nDựng từ {} chương đầu. Mỗi chương: 1 shot tiêu đề + 3 shot lời dẫn.\n",
        chuong.len()
    );
    for (ci, (ten, nd)) in chuong.iter().enumerate() {
        let mut dong = nd.lines().map(str::trim).filter(|l| !l.is_empty());
        let tieu_de = dong.next().unwrap_or(ten).to_string();
        kich_ban.push_str(&format!("\n## {tieu_de}\n"));
        let ma = format!("C{:02}S00", ci + 1);
        shots.push(json!({"ma_shot": ma, "chuong": ten, "loai": "anh", "thoi_luong": 3.0, "chuyen_dong": "zoom_in",
            "chu": tieu_de, "loi_dan": tieu_de, "phu_de": tieu_de, "dien_anh": dien_anh::gia_lap(ci, 0, true)}));
        for (si, doan) in dong.filter(|d| d.chars().count() >= 20).take(3).enumerate() {
            let loi_dan = cau_ngan(doan);
            let tl = (loi_dan.chars().count() as f64 / 14.0).clamp(3.0, 10.0);
            let ma = format!("C{:02}S{:02}", ci + 1, si + 1);
            kich_ban.push_str(&format!("- **{ma}** ({tl:.1}s): {loi_dan}\n"));
            shots.push(json!({"ma_shot": ma, "chuong": ten, "loai": "anh", "thoi_luong": (tl * 10.0).round() / 10.0,
                "chuyen_dong": chuyen_dong[(ci + si) % 4], "loi_dan": loi_dan, "phu_de": loi_dan,
                "dien_anh": dien_anh::gia_lap(ci, si + 1, false)}));
        }
    }
    ghi_van_ban_nguyen_tu(&da.p("07_kich_ban/tap01_kich_ban.md")?, &kich_ban)?;
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[3].moc)?,
        &json!({"tap": TAP, "nguon_tao": "gia_lap", "shots": shots}),
    )?;
    Ok(
        json!({"so_shot": shots.len(), "tong_giay": shots.iter().filter_map(|s| s["thoi_luong"].as_f64()).sum::<f64>()}),
    )
}

pub(crate) fn doc_shots(da: &DuAn) -> KetQua<Vec<Value>> {
    can_xong(da, "kich_ban")?;
    Ok(doc_json(&da.p(CAC_BUOC[3].moc)?)?["shots"]
        .as_array()
        .cloned()
        .unwrap_or_default())
}

fn rel_keyframe(da: &DuAn, ma_shot: &str) -> String {
    format!(
        "09_tai_san_hinh_anh/da_duyet/{}_{ma_shot}_keyframe_gia_lap.png",
        da.project_id
    )
}

// ------------------------------------------------------------------ 5. Hình

fn buoc_hinh(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let shots = doc_shots(da)?;
    let cc = CongCu::tim(cfg)?;
    let font = tim_font(cfg)?;
    let mut ds = vec![];
    for s in &shots {
        let ma = s["ma_shot"].as_str().unwrap_or("S");
        let rel = rel_keyframe(da, ma);
        let goi_y: String = s["loi_dan"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(50)
            .collect();
        anh_gia_lap(
            &cc,
            &font,
            &da.p(&rel)?,
            1920,
            1080,
            &format!("{ma} · {goi_y}"),
        )?;
        ds.push(json!({"ma_shot": ma, "anh": rel}));
    }
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[4].moc)?,
        &json!({"tap": TAP, "nguon_tao": "gia_lap", "tai_san": ds}),
    )?;
    Ok(json!({"so_anh": ds.len()}))
}

// ------------------------------------------------------------------ 6. Lồng tiếng

/// Mốc thời gian câu phụ đề theo shot (trừ 0,5 giây chồng chuyển cảnh), giống bản Python.
pub(crate) fn moc_phu_de(shots: &[Value]) -> (Vec<(f64, f64, String)>, f64) {
    let (mut cau, mut t) = (vec![], 0.0);
    for (i, s) in shots.iter().enumerate() {
        let d = s["thoi_luong"].as_f64().unwrap_or(3.0);
        let bat_dau = if i == 0 { t } else { t - 0.5 };
        // Câu dài chia thành nhiều dòng nối tiếp, thời gian tỉ lệ theo số ký tự.
        let dong = chia_phu_de(s["phu_de"].as_str().unwrap_or(""));
        let tong_ky_tu: usize = dong.iter().map(|x| x.chars().count()).sum::<usize>().max(1);
        let (mut a, khoang) = (bat_dau + 0.2, d - 0.5);
        for x in dong {
            let b = a + khoang * x.chars().count() as f64 / tong_ky_tu as f64;
            cau.push(((a * 100.0).round() / 100.0, (b * 100.0).round() / 100.0, x));
            a = b;
        }
        t = bat_dau + d;
    }
    (cau, t)
}

pub(crate) const NHAC_THU_VIEN: &str = "nhac/demo_nhac_tong_hop.wav";

fn buoc_long_tieng(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let shots = doc_shots(da)?;
    let cc = CongCu::tim(cfg)?;
    let (cau, tong) = moc_phu_de(&shots);
    ghi_van_ban_nguyen_tu(
        &da.p("10_am_thanh_va_long_tieng/tap01_phu_de.srt")?,
        &tao_srt(&cau),
    )?;
    // Tín hiệu thử thay giọng: nhiễu hồng lọc dải giọng nói, bật trong khoảng mỗi câu. KHÔNG phải giọng người.
    let bat: Vec<String> = cau
        .iter()
        .map(|(a, b, _)| format!("between(t,{a:.2},{b:.2})"))
        .collect();
    let giong = da.p("10_am_thanh_va_long_tieng/tap01_giong_gia_lap.wav")?;
    cc.ff(
        &[
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            format!(
                "anoisesrc=color=pink:amplitude=0.6:d={:.2}:r=48000",
                tong + 0.5
            ),
            "-af".into(),
            format!(
                "highpass=f=300,lowpass=f=3000,volume='min(1,{})':eval=frame",
                bat.join("+")
            ),
            "-ac".into(),
            "2".into(),
            giong.to_string_lossy().into_owned(),
        ],
        None,
    )?;
    dam_bao_nhac(cfg, &cc)?;
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[5].moc)?,
        &json!({"tap": TAP, "nguon_tao": "gia_lap",
        "loi_doc": "10_am_thanh_va_long_tieng/tap01_giong_gia_lap.wav", "phu_de": "10_am_thanh_va_long_tieng/tap01_phu_de.srt",
        "nhac": format!("@thu_vien/{NHAC_THU_VIEN}"), "thoi_luong_giay": tong,
        "ghi_chu": "Giọng giả lập là tín hiệu thử để kiểm tra ducking; giai đoạn 3 thay bằng Edge TTS (miễn phí) hoặc ElevenLabs."}),
    )?;
    Ok(json!({"so_cau": cau.len(), "thoi_luong_giay": (tong * 10.0).round() / 10.0}))
}

/// Nhạc nền thử trong thư viện chung (tạo một lần).
pub(crate) fn dam_bao_nhac(cfg: &CauHinh, cc: &CongCu) -> KetQua<()> {
    let nhac = cfg.duong_dan("thu_vien").join(NHAC_THU_VIEN);
    if !nhac.is_file() {
        std::fs::create_dir_all(nhac.parent().expect("có thư mục cha"))?;
        cc.ff(
            &[
                "-f".into(), "lavfi".into(), "-i".into(),
                "aevalsrc='0.2*sin(2*PI*220*t)+0.15*sin(2*PI*277.18*t)+0.12*sin(2*PI*329.63*t)':s=48000:d=30".into(),
                "-af".into(), "tremolo=f=0.5:d=0.4,aecho=0.8:0.7:60:0.3".into(), "-ac".into(), "2".into(),
                nhac.to_string_lossy().into_owned(),
            ],
            None,
        )?;
    }
    Ok(())
}

const DUOI_NHAC: [&str; 5] = ["mp3", "wav", "m4a", "ogg", "flac"];

/// Tên tệp nhạc nền hợp lệ: chỉ tên tệp (không thư mục), đuôi âm thanh quen thuộc.
pub fn ten_nhac_hop_le(ten: &str) -> bool {
    let ten = ten.trim();
    !ten.is_empty()
        && ten.chars().count() <= 120
        && !ten.starts_with('.')
        && !ten.contains(['/', '\\', ':'])
        && ten
            .rsplit_once('.')
            .is_some_and(|(_, d)| DUOI_NHAC.contains(&d.to_ascii_lowercase().as_str()))
}

/// Nhạc nền cho bước Dựng phim: tệp anh chọn ở `wf5.nhac_nen` (đặt trong thư viện `nhac/`),
/// chưa chọn thì nhạc thử tự tạo. Trả về (đường dẫn dạng `@thu_vien/...`, có phải nhạc thử không).
/// Chọn rồi mà tệp thiếu hoặc tên sai -> lỗi rõ, không lặng lẽ quay về nhạc thử.
pub(crate) fn nhac_nen(cfg: &CauHinh, cc: &CongCu) -> KetQua<(String, bool)> {
    let ten = cfg.chung["wf5"]["nhac_nen"].as_str().unwrap_or("").trim();
    if ten.is_empty() {
        dam_bao_nhac(cfg, cc)?;
        return Ok((format!("@thu_vien/{NHAC_THU_VIEN}"), true));
    }
    let thu_muc = cfg.duong_dan("thu_vien").join("nhac");
    if !ten_nhac_hop_le(ten) {
        return Err(Loi::CauHinh(format!(
            "wf5.nhac_nen '{ten}' không hợp lệ: chỉ ghi tên tệp (.mp3, .wav, .m4a, .ogg, .flac) nằm trong {}",
            thu_muc.display()
        )));
    }
    if !thu_muc.join(ten).is_file() {
        return Err(Loi::CauHinh(format!(
            "không thấy tệp nhạc nền '{ten}': chép tệp vào {} hoặc bỏ chọn trong Cài đặt",
            thu_muc.display()
        )));
    }
    Ok((format!("@thu_vien/nhac/{ten}"), false))
}

/// Âm lượng nhạc nền so với lời đọc (0,05-1), `wf5.am_luong_nhac`, mặc định 0,35.
pub(crate) fn am_luong_nhac(cfg: &CauHinh) -> f64 {
    cfg.chung["wf5"]["am_luong_nhac"]
        .as_f64()
        .filter(|v| v.is_finite())
        .map_or(0.35, |v| v.clamp(0.05, 1.0))
}

// ------------------------------------------------------------------ 7. Dựng phim

/// Nguồn của video theo kết quả bước 4 (kịch bản), 5 (hình), 6 (lồng tiếng).
/// "that" chỉ khi cả ba phần do đúng API thật của phần đó tạo; còn lại "gia_lap" kèm tên phần
/// còn giả lập. Nhãn thiếu hay lạ coi như giả lập (đóng mặc định).
pub(crate) fn nguon_video(
    kb: &Value,
    hinh: &Value,
    lt: &Value,
) -> (&'static str, Value, Vec<&'static str>) {
    let phan = [
        ("kich_ban", "kịch bản", kb, "claude"),
        ("hinh", "hình", hinh, "gemini_anh"),
        ("long_tieng", "lồng tiếng", lt, "google_tts"),
    ];
    let mut thanh_phan = serde_json::Map::new();
    let mut gia_lap = vec![];
    for (ma, ten, v, that) in phan {
        let n = v["nguon_tao"].as_str().unwrap_or("khong_ro");
        thanh_phan.insert(ma.into(), json!(n));
        if n != that {
            gia_lap.push(ten);
        }
    }
    let nguon = if gia_lap.is_empty() {
        "that"
    } else {
        "gia_lap"
    };
    (nguon, Value::Object(thanh_phan), gia_lap)
}

fn buoc_dung_phim(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let shots = doc_shots(da)?;
    can_xong(da, "hinh")?;
    can_xong(da, "long_tieng")?;
    let lt = doc_json(&da.p(CAC_BUOC[5].moc)?)?;
    // Giọng thật dài ngắn khác kịch bản: bước 6 đã tính lại độ dài từng shot cho khớp lời đọc.
    let tl_doc = long_tieng::thoi_luong_khop(&lt, &shots)?;
    // Ảnh lấy theo kết quả bước 5 (thật hoặc giả lập); shot thiếu ảnh -> lỗi rõ, không dựng thiếu hình.
    let anh = hinh_anh::anh_theo_shot(da)?;
    let clip = hinh_anh::clip_theo_shot(da)?;
    // Animatic 3D (Blender) khi bật wf7.dung_3d: thay ảnh tĩnh; clip Kling (AI thật) vẫn ưu tiên hơn khối.
    let clip_3d = crate::dung_3d::clip_neu_bat(cfg, da)?;
    // Clip AI phủ lên animatic (giai đoạn 5) thay khối của shot đó; shot chưa phủ dùng khối hoặc ảnh bước 5.
    let phu = match &clip_3d {
        Some(a) => crate::phu_phong_cach::clip_theo_shot(cfg, da, a)?,
        None => (BTreeMap::new(), vec![]),
    };
    let (phu, phu_cu) = phu;
    let chua_phu_dung_anh = crate::phu_phong_cach::shot_chua_phu(cfg) == "anh_buoc_5";
    let mut so_shot_khoi = 0usize;
    let tl_shots: Vec<Value> = shots
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let ma = s["ma_shot"].as_str().unwrap_or("S");
            let nguon = anh.get(ma).ok_or_else(|| {
                Loi::DuAn(format!(
                    "shot {ma} chưa có ảnh (kịch bản đổi sau bước 5?): chạy lại bước 5 \"Hình\""
                ))
            })?;
            let thoi_luong = tl_doc
                .as_ref()
                .map_or(s["thoi_luong"].clone(), |d| json!(d[i]));
            // Shot cao trào có clip Kling: dựng bằng clip (không chữ chạy Ken Burns).
            let khoi = clip_3d
                .as_ref()
                .and_then(|m| m.get(ma))
                .filter(|_| !chua_phu_dung_anh);
            let (nguon, loai) = match (clip.get(ma), phu.get(ma), khoi) {
                // Clip phủ phong cách (làm sau, từ animatic) thắng clip Kling bước 5 của cùng shot.
                (_, Some(c), _) | (Some(c), None, _) => (c, "video"),
                (None, None, Some(c)) => {
                    so_shot_khoi += 1;
                    (c, "video")
                }
                _ => (nguon, "anh"),
            };
            // Chuyển cảnh theo quyết định của đạo diễn (khối dien_anh thật); kịch bản cũ hoặc giả lập
            // giữ cách cũ (fade giữa mọi shot).
            let da_shot = &s["dien_anh"];
            let chuyen_canh = if i == 0 {
                "cat"
            } else if da_shot.is_object() && da_shot["gia_lap"] != true {
                dien_anh::chuyen_canh_2d(da_shot["chuyen_canh"].as_str().unwrap_or("cat"))
            } else {
                "fade"
            };
            Ok(
                json!({"ma_shot": ma, "nguon": nguon, "loai": loai, "thoi_luong": thoi_luong,
                "chuyen_dong": s["chuyen_dong"], "chuyen_canh": chuyen_canh, "chu": s["chu"]}),
            )
        })
        .collect::<KetQua<_>>()?;
    // Nhạc chọn lúc dựng phim: đổi nhạc chỉ cần dựng lại, không phải lồng tiếng lại.
    let cc = CongCu::tim(cfg)?;
    let (nhac, nhac_thu) = nhac_nen(cfg, &cc)?;
    let (mut nguon, mut thanh_phan, mut gia_lap) = nguon_video(
        &doc_json(&da.p(CAC_BUOC[3].moc)?)?,
        &doc_json(&da.p(CAC_BUOC[4].moc)?)?,
        &lt,
    );
    // Animatic là khối thay thế, chưa phải hình cuối: còn shot nào dựng bằng khối thì tính là phần giả lập
    // (cổng xuất bản chặn). Mọi shot đã phủ AI hoặc thay bằng ảnh bước 5 thì phần 3D không còn khối.
    if clip_3d.is_some() {
        if so_shot_khoi > 0 {
            thanh_phan["dung_3d"] = json!(crate::dung_3d::NGUON);
            gia_lap.push("hình 3D khối thay thế (animatic)");
            nguon = "gia_lap";
        } else {
            thanh_phan["dung_3d"] = json!(if phu.is_empty() {
                "anh_buoc_5"
            } else {
                crate::phu_phong_cach::NGUON
            });
        }
    }
    let tl = json!({"project_id": da.project_id, "ten": TAP, "nguon_tao": nguon,
        "phu_phong_cach_cu": phu_cu,
        "nguon_thanh_phan": thanh_phan, "phan_gia_lap": gia_lap,
        "khung": {"rong": 1920, "cao": 1080, "fps": cfg.chung["media"]["fps"].as_u64().unwrap_or(24)}, "shots": tl_shots,
        "am_thanh": {"loi_doc": lt["loi_doc"], "nhac": nhac, "nhac_thu": nhac_thu, "am_luong_nhac": am_luong_nhac(cfg)},
        "phu_de": lt["phu_de"], "xuat": ["16_9", "9_16"]});
    ghi_json_nguyen_tu(&da.p("12_dung_phim_va_render/tap01_timeline.json")?, &tl)?;
    let tl_phu_cu = tl["phu_phong_cach_cu"].clone();
    let man = BoDungPhim::new(da, cfg, &cc, tl)?.dung()?;
    Ok(
        json!({"thoi_luong_giay": man["thoi_luong_giay"], "giay_render": man["giay_render"],
        "phu_phong_cach_cu": tl_phu_cu,
        "dau_ra": man["dau_ra"].as_array().into_iter().flatten().map(|x| x["duong_dan"].clone()).collect::<Vec<_>>()}),
    )
}

fn video_dau_ra(da: &DuAn) -> KetQua<(Value, Vec<Value>)> {
    can_xong(da, "dung_phim")?;
    let man = doc_json(&da.p(CAC_BUOC[6].moc)?)?;
    let v = man["dau_ra"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| x["duong_dan"].as_str().is_some_and(|d| d.ends_with(".mp4")))
        .cloned()
        .collect();
    Ok((man, v))
}

// ------------------------------------------------------------------ 8. Kiểm định

fn buoc_kiem_dinh(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let (man, videos) = video_dau_ra(da)?;
    let cc = CongCu::tim(cfg)?;
    let mut phieu = vec![];
    let mut tom_tat = vec![];
    for v in &videos {
        let rel = v["duong_dan"].as_str().unwrap_or("");
        let (w, h) = if rel.contains("9_16") {
            (1080, 1920)
        } else {
            (1920, 1080)
        };
        let kv = KyVong {
            rong: Some(w),
            cao: Some(h),
            can_am_thanh: true,
            thoi_luong: man["thoi_luong_giay"].as_f64(),
        };
        let (pt, loi) = kiem_tra_video(&cc, &da.p(rel)?, &da.project_id, rel, &cfg.chinh_sach, &kv);
        tom_tat.push(json!({"video": rel, "so_phat_hien": loi.len(), "lufs": pt.as_ref().and_then(|p| p.lufs),
            "muc_do": loi.iter().map(|p| p["muc_do"].clone()).collect::<Vec<_>>()}));
        phieu.extend(loi);
    }
    ghi_json_nguyen_tu(&da.p(CAC_BUOC[7].moc)?, &json!(phieu))?;
    // QA điện ảnh từng shot (0 đồng) + 7 Bible: báo cáo để người xem và duyệt shot.
    let qa = qa_phim::ghi_bao_cao(cfg, da)?;
    Ok(json!({"video": tom_tat, "tong_phieu": phieu.len(), "qa_shot": qa}))
}

// ------------------------------------------------------------------ 9. Xuất bản (đánh giá cổng)

fn buoc_xuat_ban(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let (man, videos) = video_dau_ra(da)?;
    can_xong(da, "kiem_dinh")?;
    let video = videos
        .first()
        .cloned()
        .ok_or_else(|| Loi::DuAn("không có video đầu ra".into()))?;
    let phieu: Vec<Value> = doc_json(&da.p(CAC_BUOC[7].moc)?)?
        .as_array()
        .cloned()
        .unwrap_or_default();
    let su_kien = da.nhat_ky.doc()?.su_kien;
    let rel = video["duong_dan"].as_str().unwrap_or("");
    let sha = video["sha256"].as_str().unwrap_or("");
    // Tìm phê duyệt của NGƯỜI cho đúng video (theo sha256). App không tự tạo phê duyệt.
    let tim_pd = |pham_vi: &str| {
        su_kien
            .iter()
            .filter(|e| {
                e["loai"] == "phe_duyet"
                    && e["du_lieu"]["pham_vi"] == pham_vi
                    && e["du_lieu"]["doi_tuong"] == rel
            })
            .map(|e| e["du_lieu"].clone())
            .next_back()
    };
    let kq_quyen = cong_quyen(
        da.ho_so_quyen().as_ref(),
        &da.project_id,
        "phat_hanh_cong_khai",
        None,
    );
    let pd_qc = tim_pd("qc");
    let kq_pd_qc = cong_phe_duyet(pd_qc.as_ref(), &da.project_id, rel, sha, "qc");
    let kq_qc = cong_qc(&phieu, None, &cfg.chinh_sach, kq_pd_qc.dat);
    let kq_pd = cong_phe_duyet(
        tim_pd("phat_hanh").as_ref(),
        &da.project_id,
        rel,
        sha,
        "phat_hanh",
    );
    let mut kq_uq = cong_phe_duyet(
        tim_pd("uy_quyen_phat_hanh").as_ref(),
        &da.project_id,
        rel,
        sha,
        "uy_quyen_phat_hanh",
    );
    kq_uq.cong = "uy_quyen_phat_hanh".into();
    let mut kq = cong_phat_hanh(
        &cfg.cong,
        &[&kq_quyen, &kq_qc, &kq_pd, &kq_uq],
        man["nguon_tao"].as_str().unwrap_or("khong_ro"),
    );
    let con_gia_lap: Vec<&str> = man["phan_gia_lap"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !con_gia_lap.is_empty() {
        kq.ly_do.push(format!(
            "phần còn giả lập: {} (bật API phần đó, chạy lại rồi dựng phim lại)",
            con_gia_lap.join(", ")
        ));
        kq.dat = false;
    }
    // Bản dựng cuối chỉ gồm shot đã qua QA máy VÀ được người duyệt theo đúng nội dung hiện tại.
    let qa = qa_phim::danh_gia(cfg, da)?;
    if qa["tat_ca_da_duyet"] != true {
        kq.ly_do.push(format!(
            "QA từng shot chưa xong: {} (sửa shot lỗi, xem và duyệt bằng lệnh duyet-shot, rồi chạy lại)",
            qa["dem"]
        ));
        kq.dat = false;
    }
    // Nhạc thử không chặn xuất bản (tự tạo, không vướng bản quyền) nhưng nghe kém: nhắc để anh thay.
    let mut canh_bao = vec![];
    let tl = doc_json(&da.p("12_dung_phim_va_render/tap01_timeline.json")?)?;
    if tl["am_thanh"]["nhac_thu"] != json!(false) {
        canh_bao.push(
            "nhạc nền đang là nhạc thử: chọn tệp nhạc của anh trong Cài đặt rồi dựng phim lại",
        );
    }
    let bao_cao = json!({"project_id": da.project_id, "luc": bay_gio_utc(), "video": video, "ket_luan": kq, "canh_bao": canh_bao,
        "qa_shot": {"dem": qa["dem"], "tat_ca_da_duyet": qa["tat_ca_da_duyet"]},
        "chi_tiet": [kq_quyen, kq_qc, kq_pd, kq_uq],
        "metadata_mau": {"tieu_de": format!("{} - Tập 1", da.tieu_de()), "mo_ta": "", "the": [], "ngon_ngu": "vi",
            "cong_bo_ai": "Video có sử dụng công cụ AI tạo hình ảnh/giọng nói."}});
    ghi_json_nguyen_tu(&da.p(CAC_BUOC[8].moc)?, &bao_cao)?;
    da.nhat_ky.ghi(
        "danh_gia_phat_hanh",
        json!({"video": rel, "dat": kq.dat, "ly_do": kq.ly_do.iter().take(10).collect::<Vec<_>>()}),
        None,
        None,
    )?;
    Ok(json!({"dat": kq.dat, "ly_do": kq.ly_do, "canh_bao": canh_bao}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nguon_video_chi_that_khi_ca_ba_phan_that() {
        let kb = json!({"nguon_tao": "claude"});
        let hinh = json!({"nguon_tao": "gemini_anh"});
        let lt = json!({"nguon_tao": "google_tts"});
        let (nguon, thanh_phan, gia_lap) = nguon_video(&kb, &hinh, &lt);
        assert_eq!(nguon, "that");
        assert!(gia_lap.is_empty());
        assert_eq!(thanh_phan["hinh"], "gemini_anh");

        // Thiếu một phần thật: vẫn giả lập, nêu đúng tên phần đó.
        let (nguon, _, gia_lap) = nguon_video(&kb, &hinh, &json!({"nguon_tao": "gia_lap"}));
        assert_eq!(nguon, "gia_lap");
        assert_eq!(gia_lap, vec!["lồng tiếng"]);

        // Nhãn lạ, thiếu nhãn, hay nhãn thật đặt nhầm phần: đều coi là giả lập (đóng mặc định).
        let (nguon, _, gia_lap) = nguon_video(&json!({}), &json!({"nguon_tao": "claude"}), &lt);
        assert_eq!(nguon, "gia_lap");
        assert_eq!(gia_lap, vec!["kịch bản", "hình"]);
    }

    #[test]
    fn ten_nhac_chi_nhan_ten_tep_am_thanh() {
        for ok in ["nhac nền 1.mp3", "a.WAV", "b.m4a"] {
            assert!(ten_nhac_hop_le(ok), "{ok}");
        }
        for sai in [
            "", "../a.mp3", "x/a.mp3", "x\\a.mp3", "C:a.mp3", ".mp3", "a.exe", "a",
        ] {
            assert!(!ten_nhac_hop_le(sai), "{sai}");
        }
    }

    #[test]
    fn dem_ten_rieng_bo_dau_cau() {
        let d = dem_ten_rieng(
            "Hôm nay Tô Bình đi chợ. Tô Bình về nhà với Tô Lăng Nguyệt rồi gặp Tô Bình.",
        );
        assert_eq!(d.get("Tô Bình"), Some(&2), "lần đầu câu không tính");
        assert_eq!(d.get("Tô Lăng Nguyệt"), Some(&1));
    }

    #[test]
    fn cat_cau_va_moc_phu_de() {
        let dai = "Câu một khá dài để thử nghiệm cắt câu phụ đề. Câu hai cũng dài không kém đâu nhé bạn ơi. Câu ba.";
        assert_eq!(cau_ngan(dai), dai, "3 câu vẫn dưới 160 ký tự");
        let dai3 = dai.repeat(3);
        assert!(cau_ngan(&dai3).chars().count() <= 160);
        assert!(chia_phu_de(&dai3).iter().all(|d| d.chars().count() <= 80));
        let shots = vec![
            json!({"thoi_luong": 3.0, "phu_de": "a"}),
            json!({"thoi_luong": 4.0, "phu_de": "b"}),
        ];
        let (cau, t) = moc_phu_de(&shots);
        assert_eq!(t, 6.5);
        assert_eq!(cau[1], (2.7, 6.2, "b".to_string()));
    }
}
