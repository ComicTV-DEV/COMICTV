//! QA điện ảnh từng shot: 10 tiêu chí (diễn xuất, chuyển động, vật lý, camera, ánh sáng, bố cục,
//! continuity, cảm xúc, âm thanh, hình ảnh), mỗi lỗi có mức độ, bằng chứng và phương án sửa.
//!
//! Hai lớp duyệt, không lớp nào tự mở cho bản dựng cuối:
//! 1. Máy (0 đồng, chạy lại bao nhiêu lần cũng được): kiểm luật nghề kiểm được bằng dữ liệu - jump cut,
//!    luật 180 độ, shot thiết lập, ống kính hợp cỡ cảnh, nhất quán địa điểm/thời gian/ánh sáng trong
//!    phân cảnh, tên khớp Bible, có chỉ dẫn diễn xuất, lời đọc kịp thời lượng, có hình thật.
//!    Tiêu chí cần MẮT (chuyển động, vật lý) máy không chấm: để `null`, không giả vờ đạt.
//! 2. Người: chủ dự án xem shot rồi duyệt (`duyet-shot`). Chỉ duyệt được shot không còn lỗi P0/P1.
//!    Phê duyệt gắn mã băm của shot (kịch bản + khối điện ảnh + ảnh + mục Bible liên quan): shot đổi
//!    thì phê duyệt cũ hết hiệu lực.
//!
//! Cổng xuất bản (bước 9) chặn khi còn bất kỳ shot nào chưa "da_duyet".

use crate::bible_phim;
use crate::cau_hinh::CauHinh;
use crate::dien_anh;
use crate::dieu_phoi::BoDieuPhoi;
use crate::du_an::DuAn;
use crate::hinh_anh;
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{CAC_BUOC, TAP};
use crate::tien_ich::{
    bay_gio_utc, doc_json, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu, json_on_dinh, sha256_bytes,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub const REL_BAO_CAO: &str = "13_kiem_dinh_video/tap01_qa_shot.json";
const REL_MD: &str = "13_kiem_dinh_video/tap01_qa_shot.md";
pub const PHAM_VI: &str = "duyet_shot";

pub const TIEU_CHI: [(&str, &str); 10] = [
    ("dien_xuat", "Diễn xuất"),
    ("chuyen_dong", "Chuyển động nhân vật"),
    ("vat_ly", "Vật lý"),
    ("camera", "Camera"),
    ("anh_sang", "Ánh sáng"),
    ("bo_cuc", "Bố cục"),
    ("lien_tuc", "Continuity"),
    ("cam_xuc", "Cảm xúc"),
    ("am_thanh", "Âm thanh"),
    ("hinh_anh", "Chất lượng hình ảnh"),
];

/// Điểm tối thiểu mỗi tiêu chí máy chấm được để shot "đạt tự động".
pub const DIEM_DAT: f64 = 7.0;

/// Đọc khoảng 14 ký tự mỗi giây (cùng giả định với bước 4).
const KY_TU_MOI_GIAY: f64 = 14.0;

fn loi(tc: &str, md: &str, mo_ta: String, bang_chung: Value, sua: &str) -> Value {
    json!({"tieu_chi": tc, "muc_do": md, "mo_ta": mo_ta, "bang_chung": bang_chung, "de_xuat_sua": sua})
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn tap_ten(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(|t| t.trim().to_string()))
        .filter(|t| !t.is_empty())
        .collect()
}

fn bac_co_canh(c: &str) -> Option<i32> {
    // OTS/POV xếp gần MS/MCU để so khoảng cách cỡ cảnh.
    Some(match c {
        "EWS" => 0,
        "WS" => 1,
        "FS" => 2,
        "MS" | "OTS" | "POV" => 3,
        "MCU" => 4,
        "CU" => 5,
        "ECU" => 6,
        _ => return None,
    })
}

fn co_y(ly_do: &str, tu: &[&str]) -> bool {
    let l = ly_do.to_lowercase();
    tu.iter().any(|t| l.contains(t))
}

/// Tên trong Bible (để kiểm tên trong shot).
struct TenBible {
    nhan_vat: BTreeMap<String, Value>,
    dia_diem: BTreeMap<String, Value>,
    dao_cu: BTreeMap<String, Value>,
    anh_sang: Value,
}

impl TenBible {
    fn tu(bibles: &[(&str, Value)]) -> Self {
        let lay = |ma: &str, k: &str| -> BTreeMap<String, Value> {
            bibles
                .iter()
                .find(|(m, _)| *m == ma)
                .map(|(_, v)| v[k].as_array().cloned().unwrap_or_default())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|x| Some((x["ten"].as_str()?.trim().to_string(), x)))
                .collect()
        };
        TenBible {
            nhan_vat: lay("nhan_vat", "nhan_vat"),
            dia_diem: lay("moi_truong", "dia_diem"),
            dao_cu: lay("dao_cu", "dao_cu"),
            anh_sang: bibles
                .iter()
                .find(|(m, _)| *m == "anh_sang")
                .map(|(_, v)| v.clone())
                .unwrap_or_default(),
        }
    }

    fn khoang_k(&self, thoi_gian: &str) -> Option<(u64, u64)> {
        self.anh_sang["theo_thoi_gian"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["thoi_gian"] == thoi_gian)
            .and_then(|x| Some((x["nhiet_mau_k"][0].as_u64()?, x["nhiet_mau_k"][1].as_u64()?)))
    }
}

