//! Ngôn ngữ điện ảnh của một shot: cỡ cảnh, góc máy, tiêu cự, chuyển động máy, bố cục, ánh sáng,
//! chiều sâu trường ảnh, màu, chuyển cảnh, trục hành động, và LÝ DO nghệ thuật + MỤC ĐÍCH kể chuyện.
//!
//! Dùng chung cho: schema kịch bản Claude (bước 4), kịch bản giả lập, Camera/Lighting/Color Bible và
//! QA từng shot (`qa_phim`). Bộ từ vựng là mã cố định (kiểm được bằng máy), nhãn tiếng Việt để hiển thị.
//! Trình dựng 2D hiện tại chỉ có Ken Burns (tĩnh, zoom, pan) và vài kiểu chuyển cảnh: `chuyen_dong_2d`
//! và `chuyen_canh_2d` quy đổi gần đúng, để khi có Blender/Unreal thì dùng thẳng mã gốc.

use serde_json::{Value, json};

/// Cỡ cảnh (mã ngành) và nhãn tiếng Việt.
pub const CO_CANH: [(&str, &str); 9] = [
    ("EWS", "toàn cảnh rất rộng (thiết lập thế giới)"),
    ("WS", "toàn cảnh (thiết lập không gian)"),
    ("FS", "toàn thân"),
    ("MS", "trung cảnh (ngang hông)"),
    ("MCU", "cận trung (ngang ngực)"),
    ("CU", "cận mặt"),
    ("ECU", "đặc tả (mắt, tay, vật)"),
    ("OTS", "qua vai (đối thoại)"),
    ("POV", "góc nhìn nhân vật"),
];

pub const GOC_MAY: [(&str, &str); 7] = [
    ("ngang_mat", "ngang tầm mắt: trung tính"),
    ("cao", "máy cao nhìn xuống: nhân vật nhỏ bé, yếu thế"),
    ("thap", "máy thấp nhìn lên: nhân vật uy lực, đe dọa"),
    ("chim_bay", "từ trên thẳng xuống: toàn cục, định mệnh"),
    ("sat_dat", "sát mặt đất nhìn lên: phóng đại, kịch tính"),
    ("nghieng", "máy nghiêng (dutch): bất an, mất cân bằng"),
    (
        "qua_vat",
        "nhìn qua vật cản/khung trong khung: rình rập, ngăn cách",
    ),
];

pub const CHUYEN_DONG_MAY: [(&str, &str); 15] = [
    ("tinh", "máy đứng yên"),
    ("pan_trai", "lia ngang sang trái"),
    ("pan_phai", "lia ngang sang phải"),
    ("tilt_len", "lia dọc lên"),
    ("tilt_xuong", "lia dọc xuống"),
    ("dolly_vao", "đẩy máy lại gần (dolly in)"),
    ("dolly_ra", "kéo máy ra xa (dolly out)"),
    ("truck_trai", "máy đi ngang sang trái"),
    ("truck_phai", "máy đi ngang sang phải"),
    ("crane_len", "cần cẩu nâng lên"),
    ("crane_xuong", "cần cẩu hạ xuống"),
    ("tracking", "bám theo nhân vật"),
    ("vong_quanh", "quay vòng quanh chủ thể (orbit)"),
    ("zoom_vao", "zoom ống kính vào"),
    ("zoom_ra", "zoom ống kính ra"),
];

pub const BO_CUC: [&str; 7] = [
    "mot_phan_ba",
    "trung_tam_doi_xung",
    "duong_dan",
    "khung_trong_khung",
    "khoang_trong_am",
    "duong_cheo",
    "tien_canh_hau_canh",
];

pub const ANH_SANG: [&str; 8] = [
    "high_key",
    "low_key",
    "tu_nhien",
    "chiaroscuro",
    "nguoc_sang",
    "vien_sang",
    "anh_sang_thuc_te",
    "mau_ky_ao",
];

pub const DO_SAU: [&str; 3] = ["nong", "vua", "sau"];

/// Chuyển cảnh SANG shot này (shot đầu tiên luôn coi như "cat").
pub const CHUYEN_CANH: [&str; 7] = [
    "cat",
    "match_cut",
    "smash_cut",
    "mo_dan",
    "fade",
    "j_cut",
    "l_cut",
];

/// Hướng trục hành động/nhìn trên màn hình (luật 180 độ). `trung_lap`: nhìn thẳng máy hoặc không có trục.
pub const HUONG_TRUC: [&str; 3] = ["trai_sang_phai", "phai_sang_trai", "trung_lap"];

