//! Đường đổi cổng duy nhất: chỉ người thật, có sao lưu và nhật ký cổng nối chuỗi băm.
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, la_cong_dong};
use std::path::Path;
use tempfile::TempDir;

fn goc() -> TempDir {
    let d = TempDir::new().unwrap();
    std::fs::write(d.path().join("CLAUDE.md"), "test").unwrap();
    std::fs::create_dir_all(d.path().join("01_cau_hinh")).unwrap();
    let nguon = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/cau_hinh");
    for e in std::fs::read_dir(nguon).unwrap().flatten() {
        std::fs::copy(e.path(), d.path().join("01_cau_hinh").join(e.file_name())).unwrap();
    }
    d
}

#[test]
fn cong_mac_dinh_dong_va_ai_khong_duoc_mo() {
    let d = goc();
    let cfg = CauHinh::nap(d.path()).unwrap();
    assert!(la_cong_dong(&cfg.cong));
    for ten in ["Claude", "codex", "ai:bot", "gia_lap", " "] {
        assert!(
            doi_trang_thai_cong(
                d.path(),
                "mo-api",
                ten,
                Some("anthropic"),
                Some(1.0),
                Some(0.5)
            )
            .is_err(),
            "{ten}"
        );
    }
    assert!(
        doi_trang_thai_cong(
            d.path(),
            "mo-api",
            "Chu Du An",
            Some("khong_co"),
            Some(1.0),
            Some(0.5)
        )
        .is_err()
    );
    assert!(
        doi_trang_thai_cong(
            d.path(),
            "mo-api",
            "Chu Du An",
            Some("anthropic"),
            Some(1.0),
            Some(2.0)
        )
        .is_err(),
        "trần > ngân sách"
    );
    assert!(doi_trang_thai_cong(d.path(), "xoa", "Chu Du An", None, None, None).is_err());
}

#[test]
fn nguoi_that_mo_roi_dong_co_sao_luu_va_nhat_ky() {
    let d = goc();
    let moi = doi_trang_thai_cong(
        d.path(),
        "mo-api",
        "Chu Du An",
        Some("anthropic"),
        Some(2.0),
        Some(0.5),
    )
    .unwrap();
    assert_eq!(moi["EXTERNAL_API"], "CONNECTED");
    let cfg = CauHinh::nap(d.path()).unwrap();
    assert!(cfg.loi_cong.is_empty(), "{:?}", cfg.loi_cong);
    doi_trang_thai_cong(d.path(), "dong-api", "Chu Du An", None, None, None).unwrap();
    let cfg = CauHinh::nap(d.path()).unwrap();
    assert!(la_cong_dong(&cfg.cong) && cfg.loi_cong.is_empty());
    assert_eq!(
        std::fs::read_dir(d.path().join("01_cau_hinh/sao_luu_cong"))
            .unwrap()
            .count(),
        2
    );
    // Sửa tay file cổng -> không khớp nhật ký cổng -> coi như đóng.
    let p = d.path().join("01_cau_hinh/trang_thai_cong.json");
    let s = std::fs::read_to_string(&p)
        .unwrap()
        .replace("NOT_CONNECTED", "CONNECTED");
    std::fs::write(&p, s).unwrap();
    let cfg = CauHinh::nap(d.path()).unwrap();
    assert!(!cfg.loi_cong.is_empty() && la_cong_dong(&cfg.cong));
}
