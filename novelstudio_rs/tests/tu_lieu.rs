//! Phòng Tư liệu: tìm và lưu với máy chủ GIẢ (không mạng, 0 đồng). Cổng đóng thì không gọi mạng;
//! mở cổng nào chỉ gọi nguồn của cổng đó; lưu ảnh ghi tệp, mục lục và note Obsidian kèm giấy phép;
//! mục do trình duyệt gửi lên với địa chỉ lạ bị từ chối trước khi tải.
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong};
use novelstudio::tien_ich::doc_json;
use novelstudio::tu_lieu::{self, MayChu, PhanHoiWeb, YeuCauTim};
use novelstudio::{du_an, mau};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Mutex;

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

const JPG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F'];

#[derive(Default)]
struct MayGia {
    da_goi: Mutex<Vec<String>>,
}

impl MayChu for MayGia {
    fn lay(&self, url: &str, _toi_da: u64) -> Result<PhanHoiWeb, String> {
        assert!(tu_lieu::url_hop_le(url), "gọi địa chỉ lạ: {url}");
        self.da_goi.lock().unwrap().push(url.to_string());
        let j = |v: Value| {
            Ok(PhanHoiWeb {
                ma: 200,
                loai: "application/json".into(),
                than: serde_json::to_vec(&v).unwrap(),
            })
        };
        if url.contains("vi.wikipedia.org/w/api.php") {
            return j(json!({"query": {"search": [{"title": "Kinh thành Huế", "pageid": 1}]}}));
        }
        if url.contains("/page/summary/") {
            return j(
                json!({"title": "Kinh thành Huế", "pageid": 1, "description": "thành lũy",
                "extract": "Kinh thành Huế là <b>tòa thành</b> ở cố đô Huế.",
                "content_urls": {"desktop": {"page": "https://vi.wikipedia.org/wiki/Kinh_th%C3%A0nh_Hu%E1%BA%BF"}}}),
            );
        }
        if url.starts_with("https://commons.wikimedia.org/w/api.php") {
            return j(json!({"query": {"pages": {
                "22": {"pageid": 22, "index": 2, "title": "File:Hue gate 1900.jpg", "imageinfo": [{
                    "mime": "image/jpeg", "thumburl": "https://upload.wikimedia.org/thumb/hue.jpg",
                    "descriptionurl": "https://commons.wikimedia.org/wiki/File:Hue_gate_1900.jpg",
                    "extmetadata": {"LicenseShortName": {"value": "Public domain"},
                        "Artist": {"value": "<a href=\"x\">Unknown</a>"},
                        "DateTimeOriginal": {"value": "1900"},
                        "ImageDescription": {"value": "Cổng <i>Ngọ Môn</i>"}}}]},
                "11": {"pageid": 11, "index": 1, "title": "File:Hue map.svg", "imageinfo": [{
                    "mime": "image/svg+xml", "url": "https://upload.wikimedia.org/map.svg", "extmetadata": {}}]},
                "33": {"pageid": 33, "index": 3, "title": "File:Hue 2020.jpg", "imageinfo": [{
                    "mime": "image/jpeg", "thumburl": "https://upload.wikimedia.org/thumb/h2.jpg",
                    "descriptionurl": "https://commons.wikimedia.org/wiki/File:Hue_2020.jpg",
                    "extmetadata": {"LicenseShortName": {"value": "CC BY-SA 4.0"}, "Artist": {"value": "Ai đó"}}}]}
            }}}));
        }
        if url.contains("metmuseum.org/public/collection/v1.1/search") {
            return j(json!({"total": 2, "objectIDs": [7, 8]}));
        }
        if url.ends_with("/objects/7") {
            return j(
                json!({"objectID": 7, "title": "Áo giáp", "isPublicDomain": true,
                "primaryImageSmall": "https://images.metmuseum.org/a.jpg", "objectDate": "1700",
                "culture": "Japan", "objectURL": "https://www.metmuseum.org/art/collection/search/7"}),
            );
        }
        if url.ends_with("/objects/8") {
            return j(json!({"objectID": 8, "title": "Không ảnh", "primaryImageSmall": ""}));
        }
        if url.starts_with("https://api.artic.edu/") {
            return j(
                json!({"config": {"iiif_url": "https://www.artic.edu/iiif/2"},
                "data": [{"id": 5, "title": "Rồng", "image_id": "abc-123", "is_public_domain": false}]}),
            );
        }
        if url.starts_with("https://www.loc.gov/photos/") {
            return j(
                json!({"results": [{"title": "Hue street", "url": "https://www.loc.gov/item/2001/",
                "image_url": ["https://tile.loc.gov/s.jpg#h=100&w=80", "https://tile.loc.gov/l.jpg#h=1000&w=800"],
                "rights": "No known restrictions on publication.", "date": "1905"}]}),
            );
        }
        if url.ends_with(".jpg") {
            return Ok(PhanHoiWeb {
                ma: 200,
                loai: "image/jpeg".into(),
                than: JPG.to_vec(),
            });
        }
        Err(format!("máy giả không biết {url}"))
    }
}

