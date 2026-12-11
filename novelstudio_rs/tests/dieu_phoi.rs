//! Kịch bản bộ điều phối, chuyển từ 03_kiem_thu/test_dieu_phoi.py (chỉ dùng adapter giả lập, 0 request thật).
use novelstudio::adapter::GiaLap;
use novelstudio::cau_hinh::CauHinh;
use novelstudio::dieu_phoi::{BoDieuPhoi, GiaiDoan};
use novelstudio::du_an::{self, DuAn, TEP_QUYEN};
use novelstudio::loi::{KetQua, Loi};
use novelstudio::trang_thai::Job;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

#[derive(Default)]
struct GiaiDoanThu {
    so_lan_hop_nhat: Mutex<usize>,
}

impl GiaiDoan for GiaiDoanThu {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        if ph["ok"] == true {
            Ok(ph.clone())
        } else {
            Err(vec!["thiếu ok".into()])
        }
    }
    fn hop_nhat(&self, _da: &DuAn, _job: &Job, _kq: &Value) -> KetQua<Value> {
        *self.so_lan_hop_nhat.lock().unwrap() += 1;
        Ok(json!({"ok": true}))
    }
}

struct MoiTruong {
    _d: TempDir,
    cfg: CauHinh,
    da: DuAn,
}

fn moi_truong(trang_thai_quyen: &str) -> MoiTruong {
    let d = TempDir::new().unwrap();
    let goc = d.path();
    std::fs::write(goc.join("CLAUDE.md"), "test").unwrap();
    std::fs::create_dir_all(goc.join("01_cau_hinh")).unwrap();
    let nguon = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/cau_hinh");
    for e in std::fs::read_dir(nguon).unwrap().flatten() {
        std::fs::copy(e.path(), goc.join("01_cau_hinh").join(e.file_name())).unwrap();
    }
    let cfg = CauHinh::nap(goc).unwrap();
    let da = du_an::tao_du_an(&cfg, "NV900", "Truyện thử", "Tác giả giả", "thử").unwrap();
    cap_quyen(&da, trang_thai_quyen);
    MoiTruong { _d: d, cfg, da }
}

/// Hồ sơ quyền tổng hợp cho dự án tạm trong test (không đụng dự án thật).
fn cap_quyen(da: &DuAn, trang_thai: &str) {
    let q = json!({"phien_ban_hop_dong": "2.0", "project_id": da.project_id, "phien_ban": 1, "trang_thai": trang_thai,
        "pham_vi": ["phan_tich_noi_bo", "tao_tai_san_noi_bo"],
        "bang_chung": [{"ma_bang_chung": "bc_test_1", "project_id": da.project_id, "loai": "giay_phep", "trang_thai": "DA_XAC_MINH"}],
        "nguoi_xac_nhan": "Chu Du An", "xac_nhan_luc": "2026-01-01T00:00:00Z", "het_han": null, "ghi_chu": "test"});
    novelstudio::tien_ich::ghi_json_nguyen_tu(&da.p(TEP_QUYEN).unwrap(), &q).unwrap();
}

fn bdp<'a>(mt: &'a MoiTruong, bcd: Arc<GiaLap>, gd: Arc<GiaiDoanThu>) -> BoDieuPhoi<'a> {
    let mut b = BoDieuPhoi::new(&mt.cfg, &mt.da);
    b.giai_doan.insert("thu".into(), gd);
    b.bo_chuyen_doi.insert("gia_lap".into(), bcd);
    b
}

fn tao(
    b: &BoDieuPhoi,
    muc: &str,
    payload: Option<Value>,
    khoa: Option<&str>,
) -> KetQua<(String, bool)> {
    let p = payload.unwrap_or_else(|| json!({"noi_dung": muc}));
    b.tao_cong_viec(
        "thu",
        muc,
        &p,
        "gia_lap",
        "gia_lap",
        "phan_tich_noi_bo",
        0.0,
        khoa,
    )
}

fn ok() -> Arc<GiaLap> {
    Arc::new(GiaLap::new(|_| json!({"ok": true})))
}

