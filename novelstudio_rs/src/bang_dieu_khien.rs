//! Bảng điều khiển và trang Kết nối API của giao diện.
//!
//! Chỉ đọc trên máy: tiến độ mọi truyện, chi phí đã ghi trong nhật ký, trạng thái cổng, và với từng nhà
//! cung cấp trả phí thì có khóa chưa (không bao giờ trả ra giá trị khóa), cổng mở chưa, đơn giá đã xác
//! minh chưa, lệnh còn phải chạy. Không gửi gì ra ngoài.
//!
//! Ghi khóa: Trí chọn ngày 12/12/2026 cho dán khóa trong giao diện, với điều kiện khóa chỉ ghi vào tệp
//! bí mật ngoài dự án và không bao giờ hiện lại. Cổng và ngân sách vẫn chỉ đổi bằng dòng lệnh.

use crate::cai_dat::muc_gia;
use crate::cau_hinh::CauHinh;
use crate::cong::{cong_ket_noi_ngoai, cong_quyen};
use crate::du_an::{self, DuAn};
use crate::loi::{KetQua, Loi};
use crate::{
    buoc_claude, chi_phi, claude, gemini_anh, google_tts, hinh_anh, kling, long_tieng, meshy,
    quy_trinh,
};
use serde_json::{Value, json};

/// Thông tin cố định của một nhà cung cấp trả phí mà app đang dùng.
struct NhaCungCap {
    ma: &'static str,
    ten: &'static str,
    dung_cho: &'static str,
    buoc: &'static str,
    lay_khoa: &'static str,
    trang_gia: &'static str,
    tuy_chon: bool,
}

const DS: [NhaCungCap; 5] = [
    NhaCungCap {
        ma: claude::NCC,
        ten: "Claude (Anthropic)",
        dung_cho: "Viết Visual Bible và kịch bản, shot list",
        buoc: "Bước 2 và 4",
        lay_khoa: "https://console.anthropic.com/settings/keys",
        trang_gia: "https://platform.claude.com/en/docs/about-claude/pricing",
        tuy_chon: false,
    },
    NhaCungCap {
        ma: gemini_anh::NCC,
        ten: "Gemini ảnh (Google AI Studio)",
        dung_cho: "Vẽ ảnh keyframe 16:9 cho từng shot",
        buoc: "Bước 5",
        lay_khoa: "https://aistudio.google.com/apikey",
        trang_gia: "https://ai.google.dev/gemini-api/docs/pricing",
        tuy_chon: false,
    },
    NhaCungCap {
        ma: google_tts::NCC,
        ten: "Google Cloud Text-to-Speech",
        dung_cho: "Lồng tiếng Việt cho lời dẫn và thoại",
        buoc: "Bước 6",
        lay_khoa: "https://console.cloud.google.com/apis/credentials",
        trang_gia: "https://cloud.google.com/text-to-speech/pricing",
        tuy_chon: false,
    },
    NhaCungCap {
        ma: kling::NCC,
        ten: "Kling (clip động)",
        dung_cho: "Biến ảnh cảnh cao trào thành clip 5 giây",
        buoc: "Bước 5, tùy chọn",
        lay_khoa: "https://kling.ai/dev",
        trang_gia: "https://kling.ai/dev/pricing",
        tuy_chon: true,
    },
    NhaCungCap {
        ma: meshy::NCC,
        ten: "Meshy (mô hình 3D)",
        dung_cho: "Tạo mô hình 3D nhân vật từ ảnh tham chiếu và gắn xương",
        buoc: "Hãng phim 3D, tùy chọn",
        lay_khoa: "https://www.meshy.ai/settings/api",
        trang_gia: "https://docs.meshy.ai/api/pricing",
        tuy_chon: true,
    },
];

fn bien_khoa(cfg: &CauHinh, ncc: &str) -> String {
    match ncc {
        claude::NCC => claude::ten_bien_khoa(cfg),
        gemini_anh::NCC => gemini_anh::ten_bien_khoa(cfg),
        google_tts::NCC => google_tts::ten_bien_khoa(cfg),
        meshy::NCC => meshy::ten_bien_khoa(cfg),
        _ => kling::ten_bien_khoa(cfg),
    }
}

