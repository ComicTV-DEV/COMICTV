//! Meshy (giai đoạn 4): tạo mô hình 3D nhân vật từ ảnh tham chiếu (REST v2 `image-to-3d`), rồi gắn xương
//! tự động (`rigging`) để animatic có nhân vật thật, có xương, có động tác đi bộ.
//!
//! Chạy bất đồng bộ như Kling: gửi việc, hỏi lại tới khi xong, rồi tải tệp GLB. Cả chuỗi nằm trong một lần
//! `gui()`; đã tạo việc mà hết giờ chờ hoặc tải lỗi thì trả "không rõ kết quả", để bộ điều phối KHÔNG gửi lại
//! mù (tránh trả tiền hai lần). Gắn xương hỏng (mô hình không phải người/thú bốn chân) thì vẫn giữ mô hình.
//!
//! Giá: Meshy tính bằng credit. API image-to-3d: 30 credit/mô hình có texture 2K (meshy-7.5/7.1/6), 15 credit
//! (meshy-6-lite), theo https://docs.meshy.ai/api/pricing (đọc 16/12/2026); gắn xương ~5 credit (ví dụ trong
//! https://docs.meshy.ai/api/v2/rigging.md, chưa có bảng giá chính thức). 1 credit ~ 0,02 USD (gói Pro 20 USD
//! / 1.000 credit, theo bên thứ ba 3daistudio.com, kiểm 1/11/2026). Phải đối chiếu trước khi xác minh.
//! Bảng giá dùng khuôn token: `input_usd_moi_trieu` = USD mỗi 1 triệu CREDIT; usage `input_tokens` = số credit.
//!
//! Khóa API (`MESHY_API_KEY`) chỉ gửi trong header `Authorization: Bearer` tới api.meshy.ai, không theo chuyển
//! hướng. Tệp GLB tải bằng kết nối riêng KHÔNG mang khóa, chỉ qua https.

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

pub const NCC: &str = "meshy";
pub const URL_CHINH_THUC: &str = "https://api.meshy.ai";
pub const MODEL_MAC_DINH: &str = "meshy-7.5";
pub(crate) const BIEN_URL_TEST: &str = "NOVELSTUDIO_MESHY_URL";
const BIEN_NHIP_TEST: &str = "NOVELSTUDIO_MESHY_NHIP_MS";
const GLB_TOI_DA_BYTE: u64 = 300 * 1024 * 1024;
/// Credit ước tính cho phần gắn xương (cận trên).
pub const CREDIT_GAN_XUONG: u64 = 5;

pub fn muc_cau_hinh_mac_dinh() -> Value {
    let gia = |credit: u64| {
        json!({"input_usd_moi_trieu": 0.02 * 1e6, "output_usd_moi_trieu": 0.0,
        "credit_moi_mo_hinh": credit,
        "don_vi": "USD mỗi 1 triệu credit Meshy (1 credit ~ 0,02 USD); mỗi mô hình tốn credit_moi_mo_hinh, gắn xương thêm 5",
        "nguon": "https://docs.meshy.ai/api/pricing (credit) + 3daistudio.com (gói Pro 20 USD/1.000 credit, bên thứ ba)",
        "ngay_kiem_tra": "2026-12-16", "trang_thai_gia": "THAM_KHAO_CHUA_DOI_CHIEU_TRANG_GIA_CHINH_THUC",
        "da_xac_minh": false})
    };
    json!({
        "mo_ta": "Meshy: tạo mô hình 3D nhân vật (.glb) từ ảnh tham chiếu và gắn xương tự động cho animatic 3D.",
        "trang_thai_adapter": "DA_VIET_CHUA_CHAY_THAT",
        "co_phi": true,
        "bien_moi_truong_key": "MESHY_API_KEY",
        "noi_lay_key": "https://www.meshy.ai/settings/api",
        "timeout_giay": 1800,
        "bang_gia": {"meshy-7.5": gia(30), "meshy-6": gia(30), "meshy-6-lite": gia(15)}
    })
}

