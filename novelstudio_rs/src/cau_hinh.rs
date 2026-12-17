//! Cấu hình, trạng thái cổng an toàn và bí mật. Định dạng file giữ nguyên bản Python.
//!
//! Cổng sai cấu trúc / không khớp nhật ký cổng -> coi như ĐÓNG HOÀN TOÀN (fail-closed).
//! Đường ghi cổng DUY NHẤT là `doi_trang_thai_cong`; giao diện app không gọi hàm này.
//! Bí mật chỉ ở biến môi trường hoặc file ngoài OneDrive (mặc định C:/NovelStudio_local/bi_mat.env).

use crate::loi::{KetQua, Loi};
use crate::nhat_ky::{KhoaTep, bam_ban_ghi};
use crate::tien_ich::{
    bay_gio_utc, doc_json, ghi_byte_nguyen_tu, ghi_json_nguyen_tu, json_on_dinh, la_so_khong_am,
    sha256_bytes,
};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const TEP_CAU_HINH: &str = "01_cau_hinh/cau_hinh.json";
pub const TEP_CONG: &str = "01_cau_hinh/trang_thai_cong.json";
pub const TEP_CHINH_SACH: &str = "01_cau_hinh/chinh_sach.json";
pub const TEP_NHA_CUNG_CAP: &str = "01_cau_hinh/nha_cung_cap.json";
pub const TEP_NHAT_KY_CONG: &str = "08_nhat_ky_he_thong/nhat_ky_cong.jsonl";
pub const THU_MUC_SAO_LUU_CONG: &str = "01_cau_hinh/sao_luu_cong";
pub const TEP_BI_MAT_MAC_DINH: &str = "C:/NovelStudio_local/bi_mat.env";
const NGUOI_CAM: [&str; 5] = ["ai:", "claude", "codex", "he_thong", "gia_lap"];

pub fn cong_dong_hoan_toan() -> Value {
    json!({"GATE_0": "BLOCKED", "GATE_1": "BLOCKED", "EXTERNAL_API": "NOT_CONNECTED",
           "STAGING_PILOT": "NOT_AUTHORIZED", "MVP_EXTERNAL_API_BUDGET_USD": 0,
           "nha_cung_cap_duoc_phep": [], "tran_chi_phi_moi_cong_viec_usd": 0, "lich_su": []})
}

const GIA_TRI_CONG: [(&str, [&str; 2]); 4] = [
    ("GATE_0", ["BLOCKED", "OPEN"]),
    ("GATE_1", ["BLOCKED", "OPEN"]),
    ("EXTERNAL_API", ["NOT_CONNECTED", "CONNECTED"]),
    ("STAGING_PILOT", ["NOT_AUTHORIZED", "AUTHORIZED"]),
];

