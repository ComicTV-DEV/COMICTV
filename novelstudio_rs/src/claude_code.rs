//! Cầu nối tới Claude Code cài trên máy anh (đăng nhập bằng gói Claude của chính anh), cho khung Trò chuyện.
//!
//! Theo quy định của Anthropic (code.claude.com/docs/en/legal-and-compliance): app khác KHÔNG được tự hiện
//! đăng nhập Claude, không giữ hay chuyển token tài khoản; người dùng được tự đăng nhập Claude Code nguyên bản.
//! Vì vậy app chỉ chạy chương trình `claude` có sẵn trên máy, không đụng tới thông tin đăng nhập của nó.
//!
//! An toàn:
//! - `--tools ""`, chặn mọi công cụ MCP, không nạp cấu hình MCP, tối đa vài lượt: Claude Code chỉ trả lời,
//!   không đọc, sửa hay chạy gì trên máy.
//! - Chạy trong một thư mục trống riêng (không có CLAUDE.md của dự án), không lưu phiên.
//! - Bỏ ANTHROPIC_API_KEY / ANTHROPIC_AUTH_TOKEN khỏi môi trường của tiến trình con, để chắc chắn dùng gói của
//!   anh chứ không âm thầm trả tiền theo khóa API.
//! - Chi phí tính vào quỹ "Agent SDK" hằng tháng của gói; app ghi lại số USD Claude Code báo về.

use crate::cau_hinh::CauHinh;
use crate::loi::{KetQua, Loi};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BIEN_TEST: &str = "NOVELSTUDIO_CLAUDE_CODE";
const GIOI_HAN: Duration = Duration::from_secs(240);
const MODEL_MAC_DINH: &str = "sonnet";

/// Model Claude Code cho trò chuyện (`tro_chuyen.claude_code_model`, mặc định sonnet).
pub fn model(cfg: &CauHinh) -> String {
    cfg.chung["tro_chuyen"]["claude_code_model"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
        })
        .unwrap_or(MODEL_MAC_DINH)
        .to_string()
}

fn tren_path(ten: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(ten))
            .find(|f| f.is_file())
    })
}

/// Tìm chương trình Claude Code: cấu hình `media.claude_code` -> bản cài chính thức -> PATH.
/// Trên Windows chỉ nhận claude.exe (bản cài gốc): bản .cmd của npm phải qua cmd.exe, dễ hỏng tham số.
pub fn tim(cfg: &CauHinh) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(BIEN_TEST) {
        return Some(PathBuf::from(p)).filter(|p| p.is_file());
    }
    if let Some(p) = cfg
        .media("claude_code")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    let ten = format!("claude{}", std::env::consts::EXE_SUFFIX);
    let nha =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    if let Some(p) = nha
        .map(|h| h.join(".local").join("bin").join(&ten))
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    tren_path(&ten)
}

pub fn trang_thai(cfg: &CauHinh) -> Value {
    match tim(cfg) {
        Some(p) => serde_json::json!({"co_the": true, "duong_dan": p, "model": model(cfg)}),
        None => serde_json::json!({"co_the": false, "model": model(cfg),
            "ly_do": "chưa thấy Claude Code trên máy (cài bản chính thức rồi đăng nhập bằng tài khoản Claude của anh)"}),
    }
}