pub(crate) fn url_hop_le(u: &str) -> bool {
    u == URL_CHINH_THUC
        || u.strip_prefix("http://127.0.0.1:")
            .is_some_and(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Tên model hợp lệ (chữ thường, số, dấu chấm, gạch ngang) để ghép vào request.
pub fn model_hop_le(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 40
        && m.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
}

pub fn ten_bien_khoa(cfg: &CauHinh) -> String {
    cfg.nha_cung_cap["nha_cung_cap"][NCC]["bien_moi_truong_key"]
        .as_str()
        .unwrap_or("MESHY_API_KEY")
        .to_string()
}

pub fn co_khoa(cfg: &CauHinh) -> bool {
    cfg.doc_bi_mat(&ten_bien_khoa(cfg)).is_some()
}

/// Model texture đi kèm model hình khối (v2 bắt buộc khi có texture).
fn model_texture(ai_model: &str) -> &'static str {
    if ai_model == "meshy-6-lite" {
        "meshy-6-lite"
    } else {
        "meshy-7"
    }
}

pub struct Meshy {
    khoa: String,
    goc_url: String,
    thu_muc: PathBuf,
    agent: ureq::Agent,
    agent_tai: ureq::Agent,
    het_gio: Duration,
    nhip: Duration,
}

impl Meshy {
    pub fn tu_cau_hinh(cfg: &CauHinh, thu_muc_du_an: PathBuf) -> KetQua<Self> {
        let bien = ten_bien_khoa(cfg);
        let khoa = cfg.doc_bi_mat(&bien).ok_or_else(|| {
            Loi::CauHinh(format!(
                "chưa có khóa Meshy: dán khóa ở trang Kết nối API (lưu vào {}) hoặc đặt biến môi trường {bien}",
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
            .unwrap_or(1800);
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
                .timeout_global(Some(Duration::from_secs(180)));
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
            agent_tai: tao(5),
            het_gio: Duration::from_secs(giay),
            nhip: Duration::from_millis(nhip),
        })
    }

    /// Ảnh nguồn dạng data URI, đúng tệp đã ghi trong request (kiểm sha256).
    fn doc_anh(&self, rq: &Value) -> Result<String, String> {
        let rel = rq["anh"].as_str().ok_or("thiếu đường dẫn ảnh")?;
        let p = giai_quyet(&self.thu_muc, rel, true).map_err(|e| e.to_string())?;
        let b = std::fs::read(&p).map_err(|e| format!("không đọc được ảnh {rel}: {e}"))?;
        if Some(sha256_bytes(&b).as_str()) != rq["anh_sha256"].as_str() {
            return Err(format!(
                "ảnh {rel} đã đổi sau khi tạo việc: bấm tạo mô hình lại"
            ));
        }
        let mime = crate::claude::mime_anh(&b).ok_or("ảnh phải là PNG, JPEG hoặc WebP")?;
        Ok(format!("data:{mime};base64,{}", B64.encode(b)))
    }

    fn post(&self, duong: &str, than: &Value) -> Result<(u16, Option<String>, String), String> {
        let mut tl = self
            .agent
            .post(format!("{}{duong}", self.goc_url))
            .header("authorization", &format!("Bearer {}", self.khoa))
            .header("content-type", "application/json; charset=utf-8")
            .send(than.to_string())
            .map_err(|e| e.to_string())?;
        let ma = tl.status().as_u16();
        let ra = tl
            .headers()
            .get("retry-after")
            .and_then(|h| h.to_str().ok())
            .map(String::from);
        let noi_dung = tl.body_mut().read_to_string().map_err(|e| e.to_string())?;
        Ok((ma, ra, noi_dung))
    }

    fn hoi(&self, id: &str) -> Result<Value, String> {
        let mut tl = self
            .agent
            .get(format!("{}/openapi/v2/tasks/{id}", self.goc_url))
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

    /// Hỏi tới khi việc kết thúc. Ok(task) khi SUCCEEDED; Err(Some(task)) khi Meshy báo hỏng; Err(None) hết giờ.
    fn cho(&self, id: &str, bat_dau: Instant) -> Result<Value, (Option<Value>, String)> {
        let mut loi_cuoi = String::new();
        loop {
            std::thread::sleep(self.nhip);
            match self.hoi(id) {
                Ok(v) => match v["status"].as_str().unwrap_or("") {
                    "SUCCEEDED" => return Ok(v),
                    "FAILED" | "CANCELED" | "EXPIRED" => {
                        let ly_do = v["task_error"]["message"]
                            .as_str()
                            .unwrap_or(v["status"].as_str().unwrap_or(""))
                            .to_string();
                        return Err((Some(v), ly_do));
                    }
                    _ => {}
                },
                Err(e) => loi_cuoi = e,
            }
            if bat_dau.elapsed() >= self.het_gio {
                return Err((None, loi_cuoi));
            }
        }
    }

    fn tai(&self, url: &str) -> Result<Vec<u8>, String> {
        let hop_le = url.starts_with("https://")
            || (self.goc_url != URL_CHINH_THUC && url.starts_with(&format!("{}/", self.goc_url)));
        if !hop_le {
            return Err("đường dẫn mô hình không phải https".into());
        }
        let mut tl = self.agent_tai.get(url).call().map_err(|e| e.to_string())?;
        if tl.status().as_u16() != 200 {
            return Err(format!("HTTP {}", tl.status().as_u16()));
        }
        let b = tl
            .body_mut()
            .with_config()
            .limit(GLB_TOI_DA_BYTE)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        if !b.starts_with(b"glTF") {
            return Err("tệp tải về không phải GLB".into());
        }
        Ok(b)
    }
}

fn khong_tinh_tien() -> Value {
    json!({"input_tokens": 0, "output_tokens": 0})
}

/// Kết quả lúc GỬI việc: đã tạo việc (id), hoặc một phản hồi để trả ngay.
#[derive(Debug)]
pub enum KetQuaGui {
    DaTao(String),
    TraNgay(PhanHoi),
}

/// Phân loại phản hồi lúc GỬI việc (v2 trả 202 kèm đối tượng việc có `id`).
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
        200..=202 => match v["id"].as_str().or(v["result"].as_str()) {
            Some(id) if !id.is_empty() => KetQuaGui::DaTao(id.to_string()),
            _ => KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiMayChu, json!({}))),
        },
        429 => KetQuaGui::TraNgay(PhanHoi {
            retry_after,
            ..ph(LoaiPhanHoi::TuChoi429, khong_tinh_tien())
        }),
        // 402: hết credit -> anh nạp thêm ở trang Meshy; chưa tạo việc nên không tính tiền.
        401 | 402 | 403 | 300..=399 => {
            KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiCauHinh, khong_tinh_tien()))
        }
        400 | 404 | 413 | 422 => KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiNoiDung, khong_tinh_tien())),
        _ => KetQuaGui::TraNgay(ph(LoaiPhanHoi::LoiMayChu, json!({}))),
    }
}

