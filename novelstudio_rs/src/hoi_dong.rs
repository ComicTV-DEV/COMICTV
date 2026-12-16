//! Hội đồng thẩm định, biên tập và tái sáng tác tiểu thuyết trước khi chuyển thể (tiền kỳ).
//!
//! Năm giai đoạn, chạy theo LÔ chương (mặc định 3 chương = 1 tập):
//! 1. `phan_tich`  - đọc từng chương: nhân vật (tuổi, tâm lý, động cơ, quá khứ, quan hệ, thay đổi),
//!    bối cảnh, vật phẩm/vũ khí/trang phục, thời đại, quy luật thế giới, sự kiện, phân cảnh.
//!    Dùng CHUNG request và kiểm tra với bước 2 Visual Bible (`buoc_claude::yeu_cau_phan_tich_chuong`).
//! 2. `phan_bien`  - 12 chuyên gia đọc độc lập (mỗi người một lần gọi riêng), rồi chủ tọa đọc cả 12
//!    báo cáo, nêu chỗ bất đồng, chốt danh sách vấn đề và phương án viết lại.
//! 3. `viet_lai`   - viết lại từng chương theo phương án, giữ tinh thần cốt lõi. Bản gốc trong
//!    01_tai_lieu_goc không bao giờ bị sửa: bản biên tập nằm ở 02_danh_gia_truyen/ban_bien_tap.
//! 4. `cham_diem`  - hai giám khảo độc lập chấm bản gốc và bản biên tập theo khung `cham_diem`
//!    (11 tiêu chí, trọng số, trích dẫn kiểm được, trần điểm theo lỗi, lệch thì lấy điểm thấp).
//! 5. `xuat_ho_so` - 0 đồng: Character/World/Prop/Location Bible, Timeline, Scene Breakdown,
//!    danh sách mâu thuẫn, tiểu thuyết đã biên tập (.txt nhập lại được làm dự án mới), báo cáo tổng hợp.
//!
//! Tiền: chạy thật CHỈ khi cổng `anthropic` mở (giống bước 2 và 4), mỗi lần gọi là một job của bộ điều
//! phối (cận trên chi phí, cổng quyền/chi phí/kết nối, không gửi lại mù, dùng lại kết quả cũ). Trước khi
//! chạy thật cả một phạm vi, ước tính cận trên phần còn lại phải nằm trong ngân sách còn lại của truyện.
//! Cổng đóng: giả lập 0 đồng bằng bộ đo máy (`cham_diem::phat_hien_may`), nhãn `gia_lap`, không bao giờ
//! ghi đè kết quả Claude và không bao giờ được tính là "đạt".

use crate::buoc_claude::{
    CauHinhBuoc, bo_dieu_phoi, cau_hinh_buoc, chay_job, chuoi, doi_tuong, dung_claude,
    kiem_phan_tich, tao_request, uoc_tinh_usd, yeu_cau_phan_tich_chuong,
};
use crate::cau_hinh::CauHinh;
use crate::cham_diem::{self, MUC_DO, TIEU_CHI, VanBanCham};
use crate::chi_phi;
use crate::claude::NCC;
use crate::dieu_phoi::GiaiDoan;
use crate::du_an::DuAn;
use crate::loi::{KetQua, Loi};
use crate::quy_trinh::{dem_ten_rieng, kiem_dau_vao};
use crate::tien_ich::{
    bay_gio_utc, doc_json, ghi_json_nguyen_tu, ghi_van_ban_nguyen_tu, sha256_chuoi,
};
use crate::trang_thai::Job;
use crate::van_phong;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const THU_MUC: &str = "02_danh_gia_truyen";
const THU_MUC_THO: &str = "02_danh_gia_truyen/claude";
const THU_MUC_HO_SO: &str = "03_so_tay_the_gioi/ho_so_tien_ky";
pub const GIAI_DOAN: [&str; 5] = [
    "phan_tich",
    "phan_bien",
    "viet_lai",
    "cham_diem",
    "xuat_ho_so",
];

pub struct ChuyenGia {
    pub ma: &'static str,
    pub ten: &'static str,
    pub trong_tam: &'static str,
}

pub const HOI_DONG: [ChuyenGia; 12] = [
    ChuyenGia {
        ma: "van_hoc",
        ten: "Chuyên gia văn học",
        trong_tam: "chủ đề, chiều sâu, cấu trúc chương, văn phong, hình ảnh văn chương, lặp từ, câu sáo rỗng",
    },
    ChuyenGia {
        ma: "bien_kich",
        ten: "Biên kịch",
        trong_tam: "xung đột, mục tiêu và cái giá, cài cắm - trả cài cắm, cao trào, tình tiết thừa, nhịp độ, khả năng chuyển thể",
    },
    ChuyenGia {
        ma: "dao_dien",
        ten: "Đạo diễn",
        trong_tam: "tiềm năng điện ảnh, khoảnh khắc nhìn thấy được, nhịp cảnh, cảnh khó quay, cảm xúc trên màn hình",
    },
    ChuyenGia {
        ma: "the_gioi",
        ten: "Chuyên gia xây dựng thế giới",
        trong_tam: "quy luật thế giới, hệ thống sức mạnh, địa lý, xã hội, kinh tế; quy luật có bị phá không",
    },
    ChuyenGia {
        ma: "tam_ly",
        ten: "Chuyên gia tâm lý nhân vật",
        trong_tam: "động cơ, phản ứng có hợp tâm lý không, chiều sâu nội tâm, hành trình thay đổi, quan hệ",
    },
    ChuyenGia {
        ma: "doi_thoai",
        ten: "Chuyên gia đối thoại",
        trong_tam: "giọng riêng từng nhân vật, tự nhiên, ẩn ý, thoại giảng giải hoặc thừa, cách xưng hô",
    },
    ChuyenGia {
        ma: "my_thuat",
        ten: "Chỉ đạo mỹ thuật",
        trong_tam: "ngôn ngữ hình ảnh, màu sắc, tạo hình nhân vật và sinh vật, mô tả có đủ để vẽ nhất quán không",
    },
    ChuyenGia {
        ma: "boi_canh",
        ten: "Thiết kế bối cảnh",
        trong_tam: "địa điểm, kiến trúc, không gian, ánh sáng, thời tiết, tính liên tục giữa các cảnh",
    },
    ChuyenGia {
        ma: "phuc_trang",
        ten: "Thiết kế phục trang",
        trong_tam: "trang phục theo nhân vật, địa vị, giai đoạn, thời đại; thay đổi trang phục có được giải thích",
    },
    ChuyenGia {
        ma: "dao_cu",
        ten: "Thiết kế đạo cụ",
        trong_tam: "vật phẩm, vũ khí, sinh vật/sủng thú: hình dạng, kích thước, trạng thái, chủ sở hữu, tính liên tục",
    },
    ChuyenGia {
        ma: "lich_su",
        ten: "Cố vấn lịch sử - văn hóa",
        trong_tam: "thời đại, phong tục, xưng hô, đồ vật và khái niệm sai niên đại, chi tiết văn hóa thiếu chính xác",
    },
    ChuyenGia {
        ma: "logic",
        ten: "Kiểm duyệt logic",
        trong_tam: "lỗ hổng cốt truyện, nhân quả, dòng thời gian, mâu thuẫn với chương trước, trùng hợp vô lý",
    },
];

const LOAI_VAN_DE: [&str; 15] = [
    "loi_logic",
    "mau_thuan",
    "thieu_chieu_sau",
    "tinh_tiet_thua",
    "nhip_do",
    "nhan_vat",
    "doi_thoai",
    "van_phong",
    "cam_xuc",
    "hinh_anh",
    "boi_canh",
    "phuc_trang",
    "dao_cu",
    "lich_su",
    "khac",
];
const LOAI_THAY_DOI: [&str; 10] = [
    "nhan_vat",
    "doi_thoai",
    "cam_xuc",
    "cao_trao",
    "nhip_do",
    "logic",
    "van_phong",
    "dien_anh",
    "cat_bo",
    "khac",
];

struct GiamKhao {
    ma: &'static str,
    vai: &'static str,
    khoa_model: &'static str,
}

const GIAM_KHAO: [GiamKhao; 2] = [
    GiamKhao {
        ma: "gk_a",
        vai: "biên tập viên trưởng của một nhà xuất bản văn học, khắt khe về văn chương, logic, chính tả",
        khoa_model: "model_giam_khao_a",
    },
    GiamKhao {
        ma: "gk_b",
        vai: "nhà sản xuất phim chuyển thể, đọc như một khán giả khó tính, chú ý sức hút, cảm xúc và khả năng lên hình",
        khoa_model: "model_giam_khao_b",
    },
];

// ------------------------------------------------------------------ cấu hình, phạm vi, lô

/// `hoi_dong` trong cau_hinh.json; thiếu thì dùng mặc định.
struct CauHinhHd {
    so_chuong_moi_lo: usize,
    chuyen_gia: Vec<&'static ChuyenGia>,
    chuyen_gia_cg: CauHinhBuoc,
    chu_toa: CauHinhBuoc,
    viet_lai: CauHinhBuoc,
    giam_khao: Vec<CauHinhBuoc>,
}

fn cau_hinh_hd(cfg: &CauHinh) -> CauHinhHd {
    let c = &cfg.chung["hoi_dong"];
    let model = |k: &str| c[k].as_str().unwrap_or("claude-sonnet-5-5").to_string();
    let effort = c["effort"].as_str().unwrap_or("medium").to_string();
    let buoc = |k: &str, max: u64| CauHinhBuoc {
        model: model(k),
        effort: effort.clone(),
        max_tokens: max,
    };
    let chon: Option<Vec<String>> = c["chuyen_gia"].as_array().map(|a| {
        a.iter()
            .filter_map(|x| x.as_str().map(String::from))
            .collect()
    });
    CauHinhHd {
        so_chuong_moi_lo: c["so_chuong_moi_lo"].as_u64().unwrap_or(3).clamp(1, 10) as usize,
        chuyen_gia: {
            let ds: Vec<&'static ChuyenGia> = HOI_DONG
                .iter()
                .filter(|g| chon.as_ref().is_none_or(|ds| ds.iter().any(|x| x == g.ma)))
                .collect();
            // Danh sách rỗng hoặc toàn tên lạ: dùng đủ 12 chuyên gia (schema enum rỗng là không hợp lệ).
            if ds.is_empty() {
                HOI_DONG.iter().collect()
            } else {
                ds
            }
        },
        chuyen_gia_cg: buoc("model_chuyen_gia", 6000),
        chu_toa: buoc("model_chu_toa", 12000),
        viet_lai: buoc("model_viet_lai", 32000),
        giam_khao: GIAM_KHAO.iter().map(|g| buoc(g.khoa_model, 8000)).collect(),
    }
}

/// Phạm vi chương (đếm từ 1, gồm cả hai đầu).
#[derive(Debug, Clone, Copy)]
pub struct PhamVi {
    pub tu: usize,
    pub den: usize,
}

impl PhamVi {
    /// Mặc định: 3 chương đầu (tập 1). `tat_ca`: cả truyện.
    pub fn tao(da: &DuAn, tu: Option<usize>, den: Option<usize>, tat_ca: bool) -> KetQua<Self> {
        let n = da.chuong_nguon().len();
        if n == 0 {
            return Err(Loi::DuAn(
                "dự án chưa có chương nào: chạy bước 1 Nhập truyện".into(),
            ));
        }
        let tu = if tat_ca { 1 } else { tu.unwrap_or(1) };
        let den = if tat_ca { n } else { den.unwrap_or(tu + 2) }.min(n);
        if tu == 0 || tu > den {
            return Err(Loi::DuAn(format!(
                "phạm vi chương không hợp lệ: {tu}-{den} (truyện có {n} chương)"
            )));
        }
        Ok(PhamVi { tu, den })
    }
}

struct Lo {
    ma: String,
    /// (tên tệp chương, chữ gốc)
    chuong: Vec<(String, String)>,
}

impl Lo {
    fn ten_chuong(&self) -> Vec<String> {
        self.chuong.iter().map(|(t, _)| t.clone()).collect()
    }
}

fn chia_lo(da: &DuAn, pv: PhamVi, moi_lo: usize) -> KetQua<Vec<Lo>> {
    let ds = da.chuong_nguon();
    let mut ra = vec![];
    let mut i = pv.tu;
    while i <= pv.den {
        let j = (i + moi_lo - 1).min(pv.den);
        let chuong = ds[i - 1..j]
            .iter()
            .map(|t| Ok((t.clone(), da.doc_chuong(t)?.0)))
            .collect::<KetQua<Vec<_>>>()?;
        ra.push(Lo {
            ma: format!("C{i:05}-{j:05}"),
            chuong,
        });
        i = j + 1;
    }
    Ok(ra)
}

fn goc_ten(ten: &str) -> &str {
    ten.trim_end_matches(".txt").trim_end_matches(".md")
}

// ------------------------------------------------------------------ gọi Claude qua bộ điều phối

type KiemFn = dyn Fn(&Value) -> Result<(), Vec<String>> + Send + Sync;

/// Lưu phản hồi thô của Claude vào 02_danh_gia_truyen/claude/<thư mục>/<mục>.json (chỉ đường thật ghi).
struct GiaiDoanLuu {
    thu_muc: &'static str,
    kiem: Box<KiemFn>,
}

fn rel_tho(thu_muc: &str, muc: &str) -> String {
    format!(
        "{THU_MUC_THO}/{thu_muc}/{}.json",
        goc_ten(&muc.replace(':', "/"))
    )
}

/// Tệp "dấu" ghi kèm mỗi kết quả thô: model/effort đã dùng, hash kết quả, và hash kết quả của
/// các bước trước mà request đã đọc. Ước tính dùng nó để biết kết quả cũ còn dùng lại được không:
/// đổi model/effort, hoặc một bước trước có kết quả khác, thì chay_job sẽ gửi job mới (tốn tiền).
fn rel_dau(rel: &str) -> String {
    format!("{}.yeu_cau.json", rel.trim_end_matches(".json"))
}

fn hash_ket_qua(da: &DuAn, rel: &str) -> Option<String> {
    doc(da, &rel_dau(rel)).and_then(|d| d["sha_ket_qua"].as_str().map(String::from))
}

/// Các kết quả thô mà request của từng bước đọc vào (để vô hiệu hóa khi bước trước đổi).
fn dep_phan_tich_lo(ten: &[String]) -> Vec<String> {
    ten.iter().map(|t| rel_tho("phan_tich", t)).collect()
}

fn dep_chu_toa(lo: &str, ten: &[String], cg: &[&ChuyenGia]) -> Vec<String> {
    let mut d = dep_phan_tich_lo(ten);
    d.extend(
        cg.iter()
            .map(|g| rel_tho("chuyen_gia", &format!("{lo}:{}", g.ma))),
    );
    d
}

fn dep_viet_lai(lo: &str, ten: &[String], i: usize) -> Vec<String> {
    let mut d = dep_phan_tich_lo(ten);
    d.push(rel_tho("chu_toa", &format!("{lo}:chu_toa")));
    d.push(rel_huong(lo));
    if i > 0 {
        d.push(rel_tho("viet_lai", &ten[i - 1]));
    }
    d
}

fn dep_giam_khao(ban: &str, ten: &[String]) -> Vec<String> {
    if ban == "bien_tap" {
        ten.iter().map(|t| rel_tho("viet_lai", t)).collect()
    } else {
        vec![]
    }
}

