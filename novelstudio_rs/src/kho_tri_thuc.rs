//! Kho tri thức Obsidian, "bộ não thứ hai" của xưởng.
//!
//! Vault là cả thư mục NovelStudio (anh mở bằng Obsidian, có `.obsidian/` ở gốc). App làm hai việc:
//! 1. XUẤT một chiều: Visual Bible, hồ sơ nhân vật, dòng thời gian, kịch bản, biên bản hội đồng và tư liệu của
//!    từng truyện thành note có [[liên kết]] trong `06_kho_tri_thuc/<thư mục truyện>/`, cùng một trang chủ.
//!    JSON vẫn là nguồn sự thật; note tự sinh mang `tu_dong: true` và mã băm nội dung trong frontmatter.
//!    Anh đã sửa tay note tự sinh thì app KHÔNG ghi đè mà ghi bản mới cạnh nó (`.xung_dot.md`), giống bản V2,
//!    nên note V2 cũ vẫn được nhận ra. Thư mục `Ghi chú biên tập/` và `Ghi chú của anh/` không bao giờ bị đụng.
//! 2. ĐỌC lại: tìm theo từ khóa trong mọi note của vault (cả note anh tự viết) để Giám đốc trong khung
//!    Trò chuyện trả lời dựa trên sổ tay của anh. Chỉ đọc trên máy, không gửi đi đâu; riêng khi anh chọn trả lời
//!    bằng Claude thì vài đoạn khớp nhất được gửi kèm câu hỏi (như ảnh chụp hệ thống).
//!
//! Không đọc truyện gốc (`01_tai_lieu_goc`), lưu trữ cũ, mã nguồn, nhật ký hay thư mục tạm.

use crate::cau_hinh::CauHinh;
use crate::cham_diem::bo_dau;
use crate::du_an::{self, DuAn};
use crate::loi::KetQua;
use crate::quy_trinh::{self, CAC_BUOC};
use crate::tien_ich::{
    bay_gio_utc, doc_json, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu, sha256_chuoi,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const THU_MUC: &str = "06_kho_tri_thuc";
pub const TRANG_CHU: &str = "06_kho_tri_thuc/Trang chủ NovelStudio.md";
pub const GHI_CHU_ANH: &str = "06_kho_tri_thuc/Ghi chú của anh";
const TEP_TRANG_THAI: &str = "06_kho_tri_thuc/.xuat_gan_nhat.json";
const BO_QUA: [&str; 13] = [
    ".obsidian",
    ".git",
    ".claude",
    ".giao-viec",
    ".trash",
    "01_tai_lieu_goc",
    "99_luu_tru_cu",
    "02_ma_nguon",
    "03_kiem_thu",
    "08_nhat_ky_he_thong",
    "09_dau_ra_tam",
    "node_modules",
    "target",
];
const TEP_TOI_DA_BYTE: u64 = 256 * 1024;
const SO_TEP_TOI_DA: usize = 5000;

/// Tên note hợp lệ trên Windows và Obsidian.
pub fn ten_note(s: &str) -> String {
    let t: String = s
        .trim()
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|#^[]".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let t = t.trim_matches(['.', ' ']).to_string();
    let t: String = t.chars().take(80).collect();
    if t.is_empty() { "_".into() } else { t }
}

/// Liên kết Obsidian theo đường dẫn trong vault (không đuôi .md), có tên hiện.
fn lk(rel: &str, hien: &str) -> String {
    let r = rel.trim_end_matches(".md");
    format!("[[{r}|{}]]", hien.replace(['[', ']', '|'], " "))
}

fn sv<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("").trim()
}

// ------------------------------------------------------------------ ghi note có bảo vệ sửa tay

#[derive(Default)]
struct Dem {
    ghi: usize,
    giu: usize,
    xung_dot: Vec<String>,
}

