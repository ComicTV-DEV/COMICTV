//! Khung chấm điểm chất lượng truyện, thang 10, mục tiêu 9,5–10.
//!
//! Điểm cuối KHÔNG lấy nguyên lời giám khảo. Mọi điểm đi qua các luật cố định trong file này:
//! - trích dẫn làm bằng chứng phải có thật trong văn bản được chấm (so từng chữ, bỏ khác biệt khoảng trắng,
//!   kiểu ngoặc); trích dẫn bịa không được tính;
//! - lỗi còn mở đặt trần điểm cho tiêu chí (P0 ≤ 4, P1 ≤ 7, P2 ≤ 9, hai lỗi P2 ≤ 8,5...);
//! - hai giám khảo lệch nhau quá 1,5 điểm thì lấy điểm THẤP hơn và ghi "bất đồng";
//! - làm tròn luôn xuống 0,1; chế độ giả lập không bao giờ vượt 8,0 và không được tính là đạt.
//!
//! Vì vậy điểm chỉ có thể bị luật kéo xuống, không bao giờ được nâng lên.

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

pub struct TieuChi {
    pub ma: &'static str,
    pub ten: &'static str,
    /// Tổng trọng số các tiêu chí = 100.
    pub trong_so: u32,
    pub cau_hoi: &'static str,
}

/// 11 tiêu chí (khớp mô tả "rubric 11 tiêu chí" của thư mục 02_danh_gia_truyen).
pub const TIEU_CHI: [TieuChi; 11] = [
    TieuChi {
        ma: "cot_truyen",
        ten: "Cốt truyện",
        trong_so: 14,
        cau_hoi: "Xung đột rõ, mục tiêu và cái giá rõ, tình tiết mới lạ, có hậu quả; không thừa, không lặp.",
    },
    TieuChi {
        ma: "cau_truc",
        ten: "Cấu trúc",
        trong_so: 8,
        cau_hoi: "Mở - phát triển - cao trào - kết của chương/lô rõ ràng; cài cắm và trả cài cắm; chuyển cảnh mạch lạc.",
    },
    TieuChi {
        ma: "nhip_do",
        ten: "Nhịp độ",
        trong_so: 8,
        cau_hoi: "Xen kẽ căng - chùng hợp lý, không lê thê, không vội; mỗi cảnh đẩy câu chuyện đi tiếp.",
    },
    TieuChi {
        ma: "logic",
        ten: "Logic",
        trong_so: 12,
        cau_hoi: "Nhân quả, thời gian, không gian, quy luật thế giới đều hợp lý; không lỗ hổng, không trùng hợp vô lý.",
    },
    TieuChi {
        ma: "nhan_vat",
        ten: "Nhân vật",
        trong_so: 12,
        cau_hoi: "Động cơ rõ, hành động đúng tính cách, có chiều sâu tâm lý và hành trình thay đổi; nhân vật phụ có chức năng.",
    },
    TieuChi {
        ma: "doi_thoai",
        ten: "Đối thoại",
        trong_so: 8,
        cau_hoi: "Tự nhiên, mỗi nhân vật một giọng, có ẩn ý, đẩy truyện hoặc lộ tính cách; không giảng giải thừa.",
    },
    TieuChi {
        ma: "cam_xuc",
        ten: "Cảm xúc",
        trong_so: 10,
        cau_hoi: "Người đọc thấy, tin và cảm được; cao trào cảm xúc được chuẩn bị, không sến, không gượng.",
    },
    TieuChi {
        ma: "van_phong",
        ten: "Văn phong",
        trong_so: 8,
        cau_hoi: "Câu rõ, giàu hình ảnh, đúng chính tả và ngữ pháp, không lặp từ, giọng văn nhất quán.",
    },
    TieuChi {
        ma: "nhat_quan",
        ten: "Tính nhất quán",
        trong_so: 8,
        cau_hoi: "Tên, ngoại hình, tuổi, trang phục, vật phẩm, địa điểm, quy luật và mốc thời gian không mâu thuẫn.",
    },
    TieuChi {
        ma: "tiem_nang_dien_anh",
        ten: "Tiềm năng điện ảnh",
        trong_so: 6,
        cau_hoi: "Cảnh dễ hình dung, có hành động nhìn thấy được, khoảnh khắc đáng quay; chuyển thể thành phim thuận lợi.",
    },
    TieuChi {
        ma: "suc_hap_dan",
        ten: "Sức hấp dẫn",
        trong_so: 6,
        cau_hoi: "Móc câu mở đầu, câu hỏi kịch tính, kết chương khiến người đọc muốn đọc tiếp.",
    },
];

pub const MUC_TIEU: f64 = 9.5;
/// Đạt mục tiêu còn cần mọi tiêu chí từ mức này trở lên (không để một điểm yếu bị điểm khác che).
pub const SAN_MOI_TIEU_CHI: f64 = 9.0;
/// Hai giám khảo lệch hơn mức này: lấy điểm thấp hơn, cần người đọc lại.
pub const LECH_TOI_DA: f64 = 1.5;
/// Chế độ giả lập (không có Claude) chỉ đo được vài chỉ số máy móc: không cho vượt mức này.
pub const TRAN_GIA_LAP: f64 = 8.0;
pub const MUC_DO: [&str; 4] = ["P0", "P1", "P2", "P3"];
/// Trích dẫn ngắn hơn số ký tự này không đủ làm bằng chứng.
const TRICH_TOI_THIEU: usize = 4;

