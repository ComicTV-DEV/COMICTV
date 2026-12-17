//! NovelStudio.exe: bấm đúp để mở app (giao diện trên trình duyệt); thêm lệnh để dùng dòng lệnh.
// Windows: app có giao diện, bấm đúp không bật cửa sổ đen. Dòng lệnh vẫn in được nhờ cua_so.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod cua_so;

use clap::{Parser, Subcommand};
use novelstudio::cau_hinh::{CauHinh, doi_trang_thai_cong, tim_goc, xac_minh_gia};
use novelstudio::loi::{KetQua, Loi};
use novelstudio::{bible_phim, du_an, hang_phim, hoi_dong, nhap_truyen, qa_phim, quy_trinh, ui};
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
    /// Đội tự vận hành: kiểm một thay đổi git có được tự gộp không (vùng cấm, trần dòng, phanh khẩn cấp).
    /// Thoát mã 0 = được tự gộp, mã 2 = phải chờ Trí.
    KiemVungCam {
        /// So với nhánh hoặc commit này (git diff <tu>...HEAD).
        #[arg(long, default_value = "origin/main")]
        tu: String,
        /// Đọc diff từ tệp thay vì gọi git.
        #[arg(long)]
        tep_diff: Option<PathBuf>,
    },
    /// Phòng Tư liệu: tìm ảnh lịch sử, hiện vật và bài Wikipedia trong kho mở (miễn phí, cần mở cổng
    /// wikipedia hoặc thu_vien_mo), lưu vào thư viện dùng chung kèm nguồn, giấy phép và note Obsidian.
    TuLieu {
        #[command(subcommand)]
        viec: ViecTuLieu,
    },
    /// Sổ tay Obsidian (bộ não thứ hai): xuất Bible, nhân vật, kịch bản, tư liệu thành note có liên kết
    /// trong 06_kho_tri_thuc, hoặc tìm trong mọi note của vault. 0 đồng, không ra mạng.
    KhoTriThuc {
        #[command(subcommand)]
        viec: ViecKho,
    },
    /// Kiểm tra sẵn sàng chạy thật một tập: đơn giá, khóa, cổng, ngân sách, ước tính USD, việc còn thiếu.
    SanSang { ma: String },
    /// Hội đồng thẩm định, biên tập, chấm điểm truyện (tiền kỳ). Giai đoạn: phan_tich, phan_bien,
    /// viet_lai, cham_diem, xuat_ho_so hoặc tat_ca. Mặc định 3 chương đầu.
    HoiDong {
        ma: String,
        #[arg(default_value = "tat_ca")]
        giai_doan: String,
        /// Chương bắt đầu (đếm từ 1).
        #[arg(long)]
        tu: Option<usize>,
        /// Chương kết thúc (gồm cả chương này).
        #[arg(long)]
        den: Option<usize>,
        /// Cả truyện (mọi chương). Rất tốn nếu chạy thật: xem --uoc-tinh trước.
        #[arg(long)]
        ca_truyen: bool,
        /// Chỉ in ước tính chi phí, không chạy gì.
        #[arg(long)]
        uoc_tinh: bool,
    },
    /// Biên tập văn học: đánh dấu đoạn văn thiếu tự nhiên (trích nguyên văn, vị trí, lý do, gợi ý) trước khi
    /// viết lại. Cổng Claude đóng: chỉ máy (0 đồng). --uoc-tinh: chỉ in ước tính.
    BienTap {
        ma: String,
        #[arg(long)]
        tu: Option<usize>,
        #[arg(long)]
        den: Option<usize>,
        #[arg(long)]
        ca_truyen: bool,
        #[arg(long)]
        uoc_tinh: bool,
    },
    /// Mô hình hãng phim: hội đồng sản xuất, dây chuyền 14 công đoạn, công cụ; có mã dự án thì kèm tiến độ.
    HangPhim { ma: Option<String> },
    /// Dựng 7 Bible điện ảnh (nhân vật, môi trường, đạo cụ, hoạt hình, camera, ánh sáng, màu). 0 đồng.
    BiblePhim { ma: String },
    /// Dựng animatic 3D bằng Blender (cảnh khối, máy và ánh sáng theo kịch bản + Bible). 0 đồng, cần Blender.
    /// --chi-ke-hoach: chỉ ghi kế hoạch cảnh (không cần Blender).
    #[command(name = "dung-3d")]
    Dung3d {
        ma: String,
        #[arg(long)]
        chi_ke_hoach: bool,
    },
    /// Khẩu hình theo lời thoại (Rhubarb Lip Sync, 0 đồng): cần lời đọc bước 6 và Rhubarb (cạnh exe hoặc C:\NovelStudio_local\rhubarb).
    #[command(name = "khau-hinh")]
    KhauHinh { ma: String },
    /// Tạo mô hình 3D nhân vật qua Meshy (TỐN TIỀN: cần cổng meshy). --uoc-tinh: chỉ ước tính.
    #[command(name = "mo-hinh-3d")]
    MoHinh3d {
        ma: String,
        #[arg(long)]
        uoc_tinh: bool,
    },
    /// Phủ phong cách AI lên animatic cho shot quan trọng (Gemini + Kling, TỐN TIỀN: cần cả hai cổng). --uoc-tinh: chỉ ước tính.
    #[command(name = "phu-phong-cach")]
    PhuPhongCach {
        ma: String,
        #[arg(long)]
        uoc_tinh: bool,
    },
    /// Kiểm hình từng shot bằng AI thị giác (Claude, TỐN TIỀN: cần cổng anthropic). --uoc-tinh: chỉ ước tính.
    QaThiGiac {
        ma: String,
        #[arg(long)]
        uoc_tinh: bool,
    },
    /// Chọn hướng viết lại cho một lô của hội đồng (mã lô dạng C00001-00003). Không có mã hướng thì in danh
    /// sách hướng để chọn. Hướng `tu_viet` cần --ghi-chu mô tả hướng của anh. 0 đồng.
    HoiDongChonHuong {
        ma: String,
        lo: String,
        huong: Option<String>,
        #[arg(long)]
        ghi_chu: Option<String>,
    },
    /// QA điện ảnh từng shot (10 tiêu chí, lỗi có bằng chứng và cách sửa). 0 đồng.
    QaPhim { ma: String },
    /// Người duyệt shot sau khi xem (mã shot, hoặc tat_ca cho mọi shot đang chờ). Shot còn lỗi bị từ chối.
    DuyetShot {
        ma: String,
        #[arg(required = true)]
        shot: Vec<String>,
        #[arg(long, default_value = "")]
        ghi_chu: String,
    },
    /// Style DNA văn học của các chương (nhịp câu, thoại, giọng nhân vật) và độ lệch của bản biên tập. 0 đồng.
    VanPhong {
        ma: String,
        #[arg(long)]
        tu: Option<usize>,
        #[arg(long)]
        den: Option<usize>,
    },
    /// Mở/đóng cổng API trả phí. Chỉ chủ dự án, chạy tay, có hỏi xác nhận.
    Cong {
        #[command(subcommand)]
        viec: ViecCong,
    },
}

