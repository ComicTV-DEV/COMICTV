//! Dán khóa ở trang Kết nối API: chỉ ghi vào tệp bí mật ngoài dự án, giữ dòng khác, không trả lại khóa.
use novelstudio::bang_dieu_khien::{ghi_khoa, tong_hop};
use novelstudio::cau_hinh::CauHinh;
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
fn ghi_khoa_vao_tep_ngoai_du_an() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    // Tiến trình test riêng (file test riêng), một test đặt biến môi trường.
    let bi_mat = d.path().join("local").join("bi_mat.env");
    unsafe {
        std::env::set_var("NOVELSTUDIO_BI_MAT", &bi_mat);
        for k in ["ANTHROPIC_API_KEY", "GOOGLE_TTS_API_KEY", "GEMINI_API_KEY"] {
            std::env::remove_var(k);
        }
        std::env::set_var("KLING_API_KEY", "khoa-moi-truong-kling");
    }
    let cfg = CauHinh::nap(&goc).unwrap();

    // Tệp và thư mục chưa có: tự tạo.
    let (bien, che) = ghi_khoa(&cfg, "anthropic", "  sk-ant-khoa-mot-1234 \n").unwrap();
    assert_eq!((bien.as_str(), che), ("ANTHROPIC_API_KEY", false));
    assert_eq!(
        cfg.doc_bi_mat("ANTHROPIC_API_KEY").as_deref(),
        Some("sk-ant-khoa-mot-1234")
    );

    // Thay dòng cũ, giữ ghi chú và dòng khác.
    std::fs::write(
        &bi_mat,
        "# ghi chu\nGEMINI_API_KEY=gem-cu-99999\nANTHROPIC_API_KEY=cu\nKHAC=1\n",
    )
    .unwrap();
    ghi_khoa(&cfg, "anthropic", "sk-ant-khoa-hai-5678").unwrap();
    ghi_khoa(&cfg, "google_tts", "AIzaTTS-khoa-0000").unwrap();
    let s = std::fs::read_to_string(&bi_mat).unwrap();
    assert_eq!(
        s,
        "# ghi chu\nGEMINI_API_KEY=gem-cu-99999\nANTHROPIC_API_KEY=sk-ant-khoa-hai-5678\nKHAC=1\nGOOGLE_TTS_API_KEY=AIzaTTS-khoa-0000\n"
    );

    // Biến môi trường cùng tên che khóa trong tệp: báo lại.
    assert!(ghi_khoa(&cfg, "kling", "kling-khoa-abcdef").unwrap().1);

    // Giá trị lạ, nhà cung cấp lạ: từ chối, tệp không đổi.
    let truoc = std::fs::read(&bi_mat).unwrap();
    for (ncc, k) in [
        ("anthropic", "ngan"),
        ("anthropic", "co dau cach 12345"),
        ("anthropic", "hai\ndong=1234567"),
        ("anthropic", "\"co-nhay-123456\""),
        ("anthropic", "khóa-có-dấu-123"),
        ("openai", "sk-hop-le-123456"),
        ("../x", "sk-hop-le-123456"),
    ] {
        assert!(ghi_khoa(&cfg, ncc, k).is_err(), "{ncc} {k:?}");
    }
    assert_eq!(std::fs::read(&bi_mat).unwrap(), truoc);

    // Bảng điều khiển thấy khóa nhưng không lộ giá trị.
    let v = tong_hop(&cfg).to_string();
    assert!(!v.contains("sk-ant-khoa-hai-5678") && !v.contains("AIzaTTS") && !v.contains("gem-cu"));

    // Tệp khóa nằm trong dự án: từ chối ghi.
    let trong = goc.join("bi_mat").join("bi_mat.env");
    unsafe { std::env::set_var("NOVELSTUDIO_BI_MAT", &trong) };
    assert!(ghi_khoa(&cfg, "anthropic", "sk-ant-khoa-ba-9999").is_err());
    assert!(
        !trong.parent().unwrap().exists(),
        "không tạo thư mục trong dự án"
    );
}
