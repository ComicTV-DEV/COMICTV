//! Giao diện: máy chủ web cục bộ (chỉ 127.0.0.1) + một trang HTML nhúng sẵn trong file .exe.
//!
//! An toàn: chỉ nghe trên 127.0.0.1, kiểm tra Host (chống DNS rebinding), mọi lệnh ghi phải có header
//! `X-NovelStudio: 1` (trang web lạ không gửi được header này mà không qua preflight). Không có chỗ nhập key,
//! không có chỗ mở cổng API: cổng chỉ mở bằng dòng lệnh tương tác.

use crate::cau_hinh::CauHinh;
use crate::cong::cong_quyen;
use crate::du_an::{self, DuAn, TEP_QUYEN};
use crate::dung_phim::CongCu;
use crate::loi::{KetQua, Loi};
use crate::tien_ich::{bay_gio_utc, ghi_json_nguyen_tu};
use crate::{mau, nhap_truyen, quy_trinh};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tower::ServiceExt;

const TRANG: &str = include_str!("ui/index.html");

#[derive(Clone, serde::Serialize)]
struct TacVu {
    viec: String,
    bat_dau: String,
    xong: bool,
    loi: Option<String>,
    ket_qua: Option<Value>,
    nhat_ky: Vec<String>,
}

struct TrangThaiApp {
    goc: PathBuf,
    cong: u16,
    tac_vu: Mutex<HashMap<String, TacVu>>,
    /// Việc nền đã xong gần đây (mới nhất trước, tối đa 30) cho nhật ký Văn phòng agent.
    lich_su: Mutex<Vec<Value>>,
    /// Bài lịch chạy nền đang đăng (cho vai Đăng bài trong văn phòng).
    dang_dang: Mutex<Option<crate::van_phong_agent::ViecNen>>,
    /// Các tab đang mở: mã tab -> lần cuối gửi tín hiệu sống.
    tab_mo: Mutex<TabMo>,
    /// Báo máy chủ dừng hẳn (nút Thoát, đóng hết tab, hoặc bản mới mở lên).
    tat: Arc<tokio::sync::Notify>,
}

type St = Arc<TrangThaiApp>;

struct LoiHttp(StatusCode, String);

impl IntoResponse for LoiHttp {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"loi": self.1}))).into_response()
    }
}

impl From<Loi> for LoiHttp {
    fn from(e: Loi) -> Self {
        LoiHttp(StatusCode::BAD_REQUEST, e.to_string())
    }
}

type Tl<T> = Result<T, LoiHttp>;

fn cfg(st: &St) -> KetQua<CauHinh> {
    CauHinh::nap(&st.goc)
}

fn mo(st: &St, ma: &str) -> Tl<(CauHinh, DuAn)> {
    let c = cfg(st)?;
    let da = du_an::tim_du_an(&c, ma)?;
    Ok((c, da))
}

async fn bao_ve(State(st): State<St>, req: Request, next: Next) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let hop_le = [
        format!("127.0.0.1:{}", st.cong),
        format!("localhost:{}", st.cong),
    ];
    if !hop_le.iter().any(|h| h == host) {
        return (StatusCode::FORBIDDEN, "host không hợp lệ").into_response();
    }
    if req.method() != Method::GET && req.headers().get("x-novelstudio").is_none_or(|v| v != "1") {
        return (StatusCode::FORBIDDEN, "thiếu header X-NovelStudio").into_response();
    }
    next.run(req).await
}

pub fn tao_router(goc: PathBuf, cong: u16) -> Router {
    router_tu(tao_trang_thai(goc, cong))
}

fn tao_trang_thai(goc: PathBuf, cong: u16) -> St {
    Arc::new(TrangThaiApp {
        goc,
        cong,
        tac_vu: Mutex::default(),
        lich_su: Mutex::default(),
        dang_dang: Mutex::default(),
        tab_mo: Mutex::default(),
        tat: Arc::new(tokio::sync::Notify::new()),
    })
}

fn router_tu(st: St) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { ([(header::CACHE_CONTROL, "no-store")], Html(TRANG)) }),
        )
        .route("/api/phien_ban", get(phien_ban))
        .route("/api/song", post(song))
        .route("/api/thoat", post(thoat))
        .route("/api/tong_quan", get(tong_quan))
        .route("/api/du_an", post(tao_du_an))
        .route("/api/du_an_mau", post(tao_du_an_mau))
        .route("/api/du_an/{ma}", get(chi_tiet))
        .route("/api/du_an/{ma}/nhap", post(nhap))
        .route("/api/du_an/{ma}/chay/{buoc}", post(chay))
        .route("/api/du_an/{ma}/quyen", post(luu_quyen))
        .route("/api/du_an/{ma}/mo_thu_muc", post(mo_thu_muc))
        .route("/api/du_an/{ma}/san_sang", get(san_sang))
        .route("/api/du_an/{ma}/hoi_dong", get(hoi_dong_tt))
        .route("/api/du_an/{ma}/hang_phim", get(hang_phim_tt))
        .route("/api/du_an/{ma}/phim/{viec}", post(hang_phim_chay))
        .route("/api/du_an/{ma}/duyet_shot", post(duyet_shot))
        .route("/api/du_an/{ma}/hoi_dong_huong", post(chon_huong))
        .route("/api/du_an/{ma}/hoi_dong/{giai_doan}", post(hoi_dong_chay))
        .route("/api/cai_dat", get(doc_cai_dat).post(luu_cai_dat))
        .route("/api/bang_dieu_khien", get(bang_dieu_khien))
        .route("/api/van_phong", get(van_phong))
        .route("/api/van_phong/su_kien", get(van_phong_su_kien))
        .route(
            "/api/tro_chuyen/{nguoi}",
            get(tro_chuyen_tt).post(tro_chuyen_hoi),
        )
        .route("/api/tro_chuyen/{nguoi}/xoa", post(tro_chuyen_xoa))
        .route("/api/ghi_nho", post(ghi_nho_them))
        .route("/api/ghi_nho/xoa", post(ghi_nho_xoa))
        .route("/api/ket_noi/{ncc}/khoa", post(ghi_khoa))
        .route("/api/ket_noi/so_du", get(xem_so_du))
        .route("/api/ket_noi/{ncc}/so_du", post(ghi_so_du))
        .route("/api/kenh", get(kenh_tt))
        .route("/api/kenh/{nt}/ung_dung", post(kenh_ung_dung))
        .route("/api/kenh/{nt}/ket_noi", post(kenh_ket_noi))
        .route("/api/kenh/{nt}/ngat", post(kenh_ngat))
        .route("/api/kenh/facebook/trang", post(kenh_chon_trang))
        .route("/oauth/{nt}", get(oauth_ve))
        .route("/api/tu_lieu", get(tu_lieu_tt))
        .route("/api/tu_lieu/tim", post(tu_lieu_tim))
        .route("/api/tu_lieu/luu", post(tu_lieu_luu))
        .route("/tu-lieu/anh/{ten}", get(tu_lieu_anh))
        .route("/api/kho_tri_thuc/xuat", post(kho_tri_thuc_xuat))
        .route("/api/lich_dang", get(lich_dang))
        .route(
            "/api/du_an/{ma}/dang_bai",
            get(dang_bai_ds).post(dang_bai_tao),
        )
        .route("/api/du_an/{ma}/dang_bai/{id}/{viec}", post(dang_bai_viec))
        .route("/tep/{ma}/{*rel}", get(tep))
        .layer(DefaultBodyLimit::max(1 << 30))
        .layer(middleware::from_fn_with_state(st.clone(), bao_ve))
        .with_state(st)
}