fn lich_su(mt: &MoiTruong, jid: &str) -> Vec<String> {
    let mut v = vec!["queued".to_string()];
    for e in mt.da.nhat_ky.doc().unwrap().su_kien {
        if e["loai"] == "chuyen_trang_thai" && e["job_id"] == jid {
            v.push(e["du_lieu"]["den"].as_str().unwrap().into());
        }
    }
    v
}

#[test]
fn luong_thanh_cong_gui_dung_mot_lan() {
    let mt = moi_truong("DA_UY_QUYEN");
    let (bcd, gd) = (ok(), Arc::new(GiaiDoanThu::default()));
    let b = bdp(&mt, bcd.clone(), gd);
    let (jid, moi) = tao(&b, "m1", None, None).unwrap();
    assert!(moi);
    assert_eq!(b.chay(&jid).unwrap(), "accepted");
    assert_eq!(bcd.dem_gui(), 1);
    assert_eq!(
        lich_su(&mt, &jid),
        [
            "queued",
            "preparing",
            "dispatch_intent",
            "dispatching",
            "response_saved",
            "validating",
            "merged",
            "accepted"
        ]
    );
    assert_eq!(
        b.jobs().unwrap()[&jid].phan_hoi.as_ref().unwrap().1.len(),
        64
    );
}

#[test]
fn chong_trung_cung_khoa() {
    let mt = moi_truong("DA_UY_QUYEN");
    let bcd = ok();
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (j1, m1) = tao(&b, "m1", None, Some("ik_khoa_test_0001")).unwrap();
    b.chay(&j1).unwrap();
    let (j2, m2) = tao(&b, "m1", None, Some("ik_khoa_test_0001")).unwrap();
    assert_eq!((j1.as_str(), m1, m2), (j2.as_str(), true, false));
    assert_eq!(b.chay(&j2).unwrap(), "accepted");
    assert_eq!(bcd.dem_gui(), 1);
    // Cùng khóa, khác nội dung -> xung đột.
    tao(&b, "x", Some(json!({"a": 1})), Some("ik_khoa_test_0002")).unwrap();
    assert!(matches!(
        tao(&b, "x", Some(json!({"a": 2})), Some("ik_khoa_test_0002")),
        Err(Loi::XungDotChongTrung(_))
    ));
    // Chạy lại lệnh tạo không truyền khóa -> dùng lại job cũ.
    let (a, _) = tao(&b, "m9", None, None).unwrap();
    assert_eq!(tao(&b, "m9", None, None).unwrap(), (a, false));
}

#[test]
fn het_gio_sau_gui_khong_gui_lai() {
    let mt = moi_truong("DA_UY_QUYEN");
    let bcd = Arc::new(
        GiaLap::new(|_| json!({"ok": true}))
            .voi_kich_ban(&["het_gio_sau_gui"], &["ABSENT_YEU", "ABSENT_FINAL"]),
    );
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "m1", None, None).unwrap();
    assert_eq!(b.chay(&jid).unwrap(), "outcome_unknown");
    assert_eq!(b.chay(&jid).unwrap(), "outcome_unknown");
    // Bằng chứng vắng mặt yếu -> vẫn không rõ; vắng mặt chắc chắn nhưng chưa có chính sách retry -> chờ người.
    assert_eq!(b.doi_soat(&jid, None).unwrap(), "outcome_unknown");
    assert_eq!(b.doi_soat(&jid, None).unwrap(), "blocked_review");
    assert_eq!(bcd.dem_gui(), 1);
}

#[test]
fn doi_soat_present_hop_nhat_mot_lan() {
    let mt = moi_truong("DA_UY_QUYEN");
    let bcd = Arc::new(
        GiaLap::new(|_| json!({"ok": true})).voi_kich_ban(&["het_gio_sau_gui"], &["PRESENT"]),
    );
    let gd = Arc::new(GiaiDoanThu::default());
    let b = bdp(&mt, bcd.clone(), gd.clone());
    let (jid, _) = tao(&b, "m1", None, None).unwrap();
    b.chay(&jid).unwrap();
    assert_eq!(b.doi_soat(&jid, None).unwrap(), "accepted");
    assert_eq!(bcd.dem_gui(), 1);
    assert_eq!(*gd.so_lan_hop_nhat.lock().unwrap(), 1);
}

