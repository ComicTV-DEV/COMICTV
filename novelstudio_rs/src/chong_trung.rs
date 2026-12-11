//! Chống trùng (idempotency) + vân tay yêu cầu 'ns-canon-v1' (giống hệt bản Python, có test vector).
//!
//! Chuẩn hóa: chỉ dict/list/str/int/bool/null; từ chối số thực; chuỗi và khóa NFC; JSON sắp khóa, không
//! khoảng trắng, UTF-8. fingerprint = 'ns-canon-v1:sha256:' + hex(sha256(b'ns-canon-v1\n' + bytes)).

use crate::loi::{KetQua, Loi};
use crate::nhat_ky::GiaoDich;
use crate::tien_ich::{json_on_dinh, sha256_bytes};
use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

pub const PHIEN_BAN_CHUAN_HOA: &str = "ns-canon-v1";

fn chuan(v: &Value, duong: &str) -> KetQua<Value> {
    Ok(match v {
        Value::Null | Value::Bool(_) => v.clone(),
        Value::Number(n) if n.is_i64() || n.is_u64() => v.clone(),
        Value::Number(_) => {
            return Err(Loi::ChuanHoa(format!(
                "{duong}: số thực không được phép trong ns-canon-v1"
            )));
        }
        Value::String(s) => Value::String(s.nfc().collect()),
        Value::Array(a) => Value::Array(
            a.iter()
                .enumerate()
                .map(|(i, x)| chuan(x, &format!("{duong}[{i}]")))
                .collect::<KetQua<_>>()?,
        ),
        Value::Object(m) => {
            let mut kq = Map::new();
            for (k, x) in m {
                let kn: String = k.nfc().collect();
                if kq.contains_key(&kn) {
                    return Err(Loi::ChuanHoa(format!(
                        "{duong}: hai khóa trùng sau chuẩn hóa NFC: {kn}"
                    )));
                }
                let gt = chuan(x, &format!("{duong}.{kn}"))?;
                kq.insert(kn, gt);
            }
            Value::Object(kq)
        }
    })
}

pub fn chuan_hoa_v1(v: &Value) -> KetQua<Vec<u8>> {
    Ok(json_on_dinh(&chuan(v, "$")?))
}

pub fn fingerprint(v: &Value) -> KetQua<String> {
    let mut b = format!("{PHIEN_BAN_CHUAN_HOA}\n").into_bytes();
    b.extend(chuan_hoa_v1(v)?);
    Ok(format!("{PHIEN_BAN_CHUAN_HOA}:sha256:{}", sha256_bytes(&b)))
}

pub fn tao_khoa() -> String {
    format!("ik_{}", uuid::Uuid::new_v4().simple())
}

pub fn kiem_khoa(k: &str) -> KetQua<&str> {
    let ok = (8..=128).contains(&k.len())
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b));
    if ok {
        Ok(k)
    } else {
        Err(Loi::ChuanHoa(format!(
            "idempotency_key không hợp lệ: {k:?}"
        )))
    }
}

pub fn tim_dat_cho<'a>(
    su_kien: &'a [Value],
    project_id: &str,
    op: &str,
    khoa: &str,
) -> Option<&'a Value> {
    su_kien
        .iter()
        .filter(|e| e["loai"] == "dat_cho_chong_trung")
        .map(|e| &e["du_lieu"])
        .find(|d| d["pham_vi"] == json!([project_id, op, khoa]))
}

/// Giữ chỗ trong cùng giao dịch nhật ký. Trả (job_id, la_moi).
pub fn dat_cho(
    gd: &mut GiaoDich,
    project_id: &str,
    op: &str,
    khoa: &str,
    payload: &Value,
    job_moi: &str,
) -> KetQua<(String, bool)> {
    kiem_khoa(khoa)?;
    let fp = fingerprint(payload)?;
    if let Some(cu) = tim_dat_cho(gd.su_kien(), project_id, op, khoa) {
        if cu["fingerprint"] == fp.as_str() {
            return Ok((cu["job_id"].as_str().unwrap_or_default().into(), false));
        }
        return Err(Loi::XungDotChongTrung(format!(
            "khóa {khoa} cho {op} đã gắn với yêu cầu khác - không ghi đè"
        )));
    }
    gd.ghi(
        "dat_cho_chong_trung",
        json!({"pham_vi": [project_id, op, khoa], "fingerprint": fp, "job_id": job_moi}),
        Some(job_moi),
        Some(format!("dat_cho:{project_id}:{op}:{khoa}")),
    )?;
    Ok((job_moi.into(), true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn khong_phu_thuoc_thu_tu_khoa_va_nfc() {
        let a = json!({"b": 1, "a": "e\u{301}"});
        let b = json!({"a": "\u{e9}", "b": 1});
        assert_eq!(fingerprint(&a).unwrap(), fingerprint(&b).unwrap());
        assert!(fingerprint(&json!({"x": 1.5})).is_err());
    }

    #[test]
    fn khoa_hop_le() {
        assert!(kiem_khoa(&tao_khoa()).is_ok());
        assert!(kiem_khoa("ngan").is_err());
        assert!(kiem_khoa("co khoang trang 123").is_err());
    }
}
