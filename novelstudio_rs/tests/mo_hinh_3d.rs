//! Giai đoạn 4: tạo mô hình 3D nhân vật qua Meshy, với máy chủ GIẢ trên 127.0.0.1 (không mạng, 0 đồng).
//! Kiểm: cổng đóng hoặc giá chưa xác minh thì không gửi gì; mở thì gửi đúng ảnh (tờ 4 góc của app được cắt
//! lấy góc chính diện), chờ xong, gắn xương, tải GLB không kèm khóa; gắn xương hỏng vẫn giữ mô hình; chi phí
//! theo credit; Character Bible tự dùng mô hình; chạy lại không gửi lại; khóa không lọt vào dự án.
use base64::Engine;
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, xac_minh_gia};
use novelstudio::du_an::DuAn;
use novelstudio::tien_ich::{doc_json, ghi_json_nguyen_tu};
use novelstudio::{bible_phim, du_an, mau, mo_hinh_3d, nhap_truyen, quy_trinh};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

const KHOA: &str = "msy-test-KHONG-THAT-4242";

#[derive(Default)]
struct MayGia {
    yeu_cau: Mutex<Vec<(String, Value)>>,
    so_lan_hoi: Mutex<std::collections::HashMap<String, u32>>,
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

fn glb(ten: &str) -> Vec<u8> {
    let mut b = b"glTF".to_vec();
    b.extend_from_slice(ten.as_bytes());
    b
}

fn bat_may_gia() -> (Arc<MayGia>, String) {
    let nghe = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", nghe.local_addr().unwrap().port());
    let may = Arc::new(MayGia::default());
    let m = may.clone();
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
            m.yeu_cau.lock().unwrap().push((dau.clone(), rq.clone()));
            let dong = dau.lines().next().unwrap_or("").to_string();
            let n = m.yeu_cau.lock().unwrap().len();
            let (ma, kieu, than): (u16, &str, Vec<u8>) =
                if dong.starts_with("POST /openapi/v2/image-to-3d ") {
                    (
                        202,
                        "application/json",
                        json!({"id": format!("m{n}"), "status": "PENDING"})
                            .to_string()
                            .into_bytes(),
                    )
                } else if dong.starts_with("POST /openapi/v2/rigging ") {
                    // Thú bốn chân: cho hỏng để kiểm "giữ mô hình chưa có xương".
                    let id = if rq["animation_type"] == "quadruped" {
                        format!("rh{n}")
                    } else {
                        format!("r{n}")
                    };
                    (
                        202,
                        "application/json",
                        json!({"id": id, "status": "PENDING"})
                            .to_string()
                            .into_bytes(),
                    )
                } else if let Some(id) = dong.strip_prefix("GET /openapi/v2/tasks/") {
                    let id = id.split(' ').next().unwrap().to_string();
                    let lan = {
                        let mut h = m.so_lan_hoi.lock().unwrap();
                        let x = h.entry(id.clone()).or_insert(0);
                        *x += 1;
                        *x
                    };
                    let v = if lan == 1 {
                        json!({"id": id, "status": "IN_PROGRESS", "progress": 40})
                    } else if id.starts_with("rh") {
                        json!({"id": id, "status": "FAILED", "consumed_credits": 0,
                        "task_error": {"message": "Pose estimation failed"}})
                    } else if id.starts_with('r') {
                        json!({"id": id, "status": "SUCCEEDED", "consumed_credits": 5, "output": {
                        "rigged_character_glb_url": format!("{goc}/tai/{id}_xuong.glb"),
                        "basic_animations": {"walking_glb_url": format!("{goc}/tai/{id}_di.glb")}}})
                    } else {
                        json!({"id": id, "status": "SUCCEEDED", "consumed_credits": 30,
                        "output": {"model_urls": {"glb": format!("{goc}/tai/{id}.glb")}}})
                    };
                    (200, "application/json", v.to_string().into_bytes())
                } else if let Some(t) = dong.strip_prefix("GET /tai/") {
                    (200, "model/gltf-binary", glb(t.split(' ').next().unwrap()))
                } else {
                    (404, "text/plain", b"?".to_vec())
                };
            let mut s = s;
            let _ = write!(
                s,
                "HTTP/1.1 {ma} X\r\ncontent-type: {kieu}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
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

fn dem(may: &MayGia, dau: &str) -> usize {
    may.yeu_cau
        .lock()
        .unwrap()
        .iter()
        .filter(|(d, _)| d.starts_with(dau))
        .count()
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
fn meshy_tao_mo_hinh_va_gan_xuong() {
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
        std::env::set_var("NOVELSTUDIO_MESHY_URL", &url);
        std::env::set_var("NOVELSTUDIO_MESHY_NHIP_MS", "10");
        std::env::set_var("MESHY_API_KEY", KHOA);
        std::env::set_var("NOVELSTUDIO_BI_MAT", "/khong/ton/tai.env");
    }
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path();
    tao_goc(goc);
    let p_cfg = goc.join("01_cau_hinh/cau_hinh.json");
    let mut c = doc_json(&p_cfg).unwrap();
    c["phim"] = json!({"nhan_vat": {
        "Tô Bình": {"chieu_cao_cm": 175, "anh_tham_chieu": "05_thu_vien_dung_chung/anh/to_binh.png"},
        "Lão Hắc": {"loai_xuong": "quadruped"}}});
    std::fs::write(&p_cfg, c.to_string()).unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an::tao_du_an(&cfg, "NV980", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let docx = cfg.goc.join("NV980.docx");
    mau::ghi_docx_mau(&docx).unwrap();
    nhap_truyen::nhap(&da, &docx).unwrap();
    mau::ghi_quyen_truyen_mau(&da).unwrap();
    for b in ["bible", "nhan_vat", "kich_ban"] {
        quy_trinh::chay_buoc(&cfg, &da, b).unwrap();
    }
    let vb = json!({"loai": "visual_bible", "nguon_tao": "claude",
        "nhan_vat": [{"id": "nv_01", "ten": "Tô Bình", "ngoai_hinh": "thiếu niên tóc đen", "trang_phuc": "áo trắng"},
                     {"id": "nv_02", "ten": "Lão Hắc", "ngoai_hinh": "chó đen", "trang_phuc": ""}]});
    ghi_json_nguyen_tu(&da.p(quy_trinh::CAC_BUOC[1].moc).unwrap(), &vb).unwrap();
    quy_trinh::chay_buoc(&cfg, &da, "nhan_vat").unwrap();
    // Ảnh người chốt cho Tô Bình; tờ 4 góc do app vẽ cho Lão Hắc (1344 px -> cắt còn 336 px).
    let anh_tb = ff(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=512x768",
        "-frames:v",
        "1",
        "a.png",
    ]);
    let rel_tb = "05_thu_vien_dung_chung/anh/to_binh.png";
    std::fs::create_dir_all(da.p(rel_tb).unwrap().parent().unwrap()).unwrap();
    std::fs::write(da.p(rel_tb).unwrap(), &anh_tb).unwrap();
    let rel_lh = format!("{}/nv_02.png", bible_phim::THU_MUC_THAM_CHIEU);
    std::fs::create_dir_all(da.p(&rel_lh).unwrap().parent().unwrap()).unwrap();
    std::fs::write(
        da.p(&rel_lh).unwrap(),
        ff(&[
            "-f",
            "lavfi",
            "-i",
            "testsrc=s=1344x768",
            "-frames:v",
            "1",
            "b.png",
        ]),
    )
    .unwrap();
    ghi_json_nguyen_tu(
        &da.p(bible_phim::REL_MUC_LUC_THAM_CHIEU).unwrap(),
        &json!({"nguon_tao": "gemini_anh", "nhan_vat": [{"id": "nv_02", "ten": "Lão Hắc", "anh": rel_lh}]}),
    )
    .unwrap();

    // 1. Cổng đóng: báo rõ, không gửi gì.
    let ut = mo_hinh_3d::uoc_tinh(&cfg, &da);
    assert_eq!(ut["cong_mo"], false);
    assert_eq!(ut["so_nhan_vat"], 2, "{ut}");
    let loi = mo_hinh_3d::tao(&cfg, &da, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("cổng meshy"), "{loi}");
    // Ước tính không ghi tệp (chưa cắt ảnh).
    assert!(
        !da.p(&format!("{}/nguon", mo_hinh_3d::THU_MUC))
            .unwrap()
            .exists()
    );

    // 2. Mở cổng, giá chưa xác minh: chặn trước khi gửi.
    doi_trang_thai_cong(
        goc,
        "mo-api",
        "Chu Du An",
        Some("meshy"),
        Some(5.0),
        Some(1.0),
    )
    .unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let loi = mo_hinh_3d::tao(&cfg, &da, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(loi.contains("chưa được xác minh"), "{loi}");
    assert!(mo_hinh_3d::uoc_tinh(&cfg, &da)["loi_gia"].is_string());
    assert_eq!(may.yeu_cau.lock().unwrap().len(), 0);
    xac_minh_gia(goc, "meshy", "meshy-7.5", "Chu Du An").unwrap();
    du_an::dat_ngan_sach(&da, 5.0, "Chu Du An").unwrap();
    let da = DuAn::mo(&da.thu_muc).unwrap();
    let cfg = CauHinh::nap(goc).unwrap();
    let ut = mo_hinh_3d::uoc_tinh(&cfg, &da);
    assert!(
        (ut["usd_toi_da"].as_f64().unwrap() - 1.4).abs() < 1e-9,
        "{ut}"
    );

    // 3. Chạy.
    let kq = mo_hinh_3d::tao(&cfg, &da, &mut |_| {}).unwrap();
    assert_eq!(kq["so_mo_hinh"], 2, "{kq}");
    assert_eq!(dem(&may, "POST /openapi/v2/image-to-3d "), 2);
    assert_eq!(dem(&may, "POST /openapi/v2/rigging "), 2);
    {
        let yc = may.yeu_cau.lock().unwrap();
        let gui: Vec<&(String, Value)> = yc
            .iter()
            .filter(|(d, _)| d.starts_with("POST /openapi/v2/image-to-3d "))
            .collect();
        for (dau, rq) in &gui {
            assert!(
                dau.to_lowercase()
                    .contains(&format!("authorization: bearer {}", KHOA.to_lowercase()))
            );
            assert_eq!(rq["ai_model"], "meshy-7.5");
            assert_eq!(rq["texture_model"], "meshy-7");
            assert_eq!(rq["target_formats"], json!(["glb"]));
        }
        let b64 = base64::engine::general_purpose::STANDARD;
        let anh: Vec<Vec<u8>> = gui
            .iter()
            .map(|(_, r)| {
                b64.decode(
                    r["image_url"]
                        .as_str()
                        .unwrap()
                        .strip_prefix("data:image/png;base64,")
                        .unwrap(),
                )
                .unwrap()
            })
            .collect();
        assert!(anh.contains(&anh_tb), "ảnh người chốt gửi nguyên");
        let cat = anh.iter().find(|a| **a != anh_tb).unwrap();
        // PNG IHDR: rộng ở byte 16..20.
        assert_eq!(
            u32::from_be_bytes(cat[16..20].try_into().unwrap()),
            336,
            "tờ 4 góc cắt còn góc chính diện"
        );
        let rig: Vec<&Value> = yc
            .iter()
            .filter(|(d, _)| d.starts_with("POST /openapi/v2/rigging "))
            .map(|(_, r)| r)
            .collect();
        let bi = rig.iter().find(|r| r["animation_type"] == "biped").unwrap();
        assert_eq!(bi["height_meters"], 1.75);
        assert!(bi["input_task_id"].as_str().unwrap().starts_with('m'));
        for (d, _) in yc.iter().filter(|(d, _)| d.starts_with("GET /tai/")) {
            assert!(
                !d.to_lowercase().contains("authorization"),
                "tải mô hình không kèm khóa"
            );
        }
    }
    let p = |r: &str| da.p(&format!("{}/{r}", mo_hinh_3d::THU_MUC)).unwrap();
    for f in [
        "to_binh.glb",
        "to_binh_xuong.glb",
        "to_binh_di_bo.glb",
        "lao_hac.glb",
    ] {
        assert!(std::fs::read(p(f)).unwrap().starts_with(b"glTF"), "{f}");
    }
    assert!(!p("lao_hac_xuong.glb").exists());
    let ml = doc_json(&da.p(mo_hinh_3d::REL_MUC_LUC).unwrap()).unwrap();
    let tb = ml["nhan_vat"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["ten"] == "Tô Bình")
        .unwrap();
    assert!(
        tb["tep"].as_str().unwrap().ends_with("to_binh_xuong.glb"),
        "{tb}"
    );

    // Chi phí thật theo credit: 35 credit (0,70 USD) và 30 credit (0,60 USD, gắn xương hỏng không tính).
    let mut cp: Vec<f64> = da
        .nhat_ky
        .doc()
        .unwrap()
        .su_kien
        .into_iter()
        .filter(|e| e["loai"] == "chi_phi_thuc_te")
        .filter_map(|e| e["du_lieu"]["usd"].as_f64())
        .collect();
    cp.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(cp.len(), 2, "{cp:?}");
    assert!(
        (cp[0] - 0.6).abs() < 1e-9 && (cp[1] - 0.7).abs() < 1e-9,
        "{cp:?}"
    );

    // Character Bible tự dùng mô hình app tạo.
    let nv = bible_phim::dung(&cfg, &da)
        .unwrap()
        .into_iter()
        .find(|(m, _)| *m == "nhan_vat")
        .unwrap()
        .1;
    let tb = nv["nhan_vat"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["ten"] == "Tô Bình")
        .unwrap();
    assert_eq!(tb["mo_hinh_3d_nguon"], "tao_boi_app");
    assert!(
        tb["mo_hinh_3d"]
            .as_str()
            .unwrap()
            .ends_with("to_binh_xuong.glb")
    );

    // 4. Chạy lại: không gửi gì thêm.
    let truoc = may.yeu_cau.lock().unwrap().len();
    mo_hinh_3d::tao(&cfg, &da, &mut |_| {}).unwrap();
    assert_eq!(may.yeu_cau.lock().unwrap().len(), truoc);
    assert!(chua_khoa(goc).is_empty(), "{:?}", chua_khoa(goc));
}
