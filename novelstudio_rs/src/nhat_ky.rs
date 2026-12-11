//! Nhật ký sự kiện append-only theo dự án (15_nhat_ky_phien_ban/nhat_ky.jsonl), cùng định dạng bản Python.
//!
//! Mỗi dòng: seq liên tục từ 0, event_id duy nhất, bam_du_lieu, bam (băm bản ghi trừ trường 'bam'),
//! bam_truoc (chuỗi băm, dòng đầu 'GOC'). Phát lại dừng ở dòng lỗi đầu tiên và đánh dấu hỏng.
//! Cùng event_id + cùng nội dung -> ghi lặp, không ghi thêm. Khác nội dung -> XungDotSuKien.

use crate::loi::{KetQua, Loi};
use crate::tien_ich::{bay_gio_utc, json_on_dinh, sha256_bytes};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const PHIEN_BAN_NHAT_KY: i64 = 1;

pub fn bam_ban_ghi(rec: &Map<String, Value>) -> String {
    let mut m = rec.clone();
    m.remove("bam");
    sha256_bytes(&json_on_dinh(&Value::Object(m)))
}

#[derive(Debug, Clone)]
pub struct VanDe {
    pub loai: String,
    pub vi_tri: usize,
    pub chi_tiet: String,
}

#[derive(Debug, Default, Clone)]
pub struct KetQuaPhatLai {
    pub su_kien: Vec<Value>,
    pub van_de: Vec<VanDe>,
    pub hong: bool,
}

impl KetQuaPhatLai {
    fn them(&mut self, loai: &str, vi_tri: usize, chi_tiet: impl Into<String>, hong: bool) {
        self.van_de.push(VanDe {
            loai: loai.into(),
            vi_tri,
            chi_tiet: chi_tiet.into(),
        });
        if hong {
            self.hong = true;
        }
    }
    pub fn bam_cuoi(&self) -> String {
        self.su_kien
            .last()
            .and_then(|e| e["bam"].as_str())
            .unwrap_or("GOC")
            .to_string()
    }
    pub fn seq_ke_tiep(&self) -> usize {
        self.su_kien.len()
    }
}

fn la_sha(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// Kiểm hợp đồng 'su_kien' (đúng tập trường, đúng kiểu).
fn loi_hop_dong(rec: &Value) -> Option<String> {
    let m = rec.as_object()?;
    const TRUONG: [&str; 11] = [
        "phien_ban_nhat_ky",
        "seq",
        "event_id",
        "project_id",
        "job_id",
        "loai",
        "du_lieu",
        "bam_du_lieu",
        "bam_truoc",
        "luc",
        "bam",
    ];
    for k in TRUONG {
        if !m.contains_key(k) {
            return Some(format!("thiếu trường '{k}'"));
        }
    }
    if let Some(k) = m.keys().find(|k| !TRUONG.contains(&k.as_str())) {
        return Some(format!("trường lạ '{k}'"));
    }
    let ok = m["phien_ban_nhat_ky"] == json!(PHIEN_BAN_NHAT_KY)
        && m["seq"].as_u64().is_some()
        && m["event_id"].as_str().is_some_and(|s| !s.is_empty())
        && m["project_id"]
            .as_str()
            .is_some_and(crate::du_an::la_ma_du_an)
        && (m["job_id"].is_null() || m["job_id"].is_string())
        && m["loai"].as_str().is_some_and(|s| !s.is_empty())
        && m["du_lieu"].is_object()
        && la_sha(&m["bam_du_lieu"])
        && (la_sha(&m["bam_truoc"]) || m["bam_truoc"] == "GOC")
        && m["luc"]
            .as_str()
            .and_then(crate::tien_ich::doc_thoi_gian)
            .is_some()
        && la_sha(&m["bam"]);
    (!ok).then(|| "sai kiểu dữ liệu".into())
}

pub fn phat_lai(duong_dan: &Path, project_id: &str) -> KetQua<KetQuaPhatLai> {
    let mut kq = KetQuaPhatLai::default();
    let du_lieu = match fs::read(duong_dan) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(kq),
        Err(e) => return Err(e.into()),
    };
    if du_lieu.is_empty() {
        return Ok(kq);
    }
    let mut dong: Vec<&[u8]> = du_lieu.split(|b| *b == b'\n').collect();
    if dong.last() == Some(&&b""[..]) {
        dong.pop();
    } else {
        kq.them(
            "dong_cuoi_dang_do",
            dong.len() - 1,
            "dòng cuối không kết thúc bằng xuống dòng",
            true,
        );
        dong.pop();
    }
    let mut da_thay: HashMap<String, String> = HashMap::new();
    for (i, raw) in dong.iter().enumerate() {
        let rec: Value = match serde_json::from_slice(raw) {
            Ok(v) => v,
            Err(e) => {
                kq.them("dong_hong", i, e.to_string(), true);
                break;
            }
        };
        if let Some(l) =
            loi_hop_dong(&rec).or_else(|| (!rec.is_object()).then(|| "không phải object".into()))
        {
            kq.them("sai_hop_dong", i, l, true);
            break;
        }
        if rec["project_id"] != project_id {
            kq.them(
                "sai_du_an",
                i,
                format!("project_id {} != {project_id}", rec["project_id"]),
                true,
            );
            break;
        }
        if rec["seq"].as_u64() != Some(kq.seq_ke_tiep() as u64) {
            kq.them(
                "lech_seq",
                i,
                format!("seq {}, mong đợi {}", rec["seq"], kq.seq_ke_tiep()),
                true,
            );
            break;
        }
        if rec["bam_truoc"].as_str() != Some(kq.bam_cuoi().as_str()) {
            kq.them(
                "dut_chuoi_bam",
                i,
                "bam_truoc không khớp bản ghi trước",
                true,
            );
            break;
        }
        let m = rec.as_object().expect("đã kiểm");
        if Some(bam_ban_ghi(m).as_str()) != rec["bam"].as_str() {
            kq.them("ban_ghi_bi_sua", i, "bam không khớp nội dung", true);
            break;
        }
        if Some(sha256_bytes(&json_on_dinh(&rec["du_lieu"])).as_str())
            != rec["bam_du_lieu"].as_str()
        {
            kq.them("du_lieu_bi_sua", i, "bam_du_lieu không khớp", true);
            break;
        }
        let eid = rec["event_id"].as_str().unwrap_or_default().to_string();
        let bdl = rec["bam_du_lieu"].as_str().unwrap_or_default().to_string();
        if let Some(cu) = da_thay.get(&eid) {
            if *cu == bdl {
                kq.them("event_id_lap_cung_noi_dung", i, eid.clone(), false);
            } else {
                kq.them("xung_dot_event_id", i, eid, true);
                break;
            }
        }
        da_thay.insert(eid, bdl);
        kq.su_kien.push(rec);
    }
    Ok(kq)
}

