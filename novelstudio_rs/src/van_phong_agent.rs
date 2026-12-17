//! Văn phòng agent: gom trạng thái THẬT của app thành phòng ban và nhân vật để giao diện vẽ.
//!
//! Không bịa việc: agent "đang làm" chỉ khi app thật sự đang chạy việc của vai đó; "chờ duyệt" chỉ khi
//! có việc thật đang chờ chủ dự án (chưa khai quyền, bước cần chạy lại, shot chưa duyệt, việc lỗi).
//! Vai của các giai đoạn sau (Marketing, Đăng bài, Cộng đồng) hiện "sap_co" kèm số giai đoạn.
//! Chỉ đọc tệp trong dự án, không gọi mạng, không tốn tiền.

use crate::cau_hinh::CauHinh;
use crate::cong::cong_quyen;
use crate::du_an::{self, DuAn};
use crate::quy_trinh::{self, TrangThaiBuoc};
use serde_json::{Value, json};

/// Một việc nền app đang giữ trong bộ nhớ (mỗi dự án tối đa một việc).
#[derive(Clone, Debug)]
pub struct ViecNen {
    pub du_an: String,
    pub viec: String,
    pub bat_dau: String,
    pub xong: bool,
    pub loi: Option<String>,
    pub dong_cuoi: Option<String>,
}

/// (mã agent, tên, tên ngắn, mã phòng, giai đoạn sẽ có; 0 = đã có trong app)
type VaiAgent = (&'static str, &'static str, &'static str, &'static str, u8);

pub const PHONG: [(&str, &str); 11] = [
    ("giam_doc", "Ban giám đốc"),
    ("tham_dinh", "Phòng Thẩm định"),
    ("bien_kich", "Phòng Biên kịch"),
    ("tu_lieu", "Phòng Tư liệu"),
    ("hinh_anh", "Phòng Hình ảnh"),
    ("am_thanh", "Phòng Âm thanh"),
    ("xuong", "Xưởng 3D và Dựng phim"),
    ("marketing", "Phòng Marketing"),
    ("xuat_ban", "Phòng Xuất bản"),
    ("cong_dong", "Phòng Cộng đồng"),
    ("ke_toan", "Phòng Kế toán"),
];

pub const AGENT: [VaiAgent; 25] = [
    ("giam_doc", "Giám đốc sản xuất", "Giám đốc", "giam_doc", 0),
    ("chu_toa", "Chủ tọa hội đồng", "Chủ tọa", "tham_dinh", 0),
    ("bien_tap", "Biên tập văn", "Biên tập", "tham_dinh", 0),
    ("thu_ky", "Thư ký nhập truyện", "Thư ký", "bien_kich", 0),
    (
        "phan_tich",
        "Phân tích truyện (Bible, nhân vật)",
        "Phân tích",
        "bien_kich",
        0,
    ),
    ("bien_kich", "Biên kịch", "Biên kịch", "bien_kich", 0),
    (
        "thu_thu",
        "Thủ thư (Wikipedia, thư viện thế giới)",
        "Thủ thư",
        "tu_lieu",
        0,
    ),
    (
        "suu_tam_anh",
        "Sưu tầm ảnh lịch sử (Commons, bảo tàng)",
        "Sưu tầm",
        "tu_lieu",
        0,
    ),
    (
        "thu_ky_tri_thuc",
        "Thư ký tri thức (sổ tay Obsidian)",
        "Sổ tay",
        "tu_lieu",
        0,
    ),
    (
        "hoa_si",
        "Họa sĩ (ảnh cảnh, ảnh tham chiếu)",
        "Họa sĩ",
        "hinh_anh",
        0,
    ),
    ("long_tieng", "Lồng tiếng", "Lồng tiếng", "am_thanh", 0),
    ("khau_hinh", "Khẩu hình", "Khẩu hình", "am_thanh", 0),
    ("dao_dien", "Đạo diễn (Bible phim)", "Đạo diễn", "xuong", 0),
    (
        "dung_3d",
        "Dựng 3D và phủ phong cách",
        "Dựng 3D",
        "xuong",
        0,
    ),
    ("dung_phim", "Dựng phim", "Dựng phim", "xuong", 0),
    ("qa_phim", "Kiểm định phim", "QA", "xuong", 0),
    ("poster", "Thiết kế poster", "Poster", "marketing", 4),
    ("teaser", "Dựng teaser", "Teaser", "marketing", 4),
    (
        "viet_quang_ba",
        "Viết nội dung quảng bá",
        "Viết bài",
        "marketing",
        4,
    ),
    (
        "phat_hanh",
        "Kiểm duyệt phát hành",
        "Phát hành",
        "xuat_ban",
        0,
    ),
    (
        "dang_bai",
        "Đăng YouTube, Facebook, TikTok",
        "Đăng bài",
        "xuat_ban",
        0,
    ),
    ("doc_binh_luan", "Đọc bình luận", "Đọc", "cong_dong", 5),
    ("tra_loi", "Trả lời bình luận", "Trả lời", "cong_dong", 5),
    ("bao_cao", "Báo cáo hằng ngày", "Báo cáo", "cong_dong", 5),
    ("thu_quy", "Thủ quỹ", "Thủ quỹ", "ke_toan", 0),
];

