//! Hội đồng thẩm định: giả lập 0 đồng khi cổng đóng; khi cổng mở thì gọi một máy chủ Claude GIẢ trên
//! 127.0.0.1 (không mạng, 0 đồng). Kiểm: đủ 23 lần gọi cho 1 lô 3 chương, chặn từ đầu khi vượt ngân sách,
//! chạy lại không gửi thêm, trích dẫn được đối chiếu, giả lập không đè kết quả thật, hồ sơ tiền kỳ đủ tệp,
//! tiểu thuyết đã biên tập nhập lại được làm dự án mới, khóa không lọt vào file nào.
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::hoi_dong::{self, PhamVi};
use novelstudio::tien_ich::doc_json;
use novelstudio::{du_an, mau, nhap_truyen};
use regex::Regex;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "sk-ant-test-HOI-DONG-987654";

/// (tên chương, chữ) trong nội dung gửi đi.
fn cac_chuong(nd: &str) -> Vec<(String, String)> {
    let re = Regex::new(r"=== Chương(?: gốc)? \((.+?)\) ===\n").unwrap();
    let vt: Vec<_> = re
        .captures_iter(nd)
        .map(|c| (c.get(0).unwrap().end(), c[1].to_string()))
        .collect();
    vt.iter()
        .enumerate()
        .map(|(i, (bd, ten))| {
            let kt = vt
                .get(i + 1)
                .map_or(nd.len(), |x| nd[..x.0].rfind("\n===").unwrap_or(x.0));
            (ten.clone(), nd[*bd..kt].trim().to_string())
        })
        .collect()
}

/// Một câu có thật trong chương (câu thứ i).
fn cau(vb: &str, i: usize) -> String {
    let ds: Vec<&str> = vb
        .split(['.', '\n'])
        .map(str::trim)
        .filter(|c| c.chars().count() > 20)
        .collect();
    ds[i % ds.len()].to_string()
}