/// Lỗi kiểm bằng máy của từng shot. `hinh`: ảnh theo shot nếu bước 5 đã chạy, kèm nguồn ảnh.
fn kiem_shots(
    shots: &[Value],
    b: &TenBible,
    hinh: Option<(&BTreeMap<String, String>, &str)>,
) -> Vec<Vec<Value>> {
    let mut ra = vec![];
    let mut truoc: Option<&Value> = None;
    // Trục 180 độ gần nhất (không trung lập) trong phân cảnh hiện tại.
    let mut truc: Option<(u64, String, String)> = None;
    for sh in shots {
        let mut l = vec![];
        let ma = s(sh, "ma_shot");
        let d = &sh["dien_anh"];
        if !d.is_object() {
            l.push(loi(
                "camera",
                "P1",
                "shot không có khối điện ảnh (kịch bản cũ)".into(),
                json!({"shot": ma}),
                "chạy lại bước 4 Kịch bản bằng Claude để có quyết định của đạo diễn",
            ));
            ra.push(l);
            truoc = Some(sh);
            continue;
        }
        if d["gia_lap"] == true {
            l.push(loi(
                "camera",
                "P1",
                "khối điện ảnh là giả lập, chưa có quyết định của đạo diễn".into(),
                json!({"ly_do_nghe_thuat": d["ly_do_nghe_thuat"]}),
                "chạy bước 4 Kịch bản khi cổng Claude mở",
            ));
        }
        for e in dien_anh::kiem(d) {
            l.push(loi(
                "camera",
                "P1",
                e,
                d.clone(),
                "sửa khối dien_anh của shot cho hợp lệ",
            ));
        }
        let co = s(d, "co_canh");
        let ly_do = s(d, "ly_do_nghe_thuat");
        if let Some(tc) = d["tieu_cu_mm"].as_u64() {
            let (a, z) = dien_anh::khoang_tieu_cu(co);
            if tc < a || tc > z {
                l.push(loi(
                    "camera",
                    "P3",
                    format!("ống kính {tc}mm lạ với cỡ cảnh {co} (thường {a}-{z}mm)"),
                    json!({"co_canh": co, "tieu_cu_mm": tc}),
                    "đổi tiêu cự hoặc ghi rõ lý do dùng ống kính đặc biệt",
                ));
            }
        }
        let canh = d["canh"].as_u64().unwrap_or(0);
        let nv = tap_ten(&d["nhan_vat"]);
        let canh_moi = truoc.is_none_or(|p| p["dien_anh"]["canh"].as_u64() != Some(canh));
        if canh_moi {
            truc = None;
            if !matches!(co, "EWS" | "WS" | "FS")
                && !co_y(ly_do, &["giấu", "cố ý", "bí ẩn", "thiết lập sau"])
            {
                l.push(loi(
                    "bo_cuc",
                    "P3",
                    format!("mở phân cảnh {canh} bằng {co}, khán giả chưa biết không gian"),
                    json!({"canh": canh, "co_canh": co}),
                    "thêm shot thiết lập EWS/WS/FS hoặc ghi rõ ý đồ giấu không gian",
                ));
            }
        } else if let Some(p) = truoc {
            let pd = &p["dien_anh"];
            // Jump cut: cùng phân cảnh, cỡ cảnh gần nhau (<2 bậc), cùng góc máy, cùng nhóm nhân vật.
            let gan = match (bac_co_canh(co), bac_co_canh(s(pd, "co_canh"))) {
                (Some(x), Some(y)) => (x - y).abs() < 2,
                _ => false,
            };
            if gan
                && s(pd, "goc_may") == s(d, "goc_may")
                && tap_ten(&pd["nhan_vat"]) == nv
                && !co_y(ly_do, &["jump cut", "jump-cut", "cố ý"])
            {
                l.push(loi("bo_cuc", "P2", format!("jump cut với shot trước: {} -> {co}, cùng góc {}, cùng nhân vật",
                    s(pd, "co_canh"), s(d, "goc_may")),
                    json!({"shot_truoc": p["ma_shot"], "co_canh": [s(pd, "co_canh"), co], "goc_may": s(d, "goc_may")}),
                    "đổi cỡ cảnh ít nhất 2 bậc hoặc góc máy ít nhất 30 độ, hoặc chèn shot phản ứng/cutaway"));
            }
            for (k, ten) in [("thoi_gian", "thời điểm"), ("boi_canh", "địa điểm")] {
                let (a, z) = (s(pd, k), s(d, k));
                if !a.is_empty() && !z.is_empty() && a != z && a != "khong_ro" && z != "khong_ro" {
                    l.push(loi("lien_tuc", "P2", format!("{ten} đổi giữa phân cảnh {canh}: {a} -> {z}"),
                        json!({"shot_truoc": p["ma_shot"], k: [a, z]}),
                        "tách thành phân cảnh mới (tăng số canh) hoặc giữ nguyên địa điểm/thời điểm"));
                }
            }
            if let (Some(a), Some(z)) = (pd["nhiet_mau_k"].as_u64(), d["nhiet_mau_k"].as_u64())
                && a.abs_diff(z) > 1500
                && s(pd, "anh_sang") == s(d, "anh_sang")
            {
                l.push(loi(
                    "anh_sang",
                    "P3",
                    format!("nhiệt màu nhảy {a}K -> {z}K trong cùng phân cảnh, cùng kiểu sáng"),
                    json!({"shot_truoc": p["ma_shot"], "nhiet_mau_k": [a, z]}),
                    "giữ nhiệt màu gần nhau hoặc nêu nguồn sáng mới trong ly_do_nghe_thuat",
                ));
            }
        }
        // Luật 180 độ.
        let huong = s(d, "huong_truc");
        if huong == "trai_sang_phai" || huong == "phai_sang_trai" {
            if let Some((c, h, shot_truc)) = &truc
                && *c == canh
                && h != huong
                && !co_y(ly_do, &["180", "vượt trục", "đổi trục", "qua trục"])
            {
                l.push(loi("lien_tuc", "P2", format!("vượt trục 180 độ: {shot_truc} {h}, shot này {huong}"),
                    json!({"shot_truc": shot_truc, "huong": [h, huong]}),
                    "giữ hướng trục, hoặc chèn shot trung lập/di chuyển máy qua trục, hoặc ghi lý do vượt trục"));
            }
            truc = Some((canh, huong.to_string(), ma.to_string()));
        }
        // Ánh sáng theo Lighting Bible.
        if let (Some(k), Some((a, z))) = (d["nhiet_mau_k"].as_u64(), b.khoang_k(s(d, "thoi_gian")))
            && (k < a || k > z)
        {
            l.push(loi(
                "anh_sang",
                "P3",
                format!(
                    "{k}K ngoài khoảng {a}-{z}K của thời điểm {}",
                    s(d, "thoi_gian")
                ),
                json!({"nhiet_mau_k": k, "lighting_bible": [a, z]}),
                "đổi nhiệt màu theo Lighting Bible hoặc nêu nguồn sáng đặc biệt",
            ));
        }
        // Tên khớp Bible (chỉ khi Bible có dữ liệu thật).
        if !b.nhan_vat.is_empty() {
            let la: Vec<&String> = nv.iter().filter(|t| !b.nhan_vat.contains_key(*t)).collect();
            if !la.is_empty() {
                l.push(loi(
                    "lien_tuc",
                    "P2",
                    format!("nhân vật không có trong Character Bible: {la:?}"),
                    json!({"nhan_vat": la}),
                    "sửa tên đúng như Character Bible hoặc bổ sung nhân vật vào Bible",
                ));
            }
        }
        let bc = s(d, "boi_canh").trim();
        if !b.dia_diem.is_empty() && !bc.is_empty() && !b.dia_diem.contains_key(bc) {
            l.push(loi(
                "lien_tuc",
                "P3",
                format!("địa điểm \"{bc}\" không có trong Environment Bible"),
                json!({"boi_canh": bc}),
                "dùng đúng tên địa điểm trong Environment Bible",
            ));
        }
        if !b.dao_cu.is_empty() {
            let la: Vec<String> = tap_ten(&d["dao_cu"])
                .into_iter()
                .filter(|t| !b.dao_cu.contains_key(t))
                .collect();
            if !la.is_empty() {
                l.push(loi(
                    "lien_tuc",
                    "P3",
                    format!("đạo cụ không có trong Prop Bible: {la:?}"),
                    json!({"dao_cu": la}),
                    "dùng đúng tên đạo cụ trong Prop Bible",
                ));
            }
        }
        // Diễn xuất và cảm xúc.
        if !nv.is_empty() && s(d, "dien_xuat").trim().chars().count() < 8 && d["gia_lap"] != true {
            l.push(loi(
                "dien_xuat",
                "P2",
                "có nhân vật trong khung nhưng thiếu chỉ dẫn diễn xuất".into(),
                json!({"nhan_vat": nv}),
                "ghi tư thế, ánh mắt, nhịp thở, động tác cụ thể",
            ));
        }
        if s(d, "cam_xuc").trim().is_empty() && d["gia_lap"] != true {
            l.push(loi(
                "cam_xuc",
                "P2",
                "không nêu cảm xúc chủ đạo của shot".into(),
                json!({}),
                "ghi cảm xúc khán giả cần cảm thấy ở shot này",
            ));
        }
        // Âm thanh: lời đọc có kịp thời lượng, người nói có trong Bible.
        let loi_doc = s(sh, "loi_dan");
        let tl = sh["thoi_luong"].as_f64().unwrap_or(0.0);
        let can = loi_doc.chars().count() as f64 / KY_TU_MOI_GIAY;
        if can > tl + 0.5 {
            l.push(loi(
                "am_thanh",
                "P2",
                format!("lời đọc cần ~{can:.1}s nhưng shot dài {tl:.1}s"),
                json!({"so_ky_tu": loi_doc.chars().count(), "thoi_luong": tl}),
                "rút gọn lời hoặc kéo dài shot",
            ));
        }
        let nguoi = s(sh, "nguoi_noi").trim();
        if !nguoi.is_empty() {
            if !b.nhan_vat.is_empty() && !b.nhan_vat.contains_key(nguoi) {
                l.push(loi("am_thanh", "P2", format!("người nói \"{nguoi}\" không có trong Character Bible (không biết giọng nào)"),
                    json!({"nguoi_noi": nguoi}), "sửa tên người nói đúng như Character Bible"));
            }
            if !nv.is_empty() && !nv.contains(nguoi) && matches!(co, "CU" | "ECU" | "MCU") {
                l.push(loi("am_thanh", "P3", format!("{co} nhưng người nói \"{nguoi}\" không trong khung"),
                    json!({"nhan_vat": nv, "nguoi_noi": nguoi}), "nếu là giọng ngoài khung thì nêu trong ly_do_nghe_thuat; nếu không thì đưa người nói vào khung"));
            }
        }
        // Hình ảnh: có ảnh thật cho shot.
        if let Some((anh, nguon)) = hinh {
            if !anh.contains_key(ma) {
                l.push(loi(
                    "hinh_anh",
                    "P1",
                    "shot chưa có ảnh".into(),
                    json!({"shot": ma}),
                    "chạy lại bước 5 Hình",
                ));
            } else if nguon == "gia_lap" {
                l.push(loi(
                    "hinh_anh",
                    "P1",
                    "ảnh là giả lập".into(),
                    json!({"nguon_tao": nguon}),
                    "chạy bước 5 khi cổng Gemini mở",
                ));
            }
        }
        ra.push(l);
        truoc = Some(sh);
    }
    ra
}

