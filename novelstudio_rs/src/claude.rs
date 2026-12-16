//! Bộ chuyển đổi Claude API (Messages API, HTTP thuần vì Rust chưa có SDK chính thức).
//!
//! An toàn:
//! - Khóa chỉ đọc từ biến môi trường hoặc file bí mật ngoài OneDrive (`CauHinh::doc_bi_mat`),
//!   không bao giờ ghi vào nhật ký, payload hay thông báo lỗi.
//! - Chỉ gửi tới https://api.anthropic.com. Biến `NOVELSTUDIO_ANTHROPIC_URL` chỉ nhận
//!   `http://127.0.0.1:<cổng>` để test với máy chủ giả trên máy.
//! - Lỗi mạng sau khi bắt đầu gửi = KHÔNG RÕ kết quả -> bộ điều phối chuyển outcome_unknown,
//!   không tự gửi lại (tránh trả tiền hai lần).

use crate::adapter::{BoChuyenDoi, LoaiPhanHoi, LoiGui, PhanHoi};
use crate::cau_hinh::CauHinh;
use crate::loi::{KetQua, Loi};
use serde_json::{Value, json};
use std::time::Duration;

pub const NCC: &str = "anthropic";
pub const URL_CHINH_THUC: &str = "https://api.anthropic.com";
pub const PHIEN_BAN_API: &str = "2026-10-21";
pub const BETA_DU_PHONG: &str = "server-side-fallback-2026-07-01";
const BIEN_URL_TEST: &str = "NOVELSTUDIO_ANTHROPIC_URL";

pub struct ClaudeApi {
    khoa: String,
    goc_url: String,
    agent: ureq::Agent,
    /// Thư mục dự án: để thay ảnh `tep_du_an` trong request bằng dữ liệu ảnh lúc gửi.
    thu_muc: Option<std::path::PathBuf>,
}