pub const THOI_GIAN: [&str; 6] = [
    "binh_minh",
    "ngay",
    "hoang_hon",
    "dem",
    "trong_nha",
    "khong_ro",
];

/// Tiêu cự hợp lệ (mm, tương đương full-frame).
pub const TIEU_CU_MIN: u64 = 12;
pub const TIEU_CU_MAX: u64 = 300;

/// Lý do nghệ thuật và mục đích kể chuyện phải đủ dài để là một câu có nghĩa.
pub const LY_DO_TOI_THIEU: usize = 12;

fn ma(ds: &[(&'static str, &'static str)]) -> Vec<&'static str> {
    ds.iter().map(|(m, _)| *m).collect()
}

pub fn ma_co_canh() -> Vec<&'static str> {
    ma(&CO_CANH)
}
pub fn ma_goc_may() -> Vec<&'static str> {
    ma(&GOC_MAY)
}
pub fn ma_chuyen_dong_may() -> Vec<&'static str> {
    ma(&CHUYEN_DONG_MAY)
}

/// Khoảng tiêu cự hợp lý theo cỡ cảnh (luật nghề, không tuyệt đối): ngoài khoảng này QA nhắc P3.
pub fn khoang_tieu_cu(co_canh: &str) -> (u64, u64) {
    match co_canh {
        "EWS" => (12, 35),
        "WS" => (14, 50),
        "FS" => (24, 70),
        "MS" | "OTS" => (28, 85),
        "MCU" => (35, 105),
        "CU" => (50, 135),
        "ECU" => (60, 200),
        _ => (TIEU_CU_MIN, TIEU_CU_MAX),
    }
}

/// Quy đổi chuyển động máy sang Ken Burns của trình dựng 2D hiện tại.
pub fn chuyen_dong_2d(m: &str) -> &'static str {
    match m {
        "dolly_vao" | "zoom_vao" | "crane_xuong" | "tilt_xuong" => "zoom_in",
        "dolly_ra" | "zoom_ra" | "crane_len" | "tilt_len" => "zoom_out",
        "pan_phai" | "truck_phai" | "tracking" | "vong_quanh" => "pan_phai",
        "pan_trai" | "truck_trai" => "pan_trai",
        _ => "tinh",
    }
}

/// Quy đổi chuyển cảnh sang kiểu trình dựng 2D hỗ trợ (`dung_phim::kieu_chuyen_canh`).
pub fn chuyen_canh_2d(m: &str) -> &'static str {
    match m {
        "mo_dan" => "mo_dan",
        "fade" => "fade",
        // j/l-cut là cắt hình kèm âm thanh lệch: hình vẫn là cắt thẳng.
        _ => "cat",
    }
}

fn liet_ke(ds: Vec<&str>) -> Value {
    json!({"type": "string", "enum": ds})
}

/// Schema (strict) phần điện ảnh của MỘT shot trong kịch bản Claude.
pub fn schema() -> Value {
    let chuoi = json!({"type": "string"});
    let thuoc_tinh = json!({
        "canh": {"type": "integer"},
        "co_canh": liet_ke(ma_co_canh()),
        "goc_may": liet_ke(ma_goc_may()),
        "tieu_cu_mm": {"type": "integer"},
        "chuyen_dong_may": liet_ke(ma_chuyen_dong_may()),
        "bo_cuc": liet_ke(BO_CUC.to_vec()),
        "anh_sang": liet_ke(ANH_SANG.to_vec()),
        "nhiet_mau_k": {"type": "integer"},
        "do_sau_truong_anh": liet_ke(DO_SAU.to_vec()),
        "chuyen_canh": liet_ke(CHUYEN_CANH.to_vec()),
        "huong_truc": liet_ke(HUONG_TRUC.to_vec()),
        "thoi_gian": liet_ke(THOI_GIAN.to_vec()),
        "boi_canh": chuoi,
        "nhan_vat": {"type": "array", "items": chuoi},
        "dao_cu": {"type": "array", "items": chuoi},
        "dien_xuat": chuoi,
        "cam_xuc": chuoi,
        "ly_do_nghe_thuat": chuoi,
        "muc_dich_ke_chuyen": chuoi,
    });
    let bat_buoc: Vec<String> = thuoc_tinh.as_object().unwrap().keys().cloned().collect();
    json!({"type": "object", "properties": thuoc_tinh, "required": bat_buoc, "additionalProperties": false})
}

