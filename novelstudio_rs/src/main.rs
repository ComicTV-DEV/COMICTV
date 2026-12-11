//! NovelStudio.exe: bấm đúp để mở app (giao diện trên trình duyệt); thêm lệnh để dùng dòng lệnh.

use clap::{Parser, Subcommand};
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, tim_goc, xac_minh_gia};
use novelstudio::loi::{KetQua, Loi};
use novelstudio::{du_an, nhap_truyen, quy_trinh, ui};
use std::io::{BufRead, Write};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "NovelStudio",
    version,
    about = "Biến tiểu thuyết thành video. Không có lệnh: mở giao diện."
)]
struct Lenh {
    /// Thư mục gốc NovelStudio (mặc định: tự tìm từ vị trí file .exe hoặc thư mục hiện tại).
    #[arg(long, global = true)]
    goc: Option<PathBuf>,
    #[command(subcommand)]
    viec: Option<Viec>,
}

#[derive(Subcommand)]
enum Viec {
    /// Mở giao diện (mặc định).
    MoApp {
        /// Không tự mở trình duyệt.
        #[arg(long)]
        khong_mo_trinh_duyet: bool,
    },
    /// Xem các dự án và trạng thái 9 bước.
    TrangThai,
    /// Nhập file truyện (PDF/DOCX/TXT) vào một dự án.
    Nhap { ma: String, tep: PathBuf },
    /// Chạy một bước (bible, nhan_vat, kich_ban, hinh, long_tieng, dung_phim, kiem_dinh, xuat_ban) hoặc tat_ca.
    Chay { ma: String, buoc: String },
    /// Đặt ngân sách API (USD) cho một dự án. Chỉ chủ dự án, có hỏi xác nhận.
    NganSach { ma: String, usd: f64 },
    /// Xác nhận đã đối chiếu giá một model với trang giá chính thức (chưa xác nhận thì không gọi được).
    XacMinhGia {
        model: String,
        #[arg(long, default_value = "anthropic")]
        nha_cung_cap: String,
    },
    /// Mở/đóng cổng API trả phí. Chỉ chủ dự án, chạy tay, có hỏi xác nhận.
    Cong {
        #[command(subcommand)]
        viec: ViecCong,
    },
}

#[derive(Subcommand)]
enum ViecCong {
    MoApi {
        #[arg(long)]
        nha_cung_cap: String,
        #[arg(long)]
        ngan_sach_usd: f64,
        #[arg(long)]
        tran_moi_viec_usd: f64,
    },
    DongApi,
}

fn hoi(cau: &str) -> KetQua<String> {
    print!("{cau}");
    std::io::stdout().flush()?;
    let mut s = String::new();
    std::io::stdin().lock().read_line(&mut s)?;
    Ok(s.trim().to_string())
}

fn tim_thu_muc_goc(goc: Option<PathBuf>) -> KetQua<PathBuf> {
    if let Some(g) = goc {
        return Ok(g);
    }
    let exe = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(PathBuf::from));
    for bat_dau in exe.into_iter().chain(std::env::current_dir().ok()) {
        if let Ok(g) = tim_goc(&bat_dau) {
            return Ok(g);
        }
    }
    Err(Loi::CauHinh("không tìm thấy thư mục NovelStudio. Đặt NovelStudio.exe trong thư mục NovelStudio (cạnh CLAUDE.md và 01_cau_hinh).".into()))
}

