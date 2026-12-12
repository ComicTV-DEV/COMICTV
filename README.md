# COMICTV · NovelStudio

**Tiếng Việt** · [English](#english)

NovelStudio là một xưởng nhỏ chạy trên máy cá nhân, biến truyện chữ (PDF, Word, TXT) thành video có hình, lồng tiếng, phụ đề và nhạc nền. Toàn bộ app là **một file exe viết bằng Rust**, giao diện mở trong trình duyệt tại `http://127.0.0.1:17890`, không cần cài đặt, không gửi dữ liệu đi đâu khi chưa được chủ dự án cho phép.

![Bảng điều khiển NovelStudio](docs/images/dashboard.png)

## Tính năng chính

- **Quy trình 9 bước:** nhập truyện → Visual Bible (bối cảnh, phong cách) → hồ sơ nhân vật → kịch bản và shot list → hình ảnh → lồng tiếng → dựng phim (16:9 và 9:16) → kiểm định → xuất bản.
- **Nhập truyện:** đọc PDF (qua PDFium), DOCX, TXT; tự tách chương. Đã thử với một truyện 1.426 chương: tiêu đề khớp 1.426/1.426.
- **Chế độ giả lập mặc định, 0 đồng:** khi chưa bật API trả phí, mọi bước vẫn chạy để thử quy trình, và đầu ra giả lập không bao giờ được phép xuất bản.
- **Nối API thật theo từng bước:** Claude (Visual Bible, kịch bản), Gemini (ảnh keyframe), Google Cloud Text-to-Speech (giọng Việt), Kling (clip ngắn cho cảnh cao trào, tùy chọn).
- **Xem trước chi phí:** lệnh `san-sang` và thẻ "Chạy thật 1 tập" ước tính số USD cho một tập trước khi gửi bất kỳ yêu cầu nào.
- **Trần ngân sách:** mỗi nhà cung cấp chỉ chạy thật khi đủ ba điều kiện: có khóa, đơn giá đã được chủ dự án đối chiếu với trang giá chính thức, và "cổng chi phí" đang mở. Có ngân sách chung, ngân sách theo truyện và trần cho từng lệnh gọi. Cổng chỉ mở được từ dòng lệnh, có hỏi tên người mở và bắt gõ xác nhận.
- **Cổng quyền tác giả:** trước khi dùng nội dung truyện, chủ dự án phải tự khai hồ sơ quyền (ai cho phép, bằng chứng). App không tự điền và chặn bước tiếp theo nếu thiếu.
- **Nhật ký không sửa được:** mọi bước ghi vào nhật ký append-only có nối chuỗi băm, kiểm tra được lại sau này.
- **Khóa API an toàn:** khóa chỉ nằm trong biến môi trường hoặc tệp `bi_mat.env` bên ngoài thư mục dự án. Giao diện có ô dán khóa nhưng không bao giờ hiện lại khóa.

![Trang Kết nối API](docs/images/api-connections.png)

## Chạy thử trên Windows

1. Đặt `NovelStudio.exe` và `pdfium.dll` cùng một thư mục ([PDFium](https://github.com/bblanchon/pdfium-binaries), dùng để đọc PDF).
2. Cài FFmpeg một lần: `winget install Gyan.FFmpeg` (hoặc đặt `ffmpeg.exe`, `ffprobe.exe` cạnh exe).
3. Bấm đúp `NovelStudio.exe`. Trình duyệt mở `http://127.0.0.1:17890`.
4. Bấm "Tạo truyện mẫu" rồi "Chạy cả quy trình" để xem trọn 9 bước ở chế độ giả lập.

Dòng lệnh:

```
NovelStudio.exe trang-thai
NovelStudio.exe nhap NV002 "D:\truyen.pdf"
NovelStudio.exe chay NV002 tat_ca
NovelStudio.exe san-sang NV002
NovelStudio.exe xac-minh-gia claude-haiku-5-5
NovelStudio.exe ngan-sach NV002 2
NovelStudio.exe cong mo-api --nha-cung-cap anthropic --ngan-sach-usd 5 --tran-moi-viec-usd 1
NovelStudio.exe cong dong-api
```

## Build từ mã nguồn

Cần Rust (edition 2024).

```
cd novelstudio_rs
cargo build --release
cargo test --release
```

Build exe Windows từ Linux: `rustup target add x86_64-pc-windows-gnu`, cài `gcc-mingw-w64-x86-64`, rồi `cargo build --release --target x86_64-pc-windows-gnu`.

Kiến trúc, bảng giá đã tra và kế hoạch các giai đoạn: [novelstudio_rs/KE-HOACH.md](novelstudio_rs/KE-HOACH.md).

## Về nội dung truyện

Repo này **chỉ chứa mã nguồn**. Không có văn bản truyện nào được đưa lên đây. Dữ liệu kiểm thử dùng truyện mẫu tự viết. Người dùng chịu trách nhiệm có quyền chuyển thể với truyện mình nhập vào app.

## Giấy phép

Mã nguồn phát hành theo [giấy phép MIT](LICENSE). PDFium và FFmpeg không nằm trong repo; khi tải về, chúng theo giấy phép riêng của từng dự án.

---

<a id="english"></a>

# NovelStudio (English)

NovelStudio is a small local studio that turns a written novel (PDF, Word, TXT) into narrated video with images, voice-over, subtitles and background music. The whole app is **a single Rust executable**. Its UI opens in your browser at `http://127.0.0.1:17890`; nothing to install, and nothing leaves your machine until the project owner allows it.

## Features

- **9-step pipeline:** import → Visual Bible (setting, style) → character sheets → script and shot list → images → voice-over → editing (16:9 and 9:16) → QA → publish.
- **Novel import:** PDF (via PDFium), DOCX and TXT, with automatic chapter splitting. Tested on a 1,426-chapter novel: 1,426/1,426 chapter titles matched.
- **Simulated by default, zero cost:** with paid APIs off, every step still runs so you can try the pipeline; simulated output can never be published.
- **Real APIs, one step at a time:** Claude (Visual Bible, script), Gemini (keyframe images), Google Cloud Text-to-Speech (Vietnamese voices), Kling (optional short clips for climax shots).
- **Cost preview:** the `san-sang` command and the "Run one real episode" card estimate the USD cost of an episode before any request is sent.
- **Budget caps:** a provider runs for real only when three conditions hold: a key is present, its unit price has been checked by the owner against the official pricing page, and its cost gate is open. There is a global budget, a per-novel budget and a per-call cap. Gates open only from the command line, with the opener's name and a typed confirmation.
- **Rights gate:** before novel content is used, the owner must declare the rights record (who granted permission, and the evidence). The app never fills it in and blocks the next step if it is missing.
- **Tamper-evident log:** every step is written to an append-only, hash-chained journal.
- **Safe API keys:** keys live only in environment variables or a `bi_mat.env` file outside the project folder. The UI has a paste field but never displays a key back.

## Quick start (Windows)

1. Put `NovelStudio.exe` and `pdfium.dll` in the same folder ([PDFium binaries](https://github.com/bblanchon/pdfium-binaries), used to read PDFs).
2. Install FFmpeg once: `winget install Gyan.FFmpeg` (or put `ffmpeg.exe` and `ffprobe.exe` next to the exe).
3. Double-click `NovelStudio.exe`. Your browser opens `http://127.0.0.1:17890`.
4. Click "Tạo truyện mẫu" (create sample novel), then "Chạy cả quy trình" (run whole pipeline) to watch all 9 steps in simulated mode.

The UI and CLI are in Vietnamese; command names are listed in the Vietnamese section above.

## Building from source

Requires Rust (edition 2024).

```
cd novelstudio_rs
cargo build --release
cargo test --release
```

Cross-build for Windows from Linux: `rustup target add x86_64-pc-windows-gnu`, install `gcc-mingw-w64-x86-64`, then `cargo build --release --target x86_64-pc-windows-gnu`.

Architecture notes, researched prices and the stage plan (Vietnamese): [novelstudio_rs/KE-HOACH.md](novelstudio_rs/KE-HOACH.md).

## About novel content

This repository contains **source code only**. No novel text is published here; test data uses a self-written sample story. Users are responsible for holding adaptation rights to any novel they import.

## License

The source code is released under the [MIT License](LICENSE). PDFium and FFmpeg are not part of this repository and are distributed under their own licenses.
