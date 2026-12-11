//! Đối chiếu nhập NV001 (PDF thật) với 1.426 chương đã có. Chạy tay:
//! NOVELSTUDIO_PDFIUM=... NOVELSTUDIO_NV001_PDF=... NOVELSTUDIO_NV001_CHUONG=... cargo test --release --test nv001 -- --ignored --nocapture
use novelstudio::nhap_truyen::{doc_doan, tach_chuong, ten_tep_chuong};
use std::path::PathBuf;

#[test]
#[ignore = "cần file PDF NV001 và thư viện PDFium"]
fn nv001_ra_dung_1426_chuong_khop_tieu_de() {
    let pdf = PathBuf::from(std::env::var("NOVELSTUDIO_NV001_PDF").unwrap());
    let cu = PathBuf::from(std::env::var("NOVELSTUDIO_NV001_CHUONG").unwrap());
    let bat_dau = std::time::Instant::now();
    let t = tach_chuong(&doc_doan(&pdf).unwrap()).unwrap();
    println!(
        "đọc + tách: {:.1}s, gộp tiêu đề lặp: {:?}",
        bat_dau.elapsed().as_secs_f64(),
        t.tieu_de_lap_da_gop
    );
    assert_eq!(t.chuong.len(), 1426);
    if let Ok(d) = std::env::var("NOVELSTUDIO_DUMP") {
        for (i, c) in t.chuong.iter().enumerate() {
            std::fs::write(PathBuf::from(&d).join(ten_tep_chuong(i + 1)), c.van_ban()).unwrap();
        }
    }
    let chuan = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    // Bản cũ đổi dấu chấm lửng và ngoặc cong trong tiêu đề sang ASCII; chữ vẫn giống nhau.
    let dau = |s: &str| {
        s.replace('…', "...")
            .replace(['‘', '’'], "'")
            .replace(['“', '”'], "\"")
    };
    let (mut khop_noi_dung, mut lech, mut sai_td) = (0, vec![], vec![]);
    for (i, c) in t.chuong.iter().enumerate() {
        let s = std::fs::read_to_string(cu.join(ten_tep_chuong(i + 1))).unwrap();
        let (tieu_de, than) = s.split_once('\n').unwrap_or((&s, ""));
        if dau(&c.tieu_de) != dau(tieu_de.trim()) {
            sai_td.push(format!("{} | {} | {}", i + 1, c.tieu_de, tieu_de.trim()));
        }
        if chuan(&c.doan.join(" ")) == chuan(than) {
            khop_noi_dung += 1;
        } else if lech.len() < 30 {
            lech.push(i + 1);
        }
    }
    for s in &sai_td {
        println!("SAI {s}");
    }
    assert!(sai_td.is_empty(), "{} tiêu đề lệch", sai_td.len());
    println!(
        "tiêu đề khớp 1426/1426; nội dung (bỏ qua khoảng trắng) khớp {khop_noi_dung}/1426; ví dụ lệch: {lech:?}"
    );
}
