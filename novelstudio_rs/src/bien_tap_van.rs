//! Biên tập văn học (giai đoạn 3): đánh dấu từng đoạn văn thiếu tự nhiên TRƯỚC khi viết lại, mỗi chỗ có
//! trích dẫn đúng nguyên văn, vị trí (đoạn, ký tự), loại lỗi, lý do và gợi ý sửa.
//!
//! Hai lớp:
//! 1. Máy (0 đồng, luôn chạy): câu dồn nhiều cụm khuôn mẫu / giải thích cảm xúc / mỹ từ, cụm sáo mòn nặng,
//!    chuỗi câu liền nhau mở đầu giống nhau. Chỉ là dấu hiệu, mức P3.
//! 2. Claude (TỐN TIỀN, chỉ khi cổng `anthropic` mở): biên tập viên đọc cả chương, có Style DNA của chính
//!    bản gốc để không ép về một giọng chung. Trích dẫn không tìm thấy nguyên văn trong chương bị loại
//!    (ghi lại để người xem), không được chuyển cho bước viết lại.
//!
//! Bản gốc không bị sửa (01_tai_lieu_goc bất biến). Bước viết lại của hội đồng đọc các chỗ đã kiểm được
//! (khi bản gốc chưa đổi) và sửa đúng các chỗ đó.

use crate::buoc_claude::{
    CauHinhBuoc, bo_dieu_phoi, cau_hinh_buoc, chay_job, chuoi, doi_tuong, dung_claude, tao_request,
    uoc_tinh_usd,
};
use crate::cau_hinh::CauHinh;
use crate::claude::NCC;
use crate::dieu_phoi::GiaiDoan;
use crate::du_an::DuAn;
use crate::hoi_dong::PhamVi;
use crate::loi::KetQua;
use crate::tien_ich::{
    bay_gio_utc, doc_json, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu, sha256_chuoi,
};
use crate::trang_thai::Job;
use crate::van_phong::{self, GIAI_THICH_CAM_XUC, KHUON_MAU_AI, NHAN_MANH, tach_cau, tu};
use serde_json::{Value, json};
use std::sync::Arc;

pub const THU_MUC: &str = "02_danh_gia_truyen/bien_tap_van";
const GIAI_DOAN: &str = "bien_tap_van";
pub const LOAI: [&str; 9] = [
    "khuon_mau_ai",
    "giai_thich_cam_xuc",
    "my_tu_thua",
    "thoai_guong_gao",
    "nhip_cau_don_dieu",
    "lap_tu",
    "sao_rong",
    "logic_cau",
    "khac",
];
const MUC_DO: [&str; 4] = ["P0", "P1", "P2", "P3"];
/// Cụm sáo mòn nặng: một lần cũng đáng xem lại.
const SAO_MON_NANG: [&str; 8] = [
    "thời gian như ngừng trôi",
    "tim đập thình thịch",
    "trong lòng dâng lên",
    "căng như dây đàn",
    "im lặng bao trùm",
    "ánh mắt phức tạp",
    "không biết từ lúc nào",
    "hít một hơi thật sâu",
];
const CHO_MOI_CHUONG: usize = 40;

const HE_THONG: &str = "Bạn là biên tập viên văn học tiếng Việt lâu năm. Đọc chương tiểu thuyết và ĐÁNH DẤU những chỗ văn \
thiếu tự nhiên, chưa sửa: câu sáo mòn hoặc khuôn mẫu kiểu văn máy, giải thích cảm xúc bằng lời thay vì cho thấy, lạm dụng mỹ từ \
và từ nhấn mạnh, thoại gượng hoặc mọi nhân vật nói cùng một giọng, nhịp câu đơn điệu, lặp từ, câu rỗng nghĩa, câu sai logic. \
Giọng riêng của tác giả (xem Style DNA) KHÔNG phải lỗi: chỉ đánh dấu chỗ lệch khỏi chính giọng đó hoặc làm người đọc khựng lại. \
trich_dan phải chép NGUYÊN VĂN một câu hoặc một đoạn ngắn có trong chương (không sửa chữ, không thêm dấu ba chấm). \
Mỗi chỗ nêu loại, mức độ (P1 nặng, P2 vừa, P3 nhẹ), lý do cụ thể và gợi ý sửa giữ đúng sự kiện, nhân vật. \
Chương viết tốt thì danh sách ngắn hoặc rỗng; không bịa lỗi. Trả lời bằng tiếng Việt.";