/// Thang mốc dùng chung cho giám khảo (đưa vào lời nhắc) và cho báo cáo.
pub const THANG_MOC: &str = "10 = không còn lỗi nào, xuất sắc ở mọi khía cạnh của tiêu chí, có ít nhất 2 trích dẫn mạnh; \
9.5 = xuất sắc, chỉ còn lỗi P3 vặt; 9 = rất tốt, tối đa 1 lỗi P2; 8 = tốt, vài lỗi P2; \
7 = khá, có lỗi P1; 5 = trung bình, nhiều lỗi P1; 3 trở xuống = yếu, có lỗi P0. \
P0 = hỏng cốt lõi (lỗ hổng phá truyện, mâu thuẫn lớn); P1 = lỗi rõ làm người đọc khó chịu hoặc mất tin; \
P2 = điểm yếu đáng sửa; P3 = lỗi vặt.";

pub fn tieu_chi(ma: &str) -> Option<&'static TieuChi> {
    TIEU_CHI.iter().find(|t| t.ma == ma)
}

pub fn ma_tieu_chi() -> Vec<&'static str> {
    TIEU_CHI.iter().map(|t| t.ma).collect()
}

/// Làm tròn XUỐNG 0,1 (không bao giờ làm tròn lên).
pub fn tron_xuong(x: f64) -> f64 {
    ((x * 10.0) + 1e-9).floor() / 10.0
}

// ------------------------------------------------------------------ đối chiếu trích dẫn

/// Chuẩn hóa để so trích dẫn: NFC, chữ thường, gộp khoảng trắng, thống nhất kiểu ngoặc và dấu gạch.
pub fn chuan_hoa_trich(s: &str) -> String {
    let mut ra = String::with_capacity(s.len());
    let mut khoang = false;
    for c in s.nfc().flat_map(char::to_lowercase) {
        let c = match c {
            '“' | '”' | '„' | '«' | '»' | '″' => '"',
            '‘' | '’' | '‚' | '′' => '\'',
            '–' | '—' | '―' | '‒' => '-',
            '\u{a0}' => ' ',
            _ => c,
        };
        if c == '…' {
            ra.push_str("...");
            khoang = false;
        } else if c.is_whitespace() {
            khoang = true;
        } else {
            if khoang && !ra.is_empty() {
                ra.push(' ');
            }
            khoang = false;
            ra.push(c);
        }
    }
    ra
}

/// Trích dẫn có thật trong văn bản (đã chuẩn hóa) không. Cho phép "..." để lược bớt giữa câu:
/// mọi đoạn đều phải có mặt, theo đúng thứ tự.
pub fn kiem_trich(trich: &str, van_ban_chuan: &str) -> bool {
    let t = chuan_hoa_trich(trich);
    let t = t.trim_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace());
    let doan: Vec<&str> = t
        .split("...")
        .map(|d| d.trim_matches(|c: char| c == '"' || c.is_whitespace()))
        .filter(|d| !d.is_empty())
        .collect();
    // Mỗi đoạn (giữa các "...") phải đủ dài: vài ký tự rời rạc thì đâu cũng khớp.
    if doan.is_empty() || doan.iter().any(|d| d.chars().count() < TRICH_TOI_THIEU) {
        return false;
    }
    let mut tu = 0;
    for d in doan {
        match van_ban_chuan[tu..].find(d) {
            Some(i) => tu += i + d.len(),
            None => return false,
        }
    }
    true
}

/// Văn bản được chấm, theo chương (tên chương -> chữ đã chuẩn hóa).
pub struct VanBanCham {
    chuong: BTreeMap<String, String>,
    tat_ca: String,
}

impl VanBanCham {
    pub fn moi(chuong: &[(String, String)]) -> Self {
        let chuong: BTreeMap<String, String> = chuong
            .iter()
            .map(|(t, v)| (t.clone(), chuan_hoa_trich(v)))
            .collect();
        let tat_ca = chuong.values().cloned().collect::<Vec<_>>().join("\n");
        VanBanCham { chuong, tat_ca }
    }
    /// Nêu đúng một chương của lô: trích dẫn phải có trong CHÍNH chương đó (không lấy chương khác
    /// bù vào). Chỉ khi không nêu chương hoặc tên chương lạ mới tìm trong cả lô.
    pub fn co(&self, trich: &str, chuong: Option<&str>) -> bool {
        match chuong.and_then(|c| self.chuong.get(c)) {
            Some(v) => kiem_trich(trich, v),
            None => kiem_trich(trich, &self.tat_ca),
        }
    }
}

// ------------------------------------------------------------------ chuẩn hóa điểm một giám khảo

fn hang_muc_do(m: &str) -> usize {
    MUC_DO.iter().position(|x| *x == m).unwrap_or(3)
}

/// Trần điểm theo lỗi còn mở của một tiêu chí, kèm lý do.
/// Lỗi có trích dẫn không kiểm được trong văn bản (`kiem_duoc: false`) không được đặt trần:
/// cáo buộc không có bằng chứng không được quyết định điểm.
fn tran_theo_loi(loi: &[Value]) -> Vec<(f64, String)> {
    let dem = |m: &str| {
        loi.iter()
            .filter(|l| l["muc_do"] == m && l["kiem_duoc"] != false)
            .count()
    };
    let mut tran = vec![];
    if dem("P0") > 0 {
        tran.push((4.0, format!("{} lỗi P0", dem("P0"))));
    }
    if dem("P1") > 0 {
        tran.push((7.0, format!("{} lỗi P1", dem("P1"))));
    }
    match dem("P2") {
        0 => {}
        1 => tran.push((9.0, "1 lỗi P2".into())),
        n => tran.push((8.5, format!("{n} lỗi P2"))),
    }
    if dem("P3") >= 3 {
        tran.push((9.4, format!("{} lỗi P3", dem("P3"))));
    }
    tran
}

