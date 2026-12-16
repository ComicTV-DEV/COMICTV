//! Bảy cuốn Bible điện ảnh (0 đồng, chỉ đọc dữ liệu đã có): Character, Environment, Prop, Animation,
//! Camera, Lighting, Color. Ghi ở `03_so_tay_the_gioi/bible_dien_anh/`.
//!
//! Nguồn, theo thứ tự ưu tiên:
//! 1. `cau_hinh.json` mục `phim` - quyết định của chủ dự án (tỷ lệ cơ thể, màu nhận diện, bộ ống kính,
//!    bảng màu...). Thứ người đã chốt luôn thắng thứ máy suy ra.
//! 2. Hồ sơ tiền kỳ của hội đồng (`03_so_tay_the_gioi/ho_so_tien_ky`), nếu đã xuất.
//! 3. Visual Bible bước 2.
//! 4. Kịch bản bước 4 (khối `dien_anh` của từng shot) để thống kê cách dùng máy và ánh sáng thực tế.
//!
//! Mục nào chưa có dữ liệu thì ghi vào `can_bo_sung`, KHÔNG bịa. QA từng shot (`qa_phim`) dùng các
//! Bible này để kiểm tính nhất quán; mỗi Bible có mã băm để biết shot đã duyệt theo bản nào.

use crate::cau_hinh::CauHinh;
use crate::dien_anh;
use crate::du_an::DuAn;
use crate::loi::KetQua;
use crate::quy_trinh::CAC_BUOC;
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, json_on_dinh, sha256_bytes};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub const THU_MUC: &str = "03_so_tay_the_gioi/bible_dien_anh";
const HO_SO_TIEN_KY: &str = "03_so_tay_the_gioi/ho_so_tien_ky";

pub const TEN_BIBLE: [(&str, &str); 7] = [
    ("nhan_vat", "Character Bible"),
    ("moi_truong", "Environment Bible"),
    ("dao_cu", "Prop Bible"),
    ("hoat_hinh", "Animation Bible"),
    ("camera", "Camera Bible"),
    ("anh_sang", "Lighting Bible"),
    ("mau_sac", "Color Bible"),
];

/// Khoảng nhiệt màu (K) hợp lý theo thời điểm, dùng khi chủ dự án chưa đặt `phim.anh_sang`.
pub fn khoang_nhiet_mau(thoi_gian: &str) -> Option<(u64, u64)> {
    Some(match thoi_gian {
        "binh_minh" => (2800, 4500),
        "ngay" => (4800, 7000),
        "hoang_hon" => (2000, 3800),
        // Đêm: ánh trăng lạnh (cao) hoặc đèn/đuốc ấm (thấp): khoảng rộng.
        "dem" => (1800, 9000),
        "trong_nha" => (2200, 5600),
        _ => return None,
    })
}

fn phim(cfg: &CauHinh) -> &Value {
    &cfg.chung["phim"]
}

fn doc(da: &DuAn, rel: &str) -> Option<Value> {
    da.p(rel).ok().and_then(|p| doc_json(&p).ok())
}

fn chuoi_ds(v: &Value) -> Vec<String> {
    // Hồ sơ tiền kỳ lưu [{gia_tri, chuong}], Visual Bible lưu chuỗi nối bằng "; ".
    match v {
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x["gia_tri"].as_str().or(x.as_str()).map(String::from))
            .filter(|s| !s.trim().is_empty())
            .collect(),
        Value::String(s) => s
            .split("; ")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect(),
        _ => vec![],
    }
}

/// Bảng tên -> bản ghi gốc, gộp Visual Bible (bước 2) và hồ sơ tiền kỳ (hội đồng).
fn gop_nguon(
    vb: &[Value],
    hs: &[Value],
    truong: &[&str],
) -> Vec<(String, BTreeMap<String, Vec<String>>, Value)> {
    let mut ra: Vec<(String, BTreeMap<String, Vec<String>>, Value)> = vec![];
    for nguon in [vb, hs] {
        for x in nguon {
            let Some(ten) = x["ten"].as_str().map(str::trim).filter(|t| !t.is_empty()) else {
                continue;
            };
            let vi_tri = match ra.iter().position(|(t, _, _)| t == ten) {
                Some(i) => i,
                None => {
                    ra.push((ten.to_string(), BTreeMap::new(), x.clone()));
                    ra.len() - 1
                }
            };
            for k in truong {
                let ds = ra[vi_tri].1.entry(k.to_string()).or_default();
                for g in chuoi_ds(&x[*k]) {
                    if !ds.contains(&g) {
                        ds.push(g);
                    }
                }
            }
        }
    }
    ra
}

