//! Khẩu hình: Rhubarb đọc lời thoại từng shot -> chuỗi hình miệng -> gắn vào nhân vật đang nói trong kế
//! hoạch 3D -> Blender cho miệng chạy theo. Cần Rhubarb (NOVELSTUDIO_TEST_RHUBARB=<đường dẫn rhubarb>
//! hoặc có trong PATH); không có thì bỏ qua phần chạy, in ra.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::dung_phim::CongCu;
use novelstudio::tien_ich::{doc_json, ghi_json_nguyen_tu};
use novelstudio::{du_an, dung_3d, hang_phim, khau_hinh, mau, nhap_truyen, quy_trinh};
use serde_json::{Value, json};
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

fn shot(ma: &str, chuong: &str, nguoi: &str, nv: &[&str]) -> Value {
    json!({"ma_shot": ma, "chuong": chuong, "loai": "anh", "thoi_luong": 2.0, "chuyen_dong": "tinh",
        "loi_dan": "Ta mở cửa hàng rồi.", "phu_de": "Ta mở cửa hàng rồi.", "nguoi_noi": nguoi,
        "loai_loi": if nguoi.is_empty() { "dan" } else { "thoai" },
        "dien_anh": {"canh": 1, "co_canh": "MCU", "goc_may": "ngang_mat", "tieu_cu_mm": 50, "chuyen_dong_may": "tinh",
            "bo_cuc": "mot_phan_ba", "anh_sang": "tu_nhien", "nhiet_mau_k": 5600, "do_sau_truong_anh": "vua",
            "chuyen_canh": "cat", "huong_truc": "trai_sang_phai", "thoi_gian": "ngay", "boi_canh": "Cửa hàng thú cưng",
            "nhan_vat": nv, "dao_cu": [], "dien_xuat": "nói với khách", "cam_xuc": "tự tin",
            "ly_do_nghe_thuat": "cận để thấy miệng", "muc_dich_ke_chuyen": "giới thiệu chủ quán"}})
}

