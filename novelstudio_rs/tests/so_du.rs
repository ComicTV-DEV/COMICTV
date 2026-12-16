//! Số dư API và nút Nạp tiền: Meshy/Kling hỏi máy chủ GIẢ trên 127.0.0.1 (không mạng, 0 đồng), khóa chỉ
//! nằm trong header và không lọt ra kết quả; Claude/Gemini/TTS là số dư ước tính từ số anh tự ghi.
use novelstudio::bang_dieu_khien::so_du;
use novelstudio::cau_hinh::CauHinh;
use novelstudio::so_du::{ghi_so_du, tep_so_du};
use serde_json::json;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA_MESHY: &str = "msy-test-KHONG-THAT-1111";
const KHOA_KLING: &str = "kling-test-KHONG-THAT-2222";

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

fn bat_may_gia() -> (Arc<Mutex<Vec<String>>>, String) {
    let nghe = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", nghe.local_addr().unwrap().port());
    let da_nhan = Arc::new(Mutex::new(vec![]));
    let m = da_nhan.clone();
    std::thread::spawn(move || {
        for s in nghe.incoming().flatten() {
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut dau = String::new();
            loop {
                let mut d = String::new();
                if r.read_line(&mut d).unwrap_or(0) == 0 || d == "\r\n" {
                    break;
                }
                dau.push_str(&d);
            }
            m.lock().unwrap().push(dau.clone());
            let dong = dau.lines().next().unwrap_or("").to_string();
            let dau_thap = dau.to_lowercase();
            let (ma, than) = if dong.starts_with("GET /openapi/v2/balance ") {
                if dau_thap.contains(&format!(
                    "authorization: bearer {}",
                    KHOA_MESHY.to_lowercase()
                )) {
                    (
                        200,
                        json!({"balance": 70, "monthly_credits": 50, "permanent_credits": 20, "monthly_resets_at": null}),
                    )
                } else {
                    (401, json!({"message": "Invalid API key"}))
                }
            } else if dong.starts_with("GET /account/costs?start_time=")
                && dong.contains("&end_time=")
            {
                (
                    200,
                    json!({"code": 0, "message": "SUCCEED", "data": {"code": 0, "resource_pack_subscribe_infos": [
                    {"resource_pack_name": "Video 100", "total_quantity": 100.0, "remaining_quantity": 60.0, "status": "online"},
                    {"resource_pack_name": "Cũ", "total_quantity": 50.0, "remaining_quantity": 0.0, "status": "expired"}]}}),
                )
            } else {
                (404, json!({}))
            };
            let b = than.to_string();
            let mut w = s;
            let _ = write!(
                w,
                "HTTP/1.1 {ma} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{b}",
                b.len()
            );
        }
    });
    (da_nhan, url)
}