/// Danh sách lỗi (rỗng = hợp lệ). Có lỗi -> nơi gọi phải coi cổng là ĐÓNG.
pub fn kiem_tra_trang_thai_cong(cong: &Value, ncc_hop_le: Option<&[String]>) -> Vec<String> {
    let Some(m) = cong.as_object() else {
        return vec!["trạng thái cổng không phải object JSON".into()];
    };
    let mut loi = vec![];
    let bat_buoc = [
        "GATE_0",
        "GATE_1",
        "EXTERNAL_API",
        "STAGING_PILOT",
        "MVP_EXTERNAL_API_BUDGET_USD",
        "nha_cung_cap_duoc_phep",
        "tran_chi_phi_moi_cong_viec_usd",
        "lich_su",
    ];
    for k in bat_buoc {
        if !m.contains_key(k) {
            loi.push(format!("thiếu trường '{k}'"));
        }
    }
    for k in m.keys() {
        if !bat_buoc.contains(&k.as_str()) && !k.starts_with('_') {
            loi.push(format!("trường lạ '{k}'"));
        }
    }
    for (k, tap) in GIA_TRI_CONG {
        if let Some(v) = m.get(k)
            && !v.as_str().is_some_and(|s| tap.contains(&s))
        {
            loi.push(format!("{k} = {v} không hợp lệ"));
        }
    }
    let ngan_sach = &cong["MVP_EXTERNAL_API_BUDGET_USD"];
    let tran = &cong["tran_chi_phi_moi_cong_viec_usd"];
    if m.contains_key("MVP_EXTERNAL_API_BUDGET_USD") && !la_so_khong_am(ngan_sach) {
        loi.push("MVP_EXTERNAL_API_BUDGET_USD phải là số >= 0".into());
    }
    if m.contains_key("tran_chi_phi_moi_cong_viec_usd") && !la_so_khong_am(tran) {
        loi.push("tran_chi_phi_moi_cong_viec_usd phải là số >= 0".into());
    }
    let mut ds: Vec<String> = vec![];
    if let Some(v) = m.get("nha_cung_cap_duoc_phep") {
        match v.as_array() {
            Some(a) if a.iter().all(|x| x.as_str().is_some_and(|s| !s.is_empty())) => {
                ds = a
                    .iter()
                    .map(|x| x.as_str().unwrap_or_default().to_string())
                    .collect();
                if let Some(hl) = ncc_hop_le {
                    let la: Vec<&String> = ds.iter().filter(|x| !hl.contains(x)).collect();
                    if !la.is_empty() {
                        loi.push(format!(
                            "allowlist có nhà cung cấp không có trong danh mục: {la:?}"
                        ));
                    }
                }
            }
            _ => loi.push("nha_cung_cap_duoc_phep phải là mảng chuỗi".into()),
        }
    }
    let lich_su = match m.get("lich_su") {
        Some(Value::Array(a)) if a.iter().all(Value::is_object) => a.clone(),
        Some(_) => {
            loi.push("lich_su phải là mảng object".into());
            vec![]
        }
        None => vec![],
    };
    if !loi.is_empty() {
        return loi;
    }
    let (ns, tr) = (
        ngan_sach.as_f64().unwrap_or(0.0),
        tran.as_f64().unwrap_or(0.0),
    );
    if tr > ns {
        loi.push(format!(
            "trần mỗi job ({tr}) lớn hơn ngân sách toàn cục ({ns})"
        ));
    }
    if cong["EXTERNAL_API"] == "NOT_CONNECTED" && !ds.is_empty() {
        loi.push("EXTERNAL_API=NOT_CONNECTED nhưng allowlist không rỗng".into());
    }
    if cong["EXTERNAL_API"] == "CONNECTED" {
        if ds.is_empty() {
            loi.push("EXTERNAL_API=CONNECTED nhưng allowlist rỗng".into());
        }
        let cuoi = lich_su.last().cloned().unwrap_or(json!({}));
        if cuoi["viec"] != "mo-api" {
            loi.push(
                "EXTERNAL_API=CONNECTED nhưng bản ghi lịch sử cuối không phải 'mo-api'".into(),
            );
        } else {
            if !cuoi["nguoi"]
                .as_str()
                .is_some_and(|s| s.trim().chars().count() >= 2)
            {
                loi.push("bản ghi 'mo-api' cuối thiếu người duyệt".into());
            }
            if cuoi["ngan_sach_usd"].as_f64() != Some(ns)
                || cuoi["tran_moi_job_usd"].as_f64() != Some(tr)
            {
                loi.push("ngân sách/trần hiện tại không khớp bản ghi 'mo-api' cuối".into());
            }
            let mut mo: Vec<String> = vec![];
            for muc in &lich_su {
                match muc["viec"].as_str() {
                    Some("dong-api") => mo.clear(),
                    Some("mo-api") => {
                        mo.push(muc["nha_cung_cap"].as_str().unwrap_or_default().into())
                    }
                    _ => {}
                }
            }
            let ngoai: Vec<&String> = ds.iter().filter(|x| !mo.contains(x)).collect();
            if !ngoai.is_empty() {
                loi.push(format!(
                    "allowlist có nhà cung cấp không có bản ghi 'mo-api' tương ứng: {ngoai:?}"
                ));
            }
        }
    }
    loi
}

pub fn la_cong_dong(c: &Value) -> bool {
    c["GATE_0"] == "BLOCKED"
        && c["GATE_1"] == "BLOCKED"
        && c["EXTERNAL_API"] == "NOT_CONNECTED"
        && c["STAGING_PILOT"] == "NOT_AUTHORIZED"
        && c["MVP_EXTERNAL_API_BUDGET_USD"].as_f64() == Some(0.0)
        && c["tran_chi_phi_moi_cong_viec_usd"].as_f64() == Some(0.0)
        && c["nha_cung_cap_duoc_phep"]
            .as_array()
            .is_none_or(Vec::is_empty)
}

