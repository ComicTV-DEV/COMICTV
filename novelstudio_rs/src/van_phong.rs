//! Style DNA văn học và kiểm độ lệch văn phong (0 đồng, đo bằng máy).
//!
//! Trước khi viết lại, đo "dấu vân tay" văn phong của BẢN GỐC: nhịp câu, nhịp đoạn, tỷ lệ thoại, dấu câu,
//! mật độ từ nhấn mạnh, giải thích cảm xúc, cụm sáo rỗng kiểu AI, lặp cấu trúc mở câu, và GIỌNG từng
//! nhân vật (cách xưng hô, độ dài câu thoại, tỷ lệ câu hỏi/cảm thán).
//!
//! Sau khi viết lại, so bản mới với DNA gốc. Điểm cốt lõi: so TƯƠNG ĐỐI với bản gốc, không phạt tuyệt
//! đối - truyện dịch tiên hiệp vốn có "khóe miệng cong lên", "hít sâu một hơi"; chỉ báo khi bản viết lại
//! dùng NHIỀU HƠN hẳn bản gốc (dấu hiệu văn AI chèn vào), hoặc làm mất tên riêng, đổi xưng hô của nhân vật.
//! Mỗi phát hiện có bằng chứng (câu trích nguyên văn trong bản mới) và cách sửa.
//!
//! Đây là lớp máy. Biên tập văn học và phê bình độc lập (hai giám khảo Claude của hội đồng) đọc hiểu
//! phần máy không đo được; máy không thay họ, và họ không được bỏ qua lỗi máy đã có bằng chứng.

use crate::cham_diem::bo_dau;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Cụm hay gặp trong văn AI tiếng Việt (mô tả cảm xúc bằng lời, câu triết lý chung chung, ẩn dụ mòn).
/// So theo tần suất tương đối với bản gốc, không cấm tuyệt đối.
pub const KHUON_MAU_AI: [&str; 32] = [
    "không khỏi",
    "một cảm giác",
    "cảm giác như",
    "như thể",
    "dường như",
    "không thể không",
    "trong lòng dâng lên",
    "dâng trào",
    "thời gian như ngừng trôi",
    "tim đập thình thịch",
    "một tia",
    "ánh mắt phức tạp",
    "khẽ thở dài",
    "hít một hơi thật sâu",
    "không biết từ lúc nào",
    "đâu đó",
    "sâu thẳm",
    "tâm hồn",
    "bầu không khí",
    "căng như dây đàn",
    "một khoảng lặng",
    "im lặng bao trùm",
    "thì thầm",
    "nhẹ nhàng",
    "ấm áp",
    "lan tỏa",
    "chính là",
    "có lẽ",
    "cuộc đời",
    "đôi khi",
    "không chỉ",
    "mà còn",
];

/// Từ nhấn mạnh / tính từ cường điệu (dấu hiệu "lạm dụng mỹ từ" khi tăng mạnh so với bản gốc).
pub const NHAN_MANH: [&str; 14] = [
    "rất",
    "vô cùng",
    "cực kỳ",
    "hết sức",
    "thật sự",
    "tuyệt đối",
    "hoàn toàn",
    "tràn ngập",
    "đầy ắp",
    "lung linh",
    "rực rỡ",
    "tuyệt đẹp",
    "kinh khủng",
    "mãnh liệt",
];

/// Giải thích cảm xúc thay vì cho thấy (tell, not show).
pub const GIAI_THICH_CAM_XUC: [&str; 9] = [
    "cảm thấy",
    "cảm nhận",
    "trong lòng",
    "nỗi buồn",
    "niềm vui",
    "sự tức giận",
    "nỗi sợ",
    "vô cùng hạnh phúc",
    "đau khổ",
];