fn yc(nguon: &[&str]) -> YeuCauTim {
    YeuCauTim {
        tu_khoa: "kinh thành Huế".into(),
        nguon: nguon.iter().map(|x| x.to_string()).collect(),
        ngon_ngu: "vi".into(),
        so: 3,
    }
}

fn mo(goc: &Path, ncc: &str) {
    doi_trang_thai_cong(goc, "mo-api", "Chu Du An", Some(ncc), Some(5.0), Some(1.0)).unwrap();
}

#[test]
fn cong_dong_thi_khong_goi_mang() {
    let t = tempfile::tempdir().unwrap();
    tao_goc(t.path());
    let cfg = CauHinh::nap(t.path()).unwrap();
    let may = MayGia::default();
    let kq = tu_lieu::tim(
        &cfg,
        &yc(&["wikipedia", "commons", "met", "aic", "loc"]),
        &may,
    )
    .unwrap();
    assert!(may.da_goi.lock().unwrap().is_empty());
    assert_eq!(kq["bi_chan"].as_array().unwrap().len(), 5);
    assert!(
        kq["bi_chan"][0]["lenh"]
            .as_str()
            .unwrap()
            .contains("--nha-cung-cap wikipedia")
    );
    assert!(
        kq["bi_chan"][2]["lenh"]
            .as_str()
            .unwrap()
            .contains("--nha-cung-cap thu_vien_mo")
    );
    // Trang tổng quan cũng báo cổng đóng.
    let tq = tu_lieu::tong_quan(&cfg);
    assert!(
        tq["nguon"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["mo"] == false)
    );
}

#[test]
fn yeu_cau_sai_bi_tu_choi() {
    let t = tempfile::tempdir().unwrap();
    tao_goc(t.path());
    let cfg = CauHinh::nap(t.path()).unwrap();
    let may = MayGia::default();
    let mut y = yc(&["commons"]);
    y.tu_khoa = "a".into();
    assert!(tu_lieu::tim(&cfg, &y, &may).is_err());
    let mut y = yc(&["google"]);
    assert!(tu_lieu::tim(&cfg, &y, &may).is_err());
    y = yc(&["commons"]);
    y.ngon_ngu = "xx".into();
    assert!(tu_lieu::tim(&cfg, &y, &may).is_err());
    y = yc(&["commons"]);
    y.so = 50;
    assert!(tu_lieu::tim(&cfg, &y, &may).is_err());
}

#[test]
fn tim_luu_va_ghi_note_obsidian() {
    let t = tempfile::tempdir().unwrap();
    let goc = t.path();
    tao_goc(goc);
    mo(goc, "wikipedia");
    let cfg = CauHinh::nap(goc).unwrap();
    du_an::tao_du_an(&cfg, "NV009", mau::TIEU_DE, "NovelStudio", "mẫu").unwrap();
    let may = MayGia::default();

    // Chỉ cổng wikipedia mở: Met, AIC, LoC bị bỏ qua, không gọi.
    let kq = tu_lieu::tim(&cfg, &yc(&["wikipedia", "commons", "met"]), &may).unwrap();
    assert_eq!(kq["bi_chan"].as_array().unwrap().len(), 1);
    assert!(
        may.da_goi
            .lock()
            .unwrap()
            .iter()
            .all(|u| !u.contains("metmuseum"))
    );
    let ds = kq["ket_qua"].as_array().unwrap();
    // 1 bài viết + 2 ảnh (bỏ tệp SVG), ảnh theo thứ tự kết quả tìm.
    assert_eq!(ds.len(), 3, "{ds:?}");
    assert_eq!(ds[0]["loai"], "bai_viet");
    assert_eq!(ds[0]["tom_tat"], "Kinh thành Huế là tòa thành ở cố đô Huế.");
    assert_eq!(ds[1]["tieu_de"], "Hue gate 1900");
    assert_eq!(ds[1]["muc_dung"], "dung_duoc");
    assert_eq!(ds[1]["tac_gia"], "Unknown");
    assert_eq!(ds[2]["muc_dung"], "ghi_cong");

    // Lưu ảnh: có tệp ảnh, mục lục, note Obsidian có giấy phép và nhúng ảnh.
    let r = tu_lieu::luu(
        &cfg,
        &ds[1],
        Some("NV009"),
        Some("dùng cho cảnh cổng thành"),
        &may,
    )
    .unwrap();
    assert_eq!(r["da_co"], false);
    let tep = r["muc"]["tep"].as_str().unwrap();
    assert!(tep.starts_with("05_thu_vien_dung_chung/tu_lieu/anh/hue_gate_1900-"));
    assert_eq!(std::fs::read(goc.join(tep)).unwrap(), JPG);
    let note = std::fs::read_to_string(goc.join(r["muc"]["note"].as_str().unwrap())).unwrap();
    assert!(note.contains("nhan: THAM_KHAO"));
    assert!(note.contains("giay_phep: \"Public domain\""));
    assert!(note.contains(&format!("![[{tep}]]")));
    assert!(note.contains("du_an/NV009"));
    assert!(note.contains("dùng cho cảnh cổng thành"));
    let ten = Path::new(tep).file_name().unwrap().to_str().unwrap();
    assert!(tu_lieu::tep_anh(&cfg, ten).is_some());
    assert!(tu_lieu::tep_anh(&cfg, "../../CLAUDE.md").is_none());

    // Lưu lại: không tải lại.
    let so_goi = may.da_goi.lock().unwrap().len();
    let r2 = tu_lieu::luu(&cfg, &ds[1], None, None, &may).unwrap();
    assert_eq!(r2["da_co"], true);
    assert_eq!(may.da_goi.lock().unwrap().len(), so_goi);

    // Lưu bài viết: không tải ảnh, note có tóm tắt.
    let r3 = tu_lieu::luu(&cfg, &ds[0], None, None, &may).unwrap();
    assert_eq!(r3["muc"]["tep"], "");
    let note = std::fs::read_to_string(goc.join(r3["muc"]["note"].as_str().unwrap())).unwrap();
    assert!(note.contains("## Tóm tắt"));
    assert_eq!(tu_lieu::thong_ke(&cfg), (1, 1));
    let ml = doc_json(&goc.join(tu_lieu::REL_MUC_LUC)).unwrap();
    assert_eq!(ml["muc"].as_array().unwrap().len(), 2);
}