/// Credit Meshy báo đã dùng, không có thì lấy ước tính (cận trên).
fn credit(v: &Value, uoc: u64) -> u64 {
    v["consumed_credits"].as_u64().unwrap_or(uoc)
}

impl BoChuyenDoi for Meshy {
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
        let model = rq["model"].as_str().unwrap_or("");
        let uoc_mo_hinh = rq["credit_mo_hinh"].as_u64().unwrap_or(30);
        if !model_hop_le(model) || rq["model"] != yc["model"] {
            return sai("payload sai model".into());
        }
        let anh = match self.doc_anh(rq) {
            Ok(a) => a,
            Err(e) => return sai(e),
        };
        let than = json!({"image_url": anh, "ai_model": model, "should_texture": true,
            "texture_model": model_texture(model), "target_formats": ["glb"], "pose_mode": "a-pose",
            "should_remesh": true, "target_polycount": 30000, "texture_resolution": "2k"});
        let (ma, ra, noi_dung) = self
            .post("/openapi/v2/image-to-3d", &than)
            .map_err(|e| LoiGui::KhongRo(format!("lỗi mạng khi gửi việc Meshy: {e}")))?;
        let id = match phan_loai_gui(ma, ra, &noi_dung) {
            KetQuaGui::DaTao(id) => id,
            KetQuaGui::TraNgay(ph) => return Ok(ph),
        };