fn url_hop_le(u: &str) -> bool {
    u == URL_CHINH_THUC
        || u.strip_prefix("http://127.0.0.1:")
            .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Tên biến môi trường chứa khóa, theo nha_cung_cap.json (mặc định ANTHROPIC_API_KEY).
pub fn ten_bien_khoa(cfg: &CauHinh) -> String {
    cfg.nha_cung_cap["nha_cung_cap"][NCC]["bien_moi_truong_key"]
        .as_str()
        .unwrap_or("ANTHROPIC_API_KEY")
        .to_string()
}

pub fn co_khoa(cfg: &CauHinh) -> bool {
    cfg.doc_bi_mat(&ten_bien_khoa(cfg)).is_some()
}

impl ClaudeApi {
    pub fn tu_cau_hinh(cfg: &CauHinh) -> KetQua<Self> {
        let bien = ten_bien_khoa(cfg);
        let khoa = cfg.doc_bi_mat(&bien).ok_or_else(|| {
            Loi::CauHinh(format!(
                "chưa có khóa Claude: đặt biến môi trường {bien} hoặc thêm dòng {bien}=... vào {}",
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
            .unwrap_or(600);
        // ring thay cho aws-lc-rs: build chéo sang Windows không cần cmake/nasm.
        // (ring chưa có trao đổi khóa hậu lượng tử; TLS 1.3 vẫn an toàn cho việc này.)
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut b = ureq::Agent::config_builder()
            .http_status_as_error(false)
            // Không theo chuyển hướng: header x-api-key không được gửi sang máy chủ khác.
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
    pub fn voi_du_an(mut self, thu_muc: std::path::PathBuf) -> Self {
        self.thu_muc = Some(thu_muc);
        self
    }

    /// Thay khối ảnh `{"type":"image","source":{"type":"tep_du_an","tep":..,"sha256":..}}` bằng ảnh
    /// base64 đọc từ thư mục dự án. Nhật ký và dấu vân tay chỉ giữ đường dẫn + sha256 (không phình),
    /// còn ảnh đổi sau khi tạo việc thì không gửi (tránh trả tiền cho đánh giá sai ảnh).
    fn mo_anh(&self, than: &Value) -> Result<Value, String> {
        let mut v = than.clone();
        for m in v["messages"].as_array_mut().into_iter().flatten() {
            for k in m["content"].as_array_mut().into_iter().flatten() {
                if k["type"] != "image" || k["source"]["type"] != "tep_du_an" {
                    continue;
                }
                let rel = k["source"]["tep"]
                    .as_str()
                    .ok_or("khối ảnh thiếu đường dẫn")?
                    .to_string();
                let thu_muc = self
                    .thu_muc
                    .as_ref()
                    .ok_or("request có ảnh nhưng không biết thư mục dự án")?;
                let p =
                    crate::duong_dan::giai_quyet(thu_muc, &rel, true).map_err(|e| e.to_string())?;
                let b = std::fs::read(&p).map_err(|e| format!("không đọc được {rel}: {e}"))?;
                if Some(crate::tien_ich::sha256_bytes(&b).as_str())
                    != k["source"]["sha256"].as_str()
                {
                    return Err(format!("ảnh {rel} đã đổi sau khi tạo việc: chạy lại"));
                }
                let mime =
                    mime_anh(&b).ok_or_else(|| format!("{rel} không phải PNG, JPEG hay WebP"))?;
                use base64::Engine;
                *k = json!({"type": "image", "source": {"type": "base64", "media_type": mime,
                    "data": base64::engine::general_purpose::STANDARD.encode(&b)}});
            }
        }
        Ok(v)
    }
}

/// Kiểu ảnh theo chữ ký đầu tệp (không tin đuôi tệp).
pub fn mime_anh(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG") {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.len() > 12 && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Phân loại phản hồi HTTP của Messages API. Tách riêng để test không cần mạng.
pub fn phan_loai(ma: u16, retry_after: Option<String>, than: &str) -> PhanHoi {
    let v: Value = serde_json::from_str(than).unwrap_or(Value::Null);
    let thong_bao = v["error"]["message"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| than.chars().take(300).collect());
    let ph = |loai| PhanHoi {
        ghi_chu: thong_bao.clone(),
        ..PhanHoi::moi(loai, ma)
    };
    let mut kq = match ma {
        200 => return phan_loai_thanh_cong(&v),
        // 429: bị giới hạn tốc độ, yêu cầu không chạy -> không tính tiền; quyết toán 0 để lần gửi lại
        // không bị giữ chỗ hai lần.
        429 => PhanHoi {
            retry_after: retry_after.clone(),
            usage: khong_tinh_tien(),
            ..ph(LoaiPhanHoi::TuChoi429)
        },
        // Bị từ chối trước khi chạy model: không tính tiền -> ghi usage 0 để giải phóng khoản tạm giữ.
        401 | 403 => PhanHoi {
            usage: khong_tinh_tien(),
            ..ph(LoaiPhanHoi::LoiCauHinh)
        },
        // Chuyển hướng: không theo (giữ khóa), coi là lỗi cấu hình, yêu cầu chưa chạy.
        300..=399 => PhanHoi {
            usage: khong_tinh_tien(),
            ..ph(LoaiPhanHoi::LoiCauHinh)
        },
        400 | 404 | 413 | 422 => PhanHoi {
            usage: khong_tinh_tien(),
            ..ph(LoaiPhanHoi::LoiNoiDung)
        },
        // 5xx, 529 quá tải và mã lạ: máy chủ có thể đã xử lý -> không rõ.
        _ => ph(LoaiPhanHoi::LoiMayChu),
    };
    kq.ma_yeu_cau = v["request_id"].as_str().map(String::from);
    kq
}

fn khong_tinh_tien() -> Value {
    json!({"input_tokens": 0, "output_tokens": 0})
}

fn phan_loai_thanh_cong(v: &Value) -> PhanHoi {
    let mut usage = v["usage"].clone();
    if let (Some(m), Some(model)) = (usage.as_object_mut(), v["model"].as_str()) {
        m.insert("model_phuc_vu".into(), json!(model));
    }
    let tao = |loai, ghi_chu: String| PhanHoi {
        usage: if usage.is_object() {
            usage.clone()
        } else {
            json!({})
        },
        ma_yeu_cau: v["id"].as_str().map(String::from),
        ghi_chu,
        ..PhanHoi::moi(loai, 200)
    };
    match v["stop_reason"].as_str() {
        Some("refusal") => {
            return tao(
                LoaiPhanHoi::TuChoiAnToan,
                format!(
                    "Claude từ chối (loại: {})",
                    v["stop_details"]["category"].as_str().unwrap_or("không rõ")
                ),
            );
        }
        Some("max_tokens") => {
            return tao(
                LoaiPhanHoi::LoiNoiDung,
                "đầu ra bị cắt vì chạm max_tokens: tăng max_tokens hoặc giảm số chương".into(),
            );
        }
        _ => {}
    }
    let chu: String = v["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"] == "text")
        .filter_map(|b| b["text"].as_str())
        .collect();
    match serde_json::from_str::<Value>(&chu) {
        Ok(du_lieu) if du_lieu.is_object() => PhanHoi {
            du_lieu: Some(du_lieu),
            ..tao(LoaiPhanHoi::ThanhCong, String::new())
        },
        _ => tao(
            LoaiPhanHoi::LoiNoiDung,
            format!(
                "phản hồi không phải JSON hợp lệ (stop_reason={})",
                v["stop_reason"]
            ),
        ),
    }
}

impl BoChuyenDoi for ClaudeApi {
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
        let than = &yc["payload"]["request"];
        if !than.is_object() || than["model"] != yc["model"] {
            return Ok(PhanHoi {
                usage: khong_tinh_tien(),
                ghi_chu: "payload thiếu request hoặc model không khớp job".into(),
                ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 0)
            });
        }
        let than = &match self.mo_anh(than) {
            Ok(v) => v,
            Err(e) => {
                return Ok(PhanHoi {
                    usage: khong_tinh_tien(),
                    ghi_chu: e,
                    ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 0)
                });
            }
        };
        let chuoi = serde_json::to_string(than).map_err(|e| LoiGui::KhongRo(e.to_string()))?;
        let mut rq = self
            .agent
            .post(format!("{}/v1/messages", self.goc_url))
            .header("x-api-key", &self.khoa)
            .header("anthropic-version", PHIEN_BAN_API)
            .header("content-type", "application/json");
        if than.get("fallbacks").is_some() {
            rq = rq.header("anthropic-beta", BETA_DU_PHONG);
        }
        let mut tl = rq
            .send(chuoi)
            .map_err(|e| LoiGui::KhongRo(format!("lỗi mạng khi gọi Claude: {e}")))?;
        let ma = tl.status().as_u16();
        let retry_after = tl
            .headers()
            .get("retry-after")
            .and_then(|h| h.to_str().ok())
            .map(String::from);
        let ma_yc = tl
            .headers()
            .get("request-id")
            .and_then(|h| h.to_str().ok())
            .map(String::from);
        let noi_dung = tl
            .body_mut()
            .read_to_string()
            .map_err(|e| LoiGui::KhongRo(format!("đọc phản hồi Claude lỗi: {e}")))?;
        let mut ph = phan_loai(ma, retry_after, &noi_dung);
        if ph.ma_yeu_cau.is_none() {
            ph.ma_yeu_cau = ma_yc;
        }
        Ok(ph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chi_nhan_url_chinh_thuc_hoac_may_cuc_bo() {
        assert!(url_hop_le("https://api.anthropic.com"));
        assert!(url_hop_le("http://127.0.0.1:8080"));
        assert!(!url_hop_le("http://127.0.0.1:"));
        assert!(!url_hop_le("https://api.anthropic.com.evil.io"));
        assert!(!url_hop_le("http://127.0.0.1:80@evil.io"));
        assert!(!url_hop_le("http://localhost:80"));
    }

    #[test]
    fn phan_loai_cac_ma_http() {
        let tc = r#"{"id":"msg_1","model":"claude-haiku-5-5","stop_reason":"end_turn",
            "content":[{"type":"thinking","thinking":""},{"type":"text","text":"{\"a\":1}"}],
            "usage":{"input_tokens":10,"output_tokens":5}}"#;
        let ph = phan_loai(200, None, tc);
        assert_eq!(ph.loai, LoaiPhanHoi::ThanhCong);
        assert_eq!(ph.du_lieu, Some(json!({"a": 1})));
        assert_eq!(ph.usage["model_phuc_vu"], "claude-haiku-5-5");
        assert_eq!(ph.ma_yeu_cau.as_deref(), Some("msg_1"));

        let tu_choi = r#"{"stop_reason":"refusal","stop_details":{"category":"cyber"},"content":[],"usage":{"input_tokens":3,"output_tokens":0}}"#;
        let ph = phan_loai(200, None, tu_choi);
        assert_eq!(ph.loai, LoaiPhanHoi::TuChoiAnToan);
        assert!(ph.ghi_chu.contains("cyber"));
        assert_eq!(ph.usage["input_tokens"], 3);

        let cat = r#"{"stop_reason":"max_tokens","content":[{"type":"text","text":"{\"a\":"}],"usage":{"input_tokens":1,"output_tokens":9}}"#;
        assert_eq!(phan_loai(200, None, cat).loai, LoaiPhanHoi::LoiNoiDung);
        let hong = r#"{"stop_reason":"end_turn","content":[{"type":"text","text":"xin chào"}],"usage":{}}"#;
        assert_eq!(phan_loai(200, None, hong).loai, LoaiPhanHoi::LoiNoiDung);

        let ph = phan_loai(429, Some("20".into()), r#"{"error":{"message":"rate"}}"#);
        assert_eq!(
            (ph.loai, ph.retry_after.as_deref()),
            (LoaiPhanHoi::TuChoi429, Some("20"))
        );
        let ph = phan_loai(401, None, "{}");
        assert_eq!(ph.loai, LoaiPhanHoi::LoiCauHinh);
        assert_eq!(ph.usage["input_tokens"], 0);
        assert_eq!(
            phan_loai(429, None, "{}").usage,
            json!({"input_tokens": 0, "output_tokens": 0})
        );
        let ph = phan_loai(302, None, "");
        assert_eq!(ph.loai, LoaiPhanHoi::LoiCauHinh);
        assert_eq!(ph.usage, json!({"input_tokens": 0, "output_tokens": 0}));
        assert_eq!(phan_loai(500, None, "{}").usage, json!({}));
        let ph = phan_loai(400, None, r#"{"error":{"message":"bad schema"}}"#);
        assert_eq!(
            (ph.loai, ph.ghi_chu.as_str()),
            (LoaiPhanHoi::LoiNoiDung, "bad schema")
        );
        assert_eq!(phan_loai(529, None, "").loai, LoaiPhanHoi::LoiMayChu);
        assert_eq!(phan_loai(500, None, "").loai, LoaiPhanHoi::LoiMayChu);
    }
}