fn mang(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn dau_tien(m: &BTreeMap<String, Vec<String>>, k: &str) -> String {
    m.get(k)
        .and_then(|d| d.first())
        .cloned()
        .unwrap_or_default()
}

fn can_bo_sung(o: &Value, khoa: &[&str]) -> Vec<String> {
    khoa.iter()
        .filter(|k| match &o[**k] {
            Value::Null => true,
            Value::String(s) => s.trim().is_empty(),
            Value::Array(a) => a.is_empty(),
            _ => false,
        })
        .map(|k| k.to_string())
        .collect()
}

fn character_bible(cfg: &CauHinh, vb: &Value, hs: Option<&Value>) -> Value {
    let truong = ["vai_tro", "tuoi", "ngoai_hinh", "trang_phuc", "tinh_cach"];
    let ds_hs = hs.map(|h| mang(&h["nhan_vat"])).unwrap_or_default();
    let chot = &phim(cfg)["nhan_vat"];
    let nv: Vec<Value> = gop_nguon(&mang(&vb["nhan_vat"]), &ds_hs, &truong)
        .into_iter()
        .enumerate()
        .map(|(i, (ten, m, _))| {
            let c = &chot[&ten];
            let ngoai_hinh = m.get("ngoai_hinh").cloned().unwrap_or_default();
            let trang_phuc: Vec<Value> = m
                .get("trang_phuc")
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(j, mo_ta)| json!({"id": format!("nv_{:02}_tp{:02}", i + 1, j + 1), "mo_ta": mo_ta}))
                .collect();
            let mut o = json!({
                "id": format!("nv_{:02}", i + 1), "ten": ten,
                "vai_tro": dau_tien(&m, "vai_tro"), "tuoi": dau_tien(&m, "tuoi"),
                "tinh_cach": dau_tien(&m, "tinh_cach"),
                // Ngoại hình CHUẨN để vẽ: người chốt trong cấu hình thắng; nếu không, bản đầu tiên.
                "ngoai_hinh_chuan": c["ngoai_hinh"].as_str().map(String::from)
                    .unwrap_or_else(|| ngoai_hinh.first().cloned().unwrap_or_default()),
                "ngoai_hinh_khac_nhau": if ngoai_hinh.len() > 1 { json!(ngoai_hinh) } else { json!([]) },
                "trang_phuc": trang_phuc,
                "chieu_cao_dau": c["chieu_cao_dau"].clone(),
                "chieu_cao_cm": c["chieu_cao_cm"].clone(),
                "mau_nhan_dang": c["mau_nhan_dang"].clone(),
                "dac_diem_khong_doi": c["dac_diem_khong_doi"].clone(),
                "giong_noi": c["giong_noi"].clone(),
                "anh_tham_chieu": c["anh_tham_chieu"].clone(),
                // Mô hình 3D của nhân vật (GLB/glTF do người chọn, ví dụ tải từ Meshy): animatic dùng thay khối.
                "mo_hinh_3d": c["mo_hinh_3d"].clone(),
                // Tên động tác (animation) trong tệp GLB có xương để chạy lặp trong shot; trống = động tác đầu tiên.
                "dong_tac": c["dong_tac"].clone(),
            });
            let thieu = can_bo_sung(
                &o,
                &["ngoai_hinh_chuan", "trang_phuc", "chieu_cao_dau", "mau_nhan_dang", "anh_tham_chieu"],
            );
            o["can_bo_sung"] = json!(thieu);
            if !o["ngoai_hinh_khac_nhau"].as_array().is_none_or(Vec::is_empty) {
                o["can_nguoi_chot"] = json!("ngoại hình mô tả khác nhau giữa các chương: ghi bản chuẩn vào phim.nhan_vat.<tên>.ngoai_hinh");
            }
            o
        })
        .collect();
    json!({"loai": "character_bible", "quy_tac": [
        "Ngoại hình, tỷ lệ cơ thể, màu nhận diện và đặc điểm không đổi giữ nguyên ở mọi shot, mọi tập.",
        "Đổi trang phục chỉ khi truyện có lý do; shot ghi rõ trang phục nào (id).",
        "Ảnh tham chiếu (turnaround trước/nghiêng/sau) là chuẩn để vẽ và dựng 3D."],
        "nhan_vat": nv})
}