/// Kết quả thô `rel` còn dùng lại được (không phải gửi lại): có kết quả, cùng model/effort,
/// mọi bước trước nó đọc đều còn dùng được và kết quả của chúng không đổi kể từ khi gửi.
/// Phiên bản lời nhắc + schema của từng loại bước. Tăng khi đổi lời nhắc/schema: kết quả cũ có request
/// khác nên chay_job sẽ gửi lại, ước tính phải biết điều đó. Dấu cũ không ghi phiên bản = 1.
/// Chủ tọa = 2 từ khi thêm `huong_viet_lai`.
fn phien_ban_khung(rel: &str) -> u64 {
    if rel.starts_with(&format!("{THU_MUC_THO}/chu_toa/")) {
        2
    } else {
        1
    }
}

fn con_dung(
    da: &DuAn,
    rel: &str,
    c: &CauHinhBuoc,
    deps: &[String],
    xong: &BTreeMap<String, bool>,
) -> bool {
    let Some(d) = doc(da, &rel_dau(rel)) else {
        return false;
    };
    da.p(rel).is_ok_and(|p| p.exists())
        && d["phien_ban"].as_u64().unwrap_or(1) == phien_ban_khung(rel)
        && d["model"] == c.model.as_str()
        && d["effort"] == c.effort.as_str()
        && deps.iter().all(|r| {
            xong.get(r).copied().unwrap_or(false)
                && hash_ket_qua(da, r).is_some_and(|h| d["phu_thuoc"][r] == h.as_str())
        })
}

impl GiaiDoan for GiaiDoanLuu {
    fn kiem_tra(&self, _da: &DuAn, _job: &Job, ph: &Value) -> Result<Value, Vec<String>> {
        (self.kiem)(ph).map(|_| ph.clone())
    }
    fn hop_nhat(&self, da: &DuAn, job: &Job, kq: &Value) -> KetQua<Value> {
        let rel = rel_tho(self.thu_muc, job.thong_tin["muc"].as_str().unwrap_or("x"));
        ghi_json_nguyen_tu(&da.p(&rel)?, kq)?;
        Ok(json!({"tep": rel}))
    }
}

/// Gửi một request (hoặc dùng lại kết quả cũ cùng nội dung). Trả (kết quả, job_id, model).
#[allow(clippy::too_many_arguments)]
fn goi_claude(
    cfg: &CauHinh,
    da: &DuAn,
    thu_muc: &'static str,
    kiem: Box<KiemFn>,
    muc: &str,
    hanh_dong: &str,
    rq: Value,
    deps: &[String],
) -> KetQua<(Value, String, String)> {
    let usd = uoc_tinh_usd(cfg, &rq)?;
    let model = rq["model"].as_str().unwrap_or("").to_string();
    let ten_gd = format!("hoi_dong_{thu_muc}");
    let mut bdp = bo_dieu_phoi(cfg, da)?;
    bdp.giai_doan
        .insert(ten_gd.clone(), Arc::new(GiaiDoanLuu { thu_muc, kiem }));
    let effort = rq["output_config"]["effort"].clone();
    // Hash kết quả các bước trước ĐÚNG lúc dựng request này (trước khi gửi).
    let phu_thuoc: serde_json::Map<String, Value> = deps
        .iter()
        .map(|r| (r.clone(), json!(hash_ket_qua(da, r))))
        .collect();
    let job = chay_job(&bdp, NCC, &ten_gd, muc, hanh_dong, rq, usd)?;
    let rel = rel_tho(thu_muc, muc);
    let kq = doc_json(&da.p(&rel)?)?;
    let dau = json!({"model": model, "effort": effort, "phien_ban": phien_ban_khung(&rel),
        "sha_ket_qua": sha256_chuoi(&serde_json::to_string(&kq)?), "phu_thuoc": phu_thuoc});
    ghi_json_nguyen_tu(&da.p(&rel_dau(&rel))?, &dau)?;
    Ok((kq, job, model))
}

/// Ghi kết quả cuối. Bản giả lập không bao giờ đè lên kết quả Claude đã có.
fn ghi_cuoi(da: &DuAn, rel: &str, v: &Value) -> KetQua<bool> {
    let p = da.p(rel)?;
    if v["nguon_tao"] != "claude" && doc_json(&p).is_ok_and(|cu| cu["nguon_tao"] == "claude") {
        return Ok(false);
    }
    ghi_json_nguyen_tu(&p, v)?;
    Ok(true)
}

fn doc(da: &DuAn, rel: &str) -> Option<Value> {
    da.p(rel).ok().and_then(|p| doc_json(&p).ok())
}

fn mang(v: Value) -> Value {
    json!({"type": "array", "items": v})
}

fn liet_ke(ds: &[&str]) -> Value {
    json!({"type": "string", "enum": ds})
}

fn rong(v: &Value) -> bool {
    v.as_str().is_none_or(|s| s.trim().is_empty())
}

// ------------------------------------------------------------------ 1. Phân tích từng chương

fn rel_phan_tich(ten: &str) -> String {
    format!("{THU_MUC}/phan_tich/{}.json", goc_ten(ten))
}

/// Bản giả lập: tên riêng đếm được, tóm tắt bằng câu đầu, phân cảnh theo dấu ngắt cảnh.
fn phan_tich_gia_lap(van_ban: &str) -> Value {
    let mut ten: Vec<(String, u64)> = dem_ten_rieng(van_ban)
        .into_iter()
        .filter(|(_, n)| *n >= 2)
        .collect();
    ten.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let rong_nv = |t: &str, n: u64| {
        json!({"ten": t, "vai_tro": "", "tuoi": "", "ngoai_hinh": "", "trang_phuc": "", "tinh_cach": "", "tam_ly": "",
            "dong_co": "", "qua_khu": "", "quan_he": "", "thay_doi_trong_chuong": "", "so_lan_nhac": n})
    };
    let dau = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    let canh: Vec<Value> = van_ban
        .split('\n')
        .fold(vec![String::new()], |mut acc, dong| {
            let d = dong.trim();
            if ["***", "* * *", "---", "‡"].contains(&d) {
                acc.push(String::new());
            } else {
                let cuoi = acc.last_mut().expect("có ít nhất một cảnh");
                cuoi.push_str(d);
                cuoi.push('\n');
            }
            acc
        })
        .into_iter()
        .filter(|c| !c.trim().is_empty())
        .enumerate()
        .map(|(i, c)| {
            json!({"so": i + 1, "dia_diem": "", "thoi_gian": "", "nhan_vat": [], "tom_tat": dau(c.trim(), 160),
                "cam_xuc": "", "nhip_do": "vua", "tiem_nang_dien_anh": "vua"})
        })
        .collect();
    json!({"tom_tat": dau(van_ban.trim(), 300), "nhan_vat": ten.iter().take(12).map(|(t, n)| rong_nv(t, *n)).collect::<Vec<_>>(),
        "boi_canh": [], "dao_cu": [], "thoi_dai": "", "quy_luat_the_gioi": [], "su_kien": [], "phan_canh": canh})
}

fn chay_phan_tich(cfg: &CauHinh, da: &DuAn, lo: &Lo, that: bool) -> KetQua<Value> {
    let mut ds = vec![];
    for (ten, vb) in &lo.chuong {
        let v = if that {
            let rq = yeu_cau_phan_tich_chuong(cfg, ten, vb);
            let (kq, job, model) = goi_claude(
                cfg,
                da,
                "phan_tich",
                Box::new(|p| kiem_phan_tich(p).map(|_| ())),
                ten,
                "phan_tich_noi_bo",
                rq,
                &[],
            )?;
            json!({"chuong": ten, "nguon_tao": "claude", "model": model, "job_id": job, "sha256_van_ban": sha256_chuoi(vb), "du_lieu": kq})
        } else {
            json!({"chuong": ten, "nguon_tao": "gia_lap", "sha256_van_ban": sha256_chuoi(vb), "du_lieu": phan_tich_gia_lap(vb)})
        };
        ghi_cuoi(da, &rel_phan_tich(ten), &v)?;
        ds.push(ten.clone());
    }
    Ok(json!({"chuong": ds}))
}

fn doc_phan_tich(da: &DuAn, ten: &str) -> Option<Value> {
    doc(da, &rel_phan_tich(ten))
}

/// Tóm tắt phân tích của lô để đưa cho chuyên gia, người viết lại (gọn, đủ để giữ nhất quán).
fn bible_lo(da: &DuAn, lo: &Lo) -> Value {
    let ds: Vec<Value> = lo
        .chuong
        .iter()
        .filter_map(|(ten, _)| doc_phan_tich(da, ten).map(|p| (ten, p)))
        .map(|(ten, p)| {
            let d = &p["du_lieu"];
            let lay = |k: &str, truong: &[&str]| -> Vec<Value> {
                d[k].as_array()
                    .into_iter()
                    .flatten()
                    .map(|x| {
                        let mut o = serde_json::Map::new();
                        for t in truong {
                            if !rong(&x[*t]) || x[*t].is_array() {
                                o.insert((*t).into(), x[*t].clone());
                            }
                        }
                        Value::Object(o)
                    })
                    .collect()
            };
            json!({"chuong": ten, "tom_tat": d["tom_tat"],
                "nhan_vat": lay("nhan_vat", &["ten", "vai_tro", "tuoi", "ngoai_hinh", "tinh_cach", "dong_co", "quan_he"]),
                "boi_canh": lay("boi_canh", &["ten", "mo_ta"]), "dao_cu": lay("dao_cu", &["ten", "loai", "chu_so_huu"]),
                "thoi_dai": d["thoi_dai"], "quy_luat_the_gioi": d["quy_luat_the_gioi"],
                "su_kien": lay("su_kien", &["mo_ta"])})
        })
        .collect();
    json!(ds)
}

fn phan_tich_du(da: &DuAn, lo: &Lo, that: bool) -> KetQua<()> {
    for (ten, _) in &lo.chuong {
        match doc_phan_tich(da, ten) {
            None => {
                return Err(Loi::DuAn(format!(
                    "chưa phân tích {ten}: chạy giai đoạn \"phan_tich\" trước"
                )));
            }
            Some(p) if that && p["nguon_tao"] != "claude" => {
                return Err(Loi::DuAn(format!(
                    "phân tích {ten} đang là giả lập: chạy lại \"phan_tich\" khi cổng Claude mở rồi mới phản biện thật"
                )));
            }
            _ => {}
        }
    }
    Ok(())
}

fn noi_chuong(lo: &Lo, chuong: &[(String, String)]) -> String {
    let _ = lo;
    chuong
        .iter()
        .map(|(t, v)| format!("\n=== Chương ({t}) ===\n{v}\n"))
        .collect()
}

// ------------------------------------------------------------------ 2. Hội đồng phản biện

fn schema_chuyen_gia(chuong: &[String]) -> Value {
    let ch: Vec<&str> = chuong.iter().map(String::as_str).collect();
    doi_tuong(json!({
        "nhan_xet": chuoi(),
        "diem_manh": mang(chuoi()),
        "van_de": mang(doi_tuong(json!({"muc_do": liet_ke(&MUC_DO), "loai": liet_ke(&LOAI_VAN_DE), "chuong": liet_ke(&ch),
            "trich_dan": chuoi(), "mo_ta": chuoi(), "de_xuat_sua": chuoi()}))),
        "co_hoi_nang_cap": mang(doi_tuong(json!({"chuong": liet_ke(&ch), "mo_ta": chuoi(), "tac_dong": liet_ke(&["cao", "vua", "thap"])}))),
    }))
}

fn kiem_van_de(ds: &Value, ten: &str) -> Vec<String> {
    let mut loi = vec![];
    for (i, v) in ds.as_array().into_iter().flatten().enumerate() {
        for k in ["trich_dan", "mo_ta", "de_xuat_sua"] {
            if rong(&v[k]) {
                loi.push(format!("{ten} {}: thiếu {k}", i + 1));
            }
        }
    }
    loi
}

fn kiem_chuyen_gia(ph: &Value) -> Result<(), Vec<String>> {
    let mut loi = vec![];
    if rong(&ph["nhan_xet"]) {
        loi.push("thiếu nhan_xet".into());
    }
    if !ph["van_de"].is_array() {
        loi.push("thiếu van_de".into());
    }
    loi.extend(kiem_van_de(&ph["van_de"], "vấn đề"));
    if loi.is_empty() { Ok(()) } else { Err(loi) }
}

fn he_thong_chuyen_gia(cg: &ChuyenGia) -> String {
    format!(
        "Bạn là {} trong hội đồng thẩm định tiểu thuyết tiếng Việt trước khi chuyển thể thành phim hoạt hình. \
Trọng tâm của bạn: {}. Đọc kỹ các chương và đánh giá ĐỘC LẬP, chỉ trong chuyên môn của bạn. \
Chỉ ra điểm yếu, lỗi logic, mâu thuẫn, nội dung thiếu chiều sâu, tình tiết thừa và cơ hội nâng cấp. \
Mỗi vấn đề phải có trich_dan chép NGUYÊN VĂN một đoạn ngắn trong chương (máy sẽ đối chiếu từng chữ, trích bịa bị loại), \
mô tả vì sao là vấn đề và de_xuat_sua cụ thể (viết lại thế nào, thêm/bớt gì). \
Mức độ: {} \
Không khen chung chung, không bịa vấn đề để có việc. Trả lời bằng tiếng Việt.",
        cg.ten,
        cg.trong_tam,
        cham_diem::THANG_MOC
            .split("P0 =")
            .nth(1)
            .map(|s| format!("P0 ={s}"))
            .unwrap_or_default()
    )
}

fn rel_hd(lo: &str, ten: &str) -> String {
    format!("{THU_MUC}/hoi_dong/{lo}/{ten}.json")
}

const HE_THONG_CHU_TOA: &str = "Bạn là chủ tọa hội đồng thẩm định tiểu thuyết trước khi chuyển thể thành phim. \
Bạn nhận báo cáo độc lập của các chuyên gia. Việc của bạn: \
1) tranh_luan: nêu những điểm các chuyên gia bất đồng hoặc đề xuất xung đột nhau, ghi quan điểm từng bên và kết luận có lý do; \
2) van_de_chot: gộp vấn đề trùng, loại vấn đề sai hoặc không đáng, giữ trích dẫn NGUYÊN VĂN từ chương; \
3) phuong_an: tinh_than_cot_loi (những gì bắt buộc giữ: cốt lõi cốt truyện, chủ đề, tính cách gốc), nang_cap (nâng cấp nhân vật, nội dung, cảm xúc, cao trào, đối thoại, tính điện ảnh), cat_bo (tình tiết thừa nên bỏ); \
4) chi_dan_viet_lai: cho TỪNG chương một chỉ dẫn viết lại cụ thể, khả thi; \
5) huong_viet_lai: 3 hướng viết lại KHÁC NHAU RÕ RỆT để chủ dự án chọn trước khi viết (ví dụ: bám sát nguyên tác chỉ sửa lỗi; \
nâng chiều sâu nhân vật và cảm xúc; tối ưu nhịp phim), mỗi hướng có ma ngắn không dấu (chữ thường, số, gạch dưới), ten, mo_ta, \
thay_doi_chinh (việc cụ thể sẽ làm với lô này), uu_diem, rui_ro, muc_do_thay_doi, và de_xuat = true cho đúng MỘT hướng bạn khuyên chọn. \
Mọi hướng đều phải giữ tinh_than_cot_loi. \
Ưu tiên phương án tối ưu cho cả chất lượng văn học lẫn chuyển thể phim. Trả lời bằng tiếng Việt.";

