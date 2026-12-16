//! Khẩu hình (giai đoạn 4): Rhubarb Lip Sync (MIT, chạy trên máy, 0 đồng) đọc lời thoại của từng shot và
//! trả về chuỗi hình miệng theo thời gian (A..H, X). Animatic 3D dùng chuỗi này cho nhân vật đang nói:
//! khối thay thế có miệng mở/khép; mô hình GLB có shape key tên A..H/X (hoặc mouth_A...) thì bật đúng key.
//!
//! - Chỉ shot thoại (`nguoi_noi` khác rỗng) và người nói có trong khối điện ảnh của shot.
//! - Âm thanh lấy từ lời đọc cả tập của bước 6, cắt đúng đoạn của shot (cùng mốc thời gian phụ đề).
//! - Bộ nhận dạng `phonetic` (không phụ thuộc ngôn ngữ) vì lời thoại là tiếng Việt.
//! - Âm thanh không đổi thì dùng lại kết quả cũ.

use crate::cau_hinh::CauHinh;
use crate::du_an::DuAn;
use crate::dung_phim::CongCu;
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{CAC_BUOC, doc_shots};
use crate::tien_ich::{bay_gio_utc, doc_json, ghi_json_nguyen_tu, sha256_bytes, tao_slug};
use serde_json::{Value, json};
use std::time::Duration;

pub const THU_MUC: &str = "12_dung_phim_va_render/khau_hinh";
pub const HINH_MIENG: [&str; 9] = ["A", "B", "C", "D", "E", "F", "G", "H", "X"];

/// Đường dẫn Rhubarb: `media.rhubarb`, thư mục `rhubarb/` cạnh exe, `C:/NovelStudio_local/rhubarb`, rồi PATH.
pub fn tim_rhubarb(cfg: &CauHinh) -> Option<(String, String)> {
    let ten = format!("rhubarb{}", std::env::consts::EXE_SUFFIX);
    let mut thu: Vec<String> = cfg.chung["media"]["rhubarb"]
        .as_str()
        .map(String::from)
        .into_iter()
        .collect();
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        thu.push(d.join("rhubarb").join(&ten).to_string_lossy().into_owned());
    }
    if let Some(d) = cfg.thu_muc_cuc_bo() {
        thu.push(d.join("rhubarb").join(&ten).to_string_lossy().into_owned());
    }
    thu.push("rhubarb".into());
    thu.into_iter().find_map(|lenh| {
        let mut c = std::process::Command::new(&lenh);
        c.arg("--version").stdin(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let ra = c.output().ok()?;
        let dong = String::from_utf8_lossy(&ra.stdout)
            .lines()
            .find(|l| l.contains("Rhubarb"))
            .unwrap_or("")
            .trim()
            .to_string();
        (ra.status.success() && !dong.is_empty()).then_some((lenh, dong))
    })
}

pub fn rel_shot(ma: &str) -> String {
    format!("{THU_MUC}/{}.json", tao_slug(ma))
}

/// Người nói của shot nếu là shot THOẠI (lời dẫn có `nguoi_noi` vẫn không tính) và người đó có trong khung.
fn nguoi_noi_trong_shot(s: &Value) -> Option<String> {
    if s["loai_loi"] != "thoai" {
        return None;
    }
    let nguoi = s["nguoi_noi"].as_str().unwrap_or("").trim();
    if nguoi.is_empty() {
        return None;
    }
    let trong_shot = s["dien_anh"]["nhan_vat"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|x| x.as_str().is_some_and(|x| tao_slug(x) == tao_slug(nguoi)));
    trong_shot.then(|| nguoi.to_string())
}

/// Dấu của lời thoại một shot: khẩu hình cũ chỉ dùng khi lời và người nói còn đúng như lúc làm.
fn bam_loi(s: &Value) -> String {
    sha256_bytes(
        format!(
            "{}\u{1f}{}",
            s["nguoi_noi"].as_str().unwrap_or("").trim(),
            s["loi_dan"].as_str().unwrap_or("").trim()
        )
        .as_bytes(),
    )
}

/// (mã shot, người nói, dấu lời, giây bắt đầu trong lời đọc cả tập, độ dài) của các shot thoại.
/// Kịch bản đổi sau khi lồng tiếng -> lỗi rõ (mốc cắt âm thanh sẽ lệch), như bước Dựng phim.
/// (mã shot, người nói, dấu lời, giây bắt đầu, độ dài).
type DoanThoai = (String, String, String, f64, f64);