/// Đại từ xưng hô (1-2 âm tiết) để nhận giọng nhân vật.
pub const XUNG_HO: [&str; 30] = [
    "ta",
    "ngươi",
    "tôi",
    "tao",
    "mày",
    "cậu",
    "tớ",
    "anh",
    "em",
    "chị",
    "ông",
    "bà",
    "lão",
    "ngài",
    "nàng",
    "hắn",
    "mình",
    "con",
    "cha",
    "mẹ",
    "huynh",
    "đệ",
    "tỷ",
    "muội",
    "sư phụ",
    "bản tọa",
    "bổn tọa",
    "tiểu tử",
    "các ngươi",
    "chúng ta",
];

pub(crate) fn tach_cau(vb: &str) -> Vec<&str> {
    vb.split_inclusive(['.', '!', '?', '…', '\n'])
        .map(str::trim)
        .filter(|c| c.chars().any(char::is_alphabetic))
        .collect()
}

fn doan(vb: &str) -> Vec<&str> {
    vb.split('\n')
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .collect()
}

/// Tách từ (âm tiết) chữ thường, bỏ dấu câu.
pub(crate) fn tu(vb: &str) -> Vec<String> {
    vb.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Đếm số lần cụm (1-3 âm tiết) xuất hiện trọn âm tiết trong danh sách âm tiết.
fn dem_cum(am_tiet: &[String], cum: &str) -> usize {
    let c: Vec<&str> = cum.split(' ').collect();
    if c.is_empty() || am_tiet.len() < c.len() {
        return 0;
    }
    am_tiet
        .windows(c.len())
        .filter(|w| w.iter().zip(&c).all(|(a, b)| a == b))
        .count()
}

fn moi_nghin(n: usize, tong: usize) -> f64 {
    if tong == 0 {
        0.0
    } else {
        (n as f64 * 1000.0 / tong as f64 * 100.0).round() / 100.0
    }
}

fn tron(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn la_thoai(d: &str) -> bool {
    d.starts_with(['“', '"', '-', '—', '–', '「'])
}

/// Phần trong ngoặc kép (lời thoại) và phần ngoài (lời dẫn) của một đoạn.
fn tach_thoai(d: &str) -> (String, String) {
    let (mut trong, mut ngoai) = (String::new(), String::new());
    let mut mo = false;
    for c in d.chars() {
        match c {
            '“' | '”' | '"' | '「' | '」' => {
                mo = !matches!(c, '”' | '」') && !(mo && c == '"');
                trong.push(' ');
            }
            _ if mo => trong.push(c),
            _ => ngoai.push(c),
        }
    }
    // Thoại kiểu gạch đầu dòng: cả đoạn là lời nói, phần sau dấu phẩy cuối có thể là lời dẫn.
    if trong.trim().is_empty() && d.starts_with(['-', '—', '–']) {
        return (
            d.trim_start_matches(['-', '—', '–', ' ']).to_string(),
            String::new(),
        );
    }
    (trong, ngoai)
}

/// Đo giọng từng nhân vật: gán câu thoại cho tên riêng xuất hiện ở lời dẫn cùng đoạn (hoặc đoạn trước).
fn giong_nhan_vat(vb: &str, ten: &[String]) -> BTreeMap<String, Value> {
    #[derive(Default)]
    struct G {
        cau: usize,
        ky_tu: usize,
        hoi: usize,
        than: usize,
        xung_ho: BTreeMap<String, usize>,
    }
    let mut g: BTreeMap<String, G> = BTreeMap::new();
    let mut ten_truoc: Option<String> = None;
    for d in doan(vb) {
        let tim = |s: &str| ten.iter().find(|t| s.contains(t.as_str())).cloned();
        if !la_thoai(d) && !d.contains('“') {
            ten_truoc = tim(d);
            continue;
        }
        let (trong, ngoai) = tach_thoai(d);
        let Some(nguoi) = tim(&ngoai).or_else(|| ten_truoc.clone()) else {
            continue;
        };
        let x = g.entry(nguoi).or_default();
        x.cau += 1;
        x.ky_tu += trong.trim().chars().count();
        x.hoi += trong.matches('?').count().min(1);
        x.than += trong.matches('!').count().min(1);
        let am = tu(&trong);
        for xh in XUNG_HO {
            let n = dem_cum(&am, xh);
            if n > 0 {
                *x.xung_ho.entry(xh.to_string()).or_default() += n;
            }
        }
    }
    g.into_iter()
        .filter(|(_, x)| x.cau > 0)
        .map(|(t, x)| {
            let mut xh: Vec<(String, usize)> = x.xung_ho.into_iter().collect();
            xh.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            (
                t,
                json!({"so_cau_thoai": x.cau, "ky_tu_moi_cau": tron(x.ky_tu as f64 / x.cau as f64),
                "ty_le_hoi": tron(x.hoi as f64 / x.cau as f64), "ty_le_cam_than": tron(x.than as f64 / x.cau as f64),
                "xung_ho": xh.into_iter().take(4).map(|(k, n)| json!({"tu": k, "so_lan": n})).collect::<Vec<_>>()}),
            )
        })
        .collect()
}

/// Style DNA của một văn bản. `ten`: tên riêng nhân vật (để đo giọng), thường lấy từ Visual Bible hoặc
/// bộ đếm tên riêng.
pub fn style_dna(vb: &str, ten: &[String]) -> Value {
    let cau = tach_cau(vb);
    let ds_doan = doan(vb);
    let am = tu(vb);
    let n = am.len();
    let mut dai: Vec<usize> = cau.iter().map(|c| tu(c).len()).collect();
    dai.sort_unstable();
    let tb = if dai.is_empty() {
        0.0
    } else {
        dai.iter().sum::<usize>() as f64 / dai.len() as f64
    };
    let do_lech = if dai.is_empty() {
        0.0
    } else {
        (dai.iter().map(|&d| (d as f64 - tb).powi(2)).sum::<f64>() / dai.len() as f64).sqrt()
    };
    let p = |q: f64| {
        dai.get(((dai.len() as f64 - 1.0) * q).round() as usize)
            .copied()
            .unwrap_or(0)
    };
    // Lặp cấu trúc: hai câu liền nhau mở đầu bằng cùng 2 âm tiết.
    let mo: Vec<String> = cau
        .iter()
        .map(|c| tu(c).into_iter().take(2).collect::<Vec<_>>().join(" "))
        .collect();
    let lap_mo = mo
        .windows(2)
        .filter(|w| !w[0].is_empty() && w[0] == w[1])
        .count();
    let mut dem_mo: BTreeMap<&str, usize> = BTreeMap::new();
    for m in &mo {
        if let Some(t) = m.split(' ').next().filter(|t| !t.is_empty()) {
            *dem_mo.entry(t).or_default() += 1;
        }
    }
    let mut top_mo: Vec<(&str, usize)> = dem_mo.into_iter().collect();
    top_mo.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    let khuon: BTreeMap<&str, f64> = KHUON_MAU_AI
        .iter()
        .map(|k| (*k, moi_nghin(dem_cum(&am, k), n)))
        .filter(|(_, v)| *v > 0.0)
        .collect();
    let dem_ds = |ds: &[&str]| ds.iter().map(|k| dem_cum(&am, k)).sum::<usize>();
    let dau = |c: char| moi_nghin(vb.matches(c).count(), n);
    json!({
        "so_am_tiet": n, "so_cau": cau.len(), "so_doan": ds_doan.len(),
        "nhip_cau": {"tu_moi_cau": tron(tb), "trung_vi": p(0.5), "p90": p(0.9), "do_lech_chuan": tron(do_lech),
            "ty_le_cau_ngan": tron(dai.iter().filter(|&&d| d <= 6).count() as f64 / dai.len().max(1) as f64),
            "ty_le_cau_dai": tron(dai.iter().filter(|&&d| d >= 35).count() as f64 / dai.len().max(1) as f64)},
        "tu_moi_doan": tron(n as f64 / ds_doan.len().max(1) as f64),
        "ty_le_doan_thoai": tron(ds_doan.iter().filter(|d| la_thoai(d)).count() as f64 / ds_doan.len().max(1) as f64),
        "dau_cau_moi_nghin_tu": {"cham_than": dau('!'), "hoi": dau('?'), "ba_cham": tron(dau('…') + moi_nghin(vb.matches("...").count(), n)),
            "phay": dau(','), "cham_phay": dau(';'), "gach": tron(dau('—') + dau('–'))},
        "mo_cau_nhieu_nhat": top_mo.into_iter().take(6).map(|(t, c)| json!({"tu": t, "so_lan": c})).collect::<Vec<_>>(),
        "lap_mo_cau_moi_tram_cau": tron(lap_mo as f64 * 100.0 / cau.len().max(1) as f64),
        "nhan_manh_moi_nghin_tu": moi_nghin(dem_ds(&NHAN_MANH), n),
        "giai_thich_cam_xuc_moi_nghin_tu": moi_nghin(dem_ds(&GIAI_THICH_CAM_XUC), n),
        "khuon_mau_ai_moi_nghin_tu": khuon,
        "giong_nhan_vat": giong_nhan_vat(vb, ten),
    })
}

/// Bản tóm tắt ngắn (để đưa vào prompt người viết lại): giữ dưới ~3.000 ký tự.
pub fn tom_tat_cho_prompt(dna: &Value) -> String {
    let mut giong = String::new();
    for (t, g) in dna["giong_nhan_vat"]
        .as_object()
        .into_iter()
        .flatten()
        .take(8)
    {
        let xh: Vec<&str> = g["xung_ho"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x["tu"].as_str())
            .collect();
        giong.push_str(&format!(
            "\n- {t}: {} câu thoại, ~{} ký tự/câu, xưng hô {:?}, hỏi {}, cảm thán {}",
            g["so_cau_thoai"], g["ky_tu_moi_cau"], xh, g["ty_le_hoi"], g["ty_le_cam_than"]
        ));
    }
    let s = format!(
        "Style DNA bản gốc (đo bằng máy): câu trung bình {} âm tiết (trung vị {}, p90 {}), câu ngắn {}, đoạn ~{} âm tiết, \
         tỷ lệ đoạn thoại {}, dấu câu/1000 từ {}, từ nhấn mạnh {}/1000 từ, giải thích cảm xúc {}/1000 từ.\nGiọng nhân vật:{}",
        dna["nhip_cau"]["tu_moi_cau"],
        dna["nhip_cau"]["trung_vi"],
        dna["nhip_cau"]["p90"],
        dna["nhip_cau"]["ty_le_cau_ngan"],
        dna["tu_moi_doan"],
        dna["ty_le_doan_thoai"],
        dna["dau_cau_moi_nghin_tu"],
        dna["nhan_manh_moi_nghin_tu"],
        dna["giai_thich_cam_xuc_moi_nghin_tu"],
        if giong.is_empty() {
            " (chưa đo được)".to_string()
        } else {
            giong
        }
    );
    s.chars().take(3000).collect()
}

/// Luật văn phong cho người viết lại (nối vào system prompt).
pub const LUAT_VIET: &str = "Luật văn phong: giữ giọng kể, nhịp câu, tỷ lệ thoại và cách xưng hô của từng nhân vật như Style DNA bản gốc; \
không dùng văn AI đại trà (câu khuôn mẫu, mở câu lặp cùng cấu trúc, liệt kê ba tính từ, câu triết lý chung chung, ẩn dụ mòn); \
không lạm dụng mỹ từ, tính từ, từ nhấn mạnh; không giải thích cảm xúc bằng lời (\"cảm thấy\", \"trong lòng dâng lên\") mà cho thấy qua hành động, cử chỉ, lời nói, chi tiết; \
ưu tiên hành động, tâm lý, xung đột, đối thoại tự nhiên; mỗi nhân vật nói bằng giọng riêng; \
không đổi tinh thần, cốt truyện, tên riêng, bản sắc tác phẩm; mỗi thay đổi trong thay_doi phải có lý do cụ thể.";

/// Câu trong văn bản có chứa cụm (làm bằng chứng). Tối đa `n` câu, mỗi câu tối đa 160 ký tự.
fn cau_chua(vb: &str, cum: &str, n: usize) -> Vec<String> {
    let c: Vec<&str> = cum.split(' ').collect();
    tach_cau(vb)
        .into_iter()
        .filter(|s| {
            let am = tu(s);
            am.windows(c.len())
                .any(|w| w.iter().zip(&c).all(|(a, b)| a == b))
        })
        .take(n)
        .map(|s| s.chars().take(160).collect())
        .collect()
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// So bản viết lại với bản gốc. Trả về danh sách phát hiện (mức độ, bằng chứng, cách sửa) và điểm tự
/// nhiên 0-10 (10 = không lệch đo được). `ten`: tên riêng quan trọng của bản gốc (phải còn trong bản mới).
pub fn so_sanh(goc: &str, moi: &str, ten: &[String]) -> Value {
    let (a, b) = (style_dna(goc, ten), style_dna(moi, ten));
    let mut ds = vec![];
    let mut them = |md: &str, loai: &str, mo_ta: String, bang_chung: Value, sua: &str| {
        ds.push(json!({"muc_do": md, "loai": loai, "mo_ta": mo_ta, "bang_chung": bang_chung, "de_xuat_sua": sua}));
    };
    // Tên riêng: mất tên là dấu hiệu đổi cốt truyện/bản sắc.
    for t in ten {
        if goc.contains(t.as_str()) && !moi.contains(t.as_str()) {
            them(
                "P1",
                "ban_sac",
                format!("tên \"{t}\" có trong bản gốc nhưng mất ở bản viết lại"),
                json!({"ten": t}),
                "giữ nhân vật/địa danh này hoặc nêu lý do cắt trong thay_doi",
            );
        }
    }
    let (ta, tb) = (
        f(&a["nhip_cau"]["tu_moi_cau"]),
        f(&b["nhip_cau"]["tu_moi_cau"]),
    );
    if ta > 0.0 && (tb - ta).abs() / ta > 0.35 {
        them(
            "P2",
            "nhip_van",
            format!("nhịp câu lệch: trung bình {ta} -> {tb} âm tiết/câu"),
            json!({"goc": a["nhip_cau"], "moi": b["nhip_cau"]}),
            "đưa độ dài câu về gần bản gốc, giữ xen kẽ câu ngắn/dài như gốc",
        );
    }
    let (da, db) = (f(&a["ty_le_doan_thoai"]), f(&b["ty_le_doan_thoai"]));
    if da - db > 0.15 {
        them(
            "P2",
            "doi_thoai",
            format!("thoại giảm: {da} -> {db} tỷ lệ đoạn thoại"),
            json!({"goc": da, "moi": db}),
            "chuyển lời kể tóm tắt trở lại thành đối thoại như bản gốc",
        );
    }
    for k in KHUON_MAU_AI {
        let (x, y) = (
            f(&a["khuon_mau_ai_moi_nghin_tu"][k]),
            f(&b["khuon_mau_ai_moi_nghin_tu"][k]),
        );
        if y >= 1.0 && y > x * 1.5 + 0.5 {
            them(
                "P2",
                "van_ai",
                format!("cụm \"{k}\" tăng {x} -> {y} lần/1000 từ"),
                json!({"trich_dan": cau_chua(moi, k, 2)}),
                "viết lại bằng hành động hoặc chi tiết cụ thể, bỏ cụm khuôn mẫu",
            );
        }
    }
    let (x, y) = (
        f(&a["nhan_manh_moi_nghin_tu"]),
        f(&b["nhan_manh_moi_nghin_tu"]),
    );
    if y > x * 1.5 + 2.0 {
        let tc: Vec<String> = NHAN_MANH
            .iter()
            .flat_map(|k| cau_chua(moi, k, 1))
            .take(2)
            .collect();
        them(
            "P3",
            "my_tu",
            format!("từ nhấn mạnh/mỹ từ tăng {x} -> {y} lần/1000 từ"),
            json!({"trich_dan": tc}),
            "bỏ bớt \"rất, vô cùng, cực kỳ...\"; để động từ và chi tiết tự nói",
        );
    }
    let (x, y) = (
        f(&a["giai_thich_cam_xuc_moi_nghin_tu"]),
        f(&b["giai_thich_cam_xuc_moi_nghin_tu"]),
    );
    if y > x * 1.5 + 1.0 {
        let tc: Vec<String> = GIAI_THICH_CAM_XUC
            .iter()
            .flat_map(|k| cau_chua(moi, k, 1))
            .take(2)
            .collect();
        them(
            "P2",
            "giai_thich_cam_xuc",
            format!("giải thích cảm xúc tăng {x} -> {y} lần/1000 từ"),
            json!({"trich_dan": tc}),
            "cho thấy cảm xúc qua cử chỉ, hành động, lời nói thay vì gọi tên cảm xúc",
        );
    }
    let (x, y) = (
        f(&a["lap_mo_cau_moi_tram_cau"]),
        f(&b["lap_mo_cau_moi_tram_cau"]),
    );
    if y > x + 3.0 {
        them(
            "P2",
            "lap_cau_truc",
            format!("câu liền nhau mở đầu giống nhau tăng {x} -> {y} /100 câu"),
            json!({"mo_cau_nhieu_nhat": b["mo_cau_nhieu_nhat"]}),
            "đổi cách mở câu; tránh chuỗi câu cùng khuôn",
        );
    }
    // Giọng nhân vật: xưng hô chủ đạo đổi là lỗi nặng (đổi quan hệ/tính cách).
    for (t, g) in a["giong_nhan_vat"].as_object().into_iter().flatten() {
        let h = &b["giong_nhan_vat"][t];
        if f(&g["so_cau_thoai"]) < 3.0 || f(&h["so_cau_thoai"]) < 3.0 {
            continue;
        }
        let chinh = |v: &Value| v["xung_ho"][0]["tu"].as_str().map(String::from);
        let ds_moi: BTreeSet<String> = h["xung_ho"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x["tu"].as_str().map(String::from))
            .collect();
        if let Some(c) = chinh(g)
            && !ds_moi.is_empty()
            && !ds_moi.contains(&c)
        {
            them(
                "P1",
                "giong_nhan_vat",
                format!("{t} đổi xưng hô: bản gốc chủ yếu \"{c}\", bản mới {ds_moi:?}"),
                json!({"goc": g["xung_ho"], "moi": h["xung_ho"]}),
                "giữ đúng cách xưng hô của nhân vật như bản gốc",
            );
        }
        let (x, y) = (f(&g["ky_tu_moi_cau"]), f(&h["ky_tu_moi_cau"]));
        if x > 0.0 && (y - x).abs() / x > 0.6 {
            them(
                "P3",
                "giong_nhan_vat",
                format!("{t}: độ dài câu thoại đổi {x} -> {y} ký tự"),
                json!({"goc": x, "moi": y}),
                "giữ nhịp nói của nhân vật (người ít lời vẫn ít lời)",
            );
        }
    }
    let tru: f64 = ds
        .iter()
        .map(|x| match x["muc_do"].as_str() {
            Some("P1") => 2.0,
            Some("P2") => 1.0,
            _ => 0.5,
        })
        .sum();
    let chan = ds.iter().any(|x| x["muc_do"] == "P1");
    json!({"diem_tu_nhien_may": tron((10.0 - tru).max(0.0)), "co_loi_nang": chan, "phat_hien": ds,
        "dna_goc": a, "dna_moi": b,
        "ghi_chu": "Máy so tương đối với bản gốc. Biên tập viên văn học và nhà phê bình độc lập (Claude) đọc hiểu phần còn lại."})
}

/// Tên nhân vật đáng đo giọng: tên riêng xuất hiện từ 2 lần, nhiều nhất `n` tên (bỏ tên chỉ khác dấu).
pub fn ten_chinh(dem: &BTreeMap<String, u64>, n: usize) -> Vec<String> {
    let mut ds: Vec<(&String, &u64)> = dem.iter().filter(|(_, c)| **c >= 2).collect();
    ds.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let mut thay = BTreeSet::new();
    ds.into_iter()
        .filter(|(t, _)| thay.insert(bo_dau(t).to_lowercase()))
        .take(n)
        .map(|(t, _)| t.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOC: &str = "Tô Bình mở cửa. Gió lạnh lùa vào.\n“Ta không bán con mèo này,” Tô Bình nói. “Ngươi về đi.”\n\
Lão già nhíu mày. Lão đặt túi bạc lên quầy.\n“Ngươi chắc chứ?” lão hỏi.\n“Ta chắc,” Tô Bình đáp. “Ngươi về đi. Ta còn việc.”\n\
Tô Bình quay vào trong.\n“Ta đã nói rồi,” Tô Bình nói.";

    fn ten() -> Vec<String> {
        vec!["Tô Bình".into()]
    }

    #[test]
    fn dna_do_duoc_giong_va_nhip() {
        let d = style_dna(GOC, &ten());
        let g = &d["giong_nhan_vat"]["Tô Bình"];
        assert!(g["so_cau_thoai"].as_u64().unwrap() >= 3, "{d}");
        assert_eq!(g["xung_ho"][0]["tu"], "ta", "{g}");
        assert!(d["ty_le_doan_thoai"].as_f64().unwrap() > 0.4);
        assert!(tom_tat_cho_prompt(&d).chars().count() <= 3000);
    }

    #[test]
    fn ban_giong_goc_khong_loi() {
        let r = so_sanh(GOC, GOC, &ten());
        assert_eq!(r["phat_hien"].as_array().unwrap().len(), 0, "{r}");
        assert_eq!(r["diem_tu_nhien_may"], 10.0);
    }

    #[test]
    fn bat_van_ai_doi_xung_ho_va_mat_ten() {
        let moi = "Bình mở cửa, trong lòng dâng lên một cảm giác vô cùng ấm áp. Không khỏi xúc động, anh cảm thấy thời gian như ngừng trôi.\n\
“Tôi không bán con mèo này,” Bình nói. “Anh về đi.”\nLão già nhíu mày, trong lòng dâng lên một cảm giác rất kỳ lạ và vô cùng phức tạp.\n\
“Anh chắc chứ?” lão hỏi.\n“Tôi chắc,” Bình đáp. “Anh về đi.”\n“Tôi đã nói rồi,” Bình nói. Có lẽ cuộc đời chính là như vậy, rất buồn và rất đẹp.";
        let mut t = ten();
        t.push("Bình".into());
        let r = so_sanh(GOC, moi, &t);
        let loai: Vec<&str> = r["phat_hien"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["loai"].as_str().unwrap())
            .collect();
        assert!(loai.contains(&"ban_sac"), "mất tên Tô Bình: {loai:?}");
        assert!(loai.contains(&"van_ai"), "{loai:?}");
        assert!(loai.contains(&"giai_thich_cam_xuc"), "{loai:?}");
        assert_eq!(r["co_loi_nang"], true);
        // Bằng chứng là câu có thật trong bản mới.
        for x in r["phat_hien"].as_array().unwrap() {
            for c in x["bang_chung"]["trich_dan"]
                .as_array()
                .into_iter()
                .flatten()
            {
                assert!(moi.contains(c.as_str().unwrap()), "{c}");
            }
        }
        assert!(r["diem_tu_nhien_may"].as_f64().unwrap() < 7.0);
    }

    #[test]
    fn dem_cum_tron_am_tiet() {
        let a = tu("Ta là người. Tao và ta.");
        assert_eq!(dem_cum(&a, "ta"), 2, "không đếm 'ta' trong 'tao'");
        assert_eq!(dem_cum(&a, "là người"), 1);
    }

    #[test]
    fn ten_chinh_bo_trung_dau() {
        let mut d = BTreeMap::new();
        d.insert("Tô Bình".to_string(), 5);
        d.insert("To Binh".to_string(), 3);
        d.insert("A".to_string(), 1);
        assert_eq!(ten_chinh(&d, 5), vec!["Tô Bình"]);
    }
}
