//! Bộ điều phối: tạo job, giao thức gửi an toàn, khôi phục sau crash, đối soát, hủy, gỡ chặn.
//!
//! GD1: queued -> preparing -> [cổng quyền, chi phí, kết nối] -> ghi dispatch_intent -> dispatching
//! (gọi nhà cung cấp, NGOÀI khóa)
//! GD2: lưu phản hồi -> response_saved | outcome_unknown | failed_* | blocked_review
//! GD3: validating -> merged (idempotent theo job_id) -> qa_pending | accepted

use crate::adapter::{BoChuyenDoi, LoaiPhanHoi, LoiGui};
use crate::cau_hinh::CauHinh;
use crate::chi_phi;
use crate::chong_trung::{dat_cho, fingerprint, kiem_khoa, tao_khoa};
use crate::cong::{cong_chi_phi, cong_ket_noi_ngoai, cong_quyen, loi_phe_duyet};
use crate::doi_soat::{
    ABSENT_FINAL, KetQuaDoiSoat, PRESENT, chinh_sach_retry_hop_le, quyet_dinh_429, quyet_dinh_retry,
};
use crate::du_an::DuAn;
use crate::loi::{KetQua, Loi};
use crate::nhat_ky::GiaoDich;
use crate::tien_ich::{bay_gio_utc, ghi_json_nguyen_tu, sha256_bytes};
use crate::trang_thai::{Job, KET_THUC, kiem_chuyen, tai_dung_jobs};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

/// Bộ xử lý một giai đoạn: kiểm phản hồi và hợp nhất kết quả vào dữ liệu dự án.
pub trait GiaiDoan: Send + Sync {
    fn kiem_tra(&self, da: &DuAn, job: &Job, phan_hoi: &Value) -> Result<Value, Vec<String>>;
    fn hop_nhat(&self, da: &DuAn, job: &Job, ket_qua: &Value) -> KetQua<Value>;
    fn can_qc(&self) -> bool {
        false
    }
}

pub struct BoDieuPhoi<'a> {
    pub cfg: &'a CauHinh,
    pub da: &'a DuAn,
    pub giai_doan: HashMap<String, Arc<dyn GiaiDoan>>,
    pub bo_chuyen_doi: HashMap<String, Arc<dyn BoChuyenDoi>>,
}

fn job_trong(gd: &GiaoDich, job_id: &str) -> KetQua<Job> {
    tai_dung_jobs(gd.su_kien())
        .remove(job_id)
        .ok_or_else(|| Loi::DieuPhoi(format!("không có job {job_id}")))
}

fn chuyen(gd: &mut GiaoDich, job: &mut Job, den: &str, nc: Value, ly_do: &str) -> KetQua<()> {
    kiem_chuyen(&job.trang_thai, den, &nc)?;
    let eid = format!("cts:{}:{}", job.job_id, job.so_chuyen);
    let ld: String = ly_do.chars().take(500).collect();
    match gd.ghi(
        "chuyen_trang_thai",
        json!({"tu": job.trang_thai, "den": den, "ngu_canh": nc, "ly_do": ld}),
        Some(&job.job_id),
        Some(eid),
    ) {
        Err(Loi::XungDotSuKien(_)) => {
            return Err(Loi::DieuPhoi(format!(
                "xung đột nhật ký khi chuyển {} -> {den}, cần recovery_review",
                job.trang_thai
            )));
        }
        r => {
            r?;
        }
    }
    job.trang_thai = den.into();
    job.so_chuyen += 1;
    Ok(())
}

impl<'a> BoDieuPhoi<'a> {
    pub fn new(cfg: &'a CauHinh, da: &'a DuAn) -> Self {
        Self {
            cfg,
            da,
            giai_doan: HashMap::new(),
            bo_chuyen_doi: HashMap::new(),
        }
    }

    /// Bộ chuyển đổi theo tên. Nhà cung cấp thật phải qua cổng kết nối; giai đoạn 1 chưa có adapter thật.
    fn adapter(&self, ten: &str) -> Result<Arc<dyn BoChuyenDoi>, String> {
        if let Some(a) = self.bo_chuyen_doi.get(ten) {
            if !a.la_gia_lap() {
                let kq = cong_ket_noi_ngoai(&self.cfg.cong, ten, a.co_phi());
                if !kq.dat {
                    return Err(kq.ly_do.join("; "));
                }
            }
            return Ok(a.clone());
        }
        let kq = cong_ket_noi_ngoai(&self.cfg.cong, ten, true);
        if !kq.dat {
            return Err(kq.ly_do.join("; "));
        }
        Err(format!("chưa có adapter cho '{ten}'"))
    }