/// Thân note (sau frontmatter) của một tệp đã có.
/// Tách note thành (dòng frontmatter, thân). Không có frontmatter thì trả (rỗng, cả file).
fn tach(cu: &str) -> (Vec<String>, String) {
    let cu = cu.replace("\r\n", "\n");
    let Some(sau) = cu.strip_prefix("---\n") else {
        return (vec![], cu);
    };
    let Some((dau, than)) = sau.split_once("\n---\n") else {
        return (vec![], cu.clone());
    };
    (dau.lines().map(str::to_string).collect(), than.to_string())
}

fn gia_tri<'a>(dau: &'a [String], khoa: &str) -> Option<&'a str> {
    dau.iter().find_map(|l| {
        l.strip_prefix(khoa)
            .and_then(|x| x.strip_prefix(": "))
            .map(|x| x.trim().trim_matches('"'))
    })
}

/// Băm cả frontmatter (trừ giờ xuất và các dòng băm) lẫn thân: sửa tay ở đâu cũng nhận ra.
fn bam_ban(dau: &[String], than: &str) -> String {
    let giu: Vec<&str> = dau
        .iter()
        .map(String::as_str)
        .filter(|l| {
            !l.starts_with("xuat_luc:")
                && !l.starts_with("noi_dung_sha256:")
                && !l.starts_with("ban_sha256:")
        })
        .collect();
    sha256_chuoi(&format!("{}\n---\n{than}", giu.join("\n")))
}

fn ghi_note(
    goc: &Path,
    rel: &str,
    meta: &[(&str, String)],
    than: &str,
    dem: &mut Dem,
) -> KetQua<()> {
    let than = format!("{}\n", than.trim_end());
    let mut dau: Vec<String> = meta
        .iter()
        .map(|(k, v)| format!("{k}: {}", serde_json::to_string(v).unwrap_or_default()))
        .collect();
    dau.push("tu_dong: true".into());
    let ban = bam_ban(&dau, &than);
    dau.push(format!("noi_dung_sha256: \"{}\"", sha256_chuoi(&than)));
    dau.push(format!("ban_sha256: \"{ban}\""));
    let toan_van = format!("---\n{}\n---\n{than}", dau.join("\n"));
    let p = goc.join(rel);
    if p.is_file() {
        let cu = std::fs::read_to_string(&p).unwrap_or_default();
        let (dau_cu, than_cu) = tach(&cu);
        // Note mới có `ban_sha256` (băm cả frontmatter); note cũ (bản V2) chỉ có băm thân.
        let sua_tay = match gia_tri(&dau_cu, "ban_sha256") {
            Some(b) => b != bam_ban(&dau_cu, &than_cu),
            None => gia_tri(&dau_cu, "noi_dung_sha256") != Some(sha256_chuoi(&than_cu).as_str()),
        };
        if sua_tay {
            let xd = format!("{}.xung_dot.md", rel.trim_end_matches(".md"));
            ghi_van_ban_nguyen_tu(&goc.join(&xd), &toan_van)?;
            dem.xung_dot.push(rel.to_string());
            return Ok(());
        }
        if gia_tri(&dau_cu, "ban_sha256") == Some(ban.as_str()) {
            dem.giu += 1;
            return Ok(());
        }
    }
    ghi_van_ban_nguyen_tu(&p, &toan_van)?;
    dem.ghi += 1;
    Ok(())
}

// ------------------------------------------------------------------ xuất một truyện

fn thu_muc_note(da: &DuAn) -> String {
    let ten = da
        .thu_muc
        .file_name()
        .and_then(|x| x.to_str())
        .unwrap_or(&da.project_id)
        .to_string();
    format!("{THU_MUC}/{}", ten_note(&ten))
}

/// Đường dẫn trong vault của một tệp trong thư mục truyện.
fn rel_vault(cfg: &CauHinh, da: &DuAn, rel: &str) -> String {
    let p = da.thu_muc.join(rel);
    p.strip_prefix(&cfg.goc)
        .map(|x| x.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| rel.to_string())
}