/// Khóa file độc quyền, chờ tối đa `cho` rồi báo lỗi. Nhả khi drop.
pub struct KhoaTep {
    f: fs::File,
}

impl KhoaTep {
    pub fn lay(p: &Path, cho: Duration) -> KetQua<Self> {
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(p)?;
        let bat_dau = Instant::now();
        loop {
            match f.try_lock() {
                Ok(()) => return Ok(Self { f }),
                Err(fs::TryLockError::WouldBlock) if bat_dau.elapsed() < cho => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                Err(fs::TryLockError::WouldBlock) => {
                    return Err(Loi::Khoa(format!(
                        "chờ quá {}s: {}",
                        cho.as_secs(),
                        p.display()
                    )));
                }
                Err(fs::TryLockError::Error(e)) => {
                    return Err(Loi::Khoa(format!("{}: {e}", p.display())));
                }
            }
        }
    }
}

impl Drop for KhoaTep {
    fn drop(&mut self) {
        let _ = self.f.unlock();
    }
}

/// Phiên giữ khóa: đọc trạng thái đã phát lại và ghi thêm sự kiện.
pub struct GiaoDich<'a> {
    nk: &'a NhatKy,
    pub ket_qua: KetQuaPhatLai,
    _khoa: KhoaTep,
}

impl GiaoDich<'_> {
    pub fn su_kien(&self) -> &[Value] {
        &self.ket_qua.su_kien
    }

    pub fn ghi(
        &mut self,
        loai: &str,
        du_lieu: Value,
        job_id: Option<&str>,
        event_id: Option<String>,
    ) -> KetQua<Value> {
        let event_id = event_id.unwrap_or_else(|| format!("ev_{}", uuid::Uuid::new_v4().simple()));
        let bam_dl = sha256_bytes(&json_on_dinh(&du_lieu));
        if let Some(cu) = self
            .ket_qua
            .su_kien
            .iter()
            .find(|e| e["event_id"] == event_id.as_str())
        {
            if cu["bam_du_lieu"] == bam_dl.as_str()
                && cu["loai"] == loai
                && cu["job_id"] == json!(job_id)
            {
                return Ok(cu.clone());
            }
            return Err(Loi::XungDotSuKien(format!(
                "event_id '{event_id}' đã tồn tại với nội dung khác"
            )));
        }
        let mut rec = Map::new();
        rec.insert("phien_ban_nhat_ky".into(), json!(PHIEN_BAN_NHAT_KY));
        rec.insert("seq".into(), json!(self.ket_qua.seq_ke_tiep()));
        rec.insert("event_id".into(), json!(event_id));
        rec.insert("project_id".into(), json!(self.nk.project_id));
        rec.insert("job_id".into(), json!(job_id));
        rec.insert("loai".into(), json!(loai));
        rec.insert("du_lieu".into(), du_lieu);
        rec.insert("bam_du_lieu".into(), json!(bam_dl));
        rec.insert("bam_truoc".into(), json!(self.ket_qua.bam_cuoi()));
        rec.insert("luc".into(), json!(bay_gio_utc()));
        let bam = bam_ban_ghi(&rec);
        rec.insert("bam".into(), json!(bam));
        let rec = Value::Object(rec);
        let mut dong = json_on_dinh(&rec);
        dong.push(b'\n');
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.nk.duong_dan)?;
        f.write_all(&dong)?;
        f.sync_all()?;
        self.ket_qua.su_kien.push(rec.clone());
        Ok(rec)
    }
}

