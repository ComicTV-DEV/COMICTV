//! Giai đoạn 5: trang Cài đặt (chỉ đổi lựa chọn sản xuất, kiểm từng mục) và kiểm tra sẵn sàng
//! (đơn giá, khóa, cổng, ngân sách, ước tính) — không gửi gì ra ngoài, không làm giá thành "đã xác minh".
use novelstudio::cau_hinh::{CauHinh, TEP_CAU_HINH};
use novelstudio::tien_ich::doc_json;
use novelstudio::{cai_dat, du_an, mau, nhap_truyen, quy_trinh};
use serde_json::json;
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
fn cai_dat_chi_nhan_muc_hop_le() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    let cfg = CauHinh::nap(goc).unwrap();
    let v = cai_dat::doc(&cfg);
    assert_eq!(v["gia_tri"]["claude_bible"], "claude-haiku-5-5");
    assert_eq!(v["gia_tri"]["nhac_nen"], "");
    assert!(
        v["lua_chon"]["anh"]
            .as_array()
            .unwrap()
            .contains(&json!("gemini-3.1-flash-lite-image"))
    );

    let p = goc.join(TEP_CAU_HINH);
    let truoc = std::fs::read(&p).unwrap();
    // Một mục sai -> không ghi gì, kể cả mục đúng đi kèm.
    for sai in [
        json!({"claude_bible": "claude-sonnet-5-5", "anh_model": "gpt-image"}),
        json!({"giong_dan": "en-US-Wavenet-A"}),
        json!({"giong_dan": "vi-VN-Studio-A"}),
        json!({"nhac_nen": "chua_co.mp3"}),
        json!({"am_luong_nhac": 2.0}),
        json!({"so_clip_toi_da": 99}),
        json!({"EXTERNAL_API": "CONNECTED"}),
        json!({"bi_mat": "x"}),
    ] {
        assert!(cai_dat::luu(&cfg, &sai).is_err(), "{sai}");
        assert_eq!(std::fs::read(&p).unwrap(), truoc, "{sai}");
    }

    let nhac = cfg.duong_dan("thu_vien").join("nhac");
    std::fs::create_dir_all(&nhac).unwrap();
    std::fs::write(nhac.join("nhạc của anh.mp3"), b"x").unwrap();
    let da_doi = cai_dat::luu(
        &cfg,
        &json!({"claude_kich_ban": "claude-opus-5-5", "giong_dan": "vi-VN-Neural2-A",
            "nhac_nen": "nhạc của anh.mp3", "am_luong_nhac": 0.2, "clip_model": "kling-v3-pro"}),
    )
    .unwrap();
    assert_eq!(da_doi.len(), 5, "{da_doi:?}");
    let c = doc_json(&p).unwrap();
    assert_eq!(c["wf3"]["model"], "claude-opus-5-5");
    assert_eq!(c["wf5"]["giong_dan"], "vi-VN-Neural2-A");
    assert_eq!(c["wf5"]["nhac_nen"], "nhạc của anh.mp3");
    assert_eq!(c["media"]["fps"], 24, "giữ nguyên các mục khác");
    let cfg2 = CauHinh::nap(goc).unwrap();
    let v2 = cai_dat::doc(&cfg2);
    assert_eq!(v2["gia_tri"]["am_luong_nhac"], 0.2);
    assert_eq!(v2["lua_chon"]["nhac"], json!(["nhạc của anh.mp3"]));
    // Lưu lại đúng giá trị cũ: không đổi gì.
    assert!(
        cai_dat::luu(&cfg2, &json!({"am_luong_nhac": 0.2}))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn san_sang_bao_viec_con_thieu_va_uoc_tinh() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("bỏ qua: máy không có ffmpeg");
        return;
    }
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    // Khóa Gemini nằm ngoài dự án; các khóa khác không có.
    let bi_mat = d.path().join("bi_mat.env");
    std::fs::write(&bi_mat, "GEMINI_API_KEY=khoa-gia-123\n").unwrap();
    // Biến môi trường chỉ đặt trong tiến trình test này (một test dùng).
    unsafe { std::env::set_var("NOVELSTUDIO_BI_MAT", &bi_mat) };
    for k in [
        "ANTHROPIC_API_KEY",
        "GOOGLE_TTS_API_KEY",
        "GEMINI_API_KEY",
        "KLING_API_KEY",
    ] {
        unsafe { std::env::remove_var(k) };
    }
    let cfg = CauHinh::nap(&goc).unwrap();
    let da = du_an::tao_du_an(&cfg, "NV901", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    // Chưa nhập chương: không ước tính được -> không bao giờ báo sẵn sàng.
    let v = cai_dat::san_sang(&cfg, &da);
    assert_eq!(v["tong_du_phan"], false);
    assert!(
        v["viec_can_lam"].to_string().contains("Chưa ước tính được"),
        "{v}"
    );
    let docx = goc.join("mau.docx");
    mau::ghi_docx_mau(&docx).unwrap();
    nhap_truyen::nhap(&da, &docx).unwrap();

    let v = cai_dat::san_sang(&cfg, &da);
    assert_eq!(v["san_sang"], false);
    let viec = v["viec_can_lam"].to_string();
    assert!(viec.contains("Quyền sử dụng"), "{viec}");
    assert!(viec.contains("xac-minh-gia claude-haiku-5-5"), "{viec}");
    assert!(
        viec.contains("xac-minh-gia wavenet --nha-cung-cap google_tts"),
        "{viec}"
    );
    assert!(viec.contains("ANTHROPIC_API_KEY"), "{viec}");
    assert!(
        !viec.contains("GEMINI_API_KEY"),
        "đã có khóa Gemini: {viec}"
    );
    assert!(!viec.contains("khoa-gia-123"), "không lộ khóa");
    let phan = v["phan"].as_array().unwrap();
    assert_eq!(phan.len(), 4);
    assert_eq!(phan[2]["co_khoa"], true);
    assert_eq!(
        phan[0]["gia"][0]["don_gia"],
        "$0.1 vào / $0.5 ra mỗi 1 triệu token"
    );
    // Chưa có Visual Bible thật: kịch bản ước lượng thô theo số chữ; chưa có kịch bản thì
    // lồng tiếng chưa ước tính được và nói rõ cần chạy bước nào.
    assert!(phan[0]["uoc_tinh_usd"].as_f64().unwrap() > 0.1, "{v}");
    assert_eq!(phan[1]["uoc_luong_tho"], true, "{v}");
    assert_eq!(phan[2]["uoc_luong_tho"], true, "{v}");
    // Preset tiết kiệm: 360 giây × 8 shot/phút = 48 ảnh × $0,034.
    assert_eq!(phan[2]["uoc_tinh_usd"], 1.632, "{v}");
    assert_eq!(v["tong_du_phan"], true);
    // Ước tính không biến giá thành "đã xác minh".
    assert_eq!(
        cfg.nha_cung_cap["nha_cung_cap"]["anthropic"]["bang_gia"]["claude-haiku-5-5"]["da_xac_minh"],
        false
    );

    // Chỉ có quyền phân tích: vẫn phải nhắc quyền tạo tài sản cho các bước sau.
    mau::ghi_quyen_truyen_mau(&da).unwrap();
    let day_du = doc_json(&da.p(du_an::TEP_QUYEN).unwrap()).unwrap();
    let mut q = day_du.clone();
    q["pham_vi"] = json!(["phan_tich_noi_bo"]);
    novelstudio::tien_ich::ghi_json_nguyen_tu(&da.p(du_an::TEP_QUYEN).unwrap(), &q).unwrap();
    let viec = cai_dat::san_sang(&cfg, &da)["viec_can_lam"].to_string();
    assert!(viec.contains("quyền tạo hình, giọng, video"), "{viec}");
    assert!(!viec.contains("quyền phân tích truyện"), "{viec}");
    novelstudio::tien_ich::ghi_json_nguyen_tu(&da.p(du_an::TEP_QUYEN).unwrap(), &day_du).unwrap();
    for b in ["bible", "nhan_vat", "kich_ban"] {
        quy_trinh::chay_buoc(&cfg, &da, b).unwrap();
    }
    let v = cai_dat::san_sang(&cfg, &da);
    assert!(!v["viec_can_lam"].to_string().contains("Quyền sử dụng"));
    let phan = v["phan"].as_array().unwrap();
    assert!(
        phan[0]["uoc_tinh_usd"].as_f64().is_some_and(|u| u > 0.0),
        "{}",
        v["phan"][0]
    );
    assert!(phan[1]["uoc_tinh_usd"].as_f64().unwrap() > 0.0, "{v}");
    assert_eq!(
        phan[2]["uoc_luong_tho"], false,
        "có kịch bản thì tính theo shot thật"
    );
    assert!(phan[2]["uoc_tinh_usd"].as_f64().unwrap() > 0.0, "{v}");
    let tong = v["tong_uoc_tinh_usd"].as_f64().unwrap();
    let cong: f64 = phan[..3]
        .iter()
        .map(|p| p["uoc_tinh_usd"].as_f64().unwrap())
        .sum();
    assert!((tong - cong).abs() < 0.001, "{tong} vs {cong}");
    let viec = v["viec_can_lam"].to_string();
    assert!(viec.contains("ngan-sach NV901"), "{viec}");
    assert!(
        !viec.contains("Trần mỗi việc"),
        "cổng đóng thì chưa so trần: {viec}"
    );
    assert!(
        viec.contains("--ngan-sach-usd 5 --tran-moi-viec-usd 1"),
        "{viec}"
    );
    assert_eq!(v["da_chi_du_an"].to_string(), "0.0");

    // Cổng mở với trần mỗi việc và ngân sách chung thấp hơn ước tính.
    novelstudio::cau_hinh::doi_trang_thai_cong(
        &goc,
        "mo-api",
        "Chủ dự án",
        Some("anthropic"),
        Some(0.3),
        Some(0.05),
    )
    .unwrap();
    let cfg = CauHinh::nap(&goc).unwrap();
    let v = cai_dat::san_sang(&cfg, &da);
    let viec = v["viec_can_lam"].to_string();
    assert!(viec.contains("Trần mỗi việc của cổng (0.05 USD)"), "{viec}");
    assert!(
        viec.contains("Ngân sách chung của cổng còn 0.3 USD"),
        "{viec}"
    );

    // Mở cổng Kling mà chưa có khóa: Kling không còn là tùy chọn, chưa được báo sẵn sàng.
    novelstudio::cau_hinh::doi_trang_thai_cong(
        &goc,
        "mo-api",
        "Chủ dự án",
        Some("kling"),
        Some(0.3),
        Some(0.05),
    )
    .unwrap();
    let cfg = CauHinh::nap(&goc).unwrap();
    let v = cai_dat::san_sang(&cfg, &da);
    let viec = v["viec_can_lam"].to_string();
    assert!(viec.contains("\"Thêm dòng KLING_API_KEY"), "{viec}");
    assert!(!viec.contains("(Kling)"), "{viec}");
    assert_eq!(v["phan"][3]["tuy_chon"], false);
}