/// Điểm từng tiêu chí: tiêu chí máy không đo được -> null. Có lỗi: trừ theo mức, trần theo lỗi nặng nhất.
fn cham(loi: &[Value], co_hinh: bool) -> Value {
    let do_duoc = |tc: &str| match tc {
        "chuyen_dong" | "vat_ly" => false,
        "hinh_anh" => co_hinh,
        _ => true,
    };
    let mut o = serde_json::Map::new();
    for (tc, _) in TIEU_CHI {
        if !do_duoc(tc) {
            o.insert(tc.into(), Value::Null);
            continue;
        }
        let mut diem: f64 = 10.0;
        let mut tran: f64 = 10.0;
        for l in loi.iter().filter(|l| l["tieu_chi"] == tc) {
            match l["muc_do"].as_str().unwrap_or("") {
                "P0" => tran = tran.min(2.0),
                "P1" => tran = tran.min(5.0),
                "P2" => diem -= 1.5,
                _ => diem -= 0.5,
            }
        }
        o.insert(
            tc.into(),
            json!((diem.min(tran).max(0.0) * 10.0).round() / 10.0),
        );
    }
    Value::Object(o)
}

/// Mã băm của shot để gắn phê duyệt: nội dung shot + ảnh + mục Bible của nhân vật/địa điểm/đạo cụ trong shot.
fn bam_shot(da: &DuAn, sh: &Value, anh: Option<&String>, b: &TenBible) -> String {
    let d = &sh["dien_anh"];
    let anh_sha = anh
        .and_then(|r| da.p(r).ok())
        .and_then(|p| std::fs::read(p).ok())
        .map(|x| sha256_bytes(&x));
    let lay = |m: &BTreeMap<String, Value>, ds: BTreeSet<String>| -> Vec<Value> {
        ds.iter().filter_map(|t| m.get(t).cloned()).collect()
    };
    let mut bc = BTreeSet::new();
    if !s(d, "boi_canh").is_empty() {
        bc.insert(s(d, "boi_canh").to_string());
    }
    let v = json!({"shot": sh, "anh_sha256": anh_sha,
        "nhan_vat": lay(&b.nhan_vat, tap_ten(&d["nhan_vat"])), "dia_diem": lay(&b.dia_diem, bc),
        "dao_cu": lay(&b.dao_cu, tap_ten(&d["dao_cu"]))});
    sha256_bytes(&json_on_dinh(&v))
}

