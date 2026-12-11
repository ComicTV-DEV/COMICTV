//! Giai đoạn 4b: bước 5 làm clip Kling cho shot cao trào, qua một máy chủ GIẢ trên 127.0.0.1
//! (giả cả Gemini lẫn Kling; không mạng, 0 đồng). Kiểm: cổng Kling đóng thì không gửi; mở thì gửi
//! đúng ảnh, chờ xong, tải clip không kèm khóa, dựng phim dùng clip, chi phí theo giây, chạy lại không gửi lại.
use base64::Engine;
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::doc_json;
use novelstudio::{du_an, hinh_anh, mau, nhap_truyen, quy_trinh};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA_GEMINI: &str = "AIza-test-GEMINI-KHONG-THAT-555";
const KHOA_KLING: &str = "kling-test-KHONG-THAT-777";

#[derive(Default)]
struct MayGia {
    /// (dòng đầu + header, thân JSON)
    yeu_cau: Mutex<Vec<(String, Value)>>,
    so_lan_hoi: Mutex<u32>,
}

fn ff(args: &[&str]) -> Vec<u8> {
    let d = tempfile::TempDir::new().unwrap();
    let p = d.path().join(args[args.len() - 1]);
    let ok = std::process::Command::new("ffmpeg")
        .args(["-v", "error"])
        .args(&args[..args.len() - 1])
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
    let b64 = base64::engine::general_purpose::STANDARD;
    let anh = b64.encode(ff(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=1344x768",
        "-frames:v",
        "1",
        "a.png",
    ]));
    // Clip 2 giây: ngắn hơn shot để kiểm giữ khung cuối.
    let mp4 = ff(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=1280x720:r=24:d=2",
        "-pix_fmt",
        "yuv420p",
        "c.mp4",
    ]);
    let goc = url.clone();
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
            m.yeu_cau.lock().unwrap().push((dau.clone(), rq));
            let dong = dau.lines().next().unwrap_or("").to_string();
            let (kieu, than): (&str, Vec<u8>) = if dong.contains(":generateContent") {
                (
                    "application/json",
                    json!({"candidates": [{"content": {"parts": [
                    {"inlineData": {"mimeType": "image/png", "data": anh}}]}}]})
                    .to_string()
                    .into_bytes(),
                )
            } else if dong.starts_with("POST /v1/videos/image2video ") {
                let n = m.yeu_cau.lock().unwrap().len();
                (
                    "application/json",
                    json!({"code": 0, "message": "SUCCEED",
                    "data": {"task_id": format!("t{n}"), "task_status": "submitted"}})
                    .to_string()
                    .into_bytes(),
                )
            } else if let Some(id) = dong.strip_prefix("GET /v1/videos/image2video/") {
                let id = id.split(' ').next().unwrap().to_string();
                let n = {
                    let mut h = m.so_lan_hoi.lock().unwrap();
                    *h += 1;
                    *h
                };
                // Lần hỏi lẻ: đang làm; lần chẵn: xong.
                let v = if n % 2 == 1 {
                    json!({"code": 0, "data": {"task_id": id, "task_status": "processing"}})
                } else {
                    json!({"code": 0, "data": {"task_id": id, "task_status": "succeed",
                        "task_result": {"videos": [{"id": "v", "url": format!("{goc}/tai/{id}.mp4"), "duration": "5"}]}}})
                };
                ("application/json", v.to_string().into_bytes())
            } else if dong.starts_with("GET /tai/") {
                ("video/mp4", mp4.clone())
            } else {
                ("text/plain", b"?".to_vec())
            };
            let mut s = s;
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\ncontent-type: {kieu}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                than.len()
            );
            let _ = s.write_all(&than);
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
            .windows(KHOA_KLING.len())
            .any(|w| w == KHOA_KLING.as_bytes())
        {
            ds.push(p.display().to_string());
        }
    }
    ds
}

fn dem(may: &MayGia, dau: &str) -> usize {
    may.yeu_cau
        .lock()
        .unwrap()
        .iter()
        .filter(|(d, _)| d.starts_with(dau))
        .count()
}