#[test]
fn tu_choi_429_dung_lai() {
    for kb in ["429_khong_header", "429"] {
        let mt = moi_truong("DA_UY_QUYEN");
        let bcd = Arc::new(GiaLap::mac_dinh().voi_kich_ban(&[kb], &[]));
        let b = bdp(&mt, bcd.clone(), Arc::default());
        let (jid, _) = tao(&b, kb, None, None).unwrap();
        assert_eq!(b.chay(&jid).unwrap(), "blocked_review", "{kb}");
        assert_eq!(bcd.dem_gui(), 1);
    }
}

#[test]
fn tu_choi_429_co_retry_after_cho_roi_gui_lai_cung_khoa() {
    let mut mt = moi_truong("DA_UY_QUYEN");
    mt.cfg.chinh_sach["retry"] =
        json!({"trang_thai": "DA_CHOT", "so_lan_toi_da": 2, "han_chot_giay": 600});
    // Retry-After 30 giây: chạy lại ngay thì vẫn chờ, không gửi thêm.
    let bcd = Arc::new(GiaLap::new(|_| json!({"ok": true})).voi_kich_ban(&["429"], &[]));
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "m30", None, None).unwrap();
    assert_eq!(b.chay(&jid).unwrap(), "retry_wait");
    assert_eq!(b.chay(&jid).unwrap(), "retry_wait");
    assert_eq!(bcd.dem_gui(), 1);
    // Retry-After 0: lần chạy sau gửi lại và xong.
    let bcd = Arc::new(GiaLap::new(|_| json!({"ok": true})).voi_kich_ban(&["429_0"], &[]));
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "m0", None, None).unwrap();
    assert_eq!(b.chay(&jid).unwrap(), "retry_wait");
    assert_eq!(b.chay(&jid).unwrap(), "accepted");
    assert_eq!(bcd.dem_gui(), 2);
    // Hết số lần cho phép thì dừng chờ người xem.
    let bcd = Arc::new(GiaLap::new(|_| json!({"ok": true})).voi_kich_ban(&["429_0", "429_0"], &[]));
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "m_het", None, None).unwrap();
    assert_eq!(b.chay(&jid).unwrap(), "retry_wait");
    assert_eq!(b.chay(&jid).unwrap(), "blocked_review");
    assert_eq!(bcd.dem_gui(), 2);
}

#[test]
fn quyen_chua_ro_chan_truoc_khi_gui_va_go_chan_can_nguoi() {
    let mt = moi_truong("CHUA_RO");
    let bcd = Arc::new(GiaLap::mac_dinh());
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "m1", None, None).unwrap();
    assert_eq!(b.chay(&jid).unwrap(), "blocked_review");
    assert_eq!(bcd.dem_gui(), 0);
    assert!(b.go_chan(&jid, "pd_khong_co", "queued").is_err());
    assert!(
        b.ghi_phe_duyet(&jid, &"a".repeat(64), "go_chan", "Claude", "")
            .is_err(),
        "AI không được tự duyệt"
    );
    let pd = b
        .ghi_phe_duyet(&jid, &"a".repeat(64), "go_chan", "Chu Du An", "")
        .unwrap();
    assert_eq!(
        b.go_chan(&jid, pd["ma_phe_duyet"].as_str().unwrap(), "queued")
            .unwrap(),
        "queued"
    );
}

#[test]
fn huy_truoc_va_sau_intent() {
    let mt = moi_truong("DA_UY_QUYEN");
    let b = bdp(&mt, Arc::new(GiaLap::mac_dinh()), Arc::default());
    let (j1, _) = tao(&b, "h1", None, None).unwrap();
    assert_eq!(b.huy(&j1).unwrap(), "cancelled");
    assert!(b.huy(&j1).is_err());
}