pub fn bam_trang_thai(c: &Value) -> String {
    sha256_bytes(&json_on_dinh(c))
}

/// Phát lại nhật ký cổng. Trả (sự kiện hợp lệ, lỗi).
pub fn doc_nhat_ky_cong(goc: &Path) -> (Vec<Value>, Vec<String>) {
    let p = goc.join(TEP_NHAT_KY_CONG);
    let Ok(du_lieu) = fs::read(&p) else {
        return (vec![], vec![]);
    };
    if du_lieu.is_empty() {
        return (vec![], vec![]);
    }
    let mut dong: Vec<&[u8]> = du_lieu.split(|b| *b == b'\n').collect();
    let mut loi = vec![];
    if dong.last() != Some(&&b""[..]) {
        loi.push("dòng cuối nhật ký cổng ghi dở".to_string());
    }
    dong.pop();
    let mut sk: Vec<Value> = vec![];
    let mut truoc = "GOC".to_string();
    const TRUONG: [&str; 9] = [
        "phien_ban_nhat_ky",
        "seq",
        "event_id",
        "loai",
        "du_lieu",
        "bam_du_lieu",
        "bam_truoc",
        "luc",
        "bam",
    ];
    for (i, raw) in dong.iter().enumerate() {
        let Ok(rec) = serde_json::from_slice::<Value>(raw) else {
            loi.push(format!("dòng {i} hỏng"));
            break;
        };
        let Some(m) = rec
            .as_object()
            .filter(|m| m.len() == TRUONG.len() && TRUONG.iter().all(|k| m.contains_key(*k)))
        else {
            loi.push(format!("dòng {i} sai cấu trúc"));
            break;
        };
        if m["seq"].as_u64() != Some(i as u64) {
            loi.push(format!("dòng {i} lệch seq"));
            break;
        }
        if m["bam_truoc"].as_str() != Some(truoc.as_str()) {
            loi.push(format!("dòng {i} đứt chuỗi băm"));
            break;
        }
        if m["bam"].as_str() != Some(bam_ban_ghi(m).as_str())
            || m["bam_du_lieu"].as_str()
                != Some(sha256_bytes(&json_on_dinh(&m["du_lieu"])).as_str())
        {
            loi.push(format!("dòng {i} bị sửa (băm không khớp)"));
            break;
        }
        truoc = m["bam"].as_str().unwrap_or_default().into();
        sk.push(rec);
    }
    (sk, loi)
}

pub fn doi_chieu_nhat_ky_cong(goc: &Path, cong: &Value) -> Vec<String> {
    let (sk, loi) = doc_nhat_ky_cong(goc);
    if !loi.is_empty() {
        return vec![format!("nhật ký cổng hỏng: {}", loi.join("; "))];
    }
    match sk.last() {
        None if la_cong_dong(cong) => vec![],
        None => vec!["cổng không ở trạng thái đóng nhưng chưa có nhật ký thay đổi cổng".into()],
        Some(cuoi) if cuoi["du_lieu"]["bam_trang_thai_moi"] != bam_trang_thai(cong).as_str() => {
            vec!["file cổng khác bản ghi cuối của nhật ký cổng (sửa ngoài lệnh cổng)".into()]
        }
        _ => vec![],
    }
}