fn doi_tuong(ma: &str) -> String {
    format!("shot:{TAP}/{ma}")
}

/// Phê duyệt của người cho từng shot, mới nhất thắng.
fn phe_duyet_shot(da: &DuAn) -> KetQua<BTreeMap<String, Value>> {
    let mut m = BTreeMap::new();
    for e in da.nhat_ky.doc()?.su_kien {
        let d = &e["du_lieu"];
        if e["loai"] == "phe_duyet"
            && d["pham_vi"] == PHAM_VI
            && d["project_id"] == da.project_id.as_str()
            && let Some(dt) = d["doi_tuong"].as_str()
        {
            m.insert(dt.to_string(), d.clone());
        }
    }
    Ok(m)
}

/// Đánh giá toàn bộ shot của tập (không ghi file).
pub fn danh_gia(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let kb = doc_json(&da.p(CAC_BUOC[3].moc)?)
        .map_err(|_| Loi::DuAn("chưa có kịch bản (bước 4): chưa có shot để thẩm định".into()))?;
    let shots: Vec<Value> = kb["shots"].as_array().cloned().unwrap_or_default();
    let bibles = bible_phim::dung(cfg, da)?;
    let b = TenBible::tu(&bibles);
    let tai_san = da.p(CAC_BUOC[4].moc).ok().and_then(|p| doc_json(&p).ok());
    let anh = if tai_san.is_some() {
        hinh_anh::anh_theo_shot(da).ok()
    } else {
        None
    };
    let nguon_hinh = tai_san
        .as_ref()
        .and_then(|t| t["nguon_tao"].as_str().map(String::from))
        .unwrap_or_default();
    let hinh = anh.as_ref().map(|a| (a, nguon_hinh.as_str()));
    let loi_shot = kiem_shots(&shots, &b, hinh);
    let pd = phe_duyet_shot(da)?;
    let mut ds = vec![];
    let mut dem: BTreeMap<&str, usize> = BTreeMap::new();
    for (sh, l) in shots.iter().zip(&loi_shot) {
        let ma = s(sh, "ma_shot");
        let diem = cham(l, anh.is_some());
        let co_chan = l
            .iter()
            .any(|x| matches!(x["muc_do"].as_str(), Some("P0" | "P1")));
        let du_diem = diem
            .as_object()
            .is_some_and(|o| o.values().all(|v| v.as_f64().is_none_or(|d| d >= DIEM_DAT)));
        let sha = bam_shot(da, sh, anh.as_ref().and_then(|a| a.get(ma)), &b);
        let duyet = pd.get(&doi_tuong(ma));
        let ai = crate::qa_thi_giac::ket_qua_shot(da, ma, anh.as_ref().and_then(|a| a.get(ma)));
        let trang_thai = if co_chan || !du_diem {
            "loi"
        } else {
            match duyet {
                Some(p) if p["sha256_doi_tuong"] == sha.as_str() => "da_duyet",
                Some(_) => "het_han_duyet",
                None => "cho_duyet",
            }
        };
        *dem.entry(trang_thai).or_default() += 1;
        let so: Vec<f64> = diem
            .as_object()
            .into_iter()
            .flat_map(|o| o.values())
            .filter_map(Value::as_f64)
            .collect();
        ds.push(json!({"ma_shot": ma, "trang_thai": trang_thai, "sha256": sha,
            "diem_trung_binh_may": if so.is_empty() { Value::Null } else { json!((so.iter().sum::<f64>() / so.len() as f64 * 10.0).round() / 10.0) },
            "diem": diem, "loi": l,
            "chua_cham_may": TIEU_CHI.iter().filter(|(t, _)| diem[*t].is_null()).map(|(t, _)| *t).collect::<Vec<_>>(),
            "nguoi_duyet": duyet.map(|p| p["nguoi_duyet"].clone()), "luc_duyet": duyet.map(|p| p["luc"].clone()),
            "goi_y_ai": ai.as_ref().map(|v| json!({"tom_tat": v["tom_tat"], "loi": v["loi"], "model": v["model"]}))}));
    }
    let tat_ca_duyet =
        !shots.is_empty() && dem.get("da_duyet").copied().unwrap_or(0) == shots.len();
    Ok(
        json!({"project_id": da.project_id, "tap": TAP, "luc": bay_gio_utc(), "nguon_kich_ban": kb["nguon_tao"],
        "so_shot": shots.len(), "dem": dem, "tat_ca_da_duyet": tat_ca_duyet,
        "tieu_chi": TIEU_CHI.iter().map(|(m, t)| json!({"ma": m, "ten": t})).collect::<Vec<_>>(),
        "ghi_chu": "Máy chỉ chấm điều kiểm được bằng dữ liệu. Chuyển động và vật lý cần người (hoặc AI thị giác) xem hình động; phê duyệt của người là bắt buộc trước bản dựng cuối.",
        "shots": ds}),
    )
}

