//! Lỗi nghiệp vụ. Mỗi loại tương ứng một lớp lỗi của bản Python để test và giao diện phân biệt được.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum Loi {
    #[error("Đường dẫn bị từ chối: {0}")]
    DuongDan(String),
    #[error("Nhật ký: {0}")]
    NhatKy(String),
    #[error("Nhật ký hỏng, cần recovery_review: {0}")]
    NhatKyHong(String),
    #[error("Xung đột event_id: {0}")]
    XungDotSuKien(String),
    #[error("Không lấy được khóa: {0}")]
    Khoa(String),
    #[error("Chuyển trạng thái không hợp lệ: {0}")]
    ChuyenTrangThai(String),
    #[error("Chuẩn hóa: {0}")]
    ChuanHoa(String),
    #[error("Xung đột chống trùng: {0}")]
    XungDotChongTrung(String),
    #[error("Điều phối: {0}")]
    DieuPhoi(String),
    #[error("Cấu hình: {0}")]
    CauHinh(String),
    #[error("Từ chối đổi cổng: {0}")]
    DoiCong(String),
    #[error("Dự án: {0}")]
    DuAn(String),
    #[error("Giá chưa xác minh: {0}")]
    GiaChuaXacMinh(String),
    #[error("FFmpeg: {0}")]
    FFmpeg(String),
    #[error("Nhập truyện: {0}")]
    NhapTruyen(String),
    #[error("Dựng phim: {0}")]
    DungPhim(String),
    #[error("Lỗi đọc/ghi file: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
}

pub type KetQua<T> = Result<T, Loi>;