fn cau_hinh(cfg: &CauHinh) -> CauHinhBuoc {
    let mut c = cau_hinh_buoc(cfg, "bien_tap_van", "claude-sonnet-5-5", "medium");
    c.max_tokens = cfg.chung["bien_tap_van"]["max_tokens"]
        .as_u64()
        .unwrap_or(6000);
    c
}

fn schema() -> Value {
    let liet_ke = |ds: &[&str]| json!({"type": "string", "enum": ds});
    doi_tuong(json!({
        "nhan_xet": chuoi(),
        "doan": {"type": "array", "items": doi_tuong(json!({
            "trich_dan": chuoi(), "loai": liet_ke(&LOAI), "muc_do": liet_ke(&MUC_DO),
            "ly_do": chuoi(), "de_xuat": chuoi()}))}
    }))
}

fn kiem(ph: &Value) -> Result<(), Vec<String>> {
    let mut loi = vec![];
    match ph["doan"].as_array() {
        None => loi.push("thiếu danh sách doan".to_string()),
        Some(ds) => {
            for (i, d) in ds.iter().enumerate() {
                if d["trich_dan"].as_str().is_none_or(|t| t.trim().is_empty()) {
                    loi.push(format!("chỗ {i}: thiếu trich_dan"));
                }
                if !d["loai"].as_str().is_some_and(|t| LOAI.contains(&t)) {
                    loi.push(format!("chỗ {i}: loai lạ {}", d["loai"]));
                }
                if !d["muc_do"].as_str().is_some_and(|t| MUC_DO.contains(&t)) {
                    loi.push(format!("chỗ {i}: muc_do lạ {}", d["muc_do"]));
                }
            }
        }
    }
    if loi.is_empty() { Ok(()) } else { Err(loi) }
}

fn goc_ten(ten: &str) -> &str {
    ten.trim_end_matches(".txt").trim_end_matches(".md")
}

pub fn rel_chuong(ten: &str) -> String {
    format!("{THU_MUC}/{}.json", goc_ten(ten))
}

fn rel_tho(ten: &str) -> String {
    format!("{THU_MUC}/claude/{}.json", goc_ten(ten))
}

