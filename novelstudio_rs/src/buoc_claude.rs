//! Giai đoạn 2: bước 2 (Visual Bible) và bước 4 (Kịch bản) do Claude viết thật.
//!
//! Chỉ chạy khi chủ dự án đã mở cổng `anthropic` bằng `cong mo-api` (có ngân sách và trần mỗi việc).
//! Mỗi lần gọi là một job của bộ điều phối: ước tính chi phí cận trên trước khi gửi, qua cổng quyền,
//! cổng chi phí, cổng kết nối; phản hồi lưu nguyên văn kèm mã băm; chạy lại cùng nội dung thì dùng lại
//! kết quả cũ, không trả tiền lần hai.

use crate::adapter::BoChuyenDoi;
use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::chong_trung::{fingerprint, tao_khoa};
use crate::claude::{ClaudeApi, NCC};
use crate::cong::{cong_chi_phi, cong_ket_noi_ngoai};
use crate::dien_anh;
use crate::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use crate::du_an::DuAn;
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{CAC_BUOC, TAP, chuong_cua_tap};
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu};
use crate::trang_thai::Job;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const CHUYEN_DONG: [&str; 4] = ["zoom_in", "pan_phai", "zoom_out", "pan_trai"];
// Không bật `fallbacks` phía máy chủ: model dự phòng mặc định có thể là model chưa có giá trong
// bảng giá, khi đó ngân sách không tính đúng được. Bị từ chối thì job dừng chờ người duyệt.

/// Cổng đã mở cho Claude chưa. Đây là công tắc DUY NHẤT giữa giả lập và chạy thật.
pub fn dung_claude(cfg: &CauHinh) -> bool {
    cong_ket_noi_ngoai(&cfg.cong, NCC, true).dat
}

#[derive(Debug, Clone)]
pub(crate) struct CauHinhBuoc {
    pub(crate) model: String,
    pub(crate) effort: String,
    pub(crate) max_tokens: u64,
}

/// Đọc `wf1` / `wf3` trong cau_hinh.json; thiếu thì dùng mặc định rẻ mà đủ tốt.
pub(crate) fn cau_hinh_buoc(cfg: &CauHinh, khoa: &str, model: &str, effort: &str) -> CauHinhBuoc {
    let c = &cfg.chung[khoa];
    CauHinhBuoc {
        model: c["model"].as_str().unwrap_or(model).into(),
        effort: c["effort"].as_str().unwrap_or(effort).into(),
        max_tokens: c["max_tokens"].as_u64().unwrap_or(16000),
    }
}

/// Model đang chọn cho (bước 2 Visual Bible, bước 4 Kịch bản).
pub(crate) fn model_cac_buoc(cfg: &CauHinh) -> (String, String) {
    (
        cau_hinh_buoc(cfg, "wf1", "claude-haiku-5-5", "low").model,
        cau_hinh_buoc(cfg, "wf3", "claude-sonnet-5-5", "medium").model,
    )
}

pub(crate) fn tao_request(
    c: &CauHinhBuoc,
    he_thong: &str,
    nguoi_dung: String,
    schema: Value,
) -> Value {
    let r = json!({"model": c.model, "max_tokens": c.max_tokens, "system": he_thong,
        "messages": [{"role": "user", "content": nguoi_dung}],
        "output_config": {"effort": c.effort, "format": {"type": "json_schema", "schema": schema}}});
    r
}

/// USD cận trên của một request: token vào ước theo số ký tự, token ra = max_tokens.
/// Giá thiếu hoặc chưa xác minh -> lỗi (fail-closed), không gửi gì.
pub(crate) fn uoc_tinh_usd(cfg: &CauHinh, request: &Value) -> KetQua<f64> {
    let model = request["model"].as_str().unwrap_or("");
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, NCC, model)?;
    let k = cfg.chung["wf1"]["ky_tu_moi_token_uoc_tinh"]
        .as_f64()
        .unwrap_or(2.3);
    let so_ky_tu = request["system"].as_str().map_or(0, |s| s.chars().count())
        + so_ky_tu_noi_dung(&request["messages"][0]["content"])
        + request["output_config"].to_string().chars().count();
    let vao =
        chi_phi::uoc_tinh_token(so_ky_tu, k)? + so_anh(&request["messages"]) * TOKEN_MOI_ANH_TOI_DA;
    // Ngưỡng bậc giá phải dựa trên cận trên chắc chắn: số token không vượt số byte UTF-8
    // (cộng phần khung tin nhắn), nên không bao giờ lọt bậc cao mà vẫn tưởng giá thường.
    let so_byte = request["system"].as_str().map_or(0, str::len)
        + request["messages"].to_string().len()
        + request["output_config"].to_string().len();
    chi_phi::kiem_bac_gia(model, (so_byte as u64).max(vao) + 1_000)?;
    let ra = request["max_tokens"].as_u64().unwrap_or(0);
    let mot_luot = chi_phi::usd_token(gia, vao, ra, 0, 0);
    // Có model dự phòng: lượt bị từ chối và lượt chạy lại đều có thể bị tính tiền -> cận trên gấp đôi.
    Ok(if request.get("fallbacks").is_some() {
        mot_luot * 2.0
    } else {
        mot_luot
    })
}

pub(crate) fn doi_tuong(thuoc_tinh: Value) -> Value {
    let bat_buoc: Vec<String> = thuoc_tinh
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    json!({"type": "object", "properties": thuoc_tinh, "required": bat_buoc, "additionalProperties": false})
}

pub(crate) fn chuoi() -> Value {
    json!({"type": "string"})
}

// ------------------------------------------------------------------ Bước 2: Visual Bible

