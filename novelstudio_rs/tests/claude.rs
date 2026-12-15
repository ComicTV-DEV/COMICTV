//! Giai đoạn 2: bước 2 và 4 gọi Claude qua một máy chủ Claude GIẢ trên 127.0.0.1 (không mạng, 0 đồng).
//! Kiểm: cổng đóng thì giả lập; cổng mở thì gửi đúng request, ghi chi phí, không gửi lại khi chạy lại,
//! lỗi máy chủ thì dừng ở outcome_unknown và không gửi lại mù; khóa không lọt vào file nào.
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::doc_json;
use novelstudio::{buoc_claude, du_an, mau, nhap_truyen, quy_trinh};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "sk-ant-test-KHONG-THAT-123456";

#[derive(Default)]
struct MayGia {
    yeu_cau: Mutex<Vec<(String, Value)>>,
    ep_ma: Mutex<VecDeque<u16>>,
    /// true: kịch bản trả về quá ít shot.
    ngan: Mutex<bool>,
}

/// Khối điện ảnh hợp lệ cho shot giả của máy chủ Claude giả.
fn dien_anh(canh: usize, co: &str, tc: u64, cd: &str, cc: &str, nv: &[&str]) -> Value {
    json!({"canh": canh, "co_canh": co, "goc_may": "ngang_mat", "tieu_cu_mm": tc, "chuyen_dong_may": cd,
        "bo_cuc": "mot_phan_ba", "anh_sang": "tu_nhien", "nhiet_mau_k": 5600, "do_sau_truong_anh": "vua",
        "chuyen_canh": cc, "huong_truc": "trung_lap", "thoi_gian": "ngay", "boi_canh": "Cửa hàng thú cưng",
        "nhan_vat": nv, "dao_cu": [], "dien_xuat": "mỉm cười, cúi chào nhẹ", "cam_xuc": "ấm áp",
        "ly_do_nghe_thuat": "toàn cảnh mở đầu cho khán giả thấy cửa hàng",
        "muc_dich_ke_chuyen": "giới thiệu nơi câu chuyện bắt đầu"})
}