/// Hướng dẫn cho biên kịch + đạo diễn hình ảnh (nối vào system prompt bước 4).
pub const HUONG_DAN: &str = "Mỗi shot có khối dien_anh do đạo diễn và đạo diễn hình ảnh quyết định: \
canh là số thứ tự phân cảnh liên tục (cùng địa điểm, cùng thời gian), tăng dần; \
co_canh, goc_may, tieu_cu_mm (12-300, tương đương full-frame, hợp với cỡ cảnh), chuyen_dong_may, bo_cuc, anh_sang, nhiet_mau_k (1800-12000), do_sau_truong_anh; \
chuyen_canh là cách chuyển SANG shot này; huong_truc là hướng nhìn/di chuyển trên màn hình để giữ luật 180 độ trong cùng phân cảnh \
(đổi hướng trong cùng phân cảnh chỉ khi có lý do rõ và nêu trong ly_do_nghe_thuat); \
thoi_gian là thời điểm trong ngày; boi_canh, nhan_vat, dao_cu ghi ĐÚNG tên trong Visual Bible (nhân vật xuất hiện trong khung hình, kể cả người nói); \
dien_xuat là chỉ dẫn diễn xuất cụ thể (tư thế, ánh mắt, nhịp thở, động tác), cam_xuc là cảm xúc chủ đạo của shot; \
ly_do_nghe_thuat giải thích VÌ SAO chọn cỡ cảnh, góc máy, ống kính, chuyển động, ánh sáng này; \
muc_dich_ke_chuyen nói shot này phục vụ câu chuyện thế nào (thông tin gì, cảm xúc gì, đẩy xung đột ra sao). \
Mở phân cảnh mới nên có một shot thiết lập không gian (EWS/WS/FS) trừ khi cố ý giấu không gian; \
tránh hai shot liền nhau cùng cỡ cảnh, cùng góc máy, cùng nhân vật (jump cut) trừ khi cố ý và nêu lý do.";

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

/// Lỗi CỨNG của khối dien_anh (từ chối phản hồi Claude). Lỗi tay nghề (jump cut, 180 độ, ống kính lệch
/// cỡ cảnh...) không làm hỏng phản hồi: QA từng shot chấm và chặn ở bản dựng cuối.
pub fn kiem(da: &Value) -> Vec<String> {
    let mut loi = vec![];
    if !da.is_object() {
        return vec!["thiếu khối dien_anh".into()];
    }
    let trong = |k: &str, ds: &[&str]| ds.contains(&s(da, k));
    if !trong("co_canh", &ma_co_canh()) {
        loi.push(format!("cỡ cảnh lạ {}", da["co_canh"]));
    }
    if !trong("goc_may", &ma_goc_may()) {
        loi.push(format!("góc máy lạ {}", da["goc_may"]));
    }
    if !trong("chuyen_dong_may", &ma_chuyen_dong_may()) {
        loi.push(format!("chuyển động máy lạ {}", da["chuyen_dong_may"]));
    }
    for (k, ds) in [
        ("bo_cuc", &BO_CUC[..]),
        ("anh_sang", &ANH_SANG[..]),
        ("do_sau_truong_anh", &DO_SAU[..]),
        ("chuyen_canh", &CHUYEN_CANH[..]),
        ("huong_truc", &HUONG_TRUC[..]),
        ("thoi_gian", &THOI_GIAN[..]),
    ] {
        if !trong(k, ds) {
            loi.push(format!("{k} lạ {}", da[k]));
        }
    }
    match da["tieu_cu_mm"].as_u64() {
        Some(t) if (TIEU_CU_MIN..=TIEU_CU_MAX).contains(&t) => {}
        _ => loi.push(format!(
            "tiêu cự {} ngoài {TIEU_CU_MIN}-{TIEU_CU_MAX} mm",
            da["tieu_cu_mm"]
        )),
    }
    match da["nhiet_mau_k"].as_u64() {
        Some(k) if (1800..=12000).contains(&k) => {}
        _ => loi.push(format!(
            "nhiệt màu {} ngoài 1800-12000 K",
            da["nhiet_mau_k"]
        )),
    }
    if da["canh"].as_u64().is_none_or(|c| c == 0) {
        loi.push("thiếu số phân cảnh (canh >= 1)".into());
    }
    for k in ["ly_do_nghe_thuat", "muc_dich_ke_chuyen"] {
        if s(da, k).trim().chars().count() < LY_DO_TOI_THIEU {
            loi.push(format!("{k} trống hoặc quá ngắn"));
        }
    }
    loi
}

