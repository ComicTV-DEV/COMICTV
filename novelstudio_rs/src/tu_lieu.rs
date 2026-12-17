//! Phòng Tư liệu: tìm ảnh lịch sử và thông tin tham khảo trong các kho mở của thế giới, lưu vào thư viện
//! dùng chung kèm nguồn và giấy phép, và ghi note cho vault Obsidian.
//!
//! Nguồn (tra 17/12/2026, đều miễn phí, không cần khóa):
//! - Wikipedia: `action=query&list=search` + `/api/rest_v1/page/summary/<tên>`. Văn bản CC BY-SA 4.0.
//! - Wikimedia Commons: `generator=search` (namespace 6 = tệp) + `prop=imageinfo&iiprop=url|extmetadata`.
//!   Giấy phép từng ảnh nằm trong `extmetadata.LicenseShortName`.
//! - Bảo tàng Met: `/public/collection/v1.1/search?q&hasImages&limit` (bản v1 bị bỏ từ 1/10/2026) rồi
//!   `/objects/<id>`; `isPublicDomain` = Open Access CC0 (https://metmuseum.github.io, tối đa 80 lần/giây).
//! - Art Institute of Chicago: `/api/v1/artworks/search?q&fields&limit`; ảnh qua IIIF
//!   `https://www.artic.edu/iiif/2/<image_id>/full/843,/0/default.jpg`; `is_public_domain` = CC0.
//! - Thư viện Quốc hội Mỹ (loc.gov): `/photos/?q&fo=json&c`; quyền ghi theo từng ảnh, nhiều ảnh "No known
//!   restrictions"; tối đa 20 lần/phút (https://www.loc.gov/apis/json-and-yaml/working-within-limits/).
//!
//! An toàn: chỉ GET tới đúng các máy chủ trên (https, không cổng lạ, không theo chuyển hướng); chỉ chạy khi
//! chủ dự án đã mở cổng (`wikipedia` cho Wikipedia và Commons, `thu_vien_mo` cho Met, AIC, LoC), không tốn
//! tiền nên không cần ngân sách. Mọi kết quả là THAM KHẢO, không phải nội dung truyện: app không tự đưa vào
//! Bible hay kịch bản. Ảnh giấy phép không rõ vẫn hiện để tham khảo nhưng ghi "chỉ tham khảo".

use crate::cau_hinh::CauHinh;
use crate::cong::cong_ket_noi_ngoai;
use crate::loi::{KetQua, Loi};
use crate::tien_ich::{
    bay_gio_utc, doc_json, ghi_byte_nguyen_tu, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu,
    sha256_chuoi, tao_slug,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// Cổng cho Wikipedia và Wikimedia Commons (đã có trong danh mục nhà cung cấp từ bản V2).
pub const NCC_WIKI: &str = "wikipedia";
/// Cổng cho bảo tàng và thư viện mở (Met, Art Institute of Chicago, Thư viện Quốc hội Mỹ).
pub const NCC_THU_VIEN: &str = "thu_vien_mo";
pub const THU_MUC: &str = "05_thu_vien_dung_chung/tu_lieu";
pub const THU_MUC_ANH: &str = "05_thu_vien_dung_chung/tu_lieu/anh";
pub const REL_MUC_LUC: &str = "05_thu_vien_dung_chung/tu_lieu/muc_luc.json";
/// Note tư liệu trong vault Obsidian (vault = thư mục gốc NovelStudio).
pub const THU_MUC_NOTE: &str = "06_kho_tri_thuc/_Tư liệu";
const UA: &str = "NovelStudio/1.0 (https://github.com/ComicTV-DEV/COMICTV)";
const ANH_TOI_DA_BYTE: u64 = 20 * 1024 * 1024;
const JSON_TOI_DA_BYTE: u64 = 4 * 1024 * 1024;
pub const SO_KET_QUA_TOI_DA: usize = 12;

/// (mã, tên hiện, cổng)
pub const NGUON: [(&str, &str, &str); 5] = [
    ("wikipedia", "Wikipedia (bài viết)", NCC_WIKI),
    ("commons", "Wikimedia Commons (ảnh)", NCC_WIKI),
    ("met", "Bảo tàng Met, New York", NCC_THU_VIEN),
    ("aic", "Art Institute of Chicago", NCC_THU_VIEN),
    ("loc", "Thư viện Quốc hội Mỹ", NCC_THU_VIEN),
];

/// Ngôn ngữ Wikipedia được phép.
pub const NGON_NGU: [&str; 7] = ["vi", "en", "zh", "ja", "ko", "fr", "de"];

/// Mục mặc định trong danh mục nhà cung cấp khi file cấu hình cũ chưa có.
pub fn muc_cau_hinh_mac_dinh_thu_vien() -> Value {
    json!({"mo_ta": "Ảnh và hiện vật lịch sử từ bảo tàng, thư viện mở (Met, Art Institute of Chicago, Thư viện Quốc hội Mỹ). Miễn phí, không khóa.",
        "co_phi": false, "bien_moi_truong_key": null, "timeout_giay": 20})
}

pub fn muc_cau_hinh_mac_dinh_wiki() -> Value {
    json!({"mo_ta": "Tra cứu Wikipedia và ảnh Wikimedia Commons (miễn phí, không khóa).",
        "co_phi": false, "bien_moi_truong_key": null, "timeout_giay": 20})
}

fn nguon(ma: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    NGUON.iter().find(|n| n.0 == ma)
}

/// Lệnh chủ dự án gõ để cho app ra mạng với một nhóm nguồn (cổng không tốn tiền).
/// Lệnh mở cổng cho nguồn miễn phí. `cong mo-api` ghi đè ngân sách chung, nên lệnh gợi ý
/// giữ đúng số đang dùng (mặc định 5/1 khi cổng chưa có ngân sách) để không hạ ngân sách
/// của các nhà cung cấp trả phí đã mở.
pub fn lenh_mo_cong_theo(cong: &Value, ncc: &str) -> String {
    let so = |k: &str, md: f64| {
        cong[k]
            .as_f64()
            .filter(|x| x.is_finite() && *x > 0.0)
            .unwrap_or(md)
    };
    format!(
        "NovelStudio.exe cong mo-api --nha-cung-cap {ncc} --ngan-sach-usd {} --tran-moi-viec-usd {}",
        so("MVP_EXTERNAL_API_BUDGET_USD", 5.0),
        so("tran_chi_phi_moi_cong_viec_usd", 1.0)
    )
}

// ------------------------------------------------------------------ mạng

pub struct PhanHoiWeb {
    pub ma: u16,
    pub loai: String,
    pub than: Vec<u8>,
}

/// Lớp gọi mạng, tách ra để test không cần mạng.
pub trait MayChu: Sync {
    fn lay(&self, url: &str, toi_da: u64) -> Result<PhanHoiWeb, String>;
}

/// Máy chủ được gọi. Chỉ https, đúng tên máy, không cổng, không thông tin đăng nhập.
pub fn url_hop_le(url: &str) -> bool {
    let Some(sau) = url.strip_prefix("https://") else {
        return false;
    };
    let host = sau.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains(['@', ':']) || url.contains(char::is_whitespace) {
        return false;
    }
    const CO_DINH: [&str; 8] = [
        "commons.wikimedia.org",
        "upload.wikimedia.org",
        "collectionapi.metmuseum.org",
        "images.metmuseum.org",
        "api.artic.edu",
        "www.artic.edu",
        "www.loc.gov",
        "tile.loc.gov",
    ];
    CO_DINH.contains(&host)
        || NGON_NGU
            .iter()
            .any(|l| host == format!("{l}.wikipedia.org"))
}

pub struct MayChuThat {
    agent: ureq::Agent,
}

impl Default for MayChuThat {
    fn default() -> Self {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let b = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(30)));
        Self {
            agent: ureq::Agent::from(b.build()),
        }
    }
}