fn environment_bible(cfg: &CauHinh, vb: &Value, hs: Option<&Value>) -> Value {
    let ds_hs = hs.map(|h| mang(&h["dia_diem"])).unwrap_or_default();
    let chot = &phim(cfg)["moi_truong"];
    let ds: Vec<Value> = gop_nguon(
        &mang(&vb["boi_canh"]),
        &ds_hs,
        &["mo_ta", "kien_truc", "thoi_diem"],
    )
    .into_iter()
    .enumerate()
    .map(|(i, (ten, m, _))| {
        let c = &chot[&ten];
        let mut o = json!({"id": format!("bc_{:02}", i + 1), "ten": ten,
                "mo_ta": m.get("mo_ta").cloned().unwrap_or_default(),
                "kien_truc": m.get("kien_truc").cloned().unwrap_or_default(),
                "thoi_diem": m.get("thoi_diem").cloned().unwrap_or_default(),
                "ty_le_khong_gian": c["ty_le_khong_gian"].clone(),
                "so_do_mat_bang": c["so_do_mat_bang"].clone(),
                "anh_tham_chieu": c["anh_tham_chieu"].clone()});
        o["can_bo_sung"] = json!(can_bo_sung(
            &o,
            &["mo_ta", "kien_truc", "so_do_mat_bang", "anh_tham_chieu"]
        ));
        o
    })
    .collect();
    json!({"loai": "environment_bible", "quy_tac": [
        "Kiến trúc, bố trí, vật cố định của một địa điểm không đổi giữa các cảnh trừ khi truyện có sự kiện làm đổi.",
        "Mỗi địa điểm có sơ đồ mặt bằng để đặt máy và giữ trục 180 độ."], "dia_diem": ds})
}

