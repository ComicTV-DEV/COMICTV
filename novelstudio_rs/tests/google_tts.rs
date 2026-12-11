//! Giai đoạn 3: bước 6 gọi Google TTS qua một máy chủ GIẢ trên 127.0.0.1 (không mạng, 0 đồng).
//! Kiểm: cổng đóng thì giả lập; cổng mở thì gửi đúng request, kéo dài shot theo giọng, phụ đề và phim
//! khớp, ghi chi phí theo ký tự, chạy lại không gửi lại; lỗi máy chủ thì không gửi lại mù; khóa không lọt.
use base64::Engine;
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::doc_json;
use novelstudio::{du_an, long_tieng, mau, nhap_truyen, quy_trinh};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "AIza-test-KHONG-THAT-987654";

#[derive(Default)]
struct MayGia {
    yeu_cau: Mutex<Vec<(String, Value)>>,
    ep_ma: Mutex<VecDeque<u16>>,
}

/// MP3 thật (sóng sin) dài 0,1 giây mỗi ký tự, để bước 6 phải kéo dài shot.
fn mp3(giay: f64) -> Vec<u8> {
    let d = tempfile::TempDir::new().unwrap();
    let p = d.path().join("a.mp3");
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg(format!(
            "sine=frequency=440:duration={giay:.2}:sample_rate=24000"
        ))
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
            m.yeu_cau.lock().unwrap().push((dau, rq.clone()));
            let ma = m.ep_ma.lock().unwrap().pop_front().unwrap_or(200);
            let tl = if ma == 200 {
                let n = rq["input"]["text"].as_str().unwrap_or("").chars().count();
                let a = base64::engine::general_purpose::STANDARD.encode(mp3(n as f64 * 0.1));
                json!({"audioContent": a})
            } else {
                json!({"error": {"code": ma, "message": "lỗi giả", "status": "UNAVAILABLE"}})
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
fn buoc_6_long_tieng_google_qua_cong() {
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
        std::env::set_var("NOVELSTUDIO_GOOGLE_TTS_URL", &url);
        std::env::set_var("GOOGLE_TTS_API_KEY", KHOA);
        std::env::set_var("NOVELSTUDIO_BI_MAT", "/khong/ton/tai.env");
    }
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);

    // 1. Cổng đóng: giọng giả lập, không gửi gì. Cấu hình cũ chưa có mục google_tts vẫn mở cổng được.
    let cfg = CauHinh::nap(goc).unwrap();
    let a = du_an_mau(&cfg, "NV911");
    for b in ["bible", "nhan_vat", "kich_ban", "hinh", "long_tieng"] {
        quy_trinh::chay_buoc(&cfg, &a, b).unwrap();
    }
    assert!(!long_tieng::dung_tts(&cfg));
    assert_eq!(long_tieng::uoc_tinh(&cfg, &a)["che_do"], "gia_lap");
    let lt = doc_json(&a.p(quy_trinh::CAC_BUOC[5].moc).unwrap()).unwrap();
    assert_eq!(lt["nguon_tao"], "gia_lap");
    assert!(may.yeu_cau.lock().unwrap().is_empty());

    // 2. Mở cổng: giá chưa xác minh rồi thiếu ngân sách -> chặn trước khi gửi.
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("google_tts"),
        Some(1.0),
        Some(0.05),
    )
    .unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    assert!(long_tieng::dung_tts(&cfg));
    let loi = quy_trinh::chay_buoc(&cfg, &a, "long_tieng")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chưa được xác minh"), "{loi}");
    xac_minh_gia(goc, "google_tts", "wavenet", "Chu Du An").unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let loi = quy_trinh::chay_buoc(&cfg, &a, "long_tieng")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("ngân sách"), "{loi}");
    assert!(may.yeu_cau.lock().unwrap().is_empty());

    // 3. Đủ điều kiện: mỗi shot có lời một request, giọng thật, shot kéo dài theo lời đọc.
    du_an::dat_ngan_sach(&a, 1.0, "Chu Du An").unwrap();
    let a = DuAn::mo(&a.thu_muc).unwrap();
    let shots = doc_json(&a.p(quy_trinh::CAC_BUOC[3].moc).unwrap()).unwrap()["shots"]
        .as_array()
        .unwrap()
        .clone();
    let ut = long_tieng::uoc_tinh(&cfg, &a);
    assert_eq!(ut["che_do"], "google_tts", "{ut}");
    assert_eq!(ut["co_khoa"], true);
    assert_eq!(ut["so_cau"], shots.len(), "{ut}");
    let kq = quy_trinh::chay_buoc(&cfg, &a, "long_tieng").unwrap();
    assert_eq!(kq["che_do"], "google_tts");
    let so_gui = shots.len();
    {
        let yc = may.yeu_cau.lock().unwrap();
        assert_eq!(yc.len(), so_gui);
        let (dau, rq) = &yc[0];
        let dau = dau.to_lowercase();
        assert!(dau.starts_with("post /v1/text:synthesize "), "{dau}");
        assert!(dau.contains(&format!("x-goog-api-key: {}", KHOA.to_lowercase())));
        assert!(!dau.contains("key="), "khóa không được nằm trong URL");
        assert!(rq.get("model").is_none(), "không gửi trường nội bộ: {rq}");
        assert_eq!(rq["voice"]["name"], "vi-VN-Wavenet-A");
        assert_eq!(rq["voice"]["languageCode"], "vi-VN");
        assert_eq!(rq["audioConfig"]["audioEncoding"], "MP3");
        assert_eq!(rq["input"]["text"], shots[0]["loi_dan"]);
    }
    let lt = doc_json(&a.p(quy_trinh::CAC_BUOC[5].moc).unwrap()).unwrap();
    assert_eq!(lt["nguon_tao"], "google_tts");
    // Shot có lời dài hơn kịch bản phải được kéo dài để đọc kịp.
    for (s, m) in shots.iter().zip(lt["shots"].as_array().unwrap()) {
        let n = s["loi_dan"].as_str().unwrap().chars().count() as f64;
        let d = m["thoi_luong"].as_f64().unwrap();
        assert!(d >= s["thoi_luong"].as_f64().unwrap());
        assert!(d >= n * 0.1 + 0.7, "{} {d} < {}", s["ma_shot"], n * 0.1);
    }
    let cp = su_kien(&a, "chi_phi_thuc_te");
    assert_eq!(cp.len(), so_gui);
    let ky_tu = shots[0]["loi_dan"].as_str().unwrap().chars().count() as f64;
    let usd = cp[0]["du_lieu"]["usd"].as_f64().unwrap();
    assert!((usd - ky_tu * 4.0 / 1e6).abs() < 1e-6, "{usd}");

    // Chạy lại cùng nội dung: dùng lại, không gửi thêm, không tính tiền lần hai.
    quy_trinh::chay_buoc(&cfg, &a, "long_tieng").unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), so_gui);
    assert_eq!(su_kien(&a, "chi_phi_thuc_te").len(), so_gui);

    // 4. Dựng phim dùng độ dài mới; video dài bằng tổng lời đọc.
    quy_trinh::chay_buoc(&cfg, &a, "dung_phim").unwrap();
    let tl = doc_json(&a.p("12_dung_phim_va_render/tap01_timeline.json").unwrap()).unwrap();
    // Mới một phần thật: video vẫn là giả lập, nêu rõ phần nào còn giả lập.
    assert_eq!(tl["nguon_tao"], "gia_lap");
    assert_eq!(tl["nguon_thanh_phan"]["long_tieng"], "google_tts");
    assert!(
        !tl["phan_gia_lap"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "lồng tiếng")
    );
    for (s, m) in tl["shots"]
        .as_array()
        .unwrap()
        .iter()
        .zip(lt["shots"].as_array().unwrap())
    {
        assert_eq!(s["thoi_luong"], m["thoi_luong"]);
    }

    // 5. Sửa kịch bản sau khi lồng tiếng: dựng phim bị chặn, không ghép lời lệch hình.
    let p_kb = a.p(quy_trinh::CAC_BUOC[3].moc).unwrap();
    let mut kb = doc_json(&p_kb).unwrap();
    kb["shots"][0]["loi_dan"] = json!("Một câu hoàn toàn khác.");
    std::fs::write(&p_kb, kb.to_string()).unwrap();
    let loi = quy_trinh::chay_buoc(&cfg, &a, "dung_phim")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chạy lại bước 6"), "{loi}");

    // 6. Lồng tiếng lại câu mới, máy chủ trả 503 -> outcome_unknown, chạy lại không gửi lại mù.
    may.ep_ma.lock().unwrap().push_back(503);
    let loi = quy_trinh::chay_buoc(&cfg, &a, "long_tieng")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("outcome_unknown"), "{loi}");
    assert_eq!(may.yeu_cau.lock().unwrap().len(), so_gui + 1);
    let _ = quy_trinh::chay_buoc(&cfg, &a, "long_tieng").unwrap_err();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), so_gui + 1);

    // Khóa không lọt vào bất kỳ file nào của dự án.
    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
}