fn chay(l: Lenh) -> KetQua<()> {
    let goc = tim_thu_muc_goc(l.goc)?;
    match l.viec.unwrap_or(Viec::MoApp {
        khong_mo_trinh_duyet: false,
    }) {
        Viec::MoApp {
            khong_mo_trinh_duyet,
        } => ui::chay_app(goc, !khong_mo_trinh_duyet),
        Viec::TrangThai => {
            let cfg = CauHinh::nap(&goc)?;
            println!(
                "Cổng API: {} (ngân sách {} USD){}",
                cfg.cong["EXTERNAL_API"],
                cfg.cong["MVP_EXTERNAL_API_BUDGET_USD"],
                if cfg.loi_cong.is_empty() {
                    String::new()
                } else {
                    format!(" - LỖI, coi như đóng: {}", cfg.loi_cong.join("; "))
                }
            );
            for da in du_an::ds_du_an(&cfg) {
                let da = da?;
                println!(
                    "\n{} {} ({} chương)",
                    da.project_id,
                    da.tieu_de(),
                    da.chuong_nguon().len()
                );
                for b in quy_trinh::trang_thai(&da) {
                    println!("  {}. {:<12} {}", b.buoc.so, b.buoc.ten, b.trang_thai);
                }
            }
            Ok(())
        }
        Viec::Nhap { ma, tep } => {
            let cfg = CauHinh::nap(&goc)?;
            let bc = nhap_truyen::nhap(&du_an::tim_du_an(&cfg, &ma)?, &tep)?;
            println!("{}", serde_json::to_string_pretty(&bc)?);
            Ok(())
        }
        Viec::Chay { ma, buoc } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            if buoc == "tat_ca" {
                quy_trinh::chay_tat_ca(&cfg, &da, |b, kq| match kq {
                    Ok(v) => println!("{}. {}: xong {v}", b.so, b.ten),
                    Err(e) => println!("{}. {}: LỖI {e}", b.so, b.ten),
                })
            } else {
                println!("{}", quy_trinh::chay_buoc(&cfg, &da, &buoc)?);
                Ok(())
            }
        }
        Viec::NganSach { ma, usd } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let nguoi = hoi("Tên chủ dự án (người thật) thực hiện thay đổi: ")?;
            if hoi(&format!(
                "Đặt ngân sách {ma} = {usd} USD - gõ CO để tiếp tục: "
            ))? != "CO"
            {
                println!("Đã hủy, không đổi gì.");
                return Ok(());
            }
            du_an::dat_ngan_sach(&da, usd, &nguoi)?;
            println!("Đã ghi ngân sách {ma} = {usd} USD.");
            Ok(())
        }
        Viec::XacMinhGia {
            model,
            nha_cung_cap,
        } => {
            let cfg = CauHinh::nap(&goc)?;
            let g = &cfg.nha_cung_cap["nha_cung_cap"][&nha_cung_cap]["bang_gia"][&model];
            if nha_cung_cap == novelstudio::gemini_anh::NCC {
                println!(
                    "Giá đang ghi cho {nha_cung_cap}/{model}: {} USD mỗi ảnh.",
                    g["input_usd_moi_trieu"].as_f64().unwrap_or(f64::NAN) / 1e6
                );
            } else {
                println!(
                    "Giá đang ghi cho {nha_cung_cap}/{model} (USD mỗi 1 triệu token; Google TTS: mỗi 1 triệu ký tự): vào {}, ra {}.",
                    g["input_usd_moi_trieu"], g["output_usd_moi_trieu"]
                );
            }
            println!("Đối chiếu ở trang giá chính thức trước khi xác nhận.");
            let nguoi = hoi("Tên chủ dự án (người thật) đã đối chiếu: ")?;
            if hoi("Giá trên khớp trang chính thức - gõ CO để xác nhận: ")? != "CO" {
                println!("Đã hủy, không đổi gì.");
                return Ok(());
            }
            xac_minh_gia(&goc, &nha_cung_cap, &model, &nguoi)?;
            println!("Đã xác nhận giá {model}.");
            Ok(())
        }
        Viec::Cong { viec } => {
            let nguoi = hoi("Tên chủ dự án (người thật) thực hiện thay đổi: ")?;
            let (ten, ncc, ns, tran) = match &viec {
                ViecCong::MoApi {
                    nha_cung_cap,
                    ngan_sach_usd,
                    tran_moi_viec_usd,
                } => (
                    "mo-api",
                    Some(nha_cung_cap.as_str()),
                    Some(*ngan_sach_usd),
                    Some(*tran_moi_viec_usd),
                ),
                ViecCong::DongApi => ("dong-api", None, None, None),
            };
            if hoi(&format!(
                "Xác nhận {ten} {} - gõ CO để tiếp tục: ",
                ncc.unwrap_or("")
            ))? != "CO"
            {
                println!("Đã hủy, không đổi gì.");
                return Ok(());
            }
            let moi = doi_trang_thai_cong(&goc, ten, &nguoi, ncc, ns, tran)?;
            println!("Đã ghi. EXTERNAL_API = {}", moi["EXTERNAL_API"]);
            Ok(())
        }
    }
}

fn main() {
    let l = Lenh::parse();
    let la_app = l.viec.is_none();
    if let Err(e) = chay(l) {
        eprintln!("LỖI: {e}");
        if la_app {
            // Bấm đúp mở app: giữ cửa sổ để người dùng đọc được lỗi.
            let _ = hoi("Nhấn Enter để đóng...");
        }
        std::process::exit(1);
    }
}