fn tra_loi(rq: &Value) -> Value {
    let ht = rq["system"].as_str().unwrap_or("");
    let nd = rq["messages"][0]["content"].as_str().unwrap_or("");
    let ch = cac_chuong(nd);
    let du_lieu = if ht.contains("tiền kỳ") {
        json!({"tom_tat": "Hà Mai thấy đèn tắt.", "nhan_vat": [
            {"ten": "Hà Phong", "vai_tro": "người gác đèn", "tuoi": "khoảng 70", "ngoai_hinh": "tóc bạc", "trang_phuc": "áo len", "tinh_cach": "trầm",
             "tam_ly": "cô đơn", "dong_co": "giữ đèn", "qua_khu": "gác đèn 40 năm", "quan_he": "ông của Hà Mai", "thay_doi_trong_chuong": "lo lắng", "so_lan_nhac": 3},
            {"ten": "Hà Mai", "vai_tro": "cháu", "tuoi": if nd.contains("Chương 3") { "13" } else { "12" }, "ngoai_hinh": "", "trang_phuc": "", "tinh_cach": "tò mò",
             "tam_ly": "", "dong_co": "", "qua_khu": "", "quan_he": "", "thay_doi_trong_chuong": "", "so_lan_nhac": 2}],
            "boi_canh": [{"ten": "Hải đăng", "mo_ta": "tháp cũ trên mỏm đá", "kien_truc": "tháp đá tròn", "thoi_diem": "đêm"}],
            "dao_cu": [{"ten": "Lồng kính", "loai": "vat_pham", "mo_ta": "nhỏ, lạnh", "chu_so_huu": ""}, {"ten": "Đèn bão", "loai": "vat_pham", "mo_ta": "", "chu_so_huu": "Hà Phong"}],
            "thoi_dai": "hiện đại", "quy_luat_the_gioi": ["ngọn đèn chỉ sáng khi có người canh bằng cả tấm lòng"],
            "su_kien": [{"thu_tu": 1, "mo_ta": "đèn tắt", "nhan_vat": ["Hà Mai"], "dia_diem": "Hải đăng"}],
            "phan_canh": [{"so": 1, "dia_diem": "Hải đăng", "thoi_gian": "đêm", "nhan_vat": ["Hà Mai", "Hà Phong"], "tom_tat": "đèn tắt",
                "cam_xuc": "hồi hộp", "nhip_do": "vua", "tiem_nang_dien_anh": "cao"}]})
    } else if ht.contains("Trọng tâm của bạn") {
        let (ten, vb) = &ch[0];
        json!({"nhan_xet": "Mở đầu có không khí.", "diem_manh": ["hình ảnh hải đăng"], "van_de": [
            {"muc_do": "P2", "loai": "thieu_chieu_sau", "chuong": ten, "trich_dan": cau(vb, 0), "mo_ta": "thiếu nội tâm", "de_xuat_sua": "thêm suy nghĩ của Hà Mai"},
            {"muc_do": "P3", "loai": "van_phong", "chuong": ten, "trich_dan": "câu này không hề có trong truyện", "mo_ta": "x", "de_xuat_sua": "y"}],
            "co_hoi_nang_cap": [{"chuong": ten, "mo_ta": "cảnh đèn tắt quay chậm", "tac_dong": "cao"}]})
    } else if ht.contains("chủ tọa") {
        let (ten, vb) = &ch[0];
        json!({"tranh_luan": [{"chu_de": "nhịp mở đầu", "quan_diem": [{"chuyen_gia": "bien_kich", "y_kien": "nhanh hơn"}, {"chuyen_gia": "van_hoc", "y_kien": "giữ chậm"}], "ket_luan": "giữ chậm nhưng thêm móc câu"}],
            "van_de_chot": [{"muc_do": "P2", "loai": "thieu_chieu_sau", "chuong": ten, "trich_dan": cau(vb, 0), "mo_ta": "thiếu nội tâm", "de_xuat_sua": "thêm suy nghĩ", "chuyen_gia": ["van_hoc", "tam_ly"]}],
            "phuong_an": {"tinh_than_cot_loi": ["tình ông cháu", "ngọn đèn và lời hẹn với biển"], "nang_cap": ["nội tâm Hà Mai"], "cat_bo": []},
            "chi_dan_viet_lai": ch.iter().map(|(t, _)| json!({"chuong": t, "chi_dan": "thêm nội tâm, giữ sự kiện"})).collect::<Vec<_>>(),
            "huong_viet_lai": [
                {"ma": "giu_cham", "ten": "Giữ nhịp chậm", "mo_ta": "giữ không khí, thêm nội tâm", "thay_doi_chinh": ["thêm nội tâm Hà Mai"], "uu_diem": "sát nguyên tác", "rui_ro": "chậm", "muc_do_thay_doi": "it", "de_xuat": true},
                {"ma": "dien_anh", "ten": "Nhịp phim", "mo_ta": "cắt nhanh, móc câu", "thay_doi_chinh": ["móc cuối chương"], "uu_diem": "cuốn", "rui_ro": "xa nguyên tác", "muc_do_thay_doi": "nhieu", "de_xuat": false},
                {"ma": "cam_xuc", "ten": "Đẩy cảm xúc", "mo_ta": "tình ông cháu", "thay_doi_chinh": ["cảnh hồi tưởng"], "uu_diem": "cảm động", "rui_ro": "dài", "muc_do_thay_doi": "vua", "de_xuat": false}]})
    } else if ht.contains("nhà văn kiêm biên tập viên") {
        let (_, vb) = ch.last().unwrap();
        json!({"van_ban": format!("{vb}\nHà Mai nín thở, tim đập dồn như sóng vỗ chân tháp."), "thay_doi": [{"loai": "cam_xuc", "mo_ta": "thêm nội tâm", "ly_do": "hội đồng"}]})
    } else if ht.contains("giám khảo") {
        let diem = if ht.contains("biên tập viên trưởng") {
            9.8
        } else {
            9.6
        };
        let tc: Vec<Value> = novelstudio::cham_diem::TIEU_CHI.iter().enumerate().map(|(i, t)| {
            let (ten, vb) = &ch[i % ch.len()];
            json!({"ma": t.ma, "diem": diem, "nhan_xet": "tốt", "bang_chung": [{"trich_dan": cau(vb, 0), "chuong": ten}, {"trich_dan": cau(vb, 1), "chuong": ten}], "loi": []})
        }).collect();
        json!({"nhan_xet_chung": "Chặt chẽ.", "tieu_chi": tc})
    } else {
        json!({"loi": format!("máy giả không biết lời nhắc: {}", &ht[..ht.len().min(80)])})
    };
    json!({"id": "msg_gia", "type": "message", "role": "assistant", "model": rq["model"], "stop_reason": "end_turn",
        "content": [{"type": "text", "text": du_lieu.to_string()}], "usage": {"input_tokens": 1200, "output_tokens": 300}})
}