/// Gộp khoảng trắng để đối chiếu trích dẫn (xuống dòng, nhiều dấu cách).
fn gon(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Vị trí của trích dẫn trong chương: (đoạn thứ mấy, đếm từ 1; ký tự bắt đầu trong cả chương).
/// Không thấy nguyên văn thì None.
pub fn vi_tri(vb: &str, trich: &str) -> Option<(usize, usize)> {
    let t = gon(trich);
    if t.chars().count() < 4 {
        return None;
    }
    let mut ky_tu = 0usize;
    for (i, d) in vb.split('\n').enumerate() {
        let dg = gon(d);
        // Vị trí chính xác khi trích dẫn khớp nguyên văn; khớp sau khi gộp khoảng trắng thì gần đúng.
        let b = d
            .find(trich.trim())
            .map(|b| d[..b].chars().count())
            .or_else(|| dg.find(&t).map(|b| dg[..b].chars().count()));
        if let Some(b) = b {
            let doan = vb
                .split('\n')
                .take(i + 1)
                .filter(|x| !x.trim().is_empty())
                .count();
            return Some((doan, ky_tu + b));
        }
        ky_tu += d.chars().count() + 1;
    }
    // Trích dẫn dài qua nhiều dòng: chỉ xác nhận có, vị trí theo đầu đoạn đầu tiên.
    gon(vb).contains(&t).then_some((0, 0))
}

fn co_cum(am: &[String], cum: &str) -> bool {
    let c: Vec<&str> = cum.split(' ').collect();
    am.windows(c.len())
        .any(|w| w.iter().zip(&c).all(|(a, b)| a == b))
}

fn cho(vb: &str, cau: &str, loai: &str, ly_do: String, de_xuat: &str) -> Value {
    let (doan, ky_tu) = vi_tri(vb, cau).unwrap_or((0, 0));
    json!({"nguon": "may", "trich_dan": cau.chars().take(240).collect::<String>(), "loai": loai, "muc_do": "P3",
        "ly_do": ly_do, "de_xuat": de_xuat, "doan": doan, "ky_tu": ky_tu, "kiem_duoc": true})
}

/// Dấu hiệu máy (0 đồng). Tối đa CHO_MOI_CHUONG chỗ.
pub fn dau_hieu_may(vb: &str) -> Vec<Value> {
    let mut ds = vec![];
    let cau = tach_cau(vb);
    for c in &cau {
        let am = tu(c);
        let nang: Vec<&str> = SAO_MON_NANG
            .iter()
            .copied()
            .filter(|k| co_cum(&am, k))
            .collect();
        if !nang.is_empty() {
            ds.push(cho(vb, c, "sao_rong", format!("cụm sáo mòn: {}", nang.join(", ")),
                "thay bằng một chi tiết cụ thể của cảnh (hành động, âm thanh, đồ vật) thay cho câu quen tay"));
            continue;
        }
        let mau: Vec<&str> = KHUON_MAU_AI
            .iter()
            .copied()
            .filter(|k| co_cum(&am, k))
            .collect();
        let cx: Vec<&str> = GIAI_THICH_CAM_XUC
            .iter()
            .copied()
            .filter(|k| co_cum(&am, k))
            .collect();
        let nm: Vec<&str> = NHAN_MANH
            .iter()
            .copied()
            .filter(|k| co_cum(&am, k))
            .collect();
        if !cx.is_empty() && mau.len() + cx.len() >= 2 {
            ds.push(cho(
                vb,
                c,
                "giai_thich_cam_xuc",
                format!(
                    "gọi tên cảm xúc kèm cụm khuôn mẫu: {}",
                    [cx.clone(), mau.clone()].concat().join(", ")
                ),
                "cho thấy cảm xúc qua cử chỉ, hành động hoặc lời thoại thay vì gọi tên",
            ));
        } else if mau.len() >= 3 {
            ds.push(cho(
                vb,
                c,
                "khuon_mau_ai",
                format!("dồn nhiều cụm khuôn mẫu trong một câu: {}", mau.join(", ")),
                "rút còn một ý, viết bằng hình ảnh riêng của cảnh",
            ));
        } else if nm.len() >= 2 {
            ds.push(cho(
                vb,
                c,
                "my_tu_thua",
                format!("chồng từ nhấn mạnh: {}", nm.join(", ")),
                "bỏ bớt từ nhấn mạnh, để động từ và chi tiết tự nói",
            ));
        }
    }
    // Ba câu liền nhau mở đầu cùng một từ.
    let mo: Vec<String> = cau
        .iter()
        .map(|c| tu(c).into_iter().next().unwrap_or_default())
        .collect();
    let mut i = 0;
    while i + 2 < mo.len() {
        if !mo[i].is_empty() && mo[i] == mo[i + 1] && mo[i] == mo[i + 2] {
            ds.push(cho(
                vb,
                cau[i],
                "nhip_cau_don_dieu",
                format!("3 câu liền nhau cùng mở đầu bằng \"{}\"", mo[i]),
                "đổi cách mở câu hoặc gộp câu để nhịp văn có lên xuống",
            ));
            i += 3;
        } else {
            i += 1;
        }
    }
    ds.truncate(CHO_MOI_CHUONG);
    ds
}

struct GiaiDoanBienTap;

impl GiaiDoan for GiaiDoanBienTap {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        kiem(ph).map(|_| ph.clone())
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let rel = rel_tho(job.thong_tin["muc"].as_str().unwrap_or("x"));
        ghi_json_nguyen_tu(&da.p(&rel)?, kq)?;
        Ok(json!({"tep": rel}))
    }
}

