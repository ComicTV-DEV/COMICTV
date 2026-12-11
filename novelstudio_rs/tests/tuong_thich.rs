//! Tương thích byte với bản Python: nhật ký NV000 thật và vector ns-canon-v1 cố định.
use novelstudio::{chong_trung, nhat_ky};
use serde_json::{Value, json};
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

fn nfd(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(s.nfd().collect()),
        Value::Array(a) => Value::Array(a.iter().map(nfd).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, x)| (k.nfd().collect(), nfd(x))).collect())
        }
        x => x.clone(),
    }
}

#[test]
fn phat_lai_nhat_ky_nv000_cua_ban_python() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/nv000_nhat_ky.jsonl");
    let kq = nhat_ky::phat_lai(&p, "NV000").unwrap();
    assert!(!kq.hong, "{:?}", kq.van_de);
    assert_eq!(kq.su_kien.len(), 42);
    // Băm lại từng bản ghi bằng Rust phải ra đúng băm Python đã ghi.
    for r in &kq.su_kien {
        assert_eq!(
            nhat_ky::bam_ban_ghi(r.as_object().unwrap()),
            r["bam"].as_str().unwrap()
        );
    }
}

#[test]
fn vector_fingerprint_v1() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/fingerprint_v1.json");
    let d: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap();
    for v in d["vectors"].as_array().unwrap() {
        let dau_vao = match v.get("dau_vao_nfd") {
            Some(x) => nfd(x),
            None => v["dau_vao"].clone(),
        };
        let mong_doi = v["chuan_hoa"].as_str().unwrap();
        let ra = chong_trung::chuan_hoa_v1(&dau_vao).unwrap();
        assert_eq!(
            String::from_utf8(ra).unwrap(),
            mong_doi,
            "vector {}",
            v["ten"]
        );
        let fp = chong_trung::fingerprint(&dau_vao).unwrap();
        let bam =
            novelstudio::tien_ich::sha256_bytes(format!("ns-canon-v1\n{mong_doi}").as_bytes());
        assert_eq!(fp, format!("ns-canon-v1:sha256:{bam}"));
    }
    // Phải từ chối số thực (JSON không có NaN; khóa luôn là chuỗi trong serde_json).
    assert!(chong_trung::chuan_hoa_v1(&json!({"gia": 1.5})).is_err());
}