#[derive(Debug, Clone)]
pub struct NhatKy {
    pub duong_dan: PathBuf,
    pub project_id: String,
}

impl NhatKy {
    pub fn new(duong_dan: PathBuf, project_id: &str) -> Self {
        Self {
            duong_dan,
            project_id: project_id.into(),
        }
    }

    fn duong_dan_khoa(&self) -> PathBuf {
        let mut s = self.duong_dan.clone().into_os_string();
        s.push(".lock");
        s.into()
    }

    pub fn giao_dich(&self) -> KetQua<GiaoDich<'_>> {
        self.giao_dich_cho_phep_hong(false)
    }

    pub fn giao_dich_cho_phep_hong(&self, cho_phep_hong: bool) -> KetQua<GiaoDich<'_>> {
        let khoa = KhoaTep::lay(&self.duong_dan_khoa(), Duration::from_secs(30))?;
        let kq = phat_lai(&self.duong_dan, &self.project_id)?;
        if kq.hong && !cho_phep_hong {
            let mo_ta: Vec<String> = kq
                .van_de
                .iter()
                .map(|v| format!("{} @{}: {}", v.loai, v.vi_tri, v.chi_tiet))
                .collect();
            return Err(Loi::NhatKyHong(mo_ta.join("; ")));
        }
        Ok(GiaoDich {
            nk: self,
            ket_qua: kq,
            _khoa: khoa,
        })
    }

    pub fn ghi(
        &self,
        loai: &str,
        du_lieu: Value,
        job_id: Option<&str>,
        event_id: Option<String>,
    ) -> KetQua<Value> {
        self.giao_dich()?.ghi(loai, du_lieu, job_id, event_id)
    }

    pub fn doc(&self) -> KetQua<KetQuaPhatLai> {
        let _k = KhoaTep::lay(&self.duong_dan_khoa(), Duration::from_secs(30))?;
        phat_lai(&self.duong_dan, &self.project_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nk() -> (tempfile::TempDir, NhatKy) {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("nk/nhat_ky.jsonl");
        (d, NhatKy::new(p, "NV999"))
    }

    #[test]
    fn ghi_va_phat_lai_chuoi_bam() {
        let (_d, nk) = nk();
        nk.ghi("a", json!({"x": 1}), None, Some("e1".into()))
            .unwrap();
        nk.ghi("b", json!({"y": "Đèn"}), Some("job_1"), None)
            .unwrap();
        let kq = nk.doc().unwrap();
        assert!(!kq.hong);
        assert_eq!(kq.su_kien.len(), 2);
        assert_eq!(kq.su_kien[1]["bam_truoc"], kq.su_kien[0]["bam"]);
    }

    #[test]
    fn ghi_lap_cung_noi_dung_khong_them_dong() {
        let (_d, nk) = nk();
        nk.ghi("a", json!({"x": 1}), None, Some("e1".into()))
            .unwrap();
        nk.ghi("a", json!({"x": 1}), None, Some("e1".into()))
            .unwrap();
        assert_eq!(nk.doc().unwrap().su_kien.len(), 1);
        assert!(matches!(
            nk.ghi("a", json!({"x": 2}), None, Some("e1".into())),
            Err(Loi::XungDotSuKien(_))
        ));
    }

    #[test]
    fn phat_hien_sua_tay_va_dong_dang_do() {
        let (_d, nk) = nk();
        nk.ghi("a", json!({"x": 1}), None, None).unwrap();
        nk.ghi("a", json!({"x": 2}), None, None).unwrap();
        let s = fs::read_to_string(&nk.duong_dan)
            .unwrap()
            .replace("\"x\":2", "\"x\":3");
        fs::write(&nk.duong_dan, &s).unwrap();
        let kq = nk.doc().unwrap();
        assert!(kq.hong && kq.su_kien.len() == 1 && kq.van_de[0].loai == "ban_ghi_bi_sua");
        assert!(matches!(
            nk.ghi("c", json!({}), None, None),
            Err(Loi::NhatKyHong(_))
        ));
        fs::write(&nk.duong_dan, s.trim_end()).unwrap();
        assert_eq!(nk.doc().unwrap().van_de[0].loai, "dong_cuoi_dang_do");
    }
}