/// Các tệp .md trong một thư mục con của truyện (đệ quy, tối đa 200), đường dẫn tương đối theo truyện.
fn md_trong(da: &DuAn, rel: &str) -> Vec<String> {
    let mut kq = vec![];
    let mut hang = vec![da.thu_muc.join(rel)];
    while let Some(d) = hang.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                hang.push(p);
            } else if p.extension().is_some_and(|x| x == "md")
                && kq.len() < 200
                && let Ok(r) = p.strip_prefix(&da.thu_muc)
            {
                kq.push(r.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    kq.sort();
    kq
}

/// Xuất kho tri thức của một truyện. Trả số note đã ghi, giữ nguyên, xung đột.
pub fn xuat_du_an(cfg: &CauHinh, da: &DuAn) -> KetQua<Value> {
    let goc = &cfg.goc;
    let tm = thu_muc_note(da);
    let muc_luc = format!("{tm}/_Mục lục.md");
    let ve = lk(&muc_luc, &format!("Mục lục {}", da.project_id));
    let mut dem = Dem::default();
    let meta = |loai: &str| {
        vec![
            ("loai", loai.to_string()),
            ("du_an", da.project_id.clone()),
            ("xuat_luc", bay_gio_utc()),
        ]
    };
    // Ghi chú tự do của anh trong từng truyện: chỉ tạo khi chưa có, không bao giờ ghi lại.
    let gc = goc.join(format!("{tm}/Ghi chú biên tập/Đọc trước.md"));
    if !gc.parent().is_some_and(Path::exists) {
        ghi_van_ban_nguyen_tu(
            &gc,
            "# Ghi chú biên tập\n\nThư mục này của anh: viết gì cũng được, app không bao giờ sửa hay xóa. Giám đốc trong khung Trò chuyện đọc được các ghi chú ở đây.\n",
        )?;
    }

    let bible = da
        .p(CAC_BUOC[1].moc)
        .ok()
        .filter(|p| p.is_file())
        .and_then(|p| doc_json(&p).ok())
        .unwrap_or(Value::Null);
    let ho_so: Vec<Value> = da
        .p(CAC_BUOC[2].moc)
        .ok()
        .filter(|p| p.is_file())
        .and_then(|p| doc_json(&p).ok())
        .and_then(|v| v["nhan_vat"].as_array().cloned())
        .unwrap_or_default();
    let nguon = sv(&bible, "nguon_tao");
    let canh_bao = if nguon == "gia_lap" {
        "\n> [!warning] Bible này là GIẢ LẬP (chưa có Claude đọc truyện). Chạy thật bước 2 để có mô tả.\n"
    } else {
        ""
    };

    let mut ds_nv = vec![];
    for nv in bible["nhan_vat"].as_array().into_iter().flatten() {
        let ten = sv(nv, "ten");
        if ten.is_empty() {
            continue;
        }
        let rel = format!("{tm}/Nhân vật/{}.md", ten_note(ten));
        let mut than = format!("# {ten}\n{canh_bao}\nThuộc {ve}\n\n");
        for (k, nhan) in [
            ("vai_tro", "Vai trò"),
            ("ngoai_hinh", "Ngoại hình"),
            ("trang_phuc", "Trang phục"),
            ("tinh_cach", "Tính cách"),
            ("xuat_hien_dau", "Xuất hiện đầu"),
        ] {
            let v = sv(nv, k);
            if !v.is_empty() {
                than.push_str(&format!("- **{nhan}:** {v}\n"));
            }
        }
        if let Some(n) = nv["so_lan_xuat_hien"].as_u64() {
            than.push_str(&format!("- **Số lần nhắc:** {n}\n"));
        }
        let hs = ho_so.iter().find(|h| h["id"] == nv["id"]);
        if let Some(a) = hs
            .map(|h| sv(h, "anh_tham_chieu"))
            .filter(|a| !a.is_empty())
        {
            than.push_str(&format!("\n![[{}]]\n", rel_vault(cfg, da, a)));
        }
        ghi_note(goc, &rel, &meta("nhan_vat"), &than, &mut dem)?;
        ds_nv.push((ten.to_string(), rel));
    }
    let mut ds_bc = vec![];
    for (khoa, nhom, loai) in [
        ("boi_canh", "Bối cảnh", "boi_canh"),
        ("dao_cu", "Đạo cụ", "dao_cu"),
    ] {
        for b in bible[khoa].as_array().into_iter().flatten() {
            let ten = sv(b, "ten");
            if ten.is_empty() {
                continue;
            }
            let rel = format!("{tm}/{nhom}/{}.md", ten_note(ten));
            let than = format!("# {ten}\n{canh_bao}\nThuộc {ve}\n\n{}\n", sv(b, "mo_ta"));
            ghi_note(goc, &rel, &meta(loai), &than, &mut dem)?;
            ds_bc.push((nhom, ten.to_string(), rel));
        }
    }
    let tom_tat: Vec<&Value> = bible["tom_tat_chuong"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let rel_dtg = format!("{tm}/Dòng thời gian.md");
    if !tom_tat.is_empty() {
        let mut than = format!("# Dòng thời gian\n{canh_bao}\nThuộc {ve}\n\n");
        for t in tom_tat {
            than.push_str(&format!(
                "## {}\n\n{}\n\n",
                sv(t, "chuong").trim_end_matches(".txt"),
                sv(t, "tom_tat")
            ));
        }
        ghi_note(goc, &rel_dtg, &meta("dong_thoi_gian"), &than, &mut dem)?;
    }

    // Mục lục (MOC) của truyện.
    let mut than = format!(
        "# {} {}\n\nVề {}\n\n## Tiến độ 9 bước\n\n",
        da.project_id,
        da.tieu_de(),
        lk(TRANG_CHU, "Trang chủ NovelStudio")
    );
    for b in quy_trinh::trang_thai(da) {
        let o = match b.trang_thai {
            "xong" => "x",
            _ => " ",
        };
        than.push_str(&format!(
            "- [{o}] {}. {} ({})\n",
            b.buoc.so, b.buoc.ten, b.trang_thai
        ));
    }
    let nhom = |tieu: &str, ds: Vec<String>| {
        if ds.is_empty() {
            String::new()
        } else {
            format!("\n## {tieu}\n\n{}\n", ds.join("\n"))
        }
    };
    than.push_str(&nhom(
        "Nhân vật",
        ds_nv
            .iter()
            .map(|(t, r)| format!("- {}", lk(r, t)))
            .collect(),
    ));
    for n in ["Bối cảnh", "Đạo cụ"] {
        than.push_str(&nhom(
            n,
            ds_bc
                .iter()
                .filter(|x| x.0 == n)
                .map(|(_, t, r)| format!("- {}", lk(r, t)))
                .collect(),
        ));
    }
    if goc.join(&rel_dtg).is_file() {
        than.push_str(&format!(
            "\n## Dòng thời gian\n\n- {}\n",
            lk(&rel_dtg, "Tóm tắt từng chương")
        ));
    }
    let tai_lieu = |thu: &str| -> Vec<String> {
        md_trong(da, thu)
            .into_iter()
            .filter(|r| !r.ends_with("README.md"))
            .map(|r| {
                let ten = r
                    .rsplit('/')
                    .next()
                    .unwrap_or(&r)
                    .trim_end_matches(".md")
                    .to_string();
                format!("- {}", lk(&rel_vault(cfg, da, &r), &ten))
            })
            .collect()
    };
    than.push_str(&nhom("Kịch bản", tai_lieu("07_kich_ban")));
    than.push_str(&nhom(
        "Thẩm định và hội đồng",
        tai_lieu("02_danh_gia_truyen"),
    ));
    than.push_str(&nhom("Sổ tay thế giới", tai_lieu("03_so_tay_the_gioi")));
    let tl: Vec<String> = crate::tu_lieu::da_luu(cfg)
        .into_iter()
        .filter(|m| {
            m["du_an"]
                .as_array()
                .is_some_and(|a| a.iter().any(|x| x == da.project_id.as_str()))
        })
        .filter_map(|m| {
            m["note"]
                .as_str()
                .map(|n| format!("- {} ({})", lk(n, sv(&m, "tieu_de")), sv(&m, "giay_phep")))
        })
        .collect();
    than.push_str(&nhom("Tư liệu tham khảo (Phòng Tư liệu)", tl));
    than.push_str(&format!(
        "\n## Ghi chú của anh\n\n- {}\n",
        lk(
            &format!("{tm}/Ghi chú biên tập/Đọc trước"),
            "Ghi chú biên tập"
        )
    ));
    ghi_note(goc, &muc_luc, &meta("muc_luc"), &than, &mut dem)?;
    Ok(
        json!({"du_an": da.project_id, "thu_muc": tm, "muc_luc": muc_luc, "ghi": dem.ghi, "giu_nguyen": dem.giu,
        "xung_dot": dem.xung_dot}),
    )
}

/// Xuất mọi truyện và trang chủ vault. Lỗi một truyện không chặn truyện khác.
pub fn xuat_tat_ca(cfg: &CauHinh) -> KetQua<Value> {
    let mut ket_qua = vec![];
    let mut loi = vec![];
    let mut moc = vec![];
    for r in du_an::ds_du_an(cfg) {
        match r.and_then(|da| {
            let x = xuat_du_an(cfg, &da)?;
            moc.push(format!(
                "- {}",
                lk(
                    x["muc_luc"].as_str().unwrap_or(""),
                    &format!("{} {}", da.project_id, da.tieu_de())
                )
            ));
            Ok(x)
        }) {
            Ok(x) => ket_qua.push(x),
            Err(e) => loi.push(e.to_string()),
        }
    }
    let mut dem = Dem::default();
    let tl = crate::tu_lieu::thong_ke(cfg);
    let mut than = String::from(
        "# Trang chủ NovelStudio\n\nBộ não thứ hai của xưởng. Note trong `06_kho_tri_thuc` do app tự sinh từ dữ liệu (sửa tay sẽ không bị ghi đè, app ghi bản mới cạnh nó). Viết ghi chú riêng ở **Ghi chú của anh** hoặc **Ghi chú biên tập** của từng truyện: Giám đốc trong khung Trò chuyện đọc được.\n\n## Truyện\n\n",
    );
    than.push_str(&if moc.is_empty() {
        "Chưa có truyện.".to_string()
    } else {
        moc.join("\n")
    });
    than.push_str(&format!(
        "\n\n## Phòng Tư liệu\n\n- {} ảnh và {} bài tham khảo đã lưu, note ở thư mục `{}` (tìm thêm trong app, trang Phòng Tư liệu).\n",
        tl.0,
        tl.1,
        crate::tu_lieu::THU_MUC_NOTE
    ));
    than.push_str(&format!(
        "\n## Ghi chú của anh\n\n- {}\n",
        lk(&format!("{GHI_CHU_ANH}/Đọc trước"), "Ghi chú của anh")
    ));
    let ds_goc: Vec<String> = [
        "BAT_DAU_O_DAY.md",
        "NHAT_KY_QUYET_DINH.md",
        "TRANG_THAI_DU_AN.md",
    ]
    .into_iter()
    .filter(|t| cfg.goc.join(t).is_file())
    .map(|t| format!("- {}", lk(t, t.trim_end_matches(".md"))))
    .collect();
    if !ds_goc.is_empty() {
        than.push_str(&format!(
            "\n## Tài liệu điều hành\n\n{}\n",
            ds_goc.join("\n")
        ));
    }
    ghi_note(
        &cfg.goc,
        TRANG_CHU,
        &[("loai", "trang_chu".into())],
        &than,
        &mut dem,
    )?;
    let gc = cfg.goc.join(format!("{GHI_CHU_ANH}/Đọc trước.md"));
    if !gc.parent().is_some_and(Path::exists) {
        ghi_van_ban_nguyen_tu(
            &gc,
            "# Ghi chú của anh\n\nViết ý tưởng, quyết định, phong cách kênh, điều cần nhớ ở thư mục này. App không bao giờ sửa hay xóa; Giám đốc trong khung Trò chuyện tìm và đọc được.\n",
        )?;
    }
    let tong = json!({"luc": bay_gio_utc(), "so_truyen": ket_qua.len(),
        "ghi": ket_qua.iter().map(|x| x["ghi"].as_u64().unwrap_or(0)).sum::<u64>() + dem.ghi as u64,
        "xung_dot": ket_qua.iter().flat_map(|x| x["xung_dot"].as_array().cloned().unwrap_or_default()).collect::<Vec<_>>(),
        "loi": loi});
    ghi_json_nguyen_tu(&cfg.goc.join(TEP_TRANG_THAI), &tong)?;
    Ok(json!({"tong": tong, "truyen": ket_qua, "trang_chu": TRANG_CHU}))
}

/// Lần xuất gần nhất (cho văn phòng agent và trang Tư liệu).
pub fn lan_xuat_gan_nhat(cfg: &CauHinh) -> Option<Value> {
    doc_json(&cfg.goc.join(TEP_TRANG_THAI)).ok()
}

// ------------------------------------------------------------------ đọc lại (tìm)

const TU_DUNG: [&str; 40] = [
    "la", "cua", "va", "co", "khong", "gi", "nao", "the", "nhu", "anh", "em", "toi", "cho",
    "trong", "ve", "duoc", "mot", "nhung", "cac", "nay", "do", "thi", "ma", "de", "voi", "o",
    "tim", "hoi", "xem", "bao", "nhieu", "ai", "dau", "sao", "minh", "ban", "giup", "di", "roi",
    "a",
];

fn tu_khoa(cau: &str) -> Vec<String> {
    let t = bo_dau(&cau.to_lowercase());
    let mut ds: Vec<String> = t
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2 && !TU_DUNG.contains(w))
        .map(String::from)
        .collect();
    ds.sort();
    ds.dedup();
    ds.truncate(12);
    ds
}

fn quet(goc: &Path) -> Vec<PathBuf> {
    let mut kq = vec![];
    let mut hang = vec![goc.to_path_buf()];
    while let Some(d) = hang.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let ten = e.file_name().to_string_lossy().to_string();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                if !BO_QUA.contains(&ten.as_str()) {
                    hang.push(p);
                }
            } else if ten.ends_with(".md") && e.metadata().is_ok_and(|m| m.len() <= TEP_TOI_DA_BYTE)
            {
                kq.push(p);
                if kq.len() >= SO_TEP_TOI_DA {
                    return kq;
                }
            }
        }
    }
    kq
}

