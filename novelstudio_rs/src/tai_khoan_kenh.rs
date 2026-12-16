//! Tài khoản kênh: nối kênh YouTube và Trang Facebook của chủ dự án bằng OAuth chính thức.
//!
//! Tra ngày 16/12/2026:
//! - Google OAuth cho ứng dụng máy tính (loopback): https://developers.google.com/identity/protocols/oauth2/native-app
//!   mở `https://accounts.google.com/o/oauth2/v2/auth` với redirect `http://127.0.0.1:<cổng>`, PKCE S256 và
//!   `state`; đổi mã ở `https://oauth2.googleapis.com/token` (grant_type=authorization_code), làm mới bằng
//!   grant_type=refresh_token. Ứng dụng loại "Desktop app" luôn nhận refresh token.
//! - Facebook Login thủ công: https://developers.facebook.com/docs/facebook-login/guides/advanced/manual-flow
//!   `https://www.facebook.com/<ver>/dialog/oauth?client_id&redirect_uri&state&scope`, đổi mã ở
//!   `graph.facebook.com/<ver>/oauth/access_token` (cần app secret, nên chỉ làm ở máy chủ cục bộ này), đổi
//!   sang token dài hạn bằng grant_type=fb_exchange_token, rồi `/me/accounts` lấy token của Trang. Đăng video
//!   lên Trang cần pages_show_list, pages_read_engagement, pages_manage_posts.
//!
//! An toàn:
//! - Thông tin ứng dụng (client id/secret) và token nằm trong thư mục máy cục bộ ngoài dự án
//!   (mặc định C:/NovelStudio_local/kenh), không bao giờ trả về trang web, không ghi log.
//! - Mỗi lần kết nối có `state` dùng một lần, hết hạn sau 10 phút; Google có thêm PKCE.
//! - Chỉ gọi đúng máy chủ chính thức (hoặc 127.0.0.1 khi test), không theo chuyển hướng.

use crate::cau_hinh::CauHinh;
use crate::loi::{KetQua, Loi};
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64URL;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const YOUTUBE: &str = "youtube";
pub const FACEBOOK: &str = "facebook";
pub const NEN_TANG: [&str; 2] = [YOUTUBE, FACEBOOK];

/// Phiên bản Graph API dùng trong tài liệu chính thức lúc tra (tháng 10–12/2026).
pub const PHIEN_BAN_GRAPH: &str = "v26.0";

const GOOGLE_AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN: &str = "https://oauth2.googleapis.com";
const YOUTUBE_API: &str = "https://www.googleapis.com";
const FACEBOOK_DIALOG: &str = "https://www.facebook.com";
const FACEBOOK_GRAPH: &str = "https://graph.facebook.com";
const FACEBOOK_VIDEO: &str = "https://graph-video.facebook.com";

/// Phạm vi Google: tải video lên + quản lý (đọc kênh, sau này đọc/trả lời bình luận).
const PHAM_VI_YOUTUBE: &str = "https://www.googleapis.com/auth/youtube.upload https://www.googleapis.com/auth/youtube.force-ssl";
/// Phạm vi Facebook: đăng lên Trang + đọc tương tác (bình luận ở GĐ5).
const PHAM_VI_FACEBOOK: &str =
    "pages_show_list,pages_read_engagement,pages_manage_posts,pages_manage_engagement";

const HAN_PHIEN: Duration = Duration::from_secs(600);

/// Biến môi trường chỉ dùng khi test: trỏ mọi máy chủ của nền tảng về một máy giả 127.0.0.1.
pub(crate) const BIEN_URL_TEST_GOOGLE: &str = "NOVELSTUDIO_GOOGLE_URL";
pub(crate) const BIEN_URL_TEST_FACEBOOK: &str = "NOVELSTUDIO_FACEBOOK_URL";