const HE_THONG_BIBLE: &str = "Bạn là trợ lý tiền kỳ cho phim hoạt hình chuyển thể từ tiểu thuyết tiếng Việt. \
Đọc MỘT chương và trích thông tin cần để vẽ nhân vật, bối cảnh nhất quán và lập hồ sơ tiền kỳ. \
Chỉ dựa vào chữ trong chương: chi tiết chương không nói thì để chuỗi rỗng hoặc danh sách rỗng, không bịa. \
Tên nhân vật, địa điểm, vật phẩm viết đúng như trong truyện. so_lan_nhac là số lần nhân vật được nhắc trong chương (ước lượng). \
Nhân vật: tuổi, tâm lý, động cơ, quá khứ, quan hệ chỉ ghi điều chương cho biết; thay_doi_trong_chuong là nhân vật đổi khác thế nào sau chương. \
dao_cu gồm vũ khí, trang phục đặc biệt, vật phẩm, phương tiện, sinh vật/sủng thú. \
su_kien là các sự kiện chính theo thứ tự xảy ra; phan_canh là từng phân cảnh liên tục cùng địa điểm và thời gian. \
Trả lời bằng tiếng Việt.";

fn schema_bible() -> Value {
    let ds = |muc: Value| json!({"type": "array", "items": muc});
    let enumc = |v: &[&str]| json!({"type": "string", "enum": v});
    doi_tuong(json!({
        "tom_tat": chuoi(),
        "nhan_vat": ds(doi_tuong(json!({
            "ten": chuoi(), "vai_tro": chuoi(), "tuoi": chuoi(), "ngoai_hinh": chuoi(), "trang_phuc": chuoi(),
            "tinh_cach": chuoi(), "tam_ly": chuoi(), "dong_co": chuoi(), "qua_khu": chuoi(), "quan_he": chuoi(),
            "thay_doi_trong_chuong": chuoi(), "so_lan_nhac": {"type": "integer"}}))),
        "boi_canh": ds(doi_tuong(json!({"ten": chuoi(), "mo_ta": chuoi(), "kien_truc": chuoi(), "thoi_diem": chuoi()}))),
        "dao_cu": ds(doi_tuong(json!({"ten": chuoi(),
            "loai": enumc(&["vu_khi", "trang_phuc", "vat_pham", "phuong_tien", "sinh_vat", "khac"]),
            "mo_ta": chuoi(), "chu_so_huu": chuoi()}))),
        "thoi_dai": chuoi(),
        "quy_luat_the_gioi": ds(chuoi()),
        "su_kien": ds(doi_tuong(json!({"thu_tu": {"type": "integer"}, "mo_ta": chuoi(),
            "nhan_vat": ds(chuoi()), "dia_diem": chuoi()}))),
        "phan_canh": ds(doi_tuong(json!({"so": {"type": "integer"}, "dia_diem": chuoi(), "thoi_gian": chuoi(),
            "nhan_vat": ds(chuoi()), "tom_tat": chuoi(), "cam_xuc": chuoi(),
            "nhip_do": enumc(&["cham", "vua", "nhanh"]), "tiem_nang_dien_anh": enumc(&["cao", "vua", "thap"])}))),
    }))
}

/// Request phân tích MỘT chương (dùng chung cho bước 2 Visual Bible và hội đồng thẩm định).
pub(crate) fn yeu_cau_phan_tich_chuong(cfg: &CauHinh, ten: &str, noi_dung: &str) -> Value {
    let c = cau_hinh_buoc(cfg, "wf1", "claude-haiku-5-5", "low");
    tao_request(
        &c,
        HE_THONG_BIBLE,
        format!("Chương ({ten}):\n\n{noi_dung}"),
        schema_bible(),
    )
}

/// Các request của bước 2, mỗi chương một request.
fn yeu_cau_bible(cfg: &CauHinh, da: &DuAn) -> KetQua<Vec<(String, Value)>> {
    Ok(chuong_cua_tap(da)?
        .into_iter()
        .map(|(ten, nd)| {
            let rq = yeu_cau_phan_tich_chuong(cfg, &ten, &nd);
            (ten, rq)
        })
        .collect())
}

fn rel_bible_chuong(ten: &str) -> String {
    format!(
        "03_so_tay_the_gioi/claude/{}.json",
        ten.trim_end_matches(".txt")
    )
}

/// Kiểm phản hồi phân tích một chương (chung cho bước 2 và hội đồng thẩm định).
pub(crate) fn kiem_phan_tich(ph: &Value) -> Result<Value, Vec<String>> {
    let mut loi = vec![];
    if !ph["tom_tat"].is_string() {
        loi.push("thiếu tom_tat".to_string());
    }
    match ph["nhan_vat"].as_array() {
        None => loi.push("thiếu nhan_vat".into()),
        Some(ds) => {
            if ds
                .iter()
                .any(|n| n["ten"].as_str().is_none_or(|t| t.trim().is_empty()))
            {
                loi.push("có nhân vật không có tên".into());
            }
        }
    }
    for k in ["boi_canh", "dao_cu"] {
        if !ph[k].is_array() {
            loi.push(format!("thiếu {k}"));
        }
    }
    if loi.is_empty() {
        Ok(ph.clone())
    } else {
        Err(loi)
    }
}

struct GiaiDoanBible;

impl GiaiDoan for GiaiDoanBible {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        kiem_phan_tich(ph)
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let rel = rel_bible_chuong(job.thong_tin["muc"].as_str().unwrap_or("x"));
        ghi_json_nguyen_tu(&da.p(&rel)?, kq)?;
        Ok(json!({"tep": rel}))
    }
}

#[derive(Default)]
struct GopNhanVat {
    so_lan: u64,
    xuat_hien_dau: String,
    truong: BTreeMap<&'static str, Vec<String>>,
}

const TRUONG_NV: [&str; 4] = ["vai_tro", "ngoai_hinh", "trang_phuc", "tinh_cach"];