#[derive(Subcommand)]
enum ViecKho {
    /// Xuất note cho mọi truyện (hoặc một truyện) và trang chủ vault. Note anh đã sửa tay không bị ghi đè.
    Xuat { ma: Option<String> },
    /// Tìm trong mọi note của vault (cả ghi chú anh tự viết).
    Tim { cau: String },
}

#[derive(Subcommand)]
enum ViecTuLieu {
    /// Tìm trong các nguồn. Ví dụ: tu-lieu tim "kinh thành Huế 1900" --nguon commons,loc --luu 1,3
    Tim {
        tu_khoa: String,
        /// Danh sách nguồn, cách nhau dấu phẩy: wikipedia, commons, met, aic, loc.
        #[arg(long, default_value = "wikipedia,commons,met,aic,loc")]
        nguon: String,
        /// Ngôn ngữ Wikipedia: vi, en, zh, ja, ko, fr, de.
        #[arg(long, default_value = "vi")]
        ngon_ngu: String,
        /// Số kết quả mỗi nguồn (1-12).
        #[arg(long, default_value_t = 5)]
        so: usize,
        /// Lưu các kết quả theo số thứ tự in ra, ví dụ 1,3.
        #[arg(long)]
        luu: Option<String>,
        /// Gắn tư liệu đã lưu vào một dự án (ví dụ NV001).
        #[arg(long)]
        du_an: Option<String>,
    },
    /// Xem các tư liệu đã lưu.
    Ds,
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
    /// Cho phép app đăng lên một nền tảng (youtube | facebook). Vẫn cần duyệt từng bài.
    MoDang {
        #[arg(long)]
        nen_tang: String,
    },
    /// Chặn đăng lên một nền tảng, hoặc tất cả nếu không ghi --nen-tang.
    DongDang {
        #[arg(long)]
        nen_tang: Option<String>,
    },
}