/// Đọc danh mục nhà cung cấp. Bản cấu hình cũ chưa có mục Google TTS, Gemini ảnh, Kling thì thêm mục mặc định
/// (giá CHƯA xác minh) trong bộ nhớ; file chỉ được ghi lại khi chủ dự án chạy `xac-minh-gia`.
pub fn doc_nha_cung_cap(goc: &Path) -> KetQua<Value> {
    let p = goc.join(TEP_NHA_CUNG_CAP);
    if !p.is_file() {
        return Err(Loi::CauHinh(format!(
            "thiếu file cấu hình: {TEP_NHA_CUNG_CAP}"
        )));
    }
    let mut v = doc_json(&p)?;
    if let Some(m) = v["nha_cung_cap"].as_object_mut() {
        m.entry(crate::google_tts::NCC)
            .or_insert_with(crate::google_tts::muc_cau_hinh_mac_dinh);
        m.entry(crate::gemini_anh::NCC)
            .or_insert_with(crate::gemini_anh::muc_cau_hinh_mac_dinh);
        m.entry(crate::kling::NCC)
            .or_insert_with(crate::kling::muc_cau_hinh_mac_dinh);
        m.entry(crate::meshy::NCC)
            .or_insert_with(crate::meshy::muc_cau_hinh_mac_dinh);
        m.entry(crate::tu_lieu::NCC_WIKI)
            .or_insert_with(crate::tu_lieu::muc_cau_hinh_mac_dinh_wiki);
        m.entry(crate::tu_lieu::NCC_THU_VIEN)
            .or_insert_with(crate::tu_lieu::muc_cau_hinh_mac_dinh_thu_vien);
    }
    Ok(v)
}