/// Gộp kết quả từng chương thành một Visual Bible. Trùng tên thì cộng số lần, gom mô tả khác nhau.
fn gop_bible(ket_qua: &[(String, Value)]) -> (Vec<Value>, Vec<Value>, Vec<Value>, Vec<Value>) {
    let mut nv: BTreeMap<String, GopNhanVat> = BTreeMap::new();
    let mut boi_canh: BTreeMap<String, String> = BTreeMap::new();
    let mut dao_cu: BTreeMap<String, String> = BTreeMap::new();
    let mut tom_tat = vec![];
    for (chuong, kq) in ket_qua {
        tom_tat.push(json!({"chuong": chuong, "tom_tat": kq["tom_tat"]}));
        for n in kq["nhan_vat"].as_array().into_iter().flatten() {
            let ten = n["ten"].as_str().unwrap_or("").trim().to_string();
            let g = nv.entry(ten).or_insert_with(|| GopNhanVat {
                xuat_hien_dau: chuong.clone(),
                ..Default::default()
            });
            g.so_lan += n["so_lan_nhac"].as_u64().unwrap_or(1).max(1);
            for k in TRUONG_NV {
                let v = n[k].as_str().unwrap_or("").trim();
                let ds = g.truong.entry(k).or_default();
                if !v.is_empty() && !ds.iter().any(|x| x == v) {
                    ds.push(v.to_string());
                }
            }
        }
        for (k, dich) in [("boi_canh", &mut boi_canh), ("dao_cu", &mut dao_cu)] {
            for b in kq[k].as_array().into_iter().flatten() {
                let ten = b["ten"].as_str().unwrap_or("").trim();
                if !ten.is_empty() {
                    dich.entry(ten.to_string())
                        .or_insert_with(|| b["mo_ta"].as_str().unwrap_or("").to_string());
                }
            }
        }
    }
    let mut ds: Vec<(String, GopNhanVat)> = nv.into_iter().collect();
    ds.sort_by(|a, b| b.1.so_lan.cmp(&a.1.so_lan).then(a.0.cmp(&b.0)));
    let nhan_vat = ds
        .into_iter()
        .take(8)
        .enumerate()
        .map(|(i, (ten, g))| {
            let mut v = json!({"id": format!("nv_{:02}", i + 1), "ten": ten,
                "so_lan_xuat_hien": g.so_lan, "xuat_hien_dau": g.xuat_hien_dau});
            for k in TRUONG_NV {
                v[k] = json!(g.truong.get(k).map(|d| d.join("; ")).unwrap_or_default());
            }
            v
        })
        .collect();
    let thanh_ds = |m: BTreeMap<String, String>| -> Vec<Value> {
        m.into_iter()
            .map(|(ten, mo_ta)| json!({"ten": ten, "mo_ta": mo_ta}))
            .collect()
    };
    (nhan_vat, thanh_ds(boi_canh), thanh_ds(dao_cu), tom_tat)
}

pub fn buoc_bible(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let ds = yeu_cau_bible(cfg, da)?;
    let mut bdp = bo_dieu_phoi(cfg, da)?;
    bdp.giai_doan
        .insert("bible_claude".into(), Arc::new(GiaiDoanBible));
    let mut ket_qua = vec![];
    let mut jobs = vec![];
    let mut tong_usd = 0.0;
    for (ten, rq) in ds {
        let usd = uoc_tinh_usd(cfg, &rq)?;
        tong_usd += usd;
        let job_id = chay_job(&bdp, NCC, "bible_claude", &ten, "phan_tich_noi_bo", rq, usd)?;
        jobs.push(json!({"chuong": ten, "job_id": job_id, "uoc_tinh_usd": usd,
            "model_phuc_vu": model_phuc_vu(da, &job_id)}));
        ket_qua.push((ten.clone(), doc_json(&da.p(&rel_bible_chuong(&ten))?)?));
    }
    let (nhan_vat, boi_canh, dao_cu, tom_tat) = gop_bible(&ket_qua);
    let c = cau_hinh_buoc(cfg, "wf1", "claude-haiku-5-5", "low");
    let bible = json!({"loai": "visual_bible", "nguon_tao": "claude", "model": c.model, "project_id": da.project_id,
        "tao_luc": bay_gio_utc(), "chuong": ket_qua.iter().map(|(c, _)| c).collect::<Vec<_>>(),
        "nhan_vat": nhan_vat, "boi_canh": boi_canh, "dao_cu": dao_cu, "tom_tat_chuong": tom_tat, "jobs": jobs,
        "ghi_chu": "Claude đọc từng chương. Người duyệt nên kiểm lại ngoại hình trước khi vẽ."});
    ghi_json_nguyen_tu(&da.p(CAC_BUOC[1].moc)?, &bible)?;
    Ok(
        json!({"che_do": "claude", "model": c.model, "so_chuong": ket_qua.len(), "so_nhan_vat": nhan_vat.len(),
        "uoc_tinh_toi_da_usd": tong_usd, "nhan_vat": nhan_vat.iter().map(|n| n["ten"].clone()).collect::<Vec<_>>()}),
    )
}

// ------------------------------------------------------------------ Bước 4: Kịch bản

/// Một shot dài tối đa 12 giây, đọc khoảng 14 ký tự/giây.
const LOI_TOI_DA_KY_TU: usize = 12 * 14;

const HE_THONG_KICH_BAN: &str = "Bạn là biên kịch phim hoạt hình chuyển thể tiểu thuyết tiếng Việt cho YouTube và TikTok. \
Chuyển thể trung thành: giữ thứ tự sự kiện, không thêm tình tiết không có trong truyện. \
Mỗi shot là một khung hình kèm một câu đọc thành tiếng: lời dẫn (loai = dan, nguoi_noi để rỗng) hoặc thoại (loai = thoai, nguoi_noi là tên nhân vật). \
loi tối đa 2 câu, dưới 160 ký tự, viết để đọc to tự nhiên. \
mo_ta_hinh viết bằng tiếng Anh cho công cụ tạo ảnh: nhân vật (đúng ngoại hình trong Visual Bible), bối cảnh, hành động, góc máy, ánh sáng; không có chữ trên hình. \
thoi_luong_giay là thời gian đọc câu đó (khoảng 14 ký tự mỗi giây), tối thiểu 2,5 giây. \
cao_trao = true cho nhiều nhất 1 shot mỗi chương: khoảnh khắc kịch tính, nhiều chuyển động nhất (sẽ làm clip động); các shot khác false. \
mo_ta_hinh phải khớp khối dien_anh (cỡ cảnh, góc máy, ống kính, ánh sáng, bố cục).";

