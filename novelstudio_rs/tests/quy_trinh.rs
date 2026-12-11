//! Chạy trọn 9 bước giả lập trên truyện mẫu 3 chương (DOCX): ra 2 MP4 có phụ đề, cổng xuất bản bị chặn.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::{du_an, mau, nhap_truyen, quy_trinh};
use std::path::Path;

#[test]
fn chay_tron_9_buoc_gia_lap_tu_docx() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("BỎ QUA: máy không có ffmpeg");
        return;
    }
    let d = tempfile::TempDir::new().unwrap();
    // NOVELSTUDIO_GIU_THU_MUC=1: giữ thư mục để xem video bằng mắt.
    let d = if std::env::var("NOVELSTUDIO_GIU_THU_MUC").is_ok() {
        tempfile::Builder::new()
            .disable_cleanup(true)
            .tempdir()
            .unwrap()
    } else {
        d
    };
    eprintln!("thư mục thử: {}", d.path().display());
    let goc = d.path();
    std::fs::write(goc.join("CLAUDE.md"), "test").unwrap();
    std::fs::create_dir_all(goc.join("01_cau_hinh")).unwrap();
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/cau_hinh"))
        .unwrap()
        .flatten()
    {
        std::fs::copy(e.path(), goc.join("01_cau_hinh").join(e.file_name())).unwrap();
    }
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an::tao_du_an(&cfg, "NV900", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let docx = goc.join("truyện mẫu.docx");
    mau::ghi_docx_mau(&docx).unwrap();
    let bc = nhap_truyen::nhap(&da, &docx).unwrap();
    assert_eq!((bc.so_chuong, bc.da_ghi), (3, true));
    // Nhập lại: không ghi đè, chỉ đối chiếu.
    let bc2 = nhap_truyen::nhap(&da, &docx).unwrap();
    assert!(
        !bc2.da_ghi && bc2.lech_voi_ban_co.is_empty(),
        "{:?}",
        bc2.lech_voi_ban_co
    );

    // Hồ sơ quyền mặc định CHUA_RO -> bước phân tích bị chặn trước khi gửi.
    assert!(quy_trinh::chay_buoc(&cfg, &da, "bible").is_err());
    mau::ghi_quyen_truyen_mau(&da).unwrap();

    quy_trinh::chay_tat_ca(&cfg, &da, |b, kq| {
        println!(
            "[{}] {} -> {:?}",
            b.so,
            b.ten,
            kq.as_ref().map(|v| v.to_string())
        )
    })
    .unwrap();
    let tt = quy_trinh::trang_thai(&da);
    assert!(tt.iter().all(|b| b.trang_thai == "xong"), "{tt:?}");

    let man = novelstudio::tien_ich::doc_json(
        &da.p("12_dung_phim_va_render/tap01/render_manifest.json")
            .unwrap(),
    )
    .unwrap();
    let mp4: Vec<_> = man["dau_ra"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["duong_dan"].as_str().unwrap().ends_with(".mp4"))
        .collect();
    assert_eq!(mp4.len(), 2);
    for v in &mp4 {
        let k = &v["thong_so"];
        let doc = v["duong_dan"].as_str().unwrap().contains("9_16");
        assert_eq!(
            (k["rong"].as_u64(), k["cao"].as_u64()),
            if doc {
                (Some(1080), Some(1920))
            } else {
                (Some(1920), Some(1080))
            }
        );
        assert!(k["co_am_thanh"].as_bool().unwrap() && k["thoi_luong"].as_f64().unwrap() > 20.0);
    }
    let xb = novelstudio::tien_ich::doc_json(
        &da.p("14_ban_xuat_ban/tap01/danh_gia_phat_hanh.json")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        xb["ket_luan"]["dat"], false,
        "bản giả lập không bao giờ được phát hành"
    );
    assert!(xb["ket_luan"]["ly_do"].to_string().contains("giả lập"));
    // Chạy lại bước dựng phim: bước sau thành "cần chạy lại".
    std::thread::sleep(std::time::Duration::from_millis(1100));
    quy_trinh::chay_buoc(&cfg, &da, "kich_ban").unwrap();
    assert_eq!(quy_trinh::trang_thai(&da)[4].trang_thai, "can_chay_lai");
    // Nhật ký vẫn nguyên vẹn sau toàn bộ quy trình.
    assert!(!da.nhat_ky.doc().unwrap().hong);
}