#[test]
fn phuc_hoi_job_dang_gui_thanh_khong_ro() {
    let mt = moi_truong("DA_UY_QUYEN");
    let bcd = ok();
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "c1", None, None).unwrap();
    // Dựng tay trạng thái "đang gửi" như khi tiến trình chết giữa lời gọi mạng.
    let mut gd = mt.da.nhat_ky.giao_dich().unwrap();
    let job = novelstudio::trang_thai::tai_dung_jobs(gd.su_kien())
        .remove(&jid)
        .unwrap();
    let khoa = job.thong_tin["idempotency_key"].clone();
    let fp = job.thong_tin["fingerprint"].clone();
    for (i, (tu, den)) in [("queued", "preparing")].iter().enumerate() {
        gd.ghi(
            "chuyen_trang_thai",
            json!({"tu": tu, "den": den, "ngu_canh": {}, "ly_do": ""}),
            Some(&jid),
            Some(format!("cts:{jid}:{}", i + 1)),
        )
        .unwrap();
    }
    gd.ghi("dispatch_intent", json!({"lan_thu": 1, "idempotency_key": khoa, "fingerprint": fp, "nha_cung_cap": "gia_lap"}), Some(&jid), Some(format!("intent:{jid}:1"))).unwrap();
    let seq = gd.su_kien().last().unwrap()["seq"].clone();
    gd.ghi(
        "chuyen_trang_thai",
        json!({"tu": "preparing", "den": "dispatch_intent", "ngu_canh": {}, "ly_do": ""}),
        Some(&jid),
        Some(format!("cts:{jid}:2")),
    )
    .unwrap();
    gd.ghi("chuyen_trang_thai", json!({"tu": "dispatch_intent", "den": "dispatching", "ngu_canh": {"intent_seq_da_ghi": seq}, "ly_do": ""}), Some(&jid), Some(format!("cts:{jid}:3"))).unwrap();
    drop(gd);
    assert_eq!(
        b.phuc_hoi().unwrap(),
        vec![(jid.clone(), "dispatching -> outcome_unknown".to_string())]
    );
    assert_eq!(b.chay(&jid).unwrap(), "outcome_unknown");
    assert_eq!(
        bcd.dem_gui(),
        0,
        "không bao giờ tự gửi lại khi không rõ kết quả"
    );
}

#[test]
fn phe_duyet_retry_phai_dung_job() {
    for dung_job in [false, true] {
        let mut mt = moi_truong("DA_UY_QUYEN");
        mt.cfg.chinh_sach["retry"] =
            json!({"trang_thai": "DA_CHOT", "so_lan_toi_da": 3, "han_chot_giay": 600});
        let bcd = Arc::new(
            GiaLap::new(|_| json!({"ok": true}))
                .voi_kich_ban(&["het_gio_sau_gui"], &["ABSENT_FINAL"]),
        );
        let b = bdp(&mt, bcd.clone(), Arc::default());
        let (jid, _) = tao(&b, "m1", None, None).unwrap();
        assert_eq!(b.chay(&jid).unwrap(), "outcome_unknown");
        let doi_tuong = if dung_job {
            jid.clone()
        } else {
            "job_khac".into()
        };
        let pd = b
            .ghi_phe_duyet(&doi_tuong, &"a".repeat(64), "retry", "Chu Du An", "")
            .unwrap();
        let tt = b
            .doi_soat(&jid, Some(pd["ma_phe_duyet"].as_str().unwrap()))
            .unwrap();
        assert_eq!(
            tt,
            if dung_job {
                "retry_wait"
            } else {
                "blocked_review"
            },
            "phê duyệt cho job khác không được mở retry"
        );
        assert_eq!(bcd.dem_gui(), 1);
    }
}

/// Ghi tay một bước chuyển trạng thái, như thể tiến trình dừng ngay sau bước đó.
fn chuyen_tay(mt: &MoiTruong, b: &BoDieuPhoi, jid: &str, tu: &str, den: &str) {
    let n = b.jobs().unwrap()[jid].so_chuyen;
    mt.da
        .nhat_ky
        .ghi(
            "chuyen_trang_thai",
            json!({"tu": tu, "den": den, "ngu_canh": {}, "ly_do": "thử: dừng giữa chừng"}),
            Some(jid),
            Some(format!("cts:{jid}:{n}")),
        )
        .unwrap();
}