impl MayChu for MayChuThat {
    fn lay(&self, url: &str, toi_da: u64) -> Result<PhanHoiWeb, String> {
        if !url_hop_le(url) {
            return Err("địa chỉ không thuộc các kho được phép".into());
        }
        let mut tl = self
            .agent
            .get(url)
            .header("user-agent", UA)
            .header("api-user-agent", UA)
            .header("aic-user-agent", UA)
            .call()
            .map_err(|e| format!("không kết nối được: {e}"))?;
        let ma = tl.status().as_u16();
        let loai = tl
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_lowercase();
        let than = tl
            .body_mut()
            .with_config()
            .limit(toi_da)
            .read_to_vec()
            .map_err(|e| format!("đọc phản hồi lỗi: {e}"))?;
        Ok(PhanHoiWeb { ma, loai, than })
    }
}

fn lay_json(mc: &dyn MayChu, url: &str) -> Result<Value, String> {
    let p = mc.lay(url, JSON_TOI_DA_BYTE)?;
    match p.ma {
        200 => serde_json::from_slice(&p.than).map_err(|_| "phản hồi không phải JSON".into()),
        404 => Ok(Value::Null),
        429 => Err("HTTP 429: hỏi quá nhanh, đợi vài phút rồi thử lại".into()),
        m => Err(format!("HTTP {m}")),
    }
}

/// Mã hóa phần truy vấn của URL (RFC 3986, giữ ký tự không cần mã hóa).
pub fn ma_hoa(s: &str) -> String {
    let mut kq = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            kq.push(b as char);
        } else {
            kq.push_str(&format!("%{b:02X}"));
        }
    }
    kq
}

// ------------------------------------------------------------------ đọc phản hồi từng kho

/// Bỏ thẻ HTML, giải vài thực thể thường gặp, gộp khoảng trắng, cắt độ dài.
pub fn lam_sach(s: &str, toi_da: usize) -> String {
    let mut kq = String::new();
    let mut trong_the = false;
    for c in s.chars() {
        match c {
            '<' => trong_the = true,
            '>' if trong_the => {
                trong_the = false;
                kq.push(' ');
            }
            _ if !trong_the => kq.push(c),
            _ => {}
        }
    }
    let kq = kq
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    let gon = kq.split_whitespace().collect::<Vec<_>>().join(" ");
    if gon.chars().count() > toi_da {
        format!("{}…", gon.chars().take(toi_da).collect::<String>())
    } else {
        gon
    }
}

/// Xếp mức dùng theo tên giấy phép: dung_duoc (phạm vi công cộng, CC0), ghi_cong (CC BY, CC BY-SA,
/// "No known restrictions" của LoC: vẫn nên ghi công),
/// chi_tham_khao (còn lại hoặc không rõ).
pub fn muc_dung(giay_phep: &str) -> &'static str {
    let g = giay_phep.trim().to_lowercase().replace(['-', '_'], " ");
    let co = |x: &str| {
        g.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == x)
    };
    // Phủ định ("not public domain", "no/non ...") hoặc hạn chế thương mại/phái sinh
    // (NC, ND, "non commercial", "no derivatives") thì chỉ để tham khảo.
    let phu_dinh = g.contains("not ")
        || (g.starts_with("no ") && !g.contains("no known restrictions"))
        || g.contains("non ")
        || g.contains("copyright");
    let han_che = co("nc")
        || co("nd")
        || g.contains("noncommercial")
        || g.contains("non commercial")
        || g.contains("noderiv")
        || g.contains("no deriv");
    if phu_dinh || han_che {
        "chi_tham_khao"
    } else if g.contains("public domain") || co("pd") || g.starts_with("pd") || co("cc0") {
        "dung_duoc"
    } else if g.starts_with("cc by")
        || g.starts_with("attribution")
        || g.contains("no known restrictions")
    {
        "ghi_cong"
    } else {
        "chi_tham_khao"
    }
}

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a.first().map(s).unwrap_or_default(),
        _ => String::new(),
    }
}

