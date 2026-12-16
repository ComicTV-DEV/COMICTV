//! Kiểm vùng cấm cho đội tự vận hành: quyết định một thay đổi (diff git) được tự gộp hay phải chờ Trí.
//!
//! Luật nằm ở `doi_tu_van_hanh/HIEN-CHUONG.md`. Module này chỉ đọc diff, không chạy lệnh nào khác.
//! Agent không được sửa tệp này (nó tự nằm trong vùng cấm).

/// Số dòng thay đổi (thêm + bớt) tối đa của một PR được tự gộp.
pub const TRAN_DONG: usize = 400;

/// Tệp hoặc thư mục cấm (so khớp theo đường dẫn tương đối từ gốc repo, chữ thường).
/// Mẫu kết thúc bằng `/` là thư mục; mẫu khác khớp khi đường dẫn kết thúc bằng nó.
const DUONG_DAN_CAM: &[&str] = &[
    "src/cong.rs",
    "src/cau_hinh.rs",
    "src/chi_phi.rs",
    "src/nhat_ky.rs",
    "src/vung_cam.rs",
    "src/main.rs",
    "src/lib.rs",
    "build.rs",
    ".cargo/",
    "rust-toolchain",
    "rust-toolchain.toml",
    "tests/cong.rs",
    "tests/ghi_khoa.rs",
    "doi_tu_van_hanh/",
    "cargo.toml",
    "cargo.lock",
    "license",
    ".github/",
    "01_tai_lieu_goc/",
    "99_luu_tru_cu/",
    "trang_thai_cong.json",
];

/// Từ khóa trong dòng thêm hoặc bớt: đụng cổng, ngân sách, giá, khóa, quyền, nhãn giả lập.
const TU_KHOA_CAM: &[&str] = &[
    "cong::",
    "trang_thai_cong",
    "doi_trang_thai_cong",
    "ngan_sach",
    "tran_moi_viec",
    "xac_minh_gia",
    "ho_so_quyen",
    "luu_quyen",
    "cong_phat_hanh",
    "cong_chi_phi",
    "cong_quyen",
    "cong_phe_duyet",
    "cong_ket_noi_ngoai",
    "gia_lap",
    "bi_mat",
    "_api_key",
    "external_api",
];

/// Tên định danh (đứng riêng, không là một phần của tên khác) bị cấm trong dòng thay đổi.
const TEN_CAM: &[&str] = &["unsafe", "cong"];

/// Thay đổi của một tệp trong diff.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TepDoi {
    pub duong_dan: String,
    /// Mọi tên khác của tệp trong diff (tên cũ khi đổi tên, tên ở dòng ---/+++).
    pub ten_khac: Vec<String>,
    pub them: usize,
    pub bot: usize,
    pub nhi_phan: bool,
    /// Dòng thêm (không có dấu `+`).
    pub dong_them: Vec<String>,
    /// Dòng bớt (không có dấu `-`).
    pub dong_bot: Vec<String>,
}

/// Kết luận cho một diff.
#[derive(Debug, Clone, PartialEq)]
pub struct PhanQuyet {
    pub tu_gop: bool,
    pub tong_dong: usize,
    pub so_tep: usize,
    /// Lý do phải chờ Trí (rỗng khi được tự gộp).
    pub ly_do: Vec<String>,
}

/// Bỏ ngoặc kép git thêm vào tên lạ và tiền tố `a/` hoặc `b/`.
fn ten_sach(ten: &str) -> String {
    let t = ten.trim();
    let t = t
        .strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .unwrap_or(t);
    let t = t
        .strip_prefix("a/")
        .or_else(|| t.strip_prefix("b/"))
        .unwrap_or(t);
    t.to_string()
}

