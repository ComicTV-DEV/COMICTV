//! Bộ chuyển đổi Kling image-to-video (REST `v1/videos/image2video`), giai đoạn 4b: clip cho cảnh cao trào;
//! giai đoạn 5 thêm khung cuối tùy chọn (`image_tail`) để phủ phong cách lên animatic Blender.
//!
//! Kling chạy bất đồng bộ: gửi việc nhận `task_id`, rồi hỏi lại tới khi `succeed`/`failed`, sau đó tải
//! file MP4 từ đường dẫn Kling trả về. Cả ba bước nằm trong một lần `gui()`; đã gửi việc mà hết giờ chờ
//! hoặc tải lỗi thì trả "không rõ kết quả", để bộ điều phối KHÔNG gửi lại mù (tránh trả tiền hai lần).
//!
//! Giá: Kling 3.0 không tiếng $0,084/giây ở 720p (std), $0,112/giây ở 1080p (pro), theo
//! https://chinamodelapi.com/news/kling-3-0-api (bên thứ ba, dẫn trang giá chính thức đọc ngày 21/8/2026;
//! trang https://kling.ai/dev/pricing không đọc được bằng máy). Phải đối chiếu trước khi xác minh.
//! Bảng giá dùng khuôn token: `input_usd_moi_trieu` = USD mỗi 1 triệu GIÂY; usage `input_tokens` = số giây.
//! Việc Kling báo `failed` vẫn tính tiền đủ số giây (cận trên an toàn, phòng khi Kling không hoàn).
//!
//! Khóa API (`KLING_API_KEY`) chỉ gửi trong header `Authorization: Bearer` tới máy chủ Kling, không theo
//! chuyển hướng. File clip tải bằng một kết nối riêng KHÔNG mang khóa, chỉ qua https.

use crate::adapter::{BoChuyenDoi, LoaiPhanHoi, LoiGui, PhanHoi};
use crate::cau_hinh::CauHinh;
use crate::duong_dan::giai_quyet;
use crate::loi::{KetQua, Loi};
use crate::tien_ich::sha256_bytes;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const NCC: &str = "kling";
pub const URL_CHINH_THUC: &str = "https://api-singapore.klingai.com";
pub(crate) const BIEN_URL_TEST: &str = "NOVELSTUDIO_KLING_URL";
const BIEN_NHIP_TEST: &str = "NOVELSTUDIO_KLING_NHIP_MS";
const CLIP_TOI_DA_BYTE: u64 = 300 * 1024 * 1024;

pub fn muc_cau_hinh_mac_dinh() -> Value {
    let gia = |usd_moi_giay: f64| {
        json!({"input_usd_moi_trieu": usd_moi_giay * 1e6, "output_usd_moi_trieu": 0.0,
        "don_vi": "USD mỗi 1 triệu giây clip (chia 1.000.000 ra giá một giây)",
        "nguon": "https://chinamodelapi.com/news/kling-3-0-api (bên thứ ba; đối chiếu https://kling.ai/dev/pricing)",
        "ngay_kiem_tra": "2026-12-11", "trang_thai_gia": "THAM_KHAO_CHUA_DOI_CHIEU_TRANG_GIA_CHINH_THUC",
        "da_xac_minh": false})
    };
    json!({
        "mo_ta": "Kling image-to-video: clip 5 giây cho vài shot cao trào (bước 5). Tính tiền theo giây clip.",
        "trang_thai_adapter": "DA_VIET_CHUA_CHAY_THAT",
        "co_phi": true,
        "bien_moi_truong_key": "KLING_API_KEY",
        "noi_lay_key": "https://kling.ai/dev/api-key",
        "timeout_giay": 900,
        "bang_gia": {"kling-v3-std": gia(0.084), "kling-v3-pro": gia(0.112)}
    })
}

