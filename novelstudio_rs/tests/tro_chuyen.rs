//! Trò chuyện (bộ não) với máy chủ Claude GIẢ trên 127.0.0.1 (không mạng, 0 đồng).
//! Kiểm: tầng nội bộ trả lời miễn phí và lưu ngoài thư mục dự án; dùng AI khi cổng đóng thì từ chối và
//! không để lại câu hỏi treo; cổng mở thì đi qua bộ điều phối (ghi chi phí), gửi kèm ảnh chụp hệ thống và
//! vai đúng người; đề xuất việc cấm hoặc trỏ lung tung bị loại; khóa không lọt vào tệp nào.
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::{bang_dieu_khien, du_an, mau, tro_chuyen, van_phong_agent};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "sk-ant-test-TRO-CHUYEN-13579";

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
            let du_lieu = json!({"tra_loi": "Báo cáo anh: truyện NV950 đang chờ bước Visual Bible.",
                "de_xuat": [
                    {"loai": "mo_trang", "nhan": "Mở truyện", "gia_tri": "#/xuong/NV950"},
                    {"loai": "chay_buoc", "nhan": "Chạy Visual Bible", "gia_tri": "NV950:bible"},
                    {"loai": "mo_trang", "nhan": "Trang lạ", "gia_tri": "javascript:alert(1)"}]});
            let tl = json!({"id": "msg_gia", "type": "message", "role": "assistant", "model": rq["model"],
                "stop_reason": "end_turn", "content": [{"type": "text", "text": du_lieu.to_string()}],
                "usage": {"input_tokens": 1500, "output_tokens": 80}})
            .to_string();
            let mut w = s;
            let _ = write!(
                w,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{tl}",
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

fn chua(thu_muc: &Path, mau: &[u8]) -> Vec<String> {
    let mut ds = vec![];
    for e in std::fs::read_dir(thu_muc).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            ds.extend(chua(&p, mau));
        } else if std::fs::read(&p)
            .unwrap()
            .windows(mau.len())
            .any(|w| w == mau)
        {
            ds.push(p.display().to_string());
        }
    }
    ds
}

fn anh(cfg: &CauHinh) -> Value {
    tro_chuyen::anh_chup(
        &van_phong_agent::tong_hop(cfg, &[], &[]),
        &bang_dieu_khien::tong_hop(cfg),
    )
}