/// Các model (hoặc loại giọng) đang chọn của nhà cung cấp, kèm đơn giá.
fn gia_dang_dung(cfg: &CauHinh, ncc: &str) -> Vec<Value> {
    let models: Vec<String> = match ncc {
        claude::NCC => {
            let (a, b) = buoc_claude::model_cac_buoc(cfg);
            vec![a, b]
        }
        gemini_anh::NCC => vec![hinh_anh::cau_hinh_anh(cfg).0],
        google_tts::NCC => {
            let (a, b) = long_tieng::giong_dang_chon(cfg);
            [a, b]
                .iter()
                .map(|g| google_tts::loai_giong(g).map_or("?", |l| l).to_string())
                .collect()
        }
        meshy::NCC => vec![crate::mo_hinh_3d::model(cfg)],
        _ => vec![hinh_anh::model_clip(cfg)],
    };
    let mut ds: Vec<Value> = vec![];
    for m in models {
        let g = muc_gia(cfg, ncc, &m);
        if !ds.contains(&g) {
            ds.push(g);
        }
    }
    ds
}

/// Trạng thái kết nối của 4 nhà cung cấp trả phí. Không đọc ra giá trị khóa.
pub fn ket_noi(cfg: &CauHinh) -> Vec<Value> {
    DS.iter()
        .map(|n| {
            let bien = bien_khoa(cfg, n.ma);
            let tu_moi_truong = std::env::var(&bien).is_ok_and(|v| !v.is_empty());
            let co_khoa = cfg.doc_bi_mat(&bien).is_some();
            let cong = cong_ket_noi_ngoai(&cfg.cong, n.ma, true);
            let gia = gia_dang_dung(cfg, n.ma);
            let gia_ok = gia.iter().all(|g| g["da_xac_minh"] == true);
            let them = if n.ma == claude::NCC {
                String::new()
            } else {
                format!(" --nha-cung-cap {}", n.ma)
            };
            let lenh_xac_minh: Vec<String> = gia
                .iter()
                .filter(|g| g["da_xac_minh"] != true)
                .filter_map(|g| g["model"].as_str())
                .map(|m| format!("NovelStudio.exe xac-minh-gia {m}{them}"))
                .collect();
            let trang_thai = match (co_khoa, gia_ok, cong.dat) {
                (true, true, true) => "san_sang",
                (false, _, _) => "chua_co_khoa",
                (_, false, _) => "chua_xac_minh_gia",
                _ => "cong_dong",
            };
            json!({
                "ma": n.ma, "ten": n.ten, "dung_cho": n.dung_cho, "buoc": n.buoc, "tuy_chon": n.tuy_chon,
                "bien_khoa": bien, "co_khoa": co_khoa,
                "nguon_khoa": if !co_khoa { Value::Null } else if tu_moi_truong { json!("bien_moi_truong") } else { json!("tep_bi_mat") },
                "cong_mo": cong.dat, "ly_do_cong": cong.ly_do,
                "gia": gia, "gia_da_xac_minh": gia_ok,
                "trang_thai": trang_thai,
                "lay_khoa": n.lay_khoa, "trang_gia": n.trang_gia,
                "lenh_xac_minh": lenh_xac_minh,
                "lenh_mo_cong": format!("NovelStudio.exe cong mo-api --nha-cung-cap {} --ngan-sach-usd 5 --tran-moi-viec-usd 1", n.ma),
            })
        })
        .collect()
}