async fn tong_quan(State(st): State<St>) -> Tl<Json<Value>> {
    let st2 = st.clone();
    let v = tokio::task::spawn_blocking(move || -> KetQua<Value> {
        let c = cfg(&st2)?;
        let ds: Vec<Value> = du_an::ds_du_an(&c)
            .into_iter()
            .map(|r| match r {
                Ok(da) => {
                    let tt = quy_trinh::trang_thai(&da);
                    json!({"ma": da.project_id, "tieu_de": da.tieu_de(), "so_buoc_xong": tt.iter().filter(|b| b.trang_thai == "xong").count()})
                }
                Err(e) => json!({"loi": e.to_string()}),
            })
            .collect();
        let ffmpeg = CongCu::tim(&c).map(|cc| cc.ffmpeg).map_err(|e| e.to_string());
        Ok(json!({"goc": c.goc, "du_an": ds, "ma_ke_tiep": du_an::ma_ke_tiep(&c),
            "cong": {"EXTERNAL_API": c.cong["EXTERNAL_API"], "ngan_sach_usd": c.cong["MVP_EXTERNAL_API_BUDGET_USD"], "loi": c.loi_cong},
            "ffmpeg": match ffmpeg { Ok(p) => json!({"ok": true, "duong_dan": p}), Err(e) => json!({"ok": false, "loi": e}) },
            "preset": c.chung["preset_dang_dung"]}))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
struct DuAnMoi {
    tieu_de: String,
    #[serde(default)]
    tac_gia: String,
    #[serde(default)]
    the_loai: String,
}

async fn tao_du_an(State(st): State<St>, Json(b): Json<DuAnMoi>) -> Tl<Json<Value>> {
    let c = cfg(&st)?;
    let da = du_an::tao_du_an(
        &c,
        &du_an::ma_ke_tiep(&c),
        &b.tieu_de,
        &b.tac_gia,
        &b.the_loai,
    )?;
    Ok(Json(json!({"ma": da.project_id})))
}

/// Tạo dự án truyện mẫu 3 chương và nhập luôn (truyện tự viết nên điền sẵn quyền nội bộ, không có quyền phát hành).
async fn tao_du_an_mau(State(st): State<St>) -> Tl<Json<Value>> {
    let c = cfg(&st)?;
    let da = du_an::tao_du_an(
        &c,
        &du_an::ma_ke_tiep(&c),
        mau::TIEU_DE,
        "NovelStudio",
        "truyện mẫu",
    )?;
    let tam = tempfile::tempdir().map_err(Loi::from)?;
    let p = tam.path().join("truyen_mau.docx");
    mau::ghi_docx_mau(&p)?;
    nhap_truyen::nhap(&da, &p)?;
    mau::ghi_quyen_truyen_mau(&da)?;
    Ok(Json(json!({"ma": da.project_id})))
}

async fn chi_tiet(State(st): State<St>, UrlPath(ma): UrlPath<String>) -> Tl<Json<Value>> {
    let st2 = st.clone();
    let ma2 = ma.clone();
    let mut v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let (c, da) = mo(&st2, &ma2)?;
        let quyen = da.ho_so_quyen();
        let kq_quyen = cong_quyen(quyen.as_ref(), &da.project_id, "phan_tich_noi_bo", None);
        let nk = da.nhat_ky.doc().map_err(LoiHttp::from)?;
        let gan_day: Vec<Value> = nk.su_kien.iter().rev().take(40).map(|e| json!({"seq": e["seq"], "loai": e["loai"], "luc": e["luc"], "du_lieu": e["du_lieu"]})).collect();
        let doc = |rel: &str| da.p(rel).ok().and_then(|p| crate::tien_ich::doc_json(&p).ok());
        let man = doc("12_dung_phim_va_render/tap01/render_manifest.json");
        Ok(json!({"ma": da.project_id, "tieu_de": da.tieu_de(), "ho_so": da.ho_so, "so_chuong": da.chuong_nguon().len(),
            "buoc": quy_trinh::trang_thai(&da), "uoc_tinh": crate::buoc_claude::uoc_tinh(&c, &da), "uoc_tinh_tts": crate::long_tieng::uoc_tinh(&c, &da), "uoc_tinh_anh": crate::hinh_anh::uoc_tinh(&c, &da), "quyen": quyen, "quyen_phan_tich": kq_quyen,
            "nhat_ky": {"hong": nk.hong, "van_de": nk.van_de.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>(), "gan_day": gan_day},
            "ket_qua": {"bible": doc("03_so_tay_the_gioi/visual_bible_gia_lap.json"), "shot": doc("08_storyboard_va_shot_list/tap01_shot_list.json"), "hinh": doc("09_tai_san_hinh_anh/tap01_tai_san.json"),
                "long_tieng": doc("10_am_thanh_va_long_tieng/tap01_long_tieng.json"), "render": man, "qc": doc("13_kiem_dinh_video/tap01_phieu_loi.json"), "xuat_ban": doc("14_ban_xuat_ban/tap01/danh_gia_phat_hanh.json")}}))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    v["tac_vu"] = json!(st.tac_vu.lock().expect("khóa").get(&ma));
    Ok(Json(v))
}

async fn san_sang(State(st): State<St>, UrlPath(ma): UrlPath<String>) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let (c, da) = mo(&st, &ma)?;
        Ok(crate::cai_dat::san_sang(&c, &da))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
struct PhamViQ {
    tu: Option<usize>,
    den: Option<usize>,
    #[serde(default)]
    ca_truyen: bool,
}

/// Trạng thái hội đồng thẩm định + ước tính chi phí. Không gửi gì đi.
async fn hoi_dong_tt(
    State(st): State<St>,
    UrlPath(ma): UrlPath<String>,
    Query(q): Query<PhamViQ>,
) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let (c, da) = mo(&st, &ma)?;
        let pv = crate::hoi_dong::PhamVi::tao(&da, q.tu, q.den, q.ca_truyen)?;
        let mut v = crate::hoi_dong::trang_thai(&c, &da, pv);
        v["bien_tap_van"] = crate::bien_tap_van::uoc_tinh(&c, &da, pv);
        Ok(v)
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

/// Tiến độ hãng phim + QA từng shot (chỉ đọc, 0 đồng; không ghi tệp, không duyệt).
async fn hang_phim_tt(State(st): State<St>, UrlPath(ma): UrlPath<String>) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let (c, da) = mo(&st, &ma)?;
        let mut v = crate::hang_phim::bang_tien_do(&c, &da, true);
        v["qa_shot"] = crate::qa_phim::danh_gia(&c, &da).unwrap_or(Value::Null);
        let doc = |rel: &str| {
            da.p(rel)
                .ok()
                .and_then(|p| crate::tien_ich::doc_json(&p).ok())
                .unwrap_or(Value::Null)
        };
        v["animatic"] = doc(crate::dung_3d::REL_KET_QUA);
        v["dung_3d_bat"] = json!(crate::dung_3d::bat(&c));
        v["tham_chieu"] = doc(crate::bible_phim::REL_MUC_LUC_THAM_CHIEU);
        v["uoc_tinh_tham_chieu"] = match crate::hinh_anh::uoc_tinh_tham_chieu(&c, &da) {
            Ok(u) => u,
            Err(e) => json!({"loi": e.to_string()}),
        };
        v["bible"] = doc(&format!("{}/muc_luc.json", crate::bible_phim::THU_MUC));
        v["uoc_tinh_thi_giac"] = crate::qa_thi_giac::uoc_tinh(&c, &da);
        v["uoc_tinh_mo_hinh"] = crate::mo_hinh_3d::uoc_tinh(&c, &da);
        v["uoc_tinh_phu"] = crate::phu_phong_cach::uoc_tinh(&c, &da);
        v["phu_phong_cach"] = doc(crate::phu_phong_cach::REL_KET_QUA);
        v["rhubarb"] = json!(crate::khau_hinh::tim_rhubarb(&c).map(|(_, p)| p));
        v["khau_hinh"] = json!(crate::khau_hinh::da_co(&da));
        Ok(v)
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

/// Việc của hãng phim chạy nền: dựng Bible, QA shot, dựng animatic 3D (Blender), vẽ ảnh tham chiếu (Gemini,
/// sau cổng và ngân sách như bước 5).
async fn hang_phim_chay(
    State(st): State<St>,
    UrlPath((ma, viec)): UrlPath<(String, String)>,
) -> Tl<Json<Value>> {
    if ![
        "bible",
        "qa",
        "dung_3d",
        "tham_chieu",
        "thi_giac",
        "khau_hinh",
        "mo_hinh",
        "phu",
    ]
    .contains(&viec.as_str())
    {
        return Err(LoiHttp(
            StatusCode::NOT_FOUND,
            format!("không có việc '{viec}'"),
        ));
    }
    chay_nen(&st, &ma, &format!("phim:{viec}"), move |st, ma, bao| {
        let (c, da) = mo(st, ma).map_err(|e| Loi::DuAn(e.1))?;
        match viec.as_str() {
            "bible" => crate::bible_phim::ghi(&c, &da),
            "qa" => crate::qa_phim::ghi_bao_cao(&c, &da),
            "dung_3d" => crate::dung_3d::dung(&c, &da, &mut |s| bao(s)),
            "khau_hinh" => crate::khau_hinh::tao(&c, &da, &mut |s| bao(s)),
            "mo_hinh" => crate::mo_hinh_3d::tao(&c, &da, &mut |s| bao(s)),
            "phu" => crate::phu_phong_cach::tao(&c, &da, &mut |s| bao(s)),
            "thi_giac" => {
                let kq = crate::qa_thi_giac::chay(&c, &da, &mut |s| bao(s))?;
                crate::qa_phim::ghi_bao_cao(&c, &da)?;
                Ok(kq)
            }
            _ => crate::hinh_anh::tao_tham_chieu(&c, &da),
        }
    })
}

#[derive(serde::Deserialize)]
struct DuyetShot {
    shots: Vec<String>,
    nguoi: String,
    #[serde(default)]
    ghi_chu: String,
}

/// Người duyệt shot sau khi xem (tên người thật; tên AI bị từ chối). Shot còn lỗi nặng bị từ chối.
async fn duyet_shot(
    State(st): State<St>,
    UrlPath(ma): UrlPath<String>,
    Json(b): Json<DuyetShot>,
) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let (c, da) = mo(&st, &ma)?;
        if b.shots.is_empty() || b.shots.len() > 2000 {
            return Err(LoiHttp(
                StatusCode::BAD_REQUEST,
                "chọn ít nhất một shot".into(),
            ));
        }
        Ok(crate::qa_phim::duyet(
            &c,
            &da,
            &b.shots,
            b.nguoi.trim(),
            b.ghi_chu.trim(),
        )?)
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
struct ChonHuong {
    lo: String,
    huong: String,
    #[serde(default)]
    ghi_chu: Option<String>,
}

/// Chủ dự án chọn hướng viết lại cho một lô (0 đồng). Không đổi khi đang có bước chạy (Viết lại đọc nó).
async fn chon_huong(
    State(st): State<St>,
    UrlPath(ma): UrlPath<String>,
    Json(b): Json<ChonHuong>,
) -> Tl<Json<Value>> {
    if st.tac_vu.lock().expect("khóa").values().any(|t| !t.xong) {
        return Err(LoiHttp(
            StatusCode::CONFLICT,
            "đang có bước chạy: đợi xong rồi chọn hướng".into(),
        ));
    }
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let (_, da) = mo(&st, &ma)?;
        Ok(crate::hoi_dong::chon_huong(
            &da,
            &b.lo,
            &b.huong,
            b.ghi_chu.as_deref(),
        )?)
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

async fn hoi_dong_chay(
    State(st): State<St>,
    UrlPath((ma, giai_doan)): UrlPath<(String, String)>,
    Query(q): Query<PhamViQ>,
) -> Tl<Json<Value>> {
    chay_nen(
        &st,
        &ma,
        &format!("hoi_dong:{giai_doan}"),
        move |st, ma, bao| {
            let (c, da) = mo(st, ma).map_err(|e| Loi::DuAn(e.1))?;
            let pv = crate::hoi_dong::PhamVi::tao(&da, q.tu, q.den, q.ca_truyen)?;
            if giai_doan == "bien_tap" {
                return crate::bien_tap_van::chay(&c, &da, pv, &mut |s| bao(s));
            }
            crate::hoi_dong::chay(&c, &da, &giai_doan, pv, &mut |s| bao(s))
        },
    )
}

async fn bang_dieu_khien(State(st): State<St>) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        Ok(crate::bang_dieu_khien::tong_hop(&cfg(&st)?))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

/// Ảnh chụp hệ thống cho bộ não trò chuyện (cùng dữ liệu trang Văn phòng và Bảng điều khiển).
fn anh_chup_he_thong(st: &St, c: &CauHinh) -> Value {
    let viec = viec_nen(st);
    let ls = st.lich_su.lock().expect("khóa").clone();
    let vp = crate::van_phong_agent::tong_hop(c, &viec, &ls);
    crate::tro_chuyen::anh_chup(&vp, &crate::bang_dieu_khien::tong_hop(c))
}

async fn tro_chuyen_tt(State(st): State<St>, UrlPath(nguoi): UrlPath<String>) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let c = cfg(&st)?;
        Ok(json!({"lich_su": crate::tro_chuyen::lich_su(&c, &nguoi)?,
            "ghi_nho": crate::tro_chuyen::ghi_nho(&c)?,
            "ai": crate::tro_chuyen::trang_thai_ai(&c),
            "claude_code": crate::claude_code::trang_thai(&c),
            "cong_cu": crate::tro_chuyen::so_cong_cu(),
            "truyen_ai": crate::bang_dieu_khien::tong_hop(&c)["du_an"].as_array().into_iter().flatten()
                .filter(|d| d["quyen_ok"] == true)
                .map(|d| json!({"ma": d["ma"], "tieu_de": d["tieu_de"]})).collect::<Vec<_>>(),
            "nguoi": crate::tro_chuyen::NGUOI.iter().map(|(m, t)| json!({"ma": m, "ten": t})).collect::<Vec<_>>()}))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
struct TinMoi {
    noi_dung: String,
    #[serde(default)]
    du_an: Option<String>,
    #[serde(default)]
    dung_ai: bool,
    /// noi_bo | api | claude_code. Thiếu thì theo `dung_ai` (bản cũ của trang).
    #[serde(default)]
    dong_co: Option<String>,
}

async fn tro_chuyen_hoi(
    State(st): State<St>,
    UrlPath(nguoi): UrlPath<String>,
    Json(b): Json<TinMoi>,
) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let c = cfg(&st)?;
        let anh = anh_chup_he_thong(&st, &c);
        let dong_co = crate::tro_chuyen::DongCo::tu_chuoi(
            b.dong_co.as_deref().unwrap_or(if b.dung_ai { "api" } else { "noi_bo" }),
        )?;
        let (Some(ma), crate::tro_chuyen::DongCo::Api) = (b.du_an.clone(), dong_co) else {
            if dong_co == crate::tro_chuyen::DongCo::Api {
                return Err(LoiHttp(StatusCode::BAD_REQUEST, "chọn một truyện để ghi chi phí tin AI".into()));
            }
            return Ok(json!({"tin": crate::tro_chuyen::hoi(&c, &nguoi, &b.noi_dung, &anh, None, dong_co)?}));
        };
        let da = du_an::tim_du_an(&c, &ma)?;
        // Tin AI ghi job và chi phí vào nhật ký truyện này: giữ chỗ như một việc nền (Giám đốc "đang làm")
        // để không chạy chồng với bước sản xuất hay đăng bài của cùng truyện, theo cả hai chiều.
        let _giu = {
            let mut tv = st.tac_vu.lock().expect("khóa");
            let dang_dang = st
                .dang_dang
                .lock()
                .expect("khóa")
                .as_ref()
                .is_some_and(|d| d.du_an == ma);
            if dang_dang || tv.get(&ma).is_some_and(|t| !t.xong) {
                return Err(LoiHttp(
                    StatusCode::CONFLICT,
                    "truyện này đang chạy một việc, chọn truyện khác để ghi chi phí hoặc chờ xong"
                        .into(),
                ));
            }
            let cu = tv.insert(
                ma.clone(),
                TacVu {
                    viec: "tro_chuyen".into(),
                    bat_dau: bay_gio_utc(),
                    xong: false,
                    loi: None,
                    ket_qua: None,
                    nhat_ky: vec![],
                },
            );
            GiuChoChat {
                st: st.clone(),
                ma: ma.clone(),
                cu: Some(cu),
            }
        };
        Ok(json!({"tin": crate::tro_chuyen::hoi(&c, &nguoi, &b.noi_dung, &anh, Some(&da), dong_co)?}))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

/// Trả lại chỗ của truyện khi tin AI xong (kể cả khi lỗi hay panic): khôi phục việc nền cũ nếu có.
struct GiuChoChat {
    st: St,
    ma: String,
    cu: Option<Option<TacVu>>,
}

impl Drop for GiuChoChat {
    fn drop(&mut self) {
        let mut tv = self.st.tac_vu.lock().unwrap_or_else(|e| e.into_inner());
        tv.remove(&self.ma);
        if let Some(Some(cu)) = self.cu.take() {
            tv.insert(self.ma.clone(), cu);
        }
    }
}

async fn tro_chuyen_xoa(State(st): State<St>, UrlPath(nguoi): UrlPath<String>) -> Tl<Json<Value>> {
    crate::tro_chuyen::xoa_lich_su(&cfg(&st)?, &nguoi)?;
    Ok(Json(json!({"xong": true})))
}

#[derive(serde::Deserialize)]
struct GhiNhoMoi {
    #[serde(default)]
    noi_dung: String,
    #[serde(default)]
    so: usize,
}

async fn ghi_nho_them(State(st): State<St>, Json(b): Json<GhiNhoMoi>) -> Tl<Json<Value>> {
    Ok(Json(
        json!({"ghi_nho": crate::tro_chuyen::them_ghi_nho(&cfg(&st)?, &b.noi_dung)?}),
    ))
}

async fn ghi_nho_xoa(State(st): State<St>, Json(b): Json<GhiNhoMoi>) -> Tl<Json<Value>> {
    Ok(Json(
        json!({"ghi_nho": crate::tro_chuyen::xoa_ghi_nho(&cfg(&st)?, b.so)?}),
    ))
}

fn viec_nen(st: &St) -> Vec<crate::van_phong_agent::ViecNen> {
    let dang = st.dang_dang.lock().expect("khóa").clone();
    st.tac_vu
        .lock()
        .expect("khóa")
        .iter()
        .map(|(ma, t)| crate::van_phong_agent::ViecNen {
            du_an: ma.clone(),
            viec: t.viec.clone(),
            bat_dau: t.bat_dau.clone(),
            xong: t.xong,
            loi: t.loi.clone(),
            dong_cuoi: t.nhat_ky.last().cloned(),
        })
        .chain(dang)
        .collect()
}

/// Ảnh chụp Văn phòng agent: phòng ban, agent, việc chờ duyệt. Chỉ đọc, 0 đồng.
async fn van_phong(State(st): State<St>) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let viec = viec_nen(&st);
        let ls = st.lich_su.lock().expect("khóa").clone();
        let mut v = crate::van_phong_agent::tong_hop(&cfg(&st)?, &viec, &ls);
        v["chu_ky"] = json!(crate::van_phong_agent::chu_ky(&viec));
        Ok(v)
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

/// Luồng sự kiện (Server-Sent Events): mỗi giây so chữ ký việc nền, đổi thì báo trang tải lại văn phòng.
/// Chỉ gửi chữ ký, không gửi dữ liệu dự án.
async fn van_phong_su_kien(
    State(st): State<St>,
) -> axum::response::sse::Sse<
    impl futures_util::Stream<Item = Result<axum::response::sse::Event, std::convert::Infallible>>,
> {
    use axum::response::sse::{Event, KeepAlive, Sse};
    let luong = futures_util::stream::unfold((st, None::<String>), |(st, truoc)| async move {
        loop {
            let ck = crate::van_phong_agent::chu_ky(&viec_nen(&st));
            if truoc.as_deref() != Some(ck.as_str()) {
                let ev = Event::default().event("doi").data(ck.clone());
                return Some((Ok(ev), (st, Some(ck))));
            }
            tokio::time::sleep(std::time::Duration::from_millis(1000)).await;
        }
    });
    Sse::new(luong).keep_alive(KeepAlive::default())
}

#[derive(serde::Deserialize)]
struct KhoaMoi {
    khoa: String,
}

/// Ghi khóa API vào tệp bí mật ngoài dự án. Không trả lại, không ghi log giá trị khóa.
async fn ghi_khoa(
    State(st): State<St>,
    UrlPath(ncc): UrlPath<String>,
    Json(b): Json<KhoaMoi>,
) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        let (bien, bi_che) = crate::bang_dieu_khien::ghi_khoa(&cfg(&st)?, &ncc, &b.khoa)?;
        Ok(json!({"bien": bien, "bien_moi_truong_che": bi_che}))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
struct HoiSoDu {
    #[serde(default)]
    lam_moi: Option<u8>,
}

/// Số dư từng nhà cung cấp: Meshy và Kling hỏi API số dư (miễn phí, có giữ kết quả 10 phút), còn lại là
/// số dư ước tính từ số anh tự ghi trừ chi phí trong nhật ký.
async fn xem_so_du(State(st): State<St>, Query(q): Query<HoiSoDu>) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        Ok(crate::bang_dieu_khien::so_du(
            &cfg(&st)?,
            q.lam_moi == Some(1),
        ))
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
struct SoDuMoi {
    so_du_usd: f64,
    #[serde(default)]
    nguong_usd: Option<f64>,
}

/// Ghi số dư anh đọc trên trang nhà cung cấp (không gửi đi đâu).
async fn ghi_so_du(
    State(st): State<St>,
    UrlPath(ncc): UrlPath<String>,
    Json(b): Json<SoDuMoi>,
) -> Tl<Json<Value>> {
    let v = tokio::task::spawn_blocking(move || -> Tl<Value> {
        Ok(crate::so_du::ghi_so_du(
            &cfg(&st)?,
            &ncc,
            b.so_du_usd,
            b.nguong_usd,
        )?)
    })
    .await
    .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))??;
    Ok(Json(v))
}

async fn doc_cai_dat(State(st): State<St>) -> Tl<Json<Value>> {
    Ok(Json(crate::cai_dat::doc(&cfg(&st)?)))
}

/// Đổi cài đặt khi không có bước nào đang chạy (bước đang chạy đọc cấu hình giữa chừng).
async fn luu_cai_dat(State(st): State<St>, Json(b): Json<Value>) -> Tl<Json<Value>> {
    if st.tac_vu.lock().expect("khóa").values().any(|t| !t.xong) {
        return Err(LoiHttp(
            StatusCode::CONFLICT,
            "đang có bước chạy: đợi xong rồi lưu cài đặt".into(),
        ));
    }
    let da_doi = crate::cai_dat::luu(&cfg(&st)?, &b)?;
    Ok(Json(json!({"da_doi": da_doi})))
}

#[derive(serde::Deserialize)]
struct TenTep {
    ten: String,
}

async fn nhap(
    State(st): State<St>,
    UrlPath(ma): UrlPath<String>,
    Query(q): Query<TenTep>,
    body: Bytes,
) -> Tl<Json<Value>> {
    let ten = std::path::Path::new(&q.ten)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if ten.is_empty() || body.is_empty() {
        return Err(LoiHttp(StatusCode::BAD_REQUEST, "chưa chọn file".into()));
    }
    chay_nen(&st, &ma, "nhap", move |st, ma, _bao| {
        let (_c, da) = mo(st, ma).map_err(|e| Loi::DuAn(e.1))?;
        let tam = tempfile::tempdir()?;
        let p = tam.path().join(&ten);
        std::fs::write(&p, &body)?;
        let bc = nhap_truyen::nhap(&da, &p)?;
        Ok(serde_json::to_value(bc)?)
    })
}

async fn chay(
    State(st): State<St>,
    UrlPath((ma, buoc)): UrlPath<(String, String)>,
) -> Tl<Json<Value>> {
    chay_nen(&st, &ma, &buoc.clone(), move |st, ma, bao| {
        let (c, da) = mo(st, ma).map_err(|e| Loi::DuAn(e.1))?;
        if buoc == "tat_ca" {
            quy_trinh::chay_tat_ca(&c, &da, |b, kq| {
                bao(format!(
                    "{}. {}: {}",
                    b.so,
                    b.ten,
                    match kq {
                        Ok(_) => "xong".to_string(),
                        Err(e) => format!("lỗi - {e}"),
                    }
                ))
            })?;
            Ok(json!({"xong": true}))
        } else {
            quy_trinh::chay_buoc(&c, &da, &buoc)
        }
    })
}

/// Chạy việc dài ở luồng nền; mỗi dự án chỉ một việc một lúc. Trang web hỏi lại trạng thái qua /api/du_an/{ma}.
fn chay_nen(
    st: &St,
    ma: &str,
    viec: &str,
    f: impl FnOnce(&St, &str, &mut dyn FnMut(String)) -> KetQua<Value> + Send + 'static,
) -> Tl<Json<Value>> {
    {
        let mut tv = st.tac_vu.lock().expect("khóa");
        if tv.get(ma).is_some_and(|t| !t.xong) {
            return Err(LoiHttp(
                StatusCode::CONFLICT,
                "dự án đang chạy một việc khác, chờ xong đã".into(),
            ));
        }
        if st
            .dang_dang
            .lock()
            .expect("khóa")
            .as_ref()
            .is_some_and(|d| d.du_an == ma)
        {
            return Err(LoiHttp(
                StatusCode::CONFLICT,
                "app đang đăng video của truyện này, chờ đăng xong đã".into(),
            ));
        }
        tv.insert(
            ma.into(),
            TacVu {
                viec: viec.into(),
                bat_dau: bay_gio_utc(),
                xong: false,
                loi: None,
                ket_qua: None,
                nhat_ky: vec![],
            },
        );
    }
    let (st2, ma2) = (st.clone(), ma.to_string());
    std::thread::spawn(move || {
        let st3 = st2.clone();
        let ma3 = ma2.clone();
        let mut bao = move |s: String| {
            if let Some(t) = st3.tac_vu.lock().expect("khóa").get_mut(&ma3) {
                t.nhat_ky.push(s);
            }
        };
        let kq = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&st2, &ma2, &mut bao)));
        // Việc xong thì cập nhật sổ tay Obsidian của truyện (một chiều, lỗi không làm hỏng việc chính).
        // Bọc catch_unwind để một lỗi bất ngờ ở đây không bỏ việc kẹt ở trạng thái "đang chạy".
        if matches!(kq, Ok(Ok(_))) {
            let xuat = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mo(&st2, &ma2).map(|(c, da)| crate::kho_tri_thuc::xuat_du_an(&c, &da))
            }));
            match xuat {
                Ok(Ok(Err(e))) => eprintln!("Không cập nhật được sổ tay Obsidian của {ma2}: {e}"),
                Err(_) => eprintln!("Lỗi bất ngờ khi cập nhật sổ tay Obsidian của {ma2}"),
                _ => {}
            }
        }
        let mut tv = st2.tac_vu.lock().expect("khóa");
        if let Some(t) = tv.get_mut(&ma2) {
            t.xong = true;
            match kq {
                Ok(Ok(v)) => t.ket_qua = Some(v),
                Ok(Err(e)) => t.loi = Some(e.to_string()),
                Err(_) => {
                    t.loi = Some("lỗi bất ngờ trong app (panic) - xem cửa sổ dòng lệnh".into())
                }
            }
            let mut ls = st2.lich_su.lock().expect("khóa");
            ls.insert(
                0,
                json!({"du_an": ma2, "viec": t.viec, "bat_dau": t.bat_dau, "xong_luc": bay_gio_utc(), "loi": t.loi}),
            );
            ls.truncate(30);
        }
    });
    Ok(Json(json!({"bat_dau": true})))
}

