//! Phục hồi sau khi bị dừng giữa chừng: nhập truyện dở, giữ mã dự án khi tạo trùng.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::{du_an, mau, nhap_truyen};
use std::path::Path;

fn moi_truong(goc: &Path) -> CauHinh {
    std::fs::write(goc.join("CLAUDE.md"), "test").unwrap();
    std::fs::create_dir_all(goc.join("01_cau_hinh")).unwrap();
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/cau_hinh"))
        .unwrap()
        .flatten()
    {
        std::fs::copy(e.path(), goc.join("01_cau_hinh").join(e.file_name())).unwrap();
    }
    CauHinh::nap(goc).unwrap()
}

fn ghi_txt(p: &Path) {
    let mut nd = String::new();
    for (td, cac_doan) in mau::CHUONG.iter() {
        nd += &format!("{td}\n\n");
        for d in cac_doan.iter() {
            nd += &format!("{d}\n\n");
        }
    }
    std::fs::write(p, nd).unwrap();
}

#[test]
fn ma_du_an_chi_cap_mot_lan() {
    let d = tempfile::TempDir::new().unwrap();
    let cfg = moi_truong(d.path());
    du_an::tao_du_an(&cfg, "NV905", "Truyện A", "x", "y").unwrap();
    // Cùng mã, khác tiêu đề (thư mục khác) vẫn bị từ chối, không ghi chồng.
    let loi = du_an::tao_du_an(&cfg, "NV905", "Truyện B", "x", "y")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("NV905"), "{loi}");
    assert_eq!(du_an::ma_ke_tiep(&cfg), "NV001");
    // Mã đã giữ (dù lần tạo hỏng giữa chừng) không bị cấp lại.
    std::fs::write(cfg.thu_muc_du_an().join("NV001.giu_ma"), "").unwrap();
    assert_eq!(du_an::ma_ke_tiep(&cfg), "NV002");
    assert!(du_an::tao_du_an(&cfg, "NV001", "Truyện C", "x", "y").is_err());
}

#[test]
fn nhap_dở_thi_nhap_tiep() {
    let d = tempfile::TempDir::new().unwrap();
    let cfg = moi_truong(d.path());
    let da = du_an::tao_du_an(&cfg, "NV906", mau::TIEU_DE, "x", "y").unwrap();
    let txt = d.path().join("truyen.txt");
    ghi_txt(&txt);
    let bc = nhap_truyen::nhap(&da, &txt).unwrap();
    assert!(bc.da_ghi);
    let man = da.p(du_an::TEP_MANIFEST_NGUON).unwrap();
    let man_cu = std::fs::read_to_string(&man).unwrap();
    // Giả lập dừng giữa chừng: chương cuối chưa ghi, manifest chưa lập.
    let cuoi = da
        .p(&format!(
            "{}/{}",
            nhap_truyen::THU_MUC_CHUONG,
            nhap_truyen::ten_tep_chuong(bc.so_chuong)
        ))
        .unwrap();
    std::fs::remove_file(&cuoi).unwrap();
    std::fs::remove_file(&man).unwrap();
    let bc2 = nhap_truyen::nhap(&da, &txt).unwrap();
    assert!(bc2.da_ghi, "{bc2:?}");
    assert!(cuoi.exists() && man.exists());
    let a: serde_json::Value = serde_json::from_str(&man_cu).unwrap();
    let b: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&man).unwrap()).unwrap();
    assert_eq!(a["files"], b["files"]);
    // Có manifest rồi: nhập lại chỉ đối chiếu.
    assert!(!nhap_truyen::nhap(&da, &txt).unwrap().da_ghi);
    // Dở mà chương đã ghi bị lệch: dừng, không ghi đè.
    std::fs::remove_file(&man).unwrap();
    std::fs::write(&cuoi, "khác hẳn\n").unwrap();
    assert!(nhap_truyen::nhap(&da, &txt).is_err());
}