/// Tóm tắt một truyện cho bảng điều khiển.
pub fn tom_tat_du_an(da: &DuAn) -> Value {
    let buoc = quy_trinh::trang_thai(da);
    let xong = buoc.iter().filter(|b| b.trang_thai == "xong").count();
    let ke_tiep = buoc
        .iter()
        .find(|b| b.trang_thai != "xong")
        .map(|b| b.buoc.ten);
    let (da_chi, dang_giu, gan_nhat, loi_nk) = match da.nhat_ky.doc() {
        Ok(n) => {
            let (c, g) = chi_phi::tong_chi_tu_nhat_ky(&n.su_kien);
            let luc = n
                .su_kien
                .last()
                .and_then(|e| e["luc"].as_str())
                .map(String::from);
            (c + 0.0, g + 0.0, luc, n.hong)
        }
        Err(_) => (0.0, 0.0, None, true),
    };
    let quyen = cong_quyen(
        da.ho_so_quyen().as_ref(),
        &da.project_id,
        "phan_tich_noi_bo",
        None,
    );
    let co_video = da
        .p("12_dung_phim_va_render/tap01/render_manifest.json")
        .is_ok_and(|p| p.is_file());
    json!({
        "ma": da.project_id, "tieu_de": da.tieu_de(), "tac_gia": da.ho_so["tac_gia"], "the_loai": da.ho_so["the_loai"],
        "so_chuong": da.chuong_nguon().len(),
        "buoc": buoc.iter().map(|b| json!({"ma": b.buoc.ma, "ten": b.buoc.ten, "trang_thai": b.trang_thai})).collect::<Vec<_>>(),
        "so_buoc_xong": xong, "buoc_ke_tiep": ke_tiep,
        "da_chi_usd": da_chi, "dang_giu_usd": dang_giu, "ngan_sach_usd": da.ngan_sach_usd(),
        "quyen_ok": quyen.dat, "co_video": co_video, "nhat_ky_hong": loi_nk,
        "hoat_dong_gan_nhat": gan_nhat,
    })
}

/// Dữ liệu cho bảng điều khiển: truyện, chi phí, cổng, kết nối, hoạt động gần đây.
pub fn tong_hop(cfg: &CauHinh) -> Value {
    let mut du_an_ds = vec![];
    let mut loi = vec![];
    let mut hoat_dong: Vec<Value> = vec![];
    for r in du_an::ds_du_an(cfg) {
        match r {
            Ok(da) => {
                if let Ok(n) = da.nhat_ky.doc() {
                    hoat_dong.extend(n.su_kien.iter().rev().take(40).map(|e| {
                        json!({"ma": da.project_id, "tieu_de": da.tieu_de(), "luc": e["luc"], "loai": e["loai"], "du_lieu": e["du_lieu"]})
                    }));
                }
                du_an_ds.push(tom_tat_du_an(&da));
            }
            Err(e) => loi.push(e.to_string()),
        }
    }
    hoat_dong.sort_by(|a, b| b["luc"].as_str().cmp(&a["luc"].as_str()));
    hoat_dong.truncate(40);
    let tong_chi: f64 = du_an_ds
        .iter()
        .filter_map(|d| d["da_chi_usd"].as_f64())
        .sum();
    let tong_giu: f64 = du_an_ds
        .iter()
        .filter_map(|d| d["dang_giu_usd"].as_f64())
        .sum();
    let ket_noi = ket_noi(cfg);
    let tep_bi_mat = cfg.tep_bi_mat();
    json!({
        "du_an": du_an_ds,
        "loi_du_an": loi,
        "chi_so": {
            "so_truyen": du_an_ds.len(),
            "so_tap_da_dung": du_an_ds.iter().filter(|d| d["co_video"] == true).count(),
            "so_buoc_xong": du_an_ds.iter().filter_map(|d| d["so_buoc_xong"].as_u64()).sum::<u64>(),
            "tong_buoc": du_an_ds.len() * quy_trinh::CAC_BUOC.len(),
            "tong_chi_usd": tong_chi + 0.0, "tong_giu_usd": tong_giu + 0.0,
            "ket_noi_san_sang": ket_noi.iter().filter(|k| k["trang_thai"] == "san_sang").count(),
        },
        "cong": {
            "trang_thai": cfg.cong["EXTERNAL_API"],
            "ngan_sach_chung_usd": cfg.cong["MVP_EXTERNAL_API_BUDGET_USD"],
            "tran_moi_viec_usd": cfg.cong["tran_chi_phi_moi_cong_viec_usd"],
            "nha_cung_cap_duoc_phep": cfg.cong["nha_cung_cap_duoc_phep"],
            "loi": cfg.loi_cong,
        },
        "ket_noi": ket_noi,
        "bi_mat": {
            "tep": tep_bi_mat.to_string_lossy(),
            "ton_tai": tep_bi_mat.is_file(),
            "nam_trong_du_an": cfg.tep_bi_mat_nam_trong_du_an(),
        },
        "hoat_dong": hoat_dong,
    })
}

