//! Bộ chuyển đổi Gemini tạo ảnh (REST `v1beta/models/<model>:generateContent`), giai đoạn 4: bước 5 (Hình).
//!
//! Giá (https://ai.google.dev/gemini-api/docs/pricing, tra 11/12/2026), mỗi ảnh:
//! `gemini-2.5-flash-image` $0,039 (bản cũ, Google khuyên chuyển), `gemini-3.1-flash-image` $0,067 (1K),
//! `gemini-3-pro-image` $0,134 (1K/2K). `gemini-3.1-flash-lite-image` (Nano Banana 2 Lite, chỉ 1K) chưa
//! có trên trang giá; $0,034/ảnh theo TechCrunch 30/6/2026, nên phải đối chiếu trước khi xác minh.
//! Google tính riêng token prompt theo giá đầu vào ($0,30–2 / 1 triệu token tùy model).
//!
//! Bảng giá dùng chung khuôn token: `input_usd_moi_trieu` = USD mỗi 1 triệu ẢNH, `output_usd_moi_trieu`
//! = USD mỗi 1 triệu TOKEN PROMPT. Usage ghi `input_tokens` = số ảnh nhận được, `output_tokens` = số
//! token prompt (Google báo trong `usageMetadata.promptTokenCount`; thiếu thì lấy số byte prompt, cận trên).
//!
//! An toàn giống các bộ chuyển đổi khác: khóa chỉ đọc từ biến môi trường hoặc file bí mật, gửi trong
//! header `x-goog-api-key` (không nằm trong URL), không theo chuyển hướng, chỉ gửi tới máy chủ Google
//! (hoặc 127.0.0.1 khi test), tên model chỉ gồm chữ thường, số, dấu chấm và gạch ngang.

use crate::adapter::{BoChuyenDoi, LoaiPhanHoi, LoiGui, PhanHoi};
use crate::cau_hinh::CauHinh;
use crate::loi::{KetQua, Loi};
use serde_json::{Value, json};
use std::time::Duration;

pub const NCC: &str = "gemini_anh";
pub const URL_CHINH_THUC: &str = "https://generativelanguage.googleapis.com";
const BIEN_URL_TEST: &str = "NOVELSTUDIO_GEMINI_URL";

/// Mục bảng giá dùng khi `nha_cung_cap.json` của dự án chưa có `gemini_anh` (bản cấu hình cũ).
/// Chưa xác minh: chủ dự án phải đối chiếu trang giá rồi chạy `xac-minh-gia` mới gửi được.
pub fn muc_cau_hinh_mac_dinh() -> Value {
    let gia = |usd_moi_anh: f64, usd_prompt: f64, nguon: &str| {
        json!({"input_usd_moi_trieu": usd_moi_anh * 1e6, "output_usd_moi_trieu": usd_prompt,
        "don_vi": "input: USD mỗi 1 triệu ảnh (chia 1.000.000 ra giá một ảnh); output: USD mỗi 1 triệu token prompt", "nguon": nguon,
        "ngay_kiem_tra": "2026-12-11", "trang_thai_gia": "THAM_KHAO_CHUA_DOI_CHIEU_TRANG_GIA_CHINH_THUC",
        "da_xac_minh": false})
    };
    let chinh_thuc = "https://ai.google.dev/gemini-api/docs/pricing";
    json!({
        "mo_ta": "Gemini tạo ảnh keyframe (bước 5). Tính tiền theo ảnh; một shot một ảnh 16:9.",
        "trang_thai_adapter": "DA_VIET_CHUA_CHAY_THAT",
        "co_phi": true,
        "bien_moi_truong_key": "GEMINI_API_KEY",
        "noi_lay_key": "https://aistudio.google.com/apikey",
        "timeout_giay": 180,
        "bang_gia": {
            "gemini-3.1-flash-lite-image": gia(0.034, 0.5, "https://techcrunch.com/2026/06/30/google-introduces-a-faster-cheaper-image-generator-with-nano-banana-2-lite/ (bên thứ ba; trang giá chính thức chưa ghi; giá prompt tạm lấy bằng 3.1 Flash Image)"),
            "gemini-2.5-flash-image": gia(0.039, 0.3, chinh_thuc),
            "gemini-3.1-flash-image": gia(0.067, 0.5, chinh_thuc),
            "gemini-3-pro-image": gia(0.134, 2.0, chinh_thuc)
        }
    })
}