pub(crate) fn url_hop_le(u: &str) -> bool {
    u == URL_CHINH_THUC
        || u.strip_prefix("http://127.0.0.1:")
            .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Khóa bảng giá `<model_name>-<std|pro>` -> (model_name, mode). Sai dạng -> None.
pub fn tach_model(khoa: &str) -> Option<(&str, &str)> {
    let (m, mode) = khoa.rsplit_once('-')?;
    let m_ok = !m.is_empty()
        && m.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    (m_ok && matches!(mode, "std" | "pro")).then_some((m, mode))
}

pub fn ten_bien_khoa(cfg: &CauHinh) -> String {
    cfg.nha_cung_cap["nha_cung_cap"][NCC]["bien_moi_truong_key"]
        .as_str()
        .unwrap_or("KLING_API_KEY")
        .to_string()
}

pub fn co_khoa(cfg: &CauHinh) -> bool {
    cfg.doc_bi_mat(&ten_bien_khoa(cfg)).is_some()
}

pub struct Kling {
    khoa: String,
    goc_url: String,
    /// Thư mục dự án: ảnh keyframe đọc theo đường dẫn tương đối trong request.
    thu_muc: PathBuf,
    agent: ureq::Agent,
    agent_tai: ureq::Agent,
    het_gio: Duration,
    nhip: Duration,
}

impl Kling {
    pub fn tu_cau_hinh(cfg: &CauHinh, thu_muc_du_an: PathBuf) -> KetQua<Self> {
        let bien = ten_bien_khoa(cfg);
        let khoa = cfg.doc_bi_mat(&bien).ok_or_else(|| {
            Loi::CauHinh(format!(
                "chưa có khóa Kling: đặt biến môi trường {bien} hoặc thêm dòng {bien}=... vào {}",
                cfg.tep_bi_mat().display()
            ))
        })?;
        let goc_url = std::env::var(BIEN_URL_TEST).unwrap_or_else(|_| URL_CHINH_THUC.into());
        if !url_hop_le(&goc_url) {
            return Err(Loi::CauHinh(format!(
                "{BIEN_URL_TEST} chỉ được là http://127.0.0.1:<cổng> (dùng để test)"
            )));
        }
        let giay = cfg.nha_cung_cap["nha_cung_cap"][NCC]["timeout_giay"]
            .as_u64()
            .unwrap_or(900);
        let thu = goc_url != URL_CHINH_THUC;
        let nhip = std::env::var(BIEN_NHIP_TEST)
            .ok()
            .filter(|_| thu)
            .and_then(|s| s.parse().ok())
            .unwrap_or(10_000);
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let tao = |chuyen_huong: u32| {
            let mut b = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .max_redirects(chuyen_huong)
                .timeout_global(Some(Duration::from_secs(120)));
            if thu {
                b = b.proxy(None);
            }
            ureq::Agent::from(b.build())
        };
        Ok(Self {
            khoa,
            goc_url,
            thu_muc: thu_muc_du_an,
            agent: tao(0),
            // Kết nối tải clip không mang khóa nên được theo chuyển hướng của CDN.
            agent_tai: tao(5),
            het_gio: Duration::from_secs(giay),
            nhip: Duration::from_millis(nhip),
        })
    }

    /// Ảnh base64 ở khóa `k` (`anh` = khung đầu, `anh_cuoi` = khung cuối), đúng file đã ghi trong request
    /// (kiểm `<k>_sha256`).
    fn doc_anh(&self, rq: &Value, k: &str) -> Result<String, String> {
        let rel = rq[k].as_str().ok_or("thiếu đường dẫn ảnh")?;
        let p = giai_quyet(&self.thu_muc, rel, true).map_err(|e| e.to_string())?;
        let b = std::fs::read(&p).map_err(|e| format!("không đọc được ảnh {rel}: {e}"))?;
        if Some(sha256_bytes(&b).as_str()) != rq[format!("{k}_sha256")].as_str() {
            return Err(format!(
                "ảnh {rel} đã đổi sau khi tạo việc: chạy lại bước 5"
            ));
        }
        Ok(B64.encode(b))
    }

    fn url_tai_hop_le(&self, u: &str) -> bool {
        u.starts_with("https://")
            || (self.goc_url != URL_CHINH_THUC && u.starts_with(&format!("{}/", self.goc_url)))
    }

    fn hoi(&self, task_id: &str) -> Result<Value, String> {
        let mut tl = self
            .agent
            .get(format!("{}/v1/videos/image2video/{task_id}", self.goc_url))
            .header("authorization", &format!("Bearer {}", self.khoa))
            .call()
            .map_err(|e| e.to_string())?;
        let ma = tl.status().as_u16();
        let than = tl.body_mut().read_to_string().map_err(|e| e.to_string())?;
        if ma != 200 {
            return Err(format!("HTTP {ma}"));
        }
        serde_json::from_str(&than).map_err(|e| e.to_string())
    }

    fn tai(&self, url: &str) -> Result<Vec<u8>, String> {
        if !self.url_tai_hop_le(url) {
            return Err("đường dẫn clip không phải https".into());
        }
        let mut tl = self.agent_tai.get(url).call().map_err(|e| e.to_string())?;
        if tl.status().as_u16() != 200 {
            return Err(format!("HTTP {}", tl.status().as_u16()));
        }
        tl.body_mut()
            .with_config()
            .limit(CLIP_TOI_DA_BYTE)
            .read_to_vec()
            .map_err(|e| e.to_string())
    }
}

fn khong_tinh_tien() -> Value {
    json!({"input_tokens": 0, "output_tokens": 0})
}

/// Kết quả lúc GỬI việc: đã tạo việc (task_id), hoặc một phản hồi để trả ngay.
#[derive(Debug)]
pub enum KetQuaGui {
    DaTao(String),
    TraNgay(PhanHoi),
}

/// Phân loại phản hồi lúc GỬI việc.
pub fn phan_loai_gui(ma: u16, retry_after: Option<String>, than: &str) -> KetQuaGui {
    let v: Value = serde_json::from_str(than).unwrap_or(Value::Null);
    let thong_bao = v["message"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| than.chars().take(300).collect());
    let ph = |loai, usage| PhanHoi {
        ghi_chu: thong_bao.clone(),
        usage,
        ..PhanHoi::moi(loai, ma)
    };
    match ma {
        200 => match (v["code"].as_i64(), v["data"]["task_id"].as_str()) {
            (Some(0), Some(id)) if !id.is_empty() => KetQuaGui::DaTao(id.to_string()),
            // Kling trả 200 kèm mã lỗi riêng: chưa tạo việc nên không tính tiền.
            _ => KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiNoiDung, khong_tinh_tien())),
        },
        429 => KetQuaGui::TraNgay(PhanHoi {
            retry_after,
            ..ph(LoaiPhanHoi::TuChoi429, khong_tinh_tien())
        }),
        401 | 403 | 300..=399 => KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiCauHinh, khong_tinh_tien())),
        400 | 404 | 413 | 422 => KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiNoiDung, khong_tinh_tien())),
        _ => KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiMayChu, json!({}))),
    }
}