fn danh_muc_ncc(goc: &Path) -> KetQua<Vec<String>> {
    Ok(doc_nha_cung_cap(goc)?["nha_cung_cap"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default())
}

/// ĐƯỜNG GHI DUY NHẤT cho trạng thái cổng. Nơi gọi (dòng lệnh) phải lo xác nhận tương tác của chủ dự án.
/// Thứ tự trong khóa: đọc lại + kiểm -> dựng trạng thái mới + kiểm -> sao lưu -> ghi nhật ký -> ghi file cổng.
pub fn doi_trang_thai_cong(
    goc: &Path,
    viec: &str,
    nguoi: &str,
    ncc: Option<&str>,
    ngan_sach: Option<f64>,
    tran: Option<f64>,
) -> KetQua<Value> {
    let tu_choi = |m: String| Err(Loi::DoiCong(m));
    if viec != "mo-api" && viec != "dong-api" {
        return tu_choi(format!("việc '{viec}' không hợp lệ"));
    }
    let nguoi = nguoi.trim();
    if nguoi.chars().count() < 2
        || NGUOI_CAM
            .iter()
            .any(|c| nguoi.to_lowercase().starts_with(c))
    {
        return tu_choi(
            "tên người thực hiện không hợp lệ (phải là người thật, không phải AI/hệ thống)".into(),
        );
    }
    let dm = danh_muc_ncc(goc)?;
    if viec == "mo-api" {
        let mut loi = vec![];
        if !ncc.is_some_and(|n| dm.iter().any(|x| x == n)) {
            loi.push(format!("nhà cung cấp {ncc:?} không có trong danh mục"));
        }
        for (ten, v) in [("ngân sách", ngan_sach), ("trần mỗi job", tran)] {
            if !v.is_some_and(|x| x.is_finite() && x >= 0.0) {
                loi.push(format!("{ten} phải là số hữu hạn >= 0"));
            }
        }
        if loi.is_empty() && tran > ngan_sach {
            loi.push("trần mỗi job lớn hơn ngân sách".into());
        }
        if !loi.is_empty() {
            return tu_choi(format!("tham số mở cổng không hợp lệ: {}", loi.join("; ")));
        }
    }
    let p = goc.join(TEP_CONG);
    let mut khoa_p = p.clone().into_os_string();
    khoa_p.push(".lock");
    let _khoa = KhoaTep::lay(Path::new(&khoa_p), Duration::from_secs(30))?;
    let raw =
        fs::read(&p).map_err(|_| Loi::DoiCong(format!("thiếu {TEP_CONG} - không đổi cổng")))?;
    let cu: Value = serde_json::from_slice(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw))
        .map_err(|e| Loi::DoiCong(format!("file cổng hỏng ({e}) - TỪ CHỐI đổi")))?;
    let mut loi = kiem_tra_trang_thai_cong(&cu, Some(&dm));
    if loi.is_empty() {
        loi = doi_chieu_nhat_ky_cong(goc, &cu);
    }
    if !loi.is_empty() {
        return tu_choi(format!(
            "trạng thái cổng hiện tại không xác minh được - TỪ CHỐI: {}",
            loi.join("; ")
        ));
    }
    let luc = bay_gio_utc();
    let mut moi = cu.clone();
    let m = moi.as_object_mut().expect("đã kiểm là object");
    if viec == "mo-api" {
        let n = ncc.unwrap_or_default();
        m.insert("EXTERNAL_API".into(), json!("CONNECTED"));
        m.insert("MVP_EXTERNAL_API_BUDGET_USD".into(), json!(ngan_sach));
        m.insert("tran_chi_phi_moi_cong_viec_usd".into(), json!(tran));
        let mut ds: Vec<String> = m["nha_cung_cap_duoc_phep"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(String::from))
            .collect();
        ds.push(n.into());
        ds.sort();
        ds.dedup();
        m.insert("nha_cung_cap_duoc_phep".into(), json!(ds));
        lich_su_mut(m).push(json!({"luc": luc, "viec": "mo-api", "nguoi": nguoi, "nha_cung_cap": n, "ngan_sach_usd": ngan_sach, "tran_moi_job_usd": tran}));
    } else {
        m.insert("EXTERNAL_API".into(), json!("NOT_CONNECTED"));
        m.insert("MVP_EXTERNAL_API_BUDGET_USD".into(), json!(0));
        m.insert("nha_cung_cap_duoc_phep".into(), json!([]));
        m.insert("tran_chi_phi_moi_cong_viec_usd".into(), json!(0));
        lich_su_mut(m).push(json!({"luc": luc, "viec": "dong-api", "nguoi": nguoi}));
    }
    let loi = kiem_tra_trang_thai_cong(&moi, Some(&dm));
    if !loi.is_empty() {
        return tu_choi(format!(
            "trạng thái mới không hợp lệ - không ghi: {}",
            loi.join("; ")
        ));
    }
    let sl = goc.join(THU_MUC_SAO_LUU_CONG);
    fs::create_dir_all(&sl)?;
    let ten = format!(
        "trang_thai_cong_{}_{}",
        luc.replace([':', '-'], ""),
        &sha256_bytes(&raw)[..8]
    );
    let mut p_sl = sl.join(format!("{ten}.json"));
    let mut n = 2;
    while p_sl.exists() {
        p_sl = sl.join(format!("{ten}_{n}.json"));
        n += 1;
    }
    ghi_byte_nguyen_tu(&p_sl, &raw)?;
    let (sk, loi_nk) = doc_nhat_ky_cong(goc);
    if !loi_nk.is_empty() {
        return tu_choi(format!(
            "nhật ký cổng hỏng - không ghi: {}",
            loi_nk.join("; ")
        ));
    }
    let du_lieu = json!({"viec": viec, "nguoi": nguoi, "nha_cung_cap": ncc,
        "ngan_sach_usd": moi["MVP_EXTERNAL_API_BUDGET_USD"], "tran_moi_job_usd": moi["tran_chi_phi_moi_cong_viec_usd"],
        "bam_trang_thai_cu": bam_trang_thai(&cu), "bam_trang_thai_moi": bam_trang_thai(&moi),
        "sao_luu": format!("{THU_MUC_SAO_LUU_CONG}/{}", p_sl.file_name().unwrap_or_default().to_string_lossy())});
    let mut rec = Map::new();
    rec.insert("phien_ban_nhat_ky".into(), json!(1));
    rec.insert("seq".into(), json!(sk.len()));
    rec.insert("event_id".into(), json!(format!("cong_{}", sk.len())));
    rec.insert("loai".into(), json!("doi_cong"));
    rec.insert(
        "bam_du_lieu".into(),
        json!(sha256_bytes(&json_on_dinh(&du_lieu))),
    );
    rec.insert("du_lieu".into(), du_lieu);
    rec.insert(
        "bam_truoc".into(),
        sk.last().map(|e| e["bam"].clone()).unwrap_or(json!("GOC")),
    );
    rec.insert("luc".into(), json!(luc));
    let bam = bam_ban_ghi(&rec);
    rec.insert("bam".into(), json!(bam));
    let p_nk = goc.join(TEP_NHAT_KY_CONG);
    fs::create_dir_all(p_nk.parent().expect("có cha"))?;
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p_nk)?;
    let mut dong = json_on_dinh(&Value::Object(rec));
    dong.push(b'\n');
    f.write_all(&dong)?;
    f.sync_all()?;
    ghi_json_nguyen_tu(&p, &moi)?;
    if bam_trang_thai(&doc_json(&p)?) != bam_trang_thai(&moi) {
        return tu_choi("ghi xong nhưng đọc lại không khớp - cổng sẽ bị coi là ĐÓNG".into());
    }
    Ok(moi)
}