fn url_test(bien: &str) -> KetQua<Option<String>> {
    match std::env::var(bien) {
        Err(_) => Ok(None),
        Ok(u) => {
            let ok = u
                .strip_prefix("http://127.0.0.1:")
                .is_some_and(|c| !c.is_empty() && c.chars().all(|x| x.is_ascii_digit()));
            if ok {
                Ok(Some(u))
            } else {
                Err(Loi::CauHinh(format!(
                    "{bien} chỉ được là http://127.0.0.1:<cổng> (dùng để test)"
                )))
            }
        }
    }
}

/// Gốc URL thật hoặc máy giả khi test.
pub(crate) fn goc(chinh_thuc: &str) -> KetQua<String> {
    let bien = if chinh_thuc.contains("google") {
        BIEN_URL_TEST_GOOGLE
    } else {
        BIEN_URL_TEST_FACEBOOK
    };
    Ok(url_test(bien)?.unwrap_or_else(|| chinh_thuc.to_string()))
}

pub(crate) fn tac_tu(goc_url: &str, cho: Duration) -> ureq::Agent {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut b = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(cho));
    if goc_url.starts_with("http://127.0.0.1:") {
        b = b.proxy(None);
    }
    ureq::Agent::from(b.build())
}

/// Đọc thân phản hồi (tối đa 2 MB) thành (mã HTTP, JSON hoặc chuỗi lỗi).
pub(crate) fn doc_phan_hoi(mut tl: ureq::http::Response<ureq::Body>) -> (u16, Value) {
    let ma = tl.status().as_u16();
    let than = tl
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_string()
        .unwrap_or_default();
    (
        ma,
        serde_json::from_str(&than)
            .unwrap_or_else(|_| json!({"_than": than.chars().take(300).collect::<String>()})),
    )
}

/// Thông điệp lỗi gọn từ phản hồi Google/Facebook (không chứa token).
pub(crate) fn loi_tu(ma: u16, v: &Value) -> String {
    let chi_tiet = v["error"]["message"]
        .as_str()
        .or_else(|| v["error_description"].as_str())
        .or_else(|| v["error"].as_str())
        .unwrap_or("");
    format!(
        "HTTP {ma}{}{}",
        if chi_tiet.is_empty() { "" } else { ": " },
        chi_tiet
    )
}

// ------------------------------------------------------------------ Lưu trữ

fn thu_muc(cfg: &CauHinh) -> KetQua<PathBuf> {
    if cfg.tep_bi_mat_nam_trong_du_an() {
        return Err(Loi::CauHinh(
            "thư mục máy cục bộ nằm trong dự án: không lưu token kênh ở đó (đặt bi_mat.tep_ngoai_onedrive ra ngoài)".into(),
        ));
    }
    cfg.thu_muc_cuc_bo().map(|d| d.join("kenh")).ok_or_else(|| {
        Loi::CauHinh("không xác định được thư mục máy cục bộ để lưu tài khoản kênh".into())
    })
}

fn kiem_nen_tang(nt: &str) -> KetQua<()> {
    if NEN_TANG.contains(&nt) {
        Ok(())
    } else {
        Err(Loi::CauHinh(format!("nền tảng '{nt}' chưa hỗ trợ")))
    }
}

fn tep(cfg: &CauHinh, nt: &str) -> KetQua<PathBuf> {
    kiem_nen_tang(nt)?;
    Ok(thu_muc(cfg)?.join(format!("{nt}.json")))
}

fn doc(cfg: &CauHinh, nt: &str) -> KetQua<Value> {
    let p = tep(cfg, nt)?;
    if !p.is_file() {
        return Ok(json!({}));
    }
    Ok(doc_json(&p)?).map(|v| if v.is_object() { v } else { json!({}) })
}

fn ghi(cfg: &CauHinh, nt: &str, v: &Value) -> KetQua<()> {
    let p = tep(cfg, nt)?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    ghi_json_nguyen_tu(&p, v)
}