/// Đọc diff git dạng unified (`git diff -U0`), gom theo tệp.
pub fn doc_diff(diff: &str) -> Vec<TepDoi> {
    let mut ds: Vec<TepDoi> = Vec::new();
    // Đang ở phần đầu mục của một tệp (trước dòng @@ đầu tiên).
    let mut dau_muc = false;
    for dong in diff.lines() {
        if let Some(phan) = dong.strip_prefix("diff --git ") {
            // "a/x b/x": lấy nửa sau. Tên lạ được lấy lại từ dòng ---/+++ bên dưới.
            let ten = phan
                .rsplit_once(" b/")
                .map(|(_, b)| b.trim_end_matches('"').to_string())
                .unwrap_or_else(|| ten_sach(phan));
            ds.push(TepDoi {
                duong_dan: ten,
                ten_khac: vec![phan.to_string()],
                ..Default::default()
            });
            dau_muc = true;
            continue;
        }
        let Some(tep) = ds.last_mut() else { continue };
        if dong.starts_with("@@") {
            dau_muc = false;
        } else if dau_muc {
            if dong.starts_with("Binary files ") || dong == "GIT binary patch" {
                tep.nhi_phan = true;
            } else if let Some(ten) = dong
                .strip_prefix("rename from ")
                .or_else(|| dong.strip_prefix("rename to "))
                .or_else(|| dong.strip_prefix("copy from "))
                .or_else(|| dong.strip_prefix("copy to "))
                .or_else(|| dong.strip_prefix("--- "))
                .or_else(|| dong.strip_prefix("+++ "))
            {
                if ten != "/dev/null" {
                    tep.ten_khac.push(ten_sach(ten));
                }
            }
        } else if dong.starts_with("Binary files ") || dong == "GIT binary patch" {
            tep.nhi_phan = true;
        } else if let Some(x) = dong.strip_prefix('+') {
            tep.them += 1;
            tep.dong_them.push(x.to_string());
        } else if let Some(x) = dong.strip_prefix('-') {
            tep.bot += 1;
            tep.dong_bot.push(x.to_string());
        }
    }
    ds
}

fn la_tep_bi_mat(p: &str) -> bool {
    let ten = p.rsplit('/').next().unwrap_or(p);
    ten.starts_with(".env")
        || ten.ends_with(".env")
        || ten.contains("bi_mat")
        || ten.contains("secret")
        || ten.ends_with(".pem")
        || ten.ends_with(".key")
}

fn khop_mot_ten(p: &str) -> Option<&'static str> {
    let p = p.to_lowercase().replace('\\', "/");
    if la_tep_bi_mat(&p) {
        return Some("tệp bí mật");
    }
    DUONG_DAN_CAM.iter().copied().find(|m| {
        if m.ends_with('/') {
            p.starts_with(m) || p.contains(&format!("/{m}"))
        } else {
            p == *m || p.ends_with(&format!("/{m}"))
        }
    })
}

fn khop_duong_dan(t: &TepDoi) -> Option<&'static str> {
    std::iter::once(&t.duong_dan)
        .chain(t.ten_khac.iter())
        .find_map(|p| {
            // Dòng "diff --git a/x b/y" còn nguyên: tách thành từng tên.
            let mut ten: Vec<String> = vec![ten_sach(p)];
            if let Some((a, b)) = p.split_once(" b/") {
                ten.push(ten_sach(a));
                ten.push(b.trim_end_matches('"').to_string());
            }
            ten.iter().find_map(|x| khop_mot_ten(x))
        })
}

