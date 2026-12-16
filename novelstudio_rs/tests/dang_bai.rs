//! Tài khoản kênh + đăng bài với máy chủ Google/Meta giả trên 127.0.0.1.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::dang_bai::{self, BaiMoi};
use novelstudio::tai_khoan_kenh as tk;
use novelstudio::{du_an, lich_chay, mau};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug)]
struct YeuCau {
    phuong_thuc: String,
    duong: String,
    dau: String,
    than: String,
}

fn bat_may_gia() -> (Arc<Mutex<Vec<YeuCau>>>, String) {
    let nghe = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", nghe.local_addr().unwrap().port());
    let yc = Arc::new(Mutex::new(vec![]));
    let (y, u) = (yc.clone(), url.clone());
    std::thread::spawn(move || {
        for s in nghe.incoming().flatten() {
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut dong_dau = String::new();
            r.read_line(&mut dong_dau).unwrap();
            let mut dai = 0usize;
            let mut dau = String::new();
            loop {
                let mut d = String::new();
                if r.read_line(&mut d).unwrap_or(0) == 0 || d == "\r\n" {
                    break;
                }
                if let Some(v) = d.to_lowercase().strip_prefix("content-length:") {
                    dai = v.trim().parse().unwrap_or(0);
                }
                dau.push_str(&d.to_lowercase());
            }
            let mut than = vec![0; dai];
            r.read_exact(&mut than).unwrap();
            let mut p = dong_dau.split_whitespace();
            let q = YeuCau {
                phuong_thuc: p.next().unwrap_or("").into(),
                duong: p.next().unwrap_or("").into(),
                dau,
                than: String::from_utf8_lossy(&than).into(),
            };
            y.lock().unwrap().push(q.clone());
            let d = q.duong.split('?').next().unwrap_or("");
            let (ma, them, tl): (u16, String, Value) = match (q.phuong_thuc.as_str(), d) {
                ("POST", "/token") if q.than.contains("grant_type=authorization_code") => (
                    200,
                    String::new(),
                    json!({"access_token": "AT1", "refresh_token": "RT1", "expires_in": 3599}),
                ),
                ("POST", "/token") => (
                    200,
                    String::new(),
                    json!({"access_token": "AT2", "expires_in": 3599}),
                ),
                ("GET", "/youtube/v3/channels") => (
                    200,
                    String::new(),
                    json!({"items": [{"id": "UC123", "snippet": {"title": "Kênh Thử"}}]}),
                ),
                ("POST", "/upload/youtube/v3/videos") => (
                    200,
                    format!("location: {u}/upload/youtube/v3/videos?upload_id=abc\r\n"),
                    json!({}),
                ),
                ("PUT", "/upload/youtube/v3/videos") => {
                    (201, String::new(), json!({"id": "VID123"}))
                }
                ("GET", "/v26.0/oauth/access_token") if q.duong.contains("fb_exchange_token") => (
                    200,
                    String::new(),
                    json!({"access_token": "LONG", "expires_in": 5184000}),
                ),
                ("GET", "/v26.0/oauth/access_token") => {
                    (200, String::new(), json!({"access_token": "SHORT"}))
                }
                ("GET", "/v26.0/me/accounts") => (
                    200,
                    String::new(),
                    json!({"data": [{"id": "PAGE1", "name": "Trang Thử", "access_token": "PAGETOKEN"}]}),
                ),
                ("POST", "/v26.0/PAGE1/videos") => (200, String::new(), json!({"id": "FBV1"})),
                _ => (
                    404,
                    String::new(),
                    json!({"error": {"message": "không có"}}),
                ),
            };
            let tl = tl.to_string();
            let mut w = s;
            let _ = write!(
                w,
                "HTTP/1.1 {ma} X\r\n{them}content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{tl}",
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

fn trang_thai_state(url: &str) -> String {
    url.split("state=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_string()
}

fn bai(nt: &str, che_do: &str) -> BaiMoi {
    BaiMoi {
        nen_tang: nt.into(),
        tieu_de: "Tập 1: Thức tỉnh".into(),
        mo_ta: "Mô tả thử".into(),
        the: vec!["truyện".into(), "hoạt hình".into()],
        che_do: che_do.into(),
        lich: None,
    }
}

#[test]
fn ket_noi_kenh_va_dang_bai_co_duyet() {
    let (yc, url) = bat_may_gia();
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    let cuc_bo = d.path().join("local");
    std::fs::create_dir_all(&goc).unwrap();
    std::fs::create_dir_all(&cuc_bo).unwrap();
    tao_goc(&goc);
    // SAFETY: test chạy một luồng chính, đặt biến trước khi gọi mạng.
    unsafe {
        std::env::set_var("NOVELSTUDIO_GOOGLE_URL", &url);
        std::env::set_var("NOVELSTUDIO_FACEBOOK_URL", &url);
        std::env::set_var("NOVELSTUDIO_BI_MAT", cuc_bo.join("bi_mat.env"));
    }
    let mut cfg = CauHinh::nap(&goc).unwrap();

    // Chưa có ứng dụng: không bắt đầu kết nối được.
    assert!(tk::bat_dau(&cfg, "youtube", 17890).is_err());
    assert!(tk::ghi_ung_dung(&cfg, "youtube", "abc", "s").is_err());
    assert!(tk::ghi_ung_dung(&cfg, "facebook", "12ab", "s").is_err());
    tk::ghi_ung_dung(
        &cfg,
        "youtube",
        "123-abc.apps.googleusercontent.com",
        "GOCSPX-bimat",
    )
    .unwrap();
    tk::ghi_ung_dung(&cfg, "facebook", "1234567890", "appsecret").unwrap();
    // Trạng thái cho trang web không chứa secret.
    let tt = tk::trang_thai(&cfg).to_string();
    assert!(!tt.contains("GOCSPX-bimat") && !tt.contains("appsecret"));
    assert!(cuc_bo.join("kenh/youtube.json").is_file());

    // YouTube: URL đăng nhập có PKCE + state; state sai bị từ chối; state đúng thì nối được kênh.
    let u = tk::bat_dau(&cfg, "youtube", 17890).unwrap();
    assert!(
        u.contains("code_challenge_method=S256")
            && u.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A17890%2Foauth%2Fyoutube")
    );
    assert!(tk::hoan_tat(&cfg, "youtube", "CODE", "sai").is_err());
    let st = trang_thai_state(&u);
    let v = tk::hoan_tat(&cfg, "youtube", "CODE", &st).unwrap();
    assert_eq!(v["da_ket_noi"], true);
    assert_eq!(v["kenh"]["ten"], "Kênh Thử");
    // state chỉ dùng một lần.
    assert!(tk::hoan_tat(&cfg, "youtube", "CODE", &st).is_err());
    let rq = yc.lock().unwrap().clone();
    let tok = rq.iter().find(|r| r.duong == "/token").unwrap();
    assert!(tok.than.contains("code_verifier=") && tok.than.contains("client_secret=GOCSPX-bimat"));

    // Facebook: đổi mã, token dài hạn, lấy Trang.
    let u = tk::bat_dau(&cfg, "facebook", 17890).unwrap();
    assert!(u.contains("redirect_uri=http%3A%2F%2Flocalhost%3A17890%2Foauth%2Ffacebook"));
    let v = tk::hoan_tat(&cfg, "facebook", "FBCODE", &trang_thai_state(&u)).unwrap();
    assert_eq!(v["da_ket_noi"], true);
    assert_eq!(v["trang_chon"], "PAGE1");
    assert!(!v.to_string().contains("PAGETOKEN"));

    // Truyện chưa qua bước 9: không tạo bài được.
    let da = du_an::tao_du_an(&cfg, "NV901", "Truyện A", "", "").unwrap();
    mau::ghi_quyen_truyen_mau(&da).unwrap();
    assert!(dang_bai::tao(&da, &bai("youtube", "private")).is_err());

    // Dựng giả kết quả bước 9 đạt (chỉ để thử hàng đợi; cổng phát hành thật có test riêng).
    let video = b"video-gia".to_vec();
    let rel = "12_dung_phim_va_render/tap01/tap01.mp4";
    std::fs::create_dir_all(da.p("12_dung_phim_va_render/tap01").unwrap()).unwrap();
    std::fs::write(da.p(rel).unwrap(), &video).unwrap();
    let sha = novelstudio::tien_ich::sha256_bytes(&video);
    let bc = da
        .p("14_ban_xuat_ban/tap01/danh_gia_phat_hanh.json")
        .unwrap();
    std::fs::create_dir_all(bc.parent().unwrap()).unwrap();
    std::fs::write(
        &bc,
        json!({"ket_luan": {"dat": true, "ly_do": []}, "video": {"duong_dan": rel, "sha256": sha},
            "metadata_mau": {"tieu_de": "Truyện A - Tập 1"}})
        .to_string(),
    )
    .unwrap();

    let b_yt = dang_bai::tao(&da, &bai("youtube", "private")).unwrap();
    let b_fb = dang_bai::tao(&da, &bai("facebook", "an")).unwrap();
    assert_eq!(b_yt["trang_thai"], "cho_duyet");
    // Chưa duyệt thì lịch không đăng gì.
    assert!(dang_bai::den_han(&cfg).is_empty());
    // AI/hệ thống không duyệt được.
    assert!(dang_bai::duyet(&da, b_yt["id"].as_str().unwrap(), "Claude").is_err());
    dang_bai::duyet(&da, b_yt["id"].as_str().unwrap(), "Trí").unwrap();
    dang_bai::duyet(&da, b_fb["id"].as_str().unwrap(), "Trí").unwrap();
    assert_eq!(dang_bai::den_han(&cfg).len(), 2);

    // Cổng đóng (STAGING_PILOT chưa AUTHORIZED, cổng đăng chưa mở): bài thành lỗi, không gửi gì lên mạng.
    let truoc = yc.lock().unwrap().len();
    let mut bao = |_x: lich_chay::BaoDang| true;
    for b in lich_chay::mot_vong(&cfg, &mut bao) {
        assert_eq!(b["trang_thai"], "loi");
    }
    assert_eq!(yc.lock().unwrap().len(), truoc);
    assert!(dang_bai::doi_cong_dang(&cfg, Some("youtube"), true, "Claude").is_err());
    assert!(dang_bai::doi_cong_dang(&cfg, None, true, "Trí").is_err());
    dang_bai::doi_cong_dang(&cfg, Some("youtube"), true, "Trí").unwrap();
    dang_bai::doi_cong_dang(&cfg, Some("facebook"), true, "Trí").unwrap();
    cfg.cong["STAGING_PILOT"] = json!("AUTHORIZED");
    assert!(dang_bai::cong_dang_mo(&cfg, "youtube"));
    // Duyệt lại hai bài lỗi.
    dang_bai::duyet(&da, b_yt["id"].as_str().unwrap(), "Trí").unwrap();
    dang_bai::duyet(&da, b_fb["id"].as_str().unwrap(), "Trí").unwrap();

    // Lịch bỏ qua truyện đang chạy việc khác (bao trả false): không đăng gì.
    let mut bo_qua = |_x: lich_chay::BaoDang| false;
    assert!(lich_chay::mot_vong(&cfg, &mut bo_qua).is_empty());
    assert_eq!(dang_bai::den_han(&cfg).len(), 2);

    let mut bao = vec![];
    let kq = lich_chay::mot_vong(&cfg, &mut |x| {
        bao.push(x.map(|(m, _, t)| format!("{m} {t}")));
        true
    });
    assert_eq!(kq.len(), 2, "{kq:?}");
    assert!(bao.last().unwrap().is_none());
    let ds = dang_bai::ds(&da).unwrap();
    let yt = ds.iter().find(|b| b["nen_tang"] == "youtube").unwrap();
    let fb = ds.iter().find(|b| b["nen_tang"] == "facebook").unwrap();
    assert_eq!(yt["trang_thai"], "da_dang", "{yt}");
    assert_eq!(yt["ket_qua"]["url"], "https://youtu.be/VID123");
    assert_eq!(fb["trang_thai"], "da_dang", "{fb}");
    assert_eq!(
        fb["ket_qua"]["url"],
        "https://www.facebook.com/PAGE1/videos/FBV1"
    );
    assert!(dang_bai::den_han(&cfg).is_empty());

    let rq = yc.lock().unwrap().clone();
    let mo = rq
        .iter()
        .find(|r| r.phuong_thuc == "POST" && r.duong.starts_with("/upload/"))
        .unwrap();
    let meta: Value = serde_json::from_str(&mo.than).unwrap();
    assert_eq!(meta["status"]["privacyStatus"], "private");
    assert_eq!(meta["status"]["containsSyntheticMedia"], true);
    assert!(mo.dau.contains("authorization: bearer at1"));
    let put = rq.iter().find(|r| r.phuong_thuc == "PUT").unwrap();
    assert_eq!(put.than, "video-gia");
    let fbv = rq
        .iter()
        .find(|r| r.duong == "/v26.0/PAGE1/videos")
        .unwrap();
    assert!(
        fbv.than.contains("PAGETOKEN")
            && fbv.than.contains("video-gia")
            && fbv.than.contains("#truyện")
    );
    assert!(fbv.than.contains("name=\"published\"\r\n\r\nfalse"));

    // Nhật ký có sự kiện đăng bài.
    let n = da.nhat_ky.doc().unwrap();
    assert_eq!(
        n.su_kien.iter().filter(|e| e["loai"] == "dang_bai").count(),
        2
    );

    // Video đổi sau khi duyệt: bài mới duyệt xong vẫn bị chặn lúc đăng, không gửi gì.
    let b3 = dang_bai::tao(&da, &bai("youtube", "public")).unwrap();
    dang_bai::duyet(&da, b3["id"].as_str().unwrap(), "Trí").unwrap();
    std::fs::write(da.p(rel).unwrap(), b"video-khac").unwrap();
    let truoc = yc.lock().unwrap().len();
    let b3 = dang_bai::dang(&cfg, &da, b3["id"].as_str().unwrap()).unwrap();
    assert_eq!(b3["trang_thai"], "loi");
    assert_eq!(yc.lock().unwrap().len(), truoc);

    // Bài kẹt "dang_dang" (app tắt giữa chừng) thành lỗi khi mở lại app.
    let p = da.p(dang_bai::TEP_HANG_DOI).unwrap();
    let mut hang: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    hang[0]["trang_thai"] = json!("dang_dang");
    std::fs::write(&p, json!(hang).to_string()).unwrap();
    assert_eq!(dang_bai::don_dang_do(&cfg), 1);

    // Gỡ kết nối: không còn token.
    tk::ngat_ket_noi(&cfg, "youtube").unwrap();
    assert!(!tk::da_ket_noi(&cfg, "youtube"));
    // Đóng hết cổng đăng.
    dang_bai::doi_cong_dang(&cfg, None, false, "Trí").unwrap();
    assert!(!dang_bai::cong_dang_mo(&cfg, "facebook"));
}

/// Trang Tài khoản kênh đọc trạng thái cổng đăng từ /api/kenh (thiếu là trang báo lỗi JS).
#[tokio::test]
async fn api_kenh_co_cong_dang() {
    use tower::ServiceExt;
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    let app = novelstudio::ui::tao_router(goc, 17890);
    let rq = axum::http::Request::get("/api/kenh")
        .header("host", "127.0.0.1:17890")
        .body(axum::body::Body::empty())
        .unwrap();
    let tl = app.oneshot(rq).await.unwrap();
    assert_eq!(tl.status(), 200);
    let b = axum::body::to_bytes(tl.into_body(), 1 << 20).await.unwrap();
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["cong_dang"]["youtube"]["mo"], false, "{v}");
    assert_eq!(v["cong_dang"]["facebook"]["mo"], false);
    assert!(v["nen_tang"].as_array().is_some());
}