    pub fn jobs(&self) -> KetQua<std::collections::BTreeMap<String, Job>> {
        Ok(tai_dung_jobs(&self.da.nhat_ky.doc()?.su_kien))
    }

    // Giữ đúng bộ tham số của bản Python để dễ đối chiếu.
    #[allow(clippy::too_many_arguments)]
    pub fn tao_cong_viec(
        &self,
        giai_doan: &str,
        muc: &str,
        payload: &Value,
        ncc: &str,
        model: &str,
        hanh_dong_quyen: &str,
        uoc_tinh_usd: f64,
        khoa: Option<&str>,
    ) -> KetQua<(String, bool)> {
        let op = format!("{giai_doan}:{ncc}");
        let goi = json!({"operation": op, "muc": muc, "model": model, "payload": payload});
        let fp = fingerprint(&goi)?;
        let mut gd = self.da.nhat_ky.giao_dich()?;
        let khoa = match khoa {
            Some(k) => k.to_string(),
            None => gd
                .su_kien()
                .iter()
                .find(|e| {
                    e["loai"] == "dat_cho_chong_trung"
                        && e["du_lieu"]["pham_vi"][1] == op.as_str()
                        && e["du_lieu"]["fingerprint"] == fp.as_str()
                })
                .and_then(|e| e["du_lieu"]["pham_vi"][2].as_str().map(String::from))
                .unwrap_or_else(tao_khoa),
        };
        kiem_khoa(&khoa)?;
        let job_moi = format!("job_{}", &uuid::Uuid::new_v4().simple().to_string()[..16]);
        let (job_id, la_moi) = dat_cho(&mut gd, &self.da.project_id, &op, &khoa, &goi, &job_moi)?;
        let co_job = gd
            .su_kien()
            .iter()
            .any(|e| e["loai"] == "tao_cong_viec" && e["job_id"] == job_id.as_str());
        if !la_moi && co_job {
            // Dùng lại chỗ đặt: chính sách (quyền, ước tính) phải khớp lần đầu, không âm thầm dùng giá trị cũ.
            let jobs = tai_dung_jobs(gd.su_kien());
            if let Some(j) = jobs.get(&job_id) {
                if j.thong_tin["hanh_dong_quyen"] != hanh_dong_quyen {
                    return Err(Loi::XungDotChongTrung(format!(
                        "job {job_id} đã tạo với hành động quyền {} khác {hanh_dong_quyen}",
                        j.thong_tin["hanh_dong_quyen"]
                    )));
                }
                let cu = j.thong_tin["uoc_tinh_usd"].as_f64().unwrap_or(0.0);
                let con_gui =
                    ["queued", "preparing", "retry_wait"].contains(&j.trang_thai.as_str());
                if con_gui && uoc_tinh_usd > cu {
                    return Err(Loi::XungDotChongTrung(format!(
                        "job {job_id} chưa gửi mà ước tính tăng ({cu} -> {uoc_tinh_usd}): hủy job cũ rồi tạo lại"
                    )));
                }
            }
        }
        // Chỗ đặt mới, hoặc chỗ đặt cũ chưa kịp ghi job (crash giữa hai bước): ghi đủ yêu cầu + job.
        if la_moi || !co_job {
            let rel = format!("15_nhat_ky_phien_ban/yeu_cau/{job_id}.json");
            let p = self.da.p(&rel)?;
            ghi_json_nguyen_tu(&p, payload)?;
            let sha = sha256_bytes(&fs::read(&p)?);
            gd.ghi("tao_cong_viec", json!({"giai_doan": giai_doan, "muc": muc, "nha_cung_cap": ncc, "model": model,
                "operation": op, "hanh_dong_quyen": hanh_dong_quyen, "uoc_tinh_usd": uoc_tinh_usd,
                "idempotency_key": khoa, "fingerprint": fp, "yeu_cau_rel": rel, "yeu_cau_sha256": sha}),
                Some(&job_id), Some(format!("tao:{job_id}")))?;
        }
        Ok((job_id, la_moi))
    }