#[derive(serde::Deserialize)]
struct QuyenMoi {
    trang_thai: String,
    pham_vi: Vec<String>,
    nguoi_xac_nhan: String,
    mo_ta_bang_chung: String,
    #[serde(default)]
    het_han: Option<String>,
}

/// Chủ dự án tự khai hồ sơ quyền qua form. App chỉ kiểm định dạng, không tự quyết thay người.
async fn luu_quyen(
    State(st): State<St>,
    UrlPath(ma): UrlPath<String>,
    Json(b): Json<QuyenMoi>,
) -> Tl<Json<Value>> {
    let (_c, da) = mo(&st, &ma)?;
    let ten = b.nguoi_xac_nhan.trim();
    let thap = ten.to_lowercase();
    if ten.chars().count() < 2
        || ["ai", "claude", "codex", "he_thong", "gia_lap", "bot"]
            .iter()
            .any(|x| thap.starts_with(x))
    {
        return Err(LoiHttp(
            StatusCode::BAD_REQUEST,
            "người xác nhận phải là tên người thật".into(),
        ));
    }
    if b.mo_ta_bang_chung.trim().chars().count() < 10 {
        return Err(LoiHttp(
            StatusCode::BAD_REQUEST,
            "mô tả bằng chứng quá ngắn: ghi rõ đã xin phép ai, khi nào, bằng cách nào".into(),
        ));
    }
    let cu = da.ho_so_quyen();
    let phien_ban = cu
        .as_ref()
        .and_then(|q| q["phien_ban"].as_i64())
        .unwrap_or(0)
        + 1;
    let het_han = b.het_han.filter(|s| !s.trim().is_empty()).map(|s| {
        if s.len() == 10 {
            format!("{s}T23:59:59Z")
        } else {
            s
        }
    });
    let q = json!({"phien_ban_hop_dong": "2.0", "project_id": da.project_id, "phien_ban": phien_ban, "trang_thai": b.trang_thai,
        "pham_vi": b.pham_vi,
        "bang_chung": [{"ma_bang_chung": format!("BC-{}-{phien_ban:03}", da.project_id), "project_id": da.project_id,
            "loai": "tu_xac_nhan_chu_du_an", "mo_ta": b.mo_ta_bang_chung.trim(), "tep": null, "sha256_tep": null, "trang_thai": "DA_XAC_MINH"}],
        "nguoi_xac_nhan": ten, "xac_nhan_luc": bay_gio_utc(), "het_han": het_han,
        "ghi_chu": "Chủ dự án tự khai qua giao diện NovelStudio."});
    if let Some(l) = crate::cong::loi_ho_so_quyen(&q) {
        return Err(LoiHttp(
            StatusCode::BAD_REQUEST,
            format!("hồ sơ chưa hợp lệ: {l}"),
        ));
    }
    ghi_json_nguyen_tu(&da.p(TEP_QUYEN)?, &q)?;
    da.nhat_ky.ghi("cap_nhat_quyen", json!({"phien_ban": phien_ban, "trang_thai": q["trang_thai"], "pham_vi": q["pham_vi"], "nguoi": ten}), None, None)?;
    Ok(Json(json!({"ok": true, "phien_ban": phien_ban})))
}