static KHOA_TEP: Mutex<()> = Mutex::new(());

fn sua(cfg: &CauHinh, nt: &str, f: impl FnOnce(&mut Value) -> KetQua<()>) -> KetQua<Value> {
    let _k = KHOA_TEP.lock().unwrap_or_else(|e| e.into_inner());
    let mut v = doc(cfg, nt)?;
    f(&mut v)?;
    ghi(cfg, nt, &v)?;
    Ok(v)
}

fn chuoi_hop_le(s: &str, ten: &str, toi_da: usize) -> KetQua<String> {
    let s = s.trim();
    if s.is_empty() || s.len() > toi_da || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Loi::CauHinh(format!(
            "{ten} không hợp lệ (dán đúng chuỗi, không có khoảng trắng)"
        )));
    }
    Ok(s.to_string())
}

/// Ghi thông tin ứng dụng OAuth của chủ dự án (Google: client ID/secret loại Desktop app; Meta: App ID/secret).
/// Đổi ứng dụng thì token cũ bị bỏ (token thuộc ứng dụng cũ).
pub fn ghi_ung_dung(
    cfg: &CauHinh,
    nt: &str,
    client_id: &str,
    client_secret: &str,
) -> KetQua<Value> {
    let id = chuoi_hop_le(client_id, "Client ID / App ID", 300)?;
    let bm = chuoi_hop_le(client_secret, "Client secret / App secret", 300)?;
    if nt == FACEBOOK && !id.chars().all(|c| c.is_ascii_digit()) {
        return Err(Loi::CauHinh("App ID của Meta chỉ gồm chữ số".into()));
    }
    if nt == YOUTUBE && !id.ends_with(".apps.googleusercontent.com") {
        return Err(Loi::CauHinh(
            "Client ID của Google phải kết thúc bằng .apps.googleusercontent.com".into(),
        ));
    }
    sua(cfg, nt, |v| {
        let doi = v["ung_dung"]["client_id"] != id.as_str();
        v["ung_dung"] = json!({"client_id": id, "client_secret": bm, "luc": bay_gio_utc()});
        if doi && let Some(m) = v.as_object_mut() {
            m.remove("token");
            m.remove("kenh");
            m.remove("trang");
        }
        Ok(())
    })?;
    Ok(trang_thai_mot(cfg, nt))
}

fn che_id(id: &str) -> String {
    let n = id.chars().count();
    if n <= 10 {
        return "•".repeat(n);
    }
    let dau: String = id.chars().take(6).collect();
    let cuoi: String = id.chars().skip(n - 4).collect();
    format!("{dau}…{cuoi}")
}

/// Trạng thái một nền tảng cho trang web: KHÔNG có secret hay token.
pub fn trang_thai_mot(cfg: &CauHinh, nt: &str) -> Value {
    let v = match doc(cfg, nt) {
        Ok(v) => v,
        Err(e) => return json!({"nen_tang": nt, "loi": e.to_string()}),
    };
    let co_ud = v["ung_dung"]["client_id"].is_string();
    let da_noi = match nt {
        YOUTUBE => v["token"]["refresh_token"].is_string(),
        _ => v["trang"]
            .as_array()
            .is_some_and(|a| a.iter().any(|t| t["id"] == v["trang_chon"])),
    };
    let mut kq = json!({"nen_tang": nt, "co_ung_dung": co_ud,
        "client_id": v["ung_dung"]["client_id"].as_str().map(che_id),
        "da_ket_noi": da_noi, "ket_noi_luc": v["ket_noi_luc"]});
    if nt == YOUTUBE {
        kq["kenh"] = json!({"id": v["kenh"]["id"], "ten": v["kenh"]["ten"]});
    } else {
        kq["trang"] = json!(
            v["trang"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|t| json!({"id": t["id"], "ten": t["ten"]}))
                .collect::<Vec<_>>()
        );
        kq["trang_chon"] = v["trang_chon"].clone();
    }
    kq
}