fn url_hop_le(u: &str) -> bool {
    u == URL_CHINH_THUC
        || u.strip_prefix("http://127.0.0.1:")
            .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Tên model nằm trong đường dẫn URL: chỉ nhận ký tự an toàn để không đổi được đường dẫn.
pub fn model_hop_le(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 80
        && m.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

pub fn ten_bien_khoa(cfg: &CauHinh) -> String {
    cfg.nha_cung_cap["nha_cung_cap"][NCC]["bien_moi_truong_key"]
        .as_str()
        .unwrap_or("GEMINI_API_KEY")
        .to_string()
}

pub fn co_khoa(cfg: &CauHinh) -> bool {
    cfg.doc_bi_mat(&ten_bien_khoa(cfg)).is_some()
}

pub struct GeminiAnh {
    khoa: String,
    goc_url: String,
    agent: ureq::Agent,
    /// Thư mục dự án: để đọc ảnh tham chiếu nhân vật gửi kèm (chỉ tệp trong dự án, kiểm sha256).
    thu_muc: Option<std::path::PathBuf>,
}

impl GeminiAnh {
    pub fn tu_cau_hinh(cfg: &CauHinh) -> KetQua<Self> {
        let bien = ten_bien_khoa(cfg);
        let khoa = cfg.doc_bi_mat(&bien).ok_or_else(|| {
            Loi::CauHinh(format!(
                "chưa có khóa Gemini: đặt biến môi trường {bien} hoặc thêm dòng {bien}=... vào {}",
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
            .unwrap_or(180);
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut b = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(giay)));
        if goc_url != URL_CHINH_THUC {
            b = b.proxy(None);
        }
        Ok(Self {
            khoa,
            goc_url,
            agent: b.build().into(),
            thu_muc: None,
        })
    }

    /// Cho phép gửi kèm ảnh tham chiếu nằm trong thư mục dự án này.
    pub fn voi_du_an(mut self, thu_muc: std::path::PathBuf) -> Self {
        self.thu_muc = Some(thu_muc);
        self
    }

    /// Ảnh tham chiếu ghi trong request -> phần `inlineData`. Đúng tệp đã ghi lúc tạo việc (sha256),
    /// chỉ trong thư mục dự án; sai thì không gửi gì.
    fn anh_kem(&self, rq: &Value) -> Result<Vec<Value>, String> {
        let ds = rq["anh_tham_chieu"].as_array().cloned().unwrap_or_default();
        if ds.is_empty() {
            return Ok(vec![]);
        }
        let thu_muc = self
            .thu_muc
            .as_ref()
            .ok_or("có ảnh tham chiếu nhưng không biết thư mục dự án")?;
        ds.iter()
            .map(|k| {
                let rel = k["tep"].as_str().ok_or("ảnh tham chiếu thiếu đường dẫn")?;
                let p =
                    crate::duong_dan::giai_quyet(thu_muc, rel, true).map_err(|e| e.to_string())?;
                let b = std::fs::read(&p).map_err(|e| format!("không đọc được {rel}: {e}"))?;
                if Some(crate::tien_ich::sha256_bytes(&b).as_str()) != k["sha256"].as_str() {
                    return Err(format!(
                        "ảnh tham chiếu {rel} đã đổi sau khi tạo việc: chạy lại bước 5"
                    ));
                }
                let mime = if b.starts_with(b"\x89PNG") {
                    "image/png"
                } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
                    "image/jpeg"
                } else if b.len() > 12 && &b[8..12] == b"WEBP" {
                    "image/webp"
                } else {
                    return Err(format!("{rel} không phải PNG, JPEG hay WebP"));
                };
                use base64::Engine;
                Ok(json!({"inlineData": {"mimeType": mime,
                    "data": base64::engine::general_purpose::STANDARD.encode(b)}}))
            })
            .collect()
    }
}

fn khong_tinh_tien() -> Value {
    json!({"input_tokens": 0, "output_tokens": 0})
}

/// Các ảnh (mime, base64) trong ứng viên đầu tiên. REST trả `inlineData`; nhận cả `inline_data`.
fn anh_trong(v: &Value) -> Vec<(String, String)> {
    v["candidates"][0]["content"]["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["thought"] != true)
        .filter_map(|p| {
            let d = p.get("inlineData").or(p.get("inline_data"))?;
            let mime = d
                .get("mimeType")
                .or(d.get("mime_type"))?
                .as_str()?
                .to_string();
            let data = d["data"].as_str().filter(|s| !s.is_empty())?.to_string();
            mime.starts_with("image/").then_some((mime, data))
        })
        .collect()
}

/// Cận trên số token prompt khi Google không báo: số byte UTF-8 (một token không ngắn hơn một byte).
pub fn token_prompt_toi_da(request: &Value) -> u64 {
    // Mỗi ảnh tham chiếu gửi kèm tính như token đầu vào: cận trên 1.300 token/ảnh (ảnh lớn bị chia ô).
    let anh = request["anh_tham_chieu"].as_array().map_or(0, Vec::len) as u64;
    request["prompt"].as_str().map_or(0, |s| s.len() as u64) + anh * 1300
}

/// Phân loại phản hồi HTTP. Tách riêng để test không cần mạng.
pub fn phan_loai(ma: u16, retry_after: Option<String>, than: &str, token_toi_da: u64) -> PhanHoi {
    let v: Value = serde_json::from_str(than).unwrap_or(Value::Null);
    let thong_bao = v["error"]["message"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| than.chars().take(300).collect());
    let ph = |loai| PhanHoi {
        ghi_chu: thong_bao.clone(),
        ..PhanHoi::moi(loai, ma)
    };
    match ma {
        200 => {
            let anh = anh_trong(&v);
            // Mỗi ảnh nhận được là một ảnh bị tính tiền, kể cả khi app chỉ dùng ảnh đầu; token prompt
            // bị tính kể cả khi ảnh bị chặn.
            let token = v["usageMetadata"]["promptTokenCount"]
                .as_u64()
                .unwrap_or(token_toi_da);
            let usage = json!({"input_tokens": anh.len() as u64, "output_tokens": token});
            if let Some((mime, data)) = anh.into_iter().next() {
                return PhanHoi {
                    du_lieu: Some(json!({"mime": mime, "data": data})),
                    usage,
                    ..PhanHoi::moi(LoaiPhanHoi::ThanhCong, 200)
                };
            }
            let chan = v["promptFeedback"]["blockReason"]
                .as_str()
                .or(v["candidates"][0]["finishReason"].as_str())
                .unwrap_or("")
                .to_string();
            let an_toan = ["SAFETY", "PROHIBITED", "BLOCKLIST", "SPII", "RECITATION"]
                .iter()
                .any(|k| chan.contains(k));
            PhanHoi {
                usage,
                ghi_chu: format!(
                    "phản hồi 200 nhưng không có ảnh (lý do: {}). Sửa mô tả hình của shot rồi chạy lại.",
                    if chan.is_empty() { "không ghi" } else { &chan }
                ),
                ..PhanHoi::moi(
                    if an_toan {
                        LoaiPhanHoi::TuChoiAnToan
                    } else {
                        LoaiPhanHoi::LoiNoiDung
                    },
                    200,
                )
            }
        }
        429 => PhanHoi {
            retry_after,
            usage: khong_tinh_tien(),
            ..ph(LoaiPhanHoi::TuChoi429)
        },
        401 | 403 | 300..=399 => PhanHoi {
            usage: khong_tinh_tien(),
            ..ph(LoaiPhanHoi::LoiCauHinh)
        },
        400 | 404 | 413 | 422 => PhanHoi {
            usage: khong_tinh_tien(),
            ..ph(LoaiPhanHoi::LoiNoiDung)
        },
        _ => ph(LoaiPhanHoi::LoiMayChu),
    }
}

impl BoChuyenDoi for GeminiAnh {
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
        let model = rq["model"].as_str().unwrap_or("");
        let hop_le = rq["prompt"].as_str().is_some_and(|s| !s.trim().is_empty())
            && rq["aspectRatio"].is_string()
            && model_hop_le(model)
            && rq["model"] == yc["model"];
        if !hop_le {
            return Ok(PhanHoi {
                usage: khong_tinh_tien(),
                ghi_chu: "payload thiếu prompt/aspectRatio, model sai dạng hoặc không khớp job"
                    .into(),
                ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 0)
            });
        }
        let mut phan = match self.anh_kem(rq) {
            Ok(p) => p,
            Err(e) => {
                return Ok(PhanHoi {
                    usage: khong_tinh_tien(),
                    ghi_chu: e,
                    ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 0)
                });
            }
        };
        phan.push(json!({"text": rq["prompt"]}));
        let than = json!({
            "contents": [{"role": "user", "parts": phan}],
            "generationConfig": {"responseModalities": ["IMAGE"],
                "imageConfig": {"aspectRatio": rq["aspectRatio"]}}
        });
        let mut tl = self
            .agent
            .post(format!(
                "{}/v1beta/models/{model}:generateContent",
                self.goc_url
            ))
            .header("x-goog-api-key", &self.khoa)
            .header("content-type", "application/json; charset=utf-8")
            .send(than.to_string())
            .map_err(|e| LoiGui::KhongRo(format!("lỗi mạng khi gọi Gemini: {e}")))?;
        let ma = tl.status().as_u16();
        let retry_after = tl
            .headers()
            .get("retry-after")
            .and_then(|h| h.to_str().ok())
            .map(String::from);
        let noi_dung = tl
            .body_mut()
            .with_config()
            .limit(60 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| LoiGui::KhongRo(format!("đọc phản hồi Gemini lỗi: {e}")))?;
        Ok(phan_loai(
            ma,
            retry_after,
            &noi_dung,
            token_prompt_toi_da(rq),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chi_nhan_url_google_hoac_may_cuc_bo() {
        assert!(url_hop_le(URL_CHINH_THUC));
        assert!(url_hop_le("http://127.0.0.1:9"));
        assert!(!url_hop_le(
            "https://generativelanguage.googleapis.com.evil.io"
        ));
        assert!(!url_hop_le("http://127.0.0.1:80@evil.io"));
    }

    #[test]
    fn ten_model_an_toan() {
        assert!(model_hop_le("gemini-3.1-flash-lite-image"));
        assert!(!model_hop_le("../x"));
        assert!(!model_hop_le("a/b:c"));
        assert!(!model_hop_le("Gemini"));
        assert!(!model_hop_le(""));
    }

    #[test]
    fn phan_loai_ma_http() {
        let ok = r#"{"candidates":[{"content":{"parts":[{"text":"x"},{"inlineData":{"mimeType":"image/png","data":"AAAA"}}]}}]}"#;
        let ph = phan_loai(200, None, ok, 50);
        assert_eq!(ph.loai, LoaiPhanHoi::ThanhCong);
        assert_eq!(ph.usage, json!({"input_tokens": 1, "output_tokens": 50}));
        let co_dem = r#"{"usageMetadata":{"promptTokenCount":12},"candidates":[{"content":{"parts":[{"inlineData":{"mimeType":"image/png","data":"AAAA"}}]}}]}"#;
        assert_eq!(phan_loai(200, None, co_dem, 50).usage["output_tokens"], 12);
        assert_eq!(
            ph.du_lieu.unwrap(),
            json!({"mime": "image/png", "data": "AAAA"})
        );

        let chan = r#"{"candidates":[{"finishReason":"IMAGE_SAFETY","content":{"parts":[]}}]}"#;
        let ph = phan_loai(200, None, chan, 50);
        assert_eq!(ph.loai, LoaiPhanHoi::TuChoiAnToan);
        assert_eq!(ph.usage, json!({"input_tokens": 0, "output_tokens": 50}));
        assert!(ph.ghi_chu.contains("IMAGE_SAFETY"));
        let ph = phan_loai(
            200,
            None,
            r#"{"promptFeedback":{"blockReason":"PROHIBITED_CONTENT"}}"#,
            50,
        );
        assert_eq!(ph.loai, LoaiPhanHoi::TuChoiAnToan);
        assert_eq!(phan_loai(200, None, "{}", 50).loai, LoaiPhanHoi::LoiNoiDung);

        let ph = phan_loai(
            403,
            None,
            r#"{"error":{"message":"API key not valid"}}"#,
            50,
        );
        assert_eq!(ph.loai, LoaiPhanHoi::LoiCauHinh);
        assert_eq!(ph.ghi_chu, "API key not valid");
        assert_eq!(phan_loai(400, None, "", 50).loai, LoaiPhanHoi::LoiNoiDung);
        let ph = phan_loai(429, Some("3".into()), "", 50);
        assert_eq!(
            (ph.loai, ph.retry_after.as_deref()),
            (LoaiPhanHoi::TuChoi429, Some("3"))
        );
        let ph = phan_loai(503, None, "", 50);
        assert_eq!(ph.loai, LoaiPhanHoi::LoiMayChu);
        assert_eq!(ph.usage, json!({}));
    }

    #[test]
    fn bo_qua_anh_nhap_trong_luc_suy_nghi() {
        let v = json!({"candidates":[{"content":{"parts":[
            {"thought": true, "inlineData": {"mimeType": "image/png", "data": "NHAP"}},
            {"inline_data": {"mime_type": "image/jpeg", "data": "THAT"}}]}}]});
        assert_eq!(anh_trong(&v), vec![("image/jpeg".into(), "THAT".into())]);
    }
}