async fn mo_thu_muc(State(st): State<St>, UrlPath(ma): UrlPath<String>) -> Tl<Json<Value>> {
    let (_c, da) = mo(&st, &ma)?;
    open::that_detached(&da.thu_muc)
        .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(json!({"ok": true})))
}

/// Phục vụ file trong dự án (video, ảnh, phụ đề) để xem trước; hỗ trợ tua video (Range).
async fn tep(
    State(st): State<St>,
    UrlPath((ma, rel)): UrlPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let p = match mo(&st, &ma).and_then(|(_, da)| da.p(&rel).map_err(LoiHttp::from)) {
        Ok(p) if p.is_file() => p,
        Ok(_) => return (StatusCode::NOT_FOUND, "không có file").into_response(),
        Err(e) => return e.into_response(),
    };
    let mut req = Request::new(axum::body::Body::empty());
    *req.headers_mut() = headers;
    match tower_http::services::ServeFile::new(p).oneshot(req).await {
        Ok(r) => r.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ------------------------------------------------------------------ Phòng Tư liệu

async fn tu_lieu_tt(State(st): State<St>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || Ok(crate::tu_lieu::tong_quan(&cfg(&st)?))).await?,
    ))
}

#[derive(serde::Deserialize)]
struct TimTuLieu {
    tu_khoa: String,
    nguon: Vec<String>,
    #[serde(default)]
    ngon_ngu: Option<String>,
    #[serde(default)]
    so: Option<usize>,
}