/// Cấu hình bước 4. Mỗi shot có thêm khối điện ảnh (~150-250 token), nên trần đầu ra mặc định 32.000
/// thay vì 16.000; `wf3.max_tokens` trong cau_hinh.json vẫn thắng.
fn cau_hinh_kich_ban(cfg: &CauHinh) -> CauHinhBuoc {
    let mut c = cau_hinh_buoc(cfg, "wf3", "claude-sonnet-5-5", "medium");
    if cfg.chung["wf3"]["max_tokens"].as_u64().is_none() {
        c.max_tokens = 32_000;
    }
    c
}

fn yeu_cau_kich_ban(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let chuong = chuong_cua_tap(da)?;
    let bible = doc_json(&da.p(CAC_BUOC[1].moc)?).map_err(|_| {
        Loi::DuAn("cần chạy bước 2 \"Visual Bible\" trước khi viết kịch bản".into())
    })?;
    if bible["nguon_tao"] != "claude" {
        return Err(Loi::DuAn(
            "Visual Bible hiện là bản giả lập (không có ngoại hình, bối cảnh): chạy lại bước 2 \"Visual Bible\" bằng Claude trước khi viết kịch bản".into(),
        ));
    }
    let preset = cfg.preset(None)?;
    let giay = |i: usize, md: u64| preset["do_dai_tap_giay"][i].as_u64().unwrap_or(md);
    let shot = |i: usize, md: u64| preset["shot_moi_phut"][i].as_u64().unwrap_or(md);
    let (g0, g1) = (giay(0, 300), giay(1, 360));
    let (s0, s1) = (shot(0, 6) * g0 / 60, shot(1, 8) * g1 / 60);
    let ten_chuong: Vec<&String> = chuong.iter().map(|(t, _)| t).collect();
    let tom_bible = json!({"nhan_vat": bible["nhan_vat"], "boi_canh": bible["boi_canh"], "dao_cu": bible["dao_cu"]});
    let mut nd = format!(
        "Viết kịch bản tập {TAP}: dài khoảng {g0}-{g1} giây, khoảng {s0}-{s1} shot, chia đều theo các chương.\n\n\
         Visual Bible (JSON):\n{}\n",
        serde_json::to_string_pretty(&tom_bible)?
    );
    for (ten, van_ban) in &chuong {
        nd.push_str(&format!("\n=== Chương ({ten}) ===\n{van_ban}\n"));
    }
    let shot_schema = doi_tuong(json!({
        "chuong": {"type": "string", "enum": ten_chuong},
        "loai": {"type": "string", "enum": ["dan", "thoai"]},
        "nguoi_noi": chuoi(), "loi": chuoi(), "mo_ta_hinh": chuoi(),
        "thoi_luong_giay": {"type": "number"},
        "cao_trao": {"type": "boolean"},
        "dien_anh": dien_anh::schema(),
    }));
    let schema = doi_tuong(json!({
        "tieu_de_tap": chuoi(),
        "shots": {"type": "array", "items": shot_schema},
    }));
    let c = cau_hinh_kich_ban(cfg);
    Ok(tao_request(
        &c,
        &format!("{HE_THONG_KICH_BAN} {}", dien_anh::HUONG_DAN),
        nd,
        schema,
    ))
}

/// Ước lượng thô USD bước 4 khi chưa dựng được request (Visual Bible chưa thật): token vào theo chữ
/// các chương của tập cộng phần dư 20.000 ký tự cho Visual Bible và hướng dẫn; token ra = max_tokens.
pub(crate) fn uoc_luong_tho_kich_ban(cfg: &CauHinh, da: &DuAn) -> KetQua<f64> {
    let c = cau_hinh_kich_ban(cfg);
    let gia = chi_phi::bang_gia(&cfg.nha_cung_cap, NCC, &c.model)?;
    let k = cfg.chung["wf1"]["ky_tu_moi_token_uoc_tinh"]
        .as_f64()
        .unwrap_or(2.3);
    let chuong = crate::quy_trinh::chuong_cua_tap(da)?;
    let so_ky_tu: usize = chuong.iter().map(|(_, t)| t.chars().count()).sum::<usize>() + 20_000;
    let vao = chi_phi::uoc_tinh_token(so_ky_tu, k)?;
    // Bậc giá theo cận trên chắc chắn như đường gửi thật: token không vượt số byte UTF-8
    // (phần dư 20.000 ký tự tính 4 byte mỗi ký tự).
    let so_byte: usize = chuong.iter().map(|(_, t)| t.len()).sum::<usize>() + 80_000;
    chi_phi::kiem_bac_gia(&c.model, (so_byte as u64).max(vao) + 1_000)?;
    Ok(chi_phi::usd_token(gia, vao, c.max_tokens, 0, 0))
}

/// Nửa cận dưới số shot yêu cầu (preset: độ dài tập × shot mỗi phút), tối thiểu 3.
fn so_shot_toi_thieu(cfg: &CauHinh) -> KetQua<usize> {
    let p = cfg.preset(None)?;
    let s0 = p["shot_moi_phut"][0].as_u64().unwrap_or(6)
        * p["do_dai_tap_giay"][0].as_u64().unwrap_or(300)
        / 60;
    Ok(((s0 / 2) as usize).max(3))
}

const REL_KICH_BAN_CLAUDE: &str = "07_kich_ban/tap01_kich_ban_claude.json";

struct GiaiDoanKichBan {
    chuong: Vec<String>,
    /// Ít hơn số này là kịch bản quá ngắn so với yêu cầu -> không nhận.
    so_shot_toi_thieu: usize,
}

