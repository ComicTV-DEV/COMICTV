//! Dự án tiểu thuyết: khuôn 16 mục tiếng Việt, hồ sơ dự án, quyền sử dụng, manifest nguồn.

use crate::cau_hinh::CauHinh;
use crate::duong_dan::{bam_tep, doc_tep, giai_quyet, tuong_doi_hoa};
use crate::loi::{KetQua, Loi};
use crate::nhat_ky::NhatKy;
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu, tao_slug};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const PHIEN_BAN_HOP_DONG: &str = "2.0";
pub const TEP_DU_AN: &str = "00_quan_ly/du_an.json";
pub const TEP_QUYEN: &str = "00_quan_ly/quyen_su_dung.json";
pub const TEP_MANIFEST_NGUON: &str = "00_quan_ly/manifest_nguon.json";
pub const TEP_NHAT_KY: &str = "15_nhat_ky_phien_ban/nhat_ky.jsonl";

pub const CAY_THU_MUC: [(&str, &str); 31] = [
    (
        "00_quan_ly",
        "Hồ sơ dự án, quyền sử dụng, ngân sách, manifest nguồn.",
    ),
    (
        "01_tai_lieu_goc",
        "Nguồn BẤT BIẾN (chỉ đọc): PDF gốc + chương đã tách. Không sửa, không ghi đè.",
    ),
    ("01_tai_lieu_goc/nguon_pdf", "File truyện gốc."),
    (
        "01_tai_lieu_goc/chuong",
        "Chương đã tách (chuong_00001.txt ...).",
    ),
    (
        "02_danh_gia_truyen",
        "Hội đồng thẩm định: phân tích chương, biên bản 12 chuyên gia, bản biên tập, chấm 11 tiêu chí có dẫn chứng.",
    ),
    (
        "03_so_tay_the_gioi",
        "Visual Bible (JSON chuẩn), canon ledger, timeline, mâu thuẫn chờ duyệt.",
    ),
    (
        "04_ho_so_nhan_vat",
        "Hồ sơ hình ảnh nhân vật theo ID (không dùng tên làm khóa).",
    ),
    ("04_ho_so_nhan_vat/ho_so", "Mô tả nhân vật dạng văn bản."),
    ("04_ho_so_nhan_vat/tham_chieu_goc", "Ảnh tham chiếu gốc."),
    (
        "04_ho_so_nhan_vat/model_sheet",
        "Bảng thiết kế nhiều góc (trước, 3/4, nghiêng, sau).",
    ),
    ("04_ho_so_nhan_vat/bieu_cam", "Bảng biểu cảm."),
    ("04_ho_so_nhan_vat/tu_the", "Tư thế."),
    ("04_ho_so_nhan_vat/trang_phuc", "Trang phục theo giai đoạn."),
    (
        "04_ho_so_nhan_vat/da_duyet",
        "Bản đã duyệt - CHỈ thư mục này được dùng tự động khi render.",
    ),
    (
        "04_ho_so_nhan_vat/bi_loai",
        "Bản bị loại (giữ để so sánh, không xóa).",
    ),
    (
        "05_ho_so_boi_canh",
        "Bối cảnh: sơ đồ không gian, palette, giờ/thời tiết, điểm continuity.",
    ),
    (
        "06_ho_so_vat_the",
        "Đạo cụ, vật phẩm, sủng thú: góc chuẩn, kích thước, trạng thái.",
    ),
    (
        "07_kich_ban",
        "Kịch bản văn học + kịch bản hình ảnh (screenplay 3 hồi).",
    ),
    (
        "08_storyboard_va_shot_list",
        "Shot list JSON có continuity metadata, tier A/B/C.",
    ),
    ("09_tai_san_hinh_anh", "Keyframe/ảnh."),
    (
        "09_tai_san_hinh_anh/raw",
        "Ảnh thô (đặt đúng tên file theo Generation Kit).",
    ),
    ("09_tai_san_hinh_anh/da_duyet", "Ảnh đã qua QC."),
    (
        "10_am_thanh_va_long_tieng",
        "Giọng đọc, thoại, nhạc, SFX, phụ đề, audio manifest.",
    ),
    ("11_video_theo_canh", "Clip theo shot."),
    (
        "11_video_theo_canh/raw",
        "Clip thô (tên file theo Generation Kit).",
    ),
    (
        "11_video_theo_canh/clips",
        "Clip đã chuẩn hóa, sẵn sàng dựng.",
    ),
    (
        "12_dung_phim_va_render",
        "Timeline, bản dựng 16:9 / 9:16, render manifest.",
    ),
    (
        "13_kiem_dinh_video",
        "Phiếu lỗi QC, frame bằng chứng, báo cáo đạt/trượt.",
    ),
    (
        "14_ban_xuat_ban",
        "Gói phát hành (chỉ tạo khi cổng phát hành đạt; không tự đăng).",
    ),
    (
        "15_nhat_ky_phien_ban",
        "Nhật ký sự kiện append-only, snapshot, yêu cầu/phản hồi nhà cung cấp.",
    ),
    (
        "16_bo_sinh_tao",
        "Generation Kit (HTML + CSV) để thao tác tay theo đúng điều khoản.",
    ),
];