fn bao_cao_md(v: &Value) -> String {
    let mut md = format!(
        "# QA điện ảnh từng shot ({TAP})\n\nSố shot: {} · trạng thái: {} · tất cả đã duyệt: {}\n\n{}\n",
        v["so_shot"],
        v["dem"],
        v["tat_ca_da_duyet"],
        v["ghi_chu"].as_str().unwrap_or("")
    );
    for sh in v["shots"].as_array().into_iter().flatten() {
        md.push_str(&format!(
            "\n## {} - {} (điểm máy {})\n",
            s(sh, "ma_shot"),
            s(sh, "trang_thai"),
            sh["diem_trung_binh_may"]
        ));
        for l in sh["loi"].as_array().into_iter().flatten() {
            md.push_str(&format!(
                "- [{}] {}: {} - bằng chứng {} - sửa: {}\n",
                s(l, "muc_do"),
                s(l, "tieu_chi"),
                s(l, "mo_ta"),
                l["bang_chung"],
                s(l, "de_xuat_sua")
            ));
        }
        for l in sh["goi_y_ai"]["loi"].as_array().into_iter().flatten() {
            md.push_str(&format!(
                "- (AI thị giác) [{}] {} tại {}: {} - sửa: {}\n",
                s(l, "muc_do"),
                s(l, "tieu_chi"),
                s(l, "vi_tri"),
                s(l, "mo_ta"),
                s(l, "de_xuat_sua")
            ));
        }
    }
    md
}