#[test]
fn tro_chuyen_noi_bo_va_qua_cong_ai() {
    let (yc, url) = bat_may_gia();
    let d = tempfile::TempDir::new().unwrap();
    let cuc_bo = tempfile::TempDir::new().unwrap();
    // SAFETY: test duy nhất trong file, đặt biến trước khi có luồng gọi API.
    unsafe {
        std::env::set_var("NOVELSTUDIO_ANTHROPIC_URL", &url);
        std::env::set_var("ANTHROPIC_API_KEY", KHOA);
        std::env::set_var("NOVELSTUDIO_BI_MAT", cuc_bo.path().join("bi_mat.env"));
    }
    let goc = d.path();
    tao_goc(goc);
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an::tao_du_an(&cfg, "NV950", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    mau::ghi_quyen_truyen_mau(&da).unwrap();

    // Tầng nội bộ: miễn phí, lưu ngoài thư mục dự án.
    let tin = tro_chuyen::hoi(
        &cfg,
        "giam_doc",
        "Tình hình thế nào?",
        &anh(&cfg),
        None,
        tro_chuyen::DongCo::NoiBo,
    )
    .unwrap();
    assert_eq!(tin["nguon"], "noi_bo");
    assert!(
        tin["noi_dung"].as_str().unwrap().contains("1 truyện"),
        "{tin}"
    );
    tro_chuyen::hoi(
        &cfg,
        "giam_doc",
        "ghi nhớ: đăng tập mới lúc 20h",
        &anh(&cfg),
        None,
        tro_chuyen::DongCo::NoiBo,
    )
    .unwrap();
    assert_eq!(
        tro_chuyen::ghi_nho(&cfg).unwrap()[0]["noi_dung"],
        "đăng tập mới lúc 20h"
    );
    assert_eq!(tro_chuyen::lich_su(&cfg, "giam_doc").unwrap().len(), 4);
    assert!(cuc_bo.path().join("tro_chuyen/giam_doc.json").is_file());
    assert!(chua(goc, "đăng tập mới".as_bytes()).is_empty());
    assert!(
        tro_chuyen::hoi(
            &cfg,
            "nguoi_la",
            "chào",
            &anh(&cfg),
            None,
            tro_chuyen::DongCo::NoiBo
        )
        .is_err()
    );

    // Cổng đóng: dùng AI bị từ chối, không gửi gì, không để lại câu hỏi treo.
    let loi = tro_chuyen::hoi(
        &cfg,
        "claude",
        "Giải thích bước 2",
        &anh(&cfg),
        Some(&da),
        tro_chuyen::DongCo::Api,
    )
    .unwrap_err()
    .to_string();
    assert!(loi.contains("cổng anthropic"), "{loi}");
    assert!(yc.lock().unwrap().is_empty());
    assert!(tro_chuyen::lich_su(&cfg, "claude").unwrap().is_empty());

    // Cổng mở, giá đã xác minh, có ngân sách: qua bộ điều phối.
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("anthropic"),
        Some(5.0),
        Some(1.0),
    )
    .unwrap();
    xac_minh_gia(goc, "anthropic", "claude-haiku-5-5", "Chu Du An").unwrap();
    du_an::dat_ngan_sach(&da, 2.0, "Chu Du An").unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an::tim_du_an(&cfg, "NV950").unwrap();
    assert_eq!(tro_chuyen::trang_thai_ai(&cfg)["co_the"], true);
    // Truyện chưa khai quyền: từ chối trước khi gửi, nói rõ lý do.
    let chua_quyen = du_an::tao_du_an(&cfg, "NV951", "Truyện thử", "NovelStudio", "mẫu").unwrap();
    let loi = tro_chuyen::hoi(
        &cfg,
        "giam_doc",
        "chào",
        &anh(&cfg),
        Some(&chua_quyen),
        tro_chuyen::DongCo::Api,
    )
    .unwrap_err()
    .to_string();
    assert!(loi.contains("chưa khai quyền"), "{loi}");
    assert!(yc.lock().unwrap().is_empty());
    let tin = tro_chuyen::hoi(
        &cfg,
        "giam_doc",
        "Nên làm gì tiếp?",
        &anh(&cfg),
        Some(&da),
        tro_chuyen::DongCo::Api,
    )
    .unwrap();
    assert_eq!(tin["nguon"], "claude");
    assert!(tin["noi_dung"].as_str().unwrap().contains("Visual Bible"));
    assert!(tin["usd_toi_da"].as_f64().unwrap() > 0.0);
    let gt: Vec<&str> = tin["de_xuat"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["gia_tri"].as_str().unwrap())
        .collect();
    assert_eq!(gt, ["#/xuong/NV950", "NV950:bible"]);
    {
        let ds = yc.lock().unwrap();
        assert_eq!(ds.len(), 1);
        let rq = &ds[0];
        assert!(rq["system"].as_str().unwrap().contains("Giám đốc sản xuất"));
        let nd = rq["messages"][0]["content"].as_str().unwrap();
        assert!(
            nd.contains("ẢNH CHỤP HỆ THỐNG")
                && nd.contains("NV950")
                && nd.contains("đăng tập mới lúc 20h")
        );
        assert!(nd.contains("Nên làm gì tiếp?"));
        assert_eq!(rq["output_config"]["format"]["type"], "json_schema");
    }
    // Chi phí vào nhật ký của truyện được chọn.
    let nk = da.nhat_ky.doc().unwrap().su_kien;
    assert!(nk.iter().any(|e| e["loai"] == "chi_phi_thuc_te"));
    // Khóa không lọt vào tệp nào.
    assert!(chua(goc, KHOA.as_bytes()).is_empty());
    assert!(chua(cuc_bo.path(), KHOA.as_bytes()).is_empty());
    doi_trang_thai_cong(goc, "dong-api", "Chu Du An", None, None, None).unwrap();
}