    /// Chạy một job tới khi dừng ở trạng thái cần chờ. Trả trạng thái cuối.
    pub fn chay(&self, job_id: &str) -> KetQua<String> {
        let khac = self.chi_du_an_khac();
        let (can_gui, ti, lan) = {
            let mut gd = self.da.nhat_ky.giao_dich()?;
            let mut job = job_trong(&gd, job_id)?;
            match job.trang_thai.as_str() {
                "response_saved" | "validating" | "merged" => {}
                "queued" | "preparing" => {
                    if job.trang_thai == "queued" {
                        chuyen(&mut gd, &mut job, "preparing", json!({}), "")?;
                    }
                    let chan = self.danh_gia_cong(&gd, &job, &khac);
                    if !chan.is_empty() {
                        gd.ghi("cong_chan", json!({"ly_do": chan}), Some(job_id), None)?;
                        chuyen(
                            &mut gd,
                            &mut job,
                            "blocked_review",
                            json!({}),
                            &chan.join("; "),
                        )?;
                        return Ok(job.trang_thai);
                    }
                    self.ghi_intent(&mut gd, &mut job)?;
                    chuyen(&mut gd, &mut job, "dispatch_intent", json!({}), "")?;
                    let nc = json!({"intent_seq_da_ghi": job.intent_seq});
                    chuyen(&mut gd, &mut job, "dispatching", nc, "")?;
                }
                "retry_wait" => {
                    // Chỉ gửi lại khi đã qua mốc Retry-After; chưa tới thì giữ nguyên để lần chạy sau.
                    let moc = gd
                        .su_kien()
                        .iter()
                        .rev()
                        .find(|e| {
                            e["loai"] == "chuyen_trang_thai"
                                && e["job_id"] == job_id
                                && e["du_lieu"]["den"] == "retry_wait"
                        })
                        .and_then(|e| e["du_lieu"]["ngu_canh"]["gui_lai_sau"].as_str())
                        .and_then(crate::tien_ich::doc_thoi_gian);
                    if moc.is_some_and(|m| m <= chrono::Utc::now()) {
                        drop(gd);
                        return self.gui_lai_sau_retry_wait(job_id);
                    }
                    return Ok(job.trang_thai);
                }
                "dispatch_intent" => {
                    // Crash sau khi ghi intent nhưng trước dispatching: chắc chắn chưa gửi -> tiếp tục,
                    // nhưng kiểm lại quyền (có thể đã bị thu hồi trong lúc dừng). Chi phí đã tạm giữ từ intent.
                    let q = self.da.ho_so_quyen();
                    let kq = cong_quyen(
                        q.as_ref(),
                        &self.da.project_id,
                        job.thong_tin["hanh_dong_quyen"].as_str().unwrap_or(""),
                        None,
                    );
                    if !kq.dat {
                        let chan: Vec<String> = kq
                            .ly_do
                            .into_iter()
                            .map(|x| format!("quyền: {x}"))
                            .collect();
                        gd.ghi("cong_chan", json!({"ly_do": chan}), Some(job_id), None)?;
                        chuyen(
                            &mut gd,
                            &mut job,
                            "blocked_review",
                            json!({}),
                            &format!("tiếp tục gửi bị chặn: {}", chan.join("; ")),
                        )?;
                        return Ok(job.trang_thai);
                    }
                    let nc = json!({"intent_seq_da_ghi": job.intent_seq});
                    chuyen(&mut gd, &mut job, "dispatching", nc, "")?;
                }
                _ => return Ok(job.trang_thai),
            }
            (
                job.trang_thai == "dispatching",
                job.thong_tin.clone(),
                job.lan_thu,
            )
        };
        if can_gui {
            self.gui(job_id, &ti, lan)?;
        }
        self.xu_ly_phan_hoi(job_id)
    }