/// Các tham số dòng lệnh (không gồm câu hỏi: câu hỏi đi qua stdin vì có thể dài).
pub fn tham_so(he_thong: &str, schema: &Value, model: &str) -> Vec<String> {
    [
        "-p",
        "--output-format",
        "json",
        "--json-schema",
        &schema.to_string(),
        "--system-prompt",
        he_thong,
        "--model",
        model,
        "--tools",
        "",
        "--disallowedTools",
        "mcp__*",
        "--strict-mcp-config",
        "--no-session-persistence",
        "--max-turns",
        "4",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Đọc kết quả `--output-format json`: (dữ liệu có cấu trúc, USD Claude Code báo).
pub fn doc_ket_qua(ra: &str) -> KetQua<(Value, f64)> {
    let v: Value = serde_json::from_str(ra.trim())
        .map_err(|_| Loi::CauHinh("Claude Code trả về dữ liệu lạ (không phải JSON)".into()))?;
    if v["is_error"] == true || v["subtype"].as_str().is_some_and(|s| s != "success") {
        let ly_do = v["result"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(300)
            .collect::<String>();
        return Err(Loi::CauHinh(format!(
            "Claude Code báo lỗi: {}. Nếu là chưa đăng nhập hoặc hết quỹ, mở Claude Code gõ /login hoặc /usage để kiểm tra.",
            if ly_do.is_empty() {
                v["subtype"].as_str().unwrap_or("không rõ").to_string()
            } else {
                ly_do
            }
        )));
    }
    let so = v["structured_output"].clone();
    if !so.is_object() {
        return Err(Loi::CauHinh(
            "Claude Code không trả về câu trả lời đúng dạng, thử lại".into(),
        ));
    }
    Ok((so, v["total_cost_usd"].as_f64().unwrap_or(0.0)))
}

/// Gửi một câu hỏi cho Claude Code trên máy. `thu_muc` = thư mục làm việc trống riêng.
pub fn hoi(
    cfg: &CauHinh,
    thu_muc: &Path,
    he_thong: &str,
    schema: &Value,
    cau_hoi: &str,
) -> KetQua<(Value, f64)> {
    let ct = tim(cfg).ok_or_else(|| {
        Loi::CauHinh("chưa thấy Claude Code trên máy: cài bản chính thức và đăng nhập trước".into())
    })?;
    std::fs::create_dir_all(thu_muc)?;
    let mut c = Command::new(&ct);
    c.args(tham_so(he_thong, schema, &model(cfg)))
        .current_dir(thu_muc)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .env("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut con = c.spawn().map_err(|e| {
        Loi::CauHinh(format!(
            "không chạy được Claude Code ({}): {e}",
            ct.display()
        ))
    })?;
    if let Some(mut vao) = con.stdin.take() {
        let _ = vao.write_all(cau_hoi.as_bytes());
    }
    let mut so = con.stdout.take().expect("piped");
    let mut se = con.stderr.take().expect("piped");
    let t_out = std::thread::spawn(move || {
        let mut b = String::new();
        let _ = std::io::Read::read_to_string(&mut so, &mut b);
        b
    });
    let t_err = std::thread::spawn(move || {
        let mut b = String::new();
        let _ = std::io::Read::read_to_string(&mut se, &mut b);
        b
    });
    let bat_dau = Instant::now();
    let tt = loop {
        if let Some(s) = con.try_wait()? {
            break s;
        }
        if bat_dau.elapsed() > GIOI_HAN {
            let _ = con.kill();
            return Err(Loi::CauHinh(format!(
                "Claude Code không trả lời sau {} giây",
                GIOI_HAN.as_secs()
            )));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let ra = t_out.join().unwrap_or_default();
    let loi = t_err.join().unwrap_or_default();
    match doc_ket_qua(&ra) {
        Ok(kq) => Ok(kq),
        Err(_) if !tt.success() && ra.trim().is_empty() => Err(Loi::CauHinh(format!(
            "Claude Code dừng lỗi ({tt}): {}",
            loi.trim().chars().take(300).collect::<String>()
        ))),
        Err(e2) => Err(e2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tham_so_tat_moi_cong_cu() {
        let t = tham_so("vai", &json!({"type": "object"}), "sonnet");
        let i = t.iter().position(|x| x == "--tools").unwrap();
        assert_eq!(t[i + 1], "");
        assert!(t.contains(&"--strict-mcp-config".to_string()));
        assert!(t.contains(&"--no-session-persistence".to_string()));
        assert!(t.contains(&"mcp__*".to_string()));
    }

    #[test]
    fn doc_ket_qua_thanh_cong_va_loi() {
        let ok = r#"{"type":"result","subtype":"success","is_error":false,"result":"",
            "structured_output":{"tra_loi":"Chào anh","de_xuat":[]},"total_cost_usd":0.0123}"#;
        let (v, usd) = doc_ket_qua(ok).unwrap();
        assert_eq!(v["tra_loi"], "Chào anh");
        assert!((usd - 0.0123).abs() < 1e-9);
        let chua_dn = r#"{"type":"result","subtype":"success","is_error":true,"result":"Not logged in · Please run /login"}"#;
        assert!(
            doc_ket_qua(chua_dn)
                .unwrap_err()
                .to_string()
                .contains("Not logged in")
        );
        let thieu = r#"{"type":"result","subtype":"error_max_turns","is_error":false}"#;
        assert!(doc_ket_qua(thieu).is_err());
        assert!(doc_ket_qua("xin chào").is_err());
    }
}
