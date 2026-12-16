//! Bảng điều khiển và trang Kết nối API: chỉ đọc trên máy, không bao giờ trả ra giá trị khóa.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::{bang_dieu_khien, du_an, mau, nhap_truyen};
use std::path::Path;

fn tao_goc(goc: &Path) {
    std::fs::write(goc.join("CLAUDE.md"), "test").unwrap();
    std::fs::create_dir_all(goc.join("01_cau_hinh")).unwrap();
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/cau_hinh"))
        .unwrap()
        .flatten()
    {
        std::fs::copy(e.path(), goc.join("01_cau_hinh").join(e.file_name())).unwrap();
    }
}

#[test]
fn tong_hop_tien_do_ket_noi_va_khong_lo_khoa() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    let bi_mat = d.path().join("bi_mat.env");
    std::fs::write(&bi_mat, "GEMINI_API_KEY=khoa-bi-mat-987\n").unwrap();
    // Test này chạy trong tiến trình riêng (file test riêng), chỉ một test đặt biến môi trường.
    unsafe {
        std::env::set_var("NOVELSTUDIO_BI_MAT", &bi_mat);
        std::env::set_var("ANTHROPIC_API_KEY", "khoa-moi-truong-123");
        for k in [
            "GOOGLE_TTS_API_KEY",
            "GEMINI_API_KEY",
            "KLING_API_KEY",
            "MESHY_API_KEY",
        ] {
            std::env::remove_var(k);
        }
    }
    let cfg = CauHinh::nap(&goc).unwrap();

    let v = bang_dieu_khien::tong_hop(&cfg);
    assert_eq!(v["chi_so"]["so_truyen"], 0);
    assert_eq!(v["ket_noi"].as_array().unwrap().len(), 5);

    let da = du_an::tao_du_an(&cfg, "NV901", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let docx = goc.join("mau.docx");
    mau::ghi_docx_mau(&docx).unwrap();
    nhap_truyen::nhap(&da, &docx).unwrap();

    let v = bang_dieu_khien::tong_hop(&cfg);
    let s = v.to_string();
    assert!(
        !s.contains("khoa-bi-mat-987") && !s.contains("khoa-moi-truong-123"),
        "lộ khóa"
    );

    assert_eq!(v["chi_so"]["so_truyen"], 1);
    assert_eq!(v["chi_so"]["tong_buoc"], 9);
    let d0 = &v["du_an"][0];
    assert_eq!(d0["ma"], "NV901");
    assert_eq!(d0["so_chuong"], 3);
    assert_eq!(d0["so_buoc_xong"], 1, "{d0}");
    assert_eq!(d0["buoc"].as_array().unwrap().len(), 9);
    assert_eq!(d0["co_video"], false);
    assert_eq!(d0["da_chi_usd"], 0.0);
    assert!(v["hoat_dong"].as_array().is_some_and(|a| !a.is_empty()));

    let kn = |ma: &str| {
        v["ket_noi"]
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["ma"] == ma)
            .cloned()
            .unwrap()
    };
    let claude = kn("anthropic");
    assert_eq!(claude["co_khoa"], true);
    assert_eq!(claude["nguon_khoa"], "bien_moi_truong");
    assert_eq!(claude["bien_khoa"], "ANTHROPIC_API_KEY");
    // Giá trong dữ liệu test chưa xác minh, cổng đóng.
    assert_eq!(claude["trang_thai"], "chua_xac_minh_gia");
    assert_eq!(claude["cong_mo"], false);
    assert!(
        claude["lenh_xac_minh"]
            .to_string()
            .contains("xac-minh-gia claude-")
    );
    let gem = kn("gemini_anh");
    assert_eq!(gem["co_khoa"], true);
    assert_eq!(gem["nguon_khoa"], "tep_bi_mat");
    assert!(
        gem["lenh_xac_minh"]
            .to_string()
            .contains("--nha-cung-cap gemini_anh")
    );
    let tts = kn("google_tts");
    assert_eq!(tts["co_khoa"], false);
    assert_eq!(tts["trang_thai"], "chua_co_khoa");
    assert_eq!(kn("kling")["tuy_chon"], true);
    assert_eq!(v["bi_mat"]["ton_tai"], true);
    assert_eq!(v["bi_mat"]["nam_trong_du_an"], false);
}