fn noi(phan: &[String]) -> String {
    phan.iter()
        .filter(|x| !x.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn url_tim_wiki(lang: &str, q: &str, so: usize) -> String {
    format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&list=search&format=json&utf8=1&srlimit={so}&srsearch={}",
        ma_hoa(q)
    )
}

pub fn doc_tim_wiki(v: &Value) -> Vec<String> {
    v["query"]["search"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x["title"].as_str().map(String::from))
        .collect()
}

pub fn url_tom_tat(lang: &str, tieu_de: &str) -> String {
    format!(
        "https://{lang}.wikipedia.org/api/rest_v1/page/summary/{}",
        ma_hoa(&tieu_de.replace(' ', "_"))
    )
}

pub fn doc_tom_tat(v: &Value, lang: &str) -> Option<Value> {
    let tieu_de = v["title"].as_str()?;
    let trang = v["content_urls"]["desktop"]["page"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| {
            format!(
                "https://{lang}.wikipedia.org/wiki/{}",
                ma_hoa(&tieu_de.replace(' ', "_"))
            )
        });
    let anh = v["thumbnail"]["source"].as_str().unwrap_or("").to_string();
    Some(json!({
        "id": format!("wikipedia:{lang}:{}", v["pageid"].as_u64().map(|x| x.to_string()).unwrap_or_else(|| tieu_de.into())),
        "nguon": "wikipedia", "loai": "bai_viet", "tieu_de": tieu_de,
        "mo_ta": lam_sach(v["description"].as_str().unwrap_or(""), 200),
        "tom_tat": lam_sach(v["extract"].as_str().unwrap_or(""), 2000),
        "ngay": "", "tac_gia": format!("Wikipedia tiếng {lang}"),
        "giay_phep": "CC BY-SA 4.0", "giay_phep_url": "https://creativecommons.org/licenses/by-sa/4.0/",
        "muc_dung": "ghi_cong",
        "ghi_cong": format!("Wikipedia, “{tieu_de}”, CC BY-SA 4.0"),
        "anh_nho": if url_hop_le(&anh) { anh } else { String::new() }, "anh_lon": "",
        "trang_goc": trang, "ngon_ngu": lang,
    }))
}

pub fn url_commons(q: &str, so: usize) -> String {
    format!(
        "https://commons.wikimedia.org/w/api.php?action=query&format=json&generator=search&gsrnamespace=6&gsrlimit={so}&prop=imageinfo&iiprop=url%7Cextmetadata%7Cmime&iiurlwidth=1280&gsrsearch={}",
        ma_hoa(q)
    )
}

pub fn doc_commons(v: &Value) -> Vec<Value> {
    let mut trang: Vec<&Value> = v["query"]["pages"]
        .as_object()
        .map(|m| m.values().collect())
        .unwrap_or_default();
    trang.sort_by_key(|p| p["index"].as_u64().unwrap_or(u64::MAX));
    trang
        .into_iter()
        .filter_map(|p| {
            let ii = &p["imageinfo"][0];
            let mime = ii["mime"].as_str().unwrap_or("");
            if !matches!(mime, "image/jpeg" | "image/png" | "image/webp" | "image/gif") {
                return None;
            }
            let m = &ii["extmetadata"];
            let gp = lam_sach(m["LicenseShortName"]["value"].as_str().unwrap_or(""), 80);
            let tac_gia = lam_sach(m["Artist"]["value"].as_str().unwrap_or(""), 150);
            let ten = p["title"].as_str()?.trim_start_matches("File:").to_string();
            let tieu_de = ten.rsplit_once('.').map(|x| x.0).unwrap_or(&ten).to_string();
            let anh = ii["thumburl"]
                .as_str()
                .or(ii["url"].as_str())
                .unwrap_or("")
                .to_string();
            let ghi = if tac_gia.is_empty() {
                format!("{tieu_de}, Wikimedia Commons, {gp}")
            } else {
                format!("{tac_gia}, “{tieu_de}”, Wikimedia Commons, {gp}")
            };
            Some(json!({
                "id": format!("commons:{}", p["pageid"].as_u64().unwrap_or(0)),
                "nguon": "commons", "loai": "anh", "tieu_de": tieu_de,
                "mo_ta": lam_sach(m["ImageDescription"]["value"].as_str().unwrap_or(""), 300),
                "ngay": lam_sach(m["DateTimeOriginal"]["value"].as_str().unwrap_or(""), 60),
                "tac_gia": tac_gia, "giay_phep": if gp.is_empty() { "Không rõ".to_string() } else { gp.clone() },
                "giay_phep_url": m["LicenseUrl"]["value"].as_str().unwrap_or(""),
                "muc_dung": muc_dung(&gp), "ghi_cong": ghi,
                "anh_nho": anh, "anh_lon": anh,
                "trang_goc": ii["descriptionurl"].as_str().unwrap_or(""),
            }))
        })
        .collect()
}

pub fn url_met_tim(q: &str, so: usize) -> String {
    format!(
        "https://collectionapi.metmuseum.org/public/collection/v1.1/search?hasImages=true&offset=0&limit={so}&q={}",
        ma_hoa(q)
    )
}

pub fn doc_met_tim(v: &Value) -> Vec<u64> {
    v["objectIDs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect()
}

pub fn url_met_vat(id: u64) -> String {
    format!("https://collectionapi.metmuseum.org/public/collection/v1/objects/{id}")
}

pub fn doc_met_vat(v: &Value) -> Option<Value> {
    let anh = v["primaryImageSmall"].as_str().filter(|x| !x.is_empty())?;
    let id = v["objectID"].as_u64()?;
    let tieu_de = lam_sach(v["title"].as_str().unwrap_or("Không tên"), 200);
    let cong_cong = v["isPublicDomain"] == true;
    let gp = if cong_cong {
        "CC0 (Met Open Access)"
    } else {
        "Có bản quyền (Met)"
    };
    let tac_gia = lam_sach(v["artistDisplayName"].as_str().unwrap_or(""), 150);
    let van_hoa = lam_sach(v["culture"].as_str().unwrap_or(""), 80);
    Some(json!({
        "id": format!("met:{id}"), "nguon": "met", "loai": "anh", "tieu_de": tieu_de,
        "mo_ta": noi(&[van_hoa, lam_sach(v["objectName"].as_str().unwrap_or(""), 80), lam_sach(v["medium"].as_str().unwrap_or(""), 120)]),
        "ngay": lam_sach(v["objectDate"].as_str().unwrap_or(""), 60),
        "tac_gia": tac_gia, "giay_phep": gp,
        "giay_phep_url": if cong_cong { "https://creativecommons.org/publicdomain/zero/1.0/" } else { "https://www.metmuseum.org/policies/terms-and-conditions" },
        "muc_dung": if cong_cong { "dung_duoc" } else { "chi_tham_khao" },
        "ghi_cong": format!("The Metropolitan Museum of Art, “{tieu_de}”{}", if cong_cong { ", CC0" } else { "" }),
        "anh_nho": anh, "anh_lon": anh,
        "trang_goc": v["objectURL"].as_str().unwrap_or(""),
    }))
}

pub fn url_aic(q: &str, so: usize) -> String {
    format!(
        "https://api.artic.edu/api/v1/artworks/search?limit={so}&fields=id,title,image_id,is_public_domain,artist_display,date_display,place_of_origin,medium_display&q={}",
        ma_hoa(q)
    )
}

pub fn doc_aic(v: &Value) -> Vec<Value> {
    let iiif = v["config"]["iiif_url"]
        .as_str()
        .filter(|u| url_hop_le(u))
        .unwrap_or("https://www.artic.edu/iiif/2");
    v["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let img = x["image_id"].as_str().filter(|i| {
                !i.is_empty() && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })?;
            let id = x["id"].as_u64()?;
            let tieu_de = lam_sach(x["title"].as_str().unwrap_or("Không tên"), 200);
            let cong_cong = x["is_public_domain"] == true;
            Some(json!({
                "id": format!("aic:{id}"), "nguon": "aic", "loai": "anh", "tieu_de": tieu_de,
                "mo_ta": noi(&[lam_sach(x["place_of_origin"].as_str().unwrap_or(""), 80), lam_sach(x["medium_display"].as_str().unwrap_or(""), 120)]),
                "ngay": lam_sach(x["date_display"].as_str().unwrap_or(""), 60),
                "tac_gia": lam_sach(x["artist_display"].as_str().unwrap_or(""), 150),
                "giay_phep": if cong_cong { "CC0 (AIC Open Access)" } else { "Có bản quyền (AIC)" },
                "giay_phep_url": if cong_cong { "https://creativecommons.org/publicdomain/zero/1.0/" } else { "https://www.artic.edu/terms" },
                "muc_dung": if cong_cong { "dung_duoc" } else { "chi_tham_khao" },
                "ghi_cong": format!("Art Institute of Chicago, “{tieu_de}”{}", if cong_cong { ", CC0" } else { "" }),
                "anh_nho": format!("{iiif}/{img}/full/400,/0/default.jpg"),
                "anh_lon": format!("{iiif}/{img}/full/843,/0/default.jpg"),
                "trang_goc": format!("https://www.artic.edu/artworks/{id}"),
            }))
        })
        .collect()
}

