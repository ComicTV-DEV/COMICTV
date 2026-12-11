//! Giao diện chung cho mọi nhà cung cấp AI/dịch vụ ngoài + bộ chuyển đổi GIẢ LẬP (không mạng, 0 đồng).

use crate::doi_soat::{KetQuaDoiSoat, PRESENT, danh_gia_vang_mat};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaiPhanHoi {
    ThanhCong,
    TuChoi429,
    LoiNoiDung,
    LoiCauHinh,
    LoiMayChu,
    TuChoiAnToan,
}

#[derive(Debug, Clone)]
pub struct PhanHoi {
    pub loai: LoaiPhanHoi,
    pub du_lieu: Option<Value>,
    pub usage: Value,
    pub retry_after: Option<String>,
    pub ma_http: Option<u16>,
    pub ma_yeu_cau: Option<String>,
    pub ghi_chu: String,
}

impl PhanHoi {
    pub fn moi(loai: LoaiPhanHoi, ma_http: u16) -> Self {
        Self {
            loai,
            du_lieu: None,
            usage: json!({}),
            retry_after: None,
            ma_http: Some(ma_http),
            ma_yeu_cau: None,
            ghi_chu: String::new(),
        }
    }
}

/// Lỗi khi gửi. `KhongRo`: request có thể ĐÃ được nhận (timeout sau gửi) -> không được gửi lại mù.
#[derive(Debug)]
pub enum LoiGui {
    KhongRo(String),
}

pub trait BoChuyenDoi: Send + Sync {
    fn ten(&self) -> &str;
    fn la_gia_lap(&self) -> bool;
    fn co_phi(&self) -> bool;
    fn gui(&self, yeu_cau: &Value) -> Result<PhanHoi, LoiGui>;
    fn tra_cuu(&self, _yeu_cau: &Value) -> KetQuaDoiSoat {
        KetQuaDoiSoat::khong_ro(format!("{} không có API tra cứu có thẩm quyền", self.ten()))
    }
}

pub const NGUON_THAM_QUYEN_GIA_LAP: &str = "gia_lap_tra_cuu";

type HamPhanHoi = Box<dyn Fn(&Value) -> Value + Send + Sync>;

/// Kịch bản gửi: thanh_cong | het_gio_sau_gui | 429 | 429_khong_header | 500 | 400 | 401 | tu_choi_an_toan.
/// Kịch bản tra cứu: PRESENT | ABSENT_FINAL | ABSENT_YEU | UNKNOWN.
pub struct GiaLap {
    ham: HamPhanHoi,
    kich_ban_gui: Mutex<VecDeque<String>>,
    kich_ban_tra_cuu: Mutex<VecDeque<String>>,
    pub so_lan_gui: Mutex<usize>,
}

impl GiaLap {
    pub fn new(ham: impl Fn(&Value) -> Value + Send + Sync + 'static) -> Self {
        Self {
            ham: Box::new(ham),
            kich_ban_gui: Mutex::default(),
            kich_ban_tra_cuu: Mutex::default(),
            so_lan_gui: Mutex::new(0),
        }
    }
    pub fn mac_dinh() -> Self {
        Self::new(|yc| json!({"gia_lap": true, "job_id": yc["job_id"]}))
    }
    pub fn voi_kich_ban(self, gui: &[&str], tra_cuu: &[&str]) -> Self {
        *self.kich_ban_gui.lock().expect("khóa") = gui.iter().map(|s| s.to_string()).collect();
        *self.kich_ban_tra_cuu.lock().expect("khóa") =
            tra_cuu.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn dem_gui(&self) -> usize {
        *self.so_lan_gui.lock().expect("khóa")
    }
}

impl BoChuyenDoi for GiaLap {
    fn ten(&self) -> &str {
        "gia_lap"
    }
    fn la_gia_lap(&self) -> bool {
        true
    }
    fn co_phi(&self) -> bool {
        false
    }
    fn gui(&self, yc: &Value) -> Result<PhanHoi, LoiGui> {
        let n = {
            let mut d = self.so_lan_gui.lock().expect("khóa");
            *d += 1;
            *d
        };
        let kb = self
            .kich_ban_gui
            .lock()
            .expect("khóa")
            .pop_front()
            .unwrap_or_else(|| "thanh_cong".into());
        let ma = format!("gl_{}_{n}", yc["job_id"].as_str().unwrap_or(""));
        let mut ph = match kb.as_str() {
            "thanh_cong" => {
                let mut p = PhanHoi::moi(LoaiPhanHoi::ThanhCong, 200);
                p.du_lieu = Some((self.ham)(yc));
                p.usage = json!({"input_tokens": 0, "output_tokens": 0});
                p
            }
            "het_gio_sau_gui" => {
                return Err(LoiGui::KhongRo(
                    "giả lập: hết giờ sau khi đã gửi request".into(),
                ));
            }
            "429" => PhanHoi {
                retry_after: Some("30".into()),
                ..PhanHoi::moi(LoaiPhanHoi::TuChoi429, 429)
            },
            "429_0" => PhanHoi {
                retry_after: Some("0".into()),
                ..PhanHoi::moi(LoaiPhanHoi::TuChoi429, 429)
            },
            "429_khong_header" => PhanHoi::moi(LoaiPhanHoi::TuChoi429, 429),
            "500" => PhanHoi::moi(LoaiPhanHoi::LoiMayChu, 500),
            "400" => PhanHoi {
                ghi_chu: "giả lập request sai".into(),
                ..PhanHoi::moi(LoaiPhanHoi::LoiNoiDung, 400)
            },
            "401" => PhanHoi {
                ghi_chu: "giả lập key sai".into(),
                ..PhanHoi::moi(LoaiPhanHoi::LoiCauHinh, 401)
            },
            "tu_choi_an_toan" => PhanHoi::moi(LoaiPhanHoi::TuChoiAnToan, 200),
            x => return Err(LoiGui::KhongRo(format!("kịch bản giả lập lạ: {x}"))),
        };
        ph.ma_yeu_cau = Some(ma);
        Ok(ph)
    }
    fn tra_cuu(&self, yc: &Value) -> KetQuaDoiSoat {
        let kb = self
            .kich_ban_tra_cuu
            .lock()
            .expect("khóa")
            .pop_front()
            .unwrap_or_else(|| "UNKNOWN".into());
        match kb.as_str() {
            "PRESENT" => KetQuaDoiSoat {
                trang_thai: PRESENT,
                phan_hoi: Some((self.ham)(yc)),
                bang_chung: json!({"nguon_tham_quyen": NGUON_THAM_QUYEN_GIA_LAP}),
                ghi_chu: String::new(),
            },
            "ABSENT_FINAL" | "ABSENT_YEU" => {
                let bc = json!({"nguon_tham_quyen": NGUON_THAM_QUYEN_GIA_LAP,
                    "ma_tham_chieu_ben_vung": format!("gl_tra_cuu_{}", yc["job_id"].as_str().unwrap_or("")),
                    "loai_tru_chap_nhan_muon": kb == "ABSENT_FINAL"});
                let (tt, thieu) = danh_gia_vang_mat(&bc, &[NGUON_THAM_QUYEN_GIA_LAP]);
                KetQuaDoiSoat {
                    trang_thai: tt,
                    phan_hoi: None,
                    bang_chung: bc,
                    ghi_chu: thieu.join("; "),
                }
            }
            _ => KetQuaDoiSoat::khong_ro("giả lập: không xác định"),
        }
    }
}