/// Tìm trong vault: trả tối đa `toi_da` note khớp nhất {tep, tieu_de, doan, cua_anh}. Note anh tự viết
/// (không có `tu_dong: true`) được ưu tiên.
pub fn tim(cfg: &CauHinh, cau: &str, toi_da: usize) -> Vec<Value> {
    let tk = tu_khoa(cau);
    if tk.is_empty() {
        return vec![];
    }
    let mut ds: Vec<(f64, Value)> = vec![];
    for p in quet(&cfg.goc) {
        let Ok(nd) = std::fs::read_to_string(&p) else {
            continue;
        };
        let thuong = bo_dau(&nd.to_lowercase());
        let rel = p
            .strip_prefix(&cfg.goc)
            .map(|x| x.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let ten = p
            .file_stem()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or_default();
        let ten_thuong = bo_dau(&ten.to_lowercase());
        let mut diem = 0.0;
        let mut trung = 0;
        for t in &tk {
            let n = thuong.matches(t.as_str()).count().min(5);
            if n > 0 {
                trung += 1;
                diem += n as f64;
            }
            if ten_thuong.contains(t.as_str()) {
                diem += 3.0;
            }
        }
        if trung == 0 {
            continue;
        }
        diem *= trung as f64 / tk.len() as f64;
        // Chỉ note trong hai thư mục ghi chú tay mới tính là "của anh" (README, script, tư liệu thì không).
        let cua_anh = (rel.starts_with(&format!("{GHI_CHU_ANH}/"))
            || rel.contains("/Ghi chú biên tập/"))
            && !nd.contains("\ntu_dong: true");
        if cua_anh {
            diem *= 1.5;
        }
        let doan = nd
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with("---"))
            .find(|l| {
                let lt = bo_dau(&l.to_lowercase());
                tk.iter().any(|t| lt.contains(t.as_str())) && !l.contains(": \"")
            })
            .unwrap_or("")
            .trim();
        let doan: String = doan.chars().take(300).collect();
        ds.push((
            diem,
            json!({"tep": rel, "tieu_de": ten, "doan": doan, "cua_anh": cua_anh}),
        ));
    }
    ds.sort_by(|a, b| b.0.total_cmp(&a.0));
    ds.into_iter().take(toi_da).map(|x| x.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_note_an_toan() {
        assert_eq!(ten_note("Tô Bình"), "Tô Bình");
        assert_eq!(ten_note("a/b:c?"), "a_b_c_");
        assert_eq!(ten_note("  ..  "), "_");
    }

    #[test]
    fn tu_khoa_bo_tu_dung_va_dau() {
        assert_eq!(
            tu_khoa("Anh có ghi chú gì về Tô Bình không?"),
            vec!["binh", "chu", "ghi", "to"]
        );
    }

    #[test]
    fn nhan_ra_sua_tay_ca_than_lan_frontmatter() {
        let goc = std::env::temp_dir().join(format!("kho_sua_tay_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&goc);
        std::fs::create_dir_all(&goc).unwrap();
        let meta = [("loai", "x".to_string()), ("xuat_luc", "t1".to_string())];
        let mut dem = Dem::default();
        ghi_note(&goc, "a.md", &meta, "# A", &mut dem).unwrap();
        // Chạy lại, chỉ khác giờ xuất: giữ nguyên.
        let meta2 = [("loai", "x".to_string()), ("xuat_luc", "t2".to_string())];
        ghi_note(&goc, "a.md", &meta2, "# A", &mut dem).unwrap();
        assert_eq!((dem.ghi, dem.giu), (1, 1));
        // Sửa tay frontmatter: không ghi đè, sinh file xung đột.
        let p = goc.join("a.md");
        let cu = std::fs::read_to_string(&p).unwrap();
        std::fs::write(
            &p,
            cu.replace("loai: \"x\"", "loai: \"y\"\ntags: [cua-anh]"),
        )
        .unwrap();
        ghi_note(&goc, "a.md", &meta, "# A moi", &mut dem).unwrap();
        assert_eq!(dem.xung_dot, vec!["a.md".to_string()]);
        assert!(std::fs::read_to_string(&p).unwrap().contains("cua-anh"));
        // Note V2 cũ (chỉ băm thân, không sửa tay) vẫn được cập nhật.
        let than = "# B\n";
        let v2 = format!(
            "---\nloai: \"x\"\nnoi_dung_sha256: \"{}\"\n---\n{than}",
            sha256_chuoi(than)
        );
        std::fs::write(goc.join("b.md"), v2).unwrap();
        ghi_note(&goc, "b.md", &meta, "# B moi", &mut dem).unwrap();
        assert!(
            std::fs::read_to_string(goc.join("b.md"))
                .unwrap()
                .contains("# B moi")
        );
        let _ = std::fs::remove_dir_all(&goc);
    }
}