pub fn url_loc(q: &str, so: usize) -> String {
    format!("https://www.loc.gov/photos/?fo=json&c={so}&q={}", ma_hoa(q))
}

/// Bỏ phần đuôi `#h=..&w=..` mà loc.gov gắn vào địa chỉ ảnh.
fn bo_neo(u: &str) -> String {
    u.split('#').next().unwrap_or("").to_string()
}

pub fn doc_loc(v: &Value) -> Vec<Value> {
    v["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| {
            let anh: Vec<String> = x["image_url"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|u| u.as_str())
                .map(|u| {
                    if u.starts_with("//") {
                        format!("https:{u}")
                    } else {
                        u.to_string()
                    }
                })
                .map(|u| bo_neo(&u))
                .filter(|u| url_hop_le(u))
                .collect();
            let nho = anh.first()?.clone();
            let lon = anh.last().cloned().unwrap_or_else(|| nho.clone());
            let trang = s(&x["url"]);
            let tieu_de = lam_sach(&s(&x["title"]), 200);
            let quyen = lam_sach(
                &[s(&x["rights"]), s(&x["item"]["rights_advisory"])]
                    .into_iter()
                    .find(|r| !r.is_empty())
                    .unwrap_or_default(),
                200,
            );
            let gp = if quyen.is_empty() {
                "Chưa rõ, xem trang LoC".to_string()
            } else {
                quyen
            };
            let ma = trang
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_string();
            Some(json!({
                "id": format!("loc:{}", if ma.is_empty() { sha256_chuoi(&nho)[..12].to_string() } else { ma }),
                "nguon": "loc", "loai": "anh", "tieu_de": tieu_de,
                "mo_ta": lam_sach(&s(&x["description"]), 300),
                "ngay": lam_sach(&s(&x["date"]), 60),
                "tac_gia": lam_sach(&s(&x["contributor"]), 150),
                "giay_phep": gp, "giay_phep_url": trang,
                "muc_dung": muc_dung(&gp),
                "ghi_cong": format!("Library of Congress, “{tieu_de}”"),
                "anh_nho": nho, "anh_lon": lon, "trang_goc": trang,
            }))
        })
        .collect()
}

