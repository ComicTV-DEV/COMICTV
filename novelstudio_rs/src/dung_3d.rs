//! Bộ nối Blender (giai đoạn 2): từ shot list (khối `dien_anh`) + 7 Bible -> cảnh 3D khối thay thế,
//! đặt máy đúng cỡ cảnh / tiêu cự / góc / chuyển động, ánh sáng theo kiểu sáng + nhiệt màu, rồi render
//! animatic bằng Blender chạy nền (`blender -b -P`), như FFmpeg.
//!
//! Chia việc:
//! - Rust (tệp này) tính MỌI quyết định: khoảng cách máy suy từ cỡ cảnh và tiêu cự (khung dọc cần thấy
//!   bao nhiêu mét), phía máy theo trục hành động (luật 180 độ), độ cao máy theo góc, các khóa chuyển động,
//!   vị trí/màu/năng lượng đèn, màu nhân vật theo Character Bible, độ sâu trường ảnh. Kết quả là
//!   `canh_3d.json` đọc được, kiểm được bằng test, không cần Blender.
//! - `blender/dung_canh.py` chỉ dựng đúng những gì JSON ghi (Blender chỉ có API Python).
//!
//! Đây là ANIMATIC: nhân vật là khối (thân + đầu + mũi chỉ hướng nhìn), chưa phải nhân vật 3D thật.
//! Vì vậy video dùng animatic luôn bị gắn nhãn giả lập và cổng xuất bản chặn (giai đoạn 3 thay khối
//! bằng nhân vật có rig).

use crate::bible_phim;
use crate::cau_hinh::CauHinh;
use crate::du_an::DuAn;
use crate::dung_phim::{CongCu, font_filter, tim_font};
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{TAP, doc_shots};
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, json_on_dinh, sha256_bytes};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::time::Duration;

pub const THU_MUC: &str = "12_dung_phim_va_render/animatic_3d";
pub const REL_KE_HOACH: &str = "12_dung_phim_va_render/animatic_3d/tap01_canh_3d.json";
pub const REL_KET_QUA: &str = "12_dung_phim_va_render/animatic_3d/tap01_animatic.json";
/// Nhãn nguồn của hình khi dùng animatic (khác "gemini_anh" nên cổng xuất bản chặn).
pub const NGUON: &str = "blender_animatic";

const KICH_BAN_BLENDER: &str = include_str!("blender/dung_canh.py");
/// Bề ngang cảm biến (mm), chuẩn full-frame: tiêu cự trong kịch bản là tương đương full-frame.
const CAM_BIEN_MM: f64 = 36.0;
const CAO_MAC_DINH_M: f64 = 1.7;

type V3 = [f64; 3];

