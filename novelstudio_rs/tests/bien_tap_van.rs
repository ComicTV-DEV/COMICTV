//! Biên tập văn học (giai đoạn 3): cổng đóng thì chỉ máy đánh dấu (0 đồng, không gửi gì); cổng mở thì gọi
//! máy chủ Claude GIẢ trên 127.0.0.1. Kiểm: mỗi chương một request có Style DNA và cả chương; trích dẫn có
//! thật được nhận kèm vị trí, trích dẫn bịa bị loại; bước viết lại chỉ nhận chỗ kiểm được; chạy lại không
//! gửi thêm; bản gốc không đổi; khóa không lọt vào tệp nào.
use novelstudio::bien_tap_van;
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::hoi_dong::PhamVi;
use novelstudio::tien_ich::doc_json;
use novelstudio::{du_an, mau, nhap_truyen};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "sk-ant-test-BIEN-TAP-13579";

/// Câu thật thứ hai trong chương gửi đi (để máy giả trích đúng nguyên văn).
fn cau_that(nd: &str) -> String {
    let ch = nd.split("=== Chương (").nth(1).unwrap_or("");
    let ch = &ch[ch.find('\n').map_or(0, |i| i + 1)..];
    ch.split(['.', '\n'])
        .map(str::trim)
        .filter(|c| c.chars().count() > 20)
        .nth(1)
        .unwrap_or("")
        .to_string()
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
            let nd = rq["messages"][0]["content"].as_str().unwrap_or("");
            let du_lieu = json!({"nhan_xet": "Giọng kể ổn, vài câu giải thích cảm xúc.", "doan": [
                {"trich_dan": cau_that(nd), "loai": "giai_thich_cam_xuc", "muc_do": "P2",
                 "ly_do": "gọi tên cảm xúc", "de_xuat": "cho thấy qua cử chỉ"},
                {"trich_dan": "Câu này không hề có trong chương nào cả.", "loai": "khac", "muc_do": "P3",
                 "ly_do": "bịa", "de_xuat": "x"}]});
            let tl = json!({"id": "msg_gia", "type": "message", "role": "assistant", "model": rq["model"],
                "stop_reason": "end_turn", "content": [{"type": "text", "text": du_lieu.to_string()}],
                "usage": {"input_tokens": 3000, "output_tokens": 400}})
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
fn bien_tap_van_may_roi_claude_qua_cong() {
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
    let da = du_an::tao_du_an(&cfg, "NV930", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let docx = cfg.goc.join("NV930.docx");
    mau::ghi_docx_mau(&docx).unwrap();
    nhap_truyen::nhap(&da, &docx).unwrap();
    mau::ghi_quyen_truyen_mau(&da).unwrap();
    let pv = PhamVi::tao(&da, None, None, false).unwrap();
    let ten = da.chuong_nguon();
    let goc_truoc: Vec<String> = ten
        .iter()
        .take(3)
        .map(|t| da.doc_chuong(t).unwrap().1)
        .collect();

    // 1. Cổng đóng: chỉ máy, 0 lần gửi, có tệp cho từng chương.
    let kq = bien_tap_van::chay(&cfg, &da, pv, &mut |_| {}).unwrap();
    assert_eq!(kq["che_do"], "may");
    assert_eq!(kq["chuong"].as_array().unwrap().len(), 3);
    assert!(yc.lock().unwrap().is_empty());
    let v = doc_json(&da.p(&bien_tap_van::rel_chuong(&ten[0])).unwrap()).unwrap();
    assert_eq!(v["nguon_tao"], "may");

    // 2. Mở cổng, giá chưa xác minh: dừng trước khi gửi.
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
    assert!(bien_tap_van::chay(&cfg, &da, pv, &mut |_| {}).is_err());
    assert!(yc.lock().unwrap().is_empty());
    xac_minh_gia(goc, "anthropic", "claude-sonnet-5-5", "Chu Du An").unwrap();
    du_an::dat_ngan_sach(&da, 2.0, "Chu Du An").unwrap();
    let da = DuAn::mo(&da.thu_muc).unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let ut = bien_tap_van::uoc_tinh(&cfg, &da, pv);
    assert_eq!(
        (ut["so_chuong"].as_u64(), &ut["cong_mo"]),
        (Some(3), &json!(true)),
        "{ut}"
    );
    assert!(ut["usd_toi_da"].as_f64().unwrap() > 0.0, "{ut}");

    // 3. Chạy thật (máy giả): 3 request, có Style DNA và nguyên chương.
    let kq = bien_tap_van::chay(&cfg, &da, pv, &mut |_| {}).unwrap();
    assert_eq!(kq["che_do"], "claude");
    {
        let ds = yc.lock().unwrap();
        assert_eq!(ds.len(), 3);
        let nd = ds[0]["messages"][0]["content"].as_str().unwrap();
        assert!(
            nd.contains("Style DNA") && nd.contains("=== Chương ("),
            "{}",
            &nd[..nd.len().min(300)]
        );
        assert!(
            ds[0]["system"]
                .as_str()
                .unwrap()
                .contains("biên tập viên văn học")
        );
    }
    let v = doc_json(&da.p(&bien_tap_van::rel_chuong(&ten[0])).unwrap()).unwrap();
    assert_eq!(v["nguon_tao"], "claude");
    let ai: Vec<&Value> = v["doan"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["nguon"] == "claude")
        .collect();
    assert_eq!(ai.len(), 1, "{v}");
    assert_eq!(ai[0]["kiem_duoc"], true);
    assert!(ai[0]["doan"].as_u64().unwrap() >= 1, "{}", ai[0]);
    assert_eq!(
        v["bi_loai_vi_khong_co_nguyen_van"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let md = std::fs::read_to_string(
        da.p(&bien_tap_van::rel_chuong(&ten[0]).replace(".json", ".md"))
            .unwrap(),
    )
    .unwrap();
    assert!(md.contains("Bị loại"), "{md}");

    // 4. Viết lại chỉ nhận chỗ kiểm được, và chỉ khi bản gốc chưa đổi.
    let (vb0, _) = da.doc_chuong(&ten[0]).unwrap();
    let cho = bien_tap_van::cho_viet_lai(&da, &ten[0], &vb0).unwrap();
    assert!(
        cho.iter()
            .all(|c| c["trich_dan"] != "Câu này không hề có trong chương nào cả.")
    );
    assert!(cho.iter().any(|c| c["loai"] == "giai_thich_cam_xuc"));
    assert!(bien_tap_van::cho_viet_lai(&da, &ten[0], &format!("{vb0} thêm")).is_none());

    // 5. Chạy lại: không gửi thêm. Bản gốc không đổi. Khóa không lọt.
    bien_tap_van::chay(&cfg, &da, pv, &mut |_| {}).unwrap();
    assert_eq!(yc.lock().unwrap().len(), 3);
    let goc_sau: Vec<String> = ten
        .iter()
        .take(3)
        .map(|t| da.doc_chuong(t).unwrap().1)
        .collect();
    assert_eq!(goc_truoc, goc_sau);
    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
    doi_trang_thai_cong(goc, "dong-api", "Chu Du An", None, None, None).unwrap();
}