fn chuong(da: &DuAn, pv: PhamVi) -> KetQua<Vec<(String, String)>> {
    let ds = da.chuong_nguon();
    ds[pv.tu - 1..pv.den.min(ds.len())]
        .iter()
        .map(|t| Ok((t.clone(), da.doc_chuong(t)?.0)))
        .collect()
}

fn yeu_cau(cfg: &CauHinh, ten: &str, vb: &str, may: &[Value]) -> KetQua<Value> {
    let dna = van_phong::tom_tat_cho_prompt(&van_phong::style_dna(vb, &[]));
    let goi_y: Vec<&Value> = may.iter().map(|x| &x["trich_dan"]).collect();
    let nd = format!(
        "{dna}\n\nMáy đã thấy dấu hiệu ở các câu sau (chỉ là gợi ý, tự đánh giá lại) (JSON):\n{}\n\n=== Chương ({ten}) ===\n{vb}\n",
        serde_json::to_string(&goi_y)?
    );
    Ok(tao_request(&cau_hinh(cfg), HE_THONG, nd, schema()))
}

/// Ước tính (không gửi): số chương, USD tối đa nếu cổng mở.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn, pv: PhamVi) -> Value {
    let cong = dung_claude(cfg);
    let ds = match chuong(da, pv) {
        Ok(d) => d,
        Err(e) => return json!({"so_chuong": 0, "cong_mo": cong, "ly_do": e.to_string()}),
    };
    let mut usd = 0.0;
    let mut loi_gia = None;
    for (t, vb) in &ds {
        match yeu_cau(cfg, t, vb, &dau_hieu_may(vb)).and_then(|rq| uoc_tinh_usd(cfg, &rq)) {
            Ok(u) => usd += u,
            Err(e) => loi_gia = Some(e.to_string()),
        }
    }
    json!({"so_chuong": ds.len(), "cong_mo": cong, "model": cau_hinh(cfg).model,
        "usd_toi_da": if cong { ((usd * 1e4).ceil() / 1e4).max(0.0) } else { 0.0 }, "loi_gia": loi_gia})
}

