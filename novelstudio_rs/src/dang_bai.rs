//! Đăng bài: hàng đợi bài đăng YouTube / Facebook của từng truyện, mỗi bài phải được chủ dự án duyệt.
//!
//! Luật:
//! - Chỉ tạo bài từ video đã qua bước 9 (cổng phát hành ĐẠT, nguồn "that", quyền phát hành công khai, các
//!   phê duyệt của người). Lúc đăng kiểm lại: bước 9 vẫn "xong" và mã băm video không đổi.
//! - Mỗi bài cần người duyệt ghi tên (không phải AI/hệ thống). App không tự duyệt.
//! - Đăng đúng giờ: lịch chạy nền của app (src/lich_chay.rs) đăng bài đã duyệt khi tới giờ; app phải đang mở.
//! - Bài đang đăng mà app tắt: lần mở sau chuyển sang "loi" để anh kiểm tra kênh trước khi thử lại (tránh đăng 2 lần).
//!
//! Tra ngày 16/12/2026:
//! - YouTube videos.insert (https://developers.google.com/youtube/v3/docs/videos/insert): tải lên kiểu resumable
//!   (https://developers.google.com/youtube/v3/guides/using_resumable_upload_protocol), quota riêng 100 lần/ngày;
//!   `status.privacyStatus` private|unlisted|public, `status.containsSyntheticMedia` để khai nội dung AI.
//!   Trang tài liệu hiện ghi video từ dự án API chưa xác minh "không bị giới hạn ở chế độ riêng tư".
//! - Facebook POST /{page-id}/videos (https://developers.facebook.com/docs/graph-api/reference/page/videos/):
//!   `source` (form-data), `title`, `description`, `published`; token Trang của người có quyền CREATE_CONTENT.

use crate::cau_hinh::CauHinh;
use crate::cong::nguoi_hop_le;
use crate::du_an::{self, DuAn};
use crate::loi::{KetQua, Loi};
use crate::nhat_ky::KhoaTep;
use crate::quy_trinh;
use crate::tai_khoan_kenh::{self as tk, FACEBOOK, YOUTUBE};
use crate::tien_ich::{bay_gio_utc, doc_json, doc_thoi_gian, ghi_json_nguyen_tu};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

pub const TEP_HANG_DOI: &str = "14_ban_xuat_ban/dang_bai/hang_doi.json";
const TEP_PHAT_HANH: &str = "14_ban_xuat_ban/tap01/danh_gia_phat_hanh.json";
const TOI_DA_BAI: usize = 500;
/// Facebook: tải một lần (form-data). Video lớn hơn nên đăng tay hoặc chờ bản tải từng phần.
const TOI_DA_FACEBOOK: u64 = 1024 * 1024 * 1024;

static KHOA: Mutex<()> = Mutex::new(());

/// Cổng đăng: chỉ dòng lệnh `cong mo-dang` / `cong dong-dang` ghi (trang web không có đường ghi).
pub const TEP_CONG_DANG: &str = "01_cau_hinh/cong_dang_bai.json";

/// Khóa hàng đợi: khóa trong tiến trình + khóa tệp của hệ điều hành (hai cửa sổ app cùng mở vẫn an toàn).
fn khoa_hang(da: &DuAn) -> KetQua<(std::sync::MutexGuard<'static, ()>, KhoaTep)> {
    let g = KHOA.lock().unwrap_or_else(|e| e.into_inner());
    let k = KhoaTep::lay(
        &da.p("14_ban_xuat_ban/dang_bai/hang_doi.lock")?,
        Duration::from_secs(30),
    )?;
    Ok((g, k))
}

