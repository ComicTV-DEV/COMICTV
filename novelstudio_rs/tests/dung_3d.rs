//! Bộ nối Blender: kế hoạch cảnh từ shot + Bible, render animatic thật khi máy có Blender, ghép vào bước
//! Dựng phim (wf7.dung_3d), nhãn giả lập + cổng xuất bản, phát hiện animatic cũ khi kịch bản đổi.
//! Máy không có Blender: phần render tự bỏ qua (in ra), phần kế hoạch vẫn kiểm.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::du_an::DuAn;
use novelstudio::dung_phim::CongCu;
use novelstudio::tien_ich::{doc_json, ghi_json_nguyen_tu};
use novelstudio::{du_an, dung_3d, hang_phim, mau, nhap_truyen, quy_trinh};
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

fn du_an_mau(cfg: &CauHinh, ma: &str) -> DuAn {
    let da = du_an::tao_du_an(cfg, ma, mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let docx = cfg.goc.join(format!("{ma}.docx"));
    mau::ghi_docx_mau(&docx).unwrap();
    nhap_truyen::nhap(&da, &docx).unwrap();
    mau::ghi_quyen_truyen_mau(&da).unwrap();
    da
}

#[allow(clippy::too_many_arguments)]
fn shot(
    ma: &str,
    chuong: &str,
    co: &str,
    goc: &str,
    f: u64,
    cd: &str,
    sang: &str,
    nv: &[&str],
) -> Value {
    json!({"ma_shot": ma, "chuong": chuong, "loai": "anh", "thoi_luong": 1.0, "chuyen_dong": "tinh",
        "loi_dan": "Cửa hàng mở cửa.", "phu_de": "Cửa hàng mở cửa.", "nguoi_noi": "",
        "dien_anh": {"canh": 1, "co_canh": co, "goc_may": goc, "tieu_cu_mm": f, "chuyen_dong_may": cd,
            "bo_cuc": "mot_phan_ba", "anh_sang": sang, "nhiet_mau_k": 4300, "do_sau_truong_anh": "nong",
            "chuyen_canh": "cat", "huong_truc": "trai_sang_phai", "thoi_gian": "hoang_hon", "boi_canh": "Cửa hàng thú cưng",
            "nhan_vat": nv, "dao_cu": ["quầy gỗ"], "dien_xuat": "đứng sau quầy, mắt dõi ra cửa", "cam_xuc": "chờ đợi",
            "ly_do_nghe_thuat": "toàn cảnh thiết lập cửa hàng trước khi vào nhân vật",
            "muc_dich_ke_chuyen": "khán giả biết nơi câu chuyện bắt đầu và ai làm chủ"}})
}

#[test]
fn ke_hoach_render_blender_va_ghep_vao_dung_phim() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    let mut cfg = CauHinh::nap(goc).unwrap();
    // Animatic nhỏ cho test: 192x108, 8 khung/giây, 1 mẫu.
    cfg.chung["phim3d"] = json!({"rong": 192, "cao": 108, "mau": 1});
    // Xem bằng mắt: NS_TEST_GIU_ANIMATIC=<thư mục> chép khung giữa ra ngoài, NS_TEST_RONG tăng độ phân giải.
    let giu = std::env::var("NS_TEST_GIU_ANIMATIC").ok();
    if let Some(r) = std::env::var("NS_TEST_RONG")
        .ok()
        .and_then(|r| r.parse::<u64>().ok())
    {
        cfg.chung["phim3d"] = json!({"rong": r, "cao": r * 9 / 16, "mau": 8});
    }
    cfg.chung["media"]["fps"] = json!(8);
    cfg.chung["phim"] =
        json!({"nhan_vat": {"Tô Bình": {"chieu_cao_cm": 175, "mau_nhan_dang": "#3366cc"}}});
    let da = du_an_mau(&cfg, "NV960");
    for b in ["bible", "nhan_vat", "kich_ban"] {
        quy_trinh::chay_buoc(&cfg, &da, b).unwrap();
    }
    let ten: Vec<String> = da.chuong_nguon().into_iter().take(1).collect();
    let vb = json!({"loai": "visual_bible", "nguon_tao": "claude",
        "nhan_vat": [{"id": "nv_01", "ten": "Tô Bình", "ngoai_hinh": "thiếu niên tóc đen", "trang_phuc": "áo trắng"},
                     {"id": "nv_02", "ten": "Lão Hắc", "ngoai_hinh": "chó đen", "trang_phuc": ""}],
        "boi_canh": [{"ten": "Cửa hàng thú cưng", "mo_ta": "nhỏ, ấm"}], "dao_cu": [{"ten": "quầy gỗ"}]});
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[1].moc).unwrap(), &vb).unwrap();
    quy_trinh::chay_buoc(&cfg, &da, "nhan_vat").unwrap();
    let kb = json!({"tap": "tap01", "nguon_tao": "claude", "shots": [
        shot("C01S01", &ten[0], "WS", "cao", 24, "dolly_vao", "tu_nhien", &["Tô Bình", "Lão Hắc"]),
        shot("C01S02", &ten[0], "OTS", "ngang_mat", 85, "vong_quanh", "low_key", &["Tô Bình", "Lão Hắc"]),
    ]});
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb).unwrap();

    // Kế hoạch: không cần Blender; chiều cao + màu nhân vật lấy từ Character Bible (người chốt).
    let kh = dung_3d::ke_hoach(&cfg, &da).unwrap();
    assert_eq!(kh["shots"].as_array().unwrap().len(), 2);
    let s1 = &kh["shots"][0];
    assert_eq!(s1["so_khung"], 8);
    let tb = s1["khoi"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["ten"] == "Tô Bình")
        .unwrap();
    assert_eq!(tb["cao_m"], 1.75);
    assert_eq!(tb["trong_bible"], true);
    assert!(
        s1["khoi"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["ten"] == "quầy gỗ")
    );
    assert_eq!(
        kh["shots"][1]["camera"]["khoa"].as_array().unwrap().len(),
        5,
        "vòng quanh = 5 khóa"
    );

    let Some((_, ver)) = hang_phim::tim_blender(&cfg) else {
        eprintln!("BỎ QUA phần render: máy test không có Blender");
        return;
    };
    eprintln!("render bằng {ver}");
    let mut tien_do = vec![];
    let kq = dung_3d::dung(&cfg, &da, &mut |s| tien_do.push(s)).unwrap();
    assert_eq!(tien_do.len(), 2, "{tien_do:?}");
    assert_eq!(kq["so_shot_render"], 2);
    assert_eq!(kq["so_shot"], 2, "{kq}");
    let cc = CongCu::tim(&cfg).unwrap();
    for c in kq["clip"].as_array().unwrap() {
        let p = da.p(c.as_str().unwrap()).unwrap();
        let tt = cc.thong_tin(&p).unwrap();
        let k = dung_3d::khung_render(&cfg);
        assert_eq!((tt.rong, tt.cao), (Some(k.rong), Some(k.cao)), "{c}");
        assert!((tt.thoi_luong - 1.0).abs() < 0.2, "{c}: {}", tt.thoi_luong);
    }
    let ket = doc_json(&da.p(dung_3d::REL_KET_QUA).unwrap()).unwrap();
    if let Some(g) = &giu {
        for s in ket["shots"].as_array().unwrap() {
            let k = s["khung_giua"].as_str().unwrap();
            std::fs::copy(
                da.p(k).unwrap(),
                Path::new(g).join(Path::new(k).file_name().unwrap()),
            )
            .unwrap();
        }
    }
    assert_eq!(ket["nguon_tao"], dung_3d::NGUON);
    let khung = da
        .p(ket["shots"][0]["khung_giua"].as_str().unwrap())
        .unwrap();
    assert!(
        std::fs::metadata(&khung).unwrap().len() > 500,
        "khung giữa phải là ảnh thật"
    );
    let bt = hang_phim::bang_tien_do(&cfg, &da, false);
    let layout = bt["cong_doan"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["ma"] == "layout")
        .unwrap();
    assert_eq!(layout["trang_thai"], "mot_phan", "{layout}");

    // Ghép vào Dựng phim: shot dùng clip animatic, video bị gắn nhãn giả lập (cổng xuất bản chặn).
    cfg.chung["wf7"]["dung_3d"] = json!(true);
    for b in ["hinh", "long_tieng", "dung_phim"] {
        quy_trinh::chay_buoc(&cfg, &da, b).unwrap();
    }
    let tl = doc_json(&da.p("12_dung_phim_va_render/tap01_timeline.json").unwrap()).unwrap();
    for s in tl["shots"].as_array().unwrap() {
        assert_eq!(s["loai"], "video", "{s}");
        assert!(
            s["nguon"].as_str().unwrap().starts_with(dung_3d::THU_MUC),
            "{s}"
        );
    }
    assert_eq!(tl["nguon_tao"], "gia_lap");
    assert_eq!(tl["nguon_thanh_phan"]["dung_3d"], dung_3d::NGUON);

    // Kịch bản đổi sau khi render -> animatic cũ bị phát hiện, không lặng lẽ dùng.
    let mut kb2 = kb.clone();
    kb2["shots"][0]["dien_anh"]["tieu_cu_mm"] = json!(18);
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb2).unwrap();
    let loi = dung_3d::clip_neu_bat(&cfg, &da).unwrap_err().to_string();
    assert!(loi.contains("C01S01") && loi.contains("dung-3d"), "{loi}");
    // Dựng lại: chỉ render shot đã đổi, shot còn lại giữ nguyên.
    let kq = dung_3d::dung(&cfg, &da, &mut |_| {}).unwrap();
    assert_eq!(kq["so_shot_render"], 1, "{kq}");
    assert_eq!(dung_3d::clip_neu_bat(&cfg, &da).unwrap().unwrap().len(), 2);
}