impl GiaiDoanKichBan {
    fn kiem_kich_ban(&self, ph: &Value) -> Result<Value, Vec<String>> {
        let Some(shots) = ph["shots"].as_array().filter(|s| !s.is_empty()) else {
            return Err(vec!["không có shot nào".into()]);
        };
        let mut loi = vec![];
        if shots.len() < self.so_shot_toi_thieu {
            loi.push(format!(
                "chỉ có {} shot, cần ít nhất {} cho độ dài tập đã đặt",
                shots.len(),
                self.so_shot_toi_thieu
            ));
        }
        // Phải có đủ mọi chương, theo đúng thứ tự truyện.
        let vi_tri: Vec<Option<usize>> = shots
            .iter()
            .map(|s| self.chuong.iter().position(|c| s["chuong"] == c.as_str()))
            .collect();
        for (ci, c) in self.chuong.iter().enumerate() {
            if !vi_tri.contains(&Some(ci)) {
                loi.push(format!("thiếu chương {c}"));
            }
        }
        if vi_tri
            .windows(2)
            .any(|w| matches!(w, [Some(a), Some(b)] if b < a))
        {
            loi.push("shot không theo thứ tự chương".into());
        }
        for (i, s) in shots.iter().enumerate() {
            if !s["chuong"]
                .as_str()
                .is_some_and(|c| self.chuong.iter().any(|x| x == c))
            {
                loi.push(format!("shot {}: chương lạ {}", i + 1, s["chuong"]));
            }
            match s["loi"].as_str().map(|l| l.trim().chars().count()) {
                None | Some(0) => loi.push(format!("shot {}: thiếu lời", i + 1)),
                Some(n) if n > LOI_TOI_DA_KY_TU => loi.push(format!(
                    "shot {}: lời dài {n} ký tự, quá {LOI_TOI_DA_KY_TU} (đọc không kịp trong 12 giây)",
                    i + 1
                )),
                _ => {}
            }
            for l in dien_anh::kiem(&s["dien_anh"]) {
                loi.push(format!("shot {}: {l}", i + 1));
            }
            if s["loai"] == "thoai" && s["nguoi_noi"].as_str().is_none_or(|n| n.trim().is_empty()) {
                loi.push(format!("shot {}: lời thoại thiếu người nói", i + 1));
            }
        }
        if loi.is_empty() {
            Ok(ph.clone())
        } else {
            Err(loi)
        }
    }
}

impl GiaiDoan for GiaiDoanKichBan {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        self.kiem_kich_ban(ph)
    }
    fn hop_nhat(&self, da: &DuAn, _job: &Job, kq: &Value) -> KetQua<Value> {
        ghi_json_nguyen_tu(&da.p(REL_KICH_BAN_CLAUDE)?, kq)?;
        Ok(json!({"tep": REL_KICH_BAN_CLAUDE}))
    }
}

/// Biến kết quả của Claude thành shot list cùng định dạng các bước sau đang đọc.
fn thanh_shot_list(chuong: &[String], kb: &Value) -> (Vec<Value>, String) {
    let mut dem = vec![0usize; chuong.len()];
    let mut md = format!(
        "# Kịch bản {TAP}: {}\n\nClaude viết từ {} chương. Người duyệt nên đọc lại trước khi lồng tiếng.\n",
        kb["tieu_de_tap"].as_str().unwrap_or(""),
        chuong.len()
    );
    let mut chuong_truoc = None;
    let mut shots = vec![];
    for s in kb["shots"].as_array().into_iter().flatten() {
        let ten = s["chuong"].as_str().unwrap_or("");
        let ci = chuong.iter().position(|c| c == ten).unwrap_or(0);
        dem[ci] += 1;
        if chuong_truoc != Some(ci) {
            md.push_str(&format!("\n## {ten}\n"));
            chuong_truoc = Some(ci);
        }
        let loi = s["loi"].as_str().unwrap_or("").trim().to_string();
        let nguoi = s["nguoi_noi"].as_str().unwrap_or("").trim().to_string();
        let thoai = s["loai"] == "thoai" && !nguoi.is_empty();
        let toi_thieu = loi.chars().count() as f64 / 14.0;
        let tl = s["thoi_luong_giay"]
            .as_f64()
            .unwrap_or(0.0)
            .max(toi_thieu)
            .clamp(2.5, 12.0);
        let tl = (tl * 10.0).round() / 10.0;
        let ma = format!("C{:02}S{:02}", ci + 1, dem[ci]);
        let phu_de = if thoai {
            format!("{nguoi}: {loi}")
        } else {
            loi.clone()
        };
        let da = &s["dien_anh"];
        md.push_str(&format!(
            "- **{ma}** ({tl:.1}s) {phu_de}\n  - Hình: {}\n  - Máy: cảnh {} · {} · {} · {}mm · {} · ánh sáng {} {}K · {}\n  - Vì sao: {}\n  - Kể chuyện: {}\n",
            s["mo_ta_hinh"].as_str().unwrap_or(""),
            da["canh"],
            da["co_canh"].as_str().unwrap_or(""),
            da["goc_may"].as_str().unwrap_or(""),
            da["tieu_cu_mm"],
            da["chuyen_dong_may"].as_str().unwrap_or(""),
            da["anh_sang"].as_str().unwrap_or(""),
            da["nhiet_mau_k"],
            da["chuyen_canh"].as_str().unwrap_or(""),
            da["ly_do_nghe_thuat"].as_str().unwrap_or(""),
            da["muc_dich_ke_chuyen"].as_str().unwrap_or(""),
        ));
        // Trình dựng 2D chỉ có Ken Burns: quy đổi chuyển động máy; mã gốc giữ trong dien_anh cho 3D.
        let chuyen_dong = da["chuyen_dong_may"]
            .as_str()
            .map(dien_anh::chuyen_dong_2d)
            .or_else(|| {
                s["chuyen_dong"]
                    .as_str()
                    .filter(|c| CHUYEN_DONG.contains(c))
            })
            .unwrap_or("tinh");
        shots.push(
            json!({"ma_shot": ma, "chuong": ten, "loai": "anh", "thoi_luong": tl,
            "chuyen_dong": chuyen_dong, "chu": null, "loi_dan": loi, "phu_de": phu_de,
            "loai_loi": s["loai"], "nguoi_noi": nguoi, "mo_ta_hinh": s["mo_ta_hinh"],
            "cao_trao": s["cao_trao"] == true, "dien_anh": da}),
        );
    }
    (shots, md)
}