#[test]
fn so_du_va_trang_nap_tien() {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    let (da_nhan, url) = bat_may_gia();
    // Tiến trình test riêng (file test riêng), chỉ một test đặt biến môi trường.
    unsafe {
        std::env::set_var(
            "NOVELSTUDIO_BI_MAT",
            d.path().join("local").join("bi_mat.env"),
        );
        for k in ["ANTHROPIC_API_KEY", "GOOGLE_TTS_API_KEY", "GEMINI_API_KEY"] {
            std::env::remove_var(k);
        }
        std::env::set_var("MESHY_API_KEY", KHOA_MESHY);
        std::env::set_var("KLING_API_KEY", KHOA_KLING);
        std::env::set_var("NOVELSTUDIO_MESHY_URL", &url);
        std::env::set_var("NOVELSTUDIO_KLING_URL", &url);
    }
    let cfg = CauHinh::nap(&goc).unwrap();

    let v = so_du(&cfg, false);
    let chu = v.to_string();
    assert!(
        !chu.contains(KHOA_MESHY) && !chu.contains(KHOA_KLING),
        "khóa lọt ra kết quả"
    );
    // Mỗi nhà cung cấp có nút Nạp tiền tới trang chính thức.
    for (n, trang) in [
        ("anthropic", "https://platform.claude.com/settings/billing"),
        ("gemini_anh", "https://console.cloud.google.com/billing"),
        ("google_tts", "https://console.cloud.google.com/billing"),
        ("kling", "https://kling.ai/dev/pricing"),
        ("meshy", "https://www.meshy.ai/pricing"),
    ] {
        assert_eq!(v[n]["trang_nap"], trang, "{n}");
    }
    // Meshy: 70 credit thật, ~1,4 USD < ngưỡng 2 USD -> sắp hết.
    assert_eq!(v["meshy"]["loai"], "api");
    assert_eq!(v["meshy"]["con_lai"], json!(70.0));
    assert_eq!(v["meshy"]["trang_thai"], "sap_het");
    // Kling: chỉ gói đang dùng, 60/100 -> còn đủ.
    assert_eq!(v["kling"]["con_lai"], json!(60.0));
    assert_eq!(v["kling"]["tong"], json!(100.0));
    assert_eq!(v["kling"]["trang_thai"], "du");
    // Không có API số dư: chờ anh ghi.
    assert_eq!(v["anthropic"]["loai"], "uoc_tinh");
    assert_eq!(v["anthropic"]["trang_thai"], "chua_ghi");
    let so_lan = da_nhan.lock().unwrap().len();
    assert_eq!(so_lan, 2, "mỗi nhà cung cấp có API hỏi đúng một lần");
    // Mở lại trang ngay: dùng kết quả đã giữ, không hỏi lại.
    so_du(&cfg, false);
    assert_eq!(da_nhan.lock().unwrap().len(), so_lan);
    // Đổi ngưỡng Meshy: trạng thái đổi ngay theo ngưỡng mới, không hỏi lại máy chủ.
    ghi_so_du(&cfg, "meshy", 0.0, Some(1.0)).unwrap();
    let v = so_du(&cfg, false);
    assert_eq!(v["meshy"]["trang_thai"], "du");
    assert_eq!(v["meshy"]["nguong_usd"], json!(1.0));
    assert_eq!(da_nhan.lock().unwrap().len(), so_lan);
    // Chỉ GET, không gửi gì khác.
    assert!(
        da_nhan
            .lock()
            .unwrap()
            .iter()
            .all(|h| h.starts_with("GET "))
    );

    // Ghi số dư Claude: ước tính = số ghi trừ chi phí sau lúc ghi (chưa có truyện nên 0).
    ghi_so_du(&cfg, "anthropic", 10.0, Some(3.0)).unwrap();
    let p = tep_so_du(&cfg).unwrap();
    assert!(
        p.is_file() && !p.starts_with(&goc),
        "tệp số dư phải ngoài dự án"
    );
    let v = so_du(&cfg, false);
    assert_eq!(v["anthropic"]["con_lai_usd"], json!(10.0));
    assert_eq!(v["anthropic"]["nguong_usd"], json!(3.0));
    assert_eq!(v["anthropic"]["trang_thai"], "du");
    ghi_so_du(&cfg, "anthropic", 1.5, None).unwrap();
    let v = so_du(&cfg, false);
    assert_eq!(v["anthropic"]["trang_thai"], "sap_het");
    assert_eq!(
        v["anthropic"]["nguong_usd"],
        json!(3.0),
        "giữ ngưỡng cũ khi không đổi"
    );
    ghi_so_du(&cfg, "anthropic", 0.0, None).unwrap();
    assert_eq!(so_du(&cfg, false)["anthropic"]["trang_thai"], "het");

    // Dữ liệu lạ bị từ chối.
    assert!(ghi_so_du(&cfg, "anthropic", -1.0, None).is_err());
    assert!(ghi_so_du(&cfg, "anthropic", f64::NAN, None).is_err());
    assert!(ghi_so_du(&cfg, "khong_co", 5.0, None).is_err());

    // Khóa sai: báo lỗi dễ hiểu, không lộ khóa.
    unsafe {
        std::env::set_var("MESHY_API_KEY", "khoa-sai-KHONG-THAT-9999");
    }
    std::thread::sleep(std::time::Duration::from_secs(6));
    let v = so_du(&cfg, true);
    assert_eq!(v["meshy"]["trang_thai"], "loi");
    assert!(v["meshy"]["loi"].as_str().unwrap().contains("401"));
    assert!(!v.to_string().contains("khoa-sai-KHONG-THAT-9999"));
}
