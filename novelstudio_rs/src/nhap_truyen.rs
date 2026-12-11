//! Nhập truyện từ PDF / DOCX / TXT và tách chương.
//!
//! - PDF đọc bằng PDFium (giữ đúng dấu tiếng Việt). Cần `pdfium.dll` (Windows) cạnh file .exe.
//! - Dòng PDF bị ngắt theo khổ trang: nối lại thành đoạn khi dòng chưa kết thúc bằng dấu câu.
//! - Tách chương theo dòng "Chương <số>: ..." theo thứ tự xuất hiện (nguồn có thể trùng số chương).
//! - `01_tai_lieu_goc` là bất biến: không bao giờ ghi đè chương đã có.

use crate::du_an::DuAn;
use crate::loi::{KetQua, Loi};
use crate::tien_ich::{bay_gio_utc, ghi_byte_nguyen_tu, ghi_van_ban_nguyen_tu, sha256_bytes};
use quick_xml::events::Event;
use regex::Regex;
use serde_json::json;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub const THU_MUC_CHUONG: &str = "01_tai_lieu_goc/chuong";

static TIEU_DE_CHUONG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:Chương|CHƯƠNG)\s+\d+\s*[:：]").expect("regex cố định"));

#[derive(Debug, Clone, PartialEq)]
pub struct Chuong {
    pub tieu_de: String,
    pub doan: Vec<String>,
}

impl Chuong {
    /// Định dạng file chương giống bản cũ: tiêu đề, dòng trống, mỗi đoạn một dòng.
    pub fn van_ban(&self) -> String {
        format!("{}\n\n{}\n", self.tieu_de, self.doan.join("\n"))
    }
}

#[derive(Debug)]
pub struct KetQuaTach {
    /// Phần trước chương đầu (tên truyện, tác giả...).
    pub phan_dau: Vec<String>,
    pub chuong: Vec<Chuong>,
    /// Tiêu đề lặp liền nhau đã gộp (lỗi trình bày của file nguồn).
    pub tieu_de_lap_da_gop: Vec<String>,
}

fn la_tieu_de(dong: &str) -> bool {
    dong.chars().count() <= 150 && TIEU_DE_CHUONG.is_match(dong)
}

/// Đọc file truyện thành danh sách đoạn theo đuôi file.
pub fn doc_doan(p: &Path) -> KetQua<Vec<String>> {
    let duoi = p
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let doan = match duoi.as_str() {
        "pdf" => noi_dong_pdf(&doc_dong_pdf(p)?),
        "docx" => doc_docx(p)?,
        "txt" | "md" => {
            let b = std::fs::read(p)?;
            let s = String::from_utf8(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b).to_vec())
                .map_err(|_| {
                    Loi::NhapTruyen(format!(
                        "{} không phải UTF-8. Hãy lưu lại file dạng UTF-8.",
                        p.display()
                    ))
                })?;
            s.lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        }
        "doc" => {
            return Err(Loi::NhapTruyen(
                "file .doc (Word cũ) chưa hỗ trợ: mở bằng Word rồi Lưu thành .docx".into(),
            ));
        }
        _ => {
            return Err(Loi::NhapTruyen(format!(
                "không hỗ trợ đuôi '.{duoi}' (chỉ nhận .pdf, .docx, .txt)"
            )));
        }
    };
    if doan.iter().map(|d| d.chars().count()).sum::<usize>() < 50 {
        return Err(Loi::NhapTruyen(format!(
            "{} gần như không có chữ. Nếu là PDF scan (ảnh chụp) thì cần OCR trước, app chưa làm OCR.",
            p.display()
        )));
    }
    Ok(doan)
}

/// Tìm thư viện PDFium: biến NOVELSTUDIO_PDFIUM, cạnh file .exe, thư mục hiện tại, rồi thư viện hệ thống.
fn nap_pdfium() -> KetQua<pdfium_render::prelude::Pdfium> {
    use pdfium_render::prelude::Pdfium;
    let mut thu: Vec<PathBuf> = vec![];
    if let Ok(p) = std::env::var("NOVELSTUDIO_PDFIUM") {
        thu.push(PathBuf::from(p));
    }
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        thu.push(Pdfium::pdfium_platform_library_name_at_path(&d));
    }
    thu.push(Pdfium::pdfium_platform_library_name_at_path("./"));
    for p in &thu {
        if p.is_file()
            && let Ok(b) = Pdfium::bind_to_library(p)
        {
            return Ok(Pdfium::new(b));
        }
    }
    Pdfium::bind_to_system_library()
        .map(Pdfium::new)
        .map_err(|e| {
            Loi::NhapTruyen(format!(
                "không nạp được PDFium ({e}). Đặt pdfium.dll cạnh NovelStudio.exe."
            ))
        })
}