fn doan_thoai(da: &DuAn, shots: &[Value]) -> KetQua<Vec<DoanThoai>> {
    let lt = doc_json(&da.p(CAC_BUOC[5].moc)?).ok();
    let khop = match &lt {
        Some(l) => crate::long_tieng::thoi_luong_khop(l, shots)?,
        None => None,
    };
    let thoi_luong: Vec<f64> = khop.unwrap_or_else(|| {
        shots
            .iter()
            .map(|s| s["thoi_luong"].as_f64().unwrap_or(3.0))
            .collect()
    });
    let mut t = 0.0;
    let mut ra = vec![];
    for (i, (s, d)) in shots.iter().zip(&thoi_luong).enumerate() {
        let bd = if i == 0 { t } else { t - 0.5 };
        t = bd + d;
        let Some(nguoi) = nguoi_noi_trong_shot(s) else {
            continue;
        };
        ra.push((
            s["ma_shot"].as_str().unwrap_or("").to_string(),
            nguoi,
            bam_loi(s),
            bd,
            *d,
        ));
    }
    Ok(ra)
}

/// Đọc JSON của Rhubarb thành [{bd, kt, hinh}], bỏ hình lạ.
pub fn doc_rhubarb(v: &Value) -> Vec<Value> {
    v["mouthCues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let h = c["value"].as_str()?;
            HINH_MIENG.contains(&h).then(|| {
                json!({"bd": c["start"].as_f64().unwrap_or(0.0), "kt": c["end"].as_f64().unwrap_or(0.0), "hinh": h})
            })
        })
        .collect()
}

/// Tạo khẩu hình cho mọi shot thoại. 0 đồng, cần Rhubarb và lời đọc (bước 6).
pub fn tao(cfg: &CauHinh, da: &DuAn, bao: &mut dyn FnMut(String)) -> KetQua<Value> {
    let (lenh, phien_ban) = tim_rhubarb(cfg).ok_or_else(|| {
        Loi::DuAn("chưa thấy Rhubarb Lip Sync: đặt thư mục rhubarb (có rhubarb.exe và res) vào C:/NovelStudio_local hoặc cạnh NovelStudio.exe, hoặc ghi media.rhubarb".into())
    })?;
    let lt = doc_json(&da.p(CAC_BUOC[5].moc)?)
        .map_err(|_| Loi::DuAn("chưa có lời đọc (bước 6 Lồng tiếng)".into()))?;
    let rel_giong = lt["loi_doc"]
        .as_str()
        .ok_or_else(|| Loi::DuAn("bước 6 không ghi tệp lời đọc".into()))?;
    let giong = da.p(rel_giong)?;
    let shots = doc_shots(da)?;
    let ds = doan_thoai(da, &shots)?;
    let cc = CongCu::tim(cfg)?;
    let tam = da.p(&format!("{THU_MUC}/.tam"))?;
    std::fs::create_dir_all(&tam)?;
    let n = ds.len();
    let mut ket = vec![];
    let mut moi = 0;
    // Khẩu hình của shot không còn là shot thoại (kịch bản đổi) phải bỏ, để animatic không mấp máy sai.
    let giu: std::collections::BTreeSet<String> = ds
        .iter()
        .map(|x| format!("{}.json", tao_slug(&x.0)))
        .collect();
    for e in std::fs::read_dir(da.p(THU_MUC)?)?.flatten() {
        let ten = e.file_name().to_string_lossy().into_owned();
        if ten.ends_with(".json") && !giu.contains(&ten) {
            std::fs::remove_file(e.path())?;
        }
    }
    for (i, (ma, nguoi, bam, bd, d)) in ds.into_iter().enumerate() {
        let wav = tam.join(format!("{}.wav", tao_slug(&ma)));
        cc.ff(
            &[
                "-ss".into(),
                format!("{bd:.3}"),
                "-t".into(),
                format!("{d:.3}"),
                "-i".into(),
                giong.to_string_lossy().into_owned(),
                "-ac".into(),
                "1".into(),
                "-ar".into(),
                "16000".into(),
                "-c:a".into(),
                "pcm_s16le".into(),
                wav.to_string_lossy().into_owned(),
            ],
            None,
        )?;
        let sha = sha256_bytes(&std::fs::read(&wav)?);
        let rel = rel_shot(&ma);
        let cu = da.p(&rel).ok().and_then(|p| doc_json(&p).ok());
        if cu.as_ref().is_some_and(|c| {
            c["sha256_am_thanh"] == sha.as_str()
                && c["nguoi_noi"] == nguoi.as_str()
                && c["bam_loi"] == bam.as_str()
        }) {
            ket.push(json!({"ma_shot": ma, "nguoi_noi": nguoi, "dung_lai": true}));
            continue;
        }
        let ra = tam.join(format!("{}.json", tao_slug(&ma)));
        cc.chay(
            &lenh,
            &[
                "-q".into(),
                "-r".into(),
                "phonetic".into(),
                "-f".into(),
                "json".into(),
                "-o".into(),
                ra.to_string_lossy().into_owned(),
                wav.to_string_lossy().into_owned(),
            ],
            None,
            Duration::from_secs(600),
        )?;
        let cues = doc_rhubarb(&doc_json(&ra)?);
        ghi_json_nguyen_tu(
            &da.p(&rel)?,
            &json!({"ma_shot": ma, "nguoi_noi": nguoi, "bam_loi": bam, "giay_trong_tap": bd,
                "sha256_am_thanh": sha, "nguon_am_thanh": lt["nguon_tao"], "rhubarb": phien_ban,
                "luc": bay_gio_utc(), "khau_hinh": cues}),
        )?;
        moi += 1;
        bao(format!(
            "Khẩu hình {ma} ({}/{n}): {} hình miệng",
            i + 1,
            cues.len()
        ));
        ket.push(json!({"ma_shot": ma, "nguoi_noi": nguoi, "so_hinh": cues.len()}));
    }
    let _ = std::fs::remove_dir_all(&tam);
    Ok(
        json!({"rhubarb": phien_ban, "so_shot_thoai": n, "so_shot_moi": moi, "shots": ket,
        "ghi_chu": "Bấm Dựng animatic 3D để miệng nhân vật chạy theo lời thoại."}),
    )
}