fn hoi(cau: &str) -> KetQua<String> {
    cua_so::truoc_khi_hoi();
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

fn kiem_vung_cam(tu: &str, tep_diff: Option<PathBuf>) -> KetQua<()> {
    use novelstudio::vung_cam;
    let git = |doi_so: &[&str]| -> KetQua<String> {
        let ra = std::process::Command::new("git").args(doi_so).output()?;
        if !ra.status.success() {
            return Err(Loi::CauHinh(format!(
                "git {} lỗi: {}",
                doi_so.join(" "),
                String::from_utf8_lossy(&ra.stderr).trim()
            )));
        }
        Ok(String::from_utf8_lossy(&ra.stdout).into_owned())
    };
    let diff = match tep_diff {
        Some(t) => std::fs::read_to_string(t)?,
        None => git(&[
            "-c",
            "core.quotePath=false",
            "diff",
            "-U0",
            "--no-color",
            "-M",
            &format!("{tu}...HEAD"),
        ])?,
    };
    // Phanh khẩn cấp: trên nhánh đang kiểm, trên nhánh gốc (Trí đặt trên main),
    // hoặc trong thư mục riêng của project.
    const PHANH: &str = "novelstudio_rs/doi_tu_van_hanh/TAM-DUNG";
    let goc_repo = PathBuf::from(git(&["rev-parse", "--show-toplevel"])?.trim());
    let tam_dung = goc_repo.join(PHANH).exists()
        || git(&["cat-file", "-e", &format!("{tu}:{PHANH}")]).is_ok()
        || std::path::Path::new("/mnt/project-files/doi-tu-van-hanh/TAM-DUNG").exists();
    let q = vung_cam::danh_gia(&vung_cam::doc_diff(&diff), tam_dung);
    println!("{} tệp, {} dòng thay đổi.", q.so_tep, q.tong_dong);
    if q.tu_gop {
        println!("TU_GOP: đạt luật Hiến chương, được tự gộp.");
        return Ok(());
    }
    println!("CHO_TRI: phải chờ Trí duyệt vì:");
    for l in &q.ly_do {
        println!("  - {l}");
    }
    std::process::exit(2);
}

fn chay(l: Lenh) -> KetQua<()> {
    let viec = l.viec.unwrap_or(Viec::MoApp {
        khong_mo_trinh_duyet: false,
    });
    // Kiểm vùng cấm chạy trong repo (trên mây), không cần thư mục NovelStudio.
    if let Viec::KiemVungCam { tu, tep_diff } = viec {
        return kiem_vung_cam(&tu, tep_diff);
    }
    let goc = tim_thu_muc_goc(l.goc)?;
    match viec {
        Viec::KiemVungCam { tu, tep_diff } => kiem_vung_cam(&tu, tep_diff),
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
        Viec::TuLieu { viec } => tu_lieu_cli(&CauHinh::nap(&goc)?, viec),
        Viec::KhoTriThuc { viec } => {
            let cfg = CauHinh::nap(&goc)?;
            match viec {
                ViecKho::Xuat { ma: Some(ma) } => {
                    let r =
                        novelstudio::kho_tri_thuc::xuat_du_an(&cfg, &du_an::tim_du_an(&cfg, &ma)?)?;
                    println!(
                        "{}: ghi {} note, giữ nguyên {}, note anh đã sửa tay {} (bản mới ghi cạnh, đuôi .xung_dot.md). Mục lục: {}",
                        ma,
                        r["ghi"],
                        r["giu_nguyen"],
                        r["xung_dot"].as_array().map_or(0, Vec::len),
                        r["muc_luc"].as_str().unwrap_or("")
                    );
                }
                ViecKho::Xuat { ma: None } => {
                    let r = novelstudio::kho_tri_thuc::xuat_tat_ca(&cfg)?;
                    let t = &r["tong"];
                    println!(
                        "{} truyện, ghi {} note. Mở trong Obsidian: {}",
                        t["so_truyen"],
                        t["ghi"],
                        novelstudio::kho_tri_thuc::TRANG_CHU
                    );
                    for l in t["loi"].as_array().into_iter().flatten() {
                        println!("Lỗi: {}", l.as_str().unwrap_or(""));
                    }
                    for x in t["xung_dot"].as_array().into_iter().flatten() {
                        println!(
                            "Anh đã sửa tay (bản mới ghi cạnh): {}",
                            x.as_str().unwrap_or("")
                        );
                    }
                }
                ViecKho::Tim { cau } => {
                    let ds = novelstudio::kho_tri_thuc::tim(&cfg, &cau, 10);
                    if ds.is_empty() {
                        println!("Không thấy note nào khớp.");
                    }
                    for (i, k) in ds.iter().enumerate() {
                        println!(
                            "{:>2}. {} ({})\n    {}",
                            i + 1,
                            k["tieu_de"].as_str().unwrap_or(""),
                            k["tep"].as_str().unwrap_or(""),
                            k["doan"].as_str().unwrap_or("")
                        );
                    }
                }
            }
            Ok(())
        }
        Viec::SanSang { ma } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            in_san_sang(&novelstudio::cai_dat::san_sang(&cfg, &da));
            Ok(())
        }
        Viec::HoiDong {
            ma,
            giai_doan,
            tu,
            den,
            ca_truyen,
            uoc_tinh,
        } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let pv = hoi_dong::PhamVi::tao(&da, tu, den, ca_truyen)?;
            let ut = hoi_dong::uoc_tinh(&cfg, &da, pv, &giai_doan, true);
            println!(
                "Chương {}-{}: {} lần gọi Claude, tối đa {} USD, dự kiến {} USD ({} USD/chương).",
                pv.tu,
                pv.den,
                ut["so_lan_goi"],
                ut["usd_toi_da"],
                ut["usd_du_kien"],
                ut["usd_moi_chuong_du_kien"]
            );
            for (gd, v) in ut["theo_giai_doan"].as_object().into_iter().flatten() {
                println!(
                    "  {gd:<10} {} lần, tối đa {} USD, dự kiến {} USD {}",
                    v["so_lan_goi"], v["usd_toi_da"], v["usd_du_kien"], v["model"]
                );
            }
            if ut["gia_chua_xac_minh"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
            {
                println!("  Giá chưa xác minh: {}", ut["gia_chua_xac_minh"]);
            }
            if uoc_tinh {
                return Ok(());
            }
            let kq = hoi_dong::chay(&cfg, &da, &giai_doan, pv, &mut |s| println!("- {s}"))?;
            println!("{}", serde_json::to_string_pretty(&kq)?);
            Ok(())
        }
        Viec::HangPhim { ma } => {
            let mut v = hang_phim::mo_hinh();
            if let Some(ma) = ma {
                let cfg = CauHinh::nap(&goc)?;
                let da = du_an::tim_du_an(&cfg, &ma)?;
                v["tien_do"] = hang_phim::bang_tien_do(&cfg, &da, true);
            }
            println!("{}", serde_json::to_string_pretty(&v)?);
            Ok(())
        }
        Viec::BiblePhim { ma } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&bible_phim::ghi(&cfg, &da)?)?
            );
            Ok(())
        }
        Viec::Dung3d { ma, chi_ke_hoach } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let kq = if chi_ke_hoach {
                let kh = novelstudio::dung_3d::ke_hoach(&cfg, &da)?;
                novelstudio::tien_ich::ghi_json_nguyen_tu(
                    &da.p(novelstudio::dung_3d::REL_KE_HOACH)?,
                    &kh,
                )?;
                serde_json::json!({"so_shot": kh["shots"].as_array().map_or(0, Vec::len), "ke_hoach": novelstudio::dung_3d::REL_KE_HOACH})
            } else {
                novelstudio::dung_3d::dung(&cfg, &da, &mut |s| eprintln!("{s}"))?
            };
            println!("{}", serde_json::to_string_pretty(&kq)?);
            Ok(())
        }
        Viec::BienTap {
            ma,
            tu,
            den,
            ca_truyen,
            uoc_tinh,
        } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let pv = hoi_dong::PhamVi::tao(&da, tu, den, ca_truyen)?;
            let kq = if uoc_tinh {
                novelstudio::bien_tap_van::uoc_tinh(&cfg, &da, pv)
            } else {
                novelstudio::bien_tap_van::chay(&cfg, &da, pv, &mut |s| eprintln!("{s}"))?
            };
            println!("{}", serde_json::to_string_pretty(&kq)?);
            Ok(())
        }
        Viec::KhauHinh { ma } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let kq = novelstudio::khau_hinh::tao(&cfg, &da, &mut |s| eprintln!("{s}"))?;
            println!("{}", serde_json::to_string_pretty(&kq)?);
            Ok(())
        }
        Viec::MoHinh3d { ma, uoc_tinh } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let kq = if uoc_tinh {
                novelstudio::mo_hinh_3d::uoc_tinh(&cfg, &da)
            } else {
                novelstudio::mo_hinh_3d::tao(&cfg, &da, &mut |s| eprintln!("{s}"))?
            };
            println!("{}", serde_json::to_string_pretty(&kq)?);
            Ok(())
        }
        Viec::PhuPhongCach { ma, uoc_tinh } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let kq = if uoc_tinh {
                novelstudio::phu_phong_cach::uoc_tinh(&cfg, &da)
            } else {
                novelstudio::phu_phong_cach::tao(&cfg, &da, &mut |s| eprintln!("{s}"))?
            };
            println!("{}", serde_json::to_string_pretty(&kq)?);
            Ok(())
        }
        Viec::QaThiGiac { ma, uoc_tinh } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let kq = if uoc_tinh {
                novelstudio::qa_thi_giac::uoc_tinh(&cfg, &da)
            } else {
                let kq = novelstudio::qa_thi_giac::chay(&cfg, &da, &mut |s| eprintln!("{s}"))?;
                qa_phim::ghi_bao_cao(&cfg, &da)?;
                kq
            };
            println!("{}", serde_json::to_string_pretty(&kq)?);
            Ok(())
        }
        Viec::QaPhim { ma } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&qa_phim::ghi_bao_cao(&cfg, &da)?)?
            );
            println!(
                "Báo cáo chi tiết: {}",
                qa_phim::REL_BAO_CAO.replace(".json", ".md")
            );
            Ok(())
        }
        Viec::HoiDongChonHuong {
            ma,
            lo,
            huong,
            ghi_chu,
        } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let Some(h) = huong else {
                let tt = hoi_dong::huong_cua_lo(&da, &lo);
                for x in tt["ds"].as_array().into_iter().flatten() {
                    println!(
                        "- {}: {}{} - {}",
                        x["ma"].as_str().unwrap_or(""),
                        x["ten"].as_str().unwrap_or(""),
                        if x["de_xuat"] == true {
                            " (đề xuất)"
                        } else {
                            ""
                        },
                        x["mo_ta"].as_str().unwrap_or("")
                    );
                }
                println!(
                    "- {}: tự viết hướng của anh (kèm --ghi-chu)",
                    hoi_dong::HUONG_TU_VIET
                );
                if let Some(c) = tt["da_chon"]["huong"]["ten"].as_str() {
                    println!("Đang chọn: {c}");
                }
                return Ok(());
            };
            let kq = hoi_dong::chon_huong(&da, &lo, &h, ghi_chu.as_deref())?;
            println!(
                "Đã chọn hướng \"{}\" cho lô {lo}. Chạy: NovelStudio.exe hoi-dong {ma} viet_lai",
                kq["huong"]["ten"].as_str().unwrap_or("")
            );
            Ok(())
        }
        Viec::DuyetShot { ma, shot, ghi_chu } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let nguoi = hoi("Tên người duyệt (người thật, đã xem các shot này): ")?;
            if hoi(&format!(
                "Duyệt {} cho bản dựng cuối - gõ CO để xác nhận: ",
                shot.join(", ")
            ))? != "CO"
            {
                println!("Đã hủy, không đổi gì.");
                return Ok(());
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&qa_phim::duyet(&cfg, &da, &shot, &nguoi, &ghi_chu)?)?
            );
            Ok(())
        }
        Viec::VanPhong { ma, tu, den } => {
            let cfg = CauHinh::nap(&goc)?;
            let da = du_an::tim_du_an(&cfg, &ma)?;
            let pv = hoi_dong::PhamVi::tao(&da, tu, den, false)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&hoi_dong::van_phong_pham_vi(&da, pv)?)?
            );
            Ok(())
        }
        Viec::Cong {
            viec: ViecCong::MoDang { nen_tang },
        } => {
            let nguoi = hoi("Tên chủ dự án (người thật) thực hiện thay đổi: ")?;
            if hoi(&format!(
                "Cho phép app đăng lên {nen_tang} (mỗi bài vẫn cần duyệt) - gõ CO để tiếp tục: "
            ))? != "CO"
            {
                println!("Đã hủy, không đổi gì.");
                return Ok(());
            }
            let cfg = CauHinh::nap(&goc)?;
            novelstudio::dang_bai::doi_cong_dang(&cfg, Some(&nen_tang), true, &nguoi)?;
            println!("Đã mở cổng đăng {nen_tang}.");
            Ok(())
        }
        Viec::Cong {
            viec: ViecCong::DongDang { nen_tang },
        } => {
            let nguoi = hoi("Tên chủ dự án (người thật) thực hiện thay đổi: ")?;
            let cfg = CauHinh::nap(&goc)?;
            novelstudio::dang_bai::doi_cong_dang(&cfg, nen_tang.as_deref(), false, &nguoi)?;
            println!(
                "Đã đóng cổng đăng {}.",
                nen_tang.as_deref().unwrap_or("mọi nền tảng")
            );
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
                ViecCong::MoDang { .. } | ViecCong::DongDang { .. } => {
                    unreachable!("đã xử lý ở trên")
                }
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

fn in_san_sang(v: &serde_json::Value) {
    let co = |b: &serde_json::Value| if b == true { "có" } else { "CHƯA" };
    println!(
        "Dự án {}: kiểm tra trước khi chạy thật 1 tập\n",
        v["du_an"].as_str().unwrap_or("")
    );
    for p in v["phan"].as_array().into_iter().flatten() {
        println!(
            "{} ({})",
            p["ten"].as_str().unwrap_or(""),
            p["buoc"].as_str().unwrap_or("")
        );
        for g in p["gia"].as_array().into_iter().flatten() {
            println!(
                "  {:<28} {}  - giá đã xác minh: {}",
                g["giong"].as_str().or(g["model"].as_str()).unwrap_or(""),
                g["don_gia"].as_str().unwrap_or(""),
                co(&g["da_xac_minh"])
            );
        }
        let uoc = match (p["uoc_tinh_usd"].as_f64(), p["loi_uoc_tinh"].as_str()) {
            (Some(u), _) if p["uoc_luong_tho"] == true => {
                format!("tối đa ~{u} USD (ước lượng thô)")
            }
            (Some(u), _) => format!("tối đa ~{u} USD"),
            (None, Some(l)) => format!("chưa ước tính được: {l}"),
            _ => "chưa ước tính được".into(),
        };
        println!(
            "  khóa {}: {} | cổng: {} | tập này: {uoc}",
            p["bien_khoa"].as_str().unwrap_or(""),
            co(&p["co_khoa"]),
            if p["cong_mo"] == true {
                "mở"
            } else {
                "đóng"
            }
        );
    }
    println!(
        "\nTổng ước tính: ~{} USD. Ngân sách dự án {} USD, đã chi {} USD.",
        v["tong_uoc_tinh_usd"], v["ngan_sach_du_an"], v["da_chi_du_an"]
    );
    println!("{}", v["ghi_chu_uoc_tinh"].as_str().unwrap_or(""));
    let viec: Vec<&str> = v["viec_can_lam"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str())
        .collect();
    if viec.is_empty() {
        println!(
            "\nSẴN SÀNG: chạy NovelStudio.exe chay {} tat_ca hoặc bấm Chạy trong app.",
            v["du_an"].as_str().unwrap_or("")
        );
    } else {
        println!(
            "\nCòn phải làm{}:",
            if v["san_sang"] == true {
                " (chỉ phần Kling, tùy chọn)"
            } else {
                ""
            }
        );
        for (i, x) in viec.iter().enumerate() {
            println!("  {}. {x}", i + 1);
        }
    }
}

fn main() {
    let l = match Lenh::try_parse() {
        Ok(l) => l,
        Err(e) => {
            // --help, --version hoặc gõ sai lệnh: cần cửa sổ để in.
            cua_so::mo_cho_dong_lenh();
            let ma = e.exit_code();
            let _ = e.print();
            cua_so::truoc_khi_thoat();
            std::process::exit(ma);
        }
    };
    // Mở app (không lệnh, chỉ --goc, hoặc mo-app): không cửa sổ đen. Lệnh khác: gắn cửa sổ để in.
    let la_app = matches!(l.viec, None | Some(Viec::MoApp { .. }));
    if !la_app {
        cua_so::mo_cho_dong_lenh();
    }
    let ket_qua = chay(l);
    if let Err(e) = &ket_qua {
        eprintln!("LỖI: {e}");
        if la_app {
            // Bấm đúp mở app không có cửa sổ để in: hiện hộp thông báo.
            cua_so::bao_loi_app(&format!("NovelStudio không mở được:\n\n{e}"));
        }
    }
    if !la_app {
        cua_so::truoc_khi_thoat();
    }
    if ket_qua.is_err() {
        std::process::exit(1);
    }
}

fn tu_lieu_cli(cfg: &CauHinh, viec: ViecTuLieu) -> KetQua<()> {
    use novelstudio::tu_lieu;
    match viec {
        ViecTuLieu::Ds => {
            let tq = tu_lieu::tong_quan(cfg);
            for n in tq["nguon"].as_array().into_iter().flatten() {
                println!(
                    "{:<10} {:<28} cổng {}",
                    n["ma"].as_str().unwrap_or(""),
                    n["ten"].as_str().unwrap_or(""),
                    if n["mo"] == true { "mở" } else { "đóng" }
                );
            }
            let ds = tq["da_luu"].as_array().cloned().unwrap_or_default();
            println!("\nĐã lưu {} tư liệu:", ds.len());
            for m in ds {
                println!(
                    "- [{}] {} | {} | {}",
                    m["nguon"].as_str().unwrap_or(""),
                    m["tieu_de"].as_str().unwrap_or(""),
                    m["giay_phep"].as_str().unwrap_or(""),
                    m["note"].as_str().unwrap_or("")
                );
            }
            Ok(())
        }
        ViecTuLieu::Tim {
            tu_khoa,
            nguon,
            ngon_ngu,
            so,
            luu,
            du_an,
        } => {
            let mc = tu_lieu::MayChuThat::default();
            let yc = tu_lieu::YeuCauTim {
                tu_khoa,
                nguon: nguon
                    .split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect(),
                ngon_ngu,
                so,
            };
            let kq = tu_lieu::tim(cfg, &yc, &mc)?;
            for b in kq["bi_chan"].as_array().into_iter().flatten() {
                println!(
                    "Bỏ qua {}: cổng {} chưa mở. Mở bằng: {}",
                    b["ten"].as_str().unwrap_or(""),
                    b["cong"].as_str().unwrap_or(""),
                    b["lenh"].as_str().unwrap_or("")
                );
            }
            for l in kq["loi"].as_array().into_iter().flatten() {
                println!(
                    "Lỗi {}: {}",
                    l["ten"].as_str().unwrap_or(""),
                    l["loi"].as_str().unwrap_or("")
                );
            }
            let ds = kq["ket_qua"].as_array().cloned().unwrap_or_default();
            for (i, m) in ds.iter().enumerate() {
                println!(
                    "{:>2}. [{}] {} ({})\n    Giấy phép: {} | {}\n    {}",
                    i + 1,
                    m["nguon"].as_str().unwrap_or(""),
                    m["tieu_de"].as_str().unwrap_or(""),
                    m["ngay"].as_str().unwrap_or(""),
                    m["giay_phep"].as_str().unwrap_or(""),
                    tu_lieu::ten_muc_dung(m["muc_dung"].as_str().unwrap_or("")),
                    m["trang_goc"].as_str().unwrap_or("")
                );
            }
            if ds.is_empty() {
                println!("Không có kết quả.");
            }
            if let Some(luu) = luu {
                for so in luu.split(',').map(str::trim).filter(|x| !x.is_empty()) {
                    let i: usize = so
                        .parse()
                        .map_err(|_| Loi::CauHinh("--luu nhận số thứ tự, ví dụ 1,3".into()))?;
                    let m = ds
                        .get(i.wrapping_sub(1))
                        .ok_or_else(|| Loi::CauHinh(format!("không có kết quả số {i}")))?;
                    let r = tu_lieu::luu(cfg, m, du_an.as_deref(), None, &mc)?;
                    println!(
                        "{} {}: {}",
                        if r["da_co"] == true {
                            "Đã có sẵn"
                        } else {
                            "Đã lưu"
                        },
                        i,
                        r["muc"]["note"].as_str().unwrap_or("")
                    );
                }
            }
            Ok(())
        }
    }
}