/// Đưa kết quả thô của MỘT giám khảo về dạng chuẩn: kiểm trích dẫn, áp trần, làm tròn xuống.
/// `gia_lap`: giám khảo là bộ đo máy móc, không phải Claude -> trần 8,0.
pub fn chuan_hoa_giam_khao(tho: &Value, vb: &VanBanCham, gia_lap: bool) -> BTreeMap<String, Value> {
    let mut ra = BTreeMap::new();
    for tc in &TIEU_CHI {
        let muc = tho["tieu_chi"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|x| x["ma"] == tc.ma);
        let Some(muc) = muc else {
            ra.insert(
                tc.ma.to_string(),
                json!({"ma": tc.ma, "diem_de_xuat": null, "diem": null, "bang_chung": [], "loi": [],
                    "ly_do_tran": ["giám khảo không chấm tiêu chí này"], "nhan_xet": ""}),
            );
            continue;
        };
        let bang_chung: Vec<Value> = muc["bang_chung"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|b| {
                let ok = b["trich_dan"]
                    .as_str()
                    .is_some_and(|t| vb.co(t, b["chuong"].as_str()));
                json!({"trich_dan": b["trich_dan"], "chuong": b["chuong"], "kiem_duoc": ok})
            })
            .collect();
        let mut loi: Vec<Value> = muc["loi"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|l| MUC_DO.contains(&l["muc_do"].as_str().unwrap_or("")))
            .map(|l| {
                let mut l = l.clone();
                let ok = l["trich_dan"]
                    .as_str()
                    .is_some_and(|t| vb.co(t, l["chuong"].as_str()));
                l["kiem_duoc"] = json!(ok);
                l["tieu_chi"] = json!(tc.ma);
                l
            })
            .collect();
        loi.sort_by_key(|l| hang_muc_do(l["muc_do"].as_str().unwrap_or("")));
        let de_xuat = muc["diem"].as_f64().filter(|d| d.is_finite());
        let mut ly_do: Vec<String> = vec![];
        // Đếm trích dẫn KHÁC NHAU (theo chương và câu đã chuẩn hóa): lặp lại một câu không thành hai bằng chứng.
        let so_bc = bang_chung
            .iter()
            .filter(|b| b["kiem_duoc"] == true)
            .map(|b| {
                (
                    b["chuong"].as_str().unwrap_or("").to_string(),
                    chuan_hoa_trich(b["trich_dan"].as_str().unwrap_or("")),
                )
            })
            .collect::<BTreeSet<_>>()
            .len();
        let bia = bang_chung.len() - so_bc;
        if bia > 0 {
            ly_do.push(format!(
                "{bia} trích dẫn không có trong văn bản, không được tính"
            ));
        }
        let loi_bia = loi.iter().filter(|l| l["kiem_duoc"] == false).count();
        if loi_bia > 0 {
            ly_do.push(format!(
                "{loi_bia} lỗi có trích dẫn không có trong văn bản, không dùng để hạ điểm"
            ));
        }
        let diem = de_xuat.map(|d| {
            let mut d = d.clamp(0.0, 10.0);
            let mut ap = |tran: f64, ly: String| {
                if d > tran {
                    d = tran;
                    ly_do.push(format!("{ly} → tối đa {tran}"));
                }
            };
            if so_bc == 0 {
                ap(7.0, "không có trích dẫn nào kiểm được trong văn bản".into());
            } else if so_bc < 2 {
                ap(
                    8.9,
                    "chỉ 1 trích dẫn kiểm được (cần 2 cho điểm 9 trở lên)".into(),
                );
            }
            for (tran, ly) in tran_theo_loi(&loi) {
                ap(tran, ly);
            }
            if gia_lap {
                ap(TRAN_GIA_LAP, "chế độ giả lập chỉ đo chỉ số máy móc".into());
            }
            tron_xuong(d)
        });
        ra.insert(
            tc.ma.to_string(),
            json!({"ma": tc.ma, "diem_de_xuat": de_xuat, "diem": diem, "bang_chung": bang_chung,
                "loi": loi, "ly_do_tran": ly_do, "nhan_xet": muc["nhan_xet"].as_str().unwrap_or("")}),
        );
    }
    ra
}

// ------------------------------------------------------------------ tổng hợp nhiều giám khảo

pub fn xep_loai(diem: f64) -> &'static str {
    match diem {
        d if d >= MUC_TIEU => "Xuất sắc (đạt mục tiêu 9,5–10)",
        d if d >= 9.0 => "Rất tốt, cần tinh chỉnh để đạt 9,5",
        d if d >= 8.0 => "Tốt, cần biên tập thêm",
        d if d >= 6.5 => "Trung bình, cần sửa nhiều",
        _ => "Yếu, cần viết lại",
    }
}