fn schema_chu_toa(chuong: &[String], cg: &[&str]) -> Value {
    let ch: Vec<&str> = chuong.iter().map(String::as_str).collect();
    doi_tuong(json!({
        "tranh_luan": mang(doi_tuong(json!({"chu_de": chuoi(),
            "quan_diem": mang(doi_tuong(json!({"chuyen_gia": liet_ke(cg), "y_kien": chuoi()}))), "ket_luan": chuoi()}))),
        "van_de_chot": mang(doi_tuong(json!({"muc_do": liet_ke(&MUC_DO), "loai": liet_ke(&LOAI_VAN_DE), "chuong": liet_ke(&ch),
            "trich_dan": chuoi(), "mo_ta": chuoi(), "de_xuat_sua": chuoi(), "chuyen_gia": mang(liet_ke(cg))}))),
        "phuong_an": doi_tuong(json!({"tinh_than_cot_loi": mang(chuoi()), "nang_cap": mang(chuoi()), "cat_bo": mang(chuoi())})),
        "chi_dan_viet_lai": mang(doi_tuong(json!({"chuong": liet_ke(&ch), "chi_dan": chuoi()}))),
        "huong_viet_lai": mang(doi_tuong(json!({"ma": chuoi(), "ten": chuoi(), "mo_ta": chuoi(),
            "thay_doi_chinh": mang(chuoi()), "uu_diem": chuoi(), "rui_ro": chuoi(),
            "muc_do_thay_doi": liet_ke(&MUC_DO_THAY_DOI), "de_xuat": {"type": "boolean"}}))),
    }))
}

fn kiem_chu_toa(ph: &Value, chuong: &[String]) -> Result<(), Vec<String>> {
    let mut loi = kiem_van_de(&ph["van_de_chot"], "vấn đề chốt");
    if ph["phuong_an"]["tinh_than_cot_loi"]
        .as_array()
        .is_none_or(|a| a.is_empty())
    {
        loi.push("phương án thiếu tinh_than_cot_loi".into());
    }
    for c in chuong {
        let co = ph["chi_dan_viet_lai"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|x| x["chuong"] == c.as_str() && !rong(&x["chi_dan"]));
        if !co {
            loi.push(format!("thiếu chỉ dẫn viết lại cho {c}"));
        }
    }
    loi.extend(kiem_huong(&ph["huong_viet_lai"]));
    if loi.is_empty() { Ok(()) } else { Err(loi) }
}

/// Đánh dấu trích dẫn của từng vấn đề có thật trong chương không.
fn danh_dau_trich(ds: &Value, vb: &VanBanCham) -> Value {
    json!(
        ds.as_array()
            .into_iter()
            .flatten()
            .map(|v| {
                let mut v = v.clone();
                v["kiem_duoc"] = json!(
                    v["trich_dan"]
                        .as_str()
                        .is_some_and(|t| vb.co(t, v["chuong"].as_str()))
                );
                v
            })
            .collect::<Vec<_>>()
    )
}

fn chay_phan_bien(cfg: &CauHinh, da: &DuAn, lo: &Lo, that: bool) -> KetQua<Value> {
    phan_tich_du(da, lo, that)?;
    let hd = cau_hinh_hd(cfg);
    let chuong = lo.ten_chuong();
    let vb = VanBanCham::moi(&lo.chuong);
    let bible = bible_lo(da, lo);
    let noi_dung = format!(
        "Lô {} gồm {} chương.\n\nHồ sơ phân tích (JSON):\n{}\n{}",
        lo.ma,
        chuong.len(),
        serde_json::to_string(&bible)?,
        noi_chuong(lo, &lo.chuong)
    );
    // Bộ đo máy: dùng cho giả lập, và luôn ghi kèm làm tham khảo.
    let mut ten_rieng = BTreeMap::new();
    for (_, v) in &lo.chuong {
        for (t, n) in dem_ten_rieng(v) {
            *ten_rieng.entry(t).or_insert(0) += n;
        }
    }
    let may = cham_diem::phat_hien_may(&lo.chuong, &ten_rieng);
    let mut bao_cao = vec![];
    for cg in &hd.chuyen_gia {
        let v = if that {
            let rq = tao_request(
                &hd.chuyen_gia_cg,
                &he_thong_chuyen_gia(cg),
                noi_dung.clone(),
                schema_chuyen_gia(&chuong),
            );
            let (kq, job, model) = goi_claude(
                cfg,
                da,
                "chuyen_gia",
                Box::new(kiem_chuyen_gia),
                &format!("{}:{}", lo.ma, cg.ma),
                "phan_tich_noi_bo",
                rq,
                &dep_phan_tich_lo(&chuong),
            )?;
            json!({"chuyen_gia": cg.ma, "ten": cg.ten, "nguon_tao": "claude", "model": model, "job_id": job,
                "nhan_xet": kq["nhan_xet"], "diem_manh": kq["diem_manh"], "van_de": danh_dau_trich(&kq["van_de"], &vb),
                "co_hoi_nang_cap": kq["co_hoi_nang_cap"]})
        } else {
            let cua: Vec<Value> = may
                .iter()
                .filter(|p| p["chuyen_gia"] == cg.ma)
                .cloned()
                .collect();
            json!({"chuyen_gia": cg.ma, "ten": cg.ten, "nguon_tao": "gia_lap",
                "nhan_xet": if cua.is_empty() { "Giả lập: chuyên gia này cần Claude để đọc hiểu, chưa có nhận định.".to_string() }
                    else { format!("Giả lập: bộ đo máy tìm thấy {} vấn đề thuộc chuyên môn này.", cua.len()) },
                "diem_manh": [], "van_de": danh_dau_trich(&json!(cua), &vb), "co_hoi_nang_cap": []})
        };
        ghi_cuoi(da, &rel_hd(&lo.ma, cg.ma), &v)?;
        bao_cao.push(doc(da, &rel_hd(&lo.ma, cg.ma)).unwrap_or(v));
    }
    let ma_cg: Vec<&str> = hd.chuyen_gia.iter().map(|g| g.ma).collect();
    let ct = if that {
        if let Some(g) = bao_cao.iter().find(|b| b["nguon_tao"] != "claude") {
            return Err(Loi::DuAn(format!(
                "báo cáo chuyên gia {} đang là giả lập",
                g["chuyen_gia"]
            )));
        }
        let gon: Vec<Value> = bao_cao.iter().map(|b| json!({"chuyen_gia": b["chuyen_gia"], "ten": b["ten"], "nhan_xet": b["nhan_xet"],
            "diem_manh": b["diem_manh"], "van_de": b["van_de"], "co_hoi_nang_cap": b["co_hoi_nang_cap"]})).collect();
        let nd = format!(
            "Lô {}.\n\nBáo cáo của {} chuyên gia (JSON):\n{}\n\nHồ sơ phân tích (JSON):\n{}\n{}",
            lo.ma,
            gon.len(),
            serde_json::to_string(&gon)?,
            serde_json::to_string(&bible)?,
            noi_chuong(lo, &lo.chuong)
        );
        let rq = tao_request(
            &hd.chu_toa,
            HE_THONG_CHU_TOA,
            nd,
            schema_chu_toa(&chuong, &ma_cg),
        );
        let ch2 = chuong.clone();
        let (kq, job, model) = goi_claude(
            cfg,
            da,
            "chu_toa",
            Box::new(move |p| kiem_chu_toa(p, &ch2)),
            &format!("{}:chu_toa", lo.ma),
            "phan_tich_noi_bo",
            rq,
            &dep_chu_toa(&lo.ma, &chuong, &hd.chuyen_gia),
        )?;
        let mut kq = kq;
        kq["van_de_chot"] = danh_dau_trich(&kq["van_de_chot"], &vb);
        json!({"lo": lo.ma, "chuong": chuong, "nguon_tao": "claude", "model": model, "job_id": job, "ket_luan": kq})
    } else {
        // Giả lập: gộp vấn đề máy tìm được, bỏ trùng; không có phương án sáng tác.
        let mut da_co = BTreeSet::new();
        let chot: Vec<Value> = bao_cao
            .iter()
            .flat_map(|b| b["van_de"].as_array().cloned().unwrap_or_default())
            .filter(|v| da_co.insert((v["chuong"].to_string(), v["trich_dan"].to_string())))
            .collect();
        let chi_dan: Vec<Value> = chuong.iter().map(|c| {
            let n = chot.iter().filter(|v| v["chuong"] == c.as_str()).count();
            json!({"chuong": c, "chi_dan": format!("Giả lập: chỉ chuẩn hóa khoảng trắng; {n} lỗi máy tìm được cần người hoặc Claude sửa.")})
        }).collect();
        json!({"lo": lo.ma, "chuong": chuong, "nguon_tao": "gia_lap", "ket_luan": {"tranh_luan": [], "van_de_chot": chot,
            "phuong_an": {"tinh_than_cot_loi": [], "nang_cap": [], "cat_bo": []}, "chi_dan_viet_lai": chi_dan}})
    };
    ghi_cuoi(da, &rel_hd(&lo.ma, "chu_toa"), &ct)?;
    let ct = doc(da, &rel_hd(&lo.ma, "chu_toa")).unwrap_or(ct);
    ghi_van_ban_nguyen_tu(
        &da.p(&format!("{THU_MUC}/hoi_dong/{}/bien_ban.md", lo.ma))?,
        &bien_ban_md(lo, &bao_cao, &ct),
    )?;
    Ok(
        json!({"so_chuyen_gia": bao_cao.len(), "so_van_de_chot": ct["ket_luan"]["van_de_chot"].as_array().map_or(0, Vec::len),
        "nguon_tao": ct["nguon_tao"]}),
    )
}

fn bien_ban_md(lo: &Lo, bao_cao: &[Value], ct: &Value) -> String {
    let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut md = format!(
        "# Biên bản hội đồng thẩm định - lô {}\n\nNguồn: {}. Chương: {}.\n\n## Báo cáo độc lập\n",
        lo.ma,
        s(&ct["nguon_tao"]),
        lo.ten_chuong().join(", ")
    );
    for b in bao_cao {
        md.push_str(&format!(
            "\n### {} ({})\n\n{}\n",
            s(&b["ten"]),
            s(&b["nguon_tao"]),
            s(&b["nhan_xet"])
        ));
        for v in b["van_de"].as_array().into_iter().flatten() {
            md.push_str(&format!(
                "- **{}** [{}] {}: {}{}\n  - Trích: “{}”\n  - Sửa: {}\n",
                s(&v["muc_do"]),
                s(&v["chuong"]),
                s(&v["loai"]),
                s(&v["mo_ta"]),
                if v["kiem_duoc"] == false {
                    " ⚠ trích dẫn không có trong chương"
                } else {
                    ""
                },
                s(&v["trich_dan"]),
                s(&v["de_xuat_sua"])
            ));
        }
    }
    let k = &ct["ket_luan"];
    md.push_str("\n## Phản biện\n");
    for t in k["tranh_luan"].as_array().into_iter().flatten() {
        md.push_str(&format!("\n**{}**\n", s(&t["chu_de"])));
        for q in t["quan_diem"].as_array().into_iter().flatten() {
            md.push_str(&format!("- {}: {}\n", s(&q["chuyen_gia"]), s(&q["y_kien"])));
        }
        md.push_str(&format!("- Kết luận: {}\n", s(&t["ket_luan"])));
    }
    md.push_str("\n## Phương án thống nhất\n");
    for (k2, ten) in [
        ("tinh_than_cot_loi", "Giữ nguyên"),
        ("nang_cap", "Nâng cấp"),
        ("cat_bo", "Cắt bỏ"),
    ] {
        md.push_str(&format!("\n**{ten}:**\n"));
        for x in k["phuong_an"][k2].as_array().into_iter().flatten() {
            md.push_str(&format!("- {}\n", s(x)));
        }
    }
    md.push_str("\n## Chỉ dẫn viết lại\n");
    for c in k["chi_dan_viet_lai"].as_array().into_iter().flatten() {
        md.push_str(&format!("- {}: {}\n", s(&c["chuong"]), s(&c["chi_dan"])));
    }
    let huong = k["huong_viet_lai"]
        .as_array()
        .filter(|a| !a.is_empty())
        .cloned()
        .unwrap_or_else(huong_mau);
    md.push_str("\n## Hướng viết lại để chủ dự án chọn\n");
    for h in &huong {
        md.push_str(&format!(
            "\n**{}** ({}, thay đổi {}){}\n\n{}\n- Ưu điểm: {}\n- Rủi ro: {}\n",
            s(&h["ten"]),
            s(&h["ma"]),
            s(&h["muc_do_thay_doi"]),
            if h["de_xuat"] == true {
                " - hội đồng đề xuất"
            } else {
                ""
            },
            s(&h["mo_ta"]),
            s(&h["uu_diem"]),
            s(&h["rui_ro"])
        ));
        for t in h["thay_doi_chinh"].as_array().into_iter().flatten() {
            md.push_str(&format!("- {}\n", s(t)));
        }
    }
    md
}

// ------------------------------------------------------------------ Hướng viết lại (chủ dự án chọn)

pub const MUC_DO_THAY_DOI: [&str; 3] = ["it", "vua", "nhieu"];
/// Mã hướng khi chủ dự án tự viết hướng của mình.
pub const HUONG_TU_VIET: &str = "tu_viet";
const GHI_CHU_TOI_DA: usize = 2000;

/// Ba hướng mẫu (0 đồng): dùng khi chủ tọa đang là giả lập hoặc kết luận cũ chưa có hướng.
pub fn huong_mau() -> Vec<Value> {
    vec![
        json!({"ma": "bam_sat", "ten": "Bám sát nguyên tác", "muc_do_thay_doi": "it", "de_xuat": false,
            "mo_ta": "Giữ gần như nguyên sự kiện, thứ tự cảnh và lời thoại; chỉ sửa lỗi logic, mâu thuẫn, câu văn vụng và lỗi đã chốt.",
            "thay_doi_chinh": ["sửa các vấn đề đã chốt có trích dẫn", "làm mượt câu văn, giữ giọng tác giả", "không thêm cảnh mới"],
            "uu_diem": "An toàn, người đọc cũ nhận ra ngay, ít rủi ro lệch nguyên tác.",
            "rui_ro": "Điểm chất lượng tăng ít; đoạn lê thê vẫn còn khi lên phim."}),
        json!({"ma": "nang_nhan_vat", "ten": "Nâng chiều sâu nhân vật và cảm xúc", "muc_do_thay_doi": "vua", "de_xuat": true,
            "mo_ta": "Giữ sự kiện chính, thêm nội tâm, động cơ rõ, đối thoại có giọng riêng từng người, đẩy cao trào cảm xúc.",
            "thay_doi_chinh": ["thêm suy nghĩ và động cơ ở các bước ngoặt", "viết lại thoại cho mỗi nhân vật một giọng", "làm rõ quan hệ giữa các nhân vật"],
            "uu_diem": "Nhân vật đáng nhớ hơn, cân bằng giữa giữ nguyên tác và nâng chất lượng.",
            "rui_ro": "Chương dài hơn; cần kiểm để nội tâm không lấn nhịp truyện."}),
        json!({"ma": "toi_uu_phim", "ten": "Tối ưu nhịp phim", "muc_do_thay_doi": "nhieu", "de_xuat": false,
            "mo_ta": "Nhịp nhanh, cắt tình tiết thừa, ưu tiên cảnh có hình ảnh mạnh, thoại ngắn, mỗi chương kết bằng một móc câu.",
            "thay_doi_chinh": ["cắt hoặc gộp đoạn kể lể", "chuyển miêu tả thành hành động thấy được", "thêm móc cuối chương"],
            "uu_diem": "Dễ chuyển thành kịch bản và shot list, giữ người xem tốt.",
            "rui_ro": "Xa nguyên tác hơn; mất bớt chi tiết người đọc cũ thích."}),
    ]
}