/// Agent đảm nhận một bước của quy trình 9 bước.
pub fn agent_cua_buoc(buoc: &str) -> &'static str {
    match buoc {
        "nhap" => "thu_ky",
        "bible" | "nhan_vat" => "phan_tich",
        "kich_ban" => "bien_kich",
        "hinh" => "hoa_si",
        "long_tieng" => "long_tieng",
        "dung_phim" => "dung_phim",
        "kiem_dinh" => "qa_phim",
        "xuat_ban" => "phat_hanh",
        _ => "giam_doc",
    }
}

/// Agent đang làm một việc nền. Với "tat_ca", là agent của bước đầu tiên chưa xong (quy trình chạy lần lượt).
pub fn agent_cua_viec(viec: &str, buoc: &[TrangThaiBuoc]) -> &'static str {
    if viec == "tat_ca" {
        return buoc
            .iter()
            .find(|b| b.trang_thai != "xong")
            .map(|b| agent_cua_buoc(b.buoc.ma))
            .unwrap_or("giam_doc");
    }
    if let Some(gd) = viec.strip_prefix("hoi_dong:") {
        return if gd == "bien_tap" {
            "bien_tap"
        } else {
            "chu_toa"
        };
    }
    if viec == "dang_bai" {
        return "dang_bai";
    }
    if viec == "tro_chuyen" {
        return "giam_doc";
    }
    if let Some(v) = viec.strip_prefix("phim:") {
        return match v {
            "bible" => "dao_dien",
            "qa" | "thi_giac" => "qa_phim",
            "tham_chieu" => "hoa_si",
            "khau_hinh" => "khau_hinh",
            _ => "dung_3d",
        };
    }
    agent_cua_buoc(viec)
}

