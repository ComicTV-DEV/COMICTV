//! Lớp hãng phim (0 đồng, không mạng): 7 Bible, QA từng shot, duyệt shot của người, cổng bản dựng cuối,
//! Style DNA văn học. Dùng truyện mẫu 3 chương; kịch bản "thật" được ghi tay để không cần Claude.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::{doc_json, ghi_json_nguyen_tu};
use novelstudio::{bible_phim, du_an, hang_phim, hoi_dong, mau, nhap_truyen, qa_phim, quy_trinh};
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

fn shot(ma: &str, chuong: &str, canh: u64, co: &str, goc: &str, nv: &[&str], nguoi: &str) -> Value {
    json!({"ma_shot": ma, "chuong": chuong, "loai": "anh", "thoi_luong": 3.0, "chuyen_dong": "zoom_in",
        "loi_dan": "Cửa hàng mở cửa.", "phu_de": "Cửa hàng mở cửa.", "nguoi_noi": nguoi,
        "dien_anh": {"canh": canh, "co_canh": co, "goc_may": goc, "tieu_cu_mm": 35, "chuyen_dong_may": "dolly_vao",
            "bo_cuc": "mot_phan_ba", "anh_sang": "tu_nhien", "nhiet_mau_k": 5600, "do_sau_truong_anh": "vua",
            "chuyen_canh": "cat", "huong_truc": "trai_sang_phai", "thoi_gian": "ngay", "boi_canh": "Cửa hàng thú cưng",
            "nhan_vat": nv, "dao_cu": [], "dien_xuat": "đứng sau quầy, mắt dõi ra cửa", "cam_xuc": "chờ đợi",
            "ly_do_nghe_thuat": "toàn cảnh thiết lập cửa hàng trước khi vào nhân vật",
            "muc_dich_ke_chuyen": "khán giả biết nơi câu chuyện bắt đầu và ai làm chủ"}})
}

