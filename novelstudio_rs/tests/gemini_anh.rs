//! Giai đoạn 4: bước 5 gọi Gemini tạo ảnh qua một máy chủ GIẢ trên 127.0.0.1 (không mạng, 0 đồng).
//! Kiểm: cổng đóng thì giả lập; cổng mở thì gửi đúng request, lưu ảnh, dựng phim dùng ảnh thật, ghi chi phí
//! theo ảnh, chạy lại không gửi lại; bị chặn an toàn thì dừng chờ người xem; khóa không lọt.
use base64::Engine;
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::doc_json;
use novelstudio::{bible_phim, du_an, hinh_anh, mau, nhap_truyen, quy_trinh};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "AIza-test-GEMINI-KHONG-THAT-123";

#[derive(Default)]
struct MayGia {
    yeu_cau: Mutex<Vec<(String, Value)>>,
    /// "anh" (mặc định) | "an_toan" | mã HTTP lỗi.
    kich_ban: Mutex<VecDeque<String>>,
}

/// PNG thật 1344x768 (khung 16:9 của Gemini) tạo bằng FFmpeg.
fn png() -> Vec<u8> {
    let d = tempfile::TempDir::new().unwrap();
    let p = d.path().join("a.png");
    let ok = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=1344x768",
            "-frames:v",
            "1",
        ])
        .arg(&p)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    std::fs::read(p).unwrap()
}