fn prop_bible(cfg: &CauHinh, vb: &Value, hs: Option<&Value>) -> Value {
    let ds_hs: Vec<Value> = hs
        .map(|h| {
            h["nhom"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .flat_map(mang)
                .collect()
        })
        .unwrap_or_default();
    let chot = &phim(cfg)["dao_cu"];
    let ds: Vec<Value> = gop_nguon(&mang(&vb["dao_cu"]), &ds_hs, &["loai", "mo_ta", "chu_so_huu"])
        .into_iter()
        .enumerate()
        .map(|(i, (ten, m, _))| {
            let c = &chot[&ten];
            let mut o = json!({"id": format!("dc_{:02}", i + 1), "ten": ten, "loai": dau_tien(&m, "loai"),
                "mo_ta": m.get("mo_ta").cloned().unwrap_or_default(),
                "chu_so_huu": m.get("chu_so_huu").cloned().unwrap_or_default(),
                "kich_thuoc_cm": c["kich_thuoc_cm"].clone(), "anh_tham_chieu": c["anh_tham_chieu"].clone()});
            o["can_bo_sung"] = json!(can_bo_sung(&o, &["mo_ta", "kich_thuoc_cm", "anh_tham_chieu"]));
            o
        })
        .collect();
    json!({"loai": "prop_bible", "quy_tac": [
        "Hình dạng, kích thước, màu, trạng thái (mới/hỏng) và người cầm giữ nhất quán giữa các shot.",
        "Vật đổi tay hoặc đổi trạng thái phải có sự kiện trong truyện."], "dao_cu": ds})
}

fn animation_bible(cfg: &CauHinh) -> Value {
    let h = &phim(cfg)["hoat_hinh"];
    let lay = |k: &str, md: Value| if h[k].is_null() { md } else { h[k].clone() };
    json!({"loai": "animation_bible",
        "phong_cach": lay("phong_cach", json!("hoạt hình 3D cách điệu, tỷ lệ bán thực (semi-realistic), diễn xuất rõ ràng")),
        "fps": lay("fps", json!(cfg.chung["media"]["fps"].as_u64().unwrap_or(24))),
        "nhip_khung": lay("nhip_khung", json!("animate on 1s cho chuyển động nhanh, on 2s cho diễn xuất mặt nếu theo phong cách anime")),
        "nguyen_tac": lay("nguyen_tac", json!(["anticipation (lấy đà) trước mọi động tác lớn", "follow-through và overlap cho tóc, áo, đuôi sủng thú",
            "slow in / slow out, tránh chuyển động tuyến tính", "arc: tay, đầu, vũ khí đi theo đường cong",
            "trọng lượng: vật nặng chậm khởi động, dừng có quán tính", "giữ silhouette đọc được ở mọi tư thế chính"])),
        "khau_hinh": lay("khau_hinh", json!({"bo_viseme": ["A", "B", "C", "D", "E", "F", "G", "H", "X"],
            "ghi_chu": "bộ 9 hình miệng kiểu Preston Blair (như Rhubarb Lip Sync); tiếng Việt cần kiểm thêm thanh điệu và nguyên âm đôi"})),
        "vat_ly": lay("vat_ly", json!(["chân chạm đất không trượt (foot contact)", "không xuyên vật thể (tay xuyên bàn, áo xuyên người)",
            "vải, tóc mô phỏng hoặc có lớp phụ động", "va chạm có phản lực, bụi hoặc biến dạng"])),
        "can_bo_sung": if h.is_null() { json!(["phim.hoat_hinh: chủ dự án chưa chốt phong cách; đang dùng mặc định"]) } else { json!([]) }})
}

fn camera_bible(cfg: &CauHinh, shots: &[Value]) -> Value {
    let c = &phim(cfg)["camera"];
    let ong_kinh = if c["bo_ong_kinh"].is_array() {
        c["bo_ong_kinh"].clone()
    } else {
        json!([14, 18, 24, 35, 50, 85, 135])
    };
    let mut dung_co: BTreeMap<String, u64> = BTreeMap::new();
    let mut dung_cd: BTreeMap<String, u64> = BTreeMap::new();
    for s in shots {
        let d = &s["dien_anh"];
        if d["gia_lap"] == true {
            continue;
        }
        if let Some(k) = d["co_canh"].as_str() {
            *dung_co.entry(k.into()).or_default() += 1;
        }
        if let Some(k) = d["chuyen_dong_may"].as_str() {
            *dung_cd.entry(k.into()).or_default() += 1;
        }
    }
    json!({"loai": "camera_bible", "bo_ong_kinh_mm": ong_kinh,
        "khoang_tieu_cu_theo_co_canh": dien_anh::CO_CANH.iter().map(|(m, nhan)| {
            let (a, b) = dien_anh::khoang_tieu_cu(m);
            json!({"co_canh": m, "nhan": nhan, "tu_mm": a, "den_mm": b})
        }).collect::<Vec<_>>(),
        "goc_may": dien_anh::GOC_MAY.iter().map(|(m, y)| json!({"ma": m, "y_nghia": y})).collect::<Vec<_>>(),
        "chuyen_dong_may": dien_anh::CHUYEN_DONG_MAY.iter().map(|(m, y)| json!({"ma": m, "y_nghia": y, "ban_2d": dien_anh::chuyen_dong_2d(m)})).collect::<Vec<_>>(),
        "quy_tac": [
            "Luật 180 độ: trong một phân cảnh giữ hướng trục; vượt trục phải có shot trung gian hoặc lý do ghi rõ.",
            "Không jump cut: hai shot liền nhau phải khác cỡ cảnh ít nhất hai bậc hoặc khác góc máy ít nhất 30 độ.",
            "Mở phân cảnh bằng shot thiết lập (EWS/WS/FS) trừ khi cố ý giấu không gian.",
            "Mỗi shot có lý do nghệ thuật và mục đích kể chuyện.",
            "Bố cục an toàn cho cả 16:9 và 9:16: chủ thể chính trong vùng giữa 56% chiều ngang."],
        "ty_le_khung": ["16_9", "9_16"],
        "thong_ke_kich_ban": {"co_canh": dung_co, "chuyen_dong_may": dung_cd}})
}

fn lighting_bible(cfg: &CauHinh, shots: &[Value]) -> Value {
    let a = &phim(cfg)["anh_sang"];
    let preset: Vec<Value> = dien_anh::THOI_GIAN
        .iter()
        .filter_map(|t| {
            let (lo, hi) = a[*t]["nhiet_mau_k"]
                .as_array()
                .and_then(|v| Some((v.first()?.as_u64()?, v.get(1)?.as_u64()?)))
                .or_else(|| khoang_nhiet_mau(t))?;
            Some(json!({"thoi_gian": t, "nhiet_mau_k": [lo, hi], "kieu_mac_dinh": a[*t]["kieu"].as_str().unwrap_or(match *t {
                "dem" => "low_key", "hoang_hon" | "binh_minh" => "nguoc_sang", "trong_nha" => "anh_sang_thuc_te", _ => "tu_nhien"})}))
        })
        .collect();
    // Ánh sáng thực tế đầu tiên của mỗi (địa điểm, thời điểm) trong kịch bản: chuẩn continuity.
    let mut chuan: BTreeMap<String, Value> = BTreeMap::new();
    for s in shots {
        let d = &s["dien_anh"];
        if d["gia_lap"] == true || d["boi_canh"].as_str().is_none_or(str::is_empty) {
            continue;
        }
        let k = format!(
            "{}|{}",
            d["boi_canh"].as_str().unwrap_or(""),
            d["thoi_gian"].as_str().unwrap_or("")
        );
        chuan.entry(k).or_insert_with(|| {
            json!({"boi_canh": d["boi_canh"], "thoi_gian": d["thoi_gian"],
            "anh_sang": d["anh_sang"], "nhiet_mau_k": d["nhiet_mau_k"], "shot_dau": s["ma_shot"]})
        });
    }
    json!({"loai": "lighting_bible", "theo_thoi_gian": preset, "chuan_theo_dia_diem": chuan.into_values().collect::<Vec<_>>(),
        "quy_tac": ["Cùng địa điểm và thời điểm thì giữ hướng nguồn sáng chính, kiểu ánh sáng và nhiệt màu (lệch dưới 1.500 K).",
            "Đổi ánh sáng trong phân cảnh phải có nguồn gây ra (đèn bật, mây che, phép thuật)."]})
}

fn color_bible(cfg: &CauHinh, nv: &Value) -> Value {
    let m = &phim(cfg)["mau_sac"];
    let theo_nv: Vec<Value> = mang(&nv["nhan_vat"])
        .iter()
        .map(|n| json!({"nhan_vat": n["ten"], "mau_nhan_dang": n["mau_nhan_dang"]}))
        .collect();
    let thieu_bang = m["bang_mau_chung"].as_array().is_none_or(Vec::is_empty);
    json!({"loai": "color_bible",
        "bang_mau_chung": m["bang_mau_chung"].clone(),
        "theo_cam_xuc": if m["theo_cam_xuc"].is_object() { m["theo_cam_xuc"].clone() } else { json!({
            "binh_yen": "ấm, bão hòa vừa, tương phản thấp", "cang_thang": "lạnh, tương phản cao, bóng sâu",
            "nguy_hiem": "đỏ/cam nhấn trên nền tối", "buon": "giảm bão hòa, xanh xám", "chien_thang": "vàng ấm, sáng, bão hòa cao"}) },
        "theo_nhan_vat": theo_nv,
        "chuan_hau_ky": m["chuan_hau_ky"].as_str().unwrap_or("Rec.709, gamma 2.4 cho YouTube; LUT chung cho cả tập"),
        "can_bo_sung": if thieu_bang { json!(["phim.mau_sac.bang_mau_chung (5-7 mã màu hex)"]) } else { json!([]) }})
}

/// Thư mục ảnh tham chiếu nhân vật do app tạo (Gemini) và mục lục của nó.
pub const THU_MUC_THAM_CHIEU: &str = "03_so_tay_the_gioi/bible_dien_anh/tham_chieu";
pub const REL_MUC_LUC_THAM_CHIEU: &str =
    "03_so_tay_the_gioi/bible_dien_anh/tham_chieu/muc_luc.json";

/// Nhân vật chưa có ảnh tham chiếu do người chốt thì lấy ảnh app đã tạo (nếu còn tệp), và bỏ
/// "anh_tham_chieu" khỏi danh sách cần bổ sung. Ảnh người chốt luôn thắng.
fn gan_tham_chieu_da_tao(da: &DuAn, nv: &mut Value) {
    let Some(ml) = doc(da, REL_MUC_LUC_THAM_CHIEU) else {
        return;
    };
    for n in nv["nhan_vat"].as_array_mut().into_iter().flatten() {
        let co_san = match &n["anh_tham_chieu"] {
            Value::String(s) => !s.trim().is_empty(),
            Value::Array(a) => !a.is_empty(),
            _ => false,
        };
        if co_san {
            continue;
        }
        let Some(m) = mang(&ml["nhan_vat"])
            .into_iter()
            .find(|m| m["ten"] == n["ten"] && m["anh"].is_string())
        else {
            continue;
        };
        let rel = m["anh"].as_str().unwrap_or("").to_string();
        if !da.p(&rel).is_ok_and(|p| p.is_file()) {
            continue;
        }
        n["anh_tham_chieu"] = json!(rel);
        n["anh_tham_chieu_nguon"] = json!("tao_boi_app");
        if let Some(cb) = n["can_bo_sung"].as_array_mut() {
            cb.retain(|x| x != "anh_tham_chieu");
        }
    }
}

/// Nhân vật chưa có mô hình 3D do người chọn thì dùng mô hình app đã tạo qua Meshy (nếu còn tệp).
fn gan_mo_hinh_da_tao(da: &DuAn, nv: &mut Value) {
    let Some(ml) = doc(da, crate::mo_hinh_3d::REL_MUC_LUC) else {
        return;
    };
    for n in nv["nhan_vat"].as_array_mut().into_iter().flatten() {
        if n["mo_hinh_3d"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
        {
            continue;
        }
        // Nhân vật có động tác chọn trong Bible: dùng bản Meshy có động tác đi (bản có xương thường đứng yên).
        let muon_dong_tac = n["dong_tac"].as_str().is_some_and(|s| !s.trim().is_empty());
        let Some(rel) = mang(&ml["nhan_vat"])
            .into_iter()
            .find(|m| m["ten"] == n["ten"])
            .and_then(|m| {
                let di_bo = m["tep_di_bo"]
                    .as_str()
                    .filter(|r| muon_dong_tac && da.p(r).is_ok_and(|p| p.is_file()));
                di_bo.or(m["tep"].as_str()).map(String::from)
            })
        else {
            continue;
        };
        if da.p(&rel).is_ok_and(|p| p.is_file()) {
            n["mo_hinh_3d"] = json!(rel);
            n["mo_hinh_3d_nguon"] = json!("tao_boi_app");
        }
    }
}

/// Dựng 7 Bible từ dữ liệu hiện có (không ghi file).
pub fn dung(cfg: &CauHinh, da: &DuAn) -> KetQua<Vec<(&'static str, Value)>> {
    let vb = doc(da, CAC_BUOC[1].moc).unwrap_or(json!({}));
    let hs_nv = doc(da, &format!("{HO_SO_TIEN_KY}/character_bible.json"));
    let hs_bc = doc(da, &format!("{HO_SO_TIEN_KY}/location_bible.json"));
    let hs_dc = doc(da, &format!("{HO_SO_TIEN_KY}/prop_bible.json"));
    let shots = doc(da, CAC_BUOC[3].moc)
        .map(|k| mang(&k["shots"]))
        .unwrap_or_default();
    let mut nv = character_bible(cfg, &vb, hs_nv.as_ref());
    gan_tham_chieu_da_tao(da, &mut nv);
    gan_mo_hinh_da_tao(da, &mut nv);
    let mau = color_bible(cfg, &nv);
    Ok(vec![
        ("nhan_vat", nv),
        ("moi_truong", environment_bible(cfg, &vb, hs_bc.as_ref())),
        ("dao_cu", prop_bible(cfg, &vb, hs_dc.as_ref())),
        ("hoat_hinh", animation_bible(cfg)),
        ("camera", camera_bible(cfg, &shots)),
        ("anh_sang", lighting_bible(cfg, &shots)),
        ("mau_sac", mau),
    ])
}

/// Đếm mục còn thiếu trong một Bible (để báo người cần bổ sung gì).
fn so_thieu(v: &Value) -> usize {
    let mut n = v["can_bo_sung"].as_array().map_or(0, Vec::len);
    for k in ["nhan_vat", "dia_diem", "dao_cu"] {
        n += v[k]
            .as_array()
            .into_iter()
            .flatten()
            .map(|x| x["can_bo_sung"].as_array().map_or(0, Vec::len))
            .sum::<usize>();
    }
    n
}

/// Dựng và ghi 7 Bible + mục lục (mã băm từng cuốn). Trả về mục lục.
pub fn ghi(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let vb = doc(da, CAC_BUOC[1].moc);
    let nguon = vb
        .as_ref()
        .and_then(|v| v["nguon_tao"].as_str().map(String::from))
        .unwrap_or_else(|| "chua_co".into());
    let mut muc_luc = vec![];
    for (ma, v) in dung(cfg, da)? {
        let rel = format!("{THU_MUC}/{ma}.json");
        let sha = sha256_bytes(&json_on_dinh(&v));
        let mut v = v;
        v["nguon_visual_bible"] = json!(nguon);
        ghi_json_nguyen_tu(&da.p(&rel)?, &v)?;
        let ten = TEN_BIBLE
            .iter()
            .find(|(m, _)| *m == ma)
            .map_or("", |(_, t)| *t);
        muc_luc.push(json!({"ma": ma, "ten": ten, "tep": rel, "sha256": sha, "so_muc_can_bo_sung": so_thieu(&v)}));
    }
    let ml = json!({"project_id": da.project_id, "tao_luc": bay_gio_utc(), "nguon_visual_bible": nguon,
        "ghi_chu": "Chốt thông tin trong 01_cau_hinh/cau_hinh.json mục \"phim\" rồi chạy lại; mục do người chốt luôn thắng.",
        "bible": muc_luc});
    ghi_json_nguyen_tu(&da.p(&format!("{THU_MUC}/muc_luc.json"))?, &ml)?;
    Ok(ml)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gop_nguon_khong_trung_va_tach_chuoi() {
        let vb = vec![json!({"ten": "Tô Bình", "ngoai_hinh": "tóc đen; mắt sáng"})];
        let hs = vec![
            json!({"ten": "Tô Bình", "ngoai_hinh": [{"gia_tri": "tóc đen", "chuong": ["a"]}, {"gia_tri": "cao gầy", "chuong": ["b"]}]}),
        ];
        let g = gop_nguon(&vb, &hs, &["ngoai_hinh"]);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].1["ngoai_hinh"], vec!["tóc đen", "mắt sáng", "cao gầy"]);
    }

    #[test]
    fn can_bo_sung_chi_lay_truong_rong() {
        let o = json!({"a": "", "b": [], "c": null, "d": "x", "e": [1]});
        assert_eq!(
            can_bo_sung(&o, &["a", "b", "c", "d", "e"]),
            vec!["a", "b", "c"]
        );
    }

    #[test]
    fn khoang_nhiet_mau_hop_ly() {
        for t in dien_anh::THOI_GIAN {
            if let Some((a, b)) = khoang_nhiet_mau(t) {
                assert!(a < b && a >= 1800 && b <= 12000);
            }
        }
        assert!(khoang_nhiet_mau("khong_ro").is_none());
    }
}
