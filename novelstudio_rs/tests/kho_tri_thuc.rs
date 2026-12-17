//! Sổ tay Obsidian: xuất note một chiều có liên kết, không ghi đè note anh đã sửa tay, và tìm lại được
//! (ưu tiên ghi chú anh tự viết, không đọc truyện gốc). Giám đốc trong khung Trò chuyện dùng kết quả tìm.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::quy_trinh::CAC_BUOC;
use novelstudio::tien_ich::ghi_json_nguyen_tu;
use novelstudio::{du_an, kho_tri_thuc, mau, tro_chuyen};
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

fn bible(ngoai_hinh: &str) -> serde_json::Value {
    json!({"loai": "visual_bible", "nguon_tao": "claude", "project_id": "NV007",
        "nhan_vat": [{"id": "nv_01", "ten": "Tô Bình", "vai_tro": "chính", "ngoai_hinh": ngoai_hinh, "so_lan_xuat_hien": 9}],
        "boi_canh": [{"ten": "Cửa hàng thú cưng", "mo_ta": "Gian nhỏ đầy lồng"}],
        "dao_cu": [{"ten": "Lồng/sắt", "mo_ta": "lồng cũ"}],
        "tom_tat_chuong": [{"chuong": "chuong_00001.txt", "tom_tat": "Tô Bình mở cửa hàng."}]})
}

#[test]
fn xuat_note_lien_ket_va_khong_ghi_de_sua_tay() {
    let t = tempfile::tempdir().unwrap();
    let goc = t.path();
    tao_goc(goc);
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an::tao_du_an(&cfg, "NV007", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    ghi_json_nguyen_tu(&da.p(CAC_BUOC[1].moc).unwrap(), &bible("tóc đen")).unwrap();

    let r = kho_tri_thuc::xuat_tat_ca(&cfg).unwrap();
    assert_eq!(r["tong"]["so_truyen"], 1);
    let tm = r["truyen"][0]["thu_muc"].as_str().unwrap().to_string();
    let nv = goc.join(format!("{tm}/Nhân vật/Tô Bình.md"));
    let nd = std::fs::read_to_string(&nv).unwrap();
    assert!(nd.contains("tu_dong: true"));
    assert!(nd.contains("**Ngoại hình:** tóc đen"));
    assert!(nd.contains(&format!("[[{tm}/_Mục lục|Mục lục NV007]]")));
    // Tên có ký tự cấm được thay.
    assert!(goc.join(format!("{tm}/Đạo cụ/Lồng_sắt.md")).is_file());
    let moc = std::fs::read_to_string(goc.join(format!("{tm}/_Mục lục.md"))).unwrap();
    assert!(moc.contains(&format!("[[{tm}/Nhân vật/Tô Bình|Tô Bình]]")));
    assert!(moc.contains("Dòng thời gian"));
    let trang_chu = std::fs::read_to_string(goc.join(kho_tri_thuc::TRANG_CHU)).unwrap();
    assert!(trang_chu.contains("NV007"));
    assert!(
        goc.join("06_kho_tri_thuc/Ghi chú của anh/Đọc trước.md")
            .is_file()
    );

    // Chạy lại không đổi gì: giữ nguyên.
    let r = kho_tri_thuc::xuat_du_an(&cfg, &da).unwrap();
    assert_eq!(r["ghi"], 0, "{r}");

    // Anh sửa tay note nhân vật; Bible đổi: note của anh giữ nguyên, bản mới ghi cạnh.
    let sua = nd.replace("tóc đen", "tóc đen, sẹo ở má (anh ghi)");
    std::fs::write(&nv, &sua).unwrap();
    ghi_json_nguyen_tu(&da.p(CAC_BUOC[1].moc).unwrap(), &bible("tóc bạc")).unwrap();
    let r = kho_tri_thuc::xuat_du_an(&cfg, &da).unwrap();
    assert_eq!(r["xung_dot"].as_array().unwrap().len(), 1);
    assert_eq!(std::fs::read_to_string(&nv).unwrap(), sua);
    let xd =
        std::fs::read_to_string(goc.join(format!("{tm}/Nhân vật/Tô Bình.xung_dot.md"))).unwrap();
    assert!(xd.contains("tóc bạc"));

    // Ghi chú biên tập của anh không bao giờ bị ghi lại.
    let gc = goc.join(format!("{tm}/Ghi chú biên tập/Đọc trước.md"));
    std::fs::write(&gc, "của anh").unwrap();
    kho_tri_thuc::xuat_du_an(&cfg, &da).unwrap();
    assert_eq!(std::fs::read_to_string(&gc).unwrap(), "của anh");
}

#[test]
fn tim_uu_tien_ghi_chu_cua_anh_va_bo_qua_truyen_goc() {
    let t = tempfile::tempdir().unwrap();
    let goc = t.path();
    tao_goc(goc);
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an::tao_du_an(&cfg, "NV007", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    ghi_json_nguyen_tu(&da.p(CAC_BUOC[1].moc).unwrap(), &bible("tóc đen")).unwrap();
    kho_tri_thuc::xuat_tat_ca(&cfg).unwrap();
    std::fs::write(
        goc.join("06_kho_tri_thuc/Ghi chú của anh/Phong cách kênh.md"),
        "# Phong cách kênh\n\nTô Bình luôn mặc áo khoác xanh trong mọi tập.\n",
    )
    .unwrap();
    // Chữ truyện gốc không được đọc.
    std::fs::create_dir_all(da.thu_muc.join("01_tai_lieu_goc")).unwrap();
    std::fs::write(
        da.thu_muc.join("01_tai_lieu_goc/bi_mat.md"),
        "Tô Bình áo khoác xanh",
    )
    .unwrap();

    let ds = kho_tri_thuc::tim(&cfg, "Tô Bình mặc áo khoác gì?", 5);
    assert!(!ds.is_empty());
    assert_eq!(ds[0]["tieu_de"], "Phong cách kênh");
    assert_eq!(ds[0]["cua_anh"], true);
    assert!(ds[0]["doan"].as_str().unwrap().contains("áo khoác xanh"));
    assert!(
        ds.iter()
            .all(|k| !k["tep"].as_str().unwrap().contains("01_tai_lieu_goc"))
    );
    assert!(kho_tri_thuc::tim(&cfg, "là gì", 5).is_empty());

    // Giám đốc (tầng miễn phí) kể note khớp khi anh hỏi về ghi chú.
    let tl = tro_chuyen::them_so_tay("ghi chú về Tô Bình", "Báo cáo anh: ổn.".into(), &ds);
    assert!(tl.contains("Trong sổ tay Obsidian"));
    assert!(tl.contains("Phong cách kênh, ghi chú của anh"));
    // Câu hỏi thường không đụng sổ tay.
    assert_eq!(
        tro_chuyen::them_so_tay("chi phí sao rồi", "x".into(), &ds),
        "x"
    );
    // Gửi Claude: đoạn sổ tay nằm trong request.
    let rq = tro_chuyen::tao_request(&cfg, "giam_doc", "áo Tô Bình", &json!({}), &[], &[], &ds);
    assert!(
        rq["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("áo khoác xanh")
    );
}