pub fn la_ma_du_an(s: &str) -> bool {
    s.len() == 5 && s.starts_with("NV") && s[2..].bytes().all(|b| b.is_ascii_digit())
}

fn loi_ho_so_du_an(h: &Value) -> Option<String> {
    let m = h.as_object()?;
    let truong = [
        "phien_ban_hop_dong",
        "project_id",
        "tieu_de",
        "tac_gia",
        "ngon_ngu",
        "the_loai",
        "preset",
        "ngan_sach_usd",
        "tao_luc",
        "ghi_chu",
    ];
    if let Some(k) = truong.iter().find(|k| !m.contains_key(**k)) {
        return Some(format!("thiếu '{k}'"));
    }
    if let Some(k) = m.keys().find(|k| !truong.contains(&k.as_str())) {
        return Some(format!("trường lạ '{k}'"));
    }
    let ok = h["phien_ban_hop_dong"] == PHIEN_BAN_HOP_DONG
        && h["project_id"].as_str().is_some_and(la_ma_du_an)
        && h["tieu_de"].as_str().is_some_and(|s| !s.is_empty())
        && h["ngan_sach_usd"].is_number();
    (!ok).then(|| "sai kiểu dữ liệu".into())
}

#[derive(Debug, Clone)]
pub struct DuAn {
    pub thu_muc: PathBuf,
    pub ho_so: Value,
    pub project_id: String,
    pub nhat_ky: NhatKy,
}

impl DuAn {
    pub fn mo(thu_muc: &Path) -> KetQua<Self> {
        let p = thu_muc.join(TEP_DU_AN);
        if !p.is_file() {
            return Err(Loi::DuAn(format!(
                "không phải thư mục dự án (thiếu {TEP_DU_AN}): {}",
                thu_muc.display()
            )));
        }
        let ho_so = doc_json(&p)?;
        if let Some(l) = loi_ho_so_du_an(&ho_so)
            .or_else(|| (!ho_so.is_object()).then(|| "không phải object".into()))
        {
            return Err(Loi::DuAn(format!("du_an.json sai hợp đồng: {l}")));
        }
        let project_id = ho_so["project_id"].as_str().unwrap_or_default().to_string();
        let ten = thu_muc
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if !ten.starts_with(&format!("{project_id}_")) {
            return Err(Loi::DuAn(format!(
                "tên thư mục {ten} không khớp project_id {project_id}"
            )));
        }
        let nhat_ky = NhatKy::new(thu_muc.join(TEP_NHAT_KY), &project_id);
        Ok(Self {
            thu_muc: thu_muc.to_path_buf(),
            ho_so,
            project_id,
            nhat_ky,
        })
    }

    pub fn p(&self, rel: &str) -> KetQua<PathBuf> {
        giai_quyet(&self.thu_muc, rel, false)
    }

    pub fn rel(&self, tuyet_doi: &Path) -> KetQua<String> {
        tuong_doi_hoa(&self.thu_muc, tuyet_doi)
    }

    pub fn tieu_de(&self) -> &str {
        self.ho_so["tieu_de"].as_str().unwrap_or("")
    }

    pub fn ho_so_quyen(&self) -> Option<Value> {
        doc_json(&self.p(TEP_QUYEN).ok()?).ok()
    }

    pub fn ngan_sach_usd(&self) -> f64 {
        self.ho_so["ngan_sach_usd"].as_f64().unwrap_or(0.0)
    }

    pub fn chuong_nguon(&self) -> Vec<String> {
        let Ok(rd) = fs::read_dir(self.thu_muc.join("01_tai_lieu_goc/chuong")) else {
            return vec![];
        };
        let mut v: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|f| {
                let l = f.to_lowercase();
                (l.ends_with(".txt") || l.ends_with(".md"))
                    && !f.to_uppercase().starts_with("README")
                    && !f.starts_with('.')
            })
            .collect();
        v.sort();
        v
    }

    pub fn doc_chuong(&self, ten: &str) -> KetQua<(String, String)> {
        let (b, sha, _) = doc_tep(&self.thu_muc, &format!("01_tai_lieu_goc/chuong/{ten}"))?;
        let s = String::from_utf8(b).map_err(|_| Loi::DuAn(format!("{ten} không phải UTF-8")))?;
        Ok((s.trim_start_matches('\u{feff}').to_string(), sha))
    }
}