/// Kiểm khóa dán vào: một dòng, chỉ ký tự ASCII in được, không khoảng trắng, độ dài hợp lý.
fn kiem_khoa(khoa: &str) -> KetQua<()> {
    let dai = khoa.chars().count();
    if !(8..=512).contains(&dai) {
        return Err(Loi::CauHinh(
            "khóa phải dài từ 8 đến 512 ký tự (kiểm lại xem đã dán đủ chưa)".into(),
        ));
    }
    if !khoa.chars().all(|c| c.is_ascii_graphic()) || khoa.contains(['"', '\'', '#']) {
        return Err(Loi::CauHinh(
            "khóa chỉ gồm chữ, số và ký hiệu, không có dấu cách, xuống dòng, nháy hay #".into(),
        ));
    }
    Ok(())
}

/// Ghi khóa của nhà cung cấp `ncc` vào tệp bí mật ngoài dự án (thay dòng cũ nếu có, giữ các dòng khác).
/// Không ghi log, không trả lại giá trị. Từ chối nếu tệp bí mật nằm trong thư mục dự án.
/// Trả về (tên biến, biến môi trường cùng tên đang đặt thì khóa trong tệp bị che).
pub fn ghi_khoa(cfg: &CauHinh, ncc: &str, khoa: &str) -> KetQua<(String, bool)> {
    if !DS.iter().any(|n| n.ma == ncc) {
        return Err(Loi::CauHinh(format!("không có nhà cung cấp '{ncc}'")));
    }
    let khoa = khoa.trim();
    kiem_khoa(khoa)?;
    let bien = bien_khoa(cfg, ncc);
    if bien.is_empty() || !bien.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(Loi::CauHinh(format!("tên biến khóa '{bien}' không hợp lệ")));
    }
    let p = cfg.tep_bi_mat();
    let thu_muc = p
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .ok_or_else(|| Loi::CauHinh(format!("đường dẫn tệp khóa lạ: {}", p.display())))?;
    // Kiểm trước khi tạo thư mục: thư mục cha gần nhất đã có nằm trong dự án thì từ chối.
    let goc = crate::duong_dan::dunce_canon(&cfg.goc)?;
    let co_san = thu_muc
        .ancestors()
        .find(|a| a.exists())
        .ok_or_else(|| Loi::CauHinh(format!("đường dẫn tệp khóa lạ: {}", p.display())))?;
    if crate::duong_dan::dunce_canon(co_san)?.starts_with(&goc) {
        return Err(Loi::CauHinh(format!(
            "tệp khóa {} nằm trong thư mục dự án (có thể bị đồng bộ lên OneDrive): đổi bi_mat.tep_ngoai_onedrive ra ngoài",
            p.display()
        )));
    }
    std::fs::create_dir_all(thu_muc)?;
    let cu = match std::fs::read_to_string(&p) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let mut da_thay = false;
    let mut dong: Vec<String> = vec![];
    for d in cu.lines() {
        let cung_bien = !d.trim_start().starts_with('#')
            && d.split_once('=').is_some_and(|(k, _)| k.trim() == bien);
        if cung_bien {
            if !da_thay {
                dong.push(format!("{bien}={khoa}"));
                da_thay = true;
            }
        } else {
            dong.push(d.to_string());
        }
    }
    if !da_thay {
        dong.push(format!("{bien}={khoa}"));
    }
    let mut tam = tempfile::NamedTempFile::new_in(thu_muc)?;
    std::io::Write::write_all(&mut tam, (dong.join("\n") + "\n").as_bytes())?;
    tam.as_file().sync_all()?;
    tam.persist(&p).map_err(|e| Loi::from(e.error))?;
    let bi_che = std::env::var(&bien).is_ok_and(|v| !v.is_empty());
    Ok((bien, bi_che))
}

/// Số dư và trang nạp tiền của cả 5 nhà cung cấp (xem `so_du`). `lam_moi` = hỏi lại Meshy/Kling ngay.
pub fn so_du(cfg: &CauHinh, lam_moi: bool) -> Value {
    let ds: Vec<(&str, String)> = DS.iter().map(|n| (n.ma, bien_khoa(cfg, n.ma))).collect();
    crate::so_du::tat_ca(cfg, &ds, lam_moi)
}