/// Tìm trong kho mở (miễn phí). Chỉ gọi mạng với nguồn có cổng đã mở.
async fn tu_lieu_tim(State(st): State<St>, Json(b): Json<TimTuLieu>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || {
            let yc = crate::tu_lieu::YeuCauTim {
                tu_khoa: b.tu_khoa,
                nguon: b.nguon,
                ngon_ngu: b.ngon_ngu.unwrap_or_else(|| "vi".into()),
                so: b.so.unwrap_or(6),
            };
            Ok(crate::tu_lieu::tim(
                &cfg(&st)?,
                &yc,
                &crate::tu_lieu::MayChuThat::default(),
            )?)
        })
        .await?,
    ))
}

#[derive(serde::Deserialize)]
struct LuuTuLieu {
    muc: Value,
    #[serde(default)]
    du_an: Option<String>,
    #[serde(default)]
    ghi_chu: Option<String>,
}

async fn tu_lieu_luu(State(st): State<St>, Json(b): Json<LuuTuLieu>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || {
            let du_an = b.du_an.filter(|d| !d.is_empty());
            Ok(crate::tu_lieu::luu(
                &cfg(&st)?,
                &b.muc,
                du_an.as_deref(),
                b.ghi_chu.as_deref(),
                &crate::tu_lieu::MayChuThat::default(),
            )?)
        })
        .await?,
    ))
}