pub fn buoc_kich_ban(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let rq = yeu_cau_kich_ban(cfg, da)?;
    let usd = uoc_tinh_usd(cfg, &rq)?;
    let chuong: Vec<String> = chuong_cua_tap(da)?.into_iter().map(|(t, _)| t).collect();
    let model = rq["model"].as_str().unwrap_or("").to_string();
    let mut bdp = bo_dieu_phoi(cfg, da)?;
    bdp.giai_doan.insert(
        "kich_ban_claude".into(),
        Arc::new(GiaiDoanKichBan {
            chuong: chuong.clone(),
            so_shot_toi_thieu: so_shot_toi_thieu(cfg)?,
        }),
    );
    let job_id = chay_job(
        &bdp,
        NCC,
        "kich_ban_claude",
        TAP,
        "tao_tai_san_noi_bo",
        rq,
        usd,
    )?;
    let kb = doc_json(&da.p(REL_KICH_BAN_CLAUDE)?)?;
    let model_phuc_vu = model_phuc_vu(da, &job_id).unwrap_or_else(|| model.clone());
    let (shots, md) = thanh_shot_list(&chuong, &kb);
    ghi_van_ban_nguyen_tu(&da.p("07_kich_ban/tap01_kich_ban.md")?, &md)?;
    ghi_json_nguyen_tu(
        &da.p(CAC_BUOC[3].moc)?,
        &json!({"tap": TAP, "nguon_tao": "claude", "model": model_phuc_vu, "model_yeu_cau": model, "job_id": job_id,
            "tieu_de_tap": kb["tieu_de_tap"], "shots": shots}),
    )?;
    Ok(
        json!({"che_do": "claude", "model": model, "so_shot": shots.len(), "uoc_tinh_toi_da_usd": usd,
        "tong_giay": shots.iter().filter_map(|s| s["thoi_luong"].as_f64()).sum::<f64>()}),
    )
}

// ------------------------------------------------------------------ dùng chung

pub(crate) fn bo_dieu_phoi<'a>(cfg: &'a CauHinh, da: &'a DuAn) -> KetQua<BoDieuPhoi<'a>> {
    let api: Arc<dyn BoChuyenDoi> =
        Arc::new(ClaudeApi::tu_cau_hinh(cfg)?.voi_du_an(da.thu_muc.clone()));
    let mut bdp = BoDieuPhoi::new(cfg, da);
    bdp.bo_chuyen_doi.insert(NCC.into(), api);
    Ok(bdp)
}

/// Tạo (hoặc dùng lại) job rồi chạy. Không tới được `accepted` thì báo lỗi kèm lý do trong nhật ký.
/// Dùng chung cho mọi nhà cung cấp trả phí (Claude, Google TTS...).
pub(crate) fn chay_job(
    bdp: &BoDieuPhoi,
    ncc: &str,
    giai_doan: &str,
    muc: &str,
    hanh_dong: &str,
    rq: Value,
    usd: f64,
) -> KetQua<String> {
    // Đọc lại cổng ngay trước mỗi lần gửi: chủ dự án đóng cổng giữa chừng thì dừng, không gửi tiếp.
    if !cong_ket_noi_ngoai(&CauHinh::nap(&bdp.cfg.goc)?.cong, ncc, true).dat {
        return Err(Loi::DieuPhoi(format!(
            "chưa gửi {muc}: cổng {ncc} đã đóng trong lúc chạy"
        )));
    }
    let model = rq["model"].as_str().unwrap_or("").to_string();
    let payload = json!({"muc": muc, "request": rq});
    // Việc giống hệt đã xong thì dùng lại, không cần kiểm ngân sách. Còn lại: kiểm cổng chi phí
    // TRƯỚC khi tạo job, để thiếu ngân sách không để lại job bị chặn phải gỡ tay.
    let fp = fingerprint(
        &json!({"operation": format!("{giai_doan}:{ncc}"), "muc": muc, "model": model, "payload": payload}),
    )?;
    // Chọn job: đã xong -> dùng lại; đang dở (chờ duyệt, không rõ kết quả...) -> giữ nguyên, không gửi lại mù;
    // chỉ còn lần hỏng nội dung (failed_content) -> chủ dự án bấm chạy lại là một lần thử MỚI, có kiểm ngân sách.
    let jobs = bdp.jobs()?;
    let cung: Vec<_> = jobs
        .values()
        .filter(|j| j.thong_tin["fingerprint"] == fp.as_str())
        .collect();
    let khoa_cua =
        |j: &&crate::trang_thai::Job| j.thong_tin["idempotency_key"].as_str().map(String::from);
    let xong = cung
        .iter()
        .find(|j| j.trang_thai == "accepted")
        .and_then(khoa_cua);
    // Job đã kết thúc mà không xong (hỏng nội dung, đã hủy, lỗi dịch vụ) không được dùng lại:
    // chạy lại là một lần thử mới với khóa mới, vẫn qua kiểm ngân sách.
    let viec_dang_do = cung.iter().find(|j| {
        !["failed_content", "cancelled", "failed_service"].contains(&j.trang_thai.as_str())
    });
    // Đã lưu phản hồi (response_saved/validating/merged): chạy tiếp không gửi lại, nên không cần tạm giữ thêm.
    let da_co_phan_hoi = viec_dang_do.is_some_and(|j| {
        ["response_saved", "validating", "merged"].contains(&j.trang_thai.as_str())
    });
    let dang_do = viec_dang_do.and_then(khoa_cua);
    let khoa = xong
        .clone()
        .or(dang_do)
        .or_else(|| (!cung.is_empty()).then(tao_khoa));
    if xong.is_none() && !da_co_phan_hoi {
        let (da_chi, giu) = chi_phi::tong_chi_tu_nhat_ky(&bdp.da.nhat_ky.doc()?.su_kien);
        let (khac_chi, khac_giu) = chi_phi::tong_chi_du_an_khac(bdp.cfg, &bdp.da.project_id)?;
        let kc = cong_chi_phi(
            &json!(usd),
            &bdp.cfg.cong,
            bdp.da.ngan_sach_usd(),
            da_chi + giu,
            da_chi + giu + khac_chi + khac_giu,
        );
        if !kc.dat {
            return Err(Loi::DieuPhoi(format!(
                "chưa gửi {muc}: {}. Tăng ngân sách dự án bằng lệnh `NovelStudio.exe ngan-sach {} <USD>` hoặc mở lại cổng với ngân sách/trần lớn hơn.",
                kc.ly_do.join("; "),
                bdp.da.project_id
            )));
        }
    }
    let (job_id, _) = bdp.tao_cong_viec(
        giai_doan,
        muc,
        &payload,
        ncc,
        &model,
        hanh_dong,
        usd,
        khoa.as_deref(),
    )?;
    let tt = bdp.chay(&job_id)?;
    if tt != "accepted" {
        return Err(Loi::DieuPhoi(format!(
            "job {job_id} ({muc}) dừng ở '{tt}': {}",
            ly_do_cuoi(bdp.da, &job_id).unwrap_or_else(|| "xem nhật ký".into())
        )));
    }
    Ok(job_id)
}

