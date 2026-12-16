//! QA bằng AI thị giác (giai đoạn 3) với máy chủ Claude GIẢ trên 127.0.0.1 (không mạng, 0 đồng).
//! Kiểm: cổng đóng thì từ chối; mỗi shot có hình là một request có khung hình (và ảnh tham chiếu)
//! dạng base64, nhật ký chỉ giữ đường dẫn + sha256; chạy lại không gửi thêm; gợi ý AI hiện trong QA
//! nhưng không đổi điểm máy; ảnh đổi thì gợi ý cũ hết giá trị; khóa không lọt vào tệp nào.
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::doc_json;
use novelstudio::{du_an, hinh_anh, mau, nhap_truyen, qa_phim, qa_thi_giac, quy_trinh};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "sk-ant-test-THI-GIAC-24680";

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
            let du_lieu = json!({"tom_tat": "Khung hình khớp bối cảnh, mặt nhân vật lệch Bible.",
                "loi": [{"tieu_chi": "hinh_anh", "muc_do": "P2", "vi_tri": "mặt nhân vật giữa khung",
                    "mo_ta": "tóc ngắn, Bible ghi tóc dài buộc đuôi ngựa", "de_xuat_sua": "vẽ lại kèm ảnh tham chiếu"}]});
            let tl = json!({"id": "msg_gia", "type": "message", "role": "assistant", "model": rq["model"],
                "stop_reason": "end_turn", "content": [{"type": "text", "text": du_lieu.to_string()}],
                "usage": {"input_tokens": 1800, "output_tokens": 120}})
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
    chua(thu_muc, KHOA.as_bytes())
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