// ------------------------------------------------------------------ tìm

pub struct YeuCauTim {
    pub tu_khoa: String,
    pub nguon: Vec<String>,
    pub ngon_ngu: String,
    pub so: usize,
}

fn kiem_yeu_cau(yc: &YeuCauTim) -> KetQua<()> {
    let n = yc.tu_khoa.trim().chars().count();
    if !(2..=200).contains(&n) {
        return Err(Loi::CauHinh("từ khóa phải dài 2 đến 200 ký tự".into()));
    }
    if yc.nguon.is_empty() {
        return Err(Loi::CauHinh("chọn ít nhất một nguồn".into()));
    }
    if let Some(x) = yc.nguon.iter().find(|x| nguon(x).is_none()) {
        return Err(Loi::CauHinh(format!(
            "nguồn '{x}' không có; chọn trong: {}",
            NGUON.map(|n| n.0).join(", ")
        )));
    }
    if !NGON_NGU.contains(&yc.ngon_ngu.as_str()) {
        return Err(Loi::CauHinh(format!(
            "ngôn ngữ Wikipedia phải là một trong: {}",
            NGON_NGU.join(", ")
        )));
    }
    if !(1..=SO_KET_QUA_TOI_DA).contains(&yc.so) {
        return Err(Loi::CauHinh(format!(
            "số kết quả mỗi nguồn từ 1 đến {SO_KET_QUA_TOI_DA}"
        )));
    }
    Ok(())
}

fn tim_mot(ma: &str, yc: &YeuCauTim, mc: &dyn MayChu) -> Result<Vec<Value>, String> {
    let q = yc.tu_khoa.trim();
    Ok(match ma {
        "wikipedia" => {
            let ten = doc_tim_wiki(&lay_json(mc, &url_tim_wiki(&yc.ngon_ngu, q, yc.so))?);
            let mut kq = vec![];
            for t in ten.iter().take(yc.so) {
                // Một bài lỗi (404, mạng chập chờn) thì bỏ qua bài đó, không hỏng cả nguồn.
                if let Some(m) = lay_json(mc, &url_tom_tat(&yc.ngon_ngu, t))
                    .ok()
                    .and_then(|v| doc_tom_tat(&v, &yc.ngon_ngu))
                {
                    kq.push(m);
                }
            }
            kq
        }
        "commons" => doc_commons(&lay_json(mc, &url_commons(q, yc.so))?),
        "met" => {
            // Lấy dư một ít mã vì có hiện vật không có ảnh xem được; mỗi hiện vật là một lần gọi.
            let ids = doc_met_tim(&lay_json(mc, &url_met_tim(q, yc.so * 2))?);
            let mut kq = vec![];
            for id in ids.into_iter().take(yc.so * 2) {
                if kq.len() >= yc.so {
                    break;
                }
                // Hiện vật lỗi (404 khi Met gỡ mã) thì bỏ qua, không hỏng cả nguồn.
                if let Some(m) = lay_json(mc, &url_met_vat(id))
                    .ok()
                    .and_then(|v| doc_met_vat(&v))
                {
                    kq.push(m);
                }
            }
            kq
        }
        "aic" => doc_aic(&lay_json(mc, &url_aic(q, yc.so))?),
        "loc" => doc_loc(&lay_json(mc, &url_loc(q, yc.so))?),
        _ => vec![],
    })
}

/// Tìm trong các nguồn đã chọn. Nguồn nào cổng chưa mở thì ghi vào `bi_chan` kèm lệnh mở, không gọi mạng.
pub fn tim(cfg: &CauHinh, yc: &YeuCauTim, mc: &dyn MayChu) -> KetQua<Value> {
    kiem_yeu_cau(yc)?;
    let mut ket_qua = vec![];
    let mut bi_chan = vec![];
    let mut loi = vec![];
    for ma in &yc.nguon {
        let (ma, ten, ncc) = *nguon(ma).expect("đã kiểm");
        let cong = cong_ket_noi_ngoai(&cfg.cong, ncc, false);
        if !cong.dat {
            bi_chan.push(json!({"nguon": ma, "ten": ten, "cong": ncc, "ly_do": cong.ly_do, "lenh": lenh_mo_cong_theo(&cfg.cong, ncc)}));
            continue;
        }
        match tim_mot(ma, yc, mc) {
            Ok(mut ds) => {
                for m in &mut ds {
                    m["ten_nguon"] = json!(ten);
                }
                ket_qua.extend(ds)
            }
            Err(e) => loi.push(json!({"nguon": ma, "ten": ten, "loi": e})),
        }
    }
    Ok(
        json!({"tu_khoa": yc.tu_khoa.trim(), "luc": bay_gio_utc(), "ket_qua": ket_qua, "bi_chan": bi_chan, "loi": loi}),
    )
}

// ------------------------------------------------------------------ lưu

static KHOA_MUC_LUC: Mutex<()> = Mutex::new(());