pub fn tim_du_an(cfg: &CauHinh, ma: &str) -> KetQua<DuAn> {
    let goc = cfg.thu_muc_du_an();
    let khop: Vec<PathBuf> = fs::read_dir(&goc)
        .map_err(|_| Loi::DuAn(format!("chưa có thư mục dự án: {}", goc.display())))?
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(&format!("{ma}_"))
                && e.path().is_dir()
        })
        .map(|e| e.path())
        .collect();
    if khop.len() != 1 {
        return Err(Loi::DuAn(format!(
            "tìm thấy {} thư mục cho mã {ma} (cần đúng 1)",
            khop.len()
        )));
    }
    DuAn::mo(&khop[0])
}

pub fn ds_du_an(cfg: &CauHinh) -> Vec<KetQua<DuAn>> {
    let Ok(rd) = fs::read_dir(cfg.thu_muc_du_an()) else {
        return vec![];
    };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(TEP_DU_AN).is_file())
        .collect();
    v.sort();
    v.iter().map(|p| DuAn::mo(p)).collect()
}

pub fn ho_so_quyen_mac_dinh(project_id: &str) -> Value {
    json!({"phien_ban_hop_dong": PHIEN_BAN_HOP_DONG, "project_id": project_id, "phien_ban": 1,
        "trang_thai": "CHUA_RO", "pham_vi": [], "bang_chung": [], "nguoi_xac_nhan": null,
        "xac_nhan_luc": null, "het_han": null,
        "ghi_chu": "Mặc định CHƯA RÕ -> mọi hành động (kể cả gửi chương lên AI) bị chặn. Chỉ chủ dự án điền."})
}

/// Mã kế tiếp chưa dùng (NV002, NV003...).
pub fn ma_ke_tiep(cfg: &CauHinh) -> String {
    let dung: Vec<u32> = fs::read_dir(cfg.thu_muc_du_an())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    e.file_name()
                        .to_string_lossy()
                        .get(2..5)
                        .and_then(|s| s.parse().ok())
                })
                .collect()
        })
        .unwrap_or_default();
    format!(
        "NV{:03}",
        (1..1000).find(|n| !dung.contains(n)).unwrap_or(999)
    )
}

pub fn tao_du_an(
    cfg: &CauHinh,
    ma: &str,
    tieu_de: &str,
    tac_gia: &str,
    the_loai: &str,
) -> KetQua<DuAn> {
    if !la_ma_du_an(ma) {
        return Err(Loi::DuAn(
            "mã dự án phải dạng NV + 3 chữ số (vd NV002)".into(),
        ));
    }
    if tieu_de.trim().is_empty() {
        return Err(Loi::DuAn("thiếu tiêu đề truyện".into()));
    }
    let goc = cfg.thu_muc_du_an();
    fs::create_dir_all(&goc)?;
    if fs::read_dir(&goc)?.flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with(&format!("{ma}_"))
    }) {
        return Err(Loi::DuAn(format!("mã {ma} đã tồn tại")));
    }
    // Giữ mã nguyên tử: hai lần tạo cùng lúc (bấm đúp) chỉ một lần lấy được mã.
    // Tệp giữ chỗ ở lại vĩnh viễn để mã không bị cấp lại, kể cả khi lần tạo hỏng giữa chừng.
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(goc.join(format!("{ma}.giu_ma")))
    {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(Loi::DuAn(format!(
                "mã {ma} đã được dùng hoặc đang được tạo"
            )));
        }
        Err(e) => return Err(e.into()),
    }
    let slug: String = tao_slug(tieu_de).chars().take(60).collect();
    let thu_muc = goc.join(format!(
        "{ma}_{}",
        if slug.is_empty() {
            "truyen".into()
        } else {
            slug
        }
    ));
    fs::create_dir(&thu_muc)?;
    for (rel, mo_ta) in CAY_THU_MUC {
        ghi_van_ban_nguyen_tu(
            &thu_muc.join(rel).join("README.md"),
            &format!("# {rel}\n\n{mo_ta}\n"),
        )?;
    }
    let preset = cfg.chung["preset_dang_dung"]
        .as_str()
        .unwrap_or("tiet_kiem");
    ghi_json_nguyen_tu(
        &thu_muc.join(TEP_DU_AN),
        &json!({"phien_ban_hop_dong": PHIEN_BAN_HOP_DONG, "project_id": ma,
        "tieu_de": tieu_de.trim(), "tac_gia": tac_gia, "ngon_ngu": "vi", "the_loai": the_loai, "preset": preset,
        "ngan_sach_usd": 0, "tao_luc": bay_gio_utc(), "ghi_chu": "ngan_sach_usd = 0: chưa duyệt chi phí cho dự án này."}),
    )?;
    ghi_json_nguyen_tu(&thu_muc.join(TEP_QUYEN), &ho_so_quyen_mac_dinh(ma))?;
    let da = DuAn::mo(&thu_muc)?;
    da.nhat_ky.ghi(
        "tao_du_an",
        json!({"tieu_de": tieu_de, "preset": preset}),
        None,
        Some(format!("tao_du_an:{ma}")),
    )?;
    Ok(da)
}