pub fn trang_thai(cfg: &CauHinh) -> Value {
    json!({
        "nen_tang": NEN_TANG.iter().map(|nt| trang_thai_mot(cfg, nt)).collect::<Vec<_>>(),
        "thu_muc": thu_muc(cfg).ok().map(|p| p.display().to_string()),
        "phien_ban_graph": PHIEN_BAN_GRAPH,
    })
}

pub fn da_ket_noi(cfg: &CauHinh, nt: &str) -> bool {
    trang_thai_mot(cfg, nt)["da_ket_noi"] == true
}

/// Gỡ kết nối: xóa token (giữ thông tin ứng dụng để nối lại).
pub fn ngat_ket_noi(cfg: &CauHinh, nt: &str) -> KetQua<Value> {
    sua(cfg, nt, |v| {
        if let Some(m) = v.as_object_mut() {
            for k in ["token", "kenh", "trang", "trang_chon", "ket_noi_luc"] {
                m.remove(k);
            }
        }
        Ok(())
    })?;
    Ok(trang_thai_mot(cfg, nt))
}

/// Facebook: chọn Trang sẽ đăng (trong số Trang đã cấp quyền).
pub fn chon_trang(cfg: &CauHinh, trang_id: &str) -> KetQua<Value> {
    sua(cfg, FACEBOOK, |v| {
        if !v["trang"]
            .as_array()
            .is_some_and(|a| a.iter().any(|t| t["id"] == trang_id))
        {
            return Err(Loi::CauHinh(
                "không có Trang này trong danh sách đã cấp quyền".into(),
            ));
        }
        v["trang_chon"] = json!(trang_id);
        Ok(())
    })?;
    Ok(trang_thai_mot(cfg, FACEBOOK))
}

// ------------------------------------------------------------------ OAuth

struct Phien {
    nen_tang: String,
    verifier: String,
    redirect: String,
    luc: Instant,
}

static PHIEN: Mutex<Option<HashMap<String, Phien>>> = Mutex::new(None);

fn ngau_nhien() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// Địa chỉ trình duyệt quay về sau khi đăng nhập. Google chấp nhận 127.0.0.1 với mọi cổng; Meta (chế độ
/// phát triển) cho phép http://localhost, cần thêm đúng địa chỉ này vào "Valid OAuth Redirect URIs".
pub fn dia_chi_ve(nt: &str, cong: u16) -> String {
    match nt {
        YOUTUBE => format!("http://127.0.0.1:{cong}/oauth/{nt}"),
        _ => format!("http://localhost:{cong}/oauth/{nt}"),
    }
}