fn doc_muc_luc(cfg: &CauHinh) -> Value {
    let p = cfg.goc.join(REL_MUC_LUC);
    p.is_file()
        .then(|| doc_json(&p).ok())
        .flatten()
        .filter(|v| v["muc"].is_array())
        .unwrap_or_else(|| json!({"phien_ban": 1, "muc": []}))
}

fn chuoi(v: &Value, khoa: &str, toi_da: usize) -> String {
    lam_sach(v[khoa].as_str().unwrap_or(""), toi_da)
}

/// Kiểm và làm sạch một mục do giao diện gửi lại (không tin dữ liệu từ trình duyệt).
fn chuan_hoa_muc(m: &Value) -> KetQua<Value> {
    let ma_nguon = m["nguon"].as_str().unwrap_or("");
    if nguon(ma_nguon).is_none() {
        return Err(Loi::CauHinh(format!("nguồn '{ma_nguon}' không có")));
    }
    let id = m["id"].as_str().unwrap_or("");
    if !id.starts_with(&format!("{ma_nguon}:"))
        || id.len() > 120
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ":-_.".contains(c))
    {
        return Err(Loi::CauHinh("mã tư liệu không hợp lệ".into()));
    }
    let loai = if ma_nguon == "wikipedia" {
        "bai_viet"
    } else {
        "anh"
    };
    let tieu_de = chuoi(m, "tieu_de", 200);
    if tieu_de.is_empty() {
        return Err(Loi::CauHinh("tư liệu thiếu tiêu đề".into()));
    }
    let url = |k: &str| -> KetQua<String> {
        let u = m[k].as_str().unwrap_or("").trim();
        if u.is_empty() || url_hop_le(u) {
            Ok(u.to_string())
        } else {
            Err(Loi::CauHinh(format!("{k} không thuộc các kho được phép")))
        }
    };
    let trang_goc = url("trang_goc")?;
    let anh_lon = url("anh_lon")?;
    let anh_nho = url("anh_nho")?;
    if loai == "anh" && anh_lon.is_empty() && anh_nho.is_empty() {
        return Err(Loi::CauHinh("tư liệu ảnh thiếu địa chỉ ảnh".into()));
    }
    let gp = chuoi(m, "giay_phep", 200);
    // Mức dùng tính lại từ giấy phép, trừ Met/AIC (chỉ có cờ phạm vi công cộng, đã ghi vào tên giấy phép).
    let md = match ma_nguon {
        "met" | "aic" if gp.starts_with("CC0") => "dung_duoc",
        "met" | "aic" => "chi_tham_khao",
        "wikipedia" => "ghi_cong",
        _ => muc_dung(&gp),
    };
    Ok(json!({
        "id": id, "nguon": ma_nguon, "loai": loai, "tieu_de": tieu_de,
        "mo_ta": chuoi(m, "mo_ta", 300), "tom_tat": chuoi(m, "tom_tat", 2000),
        "ngay": chuoi(m, "ngay", 60), "tac_gia": chuoi(m, "tac_gia", 150),
        "giay_phep": gp, "giay_phep_url": m["giay_phep_url"].as_str().filter(|u| u.starts_with("http")).map(|u| lam_sach(u, 300)).unwrap_or_default(),
        "muc_dung": md, "ghi_cong": chuoi(m, "ghi_cong", 300),
        "anh_nho": anh_nho, "anh_lon": anh_lon, "trang_goc": trang_goc,
    }))
}

fn duoi_anh(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else {
        None
    }
}

const TEN_MUC_DUNG: [(&str, &str); 3] = [
    ("dung_duoc", "Dùng được (phạm vi công cộng, CC0)"),
    ("ghi_cong", "Dùng được nếu ghi công tác giả và giấy phép"),
    ("chi_tham_khao", "Chỉ tham khảo, không đưa vào video"),
];

pub fn ten_muc_dung(md: &str) -> &'static str {
    TEN_MUC_DUNG
        .iter()
        .find(|x| x.0 == md)
        .map(|x| x.1)
        .unwrap_or("Chỉ tham khảo, không đưa vào video")
}