/// Xuất lại sổ tay Obsidian cho mọi truyện (một chiều, không ghi đè note anh đã sửa).
async fn kho_tri_thuc_xuat(State(st): State<St>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || Ok(crate::kho_tri_thuc::xuat_tat_ca(&cfg(&st)?)?)).await?,
    ))
}

async fn tu_lieu_anh(
    State(st): State<St>,
    UrlPath(ten): UrlPath<String>,
    headers: HeaderMap,
) -> Response {
    let p = match cfg(&st).map(|c| crate::tu_lieu::tep_anh(&c, &ten)) {
        Ok(Some(p)) => p,
        Ok(None) => return (StatusCode::NOT_FOUND, "không có ảnh").into_response(),
        Err(e) => return LoiHttp::from(e).into_response(),
    };
    let mut req = Request::new(axum::body::Body::empty());
    *req.headers_mut() = headers;
    match tower_http::services::ServeFile::new(p).oneshot(req).await {
        Ok(r) => r.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

// ------------------------------------------------------------------ Tài khoản kênh, đăng bài

/// Chạy blocking, đổi lỗi thành HTTP 400.
async fn chan<T: Send + 'static>(f: impl FnOnce() -> Tl<T> + Send + 'static) -> Tl<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| LoiHttp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

async fn kenh_tt(State(st): State<St>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || {
            let c = cfg(&st)?;
            let mut v = crate::tai_khoan_kenh::trang_thai(&c);
            v["cong_dang"] = crate::dang_bai::trang_thai_cong_dang(&c);
            Ok(v)
        })
        .await?,
    ))
}

#[derive(serde::Deserialize)]
struct UngDung {
    client_id: String,
    client_secret: String,
}

/// Ghi thông tin ứng dụng OAuth (ngoài dự án). Không trả lại secret.
async fn kenh_ung_dung(
    State(st): State<St>,
    UrlPath(nt): UrlPath<String>,
    Json(b): Json<UngDung>,
) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || {
            Ok(crate::tai_khoan_kenh::ghi_ung_dung(
                &cfg(&st)?,
                &nt,
                &b.client_id,
                &b.client_secret,
            )?)
        })
        .await?,
    ))
}

/// Bắt đầu đăng nhập: mở trang đăng nhập chính thức trong trình duyệt, trả URL để trang hiện dự phòng.
async fn kenh_ket_noi(State(st): State<St>, UrlPath(nt): UrlPath<String>) -> Tl<Json<Value>> {
    let cong = st.cong;
    let url = chan(move || Ok(crate::tai_khoan_kenh::bat_dau(&cfg(&st)?, &nt, cong)?)).await?;
    if !cfg!(test) {
        let _ = open::that_detached(&url);
    }
    Ok(Json(json!({"url": url})))
}

async fn kenh_ngat(State(st): State<St>, UrlPath(nt): UrlPath<String>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || Ok(crate::tai_khoan_kenh::ngat_ket_noi(&cfg(&st)?, &nt)?)).await?,
    ))
}

#[derive(serde::Deserialize)]
struct ChonTrang {
    id: String,
}

async fn kenh_chon_trang(State(st): State<St>, Json(b): Json<ChonTrang>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || Ok(crate::tai_khoan_kenh::chon_trang(&cfg(&st)?, &b.id)?)).await?,
    ))
}

#[derive(serde::Deserialize)]
struct OauthVe {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

fn thoat_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Trình duyệt quay về từ trang đăng nhập Google/Meta.
async fn oauth_ve(
    State(st): State<St>,
    UrlPath(nt): UrlPath<String>,
    Query(q): Query<OauthVe>,
) -> Html<String> {
    let kq = chan(move || {
        if let Some(e) = q.error {
            return Err(LoiHttp(
                StatusCode::BAD_REQUEST,
                format!("anh đã hủy hoặc nền tảng từ chối ({e})"),
            ));
        }
        Ok(crate::tai_khoan_kenh::hoan_tat(
            &cfg(&st)?,
            &nt,
            q.code.as_deref().unwrap_or(""),
            q.state.as_deref().unwrap_or(""),
        )?)
    })
    .await;
    let (tieu_de, noi_dung) = match kq {
        Ok(v) => (
            "Đã kết nối",
            format!(
                "Đã nối {}. Quay lại app để tạo bài đăng.",
                thoat_html(
                    v["kenh"]["ten"]
                        .as_str()
                        .map(|t| format!("kênh YouTube “{t}”"))
                        .unwrap_or_else(|| "Trang Facebook".into())
                        .as_str()
                )
            ),
        ),
        Err(LoiHttp(_, e)) => ("Chưa kết nối được", thoat_html(&e)),
    };
    Html(format!(
        "<!DOCTYPE html><html lang=\"vi\"><meta charset=\"utf-8\"><title>{tieu_de}</title>\
<body style=\"font-family:system-ui,sans-serif;background:#2a1f57;color:#f4f0ff;padding:48px\">\
<h1>{tieu_de}</h1><p>{noi_dung}</p><p><a style=\"color:#c6b3ff\" href=\"/#/tai-khoan\">Về trang Tài khoản kênh</a></p></body></html>"
    ))
}

async fn lich_dang(State(st): State<St>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || Ok(json!({"bai": crate::dang_bai::tat_ca(&cfg(&st)?)}))).await?,
    ))
}