/// Gộp điểm đã chuẩn hóa của các giám khảo thành kết luận cuối.
/// `nguon_that`: mọi giám khảo là Claude và văn bản được chấm là bản thật (không phải giả lập).
pub fn tong_hop(giam_khao: &[(String, BTreeMap<String, Value>)], nguon_that: bool) -> Value {
    let mut tieu_chi = vec![];
    let mut co_p0 = false;
    let mut bat_dong = vec![];
    let mut bat_dong_ten = vec![];
    let (mut tong, mut tong_ts, mut thieu) = (0.0, 0u32, vec![]);
    for tc in &TIEU_CHI {
        let ds: Vec<(&String, &Value)> = giam_khao
            .iter()
            .filter_map(|(ten, m)| m.get(tc.ma).map(|v| (ten, v)))
            .collect();
        let diem: Vec<f64> = ds.iter().filter_map(|(_, v)| v["diem"].as_f64()).collect();
        let (cuoi, lech) = match diem.len() {
            0 => (None, None),
            1 => (Some(diem[0]), None),
            _ => {
                let min = diem.iter().copied().fold(f64::INFINITY, f64::min);
                let max = diem.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let tb = diem.iter().sum::<f64>() / diem.len() as f64;
                if max - min > LECH_TOI_DA {
                    bat_dong.push(tc.ma);
                    bat_dong_ten.push(tc.ten);
                    (Some(min), Some(tron_xuong(max - min)))
                } else {
                    (Some(tron_xuong(tb)), Some(tron_xuong(max - min)))
                }
            }
        };
        // Lỗi gộp từ mọi giám khảo, bỏ trùng theo (chương, trích dẫn, mô tả); trùng thì giữ mức nặng nhất.
        let mut vi_tri: BTreeMap<(String, String, String), usize> = BTreeMap::new();
        let mut loi: Vec<Value> = vec![];
        for (ten, v) in &ds {
            for l in v["loi"].as_array().into_iter().flatten() {
                let k = (
                    l["chuong"].as_str().unwrap_or("").to_string(),
                    chuan_hoa_trich(l["trich_dan"].as_str().unwrap_or("")),
                    chuan_hoa_trich(l["mo_ta"].as_str().unwrap_or("")),
                );
                let mut l = l.clone();
                l["giam_khao"] = json!(ten);
                match vi_tri.get(&k) {
                    Some(&i) => {
                        let nang = |x: &Value| hang_muc_do(x["muc_do"].as_str().unwrap_or(""));
                        if nang(&l) < nang(&loi[i]) {
                            loi[i] = l;
                        }
                    }
                    None => {
                        vi_tri.insert(k, loi.len());
                        loi.push(l);
                    }
                }
            }
        }
        loi.sort_by_key(|l| hang_muc_do(l["muc_do"].as_str().unwrap_or("")));
        co_p0 |= loi
            .iter()
            .any(|l| l["muc_do"] == "P0" && l["kiem_duoc"] != false);
        match cuoi {
            Some(d) => {
                tong += d * tc.trong_so as f64;
                tong_ts += tc.trong_so;
            }
            None => thieu.push(tc.ten),
        }
        tieu_chi.push(json!({"ma": tc.ma, "ten": tc.ten, "trong_so": tc.trong_so, "diem": cuoi,
            "do_lech_giam_khao": lech, "bat_dong": bat_dong.contains(&tc.ma),
            "theo_giam_khao": ds.iter().map(|(ten, v)| json!({"giam_khao": ten, "diem_de_xuat": v["diem_de_xuat"],
                "diem": v["diem"], "ly_do_tran": v["ly_do_tran"], "nhan_xet": v["nhan_xet"],
                "bang_chung": v["bang_chung"]})).collect::<Vec<_>>(),
            "loi": loi}));
    }
    let mut ly_do_tong = vec![];
    let diem_tong = if thieu.is_empty() && tong_ts > 0 {
        let mut d = tron_xuong(tong / tong_ts as f64);
        if co_p0 && d > 5.0 {
            d = 5.0;
            ly_do_tong.push("còn lỗi P0 → tổng tối đa 5,0".to_string());
        }
        Some(d)
    } else {
        None
    };
    let tham_khao = (tong_ts > 0).then(|| tron_xuong(tong / tong_ts as f64));
    let thap_nhat = tieu_chi
        .iter()
        .filter_map(|t| t["diem"].as_f64())
        .fold(f64::INFINITY, f64::min);
    let mut chua_dat = vec![];
    if !nguon_that {
        chua_dat.push("đang là giả lập hoặc có phần giả lập: chưa phải đánh giá thật".to_string());
    }
    match diem_tong {
        None => chua_dat.push(format!("chưa chấm được tiêu chí: {}", thieu.join(", "))),
        Some(d) if d < MUC_TIEU => chua_dat.push(format!("tổng {d} < {MUC_TIEU}")),
        _ => {}
    }
    if thap_nhat < SAN_MOI_TIEU_CHI {
        chua_dat.push(format!(
            "có tiêu chí dưới {SAN_MOI_TIEU_CHI} (thấp nhất {thap_nhat})"
        ));
    }
    if !bat_dong.is_empty() {
        chua_dat.push(format!(
            "giám khảo bất đồng ở: {} (cần người đọc lại)",
            bat_dong_ten.join(", ")
        ));
    }
    json!({"diem_tong": diem_tong, "diem_tham_khao": tham_khao,
        "xep_loai": diem_tong.map(xep_loai), "dat_muc_tieu": chua_dat.is_empty(), "ly_do_chua_dat": chua_dat,
        "ly_do_tran_tong": ly_do_tong, "muc_tieu": MUC_TIEU, "nguon_that": nguon_that,
        "so_giam_khao": giam_khao.len(), "tieu_chi": tieu_chi, "ke_hoach_nang_diem": ke_hoach(&tieu_chi)})
}