/// Đánh giá rồi ghi báo cáo (JSON + Markdown) và 7 Bible.
pub fn ghi_bao_cao(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    bible_phim::ghi(cfg, da)?;
    let v = danh_gia(cfg, da)?;
    ghi_json_nguyen_tu(&da.p(REL_BAO_CAO)?, &v)?;
    ghi_van_ban_nguyen_tu(&da.p(REL_MD)?, &bao_cao_md(&v))?;
    Ok(
        json!({"tep": REL_BAO_CAO, "so_shot": v["so_shot"], "dem": v["dem"], "tat_ca_da_duyet": v["tat_ca_da_duyet"]}),
    )
}

/// Người duyệt shot (đã xem). Từ chối shot còn lỗi. `ma`: danh sách mã shot, hoặc ["tat_ca"] để duyệt
/// mọi shot đang chờ duyệt.
pub fn duyet(cfg: &CauHinh, da: &DuAn, ma: &[String], nguoi: &str, ghi_chu: &str) -> KetQua<Value> {
    let v = danh_gia(cfg, da)?;
    let shots = v["shots"].as_array().cloned().unwrap_or_default();
    let tat_ca = ma.iter().any(|m| m == "tat_ca");
    let bdp = BoDieuPhoi::new(cfg, da);
    let (mut da_duyet, mut tu_choi) = (vec![], vec![]);
    for m in ma.iter().filter(|m| *m != "tat_ca") {
        if !shots.iter().any(|x| x["ma_shot"] == m.as_str()) {
            tu_choi.push(json!({"ma_shot": m, "ly_do": "không có shot này"}));
        }
    }
    for sh in &shots {
        let m = s(sh, "ma_shot");
        if !tat_ca && !ma.iter().any(|x| x == m) {
            continue;
        }
        match s(sh, "trang_thai") {
            "loi" => tu_choi.push(
                json!({"ma_shot": m, "ly_do": "còn lỗi hoặc điểm dưới mức: sửa trước khi duyệt",
                "loi": sh["loi"].as_array().map_or(0, Vec::len)}),
            ),
            "da_duyet" => {}
            _ => {
                bdp.ghi_phe_duyet(&doi_tuong(m), s(sh, "sha256"), PHAM_VI, nguoi, ghi_chu)?;
                da_duyet.push(m.to_string());
            }
        }
    }
    Ok(json!({"da_duyet": da_duyet, "tu_choi": tu_choi}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(ma: &str, canh: u64, co: &str, goc: &str, huong: &str, nv: &[&str]) -> Value {
        json!({"ma_shot": ma, "loi_dan": "Một câu ngắn.", "thoi_luong": 3.0, "nguoi_noi": "",
            "dien_anh": {"canh": canh, "co_canh": co, "goc_may": goc, "tieu_cu_mm": 35, "chuyen_dong_may": "tinh",
            "bo_cuc": "mot_phan_ba", "anh_sang": "tu_nhien", "nhiet_mau_k": 5600, "do_sau_truong_anh": "vua",
            "chuyen_canh": "cat", "huong_truc": huong, "thoi_gian": "ngay", "boi_canh": "Cửa hàng", "nhan_vat": nv,
            "dao_cu": [], "dien_xuat": "đứng thẳng, nhìn ra cửa", "cam_xuc": "tò mò",
            "ly_do_nghe_thuat": "toàn cảnh cho khán giả thấy cửa hàng", "muc_dich_ke_chuyen": "giới thiệu nơi câu chuyện bắt đầu"}})
    }

    fn bible_rong() -> TenBible {
        TenBible {
            nhan_vat: BTreeMap::new(),
            dia_diem: BTreeMap::new(),
            dao_cu: BTreeMap::new(),
            anh_sang: Value::Null,
        }
    }

    #[test]
    fn shot_sach_khong_loi_va_diem_toi_da() {
        let mut ds = vec![
            shot("C01S01", 1, "WS", "ngang_mat", "trai_sang_phai", &["A"]),
            shot("C01S02", 1, "CU", "thap", "trai_sang_phai", &["A"]),
        ];
        ds[1]["dien_anh"]["tieu_cu_mm"] = json!(85);
        let l = kiem_shots(&ds, &bible_rong(), None);
        assert!(l.iter().all(Vec::is_empty), "{l:?}");
        let d = cham(&l[0], false);
        assert_eq!(d["camera"], 10.0);
        assert!(d["vat_ly"].is_null() && d["chuyen_dong"].is_null() && d["hinh_anh"].is_null());
    }

    #[test]
    fn bat_jump_cut_vuot_truc_va_thieu_thiet_lap() {
        let ds = vec![
            shot("C01S01", 1, "MS", "ngang_mat", "trai_sang_phai", &["A"]),
            shot("C01S02", 1, "MCU", "ngang_mat", "phai_sang_trai", &["A"]),
        ];
        let l = kiem_shots(&ds, &bible_rong(), None);
        assert!(
            l[0].iter()
                .any(|x| x["tieu_chi"] == "bo_cuc" && x["muc_do"] == "P3"),
            "thiếu thiết lập: {:?}",
            l[0]
        );
        assert!(
            l[1].iter()
                .any(|x| x["mo_ta"].as_str().unwrap().contains("jump cut")),
            "{:?}",
            l[1]
        );
        assert!(
            l[1].iter()
                .any(|x| x["mo_ta"].as_str().unwrap().contains("180")),
            "{:?}",
            l[1]
        );
        // Có lý do vượt trục thì không bắt lỗi 180 độ.
        let mut b = ds.clone();
        b[1]["dien_anh"]["ly_do_nghe_thuat"] =
            json!("cố ý vượt trục 180 để khán giả hụt hẫng cùng nhân vật");
        let l = kiem_shots(&b, &bible_rong(), None);
        assert!(
            !l[1]
                .iter()
                .any(|x| x["mo_ta"].as_str().unwrap().contains("180")),
            "{:?}",
            l[1]
        );
    }

    #[test]
    fn lien_tuc_va_bible() {
        let mut b = bible_rong();
        b.nhan_vat.insert("A".into(), json!({"ten": "A"}));
        let mut ds = vec![
            shot("C01S01", 1, "WS", "ngang_mat", "trung_lap", &["A"]),
            shot("C01S02", 1, "CU", "thap", "trung_lap", &["B"]),
        ];
        ds[1]["dien_anh"]["thoi_gian"] = json!("dem");
        ds[1]["nguoi_noi"] = json!("Z");
        let l = kiem_shots(&ds, &b, None);
        let mo_ta: Vec<&str> = l[1].iter().map(|x| x["mo_ta"].as_str().unwrap()).collect();
        assert!(
            mo_ta.iter().any(|m| m.contains("thời điểm đổi")),
            "{mo_ta:?}"
        );
        assert!(
            mo_ta.iter().any(|m| m.contains("Character Bible: [\"B\"]")),
            "{mo_ta:?}"
        );
        assert!(
            mo_ta.iter().any(|m| m.contains("người nói \"Z\"")),
            "{mo_ta:?}"
        );
    }

    #[test]
    fn gia_lap_va_thieu_khoi_bi_chan() {
        let ds = vec![
            json!({"ma_shot": "C01S00", "loi_dan": "x", "thoi_luong": 3.0}),
            json!({"ma_shot": "C01S01", "loi_dan": "x", "thoi_luong": 3.0, "dien_anh": dien_anh::gia_lap(0, 1, false)}),
        ];
        let l = kiem_shots(&ds, &bible_rong(), None);
        for x in &l {
            assert!(x.iter().any(|e| e["muc_do"] == "P1"), "{x:?}");
            assert_eq!(cham(x, false)["camera"], 5.0);
        }
    }

    #[test]
    fn loi_doc_qua_dai_va_hinh_thieu() {
        let mut s1 = shot("C01S01", 1, "WS", "ngang_mat", "trung_lap", &["A"]);
        s1["loi_dan"] = json!("x".repeat(100));
        let anh = BTreeMap::new();
        let l = kiem_shots(&[s1], &bible_rong(), Some((&anh, "gemini_anh")));
        assert!(l[0].iter().any(|x| x["tieu_chi"] == "am_thanh"));
        assert!(
            l[0].iter()
                .any(|x| x["tieu_chi"] == "hinh_anh" && x["muc_do"] == "P1")
        );
        assert!(cham(&l[0], true)["hinh_anh"].as_f64().unwrap() <= 5.0);
    }
}
