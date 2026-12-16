//! Văn phòng agent: trạng thái lấy từ dữ liệu thật, không bịa việc.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::van_phong_agent::{ViecNen, tong_hop};
use novelstudio::{du_an, mau};
use serde_json::Value;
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

fn agent<'a>(v: &'a Value, ma: &str) -> &'a Value {
    v["phong"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["agent"].as_array().unwrap())
        .find(|a| a["ma"] == ma)
        .unwrap()
}

#[test]
fn van_phong_theo_du_lieu_that() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    let cfg = CauHinh::nap(&goc).unwrap();

    // Không có truyện, không có việc: mọi agent rảnh hoặc sắp có, hộp chờ trống.
    let v = tong_hop(&cfg, &[], &[]);
    assert_eq!(v["cho_duyet"].as_array().unwrap().len(), 0);
    assert_eq!(v["chi_so"]["dang_lam"], 0);
    assert_eq!(agent(&v, "bien_kich")["trang_thai"], "nghi");
    assert_eq!(agent(&v, "dang_bai")["trang_thai"], "nghi");
    assert_eq!(agent(&v, "bao_cao")["trang_thai"], "sap_co");
    assert_eq!(agent(&v, "bao_cao")["giai_doan"], 5);

    // Truyện chưa khai quyền: Giám đốc chờ anh, hộp chờ có đúng một việc.
    let a = du_an::tao_du_an(&cfg, "NV901", "Truyện A", "", "").unwrap();
    let v = tong_hop(&cfg, &[], &[]);
    let cho = v["cho_duyet"].as_array().unwrap();
    assert_eq!(cho.len(), 1);
    assert_eq!(cho[0]["loai"], "quyen");
    assert_eq!(agent(&v, "giam_doc")["trang_thai"], "cho");

    // Khai quyền xong thì hết chờ.
    mau::ghi_quyen_truyen_mau(&a).unwrap();
    let v = tong_hop(&cfg, &[], &[]);
    assert_eq!(v["cho_duyet"].as_array().unwrap().len(), 0);

    // Đang chạy kịch bản: Biên kịch làm, kèm dòng tiến độ cuối.
    let mut viec = vec![ViecNen {
        du_an: "NV901".into(),
        viec: "kich_ban".into(),
        bat_dau: "2026-12-16T00:00:00Z".into(),
        xong: false,
        loi: None,
        dong_cuoi: Some("cảnh 3/12".into()),
    }];
    let v = tong_hop(&cfg, &viec, &[]);
    assert_eq!(agent(&v, "bien_kich")["trang_thai"], "lam");
    assert_eq!(agent(&v, "bien_kich")["viec"], "cảnh 3/12");
    assert_eq!(v["chi_so"]["dang_lam"], 1);

    // Việc lỗi: agent báo lỗi và việc vào hộp chờ.
    viec[0].xong = true;
    viec[0].loi = Some("hết hạn mức".into());
    let v = tong_hop(&cfg, &viec, &[]);
    assert_eq!(agent(&v, "bien_kich")["trang_thai"], "loi");
    assert!(
        v["cho_duyet"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["loai"] == "loi")
    );

    // Xong không lỗi: về rảnh.
    viec[0].loi = None;
    let v = tong_hop(&cfg, &viec, &[]);
    assert_eq!(agent(&v, "bien_kich")["trang_thai"], "nghi");
}