fn lich_su_mut(m: &mut Map<String, Value>) -> &mut Vec<Value> {
    if !m.get("lich_su").is_some_and(Value::is_array) {
        m.insert("lich_su".into(), json!([]));
    }
    m.get_mut("lich_su")
        .and_then(Value::as_array_mut)
        .expect("vừa đặt mảng")
}

/// Thư mục gốc: biến NOVELSTUDIO_GOC, hoặc đi ngược lên tìm CLAUDE.md + 01_cau_hinh.
pub fn tim_goc(bat_dau: &Path) -> KetQua<PathBuf> {
    if let Ok(env) = std::env::var("NOVELSTUDIO_GOC") {
        return Ok(PathBuf::from(env));
    }
    let mut p = bat_dau.to_path_buf();
    loop {
        if p.join("CLAUDE.md").is_file() && p.join("01_cau_hinh").is_dir() {
            return Ok(p);
        }
        if !p.pop() {
            return Err(Loi::CauHinh(
                "không tìm thấy thư mục gốc NovelStudio (cần CLAUDE.md + 01_cau_hinh/)".into(),
            ));
        }
    }
}

#[derive(Debug, Clone)]
pub struct CauHinh {
    pub goc: PathBuf,
    pub chung: Value,
    pub chinh_sach: Value,
    pub nha_cung_cap: Value,
    pub cong: Value,
    pub loi_cong: Vec<String>,
}

impl CauHinh {
    pub fn nap(goc: &Path) -> KetQua<Self> {
        let doc = |rel: &str| {
            let p = goc.join(rel);
            if !p.is_file() {
                return Err(Loi::CauHinh(format!("thiếu file cấu hình: {rel}")));
            }
            doc_json(&p)
        };
        let chung = doc(TEP_CAU_HINH)?;
        let chinh_sach = doc(TEP_CHINH_SACH)?;
        let nha_cung_cap = doc_nha_cung_cap(goc)?;
        let hop_le: Vec<String> = nha_cung_cap["nha_cung_cap"]
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        let (cong, loi_cong) = match doc_json(&goc.join(TEP_CONG)) {
            Err(e) => (
                cong_dong_hoan_toan(),
                vec![format!("không đọc được {TEP_CONG}: {e}")],
            ),
            Ok(c) => {
                let mut l = kiem_tra_trang_thai_cong(&c, Some(&hop_le));
                if l.is_empty() {
                    l = doi_chieu_nhat_ky_cong(goc, &c);
                }
                if l.is_empty() {
                    (c, l)
                } else {
                    (cong_dong_hoan_toan(), l)
                }
            }
        };
        Ok(Self {
            goc: goc.to_path_buf(),
            chung,
            chinh_sach,
            nha_cung_cap,
            cong,
            loi_cong,
        })
    }

    pub fn duong_dan(&self, khoa: &str) -> PathBuf {
        self.goc
            .join(self.chung["duong_dan"][khoa].as_str().unwrap_or(khoa))
    }

    pub fn thu_muc_du_an(&self) -> PathBuf {
        self.duong_dan("du_an")
    }

    pub fn preset(&self, ten: Option<&str>) -> KetQua<Value> {
        let ten = ten
            .or(self.chung["preset_dang_dung"].as_str())
            .unwrap_or("tiet_kiem");
        self.chung["presets"]
            .get(ten)
            .cloned()
            .ok_or_else(|| Loi::CauHinh(format!("preset '{ten}' không tồn tại")))
    }

    pub fn media(&self, khoa: &str) -> Option<String> {
        self.chung["media"][khoa].as_str().map(String::from)
    }

