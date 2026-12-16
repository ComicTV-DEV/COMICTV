//! Trò chuyện qua Claude Code GIẢ trên máy (script sh thay chương trình `claude`): không mạng, 0 đồng.
//! Tệp riêng vì test đặt biến môi trường của tiến trình.
use novelstudio::cau_hinh::CauHinh;
use novelstudio::{bang_dieu_khien, tro_chuyen, van_phong_agent};
use serde_json::Value;
use std::path::Path;

const KHOA: &str = "sk-ant-test-KHONG-DUOC-LOT-24680";

fn tao_goc(goc: &Path) {
    std::fs::write(goc.join("CLAUDE.md"), "test").unwrap();
    std::fs::create_dir_all(goc.join("01_cau_hinh")).unwrap();
    for e in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/du_lieu/cau_hinh"))
        .unwrap()
        .flatten()
    {
        std::fs::copy(e.path(), goc.join("01_cau_hinh").join(e.file_name())).unwrap();
    }
}

fn anh(cfg: &CauHinh) -> Value {
    tro_chuyen::anh_chup(
        &van_phong_agent::tong_hop(cfg, &[], &[]),
        &bang_dieu_khien::tong_hop(cfg),
    )
}

/// Claude Code GIẢ (script sh) thay cho chương trình `claude` thật: kiểm tham số, môi trường và stdin.
#[cfg(unix)]
#[test]
fn tro_chuyen_qua_claude_code_tren_may() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::TempDir::new().unwrap();
    let cuc_bo = tempfile::TempDir::new().unwrap();
    let goc = d.path().join("goc");
    std::fs::create_dir_all(&goc).unwrap();
    tao_goc(&goc);
    let script = d.path().join("claude");
    let ghi = d.path().join("ghi");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > {g}.args\nenv > {g}.env\ncat > {g}.stdin\npwd > {g}.pwd\n\
             echo '{{\"type\":\"result\",\"subtype\":\"success\",\"is_error\":false,\"result\":\"\",\
             \"structured_output\":{{\"tra_loi\":\"Chào anh, em là Claude Code.\",\"de_xuat\":[{{\"loai\":\"mo_trang\",\"nhan\":\"Mở văn phòng\",\"gia_tri\":\"#/van-phong\"}}]}},\
             \"total_cost_usd\":0.0042}}'\n",
            g = ghi.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    // SAFETY: test duy nhất trong file, đặt biến trước khi tạo luồng hay tiến trình con.
    unsafe {
        std::env::set_var("NOVELSTUDIO_CLAUDE_CODE", &script);
        std::env::set_var("NOVELSTUDIO_BI_MAT", cuc_bo.path().join("bi_mat.env"));
        std::env::set_var("ANTHROPIC_API_KEY", KHOA);
    }
    let cfg = CauHinh::nap(&goc).unwrap();
    assert_eq!(novelstudio::claude_code::trang_thai(&cfg)["co_the"], true);
    let tin = tro_chuyen::hoi(
        &cfg,
        "claude",
        "Giải thích bước 2",
        &anh(&cfg),
        None,
        tro_chuyen::DongCo::ClaudeCode,
    )
    .unwrap();
    assert_eq!(tin["nguon"], "claude_code");
    assert_eq!(tin["noi_dung"], "Chào anh, em là Claude Code.");
    assert_eq!(tin["de_xuat"][0]["gia_tri"], "#/van-phong");
    assert!((tin["usd_goi"].as_f64().unwrap() - 0.0042).abs() < 1e-9);
    let args = std::fs::read_to_string(format!("{}.args", ghi.display())).unwrap();
    let dong: Vec<&str> = args.lines().collect();
    let i = dong.iter().position(|x| *x == "--tools").unwrap();
    assert_eq!(dong[i + 1], "");
    assert!(dong.contains(&"--strict-mcp-config") && dong.contains(&"-p"));
    assert!(args.contains("Claude, trợ lý kỹ thuật"));
    let env = std::fs::read_to_string(format!("{}.env", ghi.display())).unwrap();
    assert!(
        !env.contains("ANTHROPIC_API_KEY"),
        "khóa API không được lọt sang Claude Code"
    );
    let vao = std::fs::read_to_string(format!("{}.stdin", ghi.display())).unwrap();
    assert!(vao.contains("ẢNH CHỤP HỆ THỐNG") && vao.contains("Giải thích bước 2"));
    let pwd = std::fs::read_to_string(format!("{}.pwd", ghi.display())).unwrap();
    assert!(pwd.trim().ends_with("tro_chuyen/claude_code"), "{pwd}");
    assert_eq!(tro_chuyen::lich_su(&cfg, "claude").unwrap().len(), 2);
}