fn ma_huong_hop_le(m: &str) -> bool {
    !m.is_empty()
        && m.len() <= 40
        && m.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn kiem_huong(ds: &Value) -> Vec<String> {
    let Some(a) = ds.as_array() else {
        return vec!["thiếu huong_viet_lai".into()];
    };
    let mut loi = vec![];
    if !(2..=4).contains(&a.len()) {
        loi.push(format!("cần 2 đến 4 hướng viết lại, có {}", a.len()));
    }
    let mut ma = BTreeSet::new();
    for (i, h) in a.iter().enumerate() {
        let m = h["ma"].as_str().unwrap_or("");
        if !ma_huong_hop_le(m) || m == HUONG_TU_VIET {
            loi.push(format!("hướng {}: mã '{m}' không hợp lệ", i + 1));
        } else if !ma.insert(m) {
            loi.push(format!("hướng {}: mã '{m}' bị trùng", i + 1));
        }
        for k in ["ten", "mo_ta"] {
            if rong(&h[k]) {
                loi.push(format!("hướng {}: thiếu {k}", i + 1));
            }
        }
    }
    loi
}

fn rel_huong(lo: &str) -> String {
    format!("{THU_MUC}/hoi_dong/{lo}/huong_chon.json")
}

/// Mã lô hợp lệ: Cxxxxx-yyyyy (chặn đường dẫn lạ).
fn ma_lo_hop_le(lo: &str) -> bool {
    let b = lo.as_bytes();
    b.len() == 12
        && b[0] == b'C'
        && b[6] == b'-'
        && b[1..6].iter().chain(&b[7..]).all(u8::is_ascii_digit)
}

/// Các hướng của lô: của hội đồng (chủ tọa chạy thật, có hướng) hoặc ba hướng mẫu.
fn ds_huong(da: &DuAn, lo: &str) -> (Vec<Value>, &'static str) {
    let ct = doc(da, &rel_hd(lo, "chu_toa"));
    match ct.as_ref().and_then(|c| {
        (c["nguon_tao"] == "claude")
            .then(|| c["ket_luan"]["huong_viet_lai"].as_array().cloned())
            .flatten()
            .filter(|a| !a.is_empty())
    }) {
        Some(a) => (a, "hoi_dong"),
        None => (huong_mau(), "mau"),
    }
}

/// Hướng đã chọn của lô, nếu còn hiệu lực (vẫn nằm trong danh sách hiện tại, hoặc hướng tự viết).
pub fn huong_da_chon(da: &DuAn, lo: &str) -> Option<Value> {
    let c = doc(da, &rel_huong(lo))?;
    if c["huong"]["ma"] == HUONG_TU_VIET {
        return Some(c);
    }
    let (ds, _) = ds_huong(da, lo);
    ds.iter().any(|h| *h == c["huong"]).then_some(c)
}

/// Trạng thái chọn hướng của một lô cho giao diện.
pub fn huong_cua_lo(da: &DuAn, lo: &str) -> Value {
    let (ds, nguon) = ds_huong(da, lo);
    let chon = huong_da_chon(da, lo);
    let cu = doc(da, &rel_huong(lo));
    json!({"nguon": nguon, "ds": ds, "da_chon": chon,
        "het_hieu_luc": chon.is_none() && cu.is_some()})
}

/// Chủ dự án chọn hướng viết lại cho lô `lo` (0 đồng, không gửi gì). `ma_huong` = mã một hướng trong
/// danh sách, hoặc `tu_viet` kèm `ghi_chu` là hướng tự viết. Ghi chú thêm (nếu có) đi kèm hướng vào
/// prompt viết lại. Đổi hướng thì bản viết lại cũ không còn dùng lại được (lần chạy sau viết lại).
pub fn chon_huong(da: &DuAn, lo: &str, ma_huong: &str, ghi_chu: Option<&str>) -> KetQua<Value> {
    if !ma_lo_hop_le(lo) {
        return Err(Loi::DuAn(format!("mã lô lạ: {lo}")));
    }
    let ghi_chu = ghi_chu.map(str::trim).filter(|g| !g.is_empty());
    if ghi_chu.is_some_and(|g| g.chars().count() > GHI_CHU_TOI_DA) {
        return Err(Loi::DuAn(format!("ghi chú dài quá {GHI_CHU_TOI_DA} ký tự")));
    }
    let (ds, nguon) = ds_huong(da, lo);
    let huong = if ma_huong == HUONG_TU_VIET {
        let g = ghi_chu.ok_or_else(|| {
            Loi::DuAn("hướng tự viết cần mô tả: anh muốn viết lại theo hướng nào".into())
        })?;
        json!({"ma": HUONG_TU_VIET, "ten": "Hướng anh tự viết", "mo_ta": g})
    } else {
        ds.iter()
            .find(|h| h["ma"] == ma_huong)
            .cloned()
            .ok_or_else(|| {
                Loi::DuAn(format!(
                    "lô {lo} không có hướng '{ma_huong}'; chọn: {}",
                    ds.iter()
                        .filter_map(|h| h["ma"].as_str())
                        .chain([HUONG_TU_VIET])
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            })?
    };
    let ghi = json!({"lo": lo, "huong": huong, "nguon": if ma_huong == HUONG_TU_VIET { "chu_du_an" } else { nguon },
        "ghi_chu": if ma_huong == HUONG_TU_VIET { Value::Null } else { json!(ghi_chu) }, "luc": bay_gio_utc()});
    let rel = rel_huong(lo);
    ghi_json_nguyen_tu(&da.p(&rel)?, &ghi)?;
    // "Dấu" như kết quả thô: ước tính biết bản viết lại cũ (theo hướng khác) không dùng lại được.
    let sha = sha256_chuoi(&serde_json::to_string(&json!([
        ghi["huong"],
        ghi["ghi_chu"]
    ]))?);
    ghi_json_nguyen_tu(&da.p(&rel_dau(&rel))?, &json!({"sha_ket_qua": sha}))?;
    da.nhat_ky.ghi(
        "hoi_dong_chon_huong",
        json!({"lo": lo, "ma": ghi["huong"]["ma"], "nguon": ghi["nguon"]}),
        None,
        None,
    )?;
    Ok(ghi)
}

// ------------------------------------------------------------------ 3. Viết lại

const HE_THONG_VIET_LAI: &str = "Bạn là nhà văn kiêm biên tập viên, tái biên tập một chương tiểu thuyết tiếng Việt theo phương án hội đồng đã thống nhất, để vừa là tiểu thuyết xuất sắc vừa dễ chuyển thể phim. \
BẮT BUỘC giữ tinh thần cốt lõi, các sự kiện chính, tên riêng và quy luật thế giới đã nêu trong hồ sơ; không tóm tắt, không cắt ngắn chương. \
Nâng cấp theo chỉ dẫn: chiều sâu nhân vật, động cơ, cảm xúc, cao trào, đối thoại tự nhiên có giọng riêng, hình ảnh điện ảnh, sửa lỗi logic và văn phong, bỏ tình tiết thừa đã chốt. \
Giữ nguyên dòng tiêu đề chương ở đầu. van_ban là toàn bộ chương đã viết lại (văn xuôi, xuống dòng giữa các đoạn). \
thay_doi liệt kê các thay đổi chính và lý do. Trả lời bằng tiếng Việt.";

fn rel_van_phong(ten: &str) -> String {
    format!("{THU_MUC}/van_phong/{}.json", goc_ten(ten))
}

fn rel_bien_tap(ten: &str) -> String {
    format!("{THU_MUC}/ban_bien_tap/{}.json", goc_ten(ten))
}

/// Token đầu ra tối đa cho bản viết lại: đủ cho bản dài gấp ~2 lần, trong khoảng 4.000-32.000.
fn token_viet_lai(so_ky_tu: usize, tran: u64) -> u64 {
    ((so_ky_tu as f64 * 0.9).ceil() as u64).clamp(4000, tran.max(4000))
}

fn dong_dau(vb: &str) -> &str {
    vb.lines()
        .map(str::trim)
        .find(|d| !d.is_empty())
        .unwrap_or("")
}

fn kiem_viet_lai(ph: &Value, so_ky_tu_goc: usize) -> Result<(), Vec<String>> {
    let n = ph["van_ban"]
        .as_str()
        .map_or(0, |v| v.trim().chars().count());
    let mut loi = vec![];
    if n * 10 < so_ky_tu_goc * 6 {
        loi.push(format!(
            "bản viết lại {n} ký tự, quá ngắn so với bản gốc {so_ky_tu_goc} (bị tóm tắt hoặc cắt)"
        ));
    }
    if n > so_ky_tu_goc * 5 / 2 + 2000 {
        loi.push(format!("bản viết lại {n} ký tự, dài quá 2,5 lần bản gốc"));
    }
    if loi.is_empty() { Ok(()) } else { Err(loi) }
}

fn chay_viet_lai(cfg: &CauHinh, da: &DuAn, lo: &Lo, that: bool) -> KetQua<Value> {
    let ct = doc(da, &rel_hd(&lo.ma, "chu_toa")).ok_or_else(|| {
        Loi::DuAn(format!(
            "lô {} chưa có kết luận hội đồng: chạy \"phan_bien\" trước",
            lo.ma
        ))
    })?;
    if that && ct["nguon_tao"] != "claude" {
        return Err(Loi::DuAn(format!(
            "kết luận hội đồng lô {} đang là giả lập: chạy lại \"phan_bien\" khi cổng Claude mở",
            lo.ma
        )));
    }
    let huong = huong_da_chon(da, &lo.ma);
    if that && huong.is_none() {
        return Err(Loi::DuAn(format!(
            "lô {} chưa chọn hướng viết lại: vào tab Thẩm định truyện chọn một hướng (hoặc lệnh hoi-dong-chon-huong), rồi chạy Viết lại",
            lo.ma
        )));
    }
    let hd = cau_hinh_hd(cfg);
    let k = &ct["ket_luan"];
    let bible = bible_lo(da, lo);
    // Tên nhân vật chính của lô: đo Style DNA (giọng từng nhân vật) và kiểm không mất tên khi viết lại.
    let mut dem_ten = BTreeMap::new();
    for (_, v) in &lo.chuong {
        for (t, n) in dem_ten_rieng(v) {
            *dem_ten.entry(t).or_insert(0) += n;
        }
    }
    let ten_lo = van_phong::ten_chinh(&dem_ten, 10);
    let mut ds = vec![];
    let mut duoi_truoc = String::new();
    for (vi_tri, (ten, goc)) in lo.chuong.iter().enumerate() {
        let n = goc.chars().count();
        let mut khong_bang_chung: Vec<Value> = vec![];
        let v = if that {
            let chi_dan: Vec<&Value> = k["chi_dan_viet_lai"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|x| x["chuong"] == ten.as_str())
                .collect();
            // Chỉ chuyển cho người viết lại các vấn đề có trích dẫn kiểm được trong chương:
            // phê bình không có bằng chứng không được làm đổi bản biên tập.
            let van_de: Vec<&Value> = k["van_de_chot"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|x| x["chuong"] == ten.as_str() && x["kiem_duoc"] != false)
                .collect();
            // Phương án và chỉ dẫn là văn xuôi, không có trích dẫn để đối chiếu máy. Vì vậy người viết
            // lại được báo rõ các phê bình đã bị loại vì không có bằng chứng, để không làm theo chúng
            // dù chỉ dẫn có nhắc lại; danh sách này được ghi vào bản biên tập để chủ dự án xem.
            let loai_bo: Vec<Value> = k["van_de_chot"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|x| x["chuong"] == ten.as_str() && x["kiem_duoc"] == false)
                .map(|x| json!({"mo_ta": x["mo_ta"], "trich_dan": x["trich_dan"]}))
                .collect();
            khong_bang_chung = loai_bo.clone();
            let dna = van_phong::tom_tat_cho_prompt(&van_phong::style_dna(goc, &ten_lo));
            let h = huong.as_ref().map_or(
                Value::Null,
                |c| json!({"huong": c["huong"], "ghi_chu_chu_du_an": c["ghi_chu"]}),
            );
            let nd = format!(
                "{dna}\n\nHƯỚNG VIẾT LẠI CHỦ DỰ ÁN ĐÃ CHỌN (bắt buộc làm theo; phương án hay chỉ dẫn mâu thuẫn với hướng này thì theo hướng này, nhưng vẫn giữ tinh thần cốt lõi) (JSON):\n{}\n\nPhương án hội đồng (JSON):\n{}\n\nChỉ dẫn cho chương này:\n{}\n\nVấn đề đã chốt của chương (JSON):\n{}\n\nPhê bình BỊ LOẠI vì trích dẫn không có trong chương (KHÔNG được sửa theo các điểm này, kể cả khi phương án hay chỉ dẫn nhắc lại; mọi thay đổi phải dựa vào vấn đề đã chốt ở trên hoặc giữ nguyên bản gốc) (JSON):\n{}\n\nHồ sơ phân tích lô (JSON):\n{}\n{}{}\n=== Chương gốc ({ten}) ===\n{goc}\n",
                serde_json::to_string(&h)?,
                serde_json::to_string(&k["phuong_an"])?,
                chi_dan
                    .iter()
                    .map(|x| x["chi_dan"].as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
                    .join("\n"),
                serde_json::to_string(&van_de)?,
                serde_json::to_string(&loai_bo)?,
                serde_json::to_string(&bible)?,
                if duoi_truoc.is_empty() {
                    String::new()
                } else {
                    format!("\nĐoạn cuối chương trước (đã viết lại, để nối mạch):\n{duoi_truoc}\n")
                },
                match crate::bien_tap_van::cho_viet_lai(da, ten, goc) {
                    Some(ds) => format!(
                        "\nCác chỗ văn biên tập viên đã đánh dấu thiếu tự nhiên (trích nguyên văn bản gốc; sửa đúng những chỗ này theo gợi ý, vẫn giữ sự kiện và giọng tác giả) (JSON):\n{}\n",
                        serde_json::to_string(&ds)?
                    ),
                    None => String::new(),
                },
            );
            let mut c = hd.viet_lai.clone();
            c.max_tokens = token_viet_lai(n, hd.viet_lai.max_tokens);
            let schema = doi_tuong(json!({"van_ban": chuoi(),
                "thay_doi": mang(doi_tuong(json!({"loai": liet_ke(&LOAI_THAY_DOI), "mo_ta": chuoi(), "ly_do": chuoi()})))}));
            let rq = tao_request(
                &c,
                &format!("{HE_THONG_VIET_LAI} {}", van_phong::LUAT_VIET),
                nd,
                schema,
            );
            let (kq, job, model) = goi_claude(
                cfg,
                da,
                "viet_lai",
                Box::new(move |p| kiem_viet_lai(p, n)),
                ten,
                "tao_tai_san_noi_bo",
                rq,
                &dep_viet_lai(&lo.ma, &lo.ten_chuong(), vi_tri),
            )?;
            let mut vb = kq["van_ban"].as_str().unwrap_or("").trim().to_string();
            let tieu_de = dong_dau(goc);
            if !tieu_de.is_empty() && dong_dau(&vb) != tieu_de {
                vb = format!("{tieu_de}\n\n{vb}");
            }
            json!({"chuong": ten, "lo": lo.ma, "nguon_tao": "claude", "model": model, "job_id": job,
                "sha256_goc": sha256_chuoi(goc), "van_ban": vb, "thay_doi": kq["thay_doi"],
                "phe_binh_bi_loai": khong_bang_chung, "huong": huong.as_ref().map(|c| c["huong"].clone())})
        } else {
            let vb: String = goc
                .lines()
                .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
                .collect::<Vec<_>>()
                .join("\n");
            json!({"chuong": ten, "lo": lo.ma, "nguon_tao": "gia_lap", "sha256_goc": sha256_chuoi(goc), "van_ban": vb.trim(),
                "thay_doi": [{"loai": "van_phong", "mo_ta": "chỉ chuẩn hóa khoảng trắng", "ly_do": "giả lập: KHÔNG phải bản viết lại"}]})
        };
        ghi_cuoi(da, &rel_bien_tap(ten), &v)?;
        let cuoi = doc(da, &rel_bien_tap(ten)).unwrap_or(v);
        let vb = cuoi["van_ban"].as_str().unwrap_or("");
        ghi_van_ban_nguyen_tu(
            &da.p(&format!("{THU_MUC}/ban_bien_tap/{}.txt", goc_ten(ten)))?,
            vb,
        )?;
        // Kiểm độ lệch văn phong so với Style DNA bản gốc (0 đồng): bằng chứng cho biên tập viên và giám khảo.
        let kvp = van_phong::so_sanh(goc, vb, &ten_lo);
        let mut luu = kvp.clone();
        luu["chuong"] = json!(ten);
        luu["nguon_ban_moi"] = cuoi["nguon_tao"].clone();
        luu["sha256_ban_moi"] = json!(sha256_chuoi(vb));
        ghi_json_nguyen_tu(&da.p(&rel_van_phong(ten))?, &luu)?;
        let ky_tu: Vec<char> = vb.chars().collect();
        duoi_truoc = ky_tu[ky_tu.len().saturating_sub(1500)..].iter().collect();
        ds.push(json!({"chuong": ten, "nguon_tao": cuoi["nguon_tao"], "ky_tu_goc": n, "ky_tu_moi": ky_tu.len(),
            "diem_tu_nhien_may": kvp["diem_tu_nhien_may"], "loi_van_phong": kvp["phat_hien"].as_array().map_or(0, Vec::len)}));
    }
    Ok(json!({"chuong": ds}))
}

/// Style DNA từng chương trong phạm vi, kèm độ lệch của bản biên tập (nếu có và còn khớp bản gốc). 0 đồng.
pub fn van_phong_pham_vi(da: &DuAn, pv: PhamVi) -> KetQua<Value> {
    kiem_dau_vao(da, "kich_ban")?;
    let ds = da.chuong_nguon();
    let mut chuong = vec![];
    for ten in &ds[pv.tu - 1..pv.den] {
        chuong.push((ten.clone(), da.doc_chuong(ten)?.0));
    }
    let mut dem = BTreeMap::new();
    for (_, v) in &chuong {
        for (t, n) in dem_ten_rieng(v) {
            *dem.entry(t).or_insert(0) += n;
        }
    }
    let ten = van_phong::ten_chinh(&dem, 10);
    let ket: Vec<Value> = chuong
        .iter()
        .map(|(t, goc)| {
            let lech = doc_bien_tap(da, t, goc).map(|b| {
                let mut v = van_phong::so_sanh(goc, b["van_ban"].as_str().unwrap_or(""), &ten);
                v["nguon_ban_moi"] = b["nguon_tao"].clone();
                if let Some(o) = v.as_object_mut() {
                    o.remove("dna_goc");
                    o.remove("dna_moi");
                }
                v
            });
            json!({"chuong": t, "style_dna": van_phong::style_dna(goc, &ten), "do_lech_ban_bien_tap": lech})
        })
        .collect();
    Ok(json!({"tu": pv.tu, "den": pv.den, "ten_nhan_vat_do_giong": ten, "chuong": ket}))
}

/// Bản biên tập hợp lệ của một chương: còn khớp bản gốc hiện tại (hash).
fn doc_bien_tap(da: &DuAn, ten: &str, goc: &str) -> Option<Value> {
    doc(da, &rel_bien_tap(ten)).filter(|v| v["sha256_goc"] == sha256_chuoi(goc).as_str())
}

// ------------------------------------------------------------------ 4. Chấm điểm (QA)

fn he_thong_giam_khao(vai: &str) -> String {
    let ds: String = TIEU_CHI
        .iter()
        .map(|t| {
            format!(
                "- {} ({}, trọng số {}%): {}\n",
                t.ma, t.ten, t.trong_so, t.cau_hoi
            )
        })
        .collect();
    format!(
        "Bạn là {vai}, làm giám khảo ĐỘC LẬP chấm chất lượng văn bản tiểu thuyết tiếng Việt theo thang 10, mục tiêu 9,5–10. \
Chấm đúng 11 tiêu chí sau, mỗi tiêu chí một lần:\n{ds}\nThang mốc: {}\n\
Quy tắc: không nâng điểm để khích lệ; 9,5 trở lên chỉ khi không còn lỗi P0, P1, P2. \
Mỗi tiêu chí: ít nhất 2 bang_chung là trích dẫn NGUYÊN VĂN ngắn từ văn bản (máy đối chiếu từng chữ, trích bịa bị loại và tiêu chí bị hạ điểm); \
liệt kê mọi lỗi tìm thấy kèm trích dẫn nguyên văn và de_xuat_sua cụ thể. \
Máy sẽ tự áp trần: lỗi P0 → tối đa 4, P1 → 7, P2 → 9 (hai lỗi P2 → 8,5), thiếu trích dẫn kiểm được → tối đa 7. Trả lời bằng tiếng Việt.",
        cham_diem::THANG_MOC
    )
}

fn schema_giam_khao(chuong: &[String]) -> Value {
    let ch: Vec<&str> = chuong.iter().map(String::as_str).collect();
    doi_tuong(json!({
        "nhan_xet_chung": chuoi(),
        "tieu_chi": mang(doi_tuong(json!({"ma": liet_ke(&cham_diem::ma_tieu_chi()), "diem": {"type": "number"}, "nhan_xet": chuoi(),
            "bang_chung": mang(doi_tuong(json!({"trich_dan": chuoi(), "chuong": liet_ke(&ch)}))),
            "loi": mang(doi_tuong(json!({"muc_do": liet_ke(&MUC_DO), "chuong": liet_ke(&ch), "trich_dan": chuoi(), "mo_ta": chuoi(), "de_xuat_sua": chuoi()})))}))),
    }))
}

fn kiem_giam_khao(ph: &Value) -> Result<(), Vec<String>> {
    let mut loi = vec![];
    for t in &TIEU_CHI {
        let ds: Vec<&Value> = ph["tieu_chi"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|x| x["ma"] == t.ma)
            .collect();
        match ds.as_slice() {
            [x] => {
                if x["diem"]
                    .as_f64()
                    .is_none_or(|d| !(0.0..=10.0).contains(&d))
                {
                    loi.push(format!("{}: điểm phải từ 0 đến 10", t.ma));
                }
                loi.extend(kiem_van_de(&x["loi"], t.ma));
            }
            [] => loi.push(format!("thiếu tiêu chí {}", t.ma)),
            _ => loi.push(format!("tiêu chí {} chấm hai lần", t.ma)),
        }
    }
    if loi.is_empty() { Ok(()) } else { Err(loi) }
}

fn rel_cham(lo: &str) -> String {
    format!("{THU_MUC}/cham_diem/{lo}.json")
}

/// Chấm một phiên bản (gốc hoặc biên tập) của lô bằng các giám khảo; trả kết quả đã tổng hợp.
fn cham_mot_ban(
    cfg: &CauHinh,
    da: &DuAn,
    lo: &Lo,
    ban: &str,
    chuong: &[(String, String)],
    that: bool,
    ban_that: bool,
) -> KetQua<Value> {
    let vb = VanBanCham::moi(chuong);
    let ten: Vec<String> = chuong.iter().map(|(t, _)| t.clone()).collect();
    let mut ket = vec![];
    let mut tho = vec![];
    if that {
        let hd = cau_hinh_hd(cfg);
        for (gk, c) in GIAM_KHAO.iter().zip(&hd.giam_khao) {
            let nd = format!(
                "Văn bản cần chấm (lô {}, {} chương):\n{}",
                lo.ma,
                chuong.len(),
                noi_chuong(lo, chuong)
            );
            let rq = tao_request(c, &he_thong_giam_khao(gk.vai), nd, schema_giam_khao(&ten));
            let (kq, job, model) = goi_claude(
                cfg,
                da,
                "giam_khao",
                Box::new(kiem_giam_khao),
                &format!("{}:{ban}:{}", lo.ma, gk.ma),
                "phan_tich_noi_bo",
                rq,
                &dep_giam_khao(ban, &ten),
            )?;
            tho.push(json!({"giam_khao": gk.ma, "model": model, "job_id": job, "nhan_xet_chung": kq["nhan_xet_chung"]}));
            ket.push((
                gk.ma.to_string(),
                cham_diem::chuan_hoa_giam_khao(&kq, &vb, false),
            ));
        }
    } else {
        let mut ten_rieng = BTreeMap::new();
        for (_, v) in chuong {
            for (t, n) in dem_ten_rieng(v) {
                *ten_rieng.entry(t).or_insert(0) += n;
            }
        }
        let may = cham_diem::giam_khao_may(chuong, &cham_diem::phat_hien_may(chuong, &ten_rieng));
        tho.push(json!({"giam_khao": "may", "nhan_xet_chung": may["nhan_xet_chung"]}));
        ket.push((
            "may".to_string(),
            cham_diem::chuan_hoa_giam_khao(&may, &vb, true),
        ));
    }
    let mut kq = cham_diem::tong_hop(&ket, that && ban_that);
    kq["giam_khao"] = json!(tho);
    kq["chi_so"] = cham_diem::chi_so(chuong);
    kq["ban"] = json!(ban);
    Ok(kq)
}

fn chay_cham_diem(cfg: &CauHinh, da: &DuAn, lo: &Lo, that: bool) -> KetQua<Value> {
    let goc = cham_mot_ban(cfg, da, lo, "goc", &lo.chuong, that, true)?;
    // Bản biên tập: chỉ chấm khi cả lô đã có (và khớp bản gốc). Chạy thật thì cần bản viết lại thật.
    let bt: Option<Vec<(String, String, bool)>> = lo
        .chuong
        .iter()
        .map(|(t, g)| {
            doc_bien_tap(da, t, g).map(|v| {
                (
                    t.clone(),
                    v["van_ban"].as_str().unwrap_or("").to_string(),
                    v["nguon_tao"] == "claude",
                )
            })
        })
        .collect();
    let mut ghi_chu = vec![];
    let bien_tap = match bt {
        None => {
            ghi_chu.push("chưa có bản biên tập đủ cả lô: chỉ chấm bản gốc".to_string());
            None
        }
        Some(ds) if that && ds.iter().any(|x| !x.2) => {
            ghi_chu.push(
                "bản biên tập đang là giả lập: không chấm thật (tránh tốn tiền vô ích)".to_string(),
            );
            None
        }
        Some(ds) => {
            let ban_that = ds.iter().all(|x| x.2);
            let ch: Vec<(String, String)> = ds.into_iter().map(|(t, v, _)| (t, v)).collect();
            Some(cham_mot_ban(cfg, da, lo, "bien_tap", &ch, that, ban_that)?)
        }
    };
    let so_sanh = bien_tap.as_ref().map(|b| cham_diem::so_sanh(&goc, b));
    // Độ lệch văn phong từng chương (máy, đã tính lúc viết lại): đưa vào báo cáo chấm điểm cạnh điểm giám khảo.
    let van_phong: Vec<Value> = lo
        .chuong
        .iter()
        .filter_map(|(t, _)| doc(da, &rel_van_phong(t)).map(|v| json!({"chuong": t,
            "diem_tu_nhien_may": v["diem_tu_nhien_may"], "co_loi_nang": v["co_loi_nang"],
            "phat_hien": v["phat_hien"].as_array().map(|a| a.iter().map(|x| json!({"muc_do": x["muc_do"], "loai": x["loai"], "mo_ta": x["mo_ta"]})).collect::<Vec<_>>())})))
        .collect();
    let kq = json!({"lo": lo.ma, "chuong": lo.ten_chuong(), "luc": bay_gio_utc(), "nguon_tao": if that { "claude" } else { "gia_lap" },
        "goc": goc, "bien_tap": bien_tap, "so_sanh": so_sanh, "do_lech_van_phong": van_phong, "ghi_chu": ghi_chu,
        "khung": {"muc_tieu": cham_diem::MUC_TIEU, "san_moi_tieu_chi": cham_diem::SAN_MOI_TIEU_CHI, "lech_toi_da": cham_diem::LECH_TOI_DA,
            "tieu_chi": TIEU_CHI.iter().map(|t| json!({"ma": t.ma, "ten": t.ten, "trong_so": t.trong_so, "cau_hoi": t.cau_hoi})).collect::<Vec<_>>()}});
    ghi_cuoi(da, &rel_cham(&lo.ma), &kq)?;
    let cuoi = doc(da, &rel_cham(&lo.ma)).unwrap_or(kq);
    ghi_van_ban_nguyen_tu(
        &da.p(&format!("{THU_MUC}/cham_diem/{}.md", lo.ma))?,
        &cham_md(&cuoi),
    )?;
    let tom = |v: &Value| json!({"diem_tong": v["diem_tong"], "diem_tham_khao": v["diem_tham_khao"], "dat_muc_tieu": v["dat_muc_tieu"]});
    Ok(
        json!({"goc": tom(&cuoi["goc"]), "bien_tap": cuoi["bien_tap"].is_object().then(|| tom(&cuoi["bien_tap"])), "nguon_tao": cuoi["nguon_tao"]}),
    )
}

fn cham_md(kq: &Value) -> String {
    let s = |v: &Value| match v {
        Value::Null => "—".to_string(),
        Value::String(x) => x.clone(),
        x => x.to_string(),
    };
    let mut md = format!(
        "# Chấm điểm chất lượng - lô {}\n\nNguồn: {}. Mục tiêu {} (mọi tiêu chí ≥ {}). Điểm đã qua luật chuẩn hóa: chỉ bị hạ, không bao giờ được nâng.\n",
        s(&kq["lo"]),
        s(&kq["nguon_tao"]),
        cham_diem::MUC_TIEU,
        cham_diem::SAN_MOI_TIEU_CHI
    );
    for g in kq["ghi_chu"].as_array().into_iter().flatten() {
        md.push_str(&format!("\n> {}\n", s(g)));
    }
    for (k, ten) in [("goc", "Bản gốc"), ("bien_tap", "Bản biên tập")] {
        let b = &kq[k];
        if !b.is_object() {
            continue;
        }
        md.push_str(&format!(
            "\n## {ten}: {} điểm ({})\n\n",
            s(&b["diem_tong"]),
            s(&b["xep_loai"])
        ));
        if b["diem_tong"].is_null() {
            md.push_str(&format!(
                "Điểm tham khảo trên các tiêu chí đo được: {}\n\n",
                s(&b["diem_tham_khao"])
            ));
        }
        md.push_str(if b["dat_muc_tieu"] == true {
            "**ĐẠT mục tiêu.**\n\n"
        } else {
            "**Chưa đạt:** "
        });
        if b["dat_muc_tieu"] != true {
            md.push_str(&format!(
                "{}\n\n",
                b["ly_do_chua_dat"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(s)
                    .collect::<Vec<_>>()
                    .join("; ")
            ));
        }
        md.push_str(
            "| Tiêu chí | Trọng số | Điểm | Lệch GK | Trần đã áp |\n|---|---|---|---|---|\n",
        );
        for t in b["tieu_chi"].as_array().into_iter().flatten() {
            let tran: Vec<String> = t["theo_giam_khao"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|g| g["ly_do_tran"].as_array().cloned().unwrap_or_default())
                .map(|x| s(&x))
                .collect();
            md.push_str(&format!(
                "| {} | {}% | {}{} | {} | {} |\n",
                s(&t["ten"]),
                s(&t["trong_so"]),
                s(&t["diem"]),
                if t["bat_dong"] == true { " ⚠" } else { "" },
                s(&t["do_lech_giam_khao"]),
                tran.join("; ")
            ));
        }
        md.push_str("\n### Kế hoạch nâng điểm (ưu tiên trước)\n");
        for p in b["ke_hoach_nang_diem"].as_array().into_iter().flatten() {
            md.push_str(&format!(
                "\n**{}** (đang {}, cần thêm {})\n",
                s(&p["ten"]),
                s(&p["diem"]),
                s(&p["can_them"])
            ));
            for v in p["viec"].as_array().into_iter().flatten() {
                md.push_str(&format!(
                    "- {} [{}] {} — “{}” → {}\n",
                    s(&v["muc_do"]),
                    s(&v["chuong"]),
                    s(&v["van_de"]),
                    s(&v["trich_dan"]),
                    s(&v["sua"])
                ));
            }
        }
    }
    if let Some(ss) = kq["so_sanh"].as_object() {
        md.push_str(&format!(
            "\n## So sánh\n\nGốc {} → biên tập {}.\n",
            s(&ss["tong_goc"]),
            s(&ss["tong_bien_tap"])
        ));
        let tut = ss["tieu_chi_tut"].as_array().cloned().unwrap_or_default();
        if !tut.is_empty() {
            md.push_str(&format!(
                "\n⚠ Tiêu chí bị TỤT sau biên tập: {}\n",
                tut.iter().map(s).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    let vp = kq["do_lech_van_phong"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !vp.is_empty() {
        md.push_str("\n## Độ lệch văn phong so với Style DNA bản gốc (máy đo)\n");
        for c in &vp {
            md.push_str(&format!(
                "\n### {} - điểm tự nhiên {}{}\n",
                s(&c["chuong"]),
                s(&c["diem_tu_nhien_may"]),
                if c["co_loi_nang"] == true {
                    " ⚠ có lỗi nặng"
                } else {
                    ""
                }
            ));
            for x in c["phat_hien"].as_array().into_iter().flatten() {
                md.push_str(&format!("- [{}] {}\n", s(&x["muc_do"]), s(&x["mo_ta"])));
            }
        }
    }
    md
}

// ------------------------------------------------------------------ 5. Hồ sơ tiền kỳ (0 đồng)

const TRUONG_NV: [&str; 9] = [
    "vai_tro",
    "tuoi",
    "ngoai_hinh",
    "trang_phuc",
    "tinh_cach",
    "tam_ly",
    "dong_co",
    "qua_khu",
    "quan_he",
];

fn them_gia_tri(o: &mut Value, k: &str, gt: &Value, chuong: &str) {
    let Some(g) = gt.as_str().map(str::trim).filter(|g| !g.is_empty()) else {
        return;
    };
    let ds = o[k].as_array_mut().expect("mảng");
    if let Some(x) = ds.iter_mut().find(|x| x["gia_tri"] == g) {
        x["chuong"]
            .as_array_mut()
            .expect("mảng")
            .push(json!(chuong));
    } else {
        ds.push(json!({"gia_tri": g, "chuong": [chuong]}));
    }
}

pub fn xuat_ho_so(da: &DuAn, pv: PhamVi, co_lo: usize) -> KetQua<Value> {
    // Đọc nguồn và ghi hồ sơ dẫn xuất: kiểm nguồn nguyên vẹn và hồ sơ quyền trước (fail-closed).
    kiem_dau_vao(da, "kich_ban")?;
    let ds = da.chuong_nguon();
    let chuong: Vec<&String> = ds[pv.tu - 1..pv.den].iter().collect();
    let mut nv: BTreeMap<String, Value> = BTreeMap::new();
    let mut dia_diem: BTreeMap<String, Value> = BTreeMap::new();
    let mut vat: BTreeMap<String, Value> = BTreeMap::new();
    let (mut thoi_dai, mut quy_luat, mut tom_tat) = (json!({"v": []}), json!({"v": []}), vec![]);
    let (mut timeline, mut canh) = (vec![], vec![]);
    let (mut thieu, mut gia_lap) = (vec![], vec![]);
    for (i, ten) in chuong.iter().enumerate() {
        let so = pv.tu + i;
        let Some(p) = doc_phan_tich(da, ten) else {
            thieu.push((*ten).clone());
            continue;
        };
        if p["nguon_tao"] != "claude" {
            gia_lap.push((*ten).clone());
        }
        let d = &p["du_lieu"];
        tom_tat.push(json!({"chuong": ten, "tom_tat": d["tom_tat"]}));
        for n in d["nhan_vat"].as_array().into_iter().flatten() {
            let Some(t) = n["ten"].as_str().map(str::trim).filter(|t| !t.is_empty()) else {
                continue;
            };
            let o = nv.entry(t.to_string()).or_insert_with(|| {
                let mut o = json!({"ten": t, "so_lan_nhac": 0, "xuat_hien": [], "hanh_trinh": []});
                for k in TRUONG_NV {
                    o[k] = json!([]);
                }
                o
            });
            o["so_lan_nhac"] = json!(
                o["so_lan_nhac"].as_u64().unwrap_or(0)
                    + n["so_lan_nhac"].as_u64().unwrap_or(1).max(1)
            );
            o["xuat_hien"]
                .as_array_mut()
                .expect("mảng")
                .push(json!(ten));
            for k in TRUONG_NV {
                them_gia_tri(o, k, &n[k], ten);
            }
            if !rong(&n["thay_doi_trong_chuong"]) {
                o["hanh_trinh"]
                    .as_array_mut()
                    .expect("mảng")
                    .push(json!({"chuong": ten, "thay_doi": n["thay_doi_trong_chuong"]}));
            }
        }
        for b in d["boi_canh"].as_array().into_iter().flatten() {
            let Some(t) = b["ten"].as_str().map(str::trim).filter(|t| !t.is_empty()) else {
                continue;
            };
            let o = dia_diem.entry(t.to_string()).or_insert_with(
                || json!({"ten": t, "mo_ta": [], "kien_truc": [], "thoi_diem": [], "chuong": []}),
            );
            for k in ["mo_ta", "kien_truc", "thoi_diem"] {
                them_gia_tri(o, k, &b[k], ten);
            }
            o["chuong"].as_array_mut().expect("mảng").push(json!(ten));
        }
        for b in d["dao_cu"].as_array().into_iter().flatten() {
            let Some(t) = b["ten"].as_str().map(str::trim).filter(|t| !t.is_empty()) else {
                continue;
            };
            let o = vat.entry(t.to_string()).or_insert_with(
                || json!({"ten": t, "loai": [], "mo_ta": [], "chu_so_huu": [], "chuong": []}),
            );
            for k in ["loai", "mo_ta", "chu_so_huu"] {
                them_gia_tri(o, k, &b[k], ten);
            }
            o["chuong"].as_array_mut().expect("mảng").push(json!(ten));
        }
        them_gia_tri(&mut thoi_dai, "v", &d["thoi_dai"], ten);
        for q in d["quy_luat_the_gioi"].as_array().into_iter().flatten() {
            them_gia_tri(&mut quy_luat, "v", q, ten);
        }
        let mut sk: Vec<&Value> = d["su_kien"].as_array().into_iter().flatten().collect();
        sk.sort_by_key(|x| x["thu_tu"].as_u64().unwrap_or(0));
        for x in sk {
            timeline.push(
                json!({"id": format!("E{:05}", timeline.len() + 1), "chuong": ten, "so_chuong": so,
                "mo_ta": x["mo_ta"], "nhan_vat": x["nhan_vat"], "dia_diem": x["dia_diem"]}),
            );
        }
        for x in d["phan_canh"].as_array().into_iter().flatten() {
            let mut c = x.clone();
            c["id"] = json!(format!("C{so:05}-S{:02}", x["so"].as_u64().unwrap_or(0)));
            c["chuong"] = json!(ten);
            canh.push(c);
        }
    }
    // Mâu thuẫn cần người duyệt.
    let mut mau_thuan = vec![];
    for (t, o) in &nv {
        if o["tuoi"].as_array().is_some_and(|a| a.len() > 1) {
            mau_thuan.push(json!({"muc_do": "P2", "doi_tuong": t, "loai": "tuoi", "mo_ta": "tuổi khác nhau giữa các chương", "gia_tri": o["tuoi"]}));
        }
        if o["ngoai_hinh"].as_array().is_some_and(|a| a.len() > 1) {
            mau_thuan.push(json!({"muc_do": "P3", "doi_tuong": t, "loai": "ngoai_hinh", "mo_ta": "ngoại hình mô tả khác nhau: chọn một bản chuẩn để vẽ", "gia_tri": o["ngoai_hinh"]}));
        }
    }
    let mut nhom: BTreeMap<String, Vec<&String>> = BTreeMap::new();
    for t in nv.keys() {
        nhom.entry(cham_diem::bo_dau(t).to_lowercase())
            .or_default()
            .push(t);
    }
    for ds in nhom.values().filter(|d| d.len() > 1) {
        mau_thuan.push(json!({"muc_do": "P2", "doi_tuong": ds, "loai": "ten", "mo_ta": "cùng một tên nhưng viết khác dấu"}));
    }
    let mut ds_nv: Vec<Value> = nv.into_values().collect();
    ds_nv.sort_by(|a, b| {
        b["so_lan_nhac"]
            .as_u64()
            .cmp(&a["so_lan_nhac"].as_u64())
            .then(a["ten"].to_string().cmp(&b["ten"].to_string()))
    });
    for (i, n) in ds_nv.iter_mut().enumerate() {
        n["id"] = json!(format!("nv_{:03}", i + 1));
    }
    let mut nhom_vat: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for v in vat.into_values() {
        let loai = v["loai"][0]["gia_tri"]
            .as_str()
            .unwrap_or("khac")
            .to_string();
        nhom_vat.entry(loai).or_default().push(v);
    }
    let pham_vi = json!({"tu": pv.tu, "den": pv.den, "so_chuong": chuong.len(), "chua_phan_tich": thieu, "con_gia_lap": gia_lap});
    let luc = bay_gio_utc();
    let tep = [
        (
            "character_bible",
            json!({"loai": "character_bible", "nhan_vat": ds_nv}),
        ),
        (
            "world_bible",
            json!({"loai": "world_bible", "thoi_dai": thoi_dai["v"], "quy_luat_the_gioi": quy_luat["v"], "tom_tat_chuong": tom_tat}),
        ),
        (
            "prop_bible",
            json!({"loai": "prop_bible", "nhom": nhom_vat}),
        ),
        (
            "location_bible",
            json!({"loai": "location_bible", "dia_diem": dia_diem.into_values().collect::<Vec<_>>()}),
        ),
        ("timeline", json!({"loai": "timeline", "su_kien": timeline})),
        (
            "scene_breakdown",
            json!({"loai": "scene_breakdown", "phan_canh": canh}),
        ),
        (
            "mau_thuan",
            json!({"loai": "mau_thuan_cho_duyet", "ds": mau_thuan}),
        ),
    ];
    for (ten, v) in &tep {
        let mut v = v.clone();
        v["pham_vi"] = pham_vi.clone();
        v["tao_luc"] = json!(luc);
        ghi_json_nguyen_tu(&da.p(&format!("{THU_MUC_HO_SO}/{ten}.json"))?, &v)?;
    }
    // Tiểu thuyết đã biên tập: tệp .txt nhập lại được làm dự án mới (giữ dòng "Chương N: ...").
    let mut tieu_thuyet = vec![];
    let (mut da_bien_tap, mut chua_bien_tap, mut bt_gia_lap) = (0, vec![], vec![]);
    for ten in &chuong {
        let goc = da.doc_chuong(ten)?.0;
        match doc_bien_tap(da, ten, &goc) {
            Some(v) => {
                da_bien_tap += 1;
                if v["nguon_tao"] != "claude" {
                    bt_gia_lap.push((*ten).clone());
                }
                tieu_thuyet.push(v["van_ban"].as_str().unwrap_or("").trim().to_string());
            }
            None => {
                chua_bien_tap.push((*ten).clone());
                tieu_thuyet.push(goc.trim().to_string());
            }
        }
    }
    if da_bien_tap > 0 {
        ghi_van_ban_nguyen_tu(
            &da.p(&format!("{THU_MUC}/tieu_thuyet_bien_tap.txt"))?,
            &(tieu_thuyet.join("\n\n") + "\n"),
        )?;
    }
    // Điểm từng lô trong phạm vi.
    let co_lo = co_lo.max(1);
    let lo_hien_tai: BTreeSet<String> = (pv.tu..=pv.den)
        .step_by(co_lo)
        .map(|i| format!("C{i:05}-{:05}", (i + co_lo - 1).min(pv.den)))
        .collect();
    let mut diem = vec![];
    if let Ok(rd) = std::fs::read_dir(da.p(&format!("{THU_MUC}/cham_diem"))?) {
        let mut ten: Vec<String> = rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|t| t.ends_with(".json"))
            .collect();
        ten.sort();
        for t in ten {
            let ma = t.trim_end_matches(".json");
            // Chỉ lấy đúng các lô của cách chia hiện tại trong phạm vi (lô cũ chia khác bị bỏ qua).
            let trong = lo_hien_tai.contains(ma);
            if let (true, Some(v)) = (trong, doc(da, &rel_cham(ma))) {
                let tom = |b: &Value| {
                    b.is_object().then(|| {
                        json!({"diem_tong": b["diem_tong"], "diem_tham_khao": b["diem_tham_khao"],
                    "dat_muc_tieu": b["dat_muc_tieu"], "xep_loai": b["xep_loai"]})
                    })
                };
                diem.push(json!({"lo": ma, "nguon_tao": v["nguon_tao"], "goc": tom(&v["goc"]), "bien_tap": tom(&v["bien_tap"])}));
            }
        }
    }
    let (da_chi, giu) = chi_phi::tong_chi_tu_nhat_ky(&da.nhat_ky.doc()?.su_kien);
    let bao_cao = json!({"loai": "bao_cao_tien_ky", "tao_luc": luc, "pham_vi": pham_vi,
        "so_luong": {"nhan_vat": tep[0].1["nhan_vat"].as_array().map_or(0, Vec::len), "dia_diem": tep[3].1["dia_diem"].as_array().map_or(0, Vec::len),
            "vat_pham": tep[2].1["nhom"].as_object().map_or(0, |m| m.values().map(|v| v.as_array().map_or(0, Vec::len)).sum()),
            "su_kien": tep[4].1["su_kien"].as_array().map_or(0, Vec::len), "phan_canh": tep[5].1["phan_canh"].as_array().map_or(0, Vec::len),
            "mau_thuan": tep[6].1["ds"].as_array().map_or(0, Vec::len)},
        "bien_tap": {"da_bien_tap": da_bien_tap, "chua_bien_tap": chua_bien_tap, "con_gia_lap": bt_gia_lap,
            "tep": (da_bien_tap > 0).then(|| format!("{THU_MUC}/tieu_thuyet_bien_tap.txt"))},
        "diem": diem, "chi_phi_du_an_usd": {"da_chi": da_chi, "dang_giu": giu},
        "tep_ho_so": tep.iter().map(|(t, _)| format!("{THU_MUC_HO_SO}/{t}.json")).collect::<Vec<_>>()});
    ghi_json_nguyen_tu(
        &da.p(&format!("{THU_MUC}/bao_cao_tong_hop.json"))?,
        &bao_cao,
    )?;
    ghi_van_ban_nguyen_tu(
        &da.p(&format!("{THU_MUC_HO_SO}/README.md"))?,
        &ho_so_md(da, &bao_cao, &tep),
    )?;
    Ok(bao_cao)
}

fn ho_so_md(da: &DuAn, bc: &Value, tep: &[(&str, Value)]) -> String {
    let s = |v: &Value| match v {
        Value::Null => "—".to_string(),
        Value::String(x) => x.clone(),
        x => x.to_string(),
    };
    let gt = |v: &Value| {
        v.as_array()
            .into_iter()
            .flatten()
            .map(|x| s(&x["gia_tri"]))
            .collect::<Vec<_>>()
            .join("; ")
    };
    let pv = &bc["pham_vi"];
    let mut md = format!(
        "# Hồ sơ tiền kỳ - {} ({})\n\nChương {}–{}. Tạo lúc {}.\n",
        da.tieu_de(),
        da.project_id,
        s(&pv["tu"]),
        s(&pv["den"]),
        s(&bc["tao_luc"])
    );
    if pv["con_gia_lap"].as_array().is_some_and(|a| !a.is_empty()) {
        md.push_str("\n> Một số chương mới phân tích GIẢ LẬP (chỉ có tên riêng đếm được). Mở cổng Claude và chạy lại \"phan_tich\" để có hồ sơ đầy đủ.\n");
    }
    md.push_str("\n## Character Bible\n");
    for n in tep[0].1["nhan_vat"].as_array().into_iter().flatten() {
        md.push_str(&format!(
            "\n### {} `{}` (nhắc {} lần, xuất hiện {} chương)\n",
            s(&n["ten"]),
            s(&n["id"]),
            s(&n["so_lan_nhac"]),
            n["xuat_hien"].as_array().map_or(0, Vec::len)
        ));
        for (k, ten) in [
            ("vai_tro", "Vai trò"),
            ("tuoi", "Tuổi"),
            ("ngoai_hinh", "Ngoại hình"),
            ("trang_phuc", "Trang phục"),
            ("tinh_cach", "Tính cách"),
            ("tam_ly", "Tâm lý"),
            ("dong_co", "Động cơ"),
            ("qua_khu", "Quá khứ"),
            ("quan_he", "Quan hệ"),
        ] {
            let v = gt(&n[k]);
            if !v.is_empty() {
                md.push_str(&format!("- {ten}: {v}\n"));
            }
        }
        for h in n["hanh_trinh"].as_array().into_iter().flatten() {
            md.push_str(&format!(
                "- Hành trình ({}): {}\n",
                s(&h["chuong"]),
                s(&h["thay_doi"])
            ));
        }
    }
    md.push_str(&format!(
        "\n## World Bible\n\n- Thời đại: {}\n",
        gt(&tep[1].1["thoi_dai"])
    ));
    for q in tep[1].1["quy_luat_the_gioi"]
        .as_array()
        .into_iter()
        .flatten()
    {
        md.push_str(&format!("- Quy luật: {}\n", s(&q["gia_tri"])));
    }
    md.push_str("\n## Location Bible\n");
    for d in tep[3].1["dia_diem"].as_array().into_iter().flatten() {
        md.push_str(&format!(
            "- **{}**: {} {}\n",
            s(&d["ten"]),
            gt(&d["mo_ta"]),
            gt(&d["kien_truc"])
        ));
    }
    md.push_str("\n## Object/Prop Bible\n");
    for (loai, ds) in tep[2].1["nhom"].as_object().into_iter().flatten() {
        md.push_str(&format!("\n**{loai}**\n"));
        for v in ds.as_array().into_iter().flatten() {
            md.push_str(&format!(
                "- {}: {} (chủ: {})\n",
                s(&v["ten"]),
                gt(&v["mo_ta"]),
                gt(&v["chu_so_huu"])
            ));
        }
    }
    md.push_str("\n## Timeline\n");
    for e in tep[4].1["su_kien"].as_array().into_iter().flatten() {
        md.push_str(&format!(
            "- {} [{}] {}\n",
            s(&e["id"]),
            s(&e["chuong"]),
            s(&e["mo_ta"])
        ));
    }
    md.push_str("\n## Scene Breakdown\n\n| Cảnh | Địa điểm | Nhân vật | Tóm tắt | Nhịp | Điện ảnh |\n|---|---|---|---|---|---|\n");
    for c in tep[5].1["phan_canh"].as_array().into_iter().flatten() {
        let nv = c["nhan_vat"]
            .as_array()
            .into_iter()
            .flatten()
            .map(s)
            .collect::<Vec<_>>()
            .join(", ");
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            s(&c["id"]),
            s(&c["dia_diem"]),
            nv,
            s(&c["tom_tat"]).replace('|', "/").replace('\n', " "),
            s(&c["nhip_do"]),
            s(&c["tiem_nang_dien_anh"])
        ));
    }
    md.push_str("\n## Mâu thuẫn chờ duyệt\n");
    for m in tep[6].1["ds"].as_array().into_iter().flatten() {
        md.push_str(&format!(
            "- {} {}: {}\n",
            s(&m["muc_do"]),
            s(&m["doi_tuong"]),
            s(&m["mo_ta"])
        ));
    }
    md.push_str("\n## Điểm chất lượng\n");
    for d in bc["diem"].as_array().into_iter().flatten() {
        md.push_str(&format!(
            "- Lô {} ({}): gốc {}, biên tập {}\n",
            s(&d["lo"]),
            s(&d["nguon_tao"]),
            s(&d["goc"]["diem_tong"]),
            s(&d["bien_tap"]["diem_tong"])
        ));
    }
    md
}

// ------------------------------------------------------------------ ước tính chi phí

fn gia_tham_khao(cfg: &CauHinh, model: &str) -> (Option<(f64, f64)>, bool) {
    let g = &cfg.nha_cung_cap["nha_cung_cap"][NCC]["bang_gia"][model];
    let gv = g["input_usd_moi_trieu"].as_f64();
    let gr = g["output_usd_moi_trieu"].as_f64();
    (gv.zip(gr), g["da_xac_minh"] == true)
}

#[derive(Default)]
struct DongUoc {
    so_lan: u64,
    vao: f64,
    vao_du_kien: f64,
    ra_toi_da: f64,
    ra_du_kien: f64,
}

/// Ước tính cận trên và dự kiến cho một phạm vi, không gửi gì. `chi_con_lai`: bỏ việc đã có kết quả Claude.
pub fn uoc_tinh(cfg: &CauHinh, da: &DuAn, pv: PhamVi, giai_doan: &str, chi_con_lai: bool) -> Value {
    let hd = cau_hinh_hd(cfg);
    let k = cfg.chung["wf1"]["ky_tu_moi_token_uoc_tinh"]
        .as_f64()
        .unwrap_or(2.3);
    let wf1 = cau_hinh_buoc(cfg, "wf1", "claude-haiku-5-5", "low");
    let ds = da.chuong_nguon();
    // Kích thước theo byte (≥ số ký tự): cận trên an toàn, không phải đọc 1.426 tệp mỗi lần.
    let co = |ten: &str| {
        da.p(&format!("01_tai_lieu_goc/chuong/{ten}"))
            .ok()
            .and_then(|p| p.metadata().ok())
            .map_or(0.0, |m| m.len() as f64)
    };
    let chon = |g: &str| giai_doan == "tat_ca" || giai_doan == g;
    let mut dong: BTreeMap<(&str, String), DongUoc> = BTreeMap::new();
    // vao: token vào cận trên; vao_dk: token vào dự kiến; ra: token ra tối đa; dk: token ra dự kiến.
    let mut cong = |gd: &'static str, model: &str, vao: f64, vao_dk: f64, ra: f64, dk: f64| {
        let d = dong.entry((gd, model.to_string())).or_default();
        d.so_lan += 1;
        d.vao += vao;
        d.vao_du_kien += vao_dk.min(vao);
        d.ra_toi_da += ra;
        d.ra_du_kien += dk.min(ra);
    };
    let n_cg = hd.chuyen_gia.len() as f64;
    let mut i = pv.tu;
    while i <= pv.den {
        let j = (i + hd.so_chuong_moi_lo - 1).min(pv.den);
        let lo = format!("C{i:05}-{j:05}");
        let ten: Vec<&String> = ds[i - 1..j].iter().collect();
        // Việc nào còn dùng lại được kết quả cũ (theo thứ tự phụ thuộc trong lô). Khi không ở chế độ
        // "chỉ phần còn lại" thì mọi việc đều tính tiền.
        let ten_s: Vec<String> = ten.iter().map(|t| (*t).clone()).collect();
        let mut xong: BTreeMap<String, bool> = BTreeMap::new();
        if chi_con_lai {
            xong.insert(rel_huong(&lo), huong_da_chon(da, &lo).is_some());
            let mut dat = |r: String, c: &CauHinhBuoc, deps: Vec<String>| {
                let v = con_dung(da, &r, c, &deps, &xong);
                xong.insert(r, v);
            };
            for t in &ten_s {
                dat(rel_tho("phan_tich", t), &wf1, vec![]);
            }
            for g in &hd.chuyen_gia {
                dat(
                    rel_tho("chuyen_gia", &format!("{lo}:{}", g.ma)),
                    &hd.chuyen_gia_cg,
                    dep_phan_tich_lo(&ten_s),
                );
            }
            dat(
                rel_tho("chu_toa", &format!("{lo}:chu_toa")),
                &hd.chu_toa,
                dep_chu_toa(&lo, &ten_s, &hd.chuyen_gia),
            );

            for (vt, t) in ten_s.iter().enumerate() {
                dat(
                    rel_tho("viet_lai", t),
                    &hd.viet_lai,
                    dep_viet_lai(&lo, &ten_s, vt),
                );
            }
            for ban in ["goc", "bien_tap"] {
                for (g, cgk) in GIAM_KHAO.iter().zip(&hd.giam_khao) {
                    dat(
                        rel_tho("giam_khao", &format!("{lo}:{ban}:{}", g.ma)),
                        cgk,
                        dep_giam_khao(ban, &ten_s),
                    );
                }
            }
        }
        let tho_co =
            |thu_muc: &str, muc: &str| xong.get(&rel_tho(thu_muc, muc)).copied().unwrap_or(false);
        let dai: Vec<f64> = ten.iter().map(|t| co(t)).collect();
        let c: f64 = dai.iter().sum();
        // Hồ sơ phân tích của lô (bible_lo) đi kèm request chuyên gia, chủ tọa, viết lại. Cận trên:
        // kết quả phân tích đã có và còn dùng được thì lấy đúng kích thước tệp; chưa có thì lấy trần
        // đầu ra của bước phân tích (max_tokens × ký tự/token). Dự kiến: tệp đã có, hoặc ~25% chương.
        let (mut b, mut b_dk) = (0.0, 0.0);
        for (t, l) in ten.iter().zip(&dai) {
            let tep = da
                .p(&rel_tho("phan_tich", t))
                .ok()
                .and_then(|p| p.metadata().ok())
                .map(|m| m.len() as f64);
            b += match tep {
                Some(n) if tho_co("phan_tich", t) => n,
                _ => wf1.max_tokens as f64 * k,
            };
            b_dk += tep.unwrap_or(l * 0.25);
        }
        if chon("phan_tich") {
            for (t, l) in ten.iter().zip(&dai) {
                if !tho_co("phan_tich", t) {
                    cong(
                        "phan_tich",
                        &wf1.model,
                        (l + 2500.0) / k,
                        (l + 2500.0) / k,
                        wf1.max_tokens as f64,
                        2500.0,
                    );
                }
            }
        }
        if chon("phan_bien") {
            for g in &hd.chuyen_gia {
                if !tho_co("chuyen_gia", &format!("{lo}:{}", g.ma)) {
                    cong(
                        "phan_bien",
                        &hd.chuyen_gia_cg.model,
                        (c + b + 3000.0) / k,
                        (c + b_dk + 3000.0) / k,
                        hd.chuyen_gia_cg.max_tokens as f64,
                        2000.0,
                    );
                }
            }
            if !tho_co("chu_toa", &format!("{lo}:chu_toa")) {
                cong(
                    "phan_bien",
                    &hd.chu_toa.model,
                    (c + b + 4000.0) / k + n_cg * hd.chuyen_gia_cg.max_tokens as f64,
                    (c + b_dk + 4000.0) / k + n_cg * 2000.0,
                    hd.chu_toa.max_tokens as f64,
                    4000.0,
                );
            }
        }
        if chon("viet_lai") {
            for (t, l) in ten.iter().zip(&dai) {
                if !tho_co("viet_lai", t) {
                    cong(
                        "viet_lai",
                        &hd.viet_lai.model,
                        // Mỗi chương viết lại nhận cả hồ sơ phân tích của lô, cộng Style DNA (≤ 3.000
                        // ký tự) và luật văn phong.
                        (l + b + 12000.0) / k,
                        (l + b_dk + 12000.0) / k,
                        token_viet_lai(*l as usize, hd.viet_lai.max_tokens) as f64,
                        l / k * 1.15,
                    );
                }
            }
        }
        if chon("cham_diem") {
            let so_ban = if giai_doan == "tat_ca"
                || ten
                    .iter()
                    .all(|t| da.p(&rel_bien_tap(t)).is_ok_and(|p| p.exists()))
            {
                2
            } else {
                1
            };
            // Bản biên tập có thể dài tới 2,5 lần + 2.000 ký tự (giới hạn kiem_viet_lai). Bản viết lại
            // còn dùng được thì lấy đúng kích thước tệp; chưa có thì lấy giới hạn đó làm cận trên.
            let (mut c_bt, mut c_bt_dk) = (0.0, 0.0);
            for (t, l) in ten.iter().zip(&dai) {
                let tep = da
                    .p(&format!("{THU_MUC}/ban_bien_tap/{}.txt", goc_ten(t)))
                    .ok()
                    .and_then(|p| p.metadata().ok())
                    .map(|m| m.len() as f64);
                c_bt += match tep {
                    Some(n) if tho_co("viet_lai", t) => n,
                    _ => l * 2.5 + 2000.0,
                };
                c_bt_dk += tep.unwrap_or(l * 1.15);
            }
            for ban in ["goc", "bien_tap"].iter().take(so_ban) {
                let (cv, cv_dk) = if *ban == "goc" {
                    (c, c)
                } else {
                    (c_bt, c_bt_dk)
                };
                for (g, cgk) in GIAM_KHAO.iter().zip(&hd.giam_khao) {
                    if !tho_co("giam_khao", &format!("{lo}:{ban}:{}", g.ma)) {
                        cong(
                            "cham_diem",
                            &cgk.model,
                            (cv + 5000.0) / k,
                            (cv_dk + 5000.0) / k,
                            cgk.max_tokens as f64,
                            3000.0,
                        );
                    }
                }
            }
        }
        i = j + 1;
    }
    let mut chua_xac_minh = BTreeSet::new();
    let mut thieu_gia = BTreeSet::new();
    let mut theo_gd: BTreeMap<&str, Value> = BTreeMap::new();
    let (mut tong_max, mut tong_dk, mut tong_lan) = (0.0, 0.0, 0);
    for ((gd, model), d) in &dong {
        let (gia, xm) = gia_tham_khao(cfg, model);
        if !xm {
            chua_xac_minh.insert(model.clone());
        }
        let Some((gv, gr)) = gia else {
            thieu_gia.insert(model.clone());
            continue;
        };
        let max = (d.vao * gv + d.ra_toi_da * gr) / 1e6;
        let dk = (d.vao_du_kien * gv + d.ra_du_kien * gr) / 1e6;
        tong_max += max;
        tong_dk += dk;
        tong_lan += d.so_lan;
        let e = theo_gd.entry(gd).or_insert_with(
            || json!({"so_lan_goi": 0, "usd_toi_da": 0.0, "usd_du_kien": 0.0, "model": []}),
        );
        e["so_lan_goi"] = json!(e["so_lan_goi"].as_u64().unwrap_or(0) + d.so_lan);
        e["usd_toi_da"] = json!(e["usd_toi_da"].as_f64().unwrap_or(0.0) + max);
        e["usd_du_kien"] = json!(e["usd_du_kien"].as_f64().unwrap_or(0.0) + dk);
        e["model"].as_array_mut().expect("mảng").push(json!(model));
    }
    let tron = |x: f64| (x * 100.0).ceil() / 100.0;
    for v in theo_gd.values_mut() {
        v["usd_toi_da"] = json!(tron(v["usd_toi_da"].as_f64().unwrap_or(0.0)));
        v["usd_du_kien"] = json!(tron(v["usd_du_kien"].as_f64().unwrap_or(0.0)));
    }
    let so_ch = (pv.den - pv.tu + 1) as f64;
    json!({"pham_vi": {"tu": pv.tu, "den": pv.den, "so_chuong": so_ch as u64}, "giai_doan": giai_doan, "chi_con_lai": chi_con_lai,
        "theo_giai_doan": theo_gd, "so_lan_goi": tong_lan, "usd_toi_da": tron(tong_max), "usd_du_kien": tron(tong_dk),
        "usd_moi_chuong_du_kien": tron(tong_dk / so_ch), "gia_chua_xac_minh": chua_xac_minh, "chua_co_gia": thieu_gia,
        "ghi_chu": "Cận trên tính đủ token đầu ra tối đa; dự kiến theo độ dài thường gặp. Kích thước chương tính theo byte (lớn hơn số chữ), nên cả hai con số đều nghiêng về an toàn."})
}

// ------------------------------------------------------------------ điều phối

/// Chạy một giai đoạn (hoặc `tat_ca`) trên phạm vi chương. `bao` nhận dòng tiến độ.
pub fn chay(
    cfg: &CauHinh,
    da: &DuAn,
    giai_doan: &str,
    pv: PhamVi,
    bao: &mut dyn FnMut(String),
) -> KetQua<Value> {
    if giai_doan != "tat_ca" && !GIAI_DOAN.contains(&giai_doan) {
        return Err(Loi::DuAn(format!(
            "giai đoạn lạ '{giai_doan}', chọn: {} hoặc tat_ca",
            GIAI_DOAN.join(", ")
        )));
    }
    if giai_doan == "xuat_ho_so" {
        let kq = xuat_ho_so(da, pv, cau_hinh_hd(cfg).so_chuong_moi_lo)?;
        da.nhat_ky.ghi(
            "hoi_dong",
            json!({"giai_doan": giai_doan, "tu": pv.tu, "den": pv.den, "che_do": "khong_goi_api"}),
            None,
            None,
        )?;
        return Ok(kq);
    }
    // Phân tích, phản biện, chấm điểm cần quyền phân tích; viết lại cần quyền tạo tài sản;
    // cả quy trình cần cả hai.
    if giai_doan != "viet_lai" {
        kiem_dau_vao(da, "bible")?;
    }
    if matches!(giai_doan, "viet_lai" | "tat_ca") {
        kiem_dau_vao(da, "kich_ban")?;
    }
    let that = dung_claude(cfg);
    if that {
        // Chặn từ đầu nếu phần còn lại có thể vượt ngân sách còn lại của truyện: không để chạy dở giữa chừng.
        let ut = uoc_tinh(cfg, da, pv, giai_doan, true);
        if let Some(m) = ut["chua_co_gia"].as_array().filter(|a| !a.is_empty()) {
            return Err(Loi::GiaChuaXacMinh(format!(
                "chưa có giá cho {m:?}: thêm vào nha_cung_cap.json rồi xac-minh-gia"
            )));
        }
        // Giá có nhưng chưa xác minh: goi_claude sẽ từ chối ở bước đó, có thể sau khi các bước
        // trước đã tốn tiền. Chặn ngay từ đầu, chưa gửi gì.
        if let Some(m) = ut["gia_chua_xac_minh"].as_array().filter(|a| !a.is_empty()) {
            return Err(Loi::GiaChuaXacMinh(format!(
                "chưa gửi gì: giá của {m:?} chưa xác minh. Chạy NovelStudio.exe xac-minh-gia <model> cho từng model"
            )));
        }
        let (da_chi, giu) = chi_phi::tong_chi_tu_nhat_ky(&da.nhat_ky.doc()?.su_kien);
        let con = da.ngan_sach_usd() - da_chi - giu;
        let can = ut["usd_toi_da"].as_f64().unwrap_or(0.0);
        if can > con + 1e-9 {
            return Err(Loi::DieuPhoi(format!(
                "chưa gửi gì: phạm vi chương {}-{} cần tối đa {can} USD (dự kiến {} USD), ngân sách còn {:.2} USD. \
Thu hẹp phạm vi (--tu/--den) hoặc tăng ngân sách: NovelStudio.exe ngan-sach {} <USD>",
                pv.tu, pv.den, ut["usd_du_kien"], con, da.project_id
            )));
        }
        bao(format!(
            "chạy thật bằng Claude: tối đa {can} USD, dự kiến {} USD",
            ut["usd_du_kien"]
        ));
    } else {
        bao("cổng Claude đóng: chạy giả lập, 0 đồng".into());
    }
    let hd = cau_hinh_hd(cfg);
    let ds_lo = chia_lo(da, pv, hd.so_chuong_moi_lo)?;
    let mut kq = serde_json::Map::new();
    for lo in &ds_lo {
        let mut lo_kq = serde_json::Map::new();
        for gd in ["phan_tich", "phan_bien", "viet_lai", "cham_diem"] {
            if giai_doan != "tat_ca" && giai_doan != gd {
                continue;
            }
            // Cả quy trình chạy thật: dừng lô ở bước chọn hướng, chủ dự án chọn rồi chạy tiếp.
            if giai_doan == "tat_ca"
                && that
                && gd == "viet_lai"
                && huong_da_chon(da, &lo.ma).is_none()
            {
                bao(format!(
                    "lô {}: chờ anh chọn hướng viết lại, chưa viết lại và chưa chấm điểm",
                    lo.ma
                ));
                lo_kq.insert("cho_chon_huong".into(), json!(true));
                break;
            }
            let r = match gd {
                "phan_tich" => chay_phan_tich(cfg, da, lo, that),
                "phan_bien" => chay_phan_bien(cfg, da, lo, that),
                "viet_lai" => chay_viet_lai(cfg, da, lo, that),
                _ => chay_cham_diem(cfg, da, lo, that),
            }
            .map_err(|e| Loi::DuAn(format!("lô {} - {gd}: {e}", lo.ma)))?;
            bao(format!("lô {}: xong {gd}", lo.ma));
            lo_kq.insert(gd.into(), r);
        }
        kq.insert(lo.ma.clone(), Value::Object(lo_kq));
    }
    let ho_so = if giai_doan == "tat_ca" {
        Some(xuat_ho_so(da, pv, hd.so_chuong_moi_lo)?)
    } else {
        None
    };
    da.nhat_ky.ghi("hoi_dong", json!({"giai_doan": giai_doan, "tu": pv.tu, "den": pv.den, "che_do": if that { "claude" } else { "gia_lap" }}), None, None)?;
    Ok(
        json!({"che_do": if that { "claude" } else { "gia_lap" }, "giai_doan": giai_doan, "lo": kq, "ho_so": ho_so}),
    )
}

/// Trạng thái cho giao diện: các lô đã có gì, điểm mới nhất. Không gửi gì.
pub fn trang_thai(cfg: &CauHinh, da: &DuAn, pv: PhamVi) -> Value {
    let hd = cau_hinh_hd(cfg);
    let mut lo = vec![];
    if let Ok(ds) = chia_lo(da, pv, hd.so_chuong_moi_lo) {
        for l in ds {
            let nguon = |rel: String| doc(da, &rel).map(|v| v["nguon_tao"].clone());
            let cham = doc(da, &rel_cham(&l.ma));
            let tom = |b: &Value| {
                b.is_object().then(|| json!({"diem_tong": b["diem_tong"], "diem_tham_khao": b["diem_tham_khao"],
                "dat_muc_tieu": b["dat_muc_tieu"], "xep_loai": b["xep_loai"], "ly_do_chua_dat": b["ly_do_chua_dat"],
                "tieu_chi": b["tieu_chi"].as_array().map(|a| a.iter().map(|t| json!({"ten": t["ten"], "trong_so": t["trong_so"], "diem": t["diem"], "bat_dong": t["bat_dong"]})).collect::<Vec<_>>()),
                "ke_hoach": b["ke_hoach_nang_diem"].as_array().map(|a| a.iter().take(3).cloned().collect::<Vec<_>>())}))
            };
            lo.push(json!({"ma": l.ma, "chuong": l.ten_chuong(),
                "phan_tich": l.chuong.iter().filter_map(|(t, _)| nguon(rel_phan_tich(t))).collect::<Vec<_>>(),
                "chuyen_gia": hd.chuyen_gia.iter().filter_map(|g| nguon(rel_hd(&l.ma, g.ma))).count(),
                "chu_toa": nguon(rel_hd(&l.ma, "chu_toa")),
                "huong": huong_cua_lo(da, &l.ma),
                "bien_tap": l.chuong.iter().filter_map(|(t, g)| doc_bien_tap(da, t, g).map(|v| v["nguon_tao"].clone())).collect::<Vec<_>>(),
                "cham_diem": cham.as_ref().map(|c| json!({"nguon_tao": c["nguon_tao"], "goc": tom(&c["goc"]), "bien_tap": tom(&c["bien_tap"]),
                    "tieu_chi_tut": c["so_sanh"]["tieu_chi_tut"].clone()}))}));
        }
    }
    let toan_bo = PhamVi {
        tu: 1,
        den: da.chuong_nguon().len().max(1),
    };
    json!({"che_do": if dung_claude(cfg) { "claude" } else { "gia_lap" }, "pham_vi": {"tu": pv.tu, "den": pv.den},
        "so_chuong_truyen": da.chuong_nguon().len(), "so_chuong_moi_lo": hd.so_chuong_moi_lo,
        "chuyen_gia": hd.chuyen_gia.iter().map(|g| json!({"ma": g.ma, "ten": g.ten})).collect::<Vec<_>>(),
        "lo": lo, "uoc_tinh": uoc_tinh(cfg, da, pv, "tat_ca", true),
        "uoc_tinh_ca_truyen": if da.chuong_nguon().is_empty() { Value::Null } else { uoc_tinh(cfg, da, toan_bo, "tat_ca", false) },
        "bao_cao": doc(da, &format!("{THU_MUC}/bao_cao_tong_hop.json"))})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viet_lai_khong_duoc_tom_tat() {
        assert!(kiem_viet_lai(&json!({"van_ban": "a".repeat(700)}), 1000).is_ok());
        assert!(kiem_viet_lai(&json!({"van_ban": "a".repeat(500)}), 1000).is_err());
        assert!(kiem_viet_lai(&json!({"van_ban": "a".repeat(5000)}), 1000).is_err());
        assert_eq!(token_viet_lai(1000, 32000), 4000);
        assert_eq!(token_viet_lai(100_000, 32000), 32000);
    }

    #[test]
    fn giam_khao_phai_cham_du_11_tieu_chi() {
        let du: Vec<Value> = TIEU_CHI
            .iter()
            .map(|t| json!({"ma": t.ma, "diem": 9.0, "loi": []}))
            .collect();
        assert!(kiem_giam_khao(&json!({"tieu_chi": du})).is_ok());
        let mut thieu = du.clone();
        thieu.pop();
        assert!(kiem_giam_khao(&json!({"tieu_chi": thieu})).is_err());
        let mut sai = du.clone();
        sai[0]["diem"] = json!(11.0);
        sai.push(du[1].clone());
        let loi = kiem_giam_khao(&json!({"tieu_chi": sai})).unwrap_err();
        assert!(
            loi.iter().any(|l| l.contains("0 đến 10")) && loi.iter().any(|l| l.contains("hai lần")),
            "{loi:?}"
        );
    }

    #[test]
    fn chu_toa_phai_co_chi_dan_moi_chuong() {
        let ch = vec!["c1.txt".to_string(), "c2.txt".to_string()];
        let mut ct = json!({"van_de_chot": [], "phuong_an": {"tinh_than_cot_loi": ["giữ cốt truyện"]},
            "chi_dan_viet_lai": [{"chuong": "c1.txt", "chi_dan": "x"}]});
        assert!(kiem_chu_toa(&ct, &ch).is_err());
        ct["chi_dan_viet_lai"]
            .as_array_mut()
            .unwrap()
            .push(json!({"chuong": "c2.txt", "chi_dan": "y"}));
        // Thiếu hướng viết lại để chủ dự án chọn: chưa đạt.
        assert!(kiem_chu_toa(&ct, &ch).is_err());
        ct["huong_viet_lai"] = json!(huong_mau());
        assert!(kiem_chu_toa(&ct, &ch).is_ok());
    }

    #[test]
    fn huong_viet_lai_phai_hop_le() {
        assert!(kiem_huong(&json!(huong_mau())).is_empty());
        let mot = json!([huong_mau()[0]]);
        assert!(!kiem_huong(&mot).is_empty());
        let mut trung = huong_mau();
        trung[1]["ma"] = json!("bam_sat");
        assert!(
            kiem_huong(&json!(trung))
                .iter()
                .any(|l| l.contains("trùng"))
        );
        let mut la = huong_mau();
        la[0]["ma"] = json!("../x");
        assert!(!kiem_huong(&json!(la)).is_empty());
        la[0]["ma"] = json!(HUONG_TU_VIET);
        assert!(!kiem_huong(&json!(la)).is_empty());
        assert!(ma_lo_hop_le("C00001-00003"));
        for x in [
            "C00001-0003",
            "../00001-00003",
            "C0000a-00003",
            "C00001/00003",
        ] {
            assert!(!ma_lo_hop_le(x), "{x}");
        }
    }

    #[test]
    fn hoi_dong_du_12_chuyen_gia_khong_trung() {
        let ma: BTreeSet<_> = HOI_DONG.iter().map(|g| g.ma).collect();
        assert_eq!(ma.len(), 12);
        assert_eq!(
            rel_tho("chuyen_gia", "C00001-00003:van_hoc"),
            "02_danh_gia_truyen/claude/chuyen_gia/C00001-00003/van_hoc.json"
        );
        assert_eq!(
            rel_tho("phan_tich", "chuong_00001.txt"),
            "02_danh_gia_truyen/claude/phan_tich/chuong_00001.json"
        );
    }
}