/// Đánh dấu các chương trong phạm vi. Cổng Claude đóng: chỉ lớp máy (0 đồng).
pub fn chay(cfg: &CauHinh, da: &DuAn, pv: PhamVi, bao: &mut dyn FnMut(String)) -> KetQua<Value> {
    let ds = chuong(da, pv)?;
    let that = dung_claude(cfg);
    let mut yc = vec![];
    for (t, vb) in &ds {
        let may = dau_hieu_may(vb);
        let rq = if that {
            let rq = yeu_cau(cfg, t, vb, &may)?;
            // Kiểm giá trước khi gửi chương nào: thiếu giá thì dừng sớm.
            let usd = uoc_tinh_usd(cfg, &rq)?;
            Some((rq, usd))
        } else {
            None
        };
        yc.push((t, vb, may, rq));
    }
    let tong: f64 = yc
        .iter()
        .filter_map(|x| x.3.as_ref().map(|r| r.1))
        .fold(0.0, |a, b| a + b);
    bao(if that {
        format!(
            "Biên tập {} chương bằng Claude, tối đa ~{tong:.4} USD",
            ds.len()
        )
    } else {
        format!(
            "Cổng Claude đóng: chỉ đánh dấu bằng máy (0 đồng), {} chương",
            ds.len()
        )
    });
    let bdp = if that {
        let mut b = bo_dieu_phoi(cfg, da)?;
        b.giai_doan
            .insert(GIAI_DOAN.into(), Arc::new(GiaiDoanBienTap));
        Some(b)
    } else {
        None
    };
    let mut ket = vec![];
    for (t, vb, may, rq) in yc {
        let mut doan = may;
        let mut bi_loai = vec![];
        let mut nhan_xet = Value::Null;
        let mut job = Value::Null;
        if let (Some(b), Some((rq, usd))) = (&bdp, rq) {
            let model = rq["model"].clone();
            let j = chay_job(b, NCC, GIAI_DOAN, goc_ten(t), "phan_tich_noi_bo", rq, usd)?;
            let kq = doc_json(&da.p(&rel_tho(t))?)?;
            nhan_xet = kq["nhan_xet"].clone();
            job = json!({"job_id": j, "model": model});
            let mut ai = vec![];
            for d in kq["doan"].as_array().into_iter().flatten() {
                let mut d = d.clone();
                d["nguon"] = json!("claude");
                match vi_tri(vb, d["trich_dan"].as_str().unwrap_or("")) {
                    Some((p, k)) => {
                        d["doan"] = json!(p);
                        d["ky_tu"] = json!(k);
                        d["kiem_duoc"] = json!(true);
                        ai.push(d);
                    }
                    None => {
                        d["kiem_duoc"] = json!(false);
                        bi_loai.push(d);
                    }
                }
            }
            // Claude đứng trước; dấu hiệu máy trùng câu với Claude thì bỏ.
            let trung: Vec<String> = ai
                .iter()
                .map(|d| gon(d["trich_dan"].as_str().unwrap_or("")))
                .collect();
            doan.retain(|m| {
                let g = gon(m["trich_dan"].as_str().unwrap_or(""));
                !trung
                    .iter()
                    .any(|x| x.contains(&g) || g.contains(x.as_str()))
            });
            ai.extend(doan);
            doan = ai;
        }
        doan.sort_by_key(|d| d["ky_tu"].as_u64().unwrap_or(0));
        let v = json!({"chuong": t, "sha256_goc": sha256_chuoi(vb), "luc": bay_gio_utc(),
            "nguon_tao": if job.is_null() { "may" } else { "claude" }, "claude": job, "nhan_xet": nhan_xet,
            "doan": doan, "bi_loai_vi_khong_co_nguyen_van": bi_loai});
        ghi_json_nguyen_tu(&da.p(&rel_chuong(t))?, &v)?;
        ghi_van_ban_nguyen_tu(&da.p(&rel_chuong(t).replace(".json", ".md"))?, &md(&v))?;
        let n = v["doan"].as_array().map_or(0, Vec::len);
        bao(format!("{t}: {n} chỗ cần xem"));
        ket.push(json!({"chuong": t, "so_cho": n, "nguon_tao": v["nguon_tao"], "bi_loai": v["bi_loai_vi_khong_co_nguyen_van"].as_array().map_or(0, Vec::len)}));
    }
    Ok(
        json!({"che_do": if that { "claude" } else { "may" }, "uoc_tinh_toi_da_usd": tong, "chuong": ket, "thu_muc": THU_MUC}),
    )
}

