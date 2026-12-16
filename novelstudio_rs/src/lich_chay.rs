//! Lịch chạy nền: khi app đang mở, cứ mỗi chu kỳ đăng các bài đã được duyệt và tới giờ.
//!
//! Chỉ làm việc đã có người duyệt; không tự duyệt, không tạo bài. Mỗi lúc chỉ đăng một bài để không tranh
//! băng thông. GĐ5 sẽ thêm việc quét bình luận vào đây.

use crate::cau_hinh::CauHinh;
use crate::dang_bai;
use crate::du_an;
use serde_json::Value;
use std::time::Duration;

/// Bài đang đăng: (mã truyện, id bài, tiêu đề); None = xong vòng.
pub type BaoDang<'a> = Option<(&'a str, &'a str, &'a str)>;

pub const CHU_KY: Duration = Duration::from_secs(20);

/// Một vòng: đăng lần lượt các bài tới hạn. `bao(Some((ma, id, tieu_de)))` được gọi trước mỗi bài: trả false
/// khi truyện đó đang chạy việc khác (có thể ghi đè video), bài để vòng sau. `bao(None)` khi xong vòng.
pub fn mot_vong(cfg: &CauHinh, bao: &mut dyn FnMut(BaoDang) -> bool) -> Vec<Value> {
    let mut kq = vec![];
    for (ma, id) in dang_bai::den_han(cfg) {
        let Ok(da) = du_an::tim_du_an(cfg, &ma) else {
            continue;
        };
        let td = dang_bai::ds(&da)
            .ok()
            .and_then(|ds| ds.into_iter().find(|b| b["id"] == id.as_str()))
            .and_then(|b| b["tieu_de"].as_str().map(String::from))
            .unwrap_or_default();
        if !bao(Some((&ma, &id, &td))) {
            continue;
        }
        match dang_bai::dang(cfg, &da, &id) {
            Ok(b) => kq.push(b),
            Err(e) => eprintln!("Lịch đăng: bài {id} của {ma} lỗi: {e}"),
        }
    }
    bao(None);
    kq
}
