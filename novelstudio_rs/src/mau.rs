//! Truyện mẫu 3 chương do NovelStudio tự viết (không có tác giả bên thứ ba) để chạy thử toàn bộ quy trình.

use crate::du_an::{DuAn, TEP_QUYEN};
use crate::loi::KetQua;
use crate::tien_ich::{bay_gio_utc, ghi_json_nguyen_tu};
use serde_json::json;
use std::io::Write;
use std::path::Path;

pub const TIEU_DE: &str = "Người Gác Đèn Biển Cuối Cùng (truyện mẫu)";

pub const CHUONG: [(&str, &[&str]); 3] = [
    (
        "Chương 1: Ngọn Đèn Trên Mỏm Đá",
        &[
            "Trên mỏm đá cuối cùng của làng chài, ngọn hải đăng cũ vẫn sáng mỗi đêm dù tàu thuyền đã thưa dần.",
            "Lão Hà Phong đã gác đèn ở đây bốn mươi năm, quen từng tiếng sóng như quen hơi thở của chính mình.",
            "Cháu gái lão là Hà Mai mười hai tuổi, ngày nào cũng leo hết một trăm lẻ tám bậc thang để mang cơm lên cho ông.",
            "Tối hôm ấy, Hà Mai thấy ngọn đèn chớp hai lần rồi tắt hẳn, trong khi ngoài khơi có một đốm sáng xanh đang trôi lại gần.",
        ],
    ),
    (
        "Chương 2: Đốm Sáng Xanh",
        &[
            "Hà Phong cầm chiếc đèn bão, dắt cháu xuống bãi đá ướt nơi đốm sáng xanh vừa dạt vào bờ.",
            "Đó là một chiếc lồng kính nhỏ, bên trong có một con sứa phát sáng đang co mình lại vì sợ hãi.",
            "Hà Mai khẽ chạm vào lớp kính lạnh, và con sứa bỗng tỏa ra thứ ánh sáng ấm áp như nắng sớm.",
            "Cùng lúc đó, ngọn hải đăng trên mỏm đá bừng sáng trở lại, mạnh hơn bất cứ đêm nào trước đây.",
        ],
    ),
    (
        "Chương 3: Lời Hẹn Với Biển",
        &[
            "Sáng hôm sau, Hà Phong kể rằng ngày xưa ông nội lão từng cứu một sinh vật biển phát sáng như vậy.",
            "Người ta tin rằng ngọn đèn chỉ sáng mãi khi có người canh giữ nó bằng cả tấm lòng.",
            "Hà Mai mang chiếc lồng kính ra mép nước, mở nắp, và nhìn con sứa xanh lặn dần về phía chân trời.",
            "Từ đó, mỗi tối cô bé lại cùng ông leo lên đỉnh tháp, học cách lau kính và lắng nghe tiếng sóng.",
        ],
    ),
];

fn thoat_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Ghi truyện mẫu thành file .docx tối giản (đủ để Word mở và app đọc được).
pub fn ghi_docx_mau(p: &Path) -> KetQua<()> {
    let mut than = String::new();
    let doan = |s: &str| {
        format!(
            "<w:p><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            thoat_xml(s)
        )
    };
    than.push_str(&doan(TIEU_DE));
    for (td, cac_doan) in CHUONG {
        than.push_str(&doan(td));
        for d in cac_doan {
            than.push_str(&doan(d));
        }
    }
    let tep = [
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{than}</w:body></w:document>"#)),
    ];
    let mut z = zip::ZipWriter::new(std::fs::File::create(p)?);
    for (ten, nd) in tep {
        z.start_file(ten, zip::write::SimpleFileOptions::default())
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        z.write_all(nd.as_bytes())?;
    }
    z.finish()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(())
}

/// Hồ sơ quyền cho truyện mẫu tự viết: chỉ phân tích và tạo tài sản nội bộ, KHÔNG có quyền phát hành.
pub fn ghi_quyen_truyen_mau(da: &DuAn) -> KetQua<()> {
    ghi_json_nguyen_tu(
        &da.p(TEP_QUYEN)?,
        &json!({"phien_ban_hop_dong": "2.0", "project_id": da.project_id, "phien_ban": 1, "trang_thai": "DA_UY_QUYEN",
            "pham_vi": ["phan_tich_noi_bo", "tao_tai_san_noi_bo"],
            "bang_chung": [{"ma_bang_chung": format!("BC-{}-MAU", da.project_id), "project_id": da.project_id, "loai": "khac",
                "mo_ta": "Truyện mẫu do NovelStudio tự viết để chạy thử, không có tác giả bên thứ ba.",
                "tep": null, "sha256_tep": null, "trang_thai": "DA_XAC_MINH"}],
            "nguoi_xac_nhan": "du_lieu_tong_hop (khong phai tac pham that)", "xac_nhan_luc": bay_gio_utc(), "het_han": null,
            "ghi_chu": "CHỈ cho chạy thử nội bộ trên truyện mẫu. KHÔNG có quyền phát hành."}),
    )
}