fn yaml(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// Nội dung note Obsidian cho một tư liệu.
pub fn noi_dung_note(m: &Value) -> String {
    let mut d = vec![
        "---".to_string(),
        "nhan: THAM_KHAO".into(),
        format!("nguon: {}", yaml(m["nguon"].as_str().unwrap_or(""))),
        format!("trang_goc: {}", yaml(m["trang_goc"].as_str().unwrap_or(""))),
        format!("giay_phep: {}", yaml(m["giay_phep"].as_str().unwrap_or(""))),
        format!("muc_dung: {}", yaml(m["muc_dung"].as_str().unwrap_or(""))),
        format!("luu_luc: {}", yaml(m["luu_luc"].as_str().unwrap_or(""))),
    ];
    let du_an: Vec<&str> = m["du_an"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut the = vec![
        "tu_lieu".to_string(),
        format!("nguon/{}", m["nguon"].as_str().unwrap_or("")),
    ];
    the.extend(du_an.iter().map(|d| format!("du_an/{d}")));
    d.push(format!("tags: [{}]", the.join(", ")));
    d.push("---".into());
    d.push(String::new());
    d.push(format!("# {}", m["tieu_de"].as_str().unwrap_or("")));
    d.push(String::new());
    d.push(format!(
        "> [!info] Tư liệu tham khảo, KHÔNG phải nội dung truyện. {}.",
        ten_muc_dung(m["muc_dung"].as_str().unwrap_or(""))
    ));
    d.push(String::new());
    if let Some(t) = m["tep"].as_str().filter(|t| !t.is_empty()) {
        d.push(format!("![[{t}]]"));
        d.push(String::new());
    }
    for (k, nhan) in [
        ("mo_ta", "Mô tả"),
        ("ngay", "Niên đại"),
        ("tac_gia", "Tác giả"),
    ] {
        if let Some(x) = m[k].as_str().filter(|x| !x.is_empty()) {
            d.push(format!("- **{nhan}:** {x}"));
        }
    }
    d.push(format!(
        "- **Giấy phép:** {}",
        m["giay_phep"].as_str().unwrap_or("")
    ));
    d.push(format!(
        "- **Ghi công:** {}",
        m["ghi_cong"].as_str().unwrap_or("")
    ));
    d.push(format!(
        "- **Nguồn:** {}",
        m["trang_goc"].as_str().unwrap_or("")
    ));
    if !du_an.is_empty() {
        d.push(format!(
            "- **Dự án:** {}",
            du_an
                .iter()
                .map(|x| format!("[[{x}]]"))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if let Some(t) = m["tom_tat"].as_str().filter(|x| !x.is_empty()) {
        d.push(String::new());
        d.push("## Tóm tắt".into());
        d.push(String::new());
        d.push(t.to_string());
    }
    if let Some(g) = m["ghi_chu"].as_str().filter(|x| !x.is_empty()) {
        d.push(String::new());
        d.push("## Ghi chú của anh".into());
        d.push(String::new());
        d.push(g.to_string());
    }
    d.push(String::new());
    d.join("\n")
}

/// Lưu một tư liệu vào thư viện dùng chung: tải ảnh (nếu là ảnh), ghi mục lục và note Obsidian.
/// Đã có thì không tải lại, chỉ gắn thêm dự án.
pub fn luu(
    cfg: &CauHinh,
    muc: &Value,
    du_an: Option<&str>,
    ghi_chu: Option<&str>,
    mc: &dyn MayChu,
) -> KetQua<Value> {
    let mut m = chuan_hoa_muc(muc)?;
    if let Some(d) = du_an {
        crate::du_an::tim_du_an(cfg, d)?;
    }
    let _khoa = KHOA_MUC_LUC.lock().unwrap_or_else(|e| e.into_inner());
    let mut ml = doc_muc_luc(cfg);
    let ds = ml["muc"].as_array_mut().expect("đã kiểm là mảng");
    if let Some(cu) = ds.iter_mut().find(|x| x["id"] == m["id"]) {
        let mut doi = false;
        if let Some(d) = du_an
            && let Some(a) = cu["du_an"].as_array_mut()
            && !a.iter().any(|x| x == d)
        {
            a.push(json!(d));
            doi = true;
        }
        let kq = cu.clone();
        if doi {
            ghi_json_nguyen_tu(&cfg.goc.join(REL_MUC_LUC), &ml)?;
        }
        return Ok(json!({"da_co": true, "muc": kq}));
    }
    let (_, _, ncc) = *nguon(m["nguon"].as_str().unwrap_or("")).expect("đã kiểm");
    let cong = cong_ket_noi_ngoai(&cfg.cong, ncc, false);
    if !cong.dat {
        return Err(Loi::CauHinh(format!(
            "cổng '{ncc}' chưa mở ({}). Chủ dự án mở bằng lệnh: {}",
            cong.ly_do.join("; "),
            lenh_mo_cong_theo(&cfg.cong, ncc)
        )));
    }
    let goc_ten = tao_slug(m["tieu_de"].as_str().unwrap_or(""));
    let goc_ten: String = goc_ten.chars().take(60).collect();
    let ten = format!(
        "{}-{}",
        if goc_ten.is_empty() {
            "tu_lieu"
        } else {
            &goc_ten
        },
        &sha256_chuoi(m["id"].as_str().unwrap_or(""))[..8]
    );
    let mut tep = String::new();
    if m["loai"] == "anh" {
        let url = [m["anh_lon"].as_str(), m["anh_nho"].as_str()]
            .into_iter()
            .flatten()
            .find(|u| !u.is_empty())
            .unwrap_or("")
            .to_string();
        let p = mc
            .lay(&url, ANH_TOI_DA_BYTE)
            .map_err(|e| Loi::CauHinh(format!("tải ảnh lỗi: {e}")))?;
        if p.ma != 200 {
            return Err(Loi::CauHinh(format!("tải ảnh lỗi: HTTP {}", p.ma)));
        }
        let duoi = duoi_anh(&p.than).ok_or_else(|| {
            Loi::CauHinh("tệp tải về không phải ảnh JPG, PNG, WebP hay GIF".into())
        })?;
        tep = format!("{THU_MUC_ANH}/{ten}.{duoi}");
        ghi_byte_nguyen_tu(&cfg.goc.join(&tep), &p.than)?;
    }
    let nhom = if m["loai"] == "anh" {
        "Ảnh"
    } else {
        "Bài viết"
    };
    let note = format!("{THU_MUC_NOTE}/{nhom}/{ten}.md");
    m["tep"] = json!(tep);
    m["note"] = json!(note);
    m["du_an"] = json!(du_an.into_iter().collect::<Vec<_>>());
    m["ghi_chu"] = json!(ghi_chu.map(|g| lam_sach(g, 1000)).unwrap_or_default());
    m["luu_luc"] = json!(bay_gio_utc());
    let p_note = cfg.goc.join(&note);
    // Không ghi đè note đã có (có thể anh đã sửa tay).
    if !p_note.exists() {
        ghi_van_ban_nguyen_tu(&p_note, &noi_dung_note(&m))?;
    }
    ds.push(m.clone());
    ghi_json_nguyen_tu(&cfg.goc.join(REL_MUC_LUC), &ml)?;
    Ok(json!({"da_co": false, "muc": m}))
}

// ------------------------------------------------------------------ xem

/// Đường dẫn tệp ảnh đã lưu theo tên, chỉ nhận tên do app đặt (chống đi ra ngoài thư mục).
pub fn tep_anh(cfg: &CauHinh, ten: &str) -> Option<PathBuf> {
    let (goc, duoi) = ten.rsplit_once('.')?;
    let hop_le = !goc.is_empty()
        && goc.len() <= 80
        && goc
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
        && ["jpg", "png", "webp", "gif"].contains(&duoi);
    hop_le
        .then(|| cfg.goc.join(THU_MUC_ANH).join(ten))
        .filter(|p| p.is_file())
}

/// Các tư liệu đã lưu (cũ trước).
pub fn da_luu(cfg: &CauHinh) -> Vec<Value> {
    doc_muc_luc(cfg)["muc"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Số tư liệu đã lưu theo loại (cho văn phòng agent).
pub fn thong_ke(cfg: &CauHinh) -> (usize, usize) {
    let ml = doc_muc_luc(cfg);
    let ds = ml["muc"].as_array().cloned().unwrap_or_default();
    let anh = ds.iter().filter(|m| m["loai"] == "anh").count();
    (anh, ds.len() - anh)
}

/// Trạng thái cho trang Tư liệu: nguồn và cổng, mục đã lưu (mới nhất trước).
pub fn tong_quan(cfg: &CauHinh) -> Value {
    let nguon: Vec<Value> = NGUON
        .iter()
        .map(|(ma, ten, ncc)| {
            let c = cong_ket_noi_ngoai(&cfg.cong, ncc, false);
            json!({"ma": ma, "ten": ten, "cong": ncc, "mo": c.dat, "ly_do": c.ly_do, "lenh": lenh_mo_cong_theo(&cfg.cong, ncc)})
        })
        .collect();
    let mut da_luu = doc_muc_luc(cfg)["muc"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    da_luu.reverse();
    let du_an: Vec<Value> = crate::du_an::ds_du_an(cfg)
        .into_iter()
        .flatten()
        .map(|d| json!({"ma": d.project_id, "tieu_de": d.tieu_de()}))
        .collect();
    json!({"nguon": nguon, "ngon_ngu": NGON_NGU, "da_luu": da_luu, "du_an": du_an,
        "obsidian": crate::kho_tri_thuc::lan_xuat_gan_nhat(cfg), "trang_chu_obsidian": crate::kho_tri_thuc::TRANG_CHU,
        "muc_dung": TEN_MUC_DUNG.iter().map(|(m, t)| json!({"ma": m, "ten": t})).collect::<Vec<_>>(),
        "so_toi_da": SO_KET_QUA_TOI_DA})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chi_goi_dung_kho() {
        assert!(url_hop_le("https://vi.wikipedia.org/w/api.php?x=1"));
        assert!(url_hop_le("https://upload.wikimedia.org/a.jpg"));
        assert!(url_hop_le(
            "https://www.artic.edu/iiif/2/x/full/843,/0/default.jpg"
        ));
        assert!(!url_hop_le("http://vi.wikipedia.org/"));
        assert!(!url_hop_le("https://evil.wikipedia.org.attacker.com/"));
        assert!(!url_hop_le("https://xx.wikipedia.org/"));
        assert!(!url_hop_le("https://www.loc.gov:8443/"));
        assert!(!url_hop_le("https://user@www.loc.gov/"));
        assert!(!url_hop_le("https://127.0.0.1/"));
    }

    #[test]
    fn xep_muc_dung() {
        assert_eq!(muc_dung("Public domain"), "dung_duoc");
        assert_eq!(muc_dung("PD-old-70"), "dung_duoc");
        assert_eq!(muc_dung("CC0"), "dung_duoc");
        assert_eq!(muc_dung("CC BY-SA 4.0"), "ghi_cong");
        assert_eq!(
            muc_dung("No known restrictions on publication."),
            "ghi_cong"
        );
        assert_eq!(muc_dung("Fair use"), "chi_tham_khao");
        assert_eq!(muc_dung("CC BY-NC-SA 4.0"), "chi_tham_khao");
        assert_eq!(muc_dung("CC BY-ND 2.0"), "chi_tham_khao");
        assert_eq!(muc_dung("Not public domain"), "chi_tham_khao");
        assert_eq!(muc_dung("cc-by-4.0"), "ghi_cong");
        assert_eq!(muc_dung("Attribution"), "ghi_cong");
        assert_eq!(
            lenh_mo_cong_theo(
                &json!({"MVP_EXTERNAL_API_BUDGET_USD": 12.5, "tran_chi_phi_moi_cong_viec_usd": 2}),
                "wikipedia"
            ),
            "NovelStudio.exe cong mo-api --nha-cung-cap wikipedia --ngan-sach-usd 12.5 --tran-moi-viec-usd 2"
        );
        assert!(
            lenh_mo_cong_theo(&json!({}), "x").ends_with("--ngan-sach-usd 5 --tran-moi-viec-usd 1")
        );
        assert_eq!(muc_dung(""), "chi_tham_khao");
    }

    #[test]
    fn ma_hoa_va_lam_sach() {
        assert_eq!(ma_hoa("Huế 1900"), "Hu%E1%BA%BF%201900");
        assert_eq!(
            lam_sach("<a href=\"x\">Nguyễn &amp; Co</a>\n  ok", 100),
            "Nguyễn & Co ok"
        );
        assert_eq!(lam_sach("abcdef", 3), "abc…");
    }

    #[test]
    fn nhan_dang_anh() {
        assert_eq!(duoi_anh(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(duoi_anh(b"<html>"), None);
    }
}