fn doc_cong_dang(cfg: &CauHinh) -> Value {
    doc_json(&cfg.goc.join(TEP_CONG_DANG))
        .ok()
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

/// Cổng đăng của một nền tảng đang mở không.
pub fn cong_dang_mo(cfg: &CauHinh, nt: &str) -> bool {
    doc_cong_dang(cfg)[nt]["mo"] == true
}

pub fn trang_thai_cong_dang(cfg: &CauHinh) -> Value {
    let c = doc_cong_dang(cfg);
    json!(
        tk::NEN_TANG
            .iter()
            .map(|nt| (
                nt.to_string(),
                json!({"mo": c[*nt]["mo"] == true, "nguoi": c[*nt]["nguoi"], "luc": c[*nt]["luc"]})
            ))
            .collect::<serde_json::Map<String, Value>>()
    )
}

/// Mở/đóng cổng đăng. CHỈ dòng lệnh gọi, sau khi chủ dự án ghi tên và gõ CO. `nt = None` khi đóng = đóng hết.
pub fn doi_cong_dang(cfg: &CauHinh, nt: Option<&str>, mo: bool, nguoi: &str) -> KetQua<Value> {
    let nguoi = nguoi.trim();
    if !nguoi_hop_le(nguoi) {
        return Err(Loi::DoiCong(
            "tên người thực hiện không hợp lệ (phải là người thật, không phải AI/hệ thống)".into(),
        ));
    }
    let ds: Vec<&str> = match nt {
        Some(n) if tk::NEN_TANG.contains(&n) => vec![n],
        Some(n) => {
            return Err(Loi::DoiCong(format!(
                "nền tảng '{n}' không hợp lệ (youtube | facebook)"
            )));
        }
        None if !mo => tk::NEN_TANG.to_vec(),
        None => return Err(Loi::DoiCong("mở cổng phải ghi --nen-tang".into())),
    };
    let p = cfg.goc.join(TEP_CONG_DANG);
    let mut khoa = p.clone().into_os_string();
    khoa.push(".lock");
    let _k = KhoaTep::lay(Path::new(&khoa), Duration::from_secs(30))?;
    let mut c = doc_cong_dang(cfg);
    for n in ds {
        c[n] = json!({"mo": mo, "nguoi": nguoi, "luc": bay_gio_utc()});
    }
    ghi_json_nguyen_tu(&p, &c)?;
    Ok(c)
}

pub fn che_do_hop_le(nt: &str) -> &'static [&'static str] {
    match nt {
        YOUTUBE => &["private", "unlisted", "public"],
        FACEBOOK => &["cong_khai", "an"],
        _ => &[],
    }
}

fn doc_hang(da: &DuAn) -> KetQua<Vec<Value>> {
    let p = da.p(TEP_HANG_DOI)?;
    if !p.is_file() {
        return Ok(vec![]);
    }
    Ok(doc_json(&p)?.as_array().cloned().unwrap_or_default())
}

fn ghi_hang(da: &DuAn, ds: &[Value]) -> KetQua<()> {
    let p = da.p(TEP_HANG_DOI)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    ghi_json_nguyen_tu(&p, &json!(ds))
}

/// Sửa một bài dưới khóa. Trả bài sau khi sửa.
fn sua_bai(da: &DuAn, id: &str, f: impl FnOnce(&mut Value) -> KetQua<()>) -> KetQua<Value> {
    let _k = khoa_hang(da)?;
    let mut ds = doc_hang(da)?;
    let b = ds
        .iter_mut()
        .find(|b| b["id"] == id)
        .ok_or_else(|| Loi::DuAn(format!("không có bài đăng {id}")))?;
    f(b)?;
    let kq = b.clone();
    ghi_hang(da, &ds)?;
    Ok(kq)
}

pub fn ds(da: &DuAn) -> KetQua<Vec<Value>> {
    doc_hang(da)
}