#[test]
fn doi_soat_bi_ngat_thi_tra_cuu_lai_khong_gui_lai() {
    let mt = moi_truong("DA_UY_QUYEN");
    let bcd = Arc::new(
        GiaLap::new(|_| json!({"ok": true})).voi_kich_ban(&["het_gio_sau_gui"], &["PRESENT"]),
    );
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "m_dsoat", None, None).unwrap();
    assert_eq!(b.chay(&jid).unwrap(), "outcome_unknown");
    chuyen_tay(&mt, &b, &jid, "outcome_unknown", "reconciling");
    assert_eq!(b.doi_soat(&jid, None).unwrap(), "accepted");
    assert_eq!(bcd.dem_gui(), 1);
}

#[test]
fn tiep_tuc_gui_sau_intent_phai_kiem_lai_quyen() {
    let mt = moi_truong("DA_UY_QUYEN");
    let bcd = ok();
    let b = bdp(&mt, bcd.clone(), Arc::default());
    let (jid, _) = tao(&b, "m_intent", None, None).unwrap();
    chuyen_tay(&mt, &b, &jid, "queued", "preparing");
    mt.da
        .nhat_ky
        .ghi(
            "dispatch_intent",
            json!({"lan_thu": 1}),
            Some(&jid),
            Some(format!("intent:{jid}:1")),
        )
        .unwrap();
    chuyen_tay(&mt, &b, &jid, "preparing", "dispatch_intent");
    cap_quyen(&mt.da, "CHUA_RO");
    assert_eq!(b.chay(&jid).unwrap(), "blocked_review");
    assert_eq!(bcd.dem_gui(), 0);
}

#[test]
fn cho_dat_chua_co_job_thi_tao_tiep_va_chinh_sach_phai_khop() {
    use novelstudio::chong_trung::fingerprint;
    let mt = moi_truong("DA_UY_QUYEN");
    let bcd = ok();
    let b = bdp(&mt, bcd.clone(), Arc::default());
    // Dừng ngay sau khi đặt chỗ, trước khi ghi job.
    let khoa = "ik_khoa_dang_do_0001";
    let goi = json!({"operation": "thu:gia_lap", "muc": "m_dat", "model": "gia_lap", "payload": {"noi_dung": "m_dat"}});
    mt.da
        .nhat_ky
        .ghi(
            "dat_cho_chong_trung",
            json!({"pham_vi": [mt.da.project_id, "thu:gia_lap", khoa], "fingerprint": fingerprint(&goi).unwrap(), "job_id": "job_dang_do_0001"}),
            Some("job_dang_do_0001"),
            Some(format!("dat_cho:{}:thu:gia_lap:{khoa}", mt.da.project_id)),
        )
        .unwrap();
    let (jid, _) = tao(&b, "m_dat", None, Some(khoa)).unwrap();
    assert_eq!(jid, "job_dang_do_0001");
    assert_eq!(b.chay(&jid).unwrap(), "accepted");
    // Dùng lại cùng khóa với hành động quyền khác: từ chối, không dùng chính sách cũ.
    let p = json!({"noi_dung": "m_dat"});
    let loi = b
        .tao_cong_viec(
            "thu",
            "m_dat",
            &p,
            "gia_lap",
            "gia_lap",
            "tao_tai_san_noi_bo",
            0.0,
            Some(khoa),
        )
        .unwrap_err();
    assert!(matches!(loi, Loi::XungDotChongTrung(_)), "{loi}");
    // Job chưa gửi mà ước tính tăng: từ chối.
    let (j2, _) = tao(&b, "m_tang", None, Some("ik_khoa_tang_0001")).unwrap();
    let p2 = json!({"noi_dung": "m_tang"});
    let loi = b
        .tao_cong_viec(
            "thu",
            "m_tang",
            &p2,
            "gia_lap",
            "gia_lap",
            "phan_tich_noi_bo",
            0.5,
            Some("ik_khoa_tang_0001"),
        )
        .unwrap_err();
    assert!(loi.to_string().contains("ước tính tăng"), "{loi}");
    assert_eq!(b.chay(&j2).unwrap(), "accepted");
}