#[test]
fn bao_tang_va_thu_vien_doc_dung_giay_phep() {
    let t = tempfile::tempdir().unwrap();
    let goc = t.path();
    tao_goc(goc);
    mo(goc, "thu_vien_mo");
    let cfg = CauHinh::nap(goc).unwrap();
    let may = MayGia::default();
    let kq = tu_lieu::tim(&cfg, &yc(&["met", "aic", "loc", "commons"]), &may).unwrap();
    let ds = kq["ket_qua"].as_array().unwrap();
    assert_eq!(ds.len(), 3, "{ds:?}");
    // Met: hiện vật không ảnh bị bỏ; CC0.
    assert_eq!(ds[0]["id"], "met:7");
    assert_eq!(ds[0]["muc_dung"], "dung_duoc");
    // AIC có bản quyền: chỉ tham khảo, ảnh IIIF.
    assert_eq!(ds[1]["muc_dung"], "chi_tham_khao");
    assert_eq!(
        ds[1]["anh_lon"],
        "https://www.artic.edu/iiif/2/abc-123/full/843,/0/default.jpg"
    );
    // LoC: bỏ phần #h=..; "No known restrictions" vẫn ghi công.
    assert_eq!(ds[2]["anh_lon"], "https://tile.loc.gov/l.jpg");
    assert_eq!(ds[2]["muc_dung"], "ghi_cong");
    assert_eq!(ds[2]["id"], "loc:2001");
}

#[test]
fn muc_gia_mao_bi_tu_choi_truoc_khi_tai() {
    let t = tempfile::tempdir().unwrap();
    let goc = t.path();
    tao_goc(goc);
    mo(goc, "wikipedia");
    let cfg = CauHinh::nap(goc).unwrap();
    let may = MayGia::default();
    let xau = json!({"id": "commons:1", "nguon": "commons", "tieu_de": "x",
        "anh_lon": "https://attacker.example/a.jpg", "giay_phep": "Public domain"});
    assert!(tu_lieu::luu(&cfg, &xau, None, None, &may).is_err());
    let xau2 = json!({"id": "met:1", "nguon": "commons", "tieu_de": "x",
        "anh_lon": "https://upload.wikimedia.org/a.jpg"});
    assert!(tu_lieu::luu(&cfg, &xau2, None, None, &may).is_err());
    // Mức dùng tính lại, không tin trình duyệt.
    let lua = json!({"id": "commons:2", "nguon": "commons", "tieu_de": "y",
        "anh_lon": "https://upload.wikimedia.org/b.jpg", "giay_phep": "Fair use", "muc_dung": "dung_duoc"});
    let r = tu_lieu::luu(&cfg, &lua, None, None, &may).unwrap();
    assert_eq!(r["muc"]["muc_dung"], "chi_tham_khao");
    // Cổng thư viện đóng: không lưu được ảnh Met.
    let met = json!({"id": "met:3", "nguon": "met", "tieu_de": "z",
        "anh_lon": "https://images.metmuseum.org/z.jpg", "giay_phep": "CC0 (Met Open Access)"});
    assert!(tu_lieu::luu(&cfg, &met, None, None, &may).is_err());
    assert!(
        may.da_goi
            .lock()
            .unwrap()
            .iter()
            .all(|u| !u.contains("metmuseum"))
    );
}