fn cong(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn tru(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn nhan(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dai(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
/// Làm tròn 4 số lẻ: kế hoạch ổn định giữa các lần chạy (mã băm shot không nhảy vì sai số).
fn r4(x: f64) -> f64 {
    (x * 1e4).round() / 1e4
}
fn v(a: V3) -> Value {
    json!([r4(a[0]), r4(a[1]), r4(a[2])])
}

// ------------------------------------------------------------------ cấu hình render

#[derive(Debug, Clone)]
pub struct KhungRender {
    pub rong: u64,
    pub cao: u64,
    pub fps: u64,
    pub dong_co: String,
    pub mau: u64,
    /// Thiết bị render Cycles: "CPU" hoặc "GPU" (tự chọn OPTIX/CUDA/HIP/ONEAPI/METAL, không có thì quay về CPU).
    /// Không nằm trong mã băm vì không đổi nội dung hình.
    pub thiet_bi: String,
}

/// `phim3d.{rong, cao, dong_co, mau}` trong cau_hinh.json; fps theo `media.fps` như bản dựng 2D.
/// Mặc định 1280x720, EEVEE, 16 mẫu: animatic xem nhanh, không phải bản cuối.
pub fn khung_render(cfg: &CauHinh) -> KhungRender {
    let c = &cfg.chung["phim3d"];
    let so = |k: &str, md: u64, lo: u64, hi: u64| c[k].as_u64().unwrap_or(md).clamp(lo, hi);
    let dong_co = match c["dong_co"].as_str().unwrap_or("BLENDER_EEVEE") {
        "CYCLES" => "CYCLES",
        "BLENDER_WORKBENCH" => "BLENDER_WORKBENCH",
        _ => "BLENDER_EEVEE",
    };
    let rong = so("rong", 1280, 64, 3840) & !1;
    KhungRender {
        // Chẵn để libx264 yuv420p nhận; thiếu chiều cao thì theo khung 16:9.
        rong,
        cao: so("cao", rong * 9 / 16, 36, 2160) & !1,
        fps: cfg.chung["media"]["fps"]
            .as_u64()
            .unwrap_or(24)
            .clamp(1, 60),
        dong_co: dong_co.into(),
        mau: so("mau", 16, 1, 512),
        thiet_bi: match c["thiet_bi"]
            .as_str()
            .unwrap_or("CPU")
            .to_uppercase()
            .as_str()
        {
            "GPU" | "TU_DONG" | "AUTO" => "GPU".into(),
            _ => "CPU".into(),
        },
    }
}

/// Bật dùng animatic 3D trong bước Dựng phim: `wf7.dung_3d = true`.
pub fn bat(cfg: &CauHinh) -> bool {
    cfg.chung["wf7"]["dung_3d"] == true
}

// ------------------------------------------------------------------ màu

/// Nhiệt màu (K) -> RGB 0..1 (xấp xỉ Tanner Helland, đủ cho ánh sáng animatic).
pub fn mau_nhiet(k: f64) -> V3 {
    let t = k.clamp(1000.0, 40000.0) / 100.0;
    let r = if t <= 66.0 {
        255.0
    } else {
        329.698_727_446 * (t - 60.0).powf(-0.133_204_759_2)
    };
    let g = if t <= 66.0 {
        99.470_802_586_1 * t.ln() - 161.119_568_166_1
    } else {
        288.122_169_528_3 * (t - 60.0).powf(-0.075_514_849_2)
    };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7
    };
    [r, g, b].map(|x| r4((x / 255.0).clamp(0.0, 1.0)))
}

/// "#RRGGBB" -> RGB tuyến tính (Blender dùng màu tuyến tính).
fn hex(s: &str) -> Option<V3> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let k = |i: usize| {
        u8::from_str_radix(&s[i..i + 2], 16)
            .ok()
            .map(|x| x as f64 / 255.0)
    };
    let tt = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Some([tt(k(0)?), tt(k(2)?), tt(k(4)?)].map(r4))
}

/// Mã màu đầu tiên đọc được trong một trường (chuỗi "#..", hoặc mảng chuỗi).
fn mau_trong(v: &Value) -> Option<V3> {
    match v {
        Value::String(s) => s.split([',', ' ', ';']).find_map(hex),
        Value::Array(a) => a.iter().find_map(mau_trong),
        _ => None,
    }
}

/// Số giả ngẫu nhiên ổn định theo tên (để cùng tên luôn cùng màu, cùng bố trí phông).
fn hat(ten: &str, i: u64) -> f64 {
    let h = sha256_bytes(format!("{ten}#{i}").as_bytes());
    u64::from_str_radix(&h[..12], 16).unwrap_or(0) as f64 / (1u64 << 48) as f64
}

/// Màu khi Bible chưa có màu nhận diện: sắc độ theo tên, đủ đậm để phân biệt nhân vật.
fn mau_theo_ten(ten: &str) -> V3 {
    let h = hat(ten, 0) * 6.0;
    let x = 1.0 - ((h % 2.0) - 1.0).abs();
    let (r, g, b) = match h as u64 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    [r, g, b].map(|c| r4(0.08 + 0.6 * c))
}

// ------------------------------------------------------------------ bố cục máy

/// Khung dọc (mét) cần thấy và độ cao điểm nhìn (tỷ lệ chiều cao nhân vật) theo cỡ cảnh.
pub fn khung_doc_m(co_canh: &str, cao: f64) -> (f64, f64) {
    match co_canh {
        "EWS" => (60.0, 0.5),
        "WS" => (14.0, 0.5),
        "FS" => (cao * 1.3, 0.5),
        "MS" => (cao * 0.65, 0.7),
        "MCU" => (cao * 0.42, 0.8),
        "CU" => (cao * 0.25, 0.89),
        "ECU" => (cao * 0.1, 0.89),
        "OTS" => (cao * 0.55, 0.85),
        "POV" => (cao * 1.2, 0.6),
        _ => (cao * 0.65, 0.7),
    }
}

/// Khoảng cách máy -> chủ thể để khung dọc thấy `khung_m` mét với tiêu cự `f` (mm), khung rong x cao.
pub fn khoang_cach(khung_m: f64, f: f64, rong: u64, cao: u64) -> f64 {
    let cam_bien_doc = CAM_BIEN_MM * cao as f64 / rong as f64;
    khung_m * f / cam_bien_doc
}

/// Góc ngẩng của máy (độ, dương = máy cao nhìn xuống) và độ nghiêng (dutch, rad) theo góc máy.
fn goc(goc_may: &str) -> (f64, f64) {
    match goc_may {
        "cao" => (30.0, 0.0),
        "thap" => (-15.0, 0.0),
        "chim_bay" => (80.0, 0.0),
        "sat_dat" => (-25.0, 0.0),
        "nghieng" => (0.0, 15f64.to_radians()),
        _ => (0.0, 0.0),
    }
}

#[derive(Clone, Copy)]
struct TrangThaiMay {
    vi_tri: V3,
    nhin: V3,
    ong_kinh: f64,
}

fn khoa(khung: u64, m: TrangThaiMay, nghieng: f64) -> Value {
    json!({"khung": khung, "vi_tri": v(m.vi_tri), "nhin": v(m.nhin),
        "ong_kinh_mm": r4(m.ong_kinh), "nghieng_rad": r4(nghieng)})
}

/// Xoay điểm p quanh trục đứng qua tâm c một góc a (rad).
fn xoay_z(p: V3, c: V3, a: f64) -> V3 {
    let (s, co) = a.sin_cos();
    let d = tru(p, c);
    [
        c[0] + d[0] * co - d[1] * s,
        c[1] + d[0] * s + d[1] * co,
        p[2],
    ]
}

/// Khóa máy theo chuyển động (khung 1 -> khung cuối). `phai`: vector "phải màn hình"; `chieu`: hướng
/// trục hành động trên màn hình (+1 trái sang phải).
fn khoa_chuyen_dong(
    cd: &str,
    a: TrangThaiMay,
    n: u64,
    phai: V3,
    chieu: f64,
    rong_khung: f64,
    nghieng: f64,
) -> (Vec<Value>, V3) {
    let d = dai(tru(a.nhin, a.vi_tri));
    let mut b = a;
    let mut dich_nv = [0.0; 3];
    match cd {
        "pan_trai" => b.nhin = cong(a.nhin, nhan(phai, -d * 15f64.to_radians().tan())),
        "pan_phai" => b.nhin = cong(a.nhin, nhan(phai, d * 15f64.to_radians().tan())),
        "tilt_len" => b.nhin[2] += d * 10f64.to_radians().tan(),
        "tilt_xuong" => b.nhin[2] -= d * 10f64.to_radians().tan(),
        "dolly_vao" => b.vi_tri = cong(a.vi_tri, nhan(tru(a.nhin, a.vi_tri), 0.3)),
        "dolly_ra" => b.vi_tri = cong(a.vi_tri, nhan(tru(a.nhin, a.vi_tri), -0.3)),
        "truck_trai" | "truck_phai" => {
            let s = if cd == "truck_trai" { -1.0 } else { 1.0 };
            let dx = nhan(phai, s * rong_khung * 0.2);
            b.vi_tri = cong(a.vi_tri, dx);
            b.nhin = cong(a.nhin, dx);
        }
        "crane_len" => b.vi_tri[2] += (d * 0.35).max(1.0),
        "crane_xuong" => b.vi_tri[2] = (a.vi_tri[2] - (d * 0.35).max(1.0)).max(0.12),
        "tracking" => {
            dich_nv = nhan(phai, chieu * 2.0);
            b.vi_tri = cong(a.vi_tri, dich_nv);
            b.nhin = cong(a.nhin, dich_nv);
        }
        "zoom_vao" => b.ong_kinh = (a.ong_kinh * 1.5).min(300.0),
        "zoom_ra" => b.ong_kinh = (a.ong_kinh / 1.5).max(12.0),
        "vong_quanh" => {
            // Quỹ đạo cung tròn 30 độ: 5 khóa để máy đi theo cung, không cắt dây cung.
            let ds = (0..5)
                .map(|i| {
                    let t = i as f64 / 4.0;
                    let m = TrangThaiMay {
                        vi_tri: xoay_z(a.vi_tri, a.nhin, chieu * 30f64.to_radians() * t),
                        ..a
                    };
                    khoa(1 + ((n - 1) as f64 * t).round() as u64, m, nghieng)
                })
                .collect();
            return (ds, dich_nv);
        }
        _ => {}
    }
    if n <= 1 {
        return (vec![khoa(1, a, nghieng)], dich_nv);
    }
    (vec![khoa(1, a, nghieng), khoa(n, b, nghieng)], dich_nv)
}

// ------------------------------------------------------------------ ánh sáng

fn nen_troi(thoi_gian: &str) -> (V3, f64) {
    match thoi_gian {
        "binh_minh" => ([0.9, 0.62, 0.6], 0.5),
        "ngay" => ([0.45, 0.6, 0.9], 1.0),
        "hoang_hon" => ([1.0, 0.55, 0.3], 0.6),
        "dem" => ([0.02, 0.03, 0.08], 0.3),
        "trong_nha" => ([0.3, 0.3, 0.3], 0.3),
        _ => ([0.5, 0.5, 0.5], 0.6),
    }
}

/// Đèn theo kiểu sáng. Góc ngang tính từ phía máy (0 = cùng phía máy), dương về bên phải màn hình.
#[allow(clippy::too_many_arguments)]
fn den(
    kieu: &str,
    kelvin: f64,
    nhin: V3,
    may: V3,
    phai: V3,
    tam_xa: f64,
    thoi_gian: &str,
    bang_mau: &[V3],
) -> (Vec<Value>, f64) {
    let mut huong_may = tru(may, nhin);
    huong_may[2] = 0.0;
    let l = dai(huong_may).max(1e-6);
    let ve_may = nhan(huong_may, 1.0 / l);
    let vi_tri = |ngang: f64, ngua: f64, xa: f64| -> V3 {
        let (sa, ca) = ngang.to_radians().sin_cos();
        let (se, ce) = ngua.to_radians().sin_cos();
        let h = cong(nhan(ve_may, ca), nhan(phai, sa));
        cong(nhin, [h[0] * xa * ce, h[1] * xa * ce, xa * se])
    };
    let lon = tam_xa > 10.0;
    let xa = if lon { 30.0 } else { tam_xa.max(4.0) };
    // Năng lượng area tỷ lệ bình phương khoảng cách để độ sáng ở chủ thể không đổi theo cỡ cảnh.
    let w = 450.0 * (xa / 4.0).powi(2);
    let ma = mau_nhiet(kelvin);
    let mat = mau_nhiet((kelvin + 1500.0).min(12000.0));
    let mk = |ten: &str, ngang: f64, ngua: f64, he_so: f64, mau: V3| -> Value {
        if lon {
            json!({"ten": ten, "loai": "SUN", "mau": v(mau), "nang_luong": r4(4.0 * he_so),
                "vi_tri": v(vi_tri(ngang, ngua, xa)), "nhin": v(nhin)})
        } else {
            json!({"ten": ten, "loai": "AREA", "mau": v(mau), "nang_luong": r4(w * he_so), "kich_thuoc": 2.0,
                "vi_tri": v(vi_tri(ngang, ngua, xa)), "nhin": v(nhin)})
        }
    };
    let dem = thoi_gian == "dem";
    let mut ds = vec![];
    let mut troi = 1.0;
    match kieu {
        "high_key" => {
            ds.push(mk("key", 45.0, 35.0, 1.0, ma));
            ds.push(mk("fill", -50.0, 15.0, 0.6, mat));
            ds.push(mk("rim", 160.0, 40.0, 0.3, ma));
        }
        "low_key" => {
            ds.push(mk("key", 60.0, 30.0, 1.0, ma));
            ds.push(mk("rim", 160.0, 40.0, 0.4, ma));
            troi = 0.3;
        }
        "chiaroscuro" => {
            ds.push(mk("key", 90.0, 10.0, 1.2, ma));
            troi = 0.15;
        }
        "nguoc_sang" => {
            ds.push(mk("rim", 175.0, 25.0, 1.5, ma));
            ds.push(mk("fill", -20.0, 10.0, 0.2, mat));
        }
        "vien_sang" => {
            ds.push(mk("key", 45.0, 35.0, 0.8, ma));
            ds.push(mk("rim", 160.0, 40.0, 1.2, ma));
        }
        "anh_sang_thuc_te" => {
            // Nguồn sáng trong khung (đèn bàn, nến): đèn điểm ấm cạnh chủ thể.
            ds.push(
                json!({"ten": "thuc_te", "loai": "POINT", "mau": v(mau_nhiet(kelvin.min(3200.0))),
                "nang_luong": 150.0, "vi_tri": v(vi_tri(70.0, 5.0, 1.2)), "nhin": v(nhin)}),
            );
            ds.push(mk("fill", -50.0, 15.0, 0.15, mat));
            troi = 0.4;
        }
        "mau_ky_ao" => {
            let k1 = bang_mau.first().copied().unwrap_or([0.1, 0.8, 0.8]);
            let k2 = bang_mau.get(1).copied().unwrap_or([0.8, 0.1, 0.7]);
            ds.push(mk("key", 45.0, 30.0, 1.0, k1));
            ds.push(mk("rim", 160.0, 35.0, 1.2, k2));
            troi = 0.3;
        }
        // tu_nhien và mã lạ: mặt trời (hoặc trăng) + phản xạ nhẹ.
        _ => {
            let mut m = json!({"ten": "mat_troi", "loai": "SUN", "mau": v(if dem { mau_nhiet(9000.0) } else { ma }),
                "nang_luong": if dem { 0.4 } else { 3.5 }, "vi_tri": v(vi_tri(50.0, 40.0, 30.0)), "nhin": v(nhin)});
            if thoi_gian == "trong_nha" {
                m = mk("cua_so", 60.0, 25.0, 1.0, ma);
            }
            ds.push(m);
            ds.push(mk("fill", -60.0, 10.0, 0.2, mat));
        }
    }
    (ds, troi)
}

// ------------------------------------------------------------------ cảnh

fn mang(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn tim_ten<'a>(ds: &'a [Value], ten: &str) -> Option<&'a Value> {
    let k = crate::tien_ich::tao_slug(ten);
    ds.iter()
        .find(|x| crate::tien_ich::tao_slug(x["ten"].as_str().unwrap_or("")) == k)
}

/// Phông nền theo bối cảnh: trong nhà = 3 bức tường; ngoài trời = khối nhà/đồi cố định theo tên bối cảnh.
fn phong_nen(boi_canh: &str, trong_nha: bool, phia: f64, bang_mau: &[V3]) -> Vec<Value> {
    let nen = bang_mau.get(1).copied().unwrap_or([0.35, 0.33, 0.3]);
    if trong_nha {
        return vec![
            json!({"ten": "tuong_sau", "loai": "khoi", "vi_tri": v([0.0, phia * 4.0, 1.75]), "kich_thuoc": [12.0, 0.2, 3.5], "mau": v(nen)}),
            json!({"ten": "tuong_trai", "loai": "khoi", "vi_tri": v([-6.0, 0.0, 1.75]), "kich_thuoc": [0.2, 8.0, 3.5], "mau": v(nhan(nen, 0.8))}),
            json!({"ten": "tuong_phai", "loai": "khoi", "vi_tri": v([6.0, 0.0, 1.75]), "kich_thuoc": [0.2, 8.0, 3.5], "mau": v(nhan(nen, 0.8))}),
        ];
    }
    (0..8)
        .map(|i| {
            let x = -25.0 + 50.0 * hat(boi_canh, 10 + i);
            let y = phia * (7.0 + 23.0 * hat(boi_canh, 20 + i));
            let (r, s, c) = (
                2.0 + 4.0 * hat(boi_canh, 30 + i),
                2.0 + 4.0 * hat(boi_canh, 40 + i),
                2.0 + 8.0 * hat(boi_canh, 50 + i),
            );
            let sac = 0.7 + 0.4 * hat(boi_canh, 60 + i);
            json!({"ten": format!("nen_{i}"), "loai": "khoi", "vi_tri": v([x, y, c / 2.0]),
                "kich_thuoc": [r4(r), r4(s), r4(c)], "mau": v(nhan(nen, sac))})
        })
        .collect()
}

struct Bible {
    nhan_vat: Vec<Value>,
    bang_mau: Vec<V3>,
    /// slug tên nhân vật -> (đường dẫn tuyệt đối tệp GLB/glTF, sha256, tên động tác chọn sẵn).
    mo_hinh: BTreeMap<String, (String, String, String)>,
}

fn doc_bible(cfg: &CauHinh, da: &DuAn) -> KetQua<Bible> {
    let ds = bible_phim::dung(cfg, da)?;
    let lay = |k: &str| {
        ds.iter()
            .find(|(t, _)| *t == k)
            .map(|(_, b)| b.clone())
            .unwrap_or(Value::Null)
    };
    let nv = lay("nhan_vat");
    let mau = lay("mau_sac");
    let bang_mau = mang(&mau["bang_mau_chung"])
        .iter()
        .filter_map(mau_trong)
        .collect();
    let mut mo_hinh = BTreeMap::new();
    for n in mang(&nv["nhan_vat"]) {
        let Some(rel) = n["mo_hinh_3d"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let ten = n["ten"].as_str().unwrap_or("");
        let duoi = rel.rsplit('.').next().unwrap_or("").to_lowercase();
        if duoi != "glb" && duoi != "gltf" {
            return Err(Loi::DuAn(format!(
                "mô hình 3D của {ten} phải là tệp .glb hoặc .gltf: {rel}"
            )));
        }
        let p = crate::duong_dan::giai_quyet(&da.thu_muc, rel, true)
            .map_err(|e| Loi::DuAn(format!("mô hình 3D của {ten} ({rel}) không dùng được: {e}")))?;
        let b = std::fs::read(&p)
            .map_err(|e| Loi::DuAn(format!("không đọc được mô hình 3D {rel}: {e}")))?;
        mo_hinh.insert(
            crate::tien_ich::tao_slug(ten),
            (
                p.display().to_string(),
                sha256_bytes(&b),
                n["dong_tac"].as_str().unwrap_or("").trim().to_string(),
            ),
        );
    }
    Ok(Bible {
        nhan_vat: mang(&nv["nhan_vat"]),
        bang_mau,
        mo_hinh,
    })
}

/// Kế hoạch cảnh của một shot. `None` nếu shot không có khối điện ảnh.
/// `khau`: khẩu hình của người nói trong shot (từ `khau_hinh::khung_shot`), gắn vào khối nhân vật đó.
fn ke_hoach_shot(
    sh: &Value,
    b: &Bible,
    k: &KhungRender,
    khau: Option<&(String, Vec<Value>)>,
) -> Option<Value> {
    let da = &sh["dien_anh"];
    if !da.is_object() {
        return None;
    }
    let s = |x: &str| da[x].as_str().unwrap_or("").to_string();
    let ma_shot = sh["ma_shot"].as_str().unwrap_or("S").to_string();
    let thoi_luong = sh["thoi_luong"].as_f64().unwrap_or(3.0).clamp(0.5, 60.0);
    let n = ((thoi_luong * k.fps as f64).round() as u64).max(1);
    let co = s("co_canh");
    let thoi_gian = s("thoi_gian");
    let boi_canh = s("boi_canh");
    let f = da["tieu_cu_mm"].as_f64().unwrap_or(35.0).clamp(12.0, 300.0);
    // Luật 180 độ: máy ở phía -Y khi trục đi trái sang phải, phía +Y khi ngược lại.
    let phia = if s("huong_truc") == "phai_sang_trai" {
        -1.0
    } else {
        1.0
    };
    let phai: V3 = [phia, 0.0, 0.0];
    // Nhân vật: theo thứ tự trong shot, cách nhau 0,9 m trên trục X, chiều cao/màu theo Character Bible.
    let ten_nv: Vec<String> = mang(&da["nhan_vat"])
        .iter()
        .filter_map(|x| x.as_str().map(String::from))
        .collect();
    let so_nv = ten_nv.len();
    let mut khoi = vec![];
    let mut nv_pos = vec![];
    let mut cao_chinh = CAO_MAC_DINH_M;
    for (i, ten) in ten_nv.iter().enumerate() {
        let bnv = tim_ten(&b.nhan_vat, ten);
        let cao = bnv
            .and_then(|x| x["chieu_cao_cm"].as_f64())
            .map_or(CAO_MAC_DINH_M, |c| (c / 100.0).clamp(0.3, 4.0));
        if i == 0 {
            cao_chinh = cao;
        }
        let mau = bnv
            .and_then(|x| mau_trong(&x["mau_nhan_dang"]))
            .unwrap_or_else(|| mau_theo_ten(ten));
        let x = (i as f64 - (so_nv as f64 - 1.0) / 2.0) * 0.9 * phia;
        // Hai người: nhìn nhau; một hoặc nhiều hơn: quay 3/4 về phía máy.
        let huong = match (so_nv, i) {
            (2, 0) => -PI / 2.0 * phia,
            (2, 1) => PI / 2.0 * phia,
            _ => {
                if phia > 0.0 {
                    PI + 0.4
                } else {
                    0.4
                }
            }
        };
        let vt = [x, 0.0, 0.0];
        nv_pos.push((vt, cao));
        khoi.push(
            json!({"ten": ten, "loai": "nhan_vat", "vi_tri": v(vt), "cao_m": r4(cao),
            "mau": v(mau), "huong_rad": r4(huong), "trong_bible": bnv.is_some()}),
        );
        if let (Some((tep, sha, dong_tac)), Some(k)) = (
            b.mo_hinh.get(&crate::tien_ich::tao_slug(ten)),
            khoi.last_mut(),
        ) {
            k["mo_hinh"] = json!({"tep": tep, "sha256": sha, "dong_tac": dong_tac});
        }
        if let (Some((nguoi, cues)), Some(k)) = (khau, khoi.last_mut())
            && crate::tien_ich::tao_slug(nguoi) == crate::tien_ich::tao_slug(ten)
            && !cues.is_empty()
        {
            k["khau_hinh"] = json!(cues);
        }
    }
    for (i, ten) in mang(&da["dao_cu"])
        .iter()
        .filter_map(|x| x.as_str())
        .enumerate()
    {
        khoi.push(json!({"ten": ten, "loai": "dao_cu", "vi_tri": v([(i as f64 - 0.5) * 0.5 * phia, -phia * 0.6, 0.45]),
            "kich_thuoc": [0.3, 0.3, 0.3], "mau": v(mau_theo_ten(ten))}));
    }
    let (khung_m, ty_nhin) = khung_doc_m(&co, cao_chinh);
    let d = khoang_cach(khung_m, f, k.rong, k.cao);
    let rong_khung = khung_m * k.rong as f64 / k.cao as f64;
    let mut nhin: V3 = [0.0, 0.0, cao_chinh * ty_nhin];
    let (ngua, nghieng) = goc(&s("goc_may"));
    let mut vi_tri = cong(
        nhin,
        [
            0.0,
            -phia * d * ngua.to_radians().cos(),
            d * ngua.to_radians().sin(),
        ],
    );
    match (co.as_str(), nv_pos.len()) {
        // Qua vai: máy sau vai người thứ nhất, nhìn mặt người thứ hai.
        ("OTS", m) if m >= 2 => {
            // Máy trên đường nối hai người, sau lưng người thứ nhất, cách người thứ hai đúng khoảng cách
            // của cỡ cảnh + tiêu cự; lệch ngang để vai người thứ nhất chiếm mép khung (khoảng 30%).
            let (a, ca) = nv_pos[0];
            let (bb, cb) = nv_pos[1];
            let ab = dai(tru(a, bb)).max(1e-6);
            let ve_a = nhan(tru(a, bb), 1.0 / ab);
            let xa = d.max(ab + 0.6);
            let rong_tai_a = (xa - ab) * CAM_BIEN_MM / f;
            nhin = [bb[0], bb[1], cb * 0.89];
            vi_tri = cong(
                cong(bb, nhan(ve_a, xa)),
                [0.0, -phia * 0.3 * rong_tai_a, ca * 0.92],
            );
        }
        // Góc nhìn nhân vật: máy ở tầm mắt người thứ nhất.
        ("POV", m) if m >= 1 => {
            let (a, ca) = nv_pos[0];
            vi_tri = [a[0], a[1] - phia * 0.15, ca * 0.93];
            nhin = if m >= 2 {
                let (bb, cb) = nv_pos[1];
                [bb[0], bb[1], cb * 0.89]
            } else {
                [a[0], phia * 10.0, ca * 0.9]
            };
        }
        _ => {}
    }
    if s("goc_may") == "sat_dat" {
        vi_tri[2] = 0.12;
    }
    vi_tri[2] = vi_tri[2].max(0.12);
    // Bố cục một phần ba / khoảng trống âm: chủ thể lệch về một bên khung (dời cả máy để giữ phối cảnh).
    let lech = match s("bo_cuc").as_str() {
        "mot_phan_ba" => rong_khung / 6.0,
        "khoang_trong_am" => rong_khung / 4.0,
        _ => 0.0,
    };
    if lech > 0.0 && !matches!(co.as_str(), "OTS" | "POV") {
        vi_tri = cong(vi_tri, nhan(phai, lech));
        nhin = cong(nhin, nhan(phai, lech));
    }
    if s("goc_may") == "qua_vat" {
        // Vật cản tiền cảnh ở 25% quãng đường, lệch phải: khung trong khung / rình rập.
        let p = cong(vi_tri, nhan(tru(nhin, vi_tri), 0.25));
        let w = rong_khung * 0.25;
        khoi.push(json!({"ten": "vat_can_tien_canh", "loai": "khoi", "vi_tri": v(cong(p, nhan(phai, w * 0.35))),
            "kich_thuoc": [r4(w * 0.3), 0.1, r4(khung_m.max(2.0))], "mau": [0.03, 0.03, 0.03]}));
    }
    let chieu = if s("huong_truc") == "phai_sang_trai" {
        -1.0
    } else {
        1.0
    } * phia;
    let a = TrangThaiMay {
        vi_tri,
        nhin,
        ong_kinh: f,
    };
    let (khoa_may, dich_nv) = khoa_chuyen_dong(
        &s("chuyen_dong_may"),
        a,
        n,
        phai,
        chieu,
        rong_khung,
        nghieng,
    );
    if dai(dich_nv) > 0.0 {
        for k in khoi.iter_mut().filter(|k| k["loai"] == "nhan_vat") {
            let vt: Vec<f64> = mang(&k["vi_tri"])
                .iter()
                .filter_map(Value::as_f64)
                .collect();
            let vt = [vt[0], vt[1], vt[2]];
            k["di_chuyen"] = json!([{"khung": 1, "vi_tri": v(vt)}, {"khung": n, "vi_tri": v(cong(vt, dich_nv))}]);
        }
    }
    let trong_nha = thoi_gian == "trong_nha"
        || boi_canh.to_lowercase().contains("trong")
        || boi_canh.to_lowercase().contains("phòng");
    khoi.extend(phong_nen(&boi_canh, trong_nha, phia, &b.bang_mau));
    let kelvin = da["nhiet_mau_k"]
        .as_f64()
        .unwrap_or(5600.0)
        .clamp(1800.0, 12000.0);
    let (ds_den, he_troi) = den(
        &s("anh_sang"),
        kelvin,
        nhin,
        vi_tri,
        phai,
        khung_m,
        &thoi_gian,
        &b.bang_mau,
    );
    let (mau_troi, cuong_do) = nen_troi(&thoi_gian);
    let (dof, fstop) = match s("do_sau_truong_anh").as_str() {
        "nong" => (true, 1.8),
        "vua" => (true, 5.6),
        _ => (false, 16.0),
    };
    let mau_san = b
        .bang_mau
        .first()
        .map_or([0.18, 0.18, 0.18], |m| nhan(*m, 0.5));
    let mut p = json!({"ma_shot": ma_shot, "so_khung": n, "thoi_luong": r4(thoi_luong),
        "dien_anh": {"co_canh": co, "goc_may": s("goc_may"), "tieu_cu_mm": f, "chuyen_dong_may": s("chuyen_dong_may"),
            "anh_sang": s("anh_sang"), "nhiet_mau_k": kelvin, "thoi_gian": thoi_gian, "boi_canh": boi_canh,
            "huong_truc": s("huong_truc"), "bo_cuc": s("bo_cuc"), "gia_lap": da["gia_lap"] == true},
        "camera": {"cam_bien_mm": CAM_BIEN_MM, "dof": dof, "fstop": fstop, "khoa": khoa_may,
            "khoang_cach_m": r4(d), "khung_doc_m": r4(khung_m)},
        "den": ds_den, "the_gioi": {"mau": v(mau_troi), "cuong_do": r4(cuong_do * he_troi)},
        "san": {"kich_thuoc": 400.0, "mau": v(mau_san)}, "khoi": khoi});
    let bam = sha256_bytes(&json_on_dinh(
        &json!({"shot": p, "khung": [k.rong, k.cao, k.fps, &k.dong_co, k.mau]}),
    ));
    p["bam"] = json!(bam);
    Some(p)
}

/// Kế hoạch cảnh 3D cả tập (không chạy Blender, không ghi tệp).
pub fn ke_hoach(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let shots = doc_shots(da)?;
    if shots.is_empty() {
        return Err(Loi::DuAn("kịch bản chưa có shot nào".into()));
    }
    let b = doc_bible(cfg, da)?;
    let k = khung_render(cfg);
    let mut ds = vec![];
    let mut bo_qua = vec![];
    for sh in &shots {
        let khau = sh["ma_shot"].as_str().and_then(|ma| {
            let n = ((sh["thoi_luong"].as_f64().unwrap_or(3.0).clamp(0.5, 60.0) * k.fps as f64)
                .round() as u64)
                .max(1);
            crate::khau_hinh::khung_shot(da, ma, k.fps, n)
        });
        match ke_hoach_shot(sh, &b, &k, khau.as_ref()) {
            Some(p) => ds.push(p),
            None => bo_qua.push(sh["ma_shot"].clone()),
        }
    }
    if !bo_qua.is_empty() {
        return Err(Loi::DuAn(format!(
            "shot thiếu khối điện ảnh (dien_anh), không dựng 3D được: {}. Chạy lại bước 4 \"Kịch bản\".",
            bo_qua
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    Ok(
        json!({"tap": TAP, "phien_ban": 1, "project_id": da.project_id,
        "khung": {"rong": k.rong, "cao": k.cao, "fps": k.fps, "dong_co": k.dong_co, "mau": k.mau, "thiet_bi": k.thiet_bi},
        "shots": ds}),
    )
}

// ------------------------------------------------------------------ chạy Blender

/// Dựng + render animatic 3D cả tập. Cần Blender trên máy (0 đồng). Mỗi shot một lần chạy Blender: báo tiến
/// độ từng shot qua `bao`, và shot không đổi so với lần trước (cùng mã băm, còn tệp) thì giữ nguyên, không
/// render lại. Ghi MP4 từng shot, khung giữa (PNG) và tệp kết quả kèm mã băm từng shot để bước Dựng phim
/// biết animatic còn khớp kịch bản/Bible hay không.
pub fn dung(cfg: &CauHinh, da: &DuAn, bao: &mut dyn FnMut(String)) -> KetQua<Value> {
    let kh = ke_hoach(cfg, da)?;
    let (lenh, phien_ban) = crate::hang_phim::tim_blender(cfg).ok_or_else(|| {
        Loi::CauHinh(
            "chưa thấy Blender: cài Blender (blender.org, miễn phí) hoặc ghi đường dẫn blender.exe vào media.blender"
                .into(),
        )
    })?;
    let cc = CongCu::tim(cfg)?;
    let font = tim_font(cfg)?;
    let thu_muc = da.p(THU_MUC)?;
    std::fs::create_dir_all(&thu_muc)?;
    let tam = thu_muc.join("_khung");
    if tam.exists() {
        std::fs::remove_dir_all(&tam)?;
    }
    std::fs::create_dir_all(&tam)?;
    ghi_json_nguyen_tu(&da.p(REL_KE_HOACH)?, &kh)?;
    let kich_ban = tam.join("dung_canh.py");
    std::fs::write(&kich_ban, KICH_BAN_BLENDER)?;
    // Lần dựng trước: shot nào cùng mã băm và còn tệp thì dùng lại.
    let cu: BTreeMap<String, Value> = da
        .p(REL_KET_QUA)
        .ok()
        .and_then(|p| doc_json(&p).ok())
        .map(|v| {
            mang(&v["shots"])
                .into_iter()
                .filter_map(|s| Some((s["ma_shot"].as_str()?.to_string(), s)))
                .collect()
        })
        .unwrap_or_default();
    let k = khung_render(cfg);
    let bat_dau = std::time::Instant::now();
    let shots = mang(&kh["shots"]);
    let (mut ket, mut so_render) = (vec![], 0);
    for (i, sh) in shots.iter().enumerate() {
        let ma = sh["ma_shot"].as_str().unwrap_or("S").to_string();
        let n = sh["so_khung"].as_u64().unwrap_or(1);
        if let Some(c) = cu.get(&ma).filter(|c| {
            c["bam"] == sh["bam"]
                && ["clip", "khung_giua"].iter().all(|f| {
                    c[*f]
                        .as_str()
                        .is_some_and(|r| da.p(r).is_ok_and(|p| p.is_file()))
                })
        }) {
            bao(format!(
                "{}/{} {ma}: không đổi, giữ bản cũ",
                i + 1,
                shots.len()
            ));
            ket.push(c.clone());
            continue;
        }
        bao(format!(
            "{}/{} {ma}: Blender đang render {n} khung",
            i + 1,
            shots.len()
        ));
        let mot = json!({"khung": kh["khung"], "shots": [sh]});
        let rel_mot = format!("{THU_MUC}/_khung/{ma}.json");
        ghi_json_nguyen_tu(&da.p(&rel_mot)?, &mot)?;
        cc.chay(
            &lenh,
            &[
                "-b".into(),
                "--factory-startup".into(),
                "-noaudio".into(),
                "--python-exit-code".into(),
                "1".into(),
                "-P".into(),
                kich_ban.to_string_lossy().into_owned(),
                "--".into(),
                da.p(&rel_mot)?.to_string_lossy().into_owned(),
                tam.to_string_lossy().into_owned(),
            ],
            None,
            Duration::from_secs(6 * 3600),
        )
        .map_err(|e| Loi::DungPhim(format!("Blender lỗi khi dựng shot {ma}: {e}")))?;
        let xong = doc_json(&tam.join("xong.json")).map_err(|_| {
            Loi::DungPhim(format!(
                "Blender chạy xong shot {ma} nhưng không ghi xong.json"
            ))
        })?;
        std::fs::remove_file(tam.join("xong.json"))?;
        let tm = tam.join(&ma);
        let thieu: Vec<u64> = (1..=n)
            .filter(|f| !tm.join(format!("f_{f:04}.png")).is_file())
            .collect();
        if !thieu.is_empty() {
            return Err(Loi::DungPhim(format!(
                "Blender thiếu {} khung của shot {ma} (ví dụ khung {})",
                thieu.len(),
                thieu[0]
            )));
        }
        let d = &sh["dien_anh"];
        let nhan_vat: Vec<String> = mang(&sh["khoi"])
            .iter()
            .filter(|x| x["loai"] == "nhan_vat")
            .filter_map(|x| x["ten"].as_str().map(String::from))
            .collect();
        let chu = format!(
            "{ma}  {} {}mm {} | {} {}K{}",
            d["co_canh"].as_str().unwrap_or(""),
            d["tieu_cu_mm"].as_f64().unwrap_or(0.0).round(),
            d["chuyen_dong_may"].as_str().unwrap_or(""),
            d["anh_sang"].as_str().unwrap_or(""),
            d["nhiet_mau_k"].as_f64().unwrap_or(0.0).round(),
            if nhan_vat.is_empty() {
                String::new()
            } else {
                format!(" | {}", nhan_vat.join(", "))
            }
        );
        std::fs::write(tm.join("chu.txt"), &chu)?;
        let rel_clip = format!("{THU_MUC}/{ma}.mp4");
        let rel_khung = format!("{THU_MUC}/{ma}_khung.png");
        cc.ff(
            &[
                "-framerate".into(),
                k.fps.to_string(),
                "-i".into(),
                "f_%04d.png".into(),
                "-vf".into(),
                format!(
                    "drawtext={}:textfile=chu.txt:fontcolor=white:fontsize={}:box=1:boxcolor=black@0.5:boxborderw=6:x=12:y=h-text_h-12,format=yuv420p",
                    font_filter(&font),
                    (k.cao / 30).max(10)
                ),
                "-c:v".into(),
                "libx264".into(),
                "-preset".into(),
                "veryfast".into(),
                "-crf".into(),
                "20".into(),
                "-r".into(),
                k.fps.to_string(),
                da.p(&rel_clip)?.to_string_lossy().into_owned(),
            ],
            Some(&tm),
        )?;
        std::fs::copy(
            tm.join(format!("f_{:04}.png", n.div_ceil(2))),
            da.p(&rel_khung)?,
        )?;
        std::fs::remove_dir_all(&tm)?;
        so_render += 1;
        ket.push(json!({"ma_shot": ma, "clip": rel_clip, "khung_giua": rel_khung, "so_khung": n,
            "thoi_luong": sh["thoi_luong"], "bam": sh["bam"], "dong_co": xong["shots"][0]["dong_co"],
            "blender": xong["blender"],
            "mo_hinh_3d": xong["mo_hinh_da_nap"].clone(),
            "khau_hinh": xong["khau_hinh_da_gan"].clone(),
            "dong_tac": xong["dong_tac_da_chay"].clone(),
            "thiet_bi": xong["shots"][0]["thiet_bi"].clone(),
            "canh_bao": xong["canh_bao"].clone()}));
    }
    std::fs::remove_dir_all(&tam)?;
    let kq = json!({"tap": TAP, "nguon_tao": NGUON, "blender": phien_ban,
        "khung": kh["khung"], "luc": bay_gio_utc(), "giay_render": (bat_dau.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        "so_shot_render": so_render, "shots": ket,
        "ghi_chu": "Animatic: nhân vật có mô hình 3D (phim.nhan_vat.<tên>.mo_hinh_3d) thì dùng mô hình, còn lại là khối thay thế (thân, đầu, mũi chỉ hướng nhìn). Kiểm bố cục, ống kính, chuyển động máy, ánh sáng; chưa phải hình cuối."});
    ghi_json_nguyen_tu(&da.p(REL_KET_QUA)?, &kq)?;
    Ok(
        json!({"so_shot": ket.len(), "so_shot_render": so_render, "blender": kq["blender"], "giay_render": kq["giay_render"],
        "ket_qua": REL_KET_QUA, "clip": ket.iter().map(|x| x["clip"].clone()).collect::<Vec<_>>()}),
    )
}

/// Clip animatic từng shot cho bước Dựng phim khi `wf7.dung_3d` bật. `None` khi tắt.
/// Bật mà chưa dựng, hoặc kịch bản/Bible/cấu hình đổi sau khi dựng -> lỗi rõ (không lặng lẽ dùng bản cũ).
pub fn clip_neu_bat(cfg: &CauHinh, da: &DuAn) -> KetQua<Option<BTreeMap<String, String>>> {
    if !bat(cfg) {
        return Ok(None);
    }
    let p = da.p(REL_KET_QUA)?;
    if !p.is_file() {
        return Err(Loi::DuAn(
            "đã bật dựng 3D (wf7.dung_3d) nhưng chưa render animatic: chạy  dung-3d <MA>  hoặc nút \"Dựng 3D\""
                .into(),
        ));
    }
    let kq = doc_json(&p)?;
    let da_dung: BTreeMap<String, (String, String)> = mang(&kq["shots"])
        .iter()
        .filter_map(|x| {
            Some((
                x["ma_shot"].as_str()?.into(),
                (x["bam"].as_str()?.into(), x["clip"].as_str()?.into()),
            ))
        })
        .collect();
    let kh = ke_hoach(cfg, da)?;
    let mut ds = BTreeMap::new();
    let mut cu = vec![];
    for sh in mang(&kh["shots"]) {
        let ma = sh["ma_shot"].as_str().unwrap_or("").to_string();
        match da_dung.get(&ma) {
            Some((bam, clip)) if sh["bam"] == bam.as_str() && da.p(clip)?.is_file() => {
                ds.insert(ma, clip.clone());
            }
            _ => cu.push(ma),
        }
    }
    if !cu.is_empty() {
        return Err(Loi::DuAn(format!(
            "animatic 3D cũ so với kịch bản/Bible/cấu hình hiện tại (shot {}): chạy lại  dung-3d <MA>",
            cu.join(", ")
        )));
    }
    Ok(Some(ds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k() -> KhungRender {
        KhungRender {
            rong: 1280,
            cao: 720,
            fps: 24,
            dong_co: "BLENDER_EEVEE".into(),
            mau: 16,
            thiet_bi: "CPU".into(),
        }
    }

    fn b() -> Bible {
        Bible {
            nhan_vat: vec![
                json!({"ten": "Tô Bình", "chieu_cao_cm": 180, "mau_nhan_dang": "#ff0000"}),
            ],
            bang_mau: vec![],
            mo_hinh: BTreeMap::new(),
        }
    }

    fn shot(da: Value) -> Value {
        let mut d = json!({"canh": 1, "co_canh": "MS", "goc_may": "ngang_mat", "tieu_cu_mm": 50,
            "chuyen_dong_may": "tinh", "bo_cuc": "trung_tam_doi_xung", "anh_sang": "tu_nhien", "nhiet_mau_k": 5600,
            "do_sau_truong_anh": "vua", "chuyen_canh": "cat", "huong_truc": "trai_sang_phai", "thoi_gian": "ngay",
            "boi_canh": "Phố", "nhan_vat": ["Tô Bình"], "dao_cu": []});
        for (kk, vv) in da.as_object().unwrap() {
            d[kk] = vv.clone();
        }
        json!({"ma_shot": "C01S01", "thoi_luong": 2.0, "dien_anh": d})
    }

    fn p(da: Value) -> Value {
        ke_hoach_shot(&shot(da), &b(), &k(), None).unwrap()
    }

    fn so(v: &Value) -> Vec<f64> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect()
    }

    #[test]
    fn khoang_cach_dung_quang_hoc() {
        // 50mm, khung 16:9 -> cảm biến dọc 20,25 mm; thấy 1 m dọc cần đứng 1*50/20,25 = 2,47 m.
        let d = khoang_cach(1.0, 50.0, 1280, 720);
        assert!((d - 2.469).abs() < 0.01, "{d}");
        // Cùng khung, tiêu cự gấp đôi -> lùi xa gấp đôi (nén hậu cảnh).
        assert!((khoang_cach(1.0, 100.0, 1280, 720) / d - 2.0).abs() < 1e-9);
    }

    #[test]
    fn co_canh_cang_chat_may_cang_gan() {
        let d = |co: &str| {
            p(json!({"co_canh": co}))["camera"]["khoang_cach_m"]
                .as_f64()
                .unwrap()
        };
        assert!(
            d("WS") > d("FS")
                && d("FS") > d("MS")
                && d("MS") > d("MCU")
                && d("MCU") > d("CU")
                && d("CU") > d("ECU")
        );
        // Character Bible cao 1,8 m: MS thấy 0,65 * 1,8 = 1,17 m dọc.
        let ms = p(json!({}));
        assert!((ms["camera"]["khung_doc_m"].as_f64().unwrap() - 1.17).abs() < 1e-6);
        assert_eq!(ms["khoi"][0]["mau"], json!([1.0, 0.0, 0.0]));
        assert_eq!(ms["khoi"][0]["trong_bible"], true);
    }

    #[test]
    fn luat_180_do_doi_phia_may() {
        let y = |h: &str| so(&p(json!({"huong_truc": h}))["camera"]["khoa"][0]["vi_tri"])[1];
        assert!(y("trai_sang_phai") < 0.0);
        assert!(y("phai_sang_trai") > 0.0);
    }

    #[test]
    fn goc_may_doi_do_cao() {
        let z = |g: &str| so(&p(json!({"goc_may": g}))["camera"]["khoa"][0]["vi_tri"])[2];
        let ngang = z("ngang_mat");
        assert!(z("cao") > ngang && z("thap") < ngang && z("chim_bay") > z("cao"));
        assert!((z("sat_dat") - 0.12).abs() < 1e-9);
        let nghieng = p(json!({"goc_may": "nghieng"}));
        assert!(
            nghieng["camera"]["khoa"][0]["nghieng_rad"]
                .as_f64()
                .unwrap()
                > 0.2
        );
        let qv = p(json!({"goc_may": "qua_vat"}));
        assert!(
            qv["khoi"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["ten"] == "vat_can_tien_canh")
        );
    }

    #[test]
    fn chuyen_dong_may_thanh_khoa() {
        let kh = |cd: &str| mang(&p(json!({"chuyen_dong_may": cd}))["camera"]["khoa"]);
        let dolly = kh("dolly_vao");
        assert_eq!(dolly.len(), 2);
        assert_eq!(dolly[1]["khung"], 48);
        let dd = |k: &Value| {
            dai(tru(
                so(&k["nhin"]).try_into().unwrap(),
                so(&k["vi_tri"]).try_into().unwrap(),
            ))
        };
        assert!(dd(&dolly[1]) < dd(&dolly[0]) * 0.75);
        let zoom = kh("zoom_vao");
        assert_eq!(zoom[1]["ong_kinh_mm"], 75.0);
        assert_eq!(kh("vong_quanh").len(), 5);
        let tinh = kh("tinh");
        assert_eq!(
            (&tinh[0]["vi_tri"], &tinh[0]["nhin"]),
            (&tinh[1]["vi_tri"], &tinh[1]["nhin"])
        );
        // Bám theo: nhân vật đi cùng máy.
        let tr = p(json!({"chuyen_dong_may": "tracking"}));
        assert_eq!(tr["khoi"][0]["di_chuyen"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn anh_sang_va_nhiet_mau() {
        let am = mau_nhiet(2700.0);
        let lanh = mau_nhiet(9000.0);
        assert!(am[0] > am[2] && lanh[2] > lanh[0]);
        assert_eq!(mau_nhiet(6600.0), [1.0, 1.0, 1.0]);
        let low = p(json!({"anh_sang": "low_key"}));
        let high = p(json!({"anh_sang": "high_key"}));
        assert!(high["den"].as_array().unwrap().len() > low["den"].as_array().unwrap().len());
        assert!(
            low["the_gioi"]["cuong_do"].as_f64().unwrap()
                < high["the_gioi"]["cuong_do"].as_f64().unwrap()
        );
        let ws = p(json!({"co_canh": "WS"}));
        assert!(
            ws["den"]
                .as_array()
                .unwrap()
                .iter()
                .all(|d| d["loai"] == "SUN")
        );
    }

    #[test]
    fn ke_hoach_on_dinh_va_bam_doi_khi_shot_doi() {
        let a = p(json!({}));
        let b2 = p(json!({}));
        assert_eq!(a, b2);
        assert_ne!(a["bam"], p(json!({"tieu_cu_mm": 85}))["bam"]);
        assert!(ke_hoach_shot(&json!({"ma_shot": "X"}), &b(), &k(), None).is_none());
    }

    #[test]
    fn khau_hinh_gan_dung_nguoi_noi_va_doi_bam() {
        let sh = shot(json!({"nhan_vat": ["Tô Bình", "Hà Mai"]}));
        let khong = ke_hoach_shot(&sh, &b(), &k(), None).unwrap();
        let khau = (
            "Hà Mai".to_string(),
            vec![
                json!({"khung": 1, "hinh": "X"}),
                json!({"khung": 5, "hinh": "D"}),
            ],
        );
        let co = ke_hoach_shot(&sh, &b(), &k(), Some(&khau)).unwrap();
        assert!(co["khoi"][0].get("khau_hinh").is_none());
        assert_eq!(co["khoi"][1]["khau_hinh"][1]["hinh"], "D");
        assert_ne!(co["bam"], khong["bam"]);
        // Người nói không có trong shot: không gắn gì.
        let la = ("Người Lạ".to_string(), khau.1.clone());
        let ngoai = ke_hoach_shot(&sh, &b(), &k(), Some(&la)).unwrap();
        assert_eq!(ngoai["bam"], khong["bam"]);
    }

    #[test]
    fn mau_hex_va_mau_theo_ten() {
        assert_eq!(hex("#FFFFFF"), Some([1.0, 1.0, 1.0]));
        assert_eq!(hex("zz"), None);
        assert_eq!(
            mau_trong(&json!(["xanh", "#000000"])),
            Some([0.0, 0.0, 0.0])
        );
        assert_eq!(mau_theo_ten("A"), mau_theo_ten("A"));
        assert_ne!(mau_theo_ten("A"), mau_theo_ten("B"));
    }
}