fn sha_tep(p: &Path) -> KetQua<String> {
    let mut f = std::fs::File::open(p)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Video đã qua cổng phát hành: (đường dẫn tương đối, sha256, metadata mẫu). Lỗi nói rõ còn thiếu gì.
pub fn video_da_duyet(da: &DuAn) -> KetQua<(String, String, Value)> {
    let buoc = quy_trinh::trang_thai(da);
    if buoc.get(8).is_none_or(|b| b.trang_thai != "xong") {
        return Err(Loi::DuAn(
            "bước 9 Xuất bản chưa xong hoặc cần chạy lại: chạy bước 9 trước khi đăng".into(),
        ));
    }
    let bc = doc_json(&da.p(TEP_PHAT_HANH)?)?;
    if bc["ket_luan"]["dat"] != true {
        let ly_do: Vec<String> = bc["ket_luan"]["ly_do"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .take(5)
            .collect();
        return Err(Loi::DuAn(format!(
            "cổng phát hành chưa đạt, chưa được đăng: {}",
            ly_do.join("; ")
        )));
    }
    let rel = bc["video"]["duong_dan"].as_str().unwrap_or("").to_string();
    let sha = bc["video"]["sha256"].as_str().unwrap_or("").to_string();
    let p = da.p(&rel)?;
    if rel.is_empty() || !p.is_file() {
        return Err(Loi::DuAn("không thấy tệp video đã duyệt".into()));
    }
    if sha_tep(&p)? != sha {
        return Err(Loi::DuAn(
            "video đã đổi sau khi duyệt phát hành: chạy lại bước 8 và 9".into(),
        ));
    }
    Ok((rel, sha, bc["metadata_mau"].clone()))
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct BaiMoi {
    pub nen_tang: String,
    pub tieu_de: String,
    #[serde(default)]
    pub mo_ta: String,
    #[serde(default)]
    pub the: Vec<String>,
    pub che_do: String,
    /// Giờ đăng (RFC 3339, có múi giờ). Trống = đăng ngay khi được duyệt.
    #[serde(default)]
    pub lich: Option<String>,
}

fn kiem_noi_dung(b: &BaiMoi) -> KetQua<(String, Option<String>)> {
    if !tk::NEN_TANG.contains(&b.nen_tang.as_str()) {
        return Err(Loi::DuAn(format!("nền tảng '{}' chưa hỗ trợ", b.nen_tang)));
    }
    if !che_do_hop_le(&b.nen_tang).contains(&b.che_do.as_str()) {
        return Err(Loi::DuAn(format!("chế độ '{}' không hợp lệ", b.che_do)));
    }
    let td = b.tieu_de.trim().to_string();
    // YouTube: tiêu đề tối đa 100 ký tự, không có < >; mô tả tối đa 5000 byte.
    if td.is_empty() || td.chars().count() > 100 || td.contains(['<', '>']) {
        return Err(Loi::DuAn(
            "tiêu đề phải có 1–100 ký tự và không chứa dấu < >".into(),
        ));
    }
    if b.mo_ta.len() > 5000 || b.mo_ta.contains(['<', '>']) {
        return Err(Loi::DuAn(
            "mô tả tối đa 5000 byte, không chứa dấu < >".into(),
        ));
    }
    let tong_the: usize = b.the.iter().map(|t| t.chars().count() + 1).sum();
    if b.the.len() > 30
        || tong_the > 500
        || b.the
            .iter()
            .any(|t| t.trim().is_empty() || t.contains(['<', '>', ',']))
    {
        return Err(Loi::DuAn(
            "thẻ: tối đa 30 thẻ, tổng 500 ký tự, không chứa < > ,".into(),
        ));
    }
    let lich = match b.lich.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some(s) => {
            let t = doc_thoi_gian(s).ok_or_else(|| {
                Loi::DuAn("giờ đăng phải có dạng 2026-12-20T19:00:00+07:00".into())
            })?;
            if t.timestamp() < chrono::Utc::now().timestamp() - 60 {
                return Err(Loi::DuAn("giờ đăng đã qua".into()));
            }
            Some(
                t.with_timezone(&chrono::Utc)
                    .format("%Y-%m-%dT%H:%M:%SZ")
                    .to_string(),
            )
        }
    };
    Ok((td, lich))
}

/// Tạo bài chờ duyệt từ video đã qua cổng phát hành.
pub fn tao(da: &DuAn, b: &BaiMoi) -> KetQua<Value> {
    let (td, lich) = kiem_noi_dung(b)?;
    let (rel, sha, _) = video_da_duyet(da)?;
    let bai = json!({"id": format!("B{}", &uuid::Uuid::new_v4().simple().to_string()[..10]),
        "nen_tang": b.nen_tang, "video": rel, "sha256": sha, "tieu_de": td, "mo_ta": b.mo_ta.trim(),
        "the": b.the.iter().map(|t| t.trim()).collect::<Vec<_>>(), "che_do": b.che_do, "lich": lich,
        "trang_thai": "cho_duyet", "tao_luc": bay_gio_utc(), "duyet": null, "ket_qua": null, "loi": null});
    {
        let _k = khoa_hang(da)?;
        let mut ds = doc_hang(da)?;
        if ds.len() >= TOI_DA_BAI {
            return Err(Loi::DuAn("hàng đợi đầy (500 bài): xóa bớt bài cũ".into()));
        }
        ds.push(bai.clone());
        ghi_hang(da, &ds)?;
    }
    da.nhat_ky.ghi(
        "tao_bai_dang",
        json!({"bai": bai["id"], "nen_tang": b.nen_tang, "tieu_de": td, "lich": lich}),
        None,
        None,
    )?;
    Ok(bai)
}

/// Người duyệt một bài (ghi tên). Bài vào hàng chờ đăng (ngay hoặc đúng giờ hẹn).
pub fn duyet(da: &DuAn, id: &str, nguoi: &str) -> KetQua<Value> {
    let nguoi = nguoi.trim();
    if !nguoi_hop_le(nguoi) {
        return Err(Loi::DuAn(
            "tên người duyệt không hợp lệ (phải là người thật, không phải AI/hệ thống)".into(),
        ));
    }
    let (_, sha, _) = video_da_duyet(da)?;
    let bai = sua_bai(da, id, |b| {
        if b["trang_thai"] != "cho_duyet" && b["trang_thai"] != "loi" {
            return Err(Loi::DuAn(format!(
                "bài đang ở trạng thái {}, không duyệt được",
                b["trang_thai"]
            )));
        }
        if b["sha256"] != sha.as_str() {
            return Err(Loi::DuAn(
                "video đã đổi sau khi tạo bài: hủy bài này và tạo bài mới".into(),
            ));
        }
        b["trang_thai"] = json!("da_duyet");
        b["duyet"] = json!({"nguoi": nguoi, "luc": bay_gio_utc()});
        b["loi"] = Value::Null;
        Ok(())
    })?;
    da.nhat_ky.ghi(
        "duyet_bai_dang",
        json!({"bai": id, "nguoi": nguoi, "nen_tang": bai["nen_tang"], "lich": bai["lich"]}),
        None,
        None,
    )?;
    Ok(bai)
}

pub fn huy(da: &DuAn, id: &str) -> KetQua<Value> {
    sua_bai(da, id, |b| {
        if b["trang_thai"] == "dang_dang" || b["trang_thai"] == "da_dang" {
            return Err(Loi::DuAn(
                "bài đã/đang đăng, không hủy trong app được (xóa trên kênh)".into(),
            ));
        }
        b["trang_thai"] = json!("huy");
        Ok(())
    })
}

/// Lúc mở app: bài kẹt ở "dang_dang" (app tắt giữa chừng) chuyển sang lỗi để người kiểm tra kênh.
pub fn don_dang_do(cfg: &CauHinh) -> usize {
    let mut n = 0;
    for da in du_an::ds_du_an(cfg).into_iter().flatten() {
        let Ok(_k) = khoa_hang(&da) else { continue };
        let Ok(mut ds) = doc_hang(&da) else { continue };
        let mut doi = false;
        for b in ds.iter_mut().filter(|b| b["trang_thai"] == "dang_dang") {
            b["trang_thai"] = json!("loi");
            b["loi"] = json!(
                "app tắt giữa lúc đăng: mở kênh kiểm tra video đã lên chưa, rồi mới Duyệt lại để đăng lại"
            );
            doi = true;
            n += 1;
        }
        if doi {
            let _ = ghi_hang(&da, &ds);
        }
    }
    n
}

/// Bài đã duyệt tới giờ đăng: (mã truyện, id bài).
pub fn den_han(cfg: &CauHinh) -> Vec<(String, String)> {
    let bay_gio = chrono::Utc::now().timestamp();
    let mut kq = vec![];
    for da in du_an::ds_du_an(cfg).into_iter().flatten() {
        for b in doc_hang(&da).unwrap_or_default() {
            let toi_gio = match b["lich"].as_str() {
                None => true,
                Some(s) => doc_thoi_gian(s).is_some_and(|t| t.timestamp() <= bay_gio),
            };
            if b["trang_thai"] == "da_duyet" && toi_gio {
                kq.push((
                    da.project_id.clone(),
                    b["id"].as_str().unwrap_or("").to_string(),
                ));
            }
        }
    }
    kq
}

/// Còn bài đã duyệt chưa đăng (kể cả hẹn giờ sau): app không tự tắt khi đóng tab.
pub fn con_bai_cho_dang(cfg: &CauHinh) -> bool {
    du_an::ds_du_an(cfg).into_iter().flatten().any(|da| {
        doc_hang(&da)
            .unwrap_or_default()
            .iter()
            .any(|b| b["trang_thai"] == "da_duyet")
    })
}

/// Mọi bài của mọi truyện (trang Lịch đăng), sắp theo giờ đăng.
pub fn tat_ca(cfg: &CauHinh) -> Vec<Value> {
    let mut v: Vec<Value> = du_an::ds_du_an(cfg)
        .into_iter()
        .flatten()
        .flat_map(|da| {
            let ma = da.project_id.clone();
            let td = da.tieu_de().to_string();
            doc_hang(&da)
                .unwrap_or_default()
                .into_iter()
                .map(move |mut b| {
                    b["du_an"] = json!(ma);
                    b["ten_truyen"] = json!(td);
                    b
                })
        })
        .collect();
    let khoa = |b: &Value| {
        b["lich"]
            .as_str()
            .or(b["duyet"]["luc"].as_str())
            .or(b["tao_luc"].as_str())
            .unwrap_or("")
            .to_string()
    };
    v.sort_by_key(khoa);
    v
}

// ------------------------------------------------------------------ Đăng thật

fn dang_youtube(cfg: &CauHinh, p: &Path, b: &Value) -> Result<(String, String), String> {
    let token = tk::token_youtube(cfg).map_err(|e| e.to_string())?;
    let goc = tk::goc_youtube().map_err(|e| e.to_string())?;
    let co = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    let than = json!({
        "snippet": {"title": b["tieu_de"], "description": b["mo_ta"], "tags": b["the"], "defaultLanguage": "vi"},
        "status": {"privacyStatus": b["che_do"], "selfDeclaredMadeForKids": false, "containsSyntheticMedia": true}
    });
    let url = format!("{goc}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status");
    let tl = tk::tac_tu(&goc, Duration::from_secs(60))
        .post(&url)
        .header("authorization", &format!("Bearer {token}"))
        .header("content-type", "application/json; charset=UTF-8")
        .header("x-upload-content-length", &co.to_string())
        .header("x-upload-content-type", "video/mp4")
        .send(than.to_string())
        .map_err(|e| format!("không kết nối được YouTube: {e}"))?;
    let vi_tri = tl
        .headers()
        .get("location")
        .and_then(|h| h.to_str().ok())
        .map(String::from);
    let (ma, v) = tk::doc_phan_hoi(tl);
    let Some(vi_tri) = vi_tri.filter(|_| ma == 200) else {
        return Err(format!(
            "YouTube từ chối mở phiên tải lên: {}",
            tk::loi_tu(ma, &v)
        ));
    };
    // Chỉ gửi token tới đúng máy chủ YouTube.
    if !vi_tri.starts_with(&format!("{goc}/")) {
        return Err("địa chỉ tải lên YouTube trả về lạ, dừng để an toàn".into());
    }
    let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let tl = tk::tac_tu(&goc, Duration::from_secs(4 * 3600))
        .put(&vi_tri)
        .header("authorization", &format!("Bearer {token}"))
        .header("content-type", "video/mp4")
        .header("content-length", &co.to_string())
        .send(f)
        .map_err(|e| format!("tải video lên YouTube bị ngắt: {e}"))?;
    let (ma, v) = tk::doc_phan_hoi(tl);
    match (ma, v["id"].as_str()) {
        (200 | 201, Some(id)) => Ok((id.to_string(), format!("https://youtu.be/{id}"))),
        _ => Err(format!("YouTube không nhận video: {}", tk::loi_tu(ma, &v))),
    }
}

fn dang_facebook(cfg: &CauHinh, p: &Path, b: &Value) -> Result<(String, String), String> {
    let (trang, token, _) = tk::trang_facebook(cfg).map_err(|e| e.to_string())?;
    let goc = tk::goc_facebook_video().map_err(|e| e.to_string())?;
    let co = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    if co > TOI_DA_FACEBOOK {
        return Err("video lớn hơn 1 GB: bản này chưa đăng được lên Facebook".into());
    }
    let ranh = format!("----NovelStudio{}", uuid::Uuid::new_v4().simple());
    let mut dau = Vec::new();
    let mo_ta = format!(
        "{}{}",
        b["mo_ta"].as_str().unwrap_or(""),
        b["the"]
            .as_array()
            .filter(|a| !a.is_empty())
            .map(|a| format!(
                "\n\n{}",
                a.iter()
                    .filter_map(|t| t.as_str())
                    .map(|t| format!("#{}", t.replace(' ', "")))
                    .collect::<Vec<_>>()
                    .join(" ")
            ))
            .unwrap_or_default()
    );
    let cong_khai = if b["che_do"] == "an" { "false" } else { "true" };
    for (k, v) in [
        ("access_token", token.as_str()),
        ("title", b["tieu_de"].as_str().unwrap_or("")),
        ("description", mo_ta.as_str()),
        ("published", cong_khai),
    ] {
        dau.extend_from_slice(
            format!("--{ranh}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n")
                .as_bytes(),
        );
    }
    dau.extend_from_slice(
        format!("--{ranh}\r\nContent-Disposition: form-data; name=\"source\"; filename=\"video.mp4\"\r\nContent-Type: video/mp4\r\n\r\n").as_bytes(),
    );
    let cuoi = format!("\r\n--{ranh}--\r\n").into_bytes();
    let tong = dau.len() as u64 + co + cuoi.len() as u64;
    let f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut doc = std::io::Cursor::new(dau)
        .chain(f)
        .chain(std::io::Cursor::new(cuoi));
    let tl = tk::tac_tu(&goc, Duration::from_secs(4 * 3600))
        .post(format!("{goc}/{}/{trang}/videos", tk::PHIEN_BAN_GRAPH))
        .header(
            "content-type",
            &format!("multipart/form-data; boundary={ranh}"),
        )
        .header("content-length", &tong.to_string())
        .send(ureq::SendBody::from_reader(&mut doc))
        .map_err(|e| format!("tải video lên Facebook bị ngắt: {e}"))?;
    let (ma, v) = tk::doc_phan_hoi(tl);
    match (ma, v["id"].as_str()) {
        (200, Some(id)) => Ok((
            id.to_string(),
            format!("https://www.facebook.com/{trang}/videos/{id}"),
        )),
        _ => Err(format!("Facebook không nhận video: {}", tk::loi_tu(ma, &v))),
    }
}

/// Đăng một bài đã duyệt. Kiểm lại mọi điều kiện ngay trước khi gửi.
pub fn dang(cfg: &CauHinh, da: &DuAn, id: &str) -> KetQua<Value> {
    // Kiểm trước khi chuyển trạng thái: chưa đủ điều kiện thì bài thành lỗi, không gửi gì.
    let kiem = video_da_duyet(da).and_then(|(rel, sha, _)| {
        let b = doc_hang(da)?
            .into_iter()
            .find(|b| b["id"] == id)
            .ok_or_else(|| Loi::DuAn(format!("không có bài {id}")))?;
        if b["video"] != rel.as_str() || b["sha256"] != sha.as_str() {
            return Err(Loi::DuAn(
                "video đã đổi sau khi duyệt bài: hủy bài này và tạo bài mới".into(),
            ));
        }
        let nt = b["nen_tang"].as_str().unwrap_or("");
        if cfg.cong["STAGING_PILOT"] != "AUTHORIZED" {
            return Err(Loi::DuAn("STAGING_PILOT chưa AUTHORIZED: chưa được phát hành".into()));
        }
        if !cong_dang_mo(cfg, nt) {
            return Err(Loi::DuAn(format!(
                "cổng đăng {nt} đang đóng: chủ dự án mở bằng lệnh `NovelStudio.exe cong mo-dang --nen-tang {nt}`"
            )));
        }
        if !tk::da_ket_noi(cfg, nt) {
            return Err(Loi::DuAn(format!(
                "chưa kết nối tài khoản {nt}: vào trang Tài khoản kênh"
            )));
        }
        Ok(())
    });
    let bai = sua_bai(da, id, |b| {
        if b["trang_thai"] != "da_duyet"
            || b["duyet"]["nguoi"]
                .as_str()
                .is_none_or(|n| !nguoi_hop_le(n))
        {
            return Err(Loi::DuAn("bài chưa được người duyệt".into()));
        }
        match &kiem {
            Ok(()) => b["trang_thai"] = json!("dang_dang"),
            Err(e) => {
                b["trang_thai"] = json!("loi");
                b["loi"] = json!(e.to_string());
            }
        }
        b["bat_dau_dang"] = json!(bay_gio_utc());
        Ok(())
    })?;
    if bai["trang_thai"] == "loi" {
        return Ok(bai);
    }
    let p = da.p(bai["video"].as_str().unwrap_or(""))?;
    let kq = match bai["nen_tang"].as_str() {
        Some(YOUTUBE) => dang_youtube(cfg, &p, &bai),
        Some(FACEBOOK) => dang_facebook(cfg, &p, &bai),
        _ => Err("nền tảng lạ".into()),
    };
    // Tệp bị ghi đè trong lúc tải thì bản trên kênh có thể hỏng: báo lỗi để anh kiểm tra.
    let kq = match kq {
        Ok(x) if sha_tep(&p).ok().as_deref() != bai["sha256"].as_str() => Err(format!(
            "video bị đổi trong lúc tải lên ({}): mở bài trên kênh kiểm tra, xóa nếu hỏng",
            x.1
        )),
        k => k,
    };
    let bai = sua_bai(da, id, |b| {
        match &kq {
            Ok((vid, url)) => {
                b["trang_thai"] = json!("da_dang");
                b["ket_qua"] = json!({"id": vid, "url": url, "luc": bay_gio_utc()});
            }
            Err(e) => {
                b["trang_thai"] = json!("loi");
                b["loi"] = json!(e);
            }
        }
        Ok(())
    })?;
    da.nhat_ky.ghi(
        "dang_bai",
        json!({"bai": id, "nen_tang": bai["nen_tang"], "tieu_de": bai["tieu_de"], "dat": kq.is_ok(),
            "url": bai["ket_qua"]["url"], "loi": bai["loi"]}),
        None,
        None,
    )?;
    Ok(bai)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bai(nt: &str, che_do: &str, td: &str) -> BaiMoi {
        BaiMoi {
            nen_tang: nt.into(),
            tieu_de: td.into(),
            mo_ta: String::new(),
            the: vec![],
            che_do: che_do.into(),
            lich: None,
        }
    }

    #[test]
    fn kiem_noi_dung_bai() {
        assert!(kiem_noi_dung(&bai("youtube", "private", "Tập 1")).is_ok());
        assert!(kiem_noi_dung(&bai("youtube", "cong_khai", "Tập 1")).is_err());
        assert!(kiem_noi_dung(&bai("facebook", "an", "Tập 1")).is_ok());
        assert!(kiem_noi_dung(&bai("tiktok", "private", "Tập 1")).is_err());
        assert!(kiem_noi_dung(&bai("youtube", "private", "")).is_err());
        assert!(kiem_noi_dung(&bai("youtube", "private", &"a".repeat(101))).is_err());
        assert!(kiem_noi_dung(&bai("youtube", "private", "a <b>")).is_err());
        let mut b = bai("youtube", "public", "Tập 1");
        b.lich = Some("2020-01-01T00:00:00+07:00".into());
        assert!(kiem_noi_dung(&b).is_err());
        b.lich = Some("2099-01-01T19:00:00+07:00".into());
        assert_eq!(
            kiem_noi_dung(&b).unwrap().1.as_deref(),
            Some("2099-01-01T12:00:00Z")
        );
        b.lich = Some("ngày mai".into());
        assert!(kiem_noi_dung(&b).is_err());
    }
}