fn bat_may_gia() -> (Arc<Mutex<Vec<Value>>>, String) {
    let nghe = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", nghe.local_addr().unwrap().port());
    let yc = Arc::new(Mutex::new(vec![]));
    let y = yc.clone();
    std::thread::spawn(move || {
        for s in nghe.incoming().flatten() {
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut dai = 0usize;
            loop {
                let mut d = String::new();
                if r.read_line(&mut d).unwrap_or(0) == 0 || d == "\r\n" {
                    break;
                }
                if let Some(v) = d.to_lowercase().strip_prefix("content-length:") {
                    dai = v.trim().parse().unwrap_or(0);
                }
            }
            let mut than = vec![0; dai];
            r.read_exact(&mut than).unwrap();
            let rq: Value = serde_json::from_slice(&than).unwrap_or(Value::Null);
            y.lock().unwrap().push(rq.clone());
            let tl = tra_loi(&rq).to_string();
            let mut w = s;
            let _ = write!(
                w,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\nrequest-id: req_gia\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{tl}",
                tl.len()
            );
        }
    });
    (yc, url)
}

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

fn doc(da: &DuAn, rel: &str) -> Value {
    doc_json(&da.p(rel).unwrap()).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn chua_khoa(thu_muc: &Path) -> Vec<String> {
    let mut ds = vec![];
    for e in std::fs::read_dir(thu_muc).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            ds.extend(chua_khoa(&p));
        } else if std::fs::read(&p)
            .unwrap()
            .windows(KHOA.len())
            .any(|w| w == KHOA.as_bytes())
        {
            ds.push(p.display().to_string());
        }
    }
    ds
}