/// Việc cần làm để lên 9,5: tiêu chí chưa đạt, xếp theo trọng số × khoảng cách, kèm đề xuất sửa cụ thể.
fn ke_hoach(tieu_chi: &[Value]) -> Vec<Value> {
    let mut ds: Vec<(f64, &Value)> = tieu_chi
        .iter()
        .filter(|t| t["diem"].as_f64().is_none_or(|d| d < MUC_TIEU))
        .map(|t| {
            let d = t["diem"].as_f64().unwrap_or(0.0);
            (t["trong_so"].as_f64().unwrap_or(0.0) * (MUC_TIEU - d), t)
        })
        .collect();
    ds.sort_by(|a, b| b.0.total_cmp(&a.0));
    ds.into_iter()
        .map(|(uu_tien, t)| {
            let viec: Vec<Value> = t["loi"]
                .as_array()
                .into_iter()
                .flatten()
                .take(5)
                .map(|l| json!({"muc_do": l["muc_do"], "chuong": l["chuong"], "trich_dan": l["trich_dan"],
                    "van_de": l["mo_ta"], "sua": l["de_xuat_sua"]}))
                .collect();
            json!({"tieu_chi": t["ma"], "ten": t["ten"], "diem": t["diem"], "can_them": t["diem"].as_f64().map(|d| tron_xuong(MUC_TIEU - d)),
                "do_uu_tien": tron_xuong(uu_tien), "viec": viec})
        })
        .collect()
}

/// So sánh bản biên tập với bản gốc: tiêu chí nào tăng, tiêu chí nào TỤT (không được chấp nhận im lặng).
pub fn so_sanh(goc: &Value, moi: &Value) -> Value {
    let lay = |v: &Value, ma: &str| {
        v["tieu_chi"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["ma"] == ma)
            .and_then(|t| t["diem"].as_f64())
    };
    let mut tung = vec![];
    let mut tut = vec![];
    for tc in &TIEU_CHI {
        if let (Some(a), Some(b)) = (lay(goc, tc.ma), lay(moi, tc.ma)) {
            let d = ((b - a) * 10.0).round() / 10.0;
            tung.push(json!({"ma": tc.ma, "ten": tc.ten, "goc": a, "bien_tap": b, "chenh": d}));
            if d < 0.0 {
                tut.push(tc.ten);
            }
        }
    }
    json!({"tong_goc": goc["diem_tong"], "tong_bien_tap": moi["diem_tong"], "tieu_chi": tung, "tieu_chi_tut": tut})
}

// ------------------------------------------------------------------ bộ đo máy móc (giả lập, 0 đồng)

/// Bỏ dấu tiếng Việt để so tên viết khác dấu.
pub fn bo_dau(s: &str) -> String {
    s.nfd()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'đ' => 'd',
            'Đ' => 'D',
            _ => c,
        })
        .collect()
}

fn tach_cau(van_ban: &str) -> Vec<&str> {
    van_ban
        .split_inclusive(['.', '!', '?', '…', '\n'])
        .map(str::trim)
        .filter(|c| c.chars().any(char::is_alphabetic))
        .collect()
}

fn dau(s: &str, n: usize) -> String {
    s.chars().take(n).collect::<String>().trim().to_string()
}