/// Số shot đã có khẩu hình (cho giao diện).
pub fn da_co(da: &DuAn) -> usize {
    da.p(THU_MUC)
        .ok()
        .and_then(|p| std::fs::read_dir(p).ok())
        .map_or(0, |r| {
            r.flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
                .count()
        })
}

/// Khẩu hình của một shot (cho bộ nối Blender): (người nói, [(khung, hình)]) theo `fps`, bắt đầu khung 1.
/// Chỉ dùng khi shot hiện tại vẫn là shot thoại của đúng người đó với đúng lời như lúc làm khẩu hình.
pub fn khung_shot(da: &DuAn, sh: &Value, fps: u64, so_khung: u64) -> Option<(String, Vec<Value>)> {
    let ma = sh["ma_shot"].as_str()?;
    let v = doc_json(&da.p(&rel_shot(ma)).ok()?).ok()?;
    let nguoi = v["nguoi_noi"].as_str()?.to_string();
    // Tệp làm trước khi có `bam_loi` (bản cũ) vẫn dùng được: chỉ kiểm người nói.
    let loi_doi = v["bam_loi"].as_str().is_some_and(|b| b != bam_loi(sh));
    if nguoi_noi_trong_shot(sh).as_deref() != Some(nguoi.as_str()) || loi_doi {
        return None;
    }
    let mut ds: Vec<Value> = vec![];
    for c in v["khau_hinh"].as_array()? {
        // Đoạn âm thanh được cắt từ đầu shot (đã gồm 0,2 giây chờ), nên mốc của Rhubarb là mốc trong shot.
        let t = c["bd"].as_f64().unwrap_or(0.0);
        let k = (t * fps as f64).round() as u64 + 1;
        if k > so_khung {
            break;
        }
        // Cùng khung: hình sau thắng.
        if ds.last().is_some_and(|x| x["khung"] == k) {
            ds.pop();
        }
        ds.push(json!({"khung": k, "hinh": c["hinh"]}));
    }
    Some((nguoi, ds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_ket_qua_rhubarb() {
        let v = json!({"mouthCues": [{"start": 0.0, "end": 0.1, "value": "X"},
            {"start": 0.1, "end": 0.3, "value": "D"}, {"start": 0.3, "end": 0.4, "value": "Q"}]});
        let c = doc_rhubarb(&v);
        assert_eq!(c.len(), 2);
        assert_eq!(c[1]["hinh"], "D");
    }

    #[test]
    fn chi_shot_thoai_co_nguoi_noi_trong_khung() {
        let sh = |loai: &str, nguoi: &str, nv: Value| json!({"loai_loi": loai, "nguoi_noi": nguoi, "loi_dan": "Chào", "dien_anh": {"nhan_vat": nv}});
        assert_eq!(
            nguoi_noi_trong_shot(&sh("thoai", "Tô Bình", json!(["Tô Bình"]))).as_deref(),
            Some("Tô Bình")
        );
        // Lời dẫn ngôi thứ nhất vẫn có nguoi_noi: không mấp máy miệng.
        assert!(nguoi_noi_trong_shot(&sh("dan", "Tô Bình", json!(["Tô Bình"]))).is_none());
        assert!(nguoi_noi_trong_shot(&sh("thoai", "Tô Bình", json!(["Hà Mai"]))).is_none());
        let a = sh("thoai", "Tô Bình", json!(["Tô Bình"]));
        let mut b = a.clone();
        b["loi_dan"] = json!("Tạm biệt");
        assert_ne!(bam_loi(&a), bam_loi(&b));
    }
}