/// Việc cần chủ dự án làm, gắn với agent đang chờ.
fn viec_cho_cua_du_an(cfg: &CauHinh, da: &DuAn, buoc: &[TrangThaiBuoc]) -> Vec<Value> {
    let ma = &da.project_id;
    let td = da.tieu_de();
    let mut ds = vec![];
    let quyen = da.ho_so_quyen();
    if !cong_quyen(quyen.as_ref(), ma, "phan_tich_noi_bo", None).dat {
        ds.push(
            json!({"agent": "giam_doc", "du_an": ma, "tieu_de": td, "loai": "quyen",
            "noi_dung": "Chưa khai quyền sử dụng truyện. Chỉ anh điền tờ khai này.",
            "lien_ket": format!("#/xuong/{ma}"), "nut": "Khai quyền"}),
        );
    }
    for b in buoc.iter().filter(|b| b.trang_thai == "can_chay_lai") {
        ds.push(json!({"agent": agent_cua_buoc(b.buoc.ma), "du_an": ma, "tieu_de": td, "loai": "chay_lai",
            "noi_dung": format!("Bước {} {} cần chạy lại vì bước trước vừa đổi.", b.buoc.so, b.buoc.ten),
            "lien_ket": format!("#/xuong/{ma}"), "nut": "Mở truyện"}));
    }
    // Shot chờ duyệt: chỉ khi đã có hình (bước 5); trước đó chưa có gì để xem.
    if buoc.get(4).is_some_and(|b| b.trang_thai == "xong")
        && let Ok(qa) = crate::qa_phim::danh_gia(cfg, da)
        && qa["tat_ca_da_duyet"] != true
    {
        let tong = qa["so_shot"].as_u64().unwrap_or(0);
        let dem = |k: &str| qa["dem"][k].as_u64().unwrap_or(0);
        // Shot còn lỗi máy chấm thì phải sửa trước, chưa tới lượt duyệt.
        let con = dem("cho_duyet") + dem("het_han_duyet");
        if con > 0 {
            ds.push(
                json!({"agent": "qa_phim", "du_an": ma, "tieu_de": td, "loai": "duyet_shot",
                "noi_dung": format!("{con}/{tong} shot chờ anh xem và duyệt trước khi phát hành."),
                "lien_ket": format!("#/phim-3d/{ma}"), "nut": "Duyệt shot"}),
            );
        }
    }
    for b in crate::dang_bai::ds(da).unwrap_or_default() {
        let lk = format!("#/dang-bai/{ma}");
        match b["trang_thai"].as_str() {
            Some("cho_duyet") => ds.push(json!({"agent": "dang_bai", "du_an": ma, "tieu_de": td, "loai": "duyet_bai",
                "noi_dung": format!("Bài {} “{}” chờ anh duyệt đăng.", b["nen_tang"].as_str().unwrap_or(""), b["tieu_de"].as_str().unwrap_or("")),
                "lien_ket": lk, "nut": "Duyệt bài"})),
            Some("loi") => ds.push(json!({"agent": "dang_bai", "du_an": ma, "tieu_de": td, "loai": "loi_dang",
                "noi_dung": format!("Đăng “{}” lỗi: {}", b["tieu_de"].as_str().unwrap_or(""), b["loi"].as_str().unwrap_or("")),
                "lien_ket": lk, "nut": "Xem bài"})),
            _ => {}
        }
    }
    ds
}

/// Loại sự kiện nhật ký đáng hiện trong văn phòng (bỏ các bản ghi kỹ thuật như mã băm, khóa chống trùng).
const SU_KIEN_HIEN: [&str; 7] = [
    "buoc_xong",
    "tao_bai_dang",
    "duyet_bai_dang",
    "dang_bai",
    "nhap_truyen",
    "danh_gia_phat_hanh",
    "chi_phi_thuc_te",
];