/// Khối điện ảnh mặc định cho kịch bản giả lập (0 đồng): luân phiên cỡ cảnh hợp lệ, ghi rõ là giả lập.
pub fn gia_lap(chuong: usize, thu_tu: usize, la_tieu_de: bool) -> Value {
    const VONG: [(&str, &str, u64, &str); 4] = [
        ("WS", "ngang_mat", 24, "dolly_vao"),
        ("MS", "ngang_mat", 50, "pan_phai"),
        ("CU", "thap", 85, "dolly_ra"),
        ("MCU", "cao", 50, "pan_trai"),
    ];
    let (co, goc, tc, cd) = if la_tieu_de {
        ("EWS", "chim_bay", 18, "dolly_vao")
    } else {
        VONG[(chuong + thu_tu) % VONG.len()]
    };
    json!({"canh": chuong + 1, "co_canh": co, "goc_may": goc, "tieu_cu_mm": tc, "chuyen_dong_may": cd,
        "bo_cuc": "mot_phan_ba", "anh_sang": "tu_nhien", "nhiet_mau_k": 5600, "do_sau_truong_anh": "vua",
        "chuyen_canh": if thu_tu == 0 { "fade" } else { "cat" }, "huong_truc": "trung_lap", "thoi_gian": "khong_ro",
        "boi_canh": "", "nhan_vat": [], "dao_cu": [], "dien_xuat": "", "cam_xuc": "",
        "ly_do_nghe_thuat": "giả lập: chưa có quyết định của đạo diễn",
        "muc_dich_ke_chuyen": "giả lập: chưa có phân tích kể chuyện", "gia_lap": true})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mau() -> Value {
        json!({"canh": 1, "co_canh": "CU", "goc_may": "thap", "tieu_cu_mm": 85, "chuyen_dong_may": "dolly_vao",
            "bo_cuc": "mot_phan_ba", "anh_sang": "low_key", "nhiet_mau_k": 3200, "do_sau_truong_anh": "nong",
            "chuyen_canh": "cat", "huong_truc": "trai_sang_phai", "thoi_gian": "dem", "boi_canh": "Cửa hàng",
            "nhan_vat": ["Tô Bình"], "dao_cu": [], "dien_xuat": "mắt nheo lại, hít một hơi ngắn", "cam_xuc": "nghi ngờ",
            "ly_do_nghe_thuat": "máy thấp và 85mm tách nhân vật khỏi nền, cho thấy quyết tâm",
            "muc_dich_ke_chuyen": "khán giả thấy Tô Bình bắt đầu nghi ngờ vị khách"})
    }

    #[test]
    fn khoi_hop_le_khong_loi_va_schema_du_truong() {
        assert!(kiem(&mau()).is_empty(), "{:?}", kiem(&mau()));
        let sc = schema();
        for k in mau().as_object().unwrap().keys() {
            assert!(sc["properties"].get(k).is_some(), "schema thiếu {k}");
        }
        assert_eq!(
            sc["required"].as_array().unwrap().len(),
            mau().as_object().unwrap().len()
        );
    }

    #[test]
    fn bat_loi_cung() {
        let mut v = mau();
        v["co_canh"] = json!("XL");
        v["tieu_cu_mm"] = json!(5);
        v["ly_do_nghe_thuat"] = json!("đẹp");
        v["canh"] = json!(0);
        let l = kiem(&v);
        assert_eq!(l.len(), 4, "{l:?}");
        assert_eq!(kiem(&Value::Null), vec!["thiếu khối dien_anh"]);
    }

    #[test]
    fn quy_doi_2d_luon_hop_le_voi_trinh_dung() {
        for (m, _) in CHUYEN_DONG_MAY {
            assert!(
                ["tinh", "zoom_in", "zoom_out", "pan_trai", "pan_phai"]
                    .contains(&chuyen_dong_2d(m))
            );
        }
        for m in CHUYEN_CANH {
            assert!(["cat", "fade", "mo_dan"].contains(&chuyen_canh_2d(m)));
        }
    }

    #[test]
    fn gia_lap_qua_kiem_cung_nhung_danh_dau() {
        for i in 0..6 {
            let v = gia_lap(i, i, i == 0);
            assert!(kiem(&v).is_empty(), "{:?}", kiem(&v));
            assert_eq!(v["gia_lap"], true);
        }
    }
}
