//! Vòng đời app: trang không bị trình duyệt giữ bản cũ, có số phiên bản, và lệnh thoát chỉ nhận từ chính app.
use serde_json::Value;
use std::path::Path;
use tower::ServiceExt;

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

fn app() -> (tempfile::TempDir, axum::Router) {
    let d = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("NovelStudio");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    let r = novelstudio::ui::tao_router(goc, 17890);
    (d, r)
}

#[tokio::test]
async fn trang_chinh_khong_cho_luu_dem() {
    let (_d, app) = app();
    let rq = axum::http::Request::get("/")
        .header("host", "127.0.0.1:17890")
        .body(axum::body::Body::empty())
        .unwrap();
    let tl = app.oneshot(rq).await.unwrap();
    assert_eq!(tl.status(), 200);
    let cc = tl
        .headers()
        .get("cache-control")
        .map(|v| v.to_str().unwrap().to_string());
    assert_eq!(cc.as_deref(), Some("no-store"));
}

#[tokio::test]
async fn phien_ban_tra_ve_so_ban_va_ngay_dung() {
    let (_d, app) = app();
    let rq = axum::http::Request::get("/api/phien_ban")
        .header("host", "127.0.0.1:17890")
        .body(axum::body::Body::empty())
        .unwrap();
    let tl = app.oneshot(rq).await.unwrap();
    assert_eq!(tl.status(), 200);
    let b = axum::body::to_bytes(tl.into_body(), 1 << 16).await.unwrap();
    let v: Value = serde_json::from_slice(&b).unwrap();
    assert_eq!(v["ung_dung"], "NovelStudio");
    assert_eq!(v["phien_ban"], env!("CARGO_PKG_VERSION"));
    assert!(v["dung_luc"].as_u64().unwrap_or(0) > 1_700_000_000, "{v}");
}

#[tokio::test]
async fn thoat_can_header_cua_app() {
    let (_d, app) = app();
    let rq = axum::http::Request::post("/api/thoat")
        .header("host", "127.0.0.1:17890")
        .body(axum::body::Body::empty())
        .unwrap();
    let tl = app.oneshot(rq).await.unwrap();
    assert_eq!(tl.status(), 403);
}