/// Ảnh chụp văn phòng. `viec` = việc nền đang giữ trong bộ nhớ app; `lich_su` = việc đã xong gần đây.
pub fn tong_hop(cfg: &CauHinh, viec: &[ViecNen], lich_su: &[Value]) -> Value {
    let mut trang: std::collections::HashMap<&str, (String, Value)> = Default::default();
    let mut cho = vec![];
    let mut hoat_dong = vec![];
    let mut loi_du_an = vec![];
    let mut da_chi = 0.0;
    for r in du_an::ds_du_an(cfg) {
        let da = match r {
            Ok(d) => d,
            Err(e) => {
                loi_du_an.push(e.to_string());
                continue;
            }
        };
        let buoc = quy_trinh::trang_thai(&da);
        cho.extend(viec_cho_cua_du_an(cfg, &da, &buoc));
        let tt = crate::bang_dieu_khien::tom_tat_du_an(&da);
        da_chi += tt["da_chi_usd"].as_f64().unwrap_or(0.0);
        if let Ok(n) = da.nhat_ky.doc() {
            hoat_dong.extend(
                n.su_kien
                    .iter()
                    .rev()
                    .filter(|e| SU_KIEN_HIEN.contains(&e["loai"].as_str().unwrap_or("")))
                    .take(20)
                    .map(|e| json!({"ma": da.project_id, "luc": e["luc"], "loai": e["loai"], "du_lieu": e["du_lieu"]})),
            );
        }
        for v in viec.iter().filter(|v| v.du_an == da.project_id) {
            let ag = agent_cua_viec(&v.viec, &buoc);
            if !v.xong {
                let mo_ta = v
                    .dong_cuoi
                    .clone()
                    .unwrap_or_else(|| format!("Đang chạy {}", v.viec));
                trang.insert(
                    ag,
                    (
                        "lam".into(),
                        json!({"du_an": da.project_id, "tieu_de": da.tieu_de(), "viec": mo_ta, "bat_dau": v.bat_dau,
                            "lien_ket": format!("#/{}/{}", if ag == "dang_bai" { "dang-bai" } else { "xuong" }, da.project_id)}),
                    ),
                );
                if v.viec == "tat_ca" && ag != "giam_doc" {
                    trang.insert(
                        "giam_doc",
                        (
                            "lam".into(),
                            json!({"du_an": da.project_id, "tieu_de": da.tieu_de(), "viec": "Điều phối cả quy trình 9 bước", "bat_dau": v.bat_dau, "lien_ket": format!("#/xuong/{}", da.project_id)}),
                        ),
                    );
                }
            } else if let Some(l) = &v.loi {
                cho.push(json!({"agent": ag, "du_an": da.project_id, "tieu_de": da.tieu_de(), "loai": "loi",
                    "noi_dung": format!("Việc {} bị lỗi: {l}", v.viec), "lien_ket": format!("#/xuong/{}", da.project_id), "nut": "Xem lỗi"}));
                trang
                    .entry(ag)
                    .or_insert(("loi".into(), json!({"du_an": da.project_id, "tieu_de": da.tieu_de(), "viec": format!("Lỗi: {l}"), "lien_ket": format!("#/xuong/{}", da.project_id)})));
            }
        }
    }
    for c in &cho {
        let ag = AGENT
            .iter()
            .find(|a| c["agent"] == a.0)
            .map(|a| a.0)
            .unwrap_or("giam_doc");
        trang.entry(ag).or_insert((
            "cho".into(),
            json!({"du_an": c["du_an"], "tieu_de": c["tieu_de"], "viec": c["noi_dung"], "lien_ket": c["lien_ket"]}),
        ));
    }
    hoat_dong.sort_by(|a, b| b["luc"].as_str().cmp(&a["luc"].as_str()));
    hoat_dong.truncate(30);
    let tu_lieu_da_luu = crate::tu_lieu::thong_ke(cfg);
    let phong: Vec<Value> = PHONG
        .iter()
        .map(|(mp, ten)| {
            let agent: Vec<Value> = AGENT
                .iter()
                .filter(|a| a.3 == *mp)
                .map(|(ma, ten, ngan, _, gd)| {
                    let (tt, chi_tiet) = if *gd > 0 {
                        (
                            "sap_co".to_string(),
                            json!({"viec": format!("Có ở giai đoạn {gd}")}),
                        )
                    } else if let Some((t, v)) = trang.get(ma) {
                        (t.clone(), v.clone())
                    } else if *ma == "thu_thu" || *ma == "suu_tam_anh" {
                        let (anh, bai) = tu_lieu_da_luu;
                        let viec = if *ma == "thu_thu" {
                            format!("Đã lưu {bai} bài tham khảo")
                        } else {
                            format!("Đã lưu {anh} ảnh lịch sử")
                        };
                        ("nghi".into(), json!({"viec": viec, "lien_ket": "#/tu-lieu"}))
                    } else if *ma == "thu_ky_tri_thuc" {
                        let viec = match crate::kho_tri_thuc::lan_xuat_gan_nhat(cfg) {
                            Some(x) => format!(
                                "Sổ tay Obsidian cập nhật lúc {}, {} truyện{}",
                                x["luc"].as_str().unwrap_or(""),
                                x["so_truyen"],
                                x["xung_dot"].as_array().filter(|a| !a.is_empty()).map(|a| format!(", {} note anh đã sửa tay (bản mới ghi cạnh)", a.len())).unwrap_or_default()
                            ),
                            None => "Chưa xuất sổ tay Obsidian: bấm Cập nhật Obsidian ở Phòng Tư liệu".into(),
                        };
                        ("nghi".into(), json!({"viec": viec, "lien_ket": "#/tu-lieu"}))
                    } else if *ma == "thu_quy" {
                        (
                            "nghi".into(),
                            json!({"viec": format!("Đã chi tổng cộng {} USD", (da_chi * 10000.0).round() / 10000.0), "lien_ket": "#/ket-noi"}),
                        )
                    } else {
                        ("nghi".into(), json!({"viec": "Đang rảnh"}))
                    };
                    let mut a = json!({"ma": ma, "ten": ten, "ngan": ngan, "trang_thai": tt, "giai_doan": gd});
                    if let (Some(o), Some(c)) = (a.as_object_mut(), chi_tiet.as_object()) {
                        o.extend(c.clone());
                    }
                    a
                })
                .collect();
            json!({"ma": mp, "ten": ten, "agent": agent})
        })
        .collect();
    let dem = |t: &str| {
        phong
            .iter()
            .flat_map(|p| p["agent"].as_array().cloned().unwrap_or_default())
            .filter(|a| a["trang_thai"] == t)
            .count()
    };
    json!({
        "phong": phong,
        "cho_duyet": cho,
        "chi_so": {"dang_lam": dem("lam"), "co_loi": dem("loi"), "cho_duyet": cho.len(),
            "tong_agent": AGENT.iter().filter(|a| a.4 == 0).count(), "da_chi_usd": da_chi},
        "hoat_dong": hoat_dong,
        "viec_gan_day": lich_su,
        "loi_du_an": loi_du_an,
    })
}