/// Lỗi đo được bằng máy, mỗi lỗi kèm trích dẫn có thật. `ten_rieng`: tên riêng đếm được trong lô.
pub fn phat_hien_may(chuong: &[(String, String)], ten_rieng: &BTreeMap<String, u64>) -> Vec<Value> {
    let mut ra = vec![];
    let them = |ra: &mut Vec<Value>,
                cg: &str,
                tc: &str,
                md: &str,
                ch: &str,
                trich: String,
                mo_ta: String,
                sua: &str| {
        ra.push(
            json!({"chuyen_gia": cg, "tieu_chi": tc, "muc_do": md, "loai": tc, "chuong": ch,
            "trich_dan": trich, "mo_ta": mo_ta, "de_xuat_sua": sua, "nguon": "do_may"}),
        );
    };
    for (ten, vb) in chuong {
        let cau = tach_cau(vb);
        let mut thay = BTreeSet::new();
        let (mut lap, mut dai) = (0, 0);
        for c in &cau {
            let n = c.chars().count();
            if n >= 25 && !thay.insert(chuan_hoa_trich(c)) && lap < 5 {
                lap += 1;
                them(
                    &mut ra,
                    "van_hoc",
                    "van_phong",
                    "P2",
                    ten,
                    dau(c, 120),
                    "câu lặp lại nguyên văn trong cùng chương".into(),
                    "bỏ câu lặp hoặc viết lại cho khác",
                );
            }
            let tu = c.split_whitespace().count();
            if tu > 80 && dai < 5 {
                dai += 1;
                them(
                    &mut ra,
                    "van_hoc",
                    "van_phong",
                    "P3",
                    ten,
                    dau(c, 100),
                    format!("câu dài {tu} từ, khó đọc và khó lồng tiếng"),
                    "tách thành 2-3 câu ngắn",
                );
            }
        }
        let mut ngoac = 0;
        for doan in vb.split('\n').map(str::trim).filter(|d| !d.is_empty()) {
            let mo = doan.matches('“').count();
            let dong = doan.matches('”').count();
            let thang = doan.matches('"').count();
            if (mo != dong || thang % 2 == 1) && ngoac < 5 {
                ngoac += 1;
                them(
                    &mut ra,
                    "doi_thoai",
                    "doi_thoai",
                    "P2",
                    ten,
                    dau(doan, 80),
                    "ngoặc kép của lời thoại không đóng/mở đủ".into(),
                    "đóng mở ngoặc kép cho đúng lời thoại",
                );
            }
        }
    }
    // Tên giống nhau khi bỏ dấu nhưng viết khác: dấu hiệu sai chính tả tên nhân vật.
    let mut nhom: BTreeMap<String, Vec<(&String, u64)>> = BTreeMap::new();
    for (t, n) in ten_rieng {
        nhom.entry(bo_dau(t).to_lowercase())
            .or_default()
            .push((t, *n));
    }
    for ds in nhom.values().filter(|d| d.len() > 1) {
        let mut ds = ds.clone();
        ds.sort_by_key(|b| std::cmp::Reverse(b.1));
        let chinh = ds[0].0;
        for (t, n) in &ds[1..] {
            let ch = chuong
                .iter()
                .find(|(_, v)| v.contains(t.as_str()))
                .map(|(c, _)| c.as_str())
                .unwrap_or("");
            them(
                &mut ra,
                "logic",
                "nhat_quan",
                "P2",
                ch,
                (*t).clone(),
                format!("tên \"{t}\" ({n} lần) khác cách viết \"{chinh}\""),
                "thống nhất một cách viết tên",
            );
        }
    }
    // Chương ngắn bất thường so với các chương khác của lô.
    if chuong.len() >= 3 {
        let mut dai: Vec<usize> = chuong.iter().map(|(_, v)| v.chars().count()).collect();
        dai.sort_unstable();
        let giua = dai[dai.len() / 2];
        for (ten, vb) in chuong {
            if vb.chars().count() * 10 < giua * 3 {
                them(
                    &mut ra,
                    "bien_kich",
                    "nhip_do",
                    "P3",
                    ten,
                    dau(vb, 60),
                    format!(
                        "chương ngắn bất thường ({} ký tự, giữa lô {giua})",
                        vb.chars().count()
                    ),
                    "xem lại có thiếu nội dung khi nhập hoặc nên gộp với chương kế",
                );
            }
        }
    }
    ra
}

/// Chỉ số đo được (không chấm điểm): độ dài câu, tỉ lệ thoại, độ đa dạng từ.
pub fn chi_so(chuong: &[(String, String)]) -> Value {
    let vb: String = chuong
        .iter()
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let cau = tach_cau(&vb);
    let tu: Vec<String> = vb
        .split_whitespace()
        .take(20_000)
        .map(|t| t.to_lowercase())
        .collect();
    let doan: Vec<&str> = vb
        .split('\n')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .collect();
    let thoai = doan
        .iter()
        .filter(|d| d.starts_with(['“', '"', '-', '—', '–']))
        .count();
    let khac: BTreeSet<&String> = tu.iter().collect();
    json!({"so_ky_tu": vb.chars().count(), "so_cau": cau.len(),
        "tu_moi_cau": if cau.is_empty() { 0.0 } else { tron_xuong(vb.split_whitespace().count() as f64 / cau.len() as f64) },
        "ty_le_doan_thoai": if doan.is_empty() { 0.0 } else { tron_xuong(thoai as f64 * 100.0 / doan.len() as f64) / 100.0 },
        "do_da_dang_tu": if tu.is_empty() { 0.0 } else { tron_xuong(khac.len() as f64 * 100.0 / tu.len() as f64) / 100.0 }})
}