/// Model đã thật sự trả lời job (khác model yêu cầu nếu Claude chuyển sang model dự phòng).
fn model_phuc_vu(da: &DuAn, job_id: &str) -> Option<String> {
    da.nhat_ky.doc().ok()?.su_kien.iter().rev().find_map(|e| {
        (e["job_id"] == job_id && e["loai"] == "chi_phi_thuc_te")
            .then(|| {
                e["du_lieu"]["usage"]["model_phuc_vu"]
                    .as_str()
                    .map(String::from)
            })
            .flatten()
    })
}

pub(crate) fn ly_do_cuoi(da: &DuAn, job_id: &str) -> Option<String> {
    da.nhat_ky.doc().ok()?.su_kien.iter().rev().find_map(|e| {
        (e["job_id"] == job_id && e["loai"] == "chuyen_trang_thai")
            .then(|| e["du_lieu"]["ly_do"].as_str().map(String::from))
            .flatten()
            .filter(|s| !s.is_empty())
    })
}

/// Ước tính chi phí cận trên cho giao diện, trước khi bấm Chạy. Không gửi gì đi.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn) -> Value {
    uoc_tinh_voi(cfg, da, false)
}

/// `bo_qua_cong`: ước tính cả khi cổng đóng (trang Cài đặt, lệnh `san-sang`), không gửi gì đi.
pub fn uoc_tinh_voi(cfg: &CauHinh, da: &DuAn, bo_qua_cong: bool) -> Value {
    if !bo_qua_cong && !dung_claude(cfg) {
        return json!({"che_do": "gia_lap", "ghi_chu": "Cổng Claude đang đóng: bước 2 và 4 chạy giả lập, 0 đồng."});
    }
    let mot = |rqs: KetQua<Vec<Value>>| match rqs.and_then(|ds| {
        let model = ds
            .first()
            .and_then(|r| r["model"].as_str())
            .unwrap_or("")
            .to_string();
        let tung: Vec<f64> = ds
            .iter()
            .map(|r| uoc_tinh_usd(cfg, r))
            .collect::<KetQua<_>>()?;
        let usd: f64 = tung.iter().sum();
        // Lần gọi đắt nhất: để so với trần mỗi việc của cổng.
        let lon_nhat = tung.iter().copied().fold(0.0, f64::max);
        Ok(
            json!({"model": model, "so_lan_goi": ds.len(), "usd_toi_da": (usd * 1e4).ceil() / 1e4,
            "usd_lan_lon_nhat": (lon_nhat * 1e4).ceil() / 1e4}),
        )
    }) {
        Ok(v) => v,
        Err(e) => json!({"loi": e.to_string()}),
    };
    json!({"che_do": "claude", "co_khoa": crate::claude::co_khoa(cfg), "ngan_sach_du_an": da.ngan_sach_usd(),
        "bible": mot(yeu_cau_bible(cfg, da).map(|d| d.into_iter().map(|(_, r)| r).collect())),
        "kich_ban": mot(yeu_cau_kich_ban(cfg, da).map(|r| vec![r])),
        "ghi_chu": "Cận trên: tính đủ max_tokens đầu ra. Việc đã chạy xong với cùng nội dung không bị tính lại."})
}

/// Cận trên số token của một ảnh gửi Claude (ảnh lớn được thu nhỏ phía máy chủ; ~1.600 token với ảnh
/// 1,15 MP, model mới nhận ảnh nét hơn tới ~4.800). Lấy 5.000 cho chắc: dự trù thừa, không thiếu.
pub(crate) const TOKEN_MOI_ANH_TOI_DA: u64 = 5000;

/// Số ký tự chữ trong nội dung tin nhắn (chuỗi, hoặc mảng khối có khối `text`).
fn so_ky_tu_noi_dung(c: &Value) -> usize {
    match c {
        Value::String(s) => s.chars().count(),
        Value::Array(a) => a
            .iter()
            .filter_map(|k| k["text"].as_str())
            .map(|s| s.chars().count())
            .sum(),
        _ => 0,
    }
}