fn md(v: &Value) -> String {
    let mut s = format!(
        "# Biên tập văn học: {}\n\nNguồn: {} · {}\n\n",
        v["chuong"].as_str().unwrap_or(""),
        v["nguon_tao"].as_str().unwrap_or(""),
        v["nhan_xet"].as_str().unwrap_or("")
    );
    for d in v["doan"].as_array().into_iter().flatten() {
        s.push_str(&format!(
            "- [{}] {} (đoạn {}, ký tự {}, {}): \"{}\"\n  - Lý do: {}\n  - Gợi ý: {}\n",
            d["muc_do"].as_str().unwrap_or(""),
            d["loai"].as_str().unwrap_or(""),
            d["doan"],
            d["ky_tu"],
            d["nguon"].as_str().unwrap_or(""),
            d["trich_dan"].as_str().unwrap_or(""),
            d["ly_do"].as_str().unwrap_or(""),
            d["de_xuat"].as_str().unwrap_or("")
        ));
    }
    if let Some(b) = v["bi_loai_vi_khong_co_nguyen_van"]
        .as_array()
        .filter(|b| !b.is_empty())
    {
        s.push_str(&format!(
            "\n## Bị loại vì trích dẫn không có nguyên văn trong chương ({})\n",
            b.len()
        ));
        for d in b {
            s.push_str(&format!(
                "- \"{}\"\n",
                d["trich_dan"].as_str().unwrap_or("")
            ));
        }
    }
    s
}

/// Các chỗ đã kiểm được của một chương, cho bước viết lại. Chỉ khi bản gốc chưa đổi từ lúc đánh dấu.
pub fn cho_viet_lai(da: &DuAn, ten: &str, goc: &str) -> Option<Vec<Value>> {
    let v = doc_json(&da.p(&rel_chuong(ten)).ok()?).ok()?;
    if v["sha256_goc"] != sha256_chuoi(goc).as_str() {
        return None;
    }
    let ds: Vec<Value> = v["doan"]
        .as_array()?
        .iter()
        .filter(|d| d["kiem_duoc"] == true)
        .map(|d| json!({"trich_dan": d["trich_dan"], "loai": d["loai"], "ly_do": d["ly_do"], "de_xuat": d["de_xuat"]}))
        .collect();
    (!ds.is_empty()).then_some(ds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vi_tri_trich_dan() {
        let vb = "Chương 1\n\nAn đi chợ.  Trời mưa to.\nBình chờ ở cửa.";
        assert_eq!(vi_tri(vb, "Trời mưa to."), Some((2, 22)));
        assert_eq!(vi_tri(vb, "Bình chờ ở cửa."), Some((3, 35)));
        assert_eq!(
            vi_tri(vb, "Trời   mưa\nto."),
            Some((2, 21)),
            "gần đúng sau khi gộp khoảng trắng"
        );
        assert!(vi_tri(vb, "câu không có").is_none());
        assert!(vi_tri(vb, "An").is_none(), "trích quá ngắn không tính");
    }

    #[test]
    fn dau_hieu_may_bat_cau_sao_mon() {
        let vb = "Nàng hít một hơi thật sâu.\nAn cảm thấy trong lòng có một cảm giác lạ.\nTrời rất vô cùng đẹp.\n\
            Hắn đi. Hắn đứng. Hắn ngồi.\nBình mở cửa hàng lúc sáu giờ.";
        let ds = dau_hieu_may(vb);
        let loai: Vec<&str> = ds.iter().map(|d| d["loai"].as_str().unwrap()).collect();
        assert!(loai.contains(&"sao_rong"), "{ds:?}");
        assert!(loai.contains(&"giai_thich_cam_xuc"), "{ds:?}");
        assert!(loai.contains(&"my_tu_thua"), "{ds:?}");
        assert!(loai.contains(&"nhip_cau_don_dieu"), "{ds:?}");
        assert!(
            !ds.iter()
                .any(|d| d["trich_dan"].as_str().unwrap().contains("sáu giờ"))
        );
        assert!(ds.iter().all(|d| d["doan"].as_u64().unwrap() > 0));
    }

    #[test]
    fn kiem_phan_hoi() {
        assert!(kiem(&json!({"nhan_xet": "", "doan": []})).is_ok());
        assert_eq!(
            kiem(&json!({"doan": [{"trich_dan": "", "loai": "x", "muc_do": "P5"}]}))
                .unwrap_err()
                .len(),
            3
        );
    }
}
