//! Giai đoạn 5: phủ phong cách AI lên animatic Blender, qua một máy chủ GIẢ trên 127.0.0.1 (giả cả Gemini
//! lẫn Kling; không mạng, 0 đồng). Kiểm: cổng đóng thì không gửi; giá chưa xác minh thì chặn; mở thì Gemini
//! nhận khung animatic làm ảnh đầu, Kling nhận khung đầu và khung cuối đã vẽ; chạy lại không gửi lại; dựng phim
//! thay khối bằng clip đã phủ, nhãn nguồn đúng; animatic đổi thì báo cũ; khóa không lọt vào dự án.
use base64::Engine;
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::{doc_json, ghi_json_nguyen_tu};
use novelstudio::{du_an, dung_3d, mau, nhap_truyen, phu_phong_cach, quy_trinh};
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
fn phu_phong_cach_len_animatic() {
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
    let p_cfg = goc.join("01_cau_hinh/cau_hinh.json");
    let mut c = doc_json(&p_cfg).unwrap();
    c["wf7"] = json!({"dung_3d": true});
    // Kịch bản giả lập không có cờ cao trào: chọn tay 1 shot.
    // Khung cuối bật tay (mặc định chỉ bật với Kling -pro).
    c["phim3d"] = json!({"phu_shot": ["C01S01"], "phu_khung_cuoi": true});
    std::fs::write(&p_cfg, c.to_string()).unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let a = du_an_mau(&cfg, "NV915");
    for b in ["bible", "nhan_vat", "kich_ban", "long_tieng"] {
        quy_trinh::chay_buoc(&cfg, &a, b).unwrap();
    }

    // Animatic giả nhưng khớp kế hoạch cảnh hiện tại (dấu băm từng shot), khung đầu khác khung cuối.
    let mp4 = ff(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=1280x720:r=24:d=2",
        "-pix_fmt",
        "yuv420p",
        "a.mp4",
    ]);
    let kh = dung_3d::ke_hoach(&cfg, &a).unwrap();
    let mut ds = vec![];
    for sh in kh["shots"].as_array().unwrap() {
        let ma = sh["ma_shot"].as_str().unwrap();
        let rel = format!("{}/{ma}.mp4", dung_3d::THU_MUC);
        std::fs::create_dir_all(a.p(&rel).unwrap().parent().unwrap()).unwrap();
        std::fs::write(a.p(&rel).unwrap(), &mp4).unwrap();
        ds.push(json!({"ma_shot": ma, "bam": sh["bam"], "clip": rel}));
    }
    assert!(ds.len() > 2);
    ghi_json_nguyen_tu(&a.p(dung_3d::REL_KET_QUA).unwrap(), &json!({"shots": ds})).unwrap();

    // 1. Cổng đóng: báo rõ, không gửi gì.
    let ut = phu_phong_cach::uoc_tinh(&cfg, &a);
    assert_eq!(ut["cong_mo"], false, "{ut}");
    assert_eq!(ut["so_shot"], 1, "{ut}");
    let loi = phu_phong_cach::tao(&cfg, &a, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("cổng"), "{loi}");
    assert_eq!(may.yeu_cau.lock().unwrap().len(), 0);

    // 2. Mở cả hai cổng, giá Kling chưa xác minh: chặn trước khi gửi gì.
    for ncc in ["gemini_anh", "kling"] {
        doi_trang_thai_cong(goc, "mo-api", "Chu Du An", Some(ncc), Some(5.0), Some(1.0)).unwrap();
    }
    xac_minh_gia(
        goc,
        "gemini_anh",
        "gemini-3.1-flash-lite-image",
        "Chu Du An",
    )
    .unwrap();
    du_an::dat_ngan_sach(&a, 5.0, "Chu Du An").unwrap();
    let a = DuAn::mo(&a.thu_muc).unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let loi = phu_phong_cach::tao(&cfg, &a, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chưa được xác minh"), "{loi}");
    assert_eq!(may.yeu_cau.lock().unwrap().len(), 0);
    xac_minh_gia(goc, "kling", "kling-v3-std", "Chu Du An").unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let ut = phu_phong_cach::uoc_tinh(&cfg, &a);
    assert_eq!(ut["cong_mo"], true, "{ut}");
    assert!(ut["usd_toi_da"].as_f64().unwrap() > 0.42, "{ut}");

    // 3. Chạy: 2 ảnh Gemini (khung đầu, khung cuối) + 1 clip Kling.
    let kq = phu_phong_cach::tao(&cfg, &a, &mut |_| {}).unwrap();
    assert_eq!(kq["so_shot"], 1, "{kq}");
    assert_eq!(dem(&may, "POST /v1beta/"), 2);
    assert_eq!(dem(&may, "POST /v1/videos/image2video "), 1);
    let b64 = base64::engine::general_purpose::STANDARD;
    let thu_muc = phu_phong_cach::THU_MUC;
    {
        let yc = may.yeu_cau.lock().unwrap();
        let gem: Vec<&Value> = yc
            .iter()
            .filter(|(d, _)| d.starts_with("POST /v1beta/"))
            .map(|(_, r)| r)
            .collect();
        for (i, ten) in ["dau", "cuoi"].iter().enumerate() {
            let goc_khung = std::fs::read(
                a.p(&format!("{thu_muc}/_khung_goc/C01S01_{ten}.png"))
                    .unwrap(),
            )
            .unwrap();
            let anh: Vec<&str> = gem[i]["contents"][0]["parts"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|p| p["inlineData"]["data"].as_str())
                .collect();
            assert_eq!(
                b64.decode(anh[0]).unwrap(),
                goc_khung,
                "ảnh kèm đầu tiên là khung animatic {ten}"
            );
            let txt = gem[i].to_string();
            assert!(txt.contains("3D layout render"), "{txt}");
        }
        let (dau, rq) = yc
            .iter()
            .find(|(d, _)| d.starts_with("POST /v1/videos/image2video "))
            .unwrap();
        assert!(dau.to_lowercase().contains(&format!(
            "authorization: bearer {}",
            KHOA_KLING.to_lowercase()
        )));
        assert_eq!(rq["model_name"], "kling-v3");
        let ket = doc_json(&a.p(phu_phong_cach::REL_KET_QUA).unwrap()).unwrap();
        let s0 = &ket["shots"][0];
        let ve_dau = std::fs::read(a.p(s0["khung_dau"].as_str().unwrap()).unwrap()).unwrap();
        let ve_cuoi = std::fs::read(a.p(s0["khung_cuoi"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(b64.decode(rq["image"].as_str().unwrap()).unwrap(), ve_dau);
        assert_eq!(
            b64.decode(rq["image_tail"].as_str().unwrap()).unwrap(),
            ve_cuoi,
            "khung cuối đã vẽ gửi làm image_tail"
        );
    }
    let ket = doc_json(&a.p(phu_phong_cach::REL_KET_QUA).unwrap()).unwrap();
    let rel_clip_phu = ket["shots"][0]["clip"].as_str().unwrap().to_string();
    assert!(rel_clip_phu.starts_with(&format!("{thu_muc}/C01S01_")));
    let clip = a.p(&rel_clip_phu).unwrap();
    assert_eq!(&std::fs::read(&clip).unwrap()[4..8], b"ftyp");
    assert!(!su_kien(&a, "chi_phi_thuc_te").is_empty());

    // Chạy lại: không gửi gì thêm.
    let truoc = may.yeu_cau.lock().unwrap().len();
    phu_phong_cach::tao(&cfg, &a, &mut |_| {}).unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc);

    // 4. Dựng phim: shot đã phủ dùng clip phủ, shot khác vẫn là khối (bản xem thử).
    quy_trinh::chay_buoc(&cfg, &a, "hinh").unwrap();
    quy_trinh::chay_buoc(&cfg, &a, "dung_phim").unwrap();
    let p_tl = a.p("12_dung_phim_va_render/tap01_timeline.json").unwrap();
    let tl = doc_json(&p_tl).unwrap();
    let shots = tl["shots"].as_array().unwrap();
    let s1 = shots.iter().find(|s| s["ma_shot"] == "C01S01").unwrap();
    assert_eq!(s1["nguon"], rel_clip_phu.as_str());
    let khac = shots.iter().find(|s| s["ma_shot"] != "C01S01").unwrap();
    assert!(
        khac["nguon"]
            .as_str()
            .unwrap()
            .starts_with(dung_3d::THU_MUC),
        "{khac}"
    );
    assert!(tl["phan_gia_lap"].to_string().contains("animatic"), "{tl}");
    assert_eq!(tl["nguon_thanh_phan"]["dung_3d"], dung_3d::NGUON);

    // 5. Shot chưa phủ dùng ảnh bước 5: phần 3D không còn khối.
    let mut c = doc_json(&p_cfg).unwrap();
    c["phim3d"]["shot_chua_phu"] = json!("anh_buoc_5");
    std::fs::write(&p_cfg, c.to_string()).unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    quy_trinh::chay_buoc(&cfg, &a, "dung_phim").unwrap();
    let tl = doc_json(&p_tl).unwrap();
    let shots = tl["shots"].as_array().unwrap();
    assert_eq!(
        shots.iter().filter(|s| s["loai"] == "video").count(),
        1,
        "{tl}"
    );
    assert!(!tl["phan_gia_lap"].to_string().contains("animatic"), "{tl}");
    assert_eq!(tl["nguon_thanh_phan"]["dung_3d"], phu_phong_cach::NGUON);

    // 6. Animatic của shot đã phủ đổi: không dùng clip phủ cũ (lùi về ảnh bước 5), ghi rõ shot cần phủ lại.
    // (Giả lập: clip phủ ghi dấu của một animatic khác bản hiện hành.)
    let p_kq = a.p(phu_phong_cach::REL_KET_QUA).unwrap();
    let mut kq = doc_json(&p_kq).unwrap();
    kq["shots"][0]["bam_animatic"] = json!("animatic_truoc");
    ghi_json_nguyen_tu(&p_kq, &kq).unwrap();
    quy_trinh::chay_buoc(&cfg, &a, "dung_phim").unwrap();
    let tl = doc_json(&p_tl).unwrap();
    assert_eq!(tl["phu_phong_cach_cu"], json!(["C01S01"]), "{tl}");
    let s1 = tl["shots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["ma_shot"] == "C01S01")
        .unwrap();
    assert_eq!(s1["loai"], "anh", "{s1}");

    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
}