#[test]
fn bible_qa_duyet_shot_va_cong_ban_dung_cuoi() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an_mau(&cfg, "NV950");

    // Kịch bản giả lập: mọi shot có khối điện ảnh giả lập -> QA chặn (P1), không ai duyệt được.
    quy_trinh::chay_buoc(&cfg, &da, "bible").unwrap();
    quy_trinh::chay_buoc(&cfg, &da, "kich_ban").unwrap();
    let qa = qa_phim::danh_gia(&cfg, &da).unwrap();
    assert!(qa["so_shot"].as_u64().unwrap() > 0);
    assert_eq!(qa["dem"]["loi"], qa["so_shot"], "{}", qa["dem"]);
    assert_eq!(qa["tat_ca_da_duyet"], false);
    let kq = qa_phim::duyet(&cfg, &da, &["tat_ca".into()], "Chu Du An", "").unwrap();
    assert!(kq["da_duyet"].as_array().unwrap().is_empty(), "{kq}");

    // Visual Bible "thật" + kịch bản có quyết định của đạo diễn (ghi tay, thay cho Claude).
    let ten: Vec<String> = da.chuong_nguon().into_iter().take(3).collect();
    let vb = json!({"loai": "visual_bible", "nguon_tao": "claude",
        "nhan_vat": [{"id": "nv_01", "ten": "Tô Bình", "ngoai_hinh": "thiếu niên tóc đen", "trang_phuc": "áo trắng"}],
        "boi_canh": [{"ten": "Cửa hàng thú cưng", "mo_ta": "nhỏ, ấm"}], "dao_cu": []});
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[1].moc).unwrap(), &vb).unwrap();
    let kb = json!({"tap": "tap01", "nguon_tao": "claude", "shots": [
        shot("C01S01", &ten[0], 1, "WS", "ngang_mat", &["Tô Bình"], ""),
        // Jump cut với shot trước (MS sau WS là khác 2 bậc: không lỗi); shot 3 là MCU ngay sau MS: lỗi.
        shot("C01S02", &ten[0], 1, "MS", "ngang_mat", &["Tô Bình"], "Tô Bình"),
        shot("C01S03", &ten[0], 1, "MCU", "ngang_mat", &["Tô Bình"], "Tô Bình"),
    ]});
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb).unwrap();

    // 7 Bible ghi đủ, có mục lục kèm mã băm; Character Bible lấy từ Visual Bible.
    let ml = bible_phim::ghi(&cfg, &da).unwrap();
    assert_eq!(ml["bible"].as_array().unwrap().len(), 7);
    let nv = doc_json(
        &da.p(&format!("{}/nhan_vat.json", bible_phim::THU_MUC))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(nv["nhan_vat"][0]["ngoai_hinh_chuan"], "thiếu niên tóc đen");
    assert!(
        nv["nhan_vat"][0]["can_bo_sung"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "chieu_cao_dau")
    );

    let qa = qa_phim::ghi_bao_cao(&cfg, &da).unwrap();
    assert_eq!(qa["so_shot"], 3);
    assert!(da.p(qa_phim::REL_BAO_CAO).unwrap().exists());
    let bc = doc_json(&da.p(qa_phim::REL_BAO_CAO).unwrap()).unwrap();
    let tt = |i: usize| bc["shots"][i]["trang_thai"].as_str().unwrap().to_string();
    assert_eq!(tt(0), "cho_duyet", "{}", bc["shots"][0]);
    assert_eq!(tt(1), "cho_duyet", "{}", bc["shots"][1]);
    // Shot 3 chỉ có lỗi P2 (jump cut) -> bố cục 8.5 vẫn >= 7: chờ duyệt, nhưng lỗi vẫn được ghi kèm bằng chứng.
    let l3 = bc["shots"][2]["loi"].as_array().unwrap();
    assert!(
        l3.iter()
            .any(|x| x["mo_ta"].as_str().unwrap().contains("jump cut")),
        "{l3:?}"
    );
    assert!(
        l3.iter()
            .all(|x| x["bang_chung"].is_object() && x["de_xuat_sua"].is_string())
    );

    // AI không được duyệt; người duyệt được; shot đổi thì phê duyệt hết hiệu lực.
    assert!(qa_phim::duyet(&cfg, &da, &["C01S01".into()], "Claude", "").is_err());
    let kq = qa_phim::duyet(
        &cfg,
        &da,
        &["tat_ca".into(), "C09S99".into()],
        "Chu Du An",
        "đã xem",
    )
    .unwrap();
    assert_eq!(kq["da_duyet"].as_array().unwrap().len(), 3, "{kq}");
    assert_eq!(kq["tu_choi"][0]["ma_shot"], "C09S99");
    let qa = qa_phim::danh_gia(&cfg, &da).unwrap();
    assert_eq!(qa["tat_ca_da_duyet"], true, "{}", qa["dem"]);
    let mut kb2 = kb.clone();
    kb2["shots"][1]["dien_anh"]["tieu_cu_mm"] = json!(50);
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb2).unwrap();
    let qa = qa_phim::danh_gia(&cfg, &da).unwrap();
    assert_eq!(qa["shots"][1]["trang_thai"], "het_han_duyet");
    assert_eq!(qa["tat_ca_da_duyet"], false);
    // Đổi mục Bible của nhân vật trong shot (ngoại hình chuẩn) cũng làm hết hiệu lực.
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb).unwrap();
    let mut vb2 = vb.clone();
    vb2["nhan_vat"][0]["ngoai_hinh"] = json!("thiếu niên tóc bạc");
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[1].moc).unwrap(), &vb2).unwrap();
    let qa = qa_phim::danh_gia(&cfg, &da).unwrap();
    assert_eq!(qa["dem"]["het_han_duyet"], 3, "{}", qa["dem"]);

    // Bảng hãng phim đọc đúng trạng thái công đoạn.
    let bt = hang_phim::bang_tien_do(&cfg, &da, false);
    let sb = bt["cong_doan"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["ma"] == "storyboard")
        .unwrap();
    assert_eq!(sb["trang_thai"], "mot_phan", "{sb}");
    assert_eq!(
        hang_phim::mo_hinh()["hoi_dong_san_xuat"]
            .as_array()
            .unwrap()
            .len(),
        31
    );
}

#[test]
fn style_dna_va_do_lech_ban_bien_tap() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an_mau(&cfg, "NV951");
    let pv = hoi_dong::PhamVi::tao(&da, Some(1), Some(3), false).unwrap();
    let v = hoi_dong::van_phong_pham_vi(&da, pv).unwrap();
    let ch = v["chuong"].as_array().unwrap();
    assert_eq!(ch.len(), 3);
    assert!(
        ch[0]["style_dna"]["nhip_cau"]["tu_moi_cau"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    assert!(ch[0]["do_lech_ban_bien_tap"].is_null(), "chưa viết lại");
    // Viết lại giả lập (chỉ chuẩn hóa khoảng trắng): có báo cáo độ lệch cho từng chương, không lệch nặng.
    hoi_dong::chay(&cfg, &da, "phan_tich", pv, &mut |_| {}).unwrap();
    hoi_dong::chay(&cfg, &da, "phan_bien", pv, &mut |_| {}).unwrap();
    hoi_dong::chay(&cfg, &da, "viet_lai", pv, &mut |_| {}).unwrap();
    let v = hoi_dong::van_phong_pham_vi(&da, pv).unwrap();
    for c in v["chuong"].as_array().unwrap() {
        let l = &c["do_lech_ban_bien_tap"];
        assert_eq!(l["co_loi_nang"], false, "{l}");
        assert!(l["diem_tu_nhien_may"].as_f64().unwrap() >= 9.0, "{l}");
    }
    let ten = &da.chuong_nguon()[0];
    let tep = da
        .p(&format!(
            "02_danh_gia_truyen/van_phong/{}.json",
            ten.trim_end_matches(".txt")
        ))
        .unwrap();
    assert!(tep.exists(), "viết lại phải ghi báo cáo văn phong");
}