    /// `khac`: chi tiêu của các dự án khác, đọc TRƯỚC khi mở giao dịch của dự án này
    /// (không giữ khóa nhật ký hai dự án cùng lúc -> không khóa chéo).
    fn danh_gia_cong(
        &self,
        gd: &GiaoDich,
        job: &Job,
        khac: &Result<(f64, f64), String>,
    ) -> Vec<String> {
        let ti = &job.thong_tin;
        let bcd = match self.adapter(ti["nha_cung_cap"].as_str().unwrap_or("")) {
            Ok(b) => b,
            Err(e) => return vec![format!("kết nối ngoài: {e}")],
        };
        let mut chan: Vec<String> = vec![];
        let q = self.da.ho_so_quyen();
        let kq = cong_quyen(
            q.as_ref(),
            &self.da.project_id,
            ti["hanh_dong_quyen"].as_str().unwrap_or(""),
            None,
        );
        chan.extend(kq.ly_do.into_iter().map(|x| format!("quyền: {x}")));
        if !bcd.la_gia_lap() && bcd.co_phi() {
            let (da_chi, giu) = chi_phi::tong_chi_tu_nhat_ky(gd.su_kien());
            match khac {
                Ok((c, g)) => {
                    let kc = cong_chi_phi(
                        &ti["uoc_tinh_usd"],
                        &self.cfg.cong,
                        self.da.ngan_sach_usd(),
                        da_chi + giu,
                        da_chi + giu + c + g,
                    );
                    chan.extend(kc.ly_do.into_iter().map(|x| format!("chi phí: {x}")));
                }
                Err(e) => chan.push(format!(
                    "chi phí: không đọc được chi tiêu các dự án khác: {e}"
                )),
            }
        }
        chan
    }

    fn chi_du_an_khac(&self) -> Result<(f64, f64), String> {
        chi_phi::tong_chi_du_an_khac(self.cfg, &self.da.project_id).map_err(|e| e.to_string())
    }

    fn ghi_intent(&self, gd: &mut GiaoDich, job: &mut Job) -> KetQua<()> {
        let ti = &job.thong_tin;
        let lan = job.lan_thu + 1;
        let rec = gd.ghi(
            "dispatch_intent",
            json!({"lan_thu": lan, "idempotency_key": ti["idempotency_key"],
            "fingerprint": ti["fingerprint"], "nha_cung_cap": ti["nha_cung_cap"]}),
            Some(&job.job_id),
            Some(format!("intent:{}:{lan}", job.job_id)),
        )?;
        job.lan_thu = lan;
        job.intent_seq = rec["seq"].as_u64();
        let gia_lap = self
            .adapter(ti["nha_cung_cap"].as_str().unwrap_or(""))
            .map(|a| a.la_gia_lap())
            .unwrap_or(false);
        if !gia_lap {
            gd.ghi(
                "chi_phi_du_kien",
                json!({"lan_thu": lan, "usd": ti["uoc_tinh_usd"]}),
                Some(&job.job_id),
                Some(format!("cpdk:{}:{lan}", job.job_id)),
            )?;
        }
        Ok(())
    }

    fn doc_yeu_cau(&self, ti: &Value) -> KetQua<Value> {
        let raw = fs::read(self.da.p(ti["yeu_cau_rel"].as_str().unwrap_or(""))?)?;
        if sha256_bytes(&raw) != ti["yeu_cau_sha256"].as_str().unwrap_or("") {
            return Err(Loi::DieuPhoi(
                "file yêu cầu bị thay đổi sau khi tạo job".into(),
            ));
        }
        Ok(serde_json::from_slice(&raw)?)
    }

