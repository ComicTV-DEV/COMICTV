//! Bộ chuyển đổi Google Cloud Text-to-Speech (REST `v1/text:synthesize`), giai đoạn 3: lồng tiếng.
//!
//! Giá (https://cloud.google.com/text-to-speech/pricing, tra 11/12/2026): tính theo SỐ KÝ TỰ gửi đi,
//! kể cả dấu cách; ký tự nhiều byte (tiếng Việt có dấu) vẫn là một ký tự. Standard và WaveNet
//! $4 / 1 triệu ký tự (4 triệu đầu mỗi tháng miễn phí), Neural2 $16, Chirp 3 HD $30 (1 triệu đầu miễn phí).
//! App luôn tính theo giá niêm yết (không trừ phần miễn phí) để ngân sách là cận trên an toàn.
//!
//! Bảng giá dùng chung khuôn token: `input_usd_moi_trieu` = USD mỗi 1 triệu KÝ TỰ, usage ghi
//! `input_tokens` = số ký tự đã gửi, `output_tokens` = 0.
//!
//! An toàn giống bộ chuyển đổi Claude: khóa chỉ đọc từ biến môi trường hoặc file bí mật, gửi trong
//! header `X-Goog-Api-Key` (không nằm trong URL nên không lọt vào nhật ký), không theo chuyển hướng,
//! chỉ gửi tới máy chủ Google (hoặc 127.0.0.1 khi test).

use crate::adapter::{BoChuyenDoi, LoaiPhanHoi, LoiGui, PhanHoi};
use crate::cau_hinh::CauHinh;
use crate::loi::{KetQua, Loi};
use serde_json::{Value, json};
use std::time::Duration;

pub const NCC: &str = "google_tts";
pub const URL_CHINH_THUC: &str = "https://texttospeech.googleapis.com";
const BIEN_URL_TEST: &str = "NOVELSTUDIO_GOOGLE_TTS_URL";

/// Mục bảng giá dùng khi `nha_cung_cap.json` của dự án chưa có `google_tts` (bản cấu hình cũ).
/// Chưa xác minh: chủ dự án phải đối chiếu trang giá rồi chạy `xac-minh-gia` mới gửi được.
pub fn muc_cau_hinh_mac_dinh() -> Value {
    let gia = |usd: f64| {
        json!({"input_usd_moi_trieu": usd, "output_usd_moi_trieu": 0.0,
        "don_vi": "USD mỗi 1 triệu ký tự", "nguon": "https://cloud.google.com/text-to-speech/pricing",
        "ngay_kiem_tra": "2026-12-11", "trang_thai_gia": "THAM_KHAO_CHUA_DOI_CHIEU_TRANG_GIA_CHINH_THUC",
        "da_xac_minh": false})
    };
    json!({
        "mo_ta": "Google Cloud Text-to-Speech - lồng tiếng tiếng Việt (bước 6). Tính tiền theo ký tự; app tính theo giá niêm yết, không trừ phần miễn phí hằng tháng.",
        "trang_thai_adapter": "DA_VIET_CHUA_CHAY_THAT",
        "co_phi": true,
        "bien_moi_truong_key": "GOOGLE_TTS_API_KEY",
        "noi_lay_key": "https://console.cloud.google.com/apis/credentials",
        "timeout_giay": 120,
        "bang_gia": {"standard": gia(4.0), "wavenet": gia(4.0), "neural2": gia(16.0), "chirp3-hd": gia(30.0)}
    })
}

/// Loại giọng (khóa trong bảng giá) suy ra từ tên giọng, vd. `vi-VN-Wavenet-A` -> `wavenet`.
pub fn loai_giong(ten: &str) -> KetQua<&'static str> {
    let t = ten.to_ascii_lowercase();
    let loai = [
        ("-chirp3-hd-", "chirp3-hd"),
        ("-neural2-", "neural2"),
        ("-wavenet-", "wavenet"),
        ("-standard-", "standard"),
    ]
    .into_iter()
    .find(|(dau, _)| t.contains(dau))
    .map(|(_, l)| l);
    loai.ok_or_else(|| {
        Loi::GiaChuaXacMinh(format!(
            "giọng '{ten}' không thuộc loại có giá trong bảng (Standard, Wavenet, Neural2, Chirp3-HD)"
        ))
    })
}