        // Đã tạo việc (đã tính tiền). Từ đây lỗi mạng/hết giờ là "không rõ kết quả": không gửi lại mù.
        let bat_dau = Instant::now();
        let mo_hinh = match self.cho(&id, bat_dau) {
            Ok(v) => v,
            Err((Some(v), ly_do)) => {
                return Ok(PhanHoi {
                    usage: json!({"input_tokens": credit(&v, 0), "output_tokens": 0}),
                    ghi_chu: format!("Meshy báo việc {id} hỏng: {ly_do}"),
                    ma_yeu_cau: Some(id),
                    ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 200)
                });
            }
            Err((None, loi)) => {
                return Err(LoiGui::KhongRo(format!(
                    "đã gửi việc Meshy {id} nhưng chưa xong sau {} giây (lỗi gần nhất: {loi}); xem ở trang Meshy trước khi chạy lại",
                    self.het_gio.as_secs()
                )));
            }
        };
        let mut so_credit = credit(&mo_hinh, uoc_mo_hinh);
        let url = mo_hinh["output"]["model_urls"]["glb"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let glb = self.tai(&url).map_err(|e| {
            LoiGui::KhongRo(format!("Meshy xong việc {id} nhưng tải mô hình lỗi: {e}"))
        })?;
        let mut du_lieu = json!({"task_id": id, "glb": B64.encode(&glb)});

        // Gắn xương (người hai chân hoặc thú bốn chân). Hỏng thì giữ mô hình chưa có xương, ghi lý do.
        if let Some(loai) = rq["gan_xuong"].as_str().filter(|l| *l != "khong") {
            let cao = rq["chieu_cao_cm"].as_u64().unwrap_or(170).clamp(30, 400);
            let mut than = json!({"input_task_id": id, "animation_type": loai});
            if loai == "biped" {
                than["height_meters"] = json!(cao as f64 / 100.0);
            }
            match self.post("/openapi/v2/rigging", &than) {
                Ok((ma, ra, nd)) => match phan_loai_gui(ma, ra, &nd) {
                    KetQuaGui::DaTao(rid) => {
                        du_lieu["rig_task_id"] = json!(rid);
                        match self.cho(&rid, Instant::now()) {
                            Ok(v) => {
                                so_credit += credit(&v, CREDIT_GAN_XUONG);
                                let o = &v["output"];
                                for (k, u) in [
                                    ("glb_xuong", &o["rigged_character_glb_url"]),
                                    ("glb_di_bo", &o["basic_animations"]["walking_glb_url"]),
                                ] {
                                    match u.as_str().filter(|s| !s.is_empty()).map(|u| self.tai(u))
                                    {
                                        Some(Ok(b)) => du_lieu[k] = json!(B64.encode(b)),
                                        Some(Err(e)) => {
                                            du_lieu["ghi_chu_xuong"] =
                                                json!(format!("tải tệp có xương lỗi: {e}"))
                                        }
                                        None => {}
                                    }
                                }
                            }
                            Err((v, ly_do)) => {
                                so_credit += v.map_or(CREDIT_GAN_XUONG, |v| credit(&v, 0));
                                du_lieu["ghi_chu_xuong"] =
                                    json!(format!("gắn xương không được: {ly_do}"));
                            }
                        }
                    }
                    KetQuaGui::TraNgay(ph) => {
                        du_lieu["ghi_chu_xuong"] =
                            json!(format!("Meshy không nhận gắn xương: {}", ph.ghi_chu));
                    }
                },
                Err(e) => {
                    // Không rõ đã tạo việc gắn xương chưa: tính cận trên.
                    so_credit += CREDIT_GAN_XUONG;
                    du_lieu["ghi_chu_xuong"] = json!(format!("lỗi mạng khi gửi gắn xương: {e}"));
                }
            }
        }
        Ok(PhanHoi {
            du_lieu: Some(du_lieu),
            usage: json!({"input_tokens": so_credit, "output_tokens": 0}),
            ma_yeu_cau: Some(id),
            ..PhanHoi::moi(LoaiPhanHoi::ThanhCong, 200)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chi_nhan_url_meshy_hoac_may_cuc_bo() {
        assert!(url_hop_le(URL_CHINH_THUC));
        assert!(url_hop_le("http://127.0.0.1:9"));
        assert!(!url_hop_le("https://api.meshy.ai.evil.io"));
        assert!(model_hop_le("meshy-7.5"));
        assert!(!model_hop_le("../x"));
    }

    #[test]
    fn phan_loai_luc_gui() {
        assert!(matches!(
            phan_loai_gui(202, None, r#"{"id":"t1","status":"PENDING"}"#),
            KetQuaGui::DaTao(id) if id == "t1"
        ));
        let tra = |k: KetQuaGui| match k {
            KetQuaGui::TraNgay(ph) => ph,
            KetQuaGui::DaTao(id) => panic!("không mong tạo việc {id}"),
        };
        let ph = tra(phan_loai_gui(
            402,
            None,
            r#"{"message":"Insufficient credits"}"#,
        ));
        assert_eq!(ph.loai, LoaiPhanHoi::LoiCauHinh);
        assert_eq!(ph.usage["input_tokens"], 0);
        let ph = tra(phan_loai_gui(400, None, r#"{"message":"bad image"}"#));
        assert_eq!(
            (ph.loai, ph.ghi_chu.as_str()),
            (LoaiPhanHoi::LoiNoiDung, "bad image")
        );
        let ph = tra(phan_loai_gui(429, Some("3".into()), ""));
        assert_eq!(ph.retry_after.as_deref(), Some("3"));
        assert_eq!(
            tra(phan_loai_gui(503, None, "")).loai,
            LoaiPhanHoi::LoiMayChu
        );
    }
}