/// Số khối ảnh trong các tin nhắn.
fn so_anh(messages: &Value) -> u64 {
    messages
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|m| m["content"].as_array().into_iter().flatten())
        .filter(|k| k["type"] == "image")
        .count() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kich_ban_thoai_phai_co_nguoi_noi() {
        let gd = GiaiDoanKichBan {
            chuong: vec!["c1.txt".into()],
            so_shot_toi_thieu: 1,
        };
        let shot = |nguoi: &str| {
            json!({"shots": [{"chuong": "c1.txt", "loai": "thoai", "nguoi_noi": nguoi,
                "loi": "Xin chào.", "mo_ta_hinh": "a", "thoi_luong_giay": 3.0,
                "dien_anh": dien_anh::gia_lap(0, 1, false)}]})
        };
        assert!(gd.kiem_kich_ban(&shot("Tô Bình")).is_ok());
        // Thiếu khối điện ảnh hoặc khối sai: không nhận phản hồi.
        let mut thieu = shot("Tô Bình");
        thieu["shots"][0]
            .as_object_mut()
            .unwrap()
            .remove("dien_anh");
        let loi = gd.kiem_kich_ban(&thieu).unwrap_err();
        assert!(
            loi.iter().any(|l| l.contains("thiếu khối dien_anh")),
            "{loi:?}"
        );
        let mut sai = shot("Tô Bình");
        sai["shots"][0]["dien_anh"]["co_canh"] = json!("XL");
        assert!(gd.kiem_kich_ban(&sai).is_err());
        let mut dai = shot("Tô Bình");
        dai["shots"][0]["loi"] = json!("a".repeat(LOI_TOI_DA_KY_TU + 1));
        let loi = gd.kiem_kich_ban(&dai).unwrap_err();
        assert!(loi.iter().any(|l| l.contains("quá 168")), "{loi:?}");
        let loi = gd.kiem_kich_ban(&shot(" ")).unwrap_err();
        assert!(loi.iter().any(|l| l.contains("thiếu người nói")), "{loi:?}");
    }

    #[test]
    fn gop_bible_cong_so_lan_va_gom_mo_ta() {
        let kq = vec![
            (
                "c1.txt".to_string(),
                json!({"tom_tat": "a", "nhan_vat": [
                {"ten": "Tô Bình", "vai_tro": "chính", "ngoai_hinh": "tóc đen", "trang_phuc": "", "tinh_cach": "", "so_lan_nhac": 5},
                {"ten": "Mèo", "vai_tro": "", "ngoai_hinh": "", "trang_phuc": "", "tinh_cach": "", "so_lan_nhac": 1}],
                "boi_canh": [{"ten": "Cửa hàng", "mo_ta": "nhỏ"}], "dao_cu": []}),
            ),
            (
                "c2.txt".to_string(),
                json!({"tom_tat": "b", "nhan_vat": [
                {"ten": "Tô Bình", "vai_tro": "chính", "ngoai_hinh": "mắt sáng", "trang_phuc": "áo trắng", "tinh_cach": "", "so_lan_nhac": 3}],
                "boi_canh": [{"ten": "Cửa hàng", "mo_ta": "khác"}], "dao_cu": [{"ten": "Lồng", "mo_ta": "sắt"}]}),
            ),
        ];
        let (nv, bc, dc, tt) = gop_bible(&kq);
        assert_eq!(nv[0]["ten"], "Tô Bình");
        assert_eq!(nv[0]["so_lan_xuat_hien"], 8);
        assert_eq!(nv[0]["xuat_hien_dau"], "c1.txt");
        assert_eq!(nv[0]["ngoai_hinh"], "tóc đen; mắt sáng");
        assert_eq!(nv[0]["vai_tro"], "chính");
        assert_eq!(nv[1]["id"], "nv_02");
        assert_eq!(bc, vec![json!({"ten": "Cửa hàng", "mo_ta": "nhỏ"})]);
        assert_eq!(dc.len(), 1);
        assert_eq!(tt.len(), 2);
    }

    #[test]
    fn shot_list_tu_kich_ban() {
        let ch = vec!["c1.txt".to_string(), "c2.txt".to_string()];
        let kb = json!({"tieu_de_tap": "Tập 1", "shots": [
            {"chuong": "c1.txt", "loai": "dan", "nguoi_noi": "", "loi": "Ngắn.", "mo_ta_hinh": "a shop", "chuyen_dong": "zoom_in", "thoi_luong_giay": 1.0},
            {"chuong": "c1.txt", "loai": "thoai", "nguoi_noi": "Tô Bình", "loi": "Chào mừng quý khách đến cửa hàng thú cưng của tôi, hôm nay có gì cần không ạ?", "mo_ta_hinh": "b", "chuyen_dong": "pan_trai", "thoi_luong_giay": 3.0},
            {"chuong": "c2.txt", "loai": "dan", "nguoi_noi": "", "loi": "Hết.", "mo_ta_hinh": "c", "chuyen_dong": "zoom_out", "thoi_luong_giay": 30.0}]});
        let (shots, md) = thanh_shot_list(&ch, &kb);
        let ma: Vec<&str> = shots
            .iter()
            .map(|s| s["ma_shot"].as_str().unwrap())
            .collect();
        assert_eq!(ma, ["C01S01", "C01S02", "C02S01"]);
        assert_eq!(shots[0]["thoi_luong"], 2.5);
        assert!(shots[1]["thoi_luong"].as_f64().unwrap() >= 5.0);
        assert_eq!(shots[2]["thoi_luong"], 12.0);
        assert!(
            shots[1]["phu_de"]
                .as_str()
                .unwrap()
                .starts_with("Tô Bình: ")
        );
        assert_eq!(shots[1]["loi_dan"], kb["shots"][1]["loi"]);
        assert!(md.contains("## c2.txt") && md.contains("Tập 1"));
    }

    #[test]
    fn request_dung_cau_truc() {
        let c = CauHinhBuoc {
            model: "claude-sonnet-5-5".into(),
            effort: "medium".into(),
            max_tokens: 16000,
        };
        let r = tao_request(&c, "hệ thống", "nội dung".into(), schema_bible());
        assert!(r.get("fallbacks").is_none());
        assert_eq!(r["output_config"]["format"]["type"], "json_schema");
        assert_eq!(r["output_config"]["effort"], "medium");
        assert_eq!(
            r["output_config"]["format"]["schema"]["additionalProperties"],
            false
        );
        assert!(r.get("thinking").is_none() && r.get("temperature").is_none());
    }
}