/// Chữ ký ngắn của các việc nền: đổi khi có việc bắt đầu, có dòng tiến độ mới hoặc kết thúc.
/// Trang web chỉ tải lại ảnh chụp văn phòng khi chữ ký đổi.
pub fn chu_ky(viec: &[ViecNen]) -> String {
    let mut v: Vec<String> = viec
        .iter()
        .map(|v| {
            format!(
                "{}|{}|{}|{}|{}",
                v.du_an,
                v.viec,
                v.xong,
                v.loi.is_some(),
                v.dong_cuoi.as_deref().unwrap_or("")
            )
        })
        .collect();
    v.sort();
    v.join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buoc_gia(xong: usize) -> Vec<TrangThaiBuoc> {
        quy_trinh::CAC_BUOC
            .iter()
            .enumerate()
            .map(|(i, b)| TrangThaiBuoc {
                buoc: *b,
                trang_thai: if i < xong { "xong" } else { "chua_chay" },
                luc: None,
            })
            .collect()
    }

    #[test]
    fn moi_viec_co_dung_agent() {
        let b = buoc_gia(0);
        assert_eq!(agent_cua_viec("kich_ban", &b), "bien_kich");
        assert_eq!(agent_cua_viec("hoi_dong:phan_tich", &b), "chu_toa");
        assert_eq!(agent_cua_viec("hoi_dong:bien_tap", &b), "bien_tap");
        assert_eq!(agent_cua_viec("phim:qa", &b), "qa_phim");
        assert_eq!(agent_cua_viec("phim:dung_3d", &b), "dung_3d");
        assert_eq!(agent_cua_viec("phim:tham_chieu", &b), "hoa_si");
        assert_eq!(agent_cua_viec("xuat_ban", &b), "phat_hanh");
    }

    #[test]
    fn ca_quy_trinh_la_agent_cua_buoc_dang_do() {
        assert_eq!(agent_cua_viec("tat_ca", &buoc_gia(0)), "thu_ky");
        assert_eq!(agent_cua_viec("tat_ca", &buoc_gia(3)), "bien_kich");
        assert_eq!(agent_cua_viec("tat_ca", &buoc_gia(6)), "dung_phim");
        assert_eq!(agent_cua_viec("tat_ca", &buoc_gia(9)), "giam_doc");
    }

    #[test]
    fn moi_agent_o_phong_co_that_va_moi_buoc_co_agent() {
        for a in AGENT {
            assert!(PHONG.iter().any(|p| p.0 == a.3), "{} ở phòng lạ", a.0);
        }
        for b in quy_trinh::CAC_BUOC {
            let ag = agent_cua_buoc(b.ma);
            assert!(
                AGENT.iter().any(|a| a.0 == ag && a.4 == 0),
                "bước {} không có agent",
                b.ma
            );
        }
    }

    #[test]
    fn chu_ky_doi_khi_viec_doi() {
        let mut v = vec![ViecNen {
            du_an: "NV001".into(),
            viec: "tat_ca".into(),
            bat_dau: "x".into(),
            xong: false,
            loi: None,
            dong_cuoi: None,
        }];
        let a = chu_ky(&v);
        v[0].dong_cuoi = Some("1. Nhập truyện: xong".into());
        let b = chu_ky(&v);
        v[0].xong = true;
        assert_ne!(a, b);
        assert_ne!(b, chu_ky(&v));
    }
}