#[test]
fn khau_hinh_theo_loi_thoai_vao_animatic() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    let mut cfg = CauHinh::nap(goc).unwrap();
    cfg.chung["phim3d"] = json!({"rong": 192, "cao": 108, "mau": 1});
    cfg.chung["media"]["fps"] = json!(8);
    if let Ok(r) = std::env::var("NOVELSTUDIO_TEST_RHUBARB") {
        cfg.chung["media"]["rhubarb"] = json!(r);
    }
    let da = du_an::tao_du_an(&cfg, "NV970", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let docx = cfg.goc.join("NV970.docx");
    mau::ghi_docx_mau(&docx).unwrap();
    nhap_truyen::nhap(&da, &docx).unwrap();
    mau::ghi_quyen_truyen_mau(&da).unwrap();
    for b in ["bible", "nhan_vat", "kich_ban"] {
        quy_trinh::chay_buoc(&cfg, &da, b).unwrap();
    }
    let ten: Vec<String> = da.chuong_nguon().into_iter().take(1).collect();
    let mut dan_co_nguoi_noi = shot("C01S04", &ten[0], "Tô Bình", &["Tô Bình"]);
    dan_co_nguoi_noi["loai_loi"] = json!("dan");
    let kb = json!({"tap": "tap01", "nguon_tao": "claude", "shots": [
        shot("C01S01", &ten[0], "Tô Bình", &["Tô Bình", "Lão Hắc"]),
        // Người dẫn truyện: không có trong shot -> không gắn khẩu hình.
        shot("C01S02", &ten[0], "Người dẫn", &["Tô Bình"]),
        shot("C01S03", &ten[0], "", &["Tô Bình"]),
        // Lời dẫn ngôi thứ nhất (có người nói nhưng là lời dẫn): không mấp máy miệng.
        dan_co_nguoi_noi,
    ]});
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb).unwrap();

    // Chưa có lời đọc: báo rõ.
    if khau_hinh::tim_rhubarb(&cfg).is_none() {
        eprintln!("BỎ QUA: máy test không có Rhubarb (đặt NOVELSTUDIO_TEST_RHUBARB)");
        return;
    }
    let loi = khau_hinh::tao(&cfg, &da, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("bước 6"), "{loi}");

    quy_trinh::chay_buoc(&cfg, &da, "hinh").unwrap();
    quy_trinh::chay_buoc(&cfg, &da, "long_tieng").unwrap();
    // Lời đọc giả lập có thể im lặng: thay bằng âm có nhịp như tiếng nói để Rhubarb ra nhiều hình miệng.
    let lt = doc_json(&da.p(quy_trinh::CAC_BUOC[5].moc).unwrap()).unwrap();
    let giong = da.p(lt["loi_doc"].as_str().unwrap()).unwrap();
    let tam = goc.join("giong_tam.wav");
    let cc = CongCu::tim(&cfg).unwrap();
    cc.ff(
        &[
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "aevalsrc='0.6*sin(2*PI*180*t)*sin(2*PI*3*t)*(1+0.5*sin(2*PI*900*t))':s=48000:d=8"
                .into(),
            tam.to_string_lossy().into_owned(),
        ],
        None,
    )
    .unwrap();
    let duoi = giong.extension().unwrap().to_string_lossy().into_owned();
    let tam2 = goc.join(format!("giong_moi.{duoi}"));
    cc.ff(
        &[
            "-i".into(),
            tam.to_string_lossy().into_owned(),
            tam2.to_string_lossy().into_owned(),
        ],
        None,
    )
    .unwrap();
    std::fs::copy(&tam2, &giong).unwrap();

    let mut tien_do = vec![];
    let kq = khau_hinh::tao(&cfg, &da, &mut |s| tien_do.push(s)).unwrap();
    assert_eq!(kq["so_shot_thoai"], 1, "{kq}");
    assert_eq!(kq["so_shot_moi"], 1, "{kq}");
    let v = doc_json(&da.p(&khau_hinh::rel_shot("C01S01")).unwrap()).unwrap();
    let cues = v["khau_hinh"].as_array().unwrap();
    assert!(cues.len() >= 3, "{v}");
    assert!(cues.iter().any(|c| c["hinh"] != "X"), "{v}");
    assert_eq!(v["nguoi_noi"], "Tô Bình");
    // Chạy lại, âm thanh không đổi: dùng lại.
    let kq2 = khau_hinh::tao(&cfg, &da, &mut |_| {}).unwrap();
    assert_eq!(kq2["so_shot_moi"], 0, "{kq2}");

    let kh = dung_3d::ke_hoach(&cfg, &da).unwrap();
    let khoi = kh["shots"][0]["khoi"].as_array().unwrap();
    let tb = khoi.iter().find(|k| k["ten"] == "Tô Bình").unwrap();
    let ds = tb["khau_hinh"].as_array().unwrap();
    assert!(!ds.is_empty(), "{tb}");
    assert!(ds.iter().all(|c| c["khung"].as_u64().unwrap() <= 16));
    assert!(khoi.iter().find(|k| k["ten"] == "Lão Hắc").unwrap()["khau_hinh"].is_null());
    for s in [1, 2, 3] {
        assert!(
            kh["shots"][s]["khoi"]
                .as_array()
                .unwrap()
                .iter()
                .all(|k| k["khau_hinh"].is_null())
        );
    }

    // Lời thoại đổi sau khi làm khẩu hình: animatic không dùng khẩu hình cũ nữa.
    let mut kb2 = kb.clone();
    kb2["shots"][0]["loi_dan"] = json!("Hôm nay đóng cửa.");
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb2).unwrap();
    let kh2 = dung_3d::ke_hoach(&cfg, &da).unwrap();
    assert!(
        kh2["shots"][0]["khoi"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["khau_hinh"].is_null()),
        "khẩu hình cũ không được dùng khi lời đã đổi"
    );
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb).unwrap();

    if hang_phim::tim_blender(&cfg).is_none() {
        eprintln!("BỎ QUA phần render: máy test không có Blender");
        return;
    }
    dung_3d::dung(&cfg, &da, &mut |_| {}).unwrap();
    let ket = doc_json(&da.p(dung_3d::REL_KET_QUA).unwrap()).unwrap();
    let s = &ket["shots"][0];
    assert_eq!(s["khau_hinh"], json!(["Tô Bình"]), "{s}");
    assert_eq!(s["thiet_bi"], "CPU", "{s}");
    assert_eq!(ket["shots"][1]["khau_hinh"], json!([]));
    if let Ok(g) = std::env::var("NS_TEST_GIU_ANIMATIC") {
        std::fs::copy(
            da.p(s["clip"].as_str().unwrap()).unwrap(),
            Path::new(&g).join("khau_hinh.mp4"),
        )
        .unwrap();
    }
}