fn bat_may_gia() -> (Arc<MayGia>, String) {
    let nghe = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", nghe.local_addr().unwrap().port());
    let may = Arc::new(MayGia::default());
    let m = may.clone();
    let anh = base64::engine::general_purpose::STANDARD.encode(png());
    std::thread::spawn(move || {
        for s in nghe.incoming().flatten() {
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut dau, mut dai) = (String::new(), 0usize);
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
            m.yeu_cau.lock().unwrap().push((dau, rq));
            let kb = m
                .kich_ban
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or("anh".into());
            let (ma, tl) = match kb.as_str() {
                "anh" => (
                    200,
                    json!({"candidates": [{"finishReason": "STOP", "content": {"parts": [
                    {"inlineData": {"mimeType": "image/png", "data": anh}}]}}]}),
                ),
                "an_toan" => (
                    200,
                    json!({"candidates": [{"finishReason": "IMAGE_SAFETY", "content": {"parts": []}}]}),
                ),
                x => (
                    x.parse().unwrap(),
                    json!({"error": {"code": 503, "message": "lỗi giả"}}),
                ),
            };
            let tl = tl.to_string();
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

fn su_kien(da: &DuAn, loai: &str) -> Vec<Value> {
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
fn buoc_5_anh_gemini_qua_cong() {
    if std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("bỏ qua: máy không có ffmpeg");
        return;
    }
    let (may, url) = bat_may_gia();
    // SAFETY: test duy nhất trong file, đặt biến trước khi tạo luồng gọi API.
    unsafe {
        std::env::set_var("NOVELSTUDIO_GEMINI_URL", &url);
        std::env::set_var("GEMINI_API_KEY", KHOA);
        std::env::set_var("NOVELSTUDIO_BI_MAT", "/khong/ton/tai.env");
    }
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);

    // 1. Cổng đóng: ảnh giả lập, không gửi gì. Cấu hình cũ chưa có mục gemini_anh vẫn mở cổng được.
    let cfg = CauHinh::nap(goc).unwrap();
    let a = du_an_mau(&cfg, "NV912");
    for b in ["bible", "nhan_vat", "kich_ban", "hinh", "long_tieng"] {
        quy_trinh::chay_buoc(&cfg, &a, b).unwrap();
    }
    assert!(!hinh_anh::dung_gemini(&cfg));
    assert_eq!(hinh_anh::uoc_tinh(&cfg, &a)["che_do"], "gia_lap");
    let hinh = doc_json(&a.p(quy_trinh::CAC_BUOC[4].moc).unwrap()).unwrap();
    assert_eq!(hinh["nguon_tao"], "gia_lap");
    assert!(may.yeu_cau.lock().unwrap().is_empty());

    // 2. Mở cổng: giá chưa xác minh rồi thiếu ngân sách -> chặn trước khi gửi.
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("gemini_anh"),
        Some(2.0),
        Some(0.2),
    )
    .unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    assert!(hinh_anh::dung_gemini(&cfg));
    let loi = quy_trinh::chay_buoc(&cfg, &a, "hinh")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chưa được xác minh"), "{loi}");
    xac_minh_gia(
        goc,
        "gemini_anh",
        "gemini-3.1-flash-lite-image",
        "Chu Du An",
    )
    .unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let loi = quy_trinh::chay_buoc(&cfg, &a, "hinh")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("ngân sách"), "{loi}");
    assert!(may.yeu_cau.lock().unwrap().is_empty());

    // 3. Đủ điều kiện: mỗi shot một request, ảnh lưu đúng, chi phí theo ảnh.
    du_an::dat_ngan_sach(&a, 2.0, "Chu Du An").unwrap();
    let a = DuAn::mo(&a.thu_muc).unwrap();
    let shots = doc_json(&a.p(quy_trinh::CAC_BUOC[3].moc).unwrap()).unwrap()["shots"]
        .as_array()
        .unwrap()
        .clone();
    let ut = hinh_anh::uoc_tinh(&cfg, &a);
    assert_eq!(ut["che_do"], "gemini_anh", "{ut}");
    assert_eq!(ut["co_khoa"], true);
    assert_eq!(ut["so_anh"], shots.len(), "{ut}");
    let kq = quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap();
    assert_eq!(kq["che_do"], "gemini_anh");
    let so_gui = shots.len();
    {
        let yc = may.yeu_cau.lock().unwrap();
        assert_eq!(yc.len(), so_gui);
        let (dau, rq) = &yc[1];
        let dau = dau.to_lowercase();
        assert!(
            dau.starts_with("post /v1beta/models/gemini-3.1-flash-lite-image:generatecontent "),
            "{dau}"
        );
        assert!(dau.contains(&format!("x-goog-api-key: {}", KHOA.to_lowercase())));
        assert!(!dau.contains("key="), "khóa không được nằm trong URL");
        assert!(rq.get("model").is_none(), "không gửi trường nội bộ: {rq}");
        assert_eq!(
            rq["generationConfig"]["responseModalities"],
            json!(["IMAGE"])
        );
        assert_eq!(rq["generationConfig"]["imageConfig"]["aspectRatio"], "16:9");
        let p = rq["contents"][0]["parts"][0]["text"].as_str().unwrap();
        assert!(p.contains(shots[1]["loi_dan"].as_str().unwrap()), "{p}");
    }
    let hinh = doc_json(&a.p(quy_trinh::CAC_BUOC[4].moc).unwrap()).unwrap();
    assert_eq!(hinh["nguon_tao"], "gemini_anh");
    for t in hinh["tai_san"].as_array().unwrap() {
        let rel = t["anh"].as_str().unwrap();
        assert!(rel.ends_with("_keyframe.png"), "{rel}");
        assert!(
            std::fs::read(a.p(rel).unwrap())
                .unwrap()
                .starts_with(b"\x89PNG")
        );
    }
    let cp = su_kien(&a, "chi_phi_thuc_te");
    assert_eq!(cp.len(), so_gui);
    let usd = cp[0]["du_lieu"]["usd"].as_f64().unwrap();
    // Một ảnh $0,034 cộng token prompt ($0,5 / 1 triệu; máy giả không báo số token nên tính theo byte).
    assert!(usd > 0.034 && usd < 0.0345, "{usd}");

    // Chạy lại cùng nội dung: dùng lại, không gửi thêm, không tính tiền lần hai.
    quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), so_gui);
    assert_eq!(su_kien(&a, "chi_phi_thuc_te").len(), so_gui);

    // 4. Dựng phim dùng ảnh thật.
    quy_trinh::chay_buoc(&cfg, &a, "dung_phim").unwrap();
    let tl = doc_json(&a.p("12_dung_phim_va_render/tap01_timeline.json").unwrap()).unwrap();
    // Mới một phần thật: video vẫn là giả lập, nêu rõ phần nào còn giả lập.
    assert_eq!(tl["nguon_tao"], "gia_lap");
    assert_eq!(tl["nguon_thanh_phan"]["hinh"], "gemini_anh");
    assert!(
        !tl["phan_gia_lap"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "hình")
    );
    for (s, t) in tl["shots"]
        .as_array()
        .unwrap()
        .iter()
        .zip(hinh["tai_san"].as_array().unwrap())
    {
        assert_eq!(s["nguon"], t["anh"]);
    }

    // 4b. Ảnh tham chiếu nhân vật (giai đoạn 2): Gemini vẽ tờ turnaround cho nhân vật trong Character Bible;
    // Bible nhận ảnh; bước 5 vẽ lại shot có nhân vật đó, gửi kèm ảnh (inlineData) trước lời mô tả.
    // Kịch bản giả lập không tả ngoại hình: người chốt ngoại hình trong Cài đặt (phim.nhan_vat).
    let mut cfg = CauHinh::nap(goc).unwrap();
    cfg.chung["phim"] = json!({"nhan_vat": {"Hà Mai": {"ngoai_hinh": "cô gái 17 tuổi, tóc đen dài buộc đuôi ngựa, áo len xanh", "mau_nhan_dang": "#2255aa"}}});
    let ut = hinh_anh::uoc_tinh_tham_chieu(&cfg, &a).unwrap();
    let n_nv = ut["so_nhan_vat"].as_u64().unwrap() as usize;
    assert!(n_nv >= 1, "{ut}");
    let truoc = may.yeu_cau.lock().unwrap().len();
    let kq = hinh_anh::tao_tham_chieu(&cfg, &a).unwrap();
    assert_eq!(kq["so_anh"], n_nv, "{kq}");
    {
        let yc = may.yeu_cau.lock().unwrap();
        assert_eq!(yc.len(), truoc + n_nv);
        let p = yc[truoc].1["contents"][0]["parts"][0]["text"]
            .as_str()
            .unwrap();
        assert!(
            p.contains("reference sheet") && p.contains("back view"),
            "{p}"
        );
    }
    let nv = bible_phim::dung(&cfg, &a)
        .unwrap()
        .into_iter()
        .find(|(m, _)| *m == "nhan_vat")
        .unwrap()
        .1;
    let co_anh: Vec<&Value> = nv["nhan_vat"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["anh_tham_chieu_nguon"] == "tao_boi_app")
        .collect();
    assert_eq!(co_anh.len(), n_nv, "{nv}");
    assert!(co_anh.iter().all(|n| {
        !n["can_bo_sung"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "anh_tham_chieu")
    }));
    // Chạy lại không đổi gì: dùng lại, không gửi thêm.
    hinh_anh::tao_tham_chieu(&cfg, &a).unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc + n_nv);
    // Shot 2 có Hà Mai trong khung.
    let p_kb = a.p(quy_trinh::CAC_BUOC[3].moc).unwrap();
    let mut kb = doc_json(&p_kb).unwrap();
    kb["shots"][1]["dien_anh"]["nhan_vat"] = json!(["Hà Mai"]);
    std::fs::write(&p_kb, kb.to_string()).unwrap();
    let truoc = may.yeu_cau.lock().unwrap().len();
    quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap();
    {
        let yc = may.yeu_cau.lock().unwrap();
        let moi = &yc[truoc..];
        assert!(
            !moi.is_empty(),
            "shot có nhân vật phải vẽ lại kèm ảnh tham chiếu"
        );
        for (_, rq) in moi {
            let phan = rq["contents"][0]["parts"].as_array().unwrap();
            assert!(
                phan[0]["inlineData"]["data"].as_str().unwrap().len() > 100,
                "{}",
                phan.len()
            );
            assert_eq!(phan[0]["inlineData"]["mimeType"], "image/png");
            let chu = phan.last().unwrap()["text"].as_str().unwrap();
            assert!(
                chu.contains("reference sheets show the exact look of"),
                "{chu}"
            );
            assert!(
                rq.get("anh_tham_chieu").is_none(),
                "không gửi trường nội bộ"
            );
        }
    }
    let so_gui = may.yeu_cau.lock().unwrap().len();

    // 5. Sửa mô tả một shot, Gemini chặn an toàn: dừng chờ người xem, không tính tiền, không gửi lại.
    let p_kb = a.p(quy_trinh::CAC_BUOC[3].moc).unwrap();
    let mut kb = doc_json(&p_kb).unwrap();
    kb["shots"][0]["loi_dan"] = json!("Một cảnh hoàn toàn khác.");
    std::fs::write(&p_kb, kb.to_string()).unwrap();
    may.kich_ban.lock().unwrap().push_back("an_toan".into());
    let loi = quy_trinh::chay_buoc(&cfg, &a, "hinh")
        .unwrap_err()
        .to_string();
    assert!(
        loi.contains("blocked_review") || loi.contains("TuChoiAnToan"),
        "{loi}"
    );
    assert_eq!(may.yeu_cau.lock().unwrap().len(), so_gui + 1);
    // Ảnh bị chặn: không tính tiền ảnh, chỉ token prompt.
    let usd = su_kien(&a, "chi_phi_thuc_te").last().unwrap()["du_lieu"]["usd"]
        .as_f64()
        .unwrap();
    assert!(usd > 0.0 && usd < 0.001, "{usd}");
    let _ = quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap_err();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), so_gui + 1);

    // 6. Shot khác, máy chủ 503 -> outcome_unknown, chạy lại không gửi lại mù.
    kb["shots"][0]["loi_dan"] = json!("Thêm một cảnh nữa.");
    std::fs::write(&p_kb, kb.to_string()).unwrap();
    may.kich_ban.lock().unwrap().push_back("503".into());
    let loi = quy_trinh::chay_buoc(&cfg, &a, "hinh")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("outcome_unknown"), "{loi}");
    let _ = quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap_err();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), so_gui + 2);

    // Khóa không lọt vào bất kỳ file nào của dự án.
    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
}