#[test]
fn buoc_5_clip_kling_cho_shot_cao_trao() {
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
        std::env::set_var("NOVELSTUDIO_KLING_URL", &url);
        std::env::set_var("NOVELSTUDIO_KLING_NHIP_MS", "10");
        std::env::set_var("GEMINI_API_KEY", KHOA_GEMINI);
        std::env::set_var("KLING_API_KEY", KHOA_KLING);
        std::env::set_var("NOVELSTUDIO_BI_MAT", "/khong/ton/tai.env");
    }
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    // Kịch bản giả lập không có cờ cao trào: chọn tay 2 shot.
    let p_cfg = goc.join("01_cau_hinh/cau_hinh.json");
    let mut c = doc_json(&p_cfg).unwrap();
    c["wf4"] = json!({"clip_shot": ["C01S01", "C02S02"]});
    std::fs::write(&p_cfg, c.to_string()).unwrap();

    let cfg = CauHinh::nap(goc).unwrap();
    let a = du_an_mau(&cfg, "NV913");
    for b in ["bible", "nhan_vat", "kich_ban", "long_tieng"] {
        quy_trinh::chay_buoc(&cfg, &a, b).unwrap();
    }
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("gemini_anh"),
        Some(5.0),
        Some(1.0),
    )
    .unwrap();
    xac_minh_gia(
        goc,
        "gemini_anh",
        "gemini-3.1-flash-lite-image",
        "Chu Du An",
    )
    .unwrap();
    du_an::dat_ngan_sach(&a, 5.0, "Chu Du An").unwrap();
    let a = DuAn::mo(&a.thu_muc).unwrap();

    // 1. Cổng Kling đóng: chỉ ảnh, không gửi gì tới Kling.
    let cfg = CauHinh::nap(goc).unwrap();
    assert!(hinh_anh::uoc_tinh(&cfg, &a).get("clip").is_none());
    quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap();
    let so_anh = dem(&may, "POST /v1beta/");
    assert!(so_anh > 2);
    assert_eq!(dem(&may, "POST /v1/videos"), 0);

    // 2. Mở cổng Kling, giá chưa xác minh: chặn trước khi gửi gì (kể cả không vẽ lại ảnh).
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("kling"),
        Some(5.0),
        Some(1.0),
    )
    .unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let loi = quy_trinh::chay_buoc(&cfg, &a, "hinh")
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chưa được xác minh"), "{loi}");
    assert_eq!(dem(&may, "POST /v1/videos"), 0);
    xac_minh_gia(goc, "kling", "kling-v3-std", "Chu Du An").unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let ut = hinh_anh::uoc_tinh(&cfg, &a);
    assert_eq!(ut["clip"]["so_clip"], 2, "{ut}");
    assert!(
        (ut["clip"]["usd_toi_da"].as_f64().unwrap() - 0.84).abs() < 1e-9,
        "{ut}"
    );

    // 3. Chạy: ảnh dùng lại (không vẽ lại), 2 clip gửi đúng ảnh, chờ xong, tải không kèm khóa.
    let kq = quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap();
    assert_eq!(kq["so_clip"], 2, "{kq}");
    assert_eq!(dem(&may, "POST /v1beta/"), so_anh);
    assert_eq!(dem(&may, "POST /v1/videos/image2video "), 2);
    let hinh = doc_json(&a.p(quy_trinh::CAC_BUOC[4].moc).unwrap()).unwrap();
    {
        let yc = may.yeu_cau.lock().unwrap();
        let (dau, rq) = yc
            .iter()
            .find(|(d, _)| d.starts_with("POST /v1/videos/image2video "))
            .unwrap();
        assert!(dau.to_lowercase().contains(&format!(
            "authorization: bearer {}",
            KHOA_KLING.to_lowercase()
        )));
        assert_eq!(rq["model_name"], "kling-v3");
        assert_eq!(rq["mode"], "std");
        assert_eq!(rq["duration"], "5");
        assert_eq!(rq["sound"], "off");
        let t = &hinh["tai_san"][1];
        assert_eq!(t["ma_shot"], "C01S01");
        let anh = std::fs::read(a.p(t["anh"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(
            rq["image"],
            base64::engine::general_purpose::STANDARD.encode(anh)
        );
        for (d, _) in yc.iter().filter(|(d, _)| d.starts_with("GET /tai/")) {
            assert!(
                !d.to_lowercase().contains("authorization"),
                "tải clip không được kèm khóa"
            );
        }
    }
    let clip: Vec<&Value> = hinh["tai_san"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t.get("clip").is_some())
        .collect();
    assert_eq!(clip.len(), 2);
    for t in &clip {
        let b = std::fs::read(a.p(t["clip"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(&b[4..8], b"ftyp");
    }
    let cp: Vec<f64> = su_kien(&a, "chi_phi_thuc_te")
        .iter()
        .filter(|e| {
            e["du_lieu"]["nha_cung_cap"] == "kling" || e["du_lieu"].to_string().contains("kling")
        })
        .filter_map(|e| e["du_lieu"]["usd"].as_f64())
        .collect();
    assert_eq!(cp.len(), 2, "{cp:?}");
    assert!(cp.iter().all(|u| (u - 0.42).abs() < 1e-9), "{cp:?}");

    // Chạy lại: không gửi gì thêm.
    let truoc = may.yeu_cau.lock().unwrap().len();
    quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc);

    // 4. Dựng phim: shot có clip dựng bằng clip; video đủ độ dài dù clip ngắn hơn shot.
    let kq = quy_trinh::chay_buoc(&cfg, &a, "dung_phim").unwrap();
    let tl = doc_json(&a.p("12_dung_phim_va_render/tap01_timeline.json").unwrap()).unwrap();
    let video: Vec<&Value> = tl["shots"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["loai"] == "video")
        .collect();
    assert_eq!(video.len(), 2);
    assert_eq!(video[0]["ma_shot"], "C01S01");
    assert!(video[0]["nguon"].as_str().unwrap().ends_with("_clip.mp4"));
    let tong: f64 = tl["shots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["thoi_luong"].as_f64().unwrap())
        .sum::<f64>()
        - 0.5 * (tl["shots"].as_array().unwrap().len() - 1) as f64;
    let thuc = kq["thoi_luong_giay"].as_f64().unwrap();
    assert!((thuc - tong).abs() < 0.3, "phim {thuc}s, timeline {tong}s");

    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
}