    pub fn tep_bi_mat(&self) -> PathBuf {
        std::env::var("NOVELSTUDIO_BI_MAT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                PathBuf::from(
                    self.chung["bi_mat"]["tep_ngoai_onedrive"]
                        .as_str()
                        .unwrap_or(TEP_BI_MAT_MAC_DINH),
                )
            })
    }

    /// Thư mục máy cục bộ ngoài OneDrive (cạnh tệp khóa, mặc định C:/NovelStudio_local): nơi đặt công cụ
    /// lớn như Blender, Rhubarb để không bị đồng bộ lên mây.
    pub fn thu_muc_cuc_bo(&self) -> Option<PathBuf> {
        self.tep_bi_mat()
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .map(Path::to_path_buf)
    }

    fn trong_du_an(&self, p: &Path) -> bool {
        match (
            crate::duong_dan::dunce_canon(&self.goc),
            crate::duong_dan::dunce_canon(p),
        ) {
            (Ok(g), Ok(x)) => x.starts_with(g),
            _ => false,
        }
    }

    /// Giá trị bí mật hoặc None. Không ghi log, không in. File bí mật nằm trong dự án thì bỏ qua.
    pub fn doc_bi_mat(&self, ten_bien: &str) -> Option<String> {
        if let Ok(v) = std::env::var(ten_bien)
            && !v.is_empty()
        {
            return Some(v);
        }
        let p = self.tep_bi_mat();
        if !p.is_file() || self.trong_du_an(&p) {
            return None;
        }
        let s = fs::read_to_string(&p).ok()?;
        s.lines()
            .filter(|d| !d.trim_start().starts_with('#'))
            .find_map(|d| {
                let (k, v) = d.split_once('=')?;
                (k.trim() == ten_bien)
                    .then(|| v.trim().trim_matches(['"', '\'']).to_string())
                    .filter(|v| !v.is_empty())
            })
    }

    pub fn tep_bi_mat_nam_trong_du_an(&self) -> bool {
        self.trong_du_an(&self.tep_bi_mat())
    }
}

/// Quét file có tên nghi chứa khóa trong dự án (để cảnh báo, không đọc giá trị).
pub fn tim_tep_nghi_bi_mat(goc: &Path) -> Vec<String> {
    let mut nghi = vec![];
    let mut ngan = vec![goc.to_path_buf()];
    while let Some(d) = ngan.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let ten = e.file_name().to_string_lossy().to_string();
            let p = e.path();
            if p.is_dir() {
                if ![".git", ".venv", "node_modules", "99_luu_tru_cu", "target"]
                    .contains(&ten.as_str())
                {
                    ngan.push(p);
                }
            } else if [".env", "bi_mat.env", "secrets.json"].contains(&ten.as_str()) {
                nghi.push(
                    p.strip_prefix(goc)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    nghi
}

/// Chủ dự án xác nhận đã đối chiếu giá một model với trang giá chính thức. Không có bước này,
/// cổng chi phí chặn mọi lần gọi trả phí của model đó.
pub fn xac_minh_gia(goc: &Path, ncc: &str, model: &str, nguoi: &str) -> KetQua<Value> {
    if !crate::cong::nguoi_hop_le(nguoi) {
        return Err(Loi::CauHinh(
            "tên người thực hiện không hợp lệ (phải là người thật)".into(),
        ));
    }
    let p = goc.join(TEP_NHA_CUNG_CAP);
    let mut v = doc_nha_cung_cap(goc)?;
    let g = v["nha_cung_cap"][ncc]["bang_gia"]
        .get_mut(model)
        .ok_or_else(|| {
            Loi::CauHinh(format!(
                "không có giá {ncc}/{model} trong {TEP_NHA_CUNG_CAP}"
            ))
        })?;
    for k in ["input_usd_moi_trieu", "output_usd_moi_trieu"] {
        if !g[k].as_f64().is_some_and(|x| x.is_finite() && x >= 0.0) {
            return Err(Loi::CauHinh(format!("giá {model} thiếu {k}")));
        }
    }
    g["da_xac_minh"] = json!(true);
    g["trang_thai_gia"] = json!("CHU_DU_AN_DA_DOI_CHIEU_TRANG_GIA_CHINH_THUC");
    g["nguoi_xac_minh"] = json!(nguoi.trim());
    g["ngay_kiem_tra"] = json!(bay_gio_utc()[..10].to_string());
    let kq = g.clone();
    ghi_json_nguyen_tu(&p, &v)?;
    Ok(kq)
}