/// Băm toàn bộ 01_tai_lieu_goc vào 00_quan_ly/manifest_nguon.json.
pub fn lap_manifest_nguon(da: &DuAn) -> KetQua<Value> {
    let mut files = vec![];
    for rel in liet_ke_nguon(da)? {
        let h = bam_tep(&da.thu_muc, &rel, false)?;
        files.push(json!({"duong_dan": rel, "sha256": h.sha256, "size": h.size}));
    }
    let tong: u64 = files.iter().map(|f| f["size"].as_u64().unwrap_or(0)).sum();
    let man = json!({"project_id": da.project_id, "tao_luc": bay_gio_utc(), "so_file": files.len(), "tong_byte": tong, "files": files});
    ghi_json_nguyen_tu(&da.p(TEP_MANIFEST_NGUON)?, &man)?;
    Ok(man)
}

fn liet_ke_nguon(da: &DuAn) -> KetQua<Vec<String>> {
    let mut kq = vec![];
    let mut ngan = vec![da.thu_muc.join("01_tai_lieu_goc")];
    while let Some(d) = ngan.pop() {
        for e in fs::read_dir(&d)?.flatten() {
            let p = e.path();
            if p.is_dir() {
                ngan.push(p);
            } else if e.file_name() != "README.md" {
                kq.push(da.rel(&p)?);
            }
        }
    }
    kq.sort();
    Ok(kq)
}

/// (khớp, lệch, thiếu, thừa)
pub type DoiChieuNguon = (bool, Vec<String>, Vec<String>, Vec<String>);

/// So nguồn hiện tại với manifest.
pub fn kiem_manifest_nguon(da: &DuAn) -> KetQua<DoiChieuNguon> {
    let man = doc_json(&da.p(TEP_MANIFEST_NGUON)?)
        .map_err(|_| Loi::DuAn("chưa lập manifest nguồn".into()))?;
    let (mut lech, mut thieu) = (vec![], vec![]);
    let mut cu = vec![];
    for f in man["files"].as_array().into_iter().flatten() {
        let rel = f["duong_dan"].as_str().unwrap_or_default().to_string();
        match bam_tep(&da.thu_muc, &rel, false) {
            Ok(h) if f["sha256"] == h.sha256.as_str() && f["size"] == h.size => {}
            Ok(_) => lech.push(rel.clone()),
            Err(_) => thieu.push(rel.clone()),
        }
        cu.push(rel);
    }
    let thua: Vec<String> = liet_ke_nguon(da)?
        .into_iter()
        .filter(|r| !cu.contains(r))
        .collect();
    Ok((
        lech.is_empty() && thieu.is_empty() && thua.is_empty(),
        lech,
        thieu,
        thua,
    ))
}

/// Đặt ngân sách API (USD) cho MỘT dự án. Chỉ chủ dự án, qua dòng lệnh có hỏi xác nhận; ghi nhật ký.
/// Chi thật vẫn bị chặn bởi số nhỏ hơn giữa ngân sách này và ngân sách chung của cổng.
pub fn dat_ngan_sach(da: &DuAn, usd: f64, nguoi: &str) -> KetQua<()> {
    if !crate::cong::nguoi_hop_le(nguoi) {
        return Err(Loi::DuAn(
            "tên người thực hiện không hợp lệ (phải là người thật)".into(),
        ));
    }
    if !usd.is_finite() || usd < 0.0 {
        return Err(Loi::DuAn("ngân sách phải là số >= 0".into()));
    }
    let p = da.thu_muc.join(TEP_DU_AN);
    let mut h = doc_json(&p)?;
    let cu = h["ngan_sach_usd"].clone();
    h["ngan_sach_usd"] = json!(usd);
    h["ghi_chu"] = json!(format!(
        "ngan_sach_usd do {} đặt lúc {}",
        nguoi.trim(),
        bay_gio_utc()
    ));
    ghi_json_nguyen_tu(&p, &h)?;
    da.nhat_ky.ghi(
        "doi_ngan_sach_du_an",
        json!({"tu": cu, "den": usd, "nguoi": nguoi.trim()}),
        None,
        None,
    )?;
    Ok(())
}