/// Một dòng chữ trong PDF kèm cỡ chữ lớn nhất của dòng (để nhận ra tiêu đề in to).
#[derive(Debug, Clone)]
pub struct DongPdf {
    pub chu: String,
    pub co_chu: f32,
}

fn doc_dong_pdf(p: &Path) -> KetQua<Vec<DongPdf>> {
    let pdfium = nap_pdfium()?;
    let tl = pdfium.load_pdf_from_file(p, None).map_err(|e| {
        Loi::NhapTruyen(format!(
            "không mở được PDF {} ({e}). File có mật khẩu hoặc bị hỏng?",
            p.display()
        ))
    })?;
    let mut dong = vec![];
    for trang in tl.pages().iter() {
        let text = trang
            .text()
            .map_err(|e| Loi::NhapTruyen(format!("lỗi đọc chữ trong PDF: {e}")))?;
        let mut d = DongPdf {
            chu: String::new(),
            co_chu: 0.0,
        };
        for c in text.chars().iter() {
            match c.unicode_char() {
                Some('\n') => dong.push(std::mem::replace(
                    &mut d,
                    DongPdf {
                        chu: String::new(),
                        co_chu: 0.0,
                    },
                )),
                Some('\r') | None => {}
                Some(ch) => {
                    if !ch.is_whitespace() {
                        d.co_chu = d.co_chu.max(c.scaled_font_size().value);
                    }
                    d.chu.push(ch);
                }
            }
        }
        dong.push(d);
    }
    Ok(dong)
}
/// Dòng kết thúc đoạn: tận cùng bằng dấu câu kết thúc (kể cả sau dấu ngoặc kép đóng).
fn ket_thuc_doan(dong: &str) -> bool {
    let s = dong.trim_end();
    let goc = s.trim_end_matches(['”', '"', '’', '»', ')', '）', ']', '*']);
    let dong_ngoac = goc.len() != s.len();
    match goc.chars().last() {
        Some('.' | '!' | '?' | '…' | ';') => true,
        Some(':') => dong_ngoac,
        Some(_) => dong_ngoac && s.ends_with(['”', '"', '»']),
        None => true,
    }
}

/// Cỡ chữ thân bài: cỡ xuất hiện nhiều nhất (làm tròn 0,5pt).
fn co_chu_than(dong: &[DongPdf]) -> f32 {
    let mut dem: std::collections::HashMap<i32, usize> = std::collections::HashMap::new();
    for d in dong.iter().filter(|d| d.co_chu > 0.0) {
        *dem.entry((d.co_chu * 2.0).round() as i32).or_default() += 1;
    }
    dem.into_iter()
        .max_by_key(|(k, n)| (*n, -*k))
        .map(|(k, _)| k as f32 / 2.0)
        .unwrap_or(0.0)
}

/// Nối các dòng PDF bị ngắt theo khổ trang thành đoạn văn.
/// Tiêu đề chương in to: các dòng in to ngay sau nó là phần còn lại của tiêu đề.
pub fn noi_dong_pdf(dong: &[DongPdf]) -> Vec<String> {
    let than = co_chu_than(dong);
    let in_to = |d: &DongPdf| than > 0.0 && d.co_chu > than * 1.15;
    let gon = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut doan: Vec<String> = vec![];
    let mut dang = String::new();
    let mut chu_hoa_tho = false; // chữ cái đầu đoạn in lớn (drop cap) tách riêng một dòng
    let mut trong_tieu_de = false;
    let xong = |dang: &mut String, doan: &mut Vec<String>| {
        let t = gon(dang);
        if !t.is_empty() {
            doan.push(t);
        }
        dang.clear();
    };
    for d in dong {
        let l = d.chu.trim();
        if l.is_empty() {
            continue;
        }
        if la_tieu_de(l) {
            xong(&mut dang, &mut doan);
            doan.push(gon(l));
            trong_tieu_de = in_to(d);
            continue;
        }
        if trong_tieu_de && in_to(d) {
            let td = doan.last_mut().expect("vừa thêm tiêu đề");
            td.push(' ');
            td.push_str(&gon(l));
            continue;
        }
        trong_tieu_de = false;
        if chu_hoa_tho {
            dang.push_str(l);
            chu_hoa_tho = false;
        } else {
            if !dang.is_empty() {
                dang.push(' ');
            }
            dang.push_str(l);
        }
        if l.chars().count() == 1 && l.chars().all(char::is_uppercase) {
            chu_hoa_tho = true;
        } else if ket_thuc_doan(l) {
            xong(&mut dang, &mut doan);
        }
    }
    xong(&mut dang, &mut doan);
    doan
}