    fn gui(&self, job_id: &str, ti: &Value, lan: i64) -> KetQua<()> {
        let ncc = ti["nha_cung_cap"].as_str().unwrap_or("");
        let ket_qua = self
            .adapter(ncc)
            .map_err(|e| format!("adapter: {e}"))
            .and_then(|bcd| {
                let yc = json!({"job_id": job_id, "idempotency_key": ti["idempotency_key"], "lan_thu": lan,
                    "nha_cung_cap": ncc, "model": ti["model"], "payload": self.doc_yeu_cau(ti).map_err(|e| e.to_string())?});
                bcd.gui(&yc).map(|ph| (bcd, ph)).map_err(|LoiGui::KhongRo(e)| format!("không rõ kết quả: {e}"))
            });
        let (bcd, ph) = match ket_qua {
            Ok(x) => x,
            Err(ly_do) => {
                let mut gd = self.da.nhat_ky.giao_dich()?;
                let mut job = job_trong(&gd, job_id)?;
                if job.trang_thai == "dispatching" {
                    chuyen(&mut gd, &mut job, "outcome_unknown", json!({}), &ly_do)?;
                }
                return Ok(());
            }
        };
        let mut gd = self.da.nhat_ky.giao_dich()?;
        let mut job = job_trong(&gd, job_id)?;
        gd.ghi("phan_hoi_nha_cung_cap", json!({"lan_thu": lan, "loai": format!("{:?}", ph.loai), "ma_http": ph.ma_http,
            "ma_yeu_cau": ph.ma_yeu_cau, "retry_after": ph.retry_after, "ghi_chu": ph.ghi_chu.chars().take(500).collect::<String>()}),
            Some(job_id), Some(format!("ph:{job_id}:{lan}")))?;
        if !bcd.la_gia_lap() && ph.usage.as_object().is_some_and(|m| !m.is_empty()) {
            // Có thể khác model đã đặt khi Claude chuyển sang model dự phòng: tính theo model thật đã phục vụ.
            let model = ph.usage["model_phuc_vu"]
                .as_str()
                .unwrap_or(ti["model"].as_str().unwrap_or(""));
            let du_lieu = match chi_phi::usd_phan_hoi(&self.cfg.nha_cung_cap, ncc, model, &ph.usage)
            {
                Ok(usd) => {
                    let g = chi_phi::bang_gia(&self.cfg.nha_cung_cap, ncc, model).ok();
                    json!({"lan_thu": lan, "usd": usd, "usage": ph.usage,
                        "nguon_gia": g.map(|g| g["nguon"].clone()), "ngay_gia": g.map(|g| g["ngay_kiem_tra"].clone())})
                }
                Err(e) => {
                    json!({"lan_thu": lan, "usd": null, "usage": ph.usage, "loi": e.to_string()})
                }
            };
            gd.ghi(
                "chi_phi_thuc_te",
                du_lieu,
                Some(job_id),
                Some(format!("cptt:{job_id}:{lan}")),
            )?;
        }
        match ph.loai {
            LoaiPhanHoi::ThanhCong => {
                self.luu_phan_hoi(&mut gd, &mut job, lan, &ph.du_lieu.unwrap_or(Value::Null))?;
                chuyen(&mut gd, &mut job, "response_saved", json!({}), "")?;
            }
            LoaiPhanHoi::TuChoi429 => {
                let (hd, ma, giay) =
                    quyet_dinh_429(ph.retry_after.as_deref(), &self.cfg.chinh_sach);
                let toi_da = self.cfg.chinh_sach["retry"]["so_lan_toi_da"]
                    .as_i64()
                    .unwrap_or(0);
                let (hd, ma) = if hd == "retry_wait" && lan >= toi_da {
                    (
                        "blocked_review",
                        format!("HET_SO_LAN_RETRY ({lan}/{toi_da})"),
                    )
                } else {
                    (hd, ma)
                };
                match giay.filter(|_| hd == "retry_wait") {
                    Some(g) => {
                        let gui_lai_sau = (chrono::Utc::now() + chrono::Duration::seconds(g))
                            .format("%Y-%m-%dT%H:%M:%SZ")
                            .to_string();
                        chuyen(
                            &mut gd,
                            &mut job,
                            "retry_wait",
                            json!({"ma_429": ma, "chinh_sach_retry_hop_le": true, "retry_after_giay": g, "gui_lai_sau": gui_lai_sau}),
                            &format!("HTTP 429: chờ {g} giây rồi gửi lại cùng khóa"),
                        )?;
                    }
                    None => chuyen(
                        &mut gd,
                        &mut job,
                        "blocked_review",
                        json!({}),
                        &format!("HTTP 429: {ma} (retry_after={giay:?})"),
                    )?,
                }
            }
            LoaiPhanHoi::LoiNoiDung => chuyen(
                &mut gd,
                &mut job,
                "failed_content",
                json!({}),
                &format!("lỗi nội dung/request: {}", ph.ghi_chu),
            )?,
            LoaiPhanHoi::LoiCauHinh | LoaiPhanHoi::TuChoiAnToan => chuyen(
                &mut gd,
                &mut job,
                "blocked_review",
                json!({}),
                &format!("{:?} (HTTP {:?}): {}", ph.loai, ph.ma_http, ph.ghi_chu),
            )?,
            LoaiPhanHoi::LoiMayChu => chuyen(
                &mut gd,
                &mut job,
                "outcome_unknown",
                json!({}),
                &format!("lỗi máy chủ {:?} - có thể đã xử lý", ph.ma_http),
            )?,
        }
        Ok(())
    }

    fn luu_phan_hoi(
        &self,
        gd: &mut GiaoDich,
        job: &mut Job,
        lan: i64,
        du_lieu: &Value,
    ) -> KetQua<()> {
        let rel = format!("15_nhat_ky_phien_ban/phan_hoi/{}_lan{lan}.json", job.job_id);
        let p = self.da.p(&rel)?;
        ghi_json_nguyen_tu(&p, du_lieu)?;
        let sha = sha256_bytes(&fs::read(&p)?);
        gd.ghi(
            "phan_hoi_da_luu",
            json!({"lan_thu": lan, "duong_dan": rel, "sha256": sha}),
            Some(&job.job_id),
            Some(format!("phl:{}:{lan}", job.job_id)),
        )?;
        job.phan_hoi = Some((rel, sha));
        Ok(())
    }