fn tra_loi(rq: &Value, ngan: bool) -> Value {
    let he_thong = rq["system"].as_str().unwrap_or("");
    let du_lieu = if he_thong.contains("tiền kỳ") {
        json!({"tom_tat": "Tô Bình mở cửa hàng.", "nhan_vat": [
            {"ten": "Tô Bình", "vai_tro": "nhân vật chính", "ngoai_hinh": "thiếu niên tóc đen", "trang_phuc": "áo trắng", "tinh_cach": "điềm tĩnh", "so_lan_nhac": 4},
            {"ten": "Tô Lăng Nguyệt", "vai_tro": "em gái", "ngoai_hinh": "", "trang_phuc": "", "tinh_cach": "", "so_lan_nhac": 2}],
            "boi_canh": [{"ten": "Cửa hàng thú cưng", "mo_ta": "nhỏ, ấm"}], "dao_cu": []})
    } else {
        let ten: Vec<Value> = rq["output_config"]["format"]["schema"]["properties"]["shots"]["items"]
            ["properties"]["chuong"]["enum"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let lap = if ngan { 1 } else { 3 };
        let shots: Vec<Value> = ten.iter().enumerate().flat_map(|(ci, c)| std::iter::repeat_n([
            json!({"chuong": c, "loai": "dan", "nguoi_noi": "", "loi": "Một buổi sáng yên bình ở cửa hàng.", "mo_ta_hinh": "a small pet shop at dawn", "thoi_luong_giay": 3.0,
                "dien_anh": dien_anh(ci + 1, "WS", 24, "dolly_vao", "mo_dan", &[])}),
            json!({"chuong": c, "loai": "thoai", "nguoi_noi": "Tô Bình", "loi": "Chào mừng quý khách.", "mo_ta_hinh": "a young man smiling", "thoi_luong_giay": 2.0,
                "dien_anh": dien_anh(ci + 1, "CU", 85, "pan_phai", "cat", &["Tô Bình"])}),
        ], lap).flatten()).take(if ngan { 2 } else { usize::MAX }).collect();
        json!({"tieu_de_tap": "Tập 1: Mở cửa", "shots": shots})
    };
    json!({"id": "msg_gia", "type": "message", "role": "assistant", "model": rq["model"], "stop_reason": "end_turn",
        "content": [{"type": "text", "text": du_lieu.to_string()}],
        "usage": {"input_tokens": 1200, "output_tokens": 300}})
}

fn bat_may_gia() -> (Arc<MayGia>, String) {
    let nghe = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", nghe.local_addr().unwrap().port());
    let may = Arc::new(MayGia::default());
    let m = may.clone();
    std::thread::spawn(move || {
        for s in nghe.incoming().flatten() {
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut dau = String::new();
            let mut dai = 0usize;
            loop {
                let mut d = String::new();
                if r.read_line(&mut d).unwrap_or(0) == 0 || d == "\r\n" {
                    break;
                }
                if let Some(v) = d.to_lowercase().strip_prefix("content-length:") {
                    dai = v.trim().parse().unwrap_or(0);
                }
                dau.push_str(&d);
            }
            let mut than = vec![0; dai];
            r.read_exact(&mut than).unwrap();
            let rq: Value = serde_json::from_slice(&than).unwrap_or(Value::Null);
            m.yeu_cau.lock().unwrap().push((dau, rq.clone()));
            let ma = m.ep_ma.lock().unwrap().pop_front().unwrap_or(200);
            let tl = if ma == 200 {
                tra_loi(&rq, *m.ngan.lock().unwrap())
            } else {
                json!({"type": "error", "error": {"type": "overloaded_error", "message": "quá tải"}})
            }
            .to_string();
            let mut s = s;
            let _ = write!(
                s,
                "HTTP/1.1 {ma} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{tl}",
                tl.len()
            );
        }
    });
    (may, url)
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

fn so_su_kien(da: &DuAn, loai: &str) -> Vec<Value> {
    da.nhat_ky
        .doc()
        .unwrap()
        .su_kien
        .into_iter()
        .filter(|e| e["loai"] == loai)
        .collect()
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
fn buoc_2_va_4_goi_claude_qua_cong() {
    let (may, url) = bat_may_gia();
    // SAFETY: test này là test duy nhất trong file, đặt biến trước khi tạo luồng gọi API.
    unsafe {
        std::env::set_var("NOVELSTUDIO_ANTHROPIC_URL", &url);
        std::env::set_var("ANTHROPIC_API_KEY", KHOA);
        std::env::set_var("NOVELSTUDIO_BI_MAT", "/khong/ton/tai.env");
    }
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);

    // 1. Cổng đóng: giả lập, không gửi gì.
    let cfg = CauHinh::nap(goc).unwrap();
    let a = du_an_mau(&cfg, "NV901");
    assert!(!buoc_claude::dung_claude(&cfg));
    assert_eq!(buoc_claude::uoc_tinh(&cfg, &a)["che_do"], "gia_lap");
    quy_trinh::chay_buoc(&cfg, &a, "bible").unwrap();
    assert!(may.yeu_cau.lock().unwrap().is_empty());

    // 2. Mở cổng nhưng giá chưa xác minh / dự án chưa có ngân sách: chặn trước khi gửi.
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("anthropic"),
        Some(5.0),
        Some(1.0),
    )
    .unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    assert!(buoc_claude::dung_claude(&cfg));
    let loi = quy_trinh::chay_buoc(&cfg, &a, "bible")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chưa được xác minh"), "{loi}");
    assert!(xac_minh_gia(goc, "anthropic", "claude-haiku-5-5", "claude").is_err());
    for m in ["claude-haiku-5-5", "claude-sonnet-5-5"] {
        xac_minh_gia(goc, "anthropic", m, "Chu Du An").unwrap();
    }
    let cfg = CauHinh::nap(goc).unwrap();
    let loi = quy_trinh::chay_buoc(&cfg, &a, "bible")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("ngân sách"), "{loi}");
    assert!(may.yeu_cau.lock().unwrap().is_empty());
    // Bible đang là bản giả lập: kịch bản Claude không được gửi khi thiếu Visual Bible thật.
    let loi = quy_trinh::chay_buoc(&cfg, &a, "kich_ban")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("bản giả lập"), "{loi}");
    assert!(may.yeu_cau.lock().unwrap().is_empty());

    // 3. Đủ điều kiện: bước 2 gửi 3 request (3 chương), ghi Bible do Claude viết, ghi chi phí thật.
    du_an::dat_ngan_sach(&a, 2.0, "Chu Du An").unwrap();
    let a = DuAn::mo(&a.thu_muc).unwrap();
    let ut = buoc_claude::uoc_tinh(&cfg, &a);
    assert_eq!(ut["che_do"], "claude");
    assert_eq!(ut["co_khoa"], true);
    assert_eq!(ut["bible"]["so_lan_goi"], 3, "{ut}");
    assert!(ut["bible"]["usd_toi_da"].as_f64().unwrap() > 0.0);
    let kq = quy_trinh::chay_buoc(&cfg, &a, "bible").unwrap();
    assert_eq!(kq["che_do"], "claude");
    {
        let yc = may.yeu_cau.lock().unwrap();
        assert_eq!(yc.len(), 3);
        let (dau, rq) = &yc[0];
        let dau = dau.to_lowercase();
        assert!(dau.starts_with("post /v1/messages "), "{dau}");
        assert!(dau.contains(&format!("x-api-key: {}", KHOA.to_lowercase())));
        assert!(dau.contains("anthropic-version: 2026-10-21"));
        assert!(
            !dau.contains("anthropic-beta"),
            "Haiku không dùng fallbacks"
        );
        assert_eq!(rq["model"], "claude-haiku-5-5");
        assert_eq!(rq["output_config"]["format"]["type"], "json_schema");
        assert!(
            rq["messages"][0]["content"]
                .as_str()
                .unwrap()
                .contains("Chương")
        );
    }
    let bible = doc_json(&a.p(quy_trinh::CAC_BUOC[1].moc).unwrap()).unwrap();
    assert_eq!(bible["nguon_tao"], "claude");
    assert_eq!(bible["nhan_vat"][0]["ten"], "Tô Bình");
    assert_eq!(bible["nhan_vat"][0]["so_lan_xuat_hien"], 12);
    assert_eq!(bible["nhan_vat"][0]["ngoai_hinh"], "thiếu niên tóc đen");
    let cp = so_su_kien(&a, "chi_phi_thuc_te");
    assert_eq!(cp.len(), 3);
    let usd = cp[0]["du_lieu"]["usd"].as_f64().unwrap();
    assert!(
        (usd - (1200.0 * 0.1 + 300.0 * 0.5) / 1e6).abs() < 1e-9,
        "{usd}"
    );

    // Chạy lại cùng nội dung: dùng lại kết quả, KHÔNG gửi thêm, không tính tiền lần hai.
    quy_trinh::chay_buoc(&cfg, &a, "bible").unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), 3);
    assert_eq!(so_su_kien(&a, "chi_phi_thuc_te").len(), 3);

    // Bước 3 nhận mô tả ngoại hình từ Bible (cần ffmpeg để vẽ ảnh mốc giả lập).
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok()
    {
        quy_trinh::chay_buoc(&cfg, &a, "nhan_vat").unwrap();
        let hs = doc_json(&a.p("04_ho_so_nhan_vat/ho_so/nv_01.json").unwrap()).unwrap();
        assert_eq!(hs["ngoai_hinh"], "thiếu niên tóc đen");
        assert_eq!(hs["nguon_mo_ta"], "claude");
    }

    // 4. Kịch bản: máy chủ trả 529 -> outcome_unknown; chạy lại KHÔNG gửi lại mù.
    may.ep_ma.lock().unwrap().push_back(529);
    let loi = quy_trinh::chay_buoc(&cfg, &a, "kich_ban")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("outcome_unknown"), "{loi}");
    assert_eq!(may.yeu_cau.lock().unwrap().len(), 4);
    {
        let yc = may.yeu_cau.lock().unwrap();
        let (dau, rq) = &yc[3];
        assert_eq!(rq["model"], "claude-sonnet-5-5");
        assert!(rq.get("fallbacks").is_none());
        assert!(!dau.to_lowercase().contains("anthropic-beta"));
    }
    assert!(quy_trinh::chay_buoc(&cfg, &a, "kich_ban").is_err());
    assert_eq!(may.yeu_cau.lock().unwrap().len(), 4);

    // 5. Dự án khác: kịch bản thành công -> shot list do Claude viết, đúng định dạng các bước sau đọc.
    let b = du_an_mau(&cfg, "NV902");
    du_an::dat_ngan_sach(&b, 2.0, "Chu Du An").unwrap();
    let b = DuAn::mo(&b.thu_muc).unwrap();
    quy_trinh::chay_buoc(&cfg, &b, "bible").unwrap();
    let kq = quy_trinh::chay_buoc(&cfg, &b, "kich_ban").unwrap();
    assert_eq!(kq["so_shot"], 18, "{kq}");
    let sl = doc_json(&b.p(quy_trinh::CAC_BUOC[3].moc).unwrap()).unwrap();
    assert_eq!(sl["nguon_tao"], "claude");
    assert_eq!(sl["model"], "claude-sonnet-5-5");
    assert_eq!(sl["shots"][0]["ma_shot"], "C01S01");
    assert_eq!(sl["shots"][1]["phu_de"], "Tô Bình: Chào mừng quý khách.");
    assert_eq!(sl["shots"][1]["thoi_luong"], 2.5);
    // Khối điện ảnh của đạo diễn đi theo shot; chuyển động 2D quy đổi từ chuyển động máy.
    assert_eq!(sl["shots"][0]["dien_anh"]["co_canh"], "WS");
    assert_eq!(sl["shots"][0]["chuyen_dong"], "zoom_in");
    assert_eq!(sl["shots"][1]["chuyen_dong"], "pan_phai");
    {
        let yc = may.yeu_cau.lock().unwrap();
        let rq = &yc.last().unwrap().1;
        assert!(rq["system"].as_str().unwrap().contains("luật 180 độ"));
        assert_eq!(rq["max_tokens"], 32000);
    }
    let md = std::fs::read_to_string(b.p("07_kich_ban/tap01_kich_ban.md").unwrap()).unwrap();
    assert!(md.contains("Tập 1: Mở cửa"));
    assert!(md.contains("Vì sao: toàn cảnh mở đầu"));

    // Kịch bản quá ngắn so với độ dài tập: không nhận, các bước sau không chạy trên nó.
    let c = du_an_mau(&cfg, "NV903");
    du_an::dat_ngan_sach(&c, 2.0, "Chu Du An").unwrap();
    let c = DuAn::mo(&c.thu_muc).unwrap();
    quy_trinh::chay_buoc(&cfg, &c, "bible").unwrap();
    *may.ngan.lock().unwrap() = true;
    let loi = quy_trinh::chay_buoc(&cfg, &c, "kich_ban")
        .unwrap_err()
        .to_string();
    assert!(
        loi.contains("failed_content") && loi.contains("chỉ có 2 shot"),
        "{loi}"
    );
    assert!(!c.p(quy_trinh::CAC_BUOC[3].moc).unwrap().exists());
    // Bấm chạy lại sau lỗi nội dung: một lần thử mới (có kiểm ngân sách), lần sau nữa thì dùng lại.
    *may.ngan.lock().unwrap() = false;
    let truoc = may.yeu_cau.lock().unwrap().len();
    quy_trinh::chay_buoc(&cfg, &c, "kich_ban").unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc + 1);
    quy_trinh::chay_buoc(&cfg, &c, "kich_ban").unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc + 1);

    // 6. Đóng cổng: quay về giả lập, không gửi gì thêm.
    let truoc = may.yeu_cau.lock().unwrap().len();
    doi_trang_thai_cong(goc, "dong-api", "Chu Du An", None, None, None).unwrap();
    // Cấu hình cũ (đọc lúc cổng còn mở) không được dùng để gửi tiếp: đọc lại cổng trước mỗi lần gửi.
    let loi = quy_trinh::chay_buoc(&cfg, &b, "kich_ban")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("đã đóng"), "{loi}");
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc);
    let cfg = CauHinh::nap(goc).unwrap();
    let kq = quy_trinh::chay_buoc(&cfg, &b, "kich_ban").unwrap();
    assert!(kq.get("che_do").is_none());
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc);

    // Ngân sách chung: chi tiêu của các dự án khác được cộng vào khi kiểm.
    let (khac, _) = novelstudio::chi_phi::tong_chi_du_an_khac(&cfg, &a.project_id).unwrap();
    let (rieng_b, _) = novelstudio::chi_phi::tong_chi_tu_nhat_ky(&b.nhat_ky.doc().unwrap().su_kien);
    assert!(khac >= rieng_b && rieng_b > 0.0, "{khac} {rieng_b}");

    // Khóa không bao giờ bị ghi ra file nào trong thư mục NovelStudio.
    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
}