fn ma_hoa(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

pub(crate) fn truy_van(ds: &[(&str, &str)]) -> String {
    ds.iter()
        .map(|(k, v)| format!("{k}={}", ma_hoa(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Bắt đầu kết nối: trả URL đăng nhập chính thức để mở trong trình duyệt.
pub fn bat_dau(cfg: &CauHinh, nt: &str, cong: u16) -> KetQua<String> {
    kiem_nen_tang(nt)?;
    let v = doc(cfg, nt)?;
    let Some(id) = v["ung_dung"]["client_id"].as_str() else {
        return Err(Loi::CauHinh(
            "chưa dán thông tin ứng dụng (Client ID và secret) của nền tảng này".into(),
        ));
    };
    let state = ngau_nhien();
    let verifier = ngau_nhien();
    let redirect = dia_chi_ve(nt, cong);
    let url = if nt == YOUTUBE {
        let thach = B64URL.encode(Sha256::digest(verifier.as_bytes()));
        let auth = url_test(BIEN_URL_TEST_GOOGLE)?
            .map(|u| format!("{u}/o/oauth2/v2/auth"))
            .unwrap_or_else(|| GOOGLE_AUTH.into());
        format!(
            "{auth}?{}",
            truy_van(&[
                ("client_id", id),
                ("redirect_uri", &redirect),
                ("response_type", "code"),
                ("scope", PHAM_VI_YOUTUBE),
                ("code_challenge", &thach),
                ("code_challenge_method", "S256"),
                ("state", &state),
                ("access_type", "offline"),
                ("prompt", "consent"),
            ])
        )
    } else {
        let goc_d = url_test(BIEN_URL_TEST_FACEBOOK)?.unwrap_or_else(|| FACEBOOK_DIALOG.into());
        format!(
            "{goc_d}/{PHIEN_BAN_GRAPH}/dialog/oauth?{}",
            truy_van(&[
                ("client_id", id),
                ("redirect_uri", &redirect),
                ("state", &state),
                ("response_type", "code"),
                ("scope", PHAM_VI_FACEBOOK),
            ])
        )
    };
    let mut p = PHIEN.lock().unwrap_or_else(|e| e.into_inner());
    let p = p.get_or_insert_with(HashMap::new);
    p.retain(|_, x| x.luc.elapsed() < HAN_PHIEN);
    if p.len() > 20 {
        return Err(Loi::CauHinh(
            "quá nhiều lần kết nối dở dang, thử lại sau 10 phút".into(),
        ));
    }
    p.insert(
        state,
        Phien {
            nen_tang: nt.into(),
            verifier,
            redirect,
            luc: Instant::now(),
        },
    );
    Ok(url)
}

fn post_form(url: &str, ds: &[(&str, &str)]) -> KetQua<(u16, Value)> {
    let tl = tac_tu(url, Duration::from_secs(30))
        .post(url)
        .header("content-type", "application/x-www-form-urlencoded")
        .send(truy_van(ds))
        .map_err(|e| Loi::CauHinh(format!("không kết nối được máy chủ đăng nhập: {e}")))?;
    Ok(doc_phan_hoi(tl))
}

pub(crate) fn get_json(url: &str, bearer: Option<&str>) -> KetQua<(u16, Value)> {
    let mut rq = tac_tu(url, Duration::from_secs(30)).get(url);
    if let Some(t) = bearer {
        rq = rq.header("authorization", &format!("Bearer {t}"));
    }
    let tl = rq
        .call()
        .map_err(|e| Loi::CauHinh(format!("không kết nối được: {e}")))?;
    Ok(doc_phan_hoi(tl))
}

fn het_han_sau(giay: Option<i64>) -> Value {
    giay.map(|g| json!(chrono::Utc::now().timestamp() + g))
        .unwrap_or(Value::Null)
}

/// Trình duyệt quay về với `code` và `state`: kiểm phiên, đổi mã lấy token, đọc tên kênh/Trang rồi lưu.
pub fn hoan_tat(cfg: &CauHinh, nt: &str, code: &str, state: &str) -> KetQua<Value> {
    let phien = {
        let mut p = PHIEN.lock().unwrap_or_else(|e| e.into_inner());
        p.get_or_insert_with(HashMap::new).remove(state)
    };
    let Some(phien) = phien.filter(|x| x.nen_tang == nt && x.luc.elapsed() < HAN_PHIEN) else {
        return Err(Loi::CauHinh(
            "phiên kết nối không hợp lệ hoặc đã quá 10 phút: bấm Kết nối lại trong app".into(),
        ));
    };
    if code.is_empty() || code.len() > 2048 {
        return Err(Loi::CauHinh("thiếu mã đăng nhập".into()));
    }
    let v = doc(cfg, nt)?;
    let id = v["ung_dung"]["client_id"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let bm = v["ung_dung"]["client_secret"]
        .as_str()
        .unwrap_or("")
        .to_string();
    if nt == YOUTUBE {
        let (ma, t) = post_form(
            &format!("{}/token", goc(GOOGLE_TOKEN)?),
            &[
                ("client_id", &id),
                ("client_secret", &bm),
                ("code", code),
                ("code_verifier", &phien.verifier),
                ("grant_type", "authorization_code"),
                ("redirect_uri", &phien.redirect),
            ],
        )?;
        let (Some(at), Some(rt)) = (t["access_token"].as_str(), t["refresh_token"].as_str()) else {
            return Err(Loi::CauHinh(format!(
                "Google không cấp token: {}",
                loi_tu(ma, &t)
            )));
        };
        let (ma2, k) = get_json(
            &format!(
                "{}/youtube/v3/channels?part=snippet&mine=true",
                goc(YOUTUBE_API)?
            ),
            Some(at),
        )?;
        let kenh = &k["items"][0];
        if ma2 != 200 || !kenh["id"].is_string() {
            return Err(Loi::CauHinh(format!(
                "tài khoản Google này chưa có kênh YouTube hoặc không đọc được kênh: {}",
                loi_tu(ma2, &k)
            )));
        }
        let token = json!({"access_token": at, "refresh_token": rt, "het_han": het_han_sau(t["expires_in"].as_i64())});
        let kenh = json!({"id": kenh["id"], "ten": kenh["snippet"]["title"]});
        sua(cfg, nt, |v| {
            v["token"] = token;
            v["kenh"] = kenh;
            v["ket_noi_luc"] = json!(bay_gio_utc());
            Ok(())
        })?;
    } else {
        let g = goc(FACEBOOK_GRAPH)?;
        let (ma, t) = get_json(
            &format!(
                "{g}/{PHIEN_BAN_GRAPH}/oauth/access_token?{}",
                truy_van(&[
                    ("client_id", &id),
                    ("redirect_uri", &phien.redirect),
                    ("client_secret", &bm),
                    ("code", code),
                ])
            ),
            None,
        )?;
        let Some(ngan) = t["access_token"].as_str() else {
            return Err(Loi::CauHinh(format!(
                "Meta không cấp token: {}",
                loi_tu(ma, &t)
            )));
        };
        // Token dài hạn: token Trang lấy từ token này không hết hạn theo giờ.
        let (ma, d) = get_json(
            &format!(
                "{g}/{PHIEN_BAN_GRAPH}/oauth/access_token?{}",
                truy_van(&[
                    ("grant_type", "fb_exchange_token"),
                    ("client_id", &id),
                    ("client_secret", &bm),
                    ("fb_exchange_token", ngan),
                ])
            ),
            None,
        )?;
        let Some(dai) = d["access_token"].as_str() else {
            return Err(Loi::CauHinh(format!(
                "Meta không đổi được token dài hạn: {}",
                loi_tu(ma, &d)
            )));
        };
        let (ma, a) = get_json(
            &format!("{g}/{PHIEN_BAN_GRAPH}/me/accounts?fields=id,name,access_token"),
            Some(dai),
        )?;
        let trang: Vec<Value> = a["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| x["id"].is_string() && x["access_token"].is_string())
            .map(|x| json!({"id": x["id"], "ten": x["name"], "token": x["access_token"]}))
            .collect();
        if trang.is_empty() {
            return Err(Loi::CauHinh(format!(
                "không thấy Trang Facebook nào được cấp quyền (khi đăng nhập hãy tick chọn Trang của anh): {}",
                if ma == 200 {
                    "danh sách trống".into()
                } else {
                    loi_tu(ma, &a)
                }
            )));
        }
        sua(cfg, nt, |v| {
            let cu = v["trang_chon"].clone();
            v["trang_chon"] = if trang.iter().any(|t| t["id"] == cu) {
                cu
            } else {
                trang[0]["id"].clone()
            };
            v["trang"] = json!(trang);
            v["token"] = json!({"nguoi_dung_dai_han": dai, "het_han": het_han_sau(d["expires_in"].as_i64())});
            v["ket_noi_luc"] = json!(bay_gio_utc());
            Ok(())
        })?;
    }
    Ok(trang_thai_mot(cfg, nt))
}

/// Access token YouTube còn hạn (tự làm mới bằng refresh token khi sắp hết).
pub fn token_youtube(cfg: &CauHinh) -> KetQua<String> {
    let v = doc(cfg, YOUTUBE)?;
    let Some(rt) = v["token"]["refresh_token"].as_str() else {
        return Err(Loi::CauHinh("chưa kết nối kênh YouTube".into()));
    };
    let con_han = v["token"]["het_han"]
        .as_i64()
        .is_some_and(|h| h - 120 > chrono::Utc::now().timestamp());
    if con_han && let Some(at) = v["token"]["access_token"].as_str() {
        return Ok(at.to_string());
    }
    let (ma, t) = post_form(
        &format!("{}/token", goc(GOOGLE_TOKEN)?),
        &[
            (
                "client_id",
                v["ung_dung"]["client_id"].as_str().unwrap_or(""),
            ),
            (
                "client_secret",
                v["ung_dung"]["client_secret"].as_str().unwrap_or(""),
            ),
            ("refresh_token", rt),
            ("grant_type", "refresh_token"),
        ],
    )?;
    let Some(at) = t["access_token"].as_str().map(String::from) else {
        return Err(Loi::CauHinh(format!(
            "không làm mới được quyền YouTube (có thể anh đã gỡ quyền, hoặc ứng dụng còn ở chế độ Testing nên token hết hạn sau 7 ngày): {} - vào Tài khoản kênh, Kết nối lại",
            loi_tu(ma, &t)
        )));
    };
    let het = het_han_sau(t["expires_in"].as_i64());
    sua(cfg, YOUTUBE, |v| {
        v["token"]["access_token"] = json!(at);
        v["token"]["het_han"] = het;
        Ok(())
    })?;
    Ok(at)
}

/// (id Trang, token Trang) đang chọn.
pub fn trang_facebook(cfg: &CauHinh) -> KetQua<(String, String, String)> {
    let v = doc(cfg, FACEBOOK)?;
    let chon = v["trang_chon"].as_str().unwrap_or("");
    v["trang"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| t["id"] == chon)
        .and_then(|t| {
            Some((
                t["id"].as_str()?.to_string(),
                t["token"].as_str()?.to_string(),
                t["ten"].as_str().unwrap_or("").to_string(),
            ))
        })
        .ok_or_else(|| Loi::CauHinh("chưa kết nối Trang Facebook".into()))
}

pub(crate) fn goc_youtube() -> KetQua<String> {
    goc(YOUTUBE_API)
}

pub(crate) fn goc_facebook_video() -> KetQua<String> {
    goc(FACEBOOK_VIDEO)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ma_hoa_url_dung_chuan() {
        assert_eq!(ma_hoa("a b/c:d"), "a%20b%2Fc%3Ad");
        assert_eq!(truy_van(&[("x", "1"), ("y", "ạ")]), "x=1&y=%E1%BA%A1");
    }

    #[test]
    fn che_client_id() {
        assert_eq!(che_id("123"), "•••");
        assert_eq!(che_id("1234567890abcdef"), "123456…cdef");
    }

    #[test]
    fn dia_chi_ve_theo_nen_tang() {
        assert_eq!(
            dia_chi_ve(YOUTUBE, 17890),
            "http://127.0.0.1:17890/oauth/youtube"
        );
        assert_eq!(
            dia_chi_ve(FACEBOOK, 17891),
            "http://localhost:17891/oauth/facebook"
        );
    }

    #[test]
    fn loi_gon_khong_lo_token() {
        let v = json!({"error": {"message": "Invalid OAuth access token"}});
        assert_eq!(loi_tu(400, &v), "HTTP 400: Invalid OAuth access token");
        assert_eq!(loi_tu(500, &json!({})), "HTTP 500");
    }
}