    fn xu_ly_phan_hoi(&self, job_id: &str) -> KetQua<String> {
        let mut gd = self.da.nhat_ky.giao_dich()?;
        let mut job = job_trong(&gd, job_id)?;
        if !["response_saved", "validating", "merged"].contains(&job.trang_thai.as_str()) {
            return Ok(job.trang_thai);
        }
        let ten_gd = job.thong_tin["giai_doan"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let Some(gdoan) = self.giai_doan.get(&ten_gd).cloned() else {
            chuyen(
                &mut gd,
                &mut job,
                "blocked_review",
                json!({}),
                &format!("không có bộ xử lý cho giai đoạn {ten_gd}"),
            )?;
            return Ok(job.trang_thai);
        };
        if job.trang_thai == "response_saved" {
            chuyen(&mut gd, &mut job, "validating", json!({}), "")?;
        }
        if job.trang_thai == "validating" {
            let (rel, sha) = job.phan_hoi.clone().unwrap_or_default();
            let raw = fs::read(self.da.p(&rel)?)?;
            if sha256_bytes(&raw) != sha {
                chuyen(
                    &mut gd,
                    &mut job,
                    "blocked_review",
                    json!({}),
                    "file phản hồi bị thay đổi sau khi lưu",
                )?;
                return Ok(job.trang_thai);
            }
            let ph: Value = serde_json::from_slice(&raw)?;
            match gdoan.kiem_tra(self.da, &job, &ph) {
                Err(loi) => {
                    gd.ghi(
                        "kiem_tra_that_bai",
                        json!({"loi": loi.iter().take(20).collect::<Vec<_>>()}),
                        Some(job_id),
                        None,
                    )?;
                    chuyen(
                        &mut gd,
                        &mut job,
                        "failed_content",
                        json!({}),
                        &loi.join("; "),
                    )?;
                    return Ok(job.trang_thai);
                }
                Ok(kq) => {
                    let tt = gdoan.hop_nhat(self.da, &job, &kq)?;
                    gd.ghi(
                        "hop_nhat_xong",
                        tt,
                        Some(job_id),
                        Some(format!("merge:{job_id}")),
                    )?;
                    chuyen(&mut gd, &mut job, "merged", json!({}), "")?;
                }
            }
        }
        if job.trang_thai == "merged" {
            chuyen(
                &mut gd,
                &mut job,
                if gdoan.can_qc() {
                    "qa_pending"
                } else {
                    "accepted"
                },
                json!({}),
                "",
            )?;
        }
        Ok(job.trang_thai)
    }

    /// Sau crash: job đang gửi dở -> outcome_unknown (KHÔNG gửi lại). Trả báo cáo.
    pub fn phuc_hoi(&self) -> KetQua<Vec<(String, String)>> {
        let mut bc = vec![];
        let mut gd = self.da.nhat_ky.giao_dich()?;
        for mut job in tai_dung_jobs(gd.su_kien()).into_values() {
            if job.trang_thai == "dispatching" && job.phan_hoi.is_none() {
                chuyen(
                    &mut gd,
                    &mut job,
                    "outcome_unknown",
                    json!({}),
                    "khôi phục: đã bắt đầu gửi, chưa lưu phản hồi",
                )?;
                bc.push((job.job_id, "dispatching -> outcome_unknown".into()));
            } else if job.trang_thai == "dispatching" {
                chuyen(
                    &mut gd,
                    &mut job,
                    "response_saved",
                    json!({}),
                    "khôi phục: phản hồi đã lưu trước crash",
                )?;
                bc.push((job.job_id, "dispatching -> response_saved".into()));
            } else if !job.van_de.is_empty() {
                bc.push((
                    job.job_id.clone(),
                    format!("recovery_review: {}", job.van_de.join("; ")),
                ));
            }
        }
        Ok(bc)
    }

    pub fn doi_soat(&self, job_id: &str, ma_phe_duyet_retry: Option<&str>) -> KetQua<String> {
        let (truoc, ti, lan) = {
            let mut gd = self.da.nhat_ky.giao_dich()?;
            let mut job = job_trong(&gd, job_id)?;
            let truoc = if job.trang_thai == "reconciling" {
                // Lần đối soát trước bị ngắt giữa chừng: tra cứu lại (chỉ hỏi, không gửi lại),
                // giữ nguyên trạng thái gốc trước khi vào reconciling.
                gd.su_kien()
                    .iter()
                    .rev()
                    .find(|e| {
                        e["loai"] == "chuyen_trang_thai"
                            && e["job_id"] == job_id
                            && e["du_lieu"]["den"] == "reconciling"
                    })
                    .and_then(|e| e["du_lieu"]["tu"].as_str())
                    .unwrap_or("outcome_unknown")
                    .to_string()
            } else if ["outcome_unknown", "cancel_requested"].contains(&job.trang_thai.as_str()) {
                let t = job.trang_thai.clone();
                chuyen(&mut gd, &mut job, "reconciling", json!({}), "")?;
                t
            } else {
                return Err(Loi::DieuPhoi(format!(
                    "chỉ đối soát job ở outcome_unknown/cancel_requested/reconciling (đang {})",
                    job.trang_thai
                )));
            };
            (truoc, job.thong_tin.clone(), job.lan_thu)
        };
        let ncc = ti["nha_cung_cap"].as_str().unwrap_or("");
        let yc = json!({"job_id": job_id, "idempotency_key": ti["idempotency_key"], "lan_thu": lan, "nha_cung_cap": ncc, "model": ti["model"]});
        let kq = match self.adapter(ncc) {
            Ok(b) => b.tra_cuu(&yc),
            Err(e) => KetQuaDoiSoat::khong_ro(format!("tra cứu lỗi: {e}")),
        };
        {
            let mut gd = self.da.nhat_ky.giao_dich()?;
            let mut job = job_trong(&gd, job_id)?;
            gd.ghi("ket_qua_doi_soat", kq.to_json(), Some(job_id), None)?;
            if let (true, Some(ph)) = (kq.trang_thai == PRESENT, kq.phan_hoi.as_ref()) {
                self.luu_phan_hoi(&mut gd, &mut job, lan, ph)?;
                chuyen(
                    &mut gd,
                    &mut job,
                    "response_saved",
                    json!({"ket_qua_doi_soat": PRESENT}),
                    "",
                )?;
            } else if kq.trang_thai == ABSENT_FINAL && truoc == "cancel_requested" {
                chuyen(
                    &mut gd,
                    &mut job,
                    "cancelled",
                    json!({"ket_qua_doi_soat": ABSENT_FINAL}),
                    "hủy: xác nhận chưa xử lý",
                )?;
                return Ok(job.trang_thai);
            } else if kq.trang_thai == ABSENT_FINAL {
                let (hop_le, _) = chinh_sach_retry_hop_le(&self.cfg.chinh_sach);
                let pd = ma_phe_duyet_retry.filter(|m| {
                    self.tim_phe_duyet(gd.su_kien(), m)
                        .is_some_and(|p| p["pham_vi"] == "retry" && p["doi_tuong"] == job_id)
                });
                let (hd, ma) = quyet_dinh_retry(&kq, pd, &self.cfg.chinh_sach, lan);
                if hd == "retry_wait" {
                    chuyen(
                        &mut gd,
                        &mut job,
                        "retry_wait",
                        json!({"ket_qua_doi_soat": ABSENT_FINAL, "ma_phe_duyet_retry": pd, "chinh_sach_retry_hop_le": hop_le}),
                        "",
                    )?;
                } else {
                    chuyen(
                        &mut gd,
                        &mut job,
                        "blocked_review",
                        json!({}),
                        &format!("ABSENT_FINAL nhưng {ma}"),
                    )?;
                }
                return Ok(job.trang_thai);
            } else {
                chuyen(
                    &mut gd,
                    &mut job,
                    "outcome_unknown",
                    json!({}),
                    &format!("đối soát: {} {}", kq.trang_thai, kq.ghi_chu),
                )?;
                return Ok(job.trang_thai);
            }
        }
        self.xu_ly_phan_hoi(job_id)
    }

    /// retry_wait -> dispatch_intent mới (cùng khóa). Đánh giá lại cổng như lần gửi đầu.
    pub fn gui_lai_sau_retry_wait(&self, job_id: &str) -> KetQua<String> {
        let khac = self.chi_du_an_khac();
        {
            let mut gd = self.da.nhat_ky.giao_dich()?;
            let mut job = job_trong(&gd, job_id)?;
            if job.trang_thai != "retry_wait" {
                return Err(Loi::DieuPhoi("job không ở retry_wait".into()));
            }
            let (ok, ma) = chinh_sach_retry_hop_le(&self.cfg.chinh_sach);
            if !ok {
                return Err(Loi::DieuPhoi(format!("chính sách retry chưa chốt: {ma}")));
            }
            let chan = self.danh_gia_cong(&gd, &job, &khac);
            if !chan.is_empty() {
                gd.ghi("cong_chan", json!({"ly_do": chan}), Some(job_id), None)?;
                chuyen(
                    &mut gd,
                    &mut job,
                    "blocked_review",
                    json!({}),
                    &format!("gửi lại bị chặn: {}", chan.join("; ")),
                )?;
                return Ok(job.trang_thai);
            }
            self.ghi_intent(&mut gd, &mut job)?;
            chuyen(
                &mut gd,
                &mut job,
                "dispatch_intent",
                json!({"chinh_sach_retry_hop_le": true}),
                "",
            )?;
        }
        self.chay(job_id)
    }

    pub fn huy(&self, job_id: &str) -> KetQua<String> {
        let mut gd = self.da.nhat_ky.giao_dich()?;
        let mut job = job_trong(&gd, job_id)?;
        match job.trang_thai.as_str() {
            "queued" | "preparing" | "retry_wait" => chuyen(
                &mut gd,
                &mut job,
                "cancelled",
                json!({}),
                "hủy trước khi gửi",
            )?,
            "dispatch_intent" => chuyen(
                &mut gd,
                &mut job,
                "cancel_requested",
                json!({}),
                "hủy sau dispatch_intent - cần đối soát",
            )?,
            t if KET_THUC.contains(&t) => {
                return Err(Loi::DieuPhoi(format!("job đã kết thúc ({t})")));
            }
            t => {
                return Err(Loi::DieuPhoi(format!(
                    "job đang {t} - không hủy trực tiếp; chạy đối soát hoặc gỡ chặn có phê duyệt"
                )));
            }
        }
        Ok(job.trang_thai)
    }

    pub fn ghi_phe_duyet(
        &self,
        doi_tuong: &str,
        sha: &str,
        pham_vi: &str,
        nguoi: &str,
        ghi_chu: &str,
    ) -> KetQua<Value> {
        let pd = json!({"ma_phe_duyet": format!("pd_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]),
            "project_id": self.da.project_id, "doi_tuong": doi_tuong, "sha256_doi_tuong": sha, "pham_vi": pham_vi,
            "nguoi_duyet": nguoi, "luc": bay_gio_utc(), "ghi_chu": ghi_chu});
        if let Some(l) = loi_phe_duyet(&pd) {
            return Err(Loi::DieuPhoi(format!("phê duyệt không hợp lệ: {l}")));
        }
        self.da.nhat_ky.ghi(
            "phe_duyet",
            pd.clone(),
            None,
            pd["ma_phe_duyet"].as_str().map(String::from),
        )?;
        Ok(pd)
    }

    pub fn tim_phe_duyet<'b>(&self, su_kien: &'b [Value], ma: &str) -> Option<&'b Value> {
        su_kien
            .iter()
            .filter(|e| e["loai"] == "phe_duyet")
            .map(|e| &e["du_lieu"])
            .find(|d| d["ma_phe_duyet"] == ma)
    }

    pub fn go_chan(&self, job_id: &str, ma_phe_duyet: &str, den: &str) -> KetQua<String> {
        let mut gd = self.da.nhat_ky.giao_dich()?;
        let mut job = job_trong(&gd, job_id)?;
        let pd = self.tim_phe_duyet(gd.su_kien(), ma_phe_duyet).cloned();
        let Some(pd) = pd.filter(|p| p["pham_vi"] == "go_chan" && p["doi_tuong"] == job_id) else {
            return Err(Loi::DieuPhoi(format!(
                "cần phê duyệt phạm vi 'go_chan' cho đúng job {job_id}"
            )));
        };
        chuyen(
            &mut gd,
            &mut job,
            den,
            json!({"ma_phe_duyet": ma_phe_duyet}),
            &format!("gỡ chặn bởi {}", pd["nguoi_duyet"]),
        )?;
        Ok(job.trang_thai)
    }
}