fn url_hop_le(u: &str) -> bool {
    u == URL_CHINH_THUC
        || u.strip_prefix("http://127.0.0.1:")
            .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

pub fn ten_bien_khoa(cfg: &CauHinh) -> String {
    cfg.nha_cung_cap["nha_cung_cap"][NCC]["bien_moi_truong_key"]
        .as_str()
        .unwrap_or("GOOGLE_TTS_API_KEY")
        .to_string()
}

pub fn co_khoa(cfg: &CauHinh) -> bool {
    cfg.doc_bi_mat(&ten_bien_khoa(cfg)).is_some()
}

pub struct GoogleTts {
    khoa: String,
    goc_url: String,
    agent: ureq::Agent,
}

impl GoogleTts {
    pub fn tu_cau_hinh(cfg: &CauHinh) -> KetQua<Self> {
        let bien = ten_bien_khoa(cfg);
        let khoa = cfg.doc_bi_mat(&bien).ok_or_else(|| {
            Loi::CauHinh(format!(
                "chưa có khóa Google TTS: đặt biến môi trường {bien} hoặc thêm dòng {bien}=... vào {}",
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
            .unwrap_or(120);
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
        })
    }
}

/// Số ký tự được tính tiền của một request (chỉ phần văn bản đọc).
pub fn so_ky_tu(request: &Value) -> u64 {
    request["input"]["text"]
        .as_str()
        .map_or(0, |s| s.chars().count() as u64)
}

fn khong_tinh_tien() -> Value {
    json!({"input_tokens": 0, "output_tokens": 0})
}

/// Phân loại phản hồi HTTP. Tách riêng để test không cần mạng.
pub fn phan_loai(ma: u16, retry_after: Option<String>, than: &str, ky_tu: u64) -> PhanHoi {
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
            let usage = json!({"input_tokens": ky_tu, "output_tokens": 0});
            match v["audioContent"].as_str().filter(|s| !s.is_empty()) {
                Some(a) => PhanHoi {
                    du_lieu: Some(json!({"audioContent": a})),
                    usage,
                    ..PhanHoi::moi(LoaiPhanHoi::ThanhCong, 200)
                },
                // Có trả 200 nghĩa là đã tổng hợp: tính tiền dù nội dung hỏng.
                None => PhanHoi {
                    usage,
                    ghi_chu: "phản hồi 200 nhưng không có audioContent".into(),
                    ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 200)
                },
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

impl BoChuyenDoi for GoogleTts {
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
        let hop_le = rq["input"]["text"].as_str().is_some_and(|s| !s.is_empty())
            && rq["voice"].is_object()
            && rq["audioConfig"].is_object()
            && rq["model"] == yc["model"];
        if !hop_le {
            return Ok(PhanHoi {
                usage: khong_tinh_tien(),
                ghi_chu: "payload thiếu input/voice/audioConfig hoặc loại giọng không khớp job"
                    .into(),
                ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 0)
            });
        }
        // Chỉ gửi các trường API nhận; `model` là khóa bảng giá nội bộ, Google không biết trường này.
        let than =
            json!({"input": rq["input"], "voice": rq["voice"], "audioConfig": rq["audioConfig"]});
        let mut tl = self
            .agent
            .post(format!("{}/v1/text:synthesize", self.goc_url))
            .header("x-goog-api-key", &self.khoa)
            .header("content-type", "application/json; charset=utf-8")
            .send(than.to_string())
            .map_err(|e| LoiGui::KhongRo(format!("lỗi mạng khi gọi Google TTS: {e}")))?;
        let ma = tl.status().as_u16();
        let retry_after = tl
            .headers()
            .get("retry-after")
            .and_then(|h| h.to_str().ok())
            .map(String::from);
        let noi_dung = tl
            .body_mut()
            .with_config()
            .limit(50 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| LoiGui::KhongRo(format!("đọc phản hồi Google TTS lỗi: {e}")))?;
        Ok(phan_loai(ma, retry_after, &noi_dung, so_ky_tu(rq)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loai_giong_theo_ten() {
        assert_eq!(loai_giong("vi-VN-Wavenet-A").unwrap(), "wavenet");
        assert_eq!(loai_giong("vi-VN-Standard-D").unwrap(), "standard");
        assert_eq!(loai_giong("vi-VN-Neural2-A").unwrap(), "neural2");
        assert_eq!(loai_giong("vi-VN-Chirp3-HD-Achernar").unwrap(), "chirp3-hd");
        assert!(loai_giong("vi-VN-Studio-X").is_err());
        assert!(loai_giong("").is_err());
    }

    #[test]
    fn chi_nhan_url_google_hoac_may_cuc_bo() {
        assert!(url_hop_le(URL_CHINH_THUC));
        assert!(url_hop_le("http://127.0.0.1:9"));
        assert!(!url_hop_le("https://texttospeech.googleapis.com.evil.io"));
        assert!(!url_hop_le("http://127.0.0.1:80@evil.io"));
    }

    #[test]
    fn phan_loai_ma_http() {
        let ph = phan_loai(200, None, r#"{"audioContent":"AAAA"}"#, 12);
        assert_eq!(ph.loai, LoaiPhanHoi::ThanhCong);
        assert_eq!(ph.usage, json!({"input_tokens": 12, "output_tokens": 0}));
        assert_eq!(ph.du_lieu.unwrap()["audioContent"], "AAAA");
        let ph = phan_loai(200, None, "{}", 12);
        assert_eq!(ph.loai, LoaiPhanHoi::LoiNoiDung);
        assert_eq!(ph.usage["input_tokens"], 12);
        let ph = phan_loai(403, None, r#"{"error":{"message":"API not enabled"}}"#, 12);
        assert_eq!(ph.loai, LoaiPhanHoi::LoiCauHinh);
        assert_eq!(ph.ghi_chu, "API not enabled");
        assert_eq!(ph.usage["input_tokens"], 0);
        assert_eq!(phan_loai(400, None, "", 5).loai, LoaiPhanHoi::LoiNoiDung);
        let ph = phan_loai(429, Some("3".into()), "", 5);
        assert_eq!(
            (ph.loai, ph.retry_after.as_deref()),
            (LoaiPhanHoi::TuChoi429, Some("3"))
        );
        let ph = phan_loai(503, None, "", 5);
        assert_eq!(ph.loai, LoaiPhanHoi::LoiMayChu);
        assert_eq!(ph.usage, json!({}));
    }

    #[test]
    fn dem_ky_tu_tieng_viet() {
        let rq = json!({"input": {"text": "Tô Bình"}});
        assert_eq!(so_ky_tu(&rq), 7);
    }
}