/// Hàng đợi bài đăng của một truyện + video đã qua cổng phát hành (nếu có) + trạng thái kết nối.
async fn dang_bai_ds(State(st): State<St>, UrlPath(ma): UrlPath<String>) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || {
            let (c, da) = mo(&st, &ma)?;
            let video = match crate::dang_bai::video_da_duyet(&da) {
                Ok((rel, sha, meta)) => {
                    json!({"dat": true, "duong_dan": rel, "sha256": sha, "metadata_mau": meta})
                }
                Err(e) => json!({"dat": false, "ly_do": e.to_string()}),
            };
            Ok(json!({"bai": crate::dang_bai::ds(&da)?, "video": video, "cong_dang": crate::dang_bai::trang_thai_cong_dang(&c),
                "kenh": crate::tai_khoan_kenh::trang_thai(&c), "tieu_de": da.tieu_de()}))
        })
        .await?,
    ))
}

async fn dang_bai_tao(
    State(st): State<St>,
    UrlPath(ma): UrlPath<String>,
    Json(b): Json<crate::dang_bai::BaiMoi>,
) -> Tl<Json<Value>> {
    Ok(Json(
        chan(move || {
            let (_c, da) = mo(&st, &ma)?;
            Ok(crate::dang_bai::tao(&da, &b)?)
        })
        .await?,
    ))
}

#[derive(serde::Deserialize, Default)]
struct ViecBai {
    #[serde(default)]
    nguoi: String,
}

/// duyet (cần tên người) | huy.
async fn dang_bai_viec(
    State(st): State<St>,
    UrlPath((ma, id, viec)): UrlPath<(String, String, String)>,
    b: Option<Json<ViecBai>>,
) -> Tl<Json<Value>> {
    let b = b.map(|Json(b)| b).unwrap_or_default();
    Ok(Json(
        chan(move || {
            let (_c, da) = mo(&st, &ma)?;
            Ok(match viec.as_str() {
                "duyet" => crate::dang_bai::duyet(&da, &id, &b.nguoi)?,
                "huy" => crate::dang_bai::huy(&da, &id)?,
                _ => return Err(LoiHttp(StatusCode::NOT_FOUND, "việc lạ".into())),
            })
        })
        .await?,
    ))
}

/// Lịch chạy nền: dọn bài kẹt khi mở app, rồi mỗi chu kỳ đăng bài đã duyệt tới giờ.
fn chay_lich(st: St) {
    tokio::spawn(async move {
        // Chỉ một cửa sổ app giữ lịch đăng (khóa tệp của hệ điều hành, tự nhả khi app tắt).
        let st0 = st.clone();
        let khoa = tokio::task::spawn_blocking(move || {
            crate::nhat_ky::KhoaTep::lay(
                &st0.goc.join("01_cau_hinh/lich_dang.lock"),
                // Bản cũ vừa được bảo nhường chỗ có thể chưa thoát hẳn: chờ nó nhả khóa.
                Duration::from_secs(5),
            )
        })
        .await;
        let Ok(Ok(_khoa)) = khoa else {
            eprintln!(
                "Lịch đăng: một cửa sổ NovelStudio khác đang giữ lịch đăng, cửa sổ này không tự đăng."
            );
            return;
        };
        let st0 = st.clone();
        let _ = tokio::task::spawn_blocking(move || {
            if let Ok(c) = cfg(&st0) {
                let n = crate::dang_bai::don_dang_do(&c);
                if n > 0 {
                    eprintln!("Lịch đăng: {n} bài bị ngắt giữa chừng lần trước, đã chuyển sang lỗi để anh kiểm tra.");
                }
            }
        })
        .await;
        let mut nhip = tokio::time::interval(crate::lich_chay::CHU_KY);
        loop {
            nhip.tick().await;
            let st1 = st.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let Ok(c) = cfg(&st1) else { return };
                let st2 = st1.clone();
                crate::lich_chay::mot_vong(&c, &mut |dang| {
                    // Giữ khóa tac_vu khi kiểm và đặt dang_dang: chay_nen kiểm cùng khóa này nên hai bên không chồng nhau.
                    let tv = st2.tac_vu.lock().expect("khóa");
                    if let Some((ma, _, _)) = dang
                        && tv.get(ma).is_some_and(|t| !t.xong)
                    {
                        return false;
                    }
                    *st2.dang_dang.lock().expect("khóa") =
                        dang.map(|(ma, _id, td)| crate::van_phong_agent::ViecNen {
                            du_an: ma.into(),
                            viec: "dang_bai".into(),
                            bat_dau: bay_gio_utc(),
                            xong: false,
                            loi: None,
                            dong_cuoi: Some(format!("Đang đăng “{td}”")),
                        });
                    true
                });
            })
            .await;
        }
    });
}

/// Mở app: tìm cổng trống, mở trình duyệt, chạy tới khi đóng cửa sổ dòng lệnh.
const PHIEN_BAN: &str = env!("CARGO_PKG_VERSION");
const DUNG_LUC: &str = env!("NOVELSTUDIO_DUNG_LUC");
/// Tab cuối cùng đóng mà không tab nào mở lại trong khoảng này thì app thoát.
const CHO_SAU_KHI_DONG: Duration = Duration::from_secs(20);
/// Tab im lặng quá lâu coi như đã đóng (tab ẩn bị trình duyệt hãm còn khoảng 1 lần/phút).
const CHO_MAT_TIN_HIEU: Duration = Duration::from_secs(180);

#[derive(Default)]
struct TabMo {
    tab: HashMap<String, Instant>,
    /// Lúc tab cuối cùng đóng (None: chưa từng có tab, hoặc còn tab đang mở).
    het_tab_luc: Option<Instant>,
}

impl TabMo {
    fn don_tab_cu(&mut self) {
        let truoc = self.tab.len();
        self.tab.retain(|_, t| t.elapsed() <= CHO_MAT_TIN_HIEU);
        if truoc > 0 && self.tab.is_empty() {
            self.het_tab_luc = Some(
                Instant::now()
                    .checked_sub(CHO_SAU_KHI_DONG)
                    .unwrap_or_else(Instant::now),
            );
        }
    }

    /// Đã từng có tab, giờ không còn tab nào, và đã chờ đủ lâu.
    fn nen_thoat(&mut self) -> bool {
        self.don_tab_cu();
        self.tab.is_empty()
            && self
                .het_tab_luc
                .is_some_and(|t| t.elapsed() >= CHO_SAU_KHI_DONG)
    }
}

fn mo_ta_phien_ban(goc: &std::path::Path) -> Value {
    json!({
        "ung_dung": "NovelStudio",
        "phien_ban": PHIEN_BAN,
        "dung_luc": DUNG_LUC.parse::<u64>().unwrap_or(0),
        "goc": goc.to_string_lossy(),
    })
}

async fn phien_ban(State(st): State<St>) -> Json<Value> {
    Json(mo_ta_phien_ban(&st.goc))
}

#[derive(serde::Deserialize, Default)]
struct TinHieuSong {
    #[serde(default)]
    tab: String,
    #[serde(default)]
    dong: bool,
}

/// Mỗi tab gửi tín hiệu định kỳ kèm mã tab; `dong: true` khi tab đó đóng hoặc tải lại.
async fn song(State(st): State<St>, body: Bytes) -> Json<Value> {
    let th: TinHieuSong = serde_json::from_slice(&body).unwrap_or_default();
    let ma: String = th.tab.chars().take(64).collect();
    let mut t = st.tab_mo.lock().unwrap_or_else(|e| e.into_inner());
    if th.dong {
        t.tab.remove(&ma);
        if t.tab.is_empty() {
            t.het_tab_luc = Some(Instant::now());
        }
    } else if t.tab.len() < 64 || t.tab.contains_key(&ma) {
        t.tab.insert(ma, Instant::now());
        t.het_tab_luc = None;
    }
    Json(json!({"ok": true}))
}