#[test]
fn hoi_dong_gia_lap_roi_chay_that_qua_cong() {
    let (yc, url) = bat_may_gia();
    // SAFETY: test duy nhất trong file, đặt biến trước khi có luồng gọi API.
    unsafe {
        std::env::set_var("NOVELSTUDIO_ANTHROPIC_URL", &url);
        std::env::set_var("ANTHROPIC_API_KEY", KHOA);
        std::env::set_var("NOVELSTUDIO_BI_MAT", "/khong/ton/tai.env");
    }
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    let cfg = CauHinh::nap(goc).unwrap();
    let a = du_an_mau(&cfg, "NV951");
    let pv = PhamVi::tao(&a, None, None, false).unwrap();
    assert_eq!((pv.tu, pv.den), (1, 3));
    assert!(PhamVi::tao(&a, Some(3), Some(2), false).is_err());

    // 1. Cổng đóng: cả quy trình giả lập, 0 lần gửi, không bao giờ "đạt".
    let mut tien_do = vec![];
    let kq = hoi_dong::chay(&cfg, &a, "tat_ca", pv, &mut |s| tien_do.push(s)).unwrap();
    assert_eq!(kq["che_do"], "gia_lap");
    assert!(yc.lock().unwrap().is_empty());
    assert!(tien_do.iter().any(|s| s.contains("0 đồng")), "{tien_do:?}");
    let lo = "C00001-00003";
    assert_eq!(
        doc(
            &a,
            &format!("02_danh_gia_truyen/hoi_dong/{lo}/chu_toa.json")
        )["nguon_tao"],
        "gia_lap"
    );
    let cham = doc(&a, &format!("02_danh_gia_truyen/cham_diem/{lo}.json"));
    assert!(
        cham["goc"]["diem_tong"].is_null(),
        "giả lập không cho điểm tổng"
    );
    assert_eq!(cham["goc"]["dat_muc_tieu"], false);
    assert!(
        cham["bien_tap"].is_object(),
        "bản biên tập giả lập vẫn được đo máy"
    );
    for t in [
        "character_bible",
        "world_bible",
        "prop_bible",
        "location_bible",
        "timeline",
        "scene_breakdown",
        "mau_thuan",
    ] {
        doc(&a, &format!("03_so_tay_the_gioi/ho_so_tien_ky/{t}.json"));
    }
    let nv = doc(&a, "03_so_tay_the_gioi/ho_so_tien_ky/character_bible.json");
    assert!(
        nv["nhan_vat"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["ten"] == "Hà Mai"),
        "{nv}"
    );
    let ut = hoi_dong::uoc_tinh(&cfg, &a, pv, "tat_ca", true);
    assert_eq!(
        ut["so_lan_goi"], 23,
        "3 phân tích + 12 chuyên gia + chủ tọa + 3 viết lại + 4 lượt chấm: {ut}"
    );

    // 2. Mở cổng, giá đã xác minh, nhưng ngân sách nhỏ: chặn TỪ ĐẦU, không gửi gì.
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("anthropic"),
        Some(20.0),
        Some(2.0),
    )
    .unwrap();
    for m in ["claude-haiku-5-5", "claude-sonnet-5-5"] {
        xac_minh_gia(goc, "anthropic", m, "Chu Du An").unwrap();
    }
    let cfg = CauHinh::nap(goc).unwrap();
    du_an::dat_ngan_sach(&a, 0.05, "Chu Du An").unwrap();
    let a = DuAn::mo(&a.thu_muc).unwrap();
    let loi = hoi_dong::chay(&cfg, &a, "tat_ca", pv, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(
        loi.contains("chưa gửi gì") && loi.contains("ngân sách"),
        "{loi}"
    );
    assert!(yc.lock().unwrap().is_empty());

    // Phản biện thật khi phân tích còn là giả lập: từ chối (không trả tiền cho đầu vào giả).
    du_an::dat_ngan_sach(&a, 15.0, "Chu Du An").unwrap();
    let a = DuAn::mo(&a.thu_muc).unwrap();
    let loi = hoi_dong::chay(&cfg, &a, "phan_bien", pv, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("giả lập"), "{loi}");
    assert!(yc.lock().unwrap().is_empty());

    // 3a. Đủ điều kiện: phân tích, 12 chuyên gia, chủ tọa (16 lần gọi), rồi DỪNG chờ chủ dự án chọn hướng.
    let kq = hoi_dong::chay(&cfg, &a, "tat_ca", pv, &mut |_| {}).unwrap();
    assert_eq!(kq["lo"][lo]["cho_chon_huong"], true, "{kq}");
    assert!(kq["lo"][lo].get("viet_lai").is_none());
    assert_eq!(yc.lock().unwrap().len(), 16);
    let loi = hoi_dong::chay(&cfg, &a, "viet_lai", pv, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chưa chọn hướng"), "{loi}");
    assert_eq!(
        yc.lock().unwrap().len(),
        16,
        "chưa chọn hướng thì không gửi gì"
    );
    let tt = hoi_dong::trang_thai(&cfg, &a, pv);
    let h = &tt["lo"][0]["huong"];
    assert_eq!(h["nguon"], "hoi_dong");
    assert_eq!(h["ds"].as_array().unwrap().len(), 3);
    assert!(h["da_chon"].is_null());
    // Hướng không có trong danh sách hoặc tự viết mà không mô tả: từ chối.
    assert!(hoi_dong::chon_huong(&a, lo, "khong_co", None).is_err());
    assert!(hoi_dong::chon_huong(&a, lo, "tu_viet", Some("  ")).is_err());
    assert!(hoi_dong::chon_huong(&a, "../C1", "giu_cham", None).is_err());
    hoi_dong::chon_huong(&a, lo, "giu_cham", Some("nhấn vào lời hẹn với biển")).unwrap();
    assert_eq!(
        hoi_dong::trang_thai(&cfg, &a, pv)["lo"][0]["huong"]["da_chon"]["huong"]["ma"],
        "giu_cham"
    );

    // 3b. Chạy tiếp: viết lại theo hướng đã chọn, chấm điểm. Tổng 23 lần gọi, đúng model.
    let kq = hoi_dong::chay(&cfg, &a, "tat_ca", pv, &mut |_| {}).unwrap();
    assert_eq!(kq["che_do"], "claude");
    {
        let ds = yc.lock().unwrap();
        let viet: Vec<&Value> = ds
            .iter()
            .filter(|r| {
                r["system"]
                    .as_str()
                    .unwrap()
                    .contains("nhà văn kiêm biên tập viên")
            })
            .collect();
        assert_eq!(viet.len(), 3);
        for r in viet {
            let nd = r["messages"][0]["content"].to_string();
            assert!(
                nd.contains("HƯỚNG VIẾT LẠI CHỦ DỰ ÁN ĐÃ CHỌN")
                    && nd.contains("Giữ nhịp chậm")
                    && nd.contains("nhấn vào lời hẹn với biển"),
                "prompt viết lại phải có hướng đã chọn"
            );
        }
    }
    {
        let ds = yc.lock().unwrap();
        assert_eq!(
            ds.len(),
            23,
            "{}",
            ds.iter()
                .map(|r| r["system"].as_str().unwrap_or("")[..40].to_string())
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert_eq!(
            ds.iter()
                .filter(|r| r["model"] == "claude-haiku-5-5")
                .count(),
            3,
            "phân tích dùng model bước 2"
        );
        assert!(
            ds.iter()
                .all(|r| r["output_config"]["format"]["type"] == "json_schema")
        );
        let he_thong: std::collections::BTreeSet<&str> =
            ds.iter().map(|r| r["system"].as_str().unwrap()).collect();
        assert_eq!(
            he_thong.len(),
            1 + 12 + 1 + 1 + 2,
            "12 chuyên gia mỗi người một lời nhắc riêng"
        );
    }
    let ct = doc(
        &a,
        &format!("02_danh_gia_truyen/hoi_dong/{lo}/chu_toa.json"),
    );
    assert_eq!(ct["nguon_tao"], "claude");
    assert_eq!(ct["ket_luan"]["van_de_chot"][0]["kiem_duoc"], true);
    let cg = doc(&a, &format!("02_danh_gia_truyen/hoi_dong/{lo}/logic.json"));
    assert_eq!(cg["van_de"][1]["kiem_duoc"], false, "trích bịa bị đánh dấu");
    let bb = std::fs::read_to_string(
        a.p(&format!("02_danh_gia_truyen/hoi_dong/{lo}/bien_ban.md"))
            .unwrap(),
    )
    .unwrap();
    assert!(bb.contains("Kiểm duyệt logic") && bb.contains("giữ chậm nhưng thêm móc câu"));
    let bt = doc(&a, "02_danh_gia_truyen/ban_bien_tap/chuong_00001.json");
    assert_eq!(bt["nguon_tao"], "claude");
    assert!(
        bt["van_ban"]
            .as_str()
            .unwrap()
            .starts_with("Chương 1: Ngọn Đèn Trên Mỏm Đá"),
        "giữ dòng tiêu đề"
    );
    let cham = doc(&a, &format!("02_danh_gia_truyen/cham_diem/{lo}.json"));
    assert_eq!(cham["nguon_tao"], "claude");
    assert_eq!(
        cham["bien_tap"]["diem_tong"], 9.7,
        "trung bình 9,8 và 9,6, làm tròn xuống: {}",
        cham["bien_tap"]
    );
    assert_eq!(
        cham["bien_tap"]["dat_muc_tieu"], true,
        "{}",
        cham["bien_tap"]["ly_do_chua_dat"]
    );
    assert!(
        cham["so_sanh"]["tieu_chi_tut"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let mt = doc(&a, "03_so_tay_the_gioi/ho_so_tien_ky/mau_thuan.json");
    assert!(
        mt["ds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["loai"] == "tuoi" && m["doi_tuong"] == "Hà Mai"),
        "{mt}"
    );
    let tl = doc(&a, "03_so_tay_the_gioi/ho_so_tien_ky/timeline.json");
    assert_eq!(tl["su_kien"].as_array().unwrap().len(), 3);
    let chi = novelstudio::chi_phi::tong_chi_tu_nhat_ky(&a.nhat_ky.doc().unwrap().su_kien).0;
    assert!(chi > 0.0, "chi phí thật được ghi");

    // 4. Chạy lại: dùng lại kết quả, KHÔNG gửi thêm. Đóng cổng rồi chạy giả lập: không đè kết quả thật.
    hoi_dong::chay(&cfg, &a, "tat_ca", pv, &mut |_| {}).unwrap();
    assert_eq!(yc.lock().unwrap().len(), 23);
    assert_eq!(
        hoi_dong::uoc_tinh(&cfg, &a, pv, "tat_ca", true)["so_lan_goi"],
        0
    );
    // Đổi model chủ tọa: chủ tọa phải gửi lại, và mọi bước sau đọc kết luận của chủ tọa cũng vậy
    // (3 chương viết lại + 2 giám khảo chấm bản biên tập). Chấm bản gốc không phụ thuộc: dùng lại.
    let mut cfg_moi = cfg.clone();
    cfg_moi.chung["hoi_dong"]["model_chu_toa"] = serde_json::json!("claude-haiku-5-5");
    assert_eq!(
        hoi_dong::uoc_tinh(&cfg_moi, &a, pv, "tat_ca", true)["so_lan_goi"],
        1 + 3 + 2
    );
    // Kết luận chủ tọa làm bằng lời nhắc cũ (dấu không có phiên bản): ước tính biết chủ tọa sẽ gửi lại,
    // kéo theo viết lại và chấm bản biên tập.
    let p_dau = a
        .p(&format!(
            "02_danh_gia_truyen/claude/chu_toa/{lo}/chu_toa.yeu_cau.json"
        ))
        .unwrap();
    let dau_moi = std::fs::read_to_string(&p_dau).unwrap();
    let mut dau_cu: Value = serde_json::from_str(&dau_moi).unwrap();
    dau_cu.as_object_mut().unwrap().remove("phien_ban");
    std::fs::write(&p_dau, dau_cu.to_string()).unwrap();
    assert_eq!(
        hoi_dong::uoc_tinh(&cfg, &a, pv, "tat_ca", true)["so_lan_goi"],
        1 + 3 + 2
    );
    std::fs::write(&p_dau, dau_moi).unwrap();
    // Đổi hướng viết lại: 3 chương viết lại + 2 giám khảo chấm bản biên tập phải chạy lại; đổi về thì dùng lại.
    hoi_dong::chon_huong(&a, lo, "dien_anh", None).unwrap();
    assert_eq!(
        hoi_dong::uoc_tinh(&cfg, &a, pv, "tat_ca", true)["so_lan_goi"],
        3 + 2
    );
    hoi_dong::chon_huong(&a, lo, "giu_cham", Some("nhấn vào lời hẹn với biển")).unwrap();
    assert_eq!(
        hoi_dong::uoc_tinh(&cfg, &a, pv, "tat_ca", true)["so_lan_goi"],
        0
    );
    // Danh sách chuyên gia rỗng: không tạo enum rỗng, dùng đủ hội đồng (ước tính vẫn 0 lần gọi mới).
    let mut cfg_rong = cfg.clone();
    cfg_rong.chung["hoi_dong"]["chuyen_gia"] = serde_json::json!([]);
    assert_eq!(
        hoi_dong::uoc_tinh(&cfg_rong, &a, pv, "tat_ca", true)["so_lan_goi"],
        0
    );
    // Xuất hồ sơ chương 1–2: không lấy điểm của lô C00001-00003 (vượt ra ngoài phạm vi).
    let pv12 = PhamVi::tao(&a, Some(1), Some(2), false).unwrap();
    let hs = hoi_dong::chay(&cfg, &a, "xuat_ho_so", pv12, &mut |_| {}).unwrap();
    assert!(hs["diem"].as_array().unwrap().is_empty(), "{}", hs["diem"]);
    doi_trang_thai_cong(goc, "dong-api", "Chu Du An", None, None, None).unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    hoi_dong::chay(&cfg, &a, "tat_ca", pv, &mut |_| {}).unwrap();
    assert_eq!(
        doc(
            &a,
            &format!("02_danh_gia_truyen/hoi_dong/{lo}/chu_toa.json")
        )["nguon_tao"],
        "claude"
    );
    assert_eq!(
        doc(&a, "02_danh_gia_truyen/ban_bien_tap/chuong_00002.json")["nguon_tao"],
        "claude"
    );

    // 5. Tiểu thuyết đã biên tập nhập lại được thành dự án mới (đúng 3 chương). Bản gốc không đổi.
    let b = du_an::tao_du_an(&cfg, "NV952", "Bản biên tập", "NovelStudio", "mẫu").unwrap();
    let bc = nhap_truyen::nhap(
        &b,
        &a.p("02_danh_gia_truyen/tieu_thuyet_bien_tap.txt").unwrap(),
    )
    .unwrap();
    assert_eq!(serde_json::to_value(&bc).unwrap()["so_chuong"], 3);
    assert!(
        du_an::kiem_manifest_nguon(&a).unwrap().0,
        "01_tai_lieu_goc không bị sửa"
    );

    // Giao diện đọc được trạng thái; khóa không bao giờ bị ghi ra file.
    let tt = hoi_dong::trang_thai(&cfg, &a, pv);
    assert_eq!(tt["lo"][0]["chuyen_gia"], 12);
    assert_eq!(tt["lo"][0]["cham_diem"]["bien_tap"]["dat_muc_tieu"], true);
    assert!(tt["uoc_tinh_ca_truyen"]["usd_toi_da"].as_f64().unwrap() > 0.0);
    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
}