#[test]
fn kiem_hinh_bang_ai_qua_cong() {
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
    let da = du_an::tao_du_an(&cfg, "NV940", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let docx = cfg.goc.join("NV940.docx");
    mau::ghi_docx_mau(&docx).unwrap();
    nhap_truyen::nhap(&da, &docx).unwrap();
    mau::ghi_quyen_truyen_mau(&da).unwrap();
    // Chưa có hình: không có gì để kiểm.
    assert_eq!(qa_thi_giac::uoc_tinh(&cfg, &da)["so_shot"], 0);
    for b in ["bible", "nhan_vat", "kich_ban", "hinh"] {
        quy_trinh::chay_buoc(&cfg, &da, b).unwrap();
    }
    let anh = hinh_anh::anh_theo_shot(&da).unwrap();
    let mut kb = doc_json(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap()).unwrap();
    // Kịch bản giả lập không ghi nhân vật trong khối điện ảnh: gán tay cho một shot.
    kb["shots"][1]["dien_anh"]["nhan_vat"] = json!(["Hà Mai"]);
    novelstudio::tien_ich::ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[3].moc).unwrap(), &kb)
        .unwrap();
    let shots = kb["shots"].as_array().unwrap().clone();
    let n = shots
        .iter()
        .filter(|s| anh.contains_key(s["ma_shot"].as_str().unwrap()))
        .count();
    assert!(n > 0);

    // Người chốt ảnh tham chiếu cho một nhân vật có trong shot: request phải kèm ảnh đó.
    let (ma_nv, ten_nv) = shots
        .iter()
        .find_map(|s| {
            Some((
                s["ma_shot"].as_str()?,
                s["dien_anh"]["nhan_vat"][0].as_str()?,
            ))
        })
        .expect("có shot có nhân vật");
    let rel_tc = "03_so_tay_the_gioi/bible_dien_anh/tham_chieu/nguoi_chot.png";
    std::fs::create_dir_all(da.p(rel_tc).unwrap().parent().unwrap()).unwrap();
    std::fs::copy(
        da.p(anh.values().next().unwrap()).unwrap(),
        da.p(rel_tc).unwrap(),
    )
    .unwrap();
    let mut cfg = cfg;
    cfg.chung["phim"] = json!({"nhan_vat": {ten_nv: {"ngoai_hinh": "tóc dài buộc đuôi ngựa", "anh_tham_chieu": rel_tc}}});

    // 1. Cổng đóng: từ chối, không gửi gì.
    let ut = qa_thi_giac::uoc_tinh(&cfg, &da);
    assert_eq!(
        (ut["so_shot"].as_u64(), &ut["cong_mo"]),
        (Some(n as u64), &json!(false)),
        "{ut}"
    );
    let loi = qa_thi_giac::chay(&cfg, &da, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("cổng anthropic"), "{loi}");
    assert!(yc.lock().unwrap().is_empty());

    // 2. Mở cổng: giá chưa xác minh -> dừng trước khi gửi.
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("anthropic"),
        Some(5.0),
        Some(1.0),
    )
    .unwrap();
    let mut cfg2 = CauHinh::nap(goc).unwrap();
    cfg2.chung["phim"] = cfg.chung["phim"].clone();
    let loi = qa_thi_giac::chay(&cfg2, &da, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("xác minh"), "{loi}");
    assert!(yc.lock().unwrap().is_empty());
    xac_minh_gia(goc, "anthropic", "claude-haiku-5-5", "Chu Du An").unwrap();
    du_an::dat_ngan_sach(&da, 2.0, "Chu Du An").unwrap();
    let da = DuAn::mo(&da.thu_muc).unwrap();
    let mut cfg = CauHinh::nap(goc).unwrap();
    cfg.chung["phim"] = cfg2.chung["phim"].clone();
    let ut = qa_thi_giac::uoc_tinh(&cfg, &da);
    // Mỗi ảnh tính cận trên 5.000 token: tối thiểu n * 5.000 * 0,1 USD/1M.
    assert!(
        ut["usd_toi_da"].as_f64().unwrap() >= n as f64 * 0.0005,
        "{ut}"
    );

    // 3. Chạy thật (máy giả): mỗi shot một request; ảnh base64 PNG, khung hình trước ảnh tham chiếu.
    let mut tien_do = vec![];
    let kq = qa_thi_giac::chay(&cfg, &da, &mut |s| tien_do.push(s)).unwrap();
    assert_eq!(kq["so_shot"], n, "{kq}");
    assert_eq!(tien_do.len(), n + 1, "{tien_do:?}");
    {
        let ds = yc.lock().unwrap();
        assert_eq!(ds.len(), n);
        for rq in ds.iter() {
            let c = rq["messages"][0]["content"].as_array().unwrap();
            assert_eq!(c[0]["type"], "text");
            assert_eq!(c[1]["source"]["type"], "base64");
            assert_eq!(c[1]["source"]["media_type"], "image/png");
            assert!(c[1]["source"]["data"].as_str().unwrap().len() > 100);
            assert!(rq["system"].as_str().unwrap().contains("giám sát hình ảnh"));
        }
        let co_tc = ds
            .iter()
            .find(|rq| {
                rq["messages"][0]["content"][0]["text"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("\"{ma_nv}\""))
            })
            .unwrap();
        let c = co_tc["messages"][0]["content"].as_array().unwrap();
        assert_eq!(c.len(), 3, "khung hình + 1 ảnh tham chiếu");
        assert!(c[0]["text"].as_str().unwrap().contains(ten_nv));
    }
    // Nhật ký giữ đường dẫn + sha256, không giữ dữ liệu ảnh.
    assert!(
        chua(&da.thu_muc, b"\"base64\"").is_empty(),
        "{:?}",
        chua(&da.thu_muc, b"\"base64\"")
    );
    assert!(
        !chua(&da.thu_muc, b"tep_du_an").is_empty(),
        "nhật ký ghi khối ảnh dạng đường dẫn"
    );

    // 4. Gợi ý hiện trong QA, điểm máy không đổi.
    let qa = qa_phim::danh_gia(&cfg, &da).unwrap();
    let s0 = qa["shots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["ma_shot"] == ma_nv)
        .unwrap();
    assert_eq!(s0["goi_y_ai"]["loi"][0]["tieu_chi"], "hinh_anh", "{s0}");
    assert!(
        s0["loi"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["bang_chung"]["vi_tri"].is_null())
    );
    qa_phim::ghi_bao_cao(&cfg, &da).unwrap();
    let md = std::fs::read_to_string(da.p("13_kiem_dinh_video/tap01_qa_shot.md").unwrap()).unwrap();
    assert!(md.contains("(AI thị giác)"), "{md}");

    // 5. Chạy lại: không gửi thêm (dùng lại kết quả theo dấu vân tay).
    qa_thi_giac::chay(&cfg, &da, &mut |_| {}).unwrap();
    assert_eq!(yc.lock().unwrap().len(), n);

    // 6. Ảnh của shot đổi: gợi ý cũ hết giá trị; chạy lại chỉ gửi đúng shot đó.
    let rel = anh.get(ma_nv).unwrap();
    let mut b = std::fs::read(da.p(rel).unwrap()).unwrap();
    b.extend_from_slice(b"doi");
    std::fs::write(da.p(rel).unwrap(), &b).unwrap();
    assert!(qa_thi_giac::ket_qua_shot(&da, ma_nv, Some(rel)).is_none());
    qa_thi_giac::chay(&cfg, &da, &mut |_| {}).unwrap();
    assert_eq!(yc.lock().unwrap().len(), n + 1);
    assert!(qa_thi_giac::ket_qua_shot(&da, ma_nv, Some(rel)).is_some());

    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
    doi_trang_thai_cong(goc, "dong-api", "Chu Du An", None, None, None).unwrap();
}