fn doc_docx(p: &Path) -> KetQua<Vec<String>> {
    let f = std::fs::File::open(p)?;
    let mut z = zip::ZipArchive::new(f)
        .map_err(|e| Loi::NhapTruyen(format!("{} không phải DOCX hợp lệ ({e})", p.display())))?;
    let mut xml = String::new();
    z.by_name("word/document.xml")
        .map_err(|_| Loi::NhapTruyen("DOCX thiếu word/document.xml".into()))?
        .read_to_string(&mut xml)?;
    let mut r = quick_xml::Reader::from_str(&xml);
    let (mut doan, mut dang, mut trong_t) = (vec![], String::new(), false);
    loop {
        match r
            .read_event()
            .map_err(|e| Loi::NhapTruyen(format!("DOCX hỏng XML: {e}")))?
        {
            Event::Start(e) if e.local_name().as_ref() == "t" => trong_t = true,
            Event::End(e) if e.local_name().as_ref() == "t" => trong_t = false,
            Event::Empty(e) if matches!(e.local_name().as_ref(), "tab") => dang.push(' '),
            Event::Empty(e) if matches!(e.local_name().as_ref(), "br" | "cr") => dang.push('\n'),
            Event::Text(t) if trong_t => dang.push_str(&t.xml10_content()),
            Event::GeneralRef(g) if trong_t => {
                let c = match g.resolve_char_ref() {
                    Ok(Some(c)) => Some(c),
                    _ => match g.as_ref() {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => None,
                    },
                };
                dang.extend(c);
            }
            Event::End(e) if e.local_name().as_ref() == "p" => {
                doan.extend(
                    dang.split('\n')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from),
                );
                dang.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(doan)
}

/// Tách danh sách đoạn thành chương theo thứ tự xuất hiện tiêu đề.
pub fn tach_chuong(doan: &[String]) -> KetQua<KetQuaTach> {
    let mut kq = KetQuaTach {
        phan_dau: vec![],
        chuong: vec![],
        tieu_de_lap_da_gop: vec![],
    };
    for d in doan {
        if la_tieu_de(d) {
            // Tiêu đề lặp liền nhau (chưa có nội dung) là lỗi trình bày: gộp.
            if let Some(c) = kq.chuong.last()
                && c.tieu_de == *d
                && c.doan.is_empty()
            {
                kq.tieu_de_lap_da_gop.push(d.clone());
                continue;
            }
            kq.chuong.push(Chuong {
                tieu_de: d.clone(),
                doan: vec![],
            });
        } else if let Some(c) = kq.chuong.last_mut() {
            c.doan.push(d.clone());
        } else {
            kq.phan_dau.push(d.clone());
        }
    }
    if kq.chuong.is_empty() {
        return Err(Loi::NhapTruyen(
            "không tìm thấy dòng tiêu đề chương nào (cần dạng 'Chương 1: Tên chương')".into(),
        ));
    }
    Ok(kq)
}

pub fn ten_tep_chuong(so_thu_tu: usize) -> String {
    format!("chuong_{so_thu_tu:05}.txt")
}

#[derive(Debug, serde::Serialize)]
pub struct BaoCaoNhap {
    pub so_chuong: usize,
    pub da_ghi: bool,
    pub tieu_de_lap_da_gop: Vec<String>,
    /// Khi dự án đã có chương: các vị trí có tiêu đề hoặc nội dung khác bản đang có.
    pub lech_voi_ban_co: Vec<String>,
    pub ghi_chu: String,
}

fn bo_khoang_trang(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

/// Nhập truyện vào dự án. Nếu dự án đã có chương thì chỉ đối chiếu, không ghi đè.
pub fn nhap(da: &DuAn, nguon: &Path) -> KetQua<BaoCaoNhap> {
    let doan = doc_doan(nguon)?;
    let t = tach_chuong(&doan)?;
    let thu_muc = da.p(THU_MUC_CHUONG)?;
    let co_san: Vec<String> = da.chuong_nguon();
    if !co_san.is_empty() {
        let mut lech = vec![];
        for (i, c) in t.chuong.iter().enumerate() {
            let ten = ten_tep_chuong(i + 1);
            match da.doc_chuong(&ten) {
                Ok((s, _)) if s.lines().next().unwrap_or("").trim() == c.tieu_de => {
                    // Cùng tiêu đề vẫn có thể khác thân bài (bản sửa của tác giả): so cả nội dung,
                    // bỏ qua khác biệt khoảng trắng/xuống dòng do cách trình bày.
                    if bo_khoang_trang(&s) != bo_khoang_trang(&c.van_ban()) {
                        lech.push(format!("{ten}: cùng tiêu đề nhưng nội dung khác"));
                    }
                }
                Ok((s, _)) => lech.push(format!(
                    "{ten}: có '{}' / mới '{}'",
                    s.lines().next().unwrap_or("").trim(),
                    c.tieu_de
                )),
                Err(_) => lech.push(format!("{ten}: chưa có trong dự án")),
            }
        }
        if co_san.len() != t.chuong.len() {
            lech.push(format!(
                "số chương: có {} / mới {}",
                co_san.len(),
                t.chuong.len()
            ));
        }
        // Lần nhập trước dừng giữa chừng (đã có chương, chưa có manifest): nếu các chương đã ghi khớp
        // đúng bản này thì nhập tiếp phần còn thiếu; lệch bất kỳ thì dừng để người xem, không ghi đè.
        if !da.p(crate::du_an::TEP_MANIFEST_NGUON)?.exists() {
            let lech_that: Vec<&String> = lech
                .iter()
                .filter(|l| !l.ends_with("chưa có trong dự án") && !l.starts_with("số chương"))
                .collect();
            if co_san.len() > t.chuong.len() || !lech_that.is_empty() {
                return Err(Loi::NhapTruyen(format!(
                    "lần nhập trước bị dừng giữa chừng và các chương đã ghi không khớp bản này: {lech_that:?}. Cần xem tay, không tự ghi đè."
                )));
            }
        } else {
            return Ok(BaoCaoNhap {
                so_chuong: t.chuong.len(),
                da_ghi: false,
                tieu_de_lap_da_gop: t.tieu_de_lap_da_gop,
                lech_voi_ban_co: lech,
                ghi_chu:
                    "dự án đã có chương: chỉ đối chiếu, không ghi đè (01_tai_lieu_goc bất biến)"
                        .into(),
            });
        }
    }
    let ten_nguon = nguon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "nguon".into());
    let duoi = nguon
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let rel_nguon = format!("01_tai_lieu_goc/nguon_{duoi}/{ten_nguon}");
    let p_nguon = da.p(&rel_nguon)?;
    let byte_nguon = std::fs::read(nguon)?;
    if !p_nguon.exists() {
        ghi_byte_nguyen_tu(&p_nguon, &byte_nguon)?;
    }
    std::fs::create_dir_all(&thu_muc)?;
    for (i, c) in t.chuong.iter().enumerate() {
        let p = thu_muc.join(ten_tep_chuong(i + 1));
        // Chương đã ghi ở lần nhập dở trước, đúng nội dung: giữ nguyên, đi tiếp.
        if p.exists() && std::fs::read_to_string(&p).is_ok_and(|s| s == c.van_ban()) {
            continue;
        }
        if p.exists() {
            return Err(Loi::NhapTruyen(format!(
                "{} đã tồn tại: dừng để không ghi đè",
                p.display()
            )));
        }
        ghi_van_ban_nguyen_tu(&p, &c.van_ban())?;
    }
    if !t.phan_dau.is_empty() {
        ghi_van_ban_nguyen_tu(
            &da.p("01_tai_lieu_goc/phan_dau.txt")?,
            &(t.phan_dau.join("\n") + "\n"),
        )?;
    }
    let ma_su_kien = format!("nhap_truyen:{}", sha256_bytes(&byte_nguon));
    let da_ghi_nk = da
        .nhat_ky
        .doc()?
        .su_kien
        .iter()
        .any(|e| e["event_id"] == ma_su_kien.as_str());
    if !da_ghi_nk {
        da.nhat_ky.ghi(
        "nhap_truyen",
        json!({"nguon": rel_nguon, "sha256_nguon": sha256_bytes(&byte_nguon), "so_chuong": t.chuong.len(),
            "tieu_de_lap_da_gop": t.tieu_de_lap_da_gop, "luc": bay_gio_utc()}),
        None,
        Some(ma_su_kien),
    )?;
    }
    crate::du_an::lap_manifest_nguon(da)?;
    Ok(BaoCaoNhap {
        so_chuong: t.chuong.len(),
        da_ghi: true,
        tieu_de_lap_da_gop: t.tieu_de_lap_da_gop,
        lech_voi_ban_co: vec![],
        ghi_chu: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn noi_dong_bi_ngat() {
        // (chữ, cỡ chữ): tiêu đề in 20pt, thân bài 11pt, chữ đầu đoạn in to 30pt.
        let d: Vec<DongPdf> = [
            ("Chương 10: Kỹ năng hệ lôi cấp 7,", 20.0),
            ("Lôi Đoạn! (2)", 20.0),
            ("“Ta là Hệ Thống, chuyên tâm", 11.0),
            ("bồi dưỡng sủng thú mạnh nhất!”", 11.0),
            ("Tô Bình kinh ngạc.", 11.0),
            ("L", 30.0),
            ("à một trạch nam cả ngày", 11.0),
            ("ở nhà.", 11.0),
            ("Hắn hỏi:", 11.0),
            ("“Gỡ bỏ hệ thống?”", 11.0),
            ("Chương 11: Ngắn", 20.0),
            ("Một dòng thân bài", 11.0),
        ]
        .iter()
        .map(|(c, s)| DongPdf {
            chu: c.to_string(),
            co_chu: *s,
        })
        .collect();
        assert_eq!(
            noi_dong_pdf(&d),
            v(&[
                "Chương 10: Kỹ năng hệ lôi cấp 7, Lôi Đoạn! (2)",
                "“Ta là Hệ Thống, chuyên tâm bồi dưỡng sủng thú mạnh nhất!”",
                "Tô Bình kinh ngạc.",
                "Là một trạch nam cả ngày ở nhà.",
                "Hắn hỏi: “Gỡ bỏ hệ thống?”",
                "Chương 11: Ngắn",
                "Một dòng thân bài",
            ])
        );
    }

    #[test]
    fn tach_chuong_gop_tieu_de_lap_va_giu_so_trung() {
        let d = v(&[
            "Tên truyện",
            "Chương 1: A",
            "x",
            "Chương 2: B",
            "Chương 2: B",
            "y",
            "Chương 2: B",
            "z",
        ]);
        let t = tach_chuong(&d).unwrap();
        assert_eq!(t.phan_dau, v(&["Tên truyện"]));
        assert_eq!(
            t.chuong.len(),
            3,
            "trùng số nhưng có nội dung riêng vẫn là chương riêng"
        );
        assert_eq!(t.tieu_de_lap_da_gop, v(&["Chương 2: B"]));
        assert_eq!(t.chuong[1].van_ban(), "Chương 2: B\n\ny\n");
        assert!(tach_chuong(&v(&["không có chương"])).is_err());
        assert!(!la_tieu_de("Chương 3 là chương hay nhất"));
    }

    #[test]
    fn docx_va_txt() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("truyện mẫu.docx");
        {
            let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            z.start_file(
                "word/document.xml",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            use std::io::Write;
            let body = r#"<?xml version="1.0"?><w:document xmlns:w="x"><w:body>
<w:p><w:r><w:t>Chương 1: Mở đầu</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Tô Bình &amp; </w:t></w:r><w:r><w:t>sủng thú đi dạo rất lâu, rất lâu.</w:t></w:r></w:p>
</w:body></w:document>"#;
            z.write_all(body.as_bytes()).unwrap();
            z.finish().unwrap();
        }
        assert_eq!(
            doc_doan(&p).unwrap(),
            v(&[
                "Chương 1: Mở đầu",
                "Tô Bình & sủng thú đi dạo rất lâu, rất lâu."
            ])
        );
        let t = d.path().join("a.txt");
        std::fs::write(
            &t,
            "\u{feff}Chương 1: A\r\nmột đoạn văn đủ dài để không bị coi là file rỗng nhé bạn\r\n",
        )
        .unwrap();
        assert_eq!(doc_doan(&t).unwrap().len(), 2);
        std::fs::write(&t, "").unwrap();
        assert!(doc_doan(&t).is_err());
        assert!(doc_doan(&d.path().join("x.doc")).is_err());
    }
}