/// Giám khảo máy (giả lập): chỉ chấm 3 tiêu chí đo được (văn phong, đối thoại, nhất quán), các tiêu chí
/// cần đọc hiểu để trống. Kết quả cùng định dạng giám khảo Claude để đi chung một đường chuẩn hóa.
pub fn giam_khao_may(chuong: &[(String, String)], phat_hien: &[Value]) -> Value {
    let do_duoc = ["van_phong", "doi_thoai", "nhat_quan"];
    let bang_chung: Vec<Value> = chuong
        .iter()
        .filter_map(|(ten, vb)| {
            tach_cau(vb)
                .into_iter()
                .find(|c| c.chars().count() >= 8)
                .map(|c| json!({"trich_dan": dau(c, 80), "chuong": ten}))
        })
        .take(2)
        .collect();
    let tc: Vec<Value> = TIEU_CHI
        .iter()
        .map(|t| {
            if !do_duoc.contains(&t.ma) {
                return json!({"ma": t.ma, "diem": null, "nhan_xet": "cần Claude đọc hiểu để chấm", "bang_chung": [], "loi": []});
            }
            let loi: Vec<Value> = phat_hien
                .iter()
                .filter(|p| p["tieu_chi"] == t.ma)
                .cloned()
                .collect();
            let tru: f64 = loi
                .iter()
                .map(|l| match l["muc_do"].as_str() {
                    Some("P0") => 4.0,
                    Some("P1") => 1.5,
                    Some("P2") => 0.7,
                    _ => 0.2,
                })
                .sum();
            json!({"ma": t.ma, "diem": (10.0 - tru).max(0.0), "nhan_xet": format!("đo máy: {} lỗi", loi.len()),
                "bang_chung": bang_chung, "loi": loi})
        })
        .collect();
    json!({"tieu_chi": tc, "nhan_xet_chung": "Giả lập: chỉ đo chỉ số máy móc, không đánh giá văn chương."})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trong_so_cong_lai_100() {
        assert_eq!(TIEU_CHI.iter().map(|t| t.trong_so).sum::<u32>(), 100);
        let ma: BTreeSet<_> = TIEU_CHI.iter().map(|t| t.ma).collect();
        assert_eq!(ma.len(), TIEU_CHI.len());
    }

    #[test]
    fn trich_dan_phai_co_that() {
        let vb = chuan_hoa_trich("Tô Bình mở cửa hàng.\n“Chào   mừng quý khách!” — cậu nói…");
        assert!(kiem_trich("\"Chào mừng quý khách!\"", &vb));
        assert!(kiem_trich("Tô Bình mở ... quý khách", &vb));
        assert!(kiem_trich("- cậu nói...", &vb));
        assert!(!kiem_trich("Tô Bình đóng cửa hàng", &vb), "trích bịa");
        assert!(!kiem_trich("quý khách ... Tô Bình", &vb), "sai thứ tự");
        assert!(!kiem_trich("Tô", &vb), "quá ngắn");
        assert!(!kiem_trich("...", &vb));
    }

    fn tc_tho(ma: &str, diem: f64, bc: &[&str], loi: &[&str]) -> Value {
        json!({"ma": ma, "diem": diem, "nhan_xet": "x",
            "bang_chung": bc.iter().map(|t| json!({"trich_dan": t, "chuong": "c1"})).collect::<Vec<_>>(),
            "loi": loi.iter().map(|m| json!({"muc_do": m, "chuong": "c1", "trich_dan": "Tô Bình mở cửa", "mo_ta": format!("lỗi {m}"), "de_xuat_sua": "sửa"})).collect::<Vec<_>>()})
    }

    fn vb() -> VanBanCham {
        VanBanCham::moi(&[(
            "c1".to_string(),
            "Tô Bình mở cửa hàng. Trời mưa rất to. Con mèo kêu meo meo.".to_string(),
        )])
    }

    fn tho_du(diem: f64) -> Value {
        json!({"tieu_chi": TIEU_CHI.iter().map(|t| tc_tho(t.ma, diem, &["Trời mưa rất to", "Con mèo kêu"], &[])).collect::<Vec<_>>()})
    }

    #[test]
    fn diem_khong_bao_gio_duoc_nang() {
        let mut t = tho_du(9.9);
        t["tieu_chi"][0] = tc_tho(
            "cot_truyen",
            9.9,
            &["câu bịa không có", "Trời mưa rất to"],
            &[],
        );
        t["tieu_chi"][1] = tc_tho("cau_truc", 9.9, &["bịa 1", "bịa 2"], &[]);
        t["tieu_chi"][2] = tc_tho("nhip_do", 9.9, &["Trời mưa rất to", "Con mèo kêu"], &["P1"]);
        t["tieu_chi"][3] = tc_tho(
            "logic",
            9.9,
            &["Trời mưa rất to", "Con mèo kêu"],
            &["P2", "P2"],
        );
        t["tieu_chi"][4] = tc_tho("nhan_vat", 15.0, &["Trời mưa rất to", "Con mèo kêu"], &[]);
        let c = chuan_hoa_giam_khao(&t, &vb(), false);
        assert_eq!(c["cot_truyen"]["diem"], 8.9, "1 trích dẫn thật");
        assert_eq!(c["cau_truc"]["diem"], 7.0, "0 trích dẫn thật");
        assert_eq!(c["nhip_do"]["diem"], 7.0);
        assert_eq!(c["logic"]["diem"], 8.5);
        assert_eq!(c["nhan_vat"]["diem"], 10.0, "kẹp về 10");
        assert_eq!(c["cam_xuc"]["diem"], 9.9);
        for v in c.values() {
            assert!(v["diem"].as_f64().unwrap() <= v["diem_de_xuat"].as_f64().unwrap());
        }
        // Giả lập: trần 8,0.
        let g = chuan_hoa_giam_khao(&tho_du(9.9), &vb(), true);
        assert!(g.values().all(|v| v["diem"] == 8.0));
    }

    #[test]
    fn hai_giam_khao_lech_lay_diem_thap() {
        let a = chuan_hoa_giam_khao(&tho_du(9.8), &vb(), false);
        let mut tb = tho_du(9.6);
        tb["tieu_chi"][0]["diem"] = json!(7.5);
        let b = chuan_hoa_giam_khao(&tb, &vb(), false);
        let k = tong_hop(&[("a".into(), a.clone()), ("b".into(), b)], true);
        assert_eq!(k["tieu_chi"][0]["diem"], 7.5, "lệch 2,3 -> lấy thấp");
        assert_eq!(k["tieu_chi"][0]["bat_dong"], true);
        assert_eq!(k["tieu_chi"][1]["diem"], 9.7, "trung bình làm tròn xuống");
        assert_eq!(k["dat_muc_tieu"], false);
        assert_eq!(k["ke_hoach_nang_diem"][0]["tieu_chi"], "cot_truyen");
        // Cả hai đều 9,8 có bằng chứng thật và không lỗi: đạt.
        let k = tong_hop(&[("a".into(), a.clone()), ("b".into(), a.clone())], true);
        assert_eq!(k["diem_tong"], 9.8);
        assert_eq!(k["dat_muc_tieu"], true, "{k}");
        // Cùng điểm nhưng nguồn không thật: không bao giờ "đạt".
        let k = tong_hop(&[("a".into(), a)], false);
        assert_eq!(k["dat_muc_tieu"], false);
    }

    #[test]
    fn loi_p0_keo_tong() {
        let mut t = tho_du(9.8);
        t["tieu_chi"][3] = tc_tho("logic", 9.8, &["Trời mưa rất to", "Con mèo kêu"], &["P0"]);
        let k = tong_hop(&[("a".into(), chuan_hoa_giam_khao(&t, &vb(), false))], true);
        assert_eq!(k["diem_tong"], 5.0);
        assert_eq!(k["xep_loai"], "Yếu, cần viết lại");
    }

    #[test]
    fn loi_trich_bia_khong_ha_diem() {
        let mut t = tho_du(9.8);
        let mut l = tc_tho("logic", 9.8, &["Trời mưa rất to", "Con mèo kêu"], &["P0"]);
        l["loi"][0]["trich_dan"] = json!("câu này không hề có trong truyện");
        t["tieu_chi"][3] = l;
        let c = chuan_hoa_giam_khao(&t, &vb(), false);
        assert_eq!(c["logic"]["diem"], 9.8, "{}", c["logic"]);
        assert_eq!(c["logic"]["loi"][0]["kiem_duoc"], false);
        let k = tong_hop(&[("a".into(), c)], true);
        assert_eq!(k["diem_tong"], 9.8, "P0 bịa không kéo tổng về 5");
    }

    #[test]
    fn loi_trung_giu_muc_nang_nhat() {
        let mut a = tho_du(9.8);
        a["tieu_chi"][3] = tc_tho("logic", 9.8, &["Trời mưa rất to", "Con mèo kêu"], &["P2"]);
        let mut b = tho_du(9.8);
        b["tieu_chi"][3] = tc_tho("logic", 9.8, &["Trời mưa rất to", "Con mèo kêu"], &["P2"]);
        b["tieu_chi"][3]["loi"][0]["muc_do"] = json!("P0");
        b["tieu_chi"][3]["loi"][0]["mo_ta"] = json!("lỗi P2");
        let k = tong_hop(
            &[
                ("a".into(), chuan_hoa_giam_khao(&a, &vb(), false)),
                ("b".into(), chuan_hoa_giam_khao(&b, &vb(), false)),
            ],
            true,
        );
        assert_eq!(
            k["diem_tong"], 5.0,
            "P0 của giám khảo thứ hai không bị bỏ khi gộp trùng"
        );
    }

    #[test]
    fn trich_lap_hay_vun_khong_duoc_tinh() {
        let v = chuan_hoa_trich("Tô Bình mở cửa hàng. Trời mưa rất to. Con mèo kêu meo meo.");
        assert!(kiem_trich("Tô Bình mở...Con mèo kêu", &v));
        assert!(!kiem_trich("T...ô...B...ì", &v), "mảnh quá ngắn không tính");
        let mut t = tho_du(9.8);
        t["tieu_chi"][0] = tc_tho(
            "cot_truyen",
            9.8,
            &["Trời mưa rất to", "Trời mưa  rất to"],
            &[],
        );
        let c = chuan_hoa_giam_khao(&t, &vb(), false);
        assert_eq!(
            c["cot_truyen"]["diem"], 8.9,
            "một câu lặp lại chỉ là 1 bằng chứng"
        );
    }

    #[test]
    fn trich_phai_o_dung_chuong_da_neu() {
        let v = VanBanCham::moi(&[
            ("c1".to_string(), "Tô Bình mở cửa hàng.".to_string()),
            ("c2".to_string(), "Con mèo kêu meo meo.".to_string()),
        ]);
        assert!(v.co("Con mèo kêu", Some("c2")));
        assert!(
            !v.co("Con mèo kêu", Some("c1")),
            "câu của c2 không được tính cho c1"
        );
        assert!(v.co("Con mèo kêu", None));
        assert!(v.co("Con mèo kêu", Some("chương lạ")));
    }

    #[test]
    fn may_tim_loi_co_trich_that() {
        let ch = vec![
            ("c1".to_string(), "Tô Bình đi chợ sáng sớm cùng em gái. Tô Bình đi chợ sáng sớm cùng em gái.\n“Chào em, cậu nói.\nTô Bính gật đầu.".to_string()),
        ];
        let mut ten = BTreeMap::new();
        ten.insert("Tô Bình".to_string(), 5);
        ten.insert("Tô Bính".to_string(), 1);
        let ph = phat_hien_may(&ch, &ten);
        let loai: Vec<&str> = ph.iter().map(|p| p["tieu_chi"].as_str().unwrap()).collect();
        assert!(
            loai.contains(&"van_phong")
                && loai.contains(&"doi_thoai")
                && loai.contains(&"nhat_quan"),
            "{ph:?}"
        );
        let v = VanBanCham::moi(&ch);
        assert!(
            ph.iter()
                .all(|p| v.co(p["trich_dan"].as_str().unwrap(), Some("c1"))),
            "{ph:?}"
        );
        let g = giam_khao_may(&ch, &ph);
        let c = chuan_hoa_giam_khao(&g, &v, true);
        assert!(c["cot_truyen"]["diem"].is_null());
        assert!(c["van_phong"]["diem"].as_f64().unwrap() <= 8.0);
        let k = tong_hop(&[("may".into(), c)], false);
        assert!(k["diem_tong"].is_null() && k["diem_tham_khao"].is_number());
        assert_eq!(k["dat_muc_tieu"], false);
        assert_eq!(bo_dau("Tô Bính Đạt"), "To Binh Dat");
    }
}
