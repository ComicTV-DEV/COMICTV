//! Cửa sổ dòng lệnh trên Windows. File .exe là app có giao diện (không bật cửa sổ đen khi bấm đúp);
//! khi chạy kèm lệnh thì mượn cửa sổ PowerShell/CMD đang gõ để in kết quả. Lệnh cần hỏi xác nhận
//! (mở cổng, ngân sách, duyệt shot) mở cửa sổ riêng, vì PowerShell không chờ app có giao diện nên
//! hai bên sẽ tranh nhau bàn phím. Trên Linux/macOS mọi hàm ở đây không làm gì.

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicU8, Ordering};

    type Handle = *mut c_void;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ_WRITE: u32 = 0x3;
    const OPEN_EXISTING: u32 = 3;
    const MB_ICONERROR: u32 = 0x10;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn AllocConsole() -> i32;
        fn FreeConsole() -> i32;
        fn GetStdHandle(id: u32) -> Handle;
        fn SetStdHandle(id: u32, h: Handle) -> i32;
        fn CreateFileW(
            ten: *const u16,
            quyen: u32,
            chia_se: u32,
            bao_mat: *const c_void,
            cach_mo: u32,
            co: u32,
            mau: Handle,
        ) -> Handle;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(cha: Handle, chu: *const u16, tieu_de: *const u16, kieu: u32) -> i32;
    }

    /// 0: không có cửa sổ, 1: mượn cửa sổ cha, 2: cửa sổ riêng, 3: luồng đã được chuyển hướng (ống, tệp).
    static TRANG_THAI: AtomicU8 = AtomicU8::new(0);

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn hop_le(h: Handle) -> bool {
        !h.is_null() && h as isize != -1
    }

    /// Mở lại CONIN$/CONOUT$ của cửa sổ vừa gắn rồi đặt làm luồng chuẩn.
    fn gan_luong() {
        // SAFETY: chỉ gọi API Windows với chuỗi kết thúc bằng 0 và handle do chính API trả về.
        unsafe {
            let ra = CreateFileW(
                utf16("CONOUT$").as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if hop_le(ra) {
                SetStdHandle(STD_OUTPUT_HANDLE, ra);
                SetStdHandle(STD_ERROR_HANDLE, ra);
            }
            let vao = CreateFileW(
                utf16("CONIN$").as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if hop_le(vao) {
                SetStdHandle(STD_INPUT_HANDLE, vao);
            }
        }
    }

    pub fn mo_cho_dong_lenh() {
        // SAFETY: GetStdHandle không có điều kiện trước.
        if hop_le(unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }) {
            TRANG_THAI.store(3, Ordering::SeqCst);
            return;
        }
        // SAFETY: AttachConsole/AllocConsole không nhận con trỏ.
        if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0 {
            TRANG_THAI.store(1, Ordering::SeqCst);
            gan_luong();
            // Dòng trống để kết quả không dính vào dấu nhắc của PowerShell.
            println!();
        } else if unsafe { AllocConsole() } != 0 {
            TRANG_THAI.store(2, Ordering::SeqCst);
            gan_luong();
        }
    }

    pub fn truoc_khi_hoi() {
        if TRANG_THAI.load(Ordering::SeqCst) != 1 {
            return;
        }
        println!("(Lệnh này cần anh xác nhận: em mở một cửa sổ riêng để hỏi.)");
        // SAFETY: như trên.
        unsafe {
            FreeConsole();
            if AllocConsole() != 0 {
                TRANG_THAI.store(2, Ordering::SeqCst);
                gan_luong();
            }
        }
    }

    pub fn truoc_khi_thoat() {
        if TRANG_THAI.load(Ordering::SeqCst) == 2 {
            use std::io::{BufRead, Write};
            print!("\nNhấn Enter để đóng cửa sổ này...");
            let _ = std::io::stdout().flush();
            let _ = std::io::stdin().lock().read_line(&mut String::new());
        }
    }

    pub fn bao_loi(chu: &str) {
        let (c, t) = (utf16(chu), utf16("NovelStudio"));
        // SAFETY: hai chuỗi UTF-16 kết thúc bằng 0, sống tới hết lời gọi.
        unsafe {
            MessageBoxW(std::ptr::null_mut(), c.as_ptr(), t.as_ptr(), MB_ICONERROR);
        }
    }
}

/// Chạy kèm lệnh: gắn vào cửa sổ dòng lệnh đang mở (hoặc mở cửa sổ mới) để in được kết quả.
pub fn mo_cho_dong_lenh() {
    #[cfg(windows)]
    win::mo_cho_dong_lenh();
}

/// Trước khi đọc bàn phím: chuyển sang cửa sổ riêng nếu đang mượn cửa sổ PowerShell.
pub fn truoc_khi_hoi() {
    #[cfg(windows)]
    win::truoc_khi_hoi();
}

/// Cửa sổ riêng thì giữ lại cho anh đọc kết quả trước khi đóng.
pub fn truoc_khi_thoat() {
    #[cfg(windows)]
    win::truoc_khi_thoat();
}

/// Lỗi khi mở app bằng bấm đúp (không có cửa sổ để in): hiện hộp thông báo.
pub fn bao_loi_app(chu: &str) {
    #[cfg(windows)]
    win::bao_loi(chu);
    #[cfg(not(windows))]
    let _ = chu;
}