impl BoChuyenDoi for Kling {
    fn ten(&self) -> &str {
        NCC
    }
    fn la_gia_lap(&self) -> bool {
        false
    }
    fn co_phi(&self) -> bool {
        true
    }
    fn gui(&self, yc: &Value) -> Result<PhanHoi, LoiGui> {
        let rq = &yc["payload"]["request"];
        let sai = |ghi_chu: String| {
            Ok(PhanHoi {
                usage: khong_tinh_tien(),
                ghi_chu,
                ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 0)
            })
        };
        let khoa_gia = rq["model"].as_str().unwrap_or("");
        let (Some((model_name, mode)), Some(giay)) =
            (tach_model(khoa_gia), rq["duration"].as_u64())
        else {
            return sai("payload sai model hoặc duration".into());
        };
        if rq["model"] != yc["model"] || !matches!(giay, 5 | 10) {
            return sai("model không khớp job hoặc duration khác 5/10 giây".into());
        }
        let anh = match self.doc_anh(rq, "anh") {
            Ok(a) => a,
            Err(e) => return sai(e),
        };
        let mut than = json!({"model_name": model_name, "mode": mode, "duration": giay.to_string(),
            "image": anh, "prompt": rq["prompt"], "negative_prompt": rq["negative_prompt"], "sound": "off"});
        // Khung cuối (tùy chọn): giữ điểm kết của chuyển động máy theo animatic Blender.
        if rq["anh_cuoi"].is_string() {
            match self.doc_anh(rq, "anh_cuoi") {
                Ok(a) => than["image_tail"] = json!(a),
                Err(e) => return sai(e),
            }
        }
        let mut tl = self
            .agent
            .post(format!("{}/v1/videos/image2video", self.goc_url))
            .header("authorization", &format!("Bearer {}", self.khoa))
            .header("content-type", "application/json; charset=utf-8")
            .send(than.to_string())
            .map_err(|e| LoiGui::KhongRo(format!("lỗi mạng khi gửi việc Kling: {e}")))?;
        let ma = tl.status().as_u16();
        let retry_after = tl
            .headers()
            .get("retry-after")
            .and_then(|h| h.to_str().ok())
            .map(String::from);
        let noi_dung = tl
            .body_mut()
            .read_to_string()
            .map_err(|e| LoiGui::KhongRo(format!("đọc phản hồi Kling lỗi: {e}")))?;
        let task_id = match phan_loai_gui(ma, retry_after, &noi_dung) {
            KetQuaGui::DaTao(id) => id,
            KetQuaGui::TraNgay(ph) => return Ok(ph),
        };