#[derive(serde::Deserialize, Default)]
struct YeuCauThoat {
    /// Bản mới hỏi nhường chỗ: chỉ thoát khi không có việc nền đang chạy.
    #[serde(default)]
    khi_ranh: bool,
}

/// Nút Thoát trong app (anh đã xác nhận), hoặc bản mới hơn vừa mở lên xin bản cũ nhường chỗ.
async fn thoat(State(st): State<St>, body: Bytes) -> Json<Value> {
    let yc: YeuCauThoat = serde_json::from_slice(&body).unwrap_or_default();
    if yc.khi_ranh && dang_ban(&st) {
        return Json(json!({"ok": false, "dang_ban": true}));
    }
    st.tat.notify_one();
    Json(json!({"ok": true}))
}

fn dang_ban(st: &TrangThaiApp) -> bool {
    let co_tac_vu = st
        .tac_vu
        .lock()
        .map(|m| m.values().any(|t| !t.xong))
        .unwrap_or(false);
    let dang_dang = st.dang_dang.lock().map(|d| d.is_some()).unwrap_or(false);
    co_tac_vu || dang_dang
}

/// Thoát khi mọi tab đã đóng, không còn việc nền đang chạy và không còn bài đã duyệt chờ tới giờ đăng.
fn canh_gac_thoat(st: St) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let het_tab = st
                .tab_mo
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .nen_thoat();
            if !het_tab || dang_ban(&st) {
                continue;
            }
            let st1 = st.clone();
            let con_bai_hen = tokio::task::spawn_blocking(move || {
                cfg(&st1).is_ok_and(|c| crate::dang_bai::con_bai_cho_dang(&c))
            })
            .await
            .unwrap_or(true);
            if !con_bai_hen {
                st.tat.notify_one();
                return;
            }
        }
    });
}

/// Hỏi cổng xem có NovelStudio nào đang chạy không; trả về mô tả phiên bản của nó.
fn hoi_ban_dang_chay(agent: &ureq::Agent, cong: u16) -> Option<Value> {
    let mut tl = agent
        .get(format!("http://127.0.0.1:{cong}/api/phien_ban"))
        .call()
        .ok()?;
    if tl.status() != 200 {
        return None;
    }
    let v: Value = serde_json::from_str(&tl.body_mut().read_to_string().ok()?).ok()?;
    (v["ung_dung"] == "NovelStudio").then_some(v)
}

/// Kết quả dọn bản đang chạy của cùng thư mục gốc.
enum BanDangChay {
    Khong,
    /// Đúng bản này đang chạy ở cổng đó: chỉ cần mở lại tab.
    CungBan(u16),
    /// Bản khác đang chạy việc nền nên chưa nhường chỗ.
    DangBan(u16),
}

/// Bản cùng số, cùng lúc dựng, cùng thư mục đang chạy: mở lại tab. Bản khác của cùng thư mục:
/// xin nó thoát (chỉ khi rảnh) để bản này thay. Thư mục gốc khác thì để yên.
fn don_ban_cu(goc: &std::path::Path, cong_thu: &[u16]) -> BanDangChay {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_millis(800)))
        .build()
        .into();
    let toi = mo_ta_phien_ban(goc);
    let mut da_bao = vec![];
    for &cong in cong_thu {
        let Some(v) = hoi_ban_dang_chay(&agent, cong) else {
            continue;
        };
        if v["goc"] != toi["goc"] {
            continue;
        }
        if v == toi {
            return BanDangChay::CungBan(cong);
        }
        let tl: Option<Value> = agent
            .post(format!("http://127.0.0.1:{cong}/api/thoat"))
            .header("X-NovelStudio", "1")
            .header("Content-Type", "application/json")
            .send(r#"{"khi_ranh":true}"#)
            .ok()
            .and_then(|mut r| serde_json::from_str(&r.body_mut().read_to_string().ok()?).ok());
        if tl.is_some_and(|t| t["dang_ban"] == true) {
            return BanDangChay::DangBan(cong);
        }
        da_bao.push(cong);
    }
    // Chờ bản cũ nhả cổng.
    for _ in 0..20 {
        if da_bao
            .iter()
            .all(|&c| hoi_ban_dang_chay(&agent, c).is_none())
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    BanDangChay::Khong
}

pub fn chay_app(goc: PathBuf, mo_trinh_duyet: bool) -> KetQua<()> {
    const CONG: [u16; 4] = [17890, 17891, 17892, 17893];
    match don_ban_cu(&goc, &CONG) {
        BanDangChay::Khong => {}
        BanDangChay::CungBan(cong) => {
            // Đúng bản này đã mở sẵn: chỉ mở lại tab, không chạy bản thứ hai.
            if mo_trinh_duyet {
                let _ = open::that_detached(format!("http://127.0.0.1:{cong}/"));
            }
            return Ok(());
        }
        BanDangChay::DangBan(cong) => {
            if mo_trinh_duyet {
                let _ = open::that_detached(format!("http://127.0.0.1:{cong}/"));
            }
            return Err(Loi::CauHinh(
                "bản NovelStudio đang mở còn chạy việc nền (dựng phim hoặc đăng bài), nên bản mới chưa thay được. \
                 Em đã mở lại bản đang chạy; chờ việc xong, bấm Thoát app rồi mở lại."
                    .into(),
            ));
        }
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let mut nghe = None;
        for cong in CONG.into_iter().chain([0]) {
            if let Ok(l) = tokio::net::TcpListener::bind(("127.0.0.1", cong)).await {
                nghe = Some(l);
                break;
            }
        }
        let nghe = nghe.ok_or_else(|| Loi::CauHinh("không mở được cổng mạng cục bộ".into()))?;
        let cong = nghe.local_addr()?.port();
        let url = format!("http://127.0.0.1:{cong}/");
        println!(
            "NovelStudio {PHIEN_BAN} đang chạy tại {url}\nThư mục: {}\nTắt app: bấm Thoát trong app hoặc đóng hết tab.",
            goc.display()
        );
        if mo_trinh_duyet {
            let _ = open::that_detached(&url);
        }
        let st = tao_trang_thai(goc, cong);
        chay_lich(st.clone());
        canh_gac_thoat(st.clone());
        let tat = st.tat.clone();
        tokio::select! {
            r = axum::serve(nghe, router_tu(st)).into_future() => r?,
            _ = tat.notified() => {
                // Cho câu trả lời của /api/thoat kịp về trình duyệt, rồi tắt hẳn (kể cả kết nối SSE còn mở).
                tokio::time::sleep(Duration::from_millis(500)).await;
                std::process::exit(0);
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod thu_vong_doi {
    use super::*;

    #[test]
    fn chua_tung_co_tab_thi_khong_thoat() {
        assert!(!TabMo::default().nen_thoat());
    }

    #[test]
    fn con_mot_tab_thi_khong_thoat_het_tab_thi_cho_roi_thoat() {
        let mut t = TabMo::default();
        t.tab.insert("a".into(), Instant::now());
        t.tab.insert("b".into(), Instant::now());
        t.tab.remove("a");
        assert!(!t.nen_thoat(), "tab b còn mở");
        t.tab.remove("b");
        t.het_tab_luc = Some(Instant::now());
        assert!(!t.nen_thoat(), "vừa đóng, còn trong thời gian chờ");
        t.het_tab_luc = Instant::now().checked_sub(CHO_SAU_KHI_DONG);
        assert!(t.nen_thoat());
    }

    #[test]
    fn tab_im_lang_qua_lau_coi_nhu_da_dong() {
        let mut t = TabMo::default();
        if let Some(cu) = Instant::now().checked_sub(CHO_MAT_TIN_HIEU + Duration::from_secs(1)) {
            t.tab.insert("a".into(), cu);
            assert!(t.nen_thoat());
        }
    }
}