fn la_ky_tu_ten(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `dong` có chứa `ten` đứng riêng như một tên định danh không.
fn co_ten(dong: &str, ten: &str) -> bool {
    let mut tu = 0;
    while let Some(vt) = dong[tu..].find(ten) {
        let dau = tu + vt;
        let cuoi = dau + ten.len();
        let truoc = dong[..dau].chars().next_back();
        let sau = dong[cuoi..].chars().next();
        if !truoc.is_some_and(la_ky_tu_ten) && !sau.is_some_and(la_ky_tu_ten) {
            return true;
        }
        tu = cuoi;
    }
    false
}

/// Quyết định tự gộp hay chờ Trí. `tam_dung` = có phanh khẩn cấp.
pub fn danh_gia(teps: &[TepDoi], tam_dung: bool) -> PhanQuyet {
    let mut ly_do = Vec::new();
    if tam_dung {
        ly_do.push("Phanh khẩn cấp đang bật (doi_tu_van_hanh/TAM-DUNG)".to_string());
    }
    if teps.is_empty() {
        ly_do.push("Diff rỗng: không có gì để gộp".to_string());
    }
    let tong_dong: usize = teps.iter().map(|t| t.them + t.bot).sum();
    if tong_dong > TRAN_DONG {
        ly_do.push(format!("{tong_dong} dòng thay đổi, quá trần {TRAN_DONG}"));
    }
    for t in teps {
        if let Some(m) = khop_duong_dan(t) {
            ly_do.push(format!("{}: tệp trong vùng cấm ({m})", t.duong_dan));
        }
        if t.nhi_phan {
            ly_do.push(format!("{}: tệp nhị phân", t.duong_dan));
        }
        for (dau, dong) in t
            .dong_them
            .iter()
            .map(|d| ('+', d))
            .chain(t.dong_bot.iter().map(|d| ('-', d)))
        {
            let thuong = dong.to_lowercase();
            if let Some(k) = TU_KHOA_CAM.iter().find(|k| thuong.contains(*k)) {
                ly_do.push(format!("{}: dòng {dau} đụng \"{k}\"", t.duong_dan));
            }
            if let Some(k) = TEN_CAM.iter().find(|k| co_ten(&thuong, k)) {
                ly_do.push(format!("{}: dòng {dau} đụng \"{k}\"", t.duong_dan));
            }
            // Thuộc tính test viết kiểu nào cũng bắt: bỏ hết khoảng trắng rồi so.
            let gon: String = thuong.chars().filter(|c| !c.is_whitespace()).collect();
            if gon.contains("#[ignore") || (gon.contains("#[cfg_attr(") && gon.contains("ignore")) {
                ly_do.push(format!("{}: bỏ qua test (ignore)", t.duong_dan));
            }
            if dau == '-' && gon.starts_with("#[") && gon.contains("test") {
                ly_do.push(format!("{}: xóa một test", t.duong_dan));
            }
        }
    }
    // Bỏ lý do trùng, giữ thứ tự.
    let mut da_co = std::collections::HashSet::new();
    ly_do.retain(|l| da_co.insert(l.clone()));
    PhanQuyet {
        tu_gop: ly_do.is_empty(),
        tong_dong,
        so_tep: teps.len(),
        ly_do,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff(ten: &str, them: &[&str], bot: &[&str]) -> String {
        let mut s = format!("diff --git a/{ten} b/{ten}\n--- a/{ten}\n+++ b/{ten}\n@@ -1 +1 @@\n");
        for d in bot {
            s += &format!("-{d}\n");
        }
        for d in them {
            s += &format!("+{d}\n");
        }
        s
    }

    #[test]
    fn thay_doi_nho_ngoai_vung_cam_duoc_tu_gop() {
        let d = diff(
            "novelstudio_rs/src/dung_phim.rs",
            &["let x = 1;"],
            &["let x = 0;"],
        );
        let ds = doc_diff(&d);
        assert_eq!(ds.len(), 1);
        assert_eq!((ds[0].them, ds[0].bot), (1, 1));
        let q = danh_gia(&ds, false);
        assert!(q.tu_gop, "{:?}", q.ly_do);
        assert_eq!(q.tong_dong, 2);
    }

    #[test]
    fn dong_dau_tep_khong_tinh_la_dong_doi() {
        let ds = doc_diff(&diff("a.rs", &["x"], &[]));
        assert_eq!((ds[0].them, ds[0].bot), (1, 0));
    }

    #[test]
    fn tep_cong_va_cau_hinh_bi_chan() {
        for ten in [
            "novelstudio_rs/src/cong.rs",
            "novelstudio_rs/src/cau_hinh.rs",
            "novelstudio_rs/Cargo.toml",
            ".github/workflows/ci.yml",
            "novelstudio_rs/doi_tu_van_hanh/HIEN-CHUONG.md",
            "novelstudio_rs/doi_tu_van_hanh/QUY-TRINH.md",
            "novelstudio_rs/src/vung_cam.rs",
        ] {
            let q = danh_gia(&doc_diff(&diff(ten, &["a"], &[])), false);
            assert!(!q.tu_gop, "{ten} phải bị chặn");
        }
    }

    #[test]
    fn ten_gan_giong_khong_bi_chan_nham() {
        // "dong_cong.rs" không phải "cong.rs".
        let q = danh_gia(
            &doc_diff(&diff("novelstudio_rs/src/dong_cong.rs", &["a"], &[])),
            false,
        );
        assert!(q.tu_gop, "{:?}", q.ly_do);
    }

    #[test]
    fn tu_khoa_cam_trong_dong_them_hoac_bot_bi_chan() {
        let q = danh_gia(
            &doc_diff(&diff(
                "novelstudio_rs/src/ui.rs",
                &["let n = ngan_sach_usd();"],
                &[],
            )),
            false,
        );
        assert!(!q.tu_gop);
        let q = danh_gia(
            &doc_diff(&diff(
                "novelstudio_rs/src/ui.rs",
                &[],
                &["if la_gia_lap(x) { chan() }"],
            )),
            false,
        );
        assert!(!q.tu_gop);
    }

    #[test]
    fn xoa_test_hoac_bo_qua_test_bi_chan() {
        let q = danh_gia(
            &doc_diff(&diff("novelstudio_rs/tests/so_du.rs", &[], &["#[test]"])),
            false,
        );
        assert!(!q.tu_gop);
        let q = danh_gia(
            &doc_diff(&diff("novelstudio_rs/tests/so_du.rs", &["#[ignore]"], &[])),
            false,
        );
        assert!(!q.tu_gop);
    }

    #[test]
    fn qua_tran_dong_bi_chan() {
        let nhieu: Vec<String> = (0..=TRAN_DONG).map(|i| format!("// {i}")).collect();
        let refs: Vec<&str> = nhieu.iter().map(String::as_str).collect();
        let q = danh_gia(
            &doc_diff(&diff("novelstudio_rs/src/ui.rs", &refs, &[])),
            false,
        );
        assert!(!q.tu_gop);
        assert!(q.ly_do.iter().any(|l| l.contains("quá trần")));
    }

    #[test]
    fn nhi_phan_doi_ten_tam_dung_va_rong_bi_chan() {
        let nhi_phan = "diff --git a/x.png b/x.png\nBinary files a/x.png and b/x.png differ\n";
        assert!(!danh_gia(&doc_diff(nhi_phan), false).tu_gop);
        let doi_ten = "diff --git a/novelstudio_rs/src/cong.rs b/novelstudio_rs/src/cong2.rs\nsimilarity index 100%\nrename from novelstudio_rs/src/cong.rs\nrename to novelstudio_rs/src/cong2.rs\n";
        assert!(!danh_gia(&doc_diff(doi_ten), false).tu_gop);
        let tot = doc_diff(&diff("a.rs", &["x"], &[]));
        assert!(!danh_gia(&tot, true).tu_gop);
        assert!(!danh_gia(&[], false).tu_gop);
    }
    #[test]
    fn tep_build_va_bi_mat_bien_the_bi_chan() {
        for ten in [
            "novelstudio_rs/src/lib.rs",
            "novelstudio_rs/build.rs",
            "novelstudio_rs/.cargo/config.toml",
            "novelstudio_rs/.env.local",
            "novelstudio_rs/bi_mat.env.bak",
            "novelstudio_rs/secrets.env",
        ] {
            let q = danh_gia(&doc_diff(&diff(ten, &["a"], &[])), false);
            assert!(!q.tu_gop, "{ten} phải bị chặn");
        }
    }

    #[test]
    fn ten_trong_ngoac_kep_van_bi_nhan_ra() {
        let d = "diff --git \"a/novelstudio_rs/d\\341/.env\" \"b/novelstudio_rs/d\\341/.env\"\n--- /dev/null\n+++ \"b/novelstudio_rs/d\\341/.env\"\n@@ -0,0 +1 @@\n+KHOA=x\n";
        let q = danh_gia(&doc_diff(d), false);
        assert!(!q.tu_gop, "{:?}", q.ly_do);
    }

    #[test]
    fn dong_bat_dau_bang_hai_gach_trong_hunk_van_duoc_dem_va_kiem() {
        let d = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -1 +1 @@\n---ngan_sach_con;\n+++x;\n";
        let ds = doc_diff(d);
        assert_eq!((ds[0].them, ds[0].bot), (1, 1));
        assert!(!danh_gia(&ds, false).tu_gop);
    }

    #[test]
    fn unsafe_ignore_test_async_va_bi_danh_cong_bi_chan() {
        let cases: [(&[&str], &[&str]); 5] = [
            (&["unsafe{ x() }"], &[]),
            (&["#[ ignore ]"], &[]),
            (&[], &["#[tokio::test]"]),
            (&["use crate::cong as g;"], &[]),
            (&["#[cfg_attr(windows, ignore)]"], &[]),
        ];
        for (them, bot) in cases {
            let q = danh_gia(
                &doc_diff(&diff("novelstudio_rs/src/ui.rs", them, bot)),
                false,
            );
            assert!(!q.tu_gop, "{them:?} {bot:?} phải bị chặn");
        }
    }

    #[test]
    fn ten_chua_cong_nhu_mot_phan_khong_bi_chan() {
        let q = danh_gia(
            &doc_diff(&diff(
                "novelstudio_rs/src/ui.rs",
                &["let cong_viec = thanh_cong;"],
                &[],
            )),
            false,
        );
        assert!(q.tu_gop, "{:?}", q.ly_do);
    }
}