        // Đã tạo việc (đã tính tiền). Từ đây mọi lỗi là "không rõ kết quả": không gửi lại mù.
        let tinh_tien = json!({"input_tokens": giay, "output_tokens": 0});
        let bat_dau = Instant::now();
        let mut loi_cuoi = String::new();
        loop {
            std::thread::sleep(self.nhip);
            match self.hoi(&task_id) {
                Ok(v) => match v["data"]["task_status"].as_str().unwrap_or("") {
                    "succeed" => {
                        let url = v["data"]["task_result"]["videos"][0]["url"]
                            .as_str()
                            .unwrap_or("");
                        let mp4 = self.tai(url).map_err(|e| {
                            LoiGui::KhongRo(format!(
                                "Kling xong việc {task_id} nhưng tải clip lỗi: {e}"
                            ))
                        })?;
                        return Ok(PhanHoi {
                            du_lieu: Some(json!({"task_id": task_id, "mp4": B64.encode(mp4)})),
                            usage: tinh_tien,
                            ma_yeu_cau: Some(task_id),
                            ..PhanHoi::moi(LoaiPhanHoi::ThanhCong, 200)
                        });
                    }
                    "failed" => {
                        return Ok(PhanHoi {
                            usage: tinh_tien,
                            ghi_chu: format!(
                                "Kling báo việc {task_id} hỏng: {}",
                                v["data"]["task_status_msg"].as_str().unwrap_or("")
                            ),
                            ma_yeu_cau: Some(task_id),
                            ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 200)
                        });
                    }
                    _ => {}
                },
                Err(e) => loi_cuoi = e,
            }
            if bat_dau.elapsed() >= self.het_gio {
                return Err(LoiGui::KhongRo(format!(
                    "đã gửi việc Kling {task_id} nhưng chưa xong sau {} giây (lỗi gần nhất: {loi_cuoi}); xem ở trang Kling trước khi chạy lại",
                    self.het_gio.as_secs()
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tach_khoa_gia() {
        assert_eq!(tach_model("kling-v3-std"), Some(("kling-v3", "std")));
        assert_eq!(tach_model("kling-v2-6-pro"), Some(("kling-v2-6", "pro")));
        assert_eq!(tach_model("kling-v3"), None);
        assert_eq!(tach_model("../x-std"), None);
        assert_eq!(tach_model("-std"), None);
    }

    #[test]
    fn chi_nhan_url_kling_hoac_may_cuc_bo() {
        assert!(url_hop_le(URL_CHINH_THUC));
        assert!(url_hop_le("http://127.0.0.1:9"));
        assert!(!url_hop_le("https://api-singapore.klingai.com.evil.io"));
    }

    #[test]
    fn phan_loai_luc_gui() {
        let ok =
            r#"{"code":0,"message":"SUCCEED","data":{"task_id":"t1","task_status":"submitted"}}"#;
        let tra = |k: KetQuaGui| match k {
            KetQuaGui::TraNgay(ph) => ph,
            KetQuaGui::DaTao(id) => panic!("không mong tạo việc {id}"),
        };
        assert!(matches!(phan_loai_gui(200, None, ok), KetQuaGui::DaTao(id) if id == "t1"));
        let ph = tra(phan_loai_gui(
            200,
            None,
            r#"{"code":1201,"message":"bad image"}"#,
        ));
        assert_eq!(
            (ph.loai, ph.ghi_chu.as_str()),
            (LoaiPhanHoi::LoiNoiDung, "bad image")
        );
        assert_eq!(ph.usage["input_tokens"], 0);
        let ph = tra(phan_loai_gui(
            401,
            None,
            r#"{"code":1001,"message":"auth"}"#,
        ));
        assert_eq!(ph.loai, LoaiPhanHoi::LoiCauHinh);
        let ph = tra(phan_loai_gui(429, Some("5".into()), ""));
        assert_eq!(ph.retry_after.as_deref(), Some("5"));
        let ph = tra(phan_loai_gui(502, None, ""));
        assert_eq!(
            (ph.loai, ph.usage.clone()),
            (LoaiPhanHoi::LoiMayChu, json!({}))
        );
    }
}
