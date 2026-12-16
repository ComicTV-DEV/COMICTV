# NovelStudio (bản Rust): hướng dẫn và kế hoạch

Cập nhật: 12/12/2026. Giai đoạn 1 xong: app chạy trọn 9 bước ở chế độ giả lập, 0 đồng. Giai đoạn 2–4 nối Claude, Google TTS, Gemini ảnh, Kling clip qua cổng. Giai đoạn 5 thêm nhạc nền thật, trang Cài đặt và lệnh `san-sang` để chạy thật tập 1.

## Cách chạy trên Windows

1. Trong thư mục `NovelStudio` cần có: `NovelStudio.exe`, `pdfium.dll` (đọc PDF), `pdfium_LICENSE.txt`.
2. Cài FFmpeg một lần (PowerShell): `winget install Gyan.FFmpeg`. App tự tìm FFmpeg theo thứ tự: cấu hình `media.ffmpeg` → cạnh exe → PATH.
3. Bấm đúp `NovelStudio.exe`. Trình duyệt mở trang `http://127.0.0.1:17890` (hoặc cổng kế tiếp). Đóng cửa sổ đen là tắt app.
4. Bấm "Tạo truyện mẫu để chạy thử" → "Chạy cả quy trình". Sau vài phút có 2 video (16:9, 9:16) ở bước Dựng phim.
5. Truyện thật: "Thêm truyện mới" → chọn file PDF, DOCX hoặc TXT. File `.doc` cũ cần mở bằng Word và lưu lại thành `.docx`. PDF dạng ảnh scan cần OCR trước.

Dòng lệnh (cho người quen PowerShell):

```
NovelStudio.exe trang-thai
NovelStudio.exe nhap NV001 "D:\truyen.pdf"
NovelStudio.exe chay NV001 tat_ca
NovelStudio.exe cong mo-api --nha-cung-cap anthropic --ngan-sach-usd 5 --tran-moi-viec-usd 0.5
NovelStudio.exe cong dong-api
```

`cong mo-api` hỏi tên người mở và bắt gõ `CO`. Giao diện web không có nút mở cổng và không có ô nhập khóa API, cố ý như vậy.

## Kiến trúc

- Một file exe Rust (7,6 MB). Không tham số: bật máy chủ nhỏ (axum) chỉ nghe `127.0.0.1` rồi mở trình duyệt. Có tham số: chạy dòng lệnh.
- Chọn axum + trình duyệt thay vì Tauri: nhẹ hơn, không cần WebView2 hay bộ cài, kiểm thử tự động được. Nếu sau này cần cửa sổ riêng thì bọc Tauri quanh cùng giao diện này.
- Bảo vệ: chỉ nhận Host `127.0.0.1`/`localhost`, mọi POST cần header riêng (chặn trang web lạ gọi vào).
- Giữ nguyên dữ liệu và quy tắc của bản Python: nhật ký append-only nối chuỗi băm, cổng fail-closed, chính sách `null` = chặn, đầu ra giả lập không bao giờ được xuất bản. Test `tuong_thich` phát lại nhật ký NV000 của bản Python, mã băm khớp.
- Mã nguồn: `src/` (nhập truyện, dựng phim, quy trình 9 bước, giao diện `src/ui/index.html`), test ở `tests/`.

## Đã kiểm

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`: sạch.
- `cargo test --release`: 43 test đạt (có test chạy trọn 9 bước từ DOCX ra 2 MP4).
- NV001 (PDF gốc): tách đúng 1.426 chương, tiêu đề khớp 1.426/1.426 với bản cũ; nội dung khớp từng chữ 1.408 chương, phần lệch do bản cũ lỗi gạch nối, kiểu ngoặc, chữ cái lớn đầu chương.
- Giao diện: chạy thật trên Chromium, 9/9 bước xong, không lỗi.
- Chưa kiểm: chạy exe trên chính máy Windows của anh (cần anh bấm đúp thử hoặc cho phép điều khiển từ xa).

## Giai đoạn tiếp: công cụ thật, rẻ trước

Nguyên tắc: mỗi bước gắn API riêng, có ước tính chi phí trước khi chạy và trần ngân sách. Giá dưới đây tra ngày 11/12/2026; nguồn không chính thức đã ghi rõ, kiểm lại trước khi nạp tiền.

### Giai đoạn 2: viết (Visual Bible, kịch bản) bằng Claude API

| Model | Giá / 1 triệu token vào / ra | Dùng cho |
|---|---|---|
| Claude Haiku 5.5 | $0.10 / $0.50 | Tóm tắt chương, trích nhân vật (rẻ nhất) |
| Claude Sonnet 5.5 | $2 / $10 | Kịch bản, lời dẫn |
| Claude Opus 5.5 | $4 / $20 | Chỉ khi cần chất lượng cao nhất |

Nguồn: https://platform.claude.com/en/docs/about-claude/pricing. Batch API giảm 50% (chạy chậm, trong 24 giờ) — hợp với tóm tắt hàng loạt 1.426 chương.

Ước tính một tập 3 chương (~30.000 chữ ≈ 15.000 token vào): Haiku tóm tắt + Sonnet viết kịch bản ≈ dưới $0,10.

### Giai đoạn 3: lồng tiếng

| Công cụ | Giá | Ghi chú |
|---|---|---|
| Edge TTS (giọng vi-VN-HoaiMyNeural, NamMinhNeural) | Miễn phí | Thư viện mã nguồn mở https://github.com/rany2/edge-tts, không phải dịch vụ chính thức, không cam kết; làm trước để thử |
| Google Cloud TTS Standard/WaveNet | $4 / 1 triệu ký tự, 4 triệu ký tự đầu mỗi tháng miễn phí | Có giọng tiếng Việt, chính thức, rẻ |
| Google Neural2 / Chirp 3 HD | $16 / $30 mỗi 1 triệu ký tự | Giọng tự nhiên hơn |
| ElevenLabs Flash/Turbo | ~$0,04 / 1.000 ký tự | Giọng hay nhất, đắt nhất; Multilingual v2 ~$0,08 |

Nguồn so sánh: https://www.assemblyai.com/blog/tts-api-pricing (19/11/2026, bên thứ ba). Một tập ~30.000 ký tự: Google Standard ≈ $0,12 (thường nằm trong phần miễn phí), ElevenLabs ≈ $1,2–2,4.

Đề xuất: Edge TTS để làm thử → Google Cloud TTS cho sản xuất đều → ElevenLabs cho tập quan trọng.

### Giai đoạn 4: hình ảnh và clip

| Công cụ | Giá | Nguồn |
|---|---|---|
| Gemini 2.5 Flash Image ("Nano Banana") | $0,039 / ảnh, batch $0,0195 (dự kiến ngừng 15/3/2027) | https://ai.google.dev/gemini-api/docs/pricing |
| Nano Banana 2.1 | ~$0,034 / ảnh 1K | như trên |
| Nano Banana Pro | ~$0,134 / ảnh | như trên |
| Kling 3.0 (clip 720p, không tiếng) | ~$0,084 / giây ≈ $0,42 / clip 5 giây | https://aireiter.com/blog/kling-api-pricing (10/9/2026, bên thứ ba) |

Một tập 10 shot: ảnh tĩnh + hiệu ứng Ken Burns (app đã làm sẵn) ≈ $0,2–0,4; nếu 3 shot là clip Kling thêm ≈ $1,3.

Đề xuất tiết kiệm nhất mà vẫn đẹp: ảnh tĩnh Gemini cho hầu hết shot, clip Kling chỉ cho cảnh cao trào. Tổng một tập ước ≈ $0,5–2.

## Giai đoạn 2 (đã làm 11/12/2026): bật Claude cho bước 2 và 4

Bước 2 (Visual Bible) dùng Claude Haiku 5.5, bước 4 (Kịch bản) dùng Claude Sonnet 5.5. Cổng đóng thì vẫn giả lập, 0 đồng. Giá đã đối chiếu trang chính thức ngày 11/12/2026: Haiku 5.5 $0,10/$0,50, Sonnet 5.5 $2/$10 mỗi 1 triệu token.

Bật chạy thật (PowerShell, trong thư mục NovelStudio):

```
NovelStudio.exe xac-minh-gia claude-haiku-5-5
NovelStudio.exe xac-minh-gia claude-sonnet-5-5
NovelStudio.exe ngan-sach NV001 2
NovelStudio.exe cong mo-api --nha-cung-cap anthropic --ngan-sach-usd 5 --tran-moi-viec-usd 0.5
```

Khóa: tạo ở https://console.anthropic.com/settings/keys, lưu dòng `ANTHROPIC_API_KEY=...` vào `C:\NovelStudio_local\bi_mat.env`. Truyện mẫu 3 chương ước tối đa khoảng $0,02 (bước 2) và $0,2 (bước 4); thực tế thường thấp hơn vì đó là cận trên. Đổi model trong `01_cau_hinh/cau_hinh.json`: `wf1.model`, `wf3.model`.

## Giai đoạn 3 (đã làm 11/12/2026): giọng đọc thật bằng Google Cloud TTS

Bước 6 (Lồng tiếng) đọc từng câu bằng Google Cloud Text-to-Speech khi cổng `google_tts` mở; cổng đóng thì vẫn giọng giả lập, 0 đồng. Chọn Google thay vì Edge TTS vì là dịch vụ chính thức (Edge TTS là cách gọi không chính thức, có thể hỏng bất cứ lúc nào).

- Giá (https://cloud.google.com/text-to-speech/pricing, tra 11/12/2026): WaveNet và Standard $4 / 1 triệu ký tự, 4 triệu ký tự đầu mỗi tháng miễn phí; Neural2 $16, Chirp 3 HD $30 (1 triệu đầu miễn phí). Một tập chỉ khoảng 5.000–10.000 ký tự lời đọc, nên thường nằm trong phần miễn phí. App vẫn tính theo giá niêm yết để ngân sách là cận trên.
- Giọng mặc định `vi-VN-Wavenet-A`. Đổi trong `01_cau_hinh/cau_hinh.json`: `"wf5": {"giong_dan": "vi-VN-Wavenet-A", "giong_thoai": "vi-VN-Wavenet-D"}`. Giọng khác loại (Neural2, Chirp3-HD) cần xác minh giá loại đó.
- Giọng thật thường dài hơn ước tính của kịch bản: app đo từng câu rồi kéo dài shot cho đọc kịp; phụ đề và phim theo đúng độ dài mới. Sửa kịch bản sau khi lồng tiếng thì bước Dựng phim yêu cầu lồng tiếng lại.

Bật chạy thật (PowerShell, trong thư mục NovelStudio):

```
NovelStudio.exe xac-minh-gia wavenet --nha-cung-cap google_tts
NovelStudio.exe ngan-sach NV001 1
NovelStudio.exe cong mo-api --nha-cung-cap google_tts --ngan-sach-usd 1 --tran-moi-viec-usd 0.05
```

Khóa: trong Google Cloud Console bật "Cloud Text-to-Speech API", tạo API key ở https://console.cloud.google.com/apis/credentials (nên giới hạn key chỉ cho API này), lưu dòng `GOOGLE_TTS_API_KEY=...` vào `C:\NovelStudio_local\bi_mat.env`.

## Giai đoạn 4 (đã làm 11/12/2026): ảnh keyframe thật bằng Gemini

Bước 5 (Hình) vẽ mỗi shot một ảnh 16:9 bằng Gemini khi cổng `gemini_anh` mở; cổng đóng thì vẫn ảnh giả lập, 0 đồng. Prompt lấy "mô tả hình" do Claude viết ở bước 4 (đã tả nhân vật theo Visual Bible) cộng một câu phong cách chung; kịch bản giả lập thì dùng lời dẫn. Bước Dựng phim lấy ảnh theo kết quả bước 5.

Giá mỗi ảnh (https://ai.google.dev/gemini-api/docs/pricing, tra 11/12/2026):

| Model | Giá / ảnh | Ghi chú |
|---|---|---|
| `gemini-3.1-flash-lite-image` (Nano Banana 2 Lite) | $0,0336 | Mặc định. Chỉ ảnh 1K. Trang giá chính thức đã ghi $0,0336 (tra 12/12/2026); app để $0,034 làm cận trên |
| `gemini-2.5-flash-image` | $0,039 | Bản cũ, Google khuyên chuyển sang bản Lite |
| `gemini-3.1-flash-image` (Nano Banana 2) | $0,067 (1K) | Đẹp hơn, giữ nhân vật tốt hơn |
| `gemini-3-pro-image` | $0,134 | Chất lượng cao nhất |

Truyện mẫu 3 chương có 12 shot ≈ $0,41 với model mặc định. Chạy lại bước 5 chỉ vẽ lại shot có mô tả đổi; shot cũ dùng lại, không tốn thêm. Ảnh bị Gemini chặn vì an toàn: job dừng chờ người xem, sửa mô tả hình của shot đó rồi chạy lại.

Đổi model hoặc phong cách trong `01_cau_hinh/cau_hinh.json`: `"wf4": {"model": "gemini-3.1-flash-image", "phong_cach": "..."}` (model mới cần `xac-minh-gia` riêng).

Bật chạy thật (PowerShell, trong thư mục NovelStudio):

```
NovelStudio.exe xac-minh-gia gemini-3.1-flash-lite-image --nha-cung-cap gemini_anh
NovelStudio.exe ngan-sach NV001 2
NovelStudio.exe cong mo-api --nha-cung-cap gemini_anh --ngan-sach-usd 2 --tran-moi-viec-usd 0.2
```

Khóa: tạo ở https://aistudio.google.com/apikey (dự án Google Cloud phải bật thanh toán, gói miễn phí không tạo ảnh), lưu dòng `GEMINI_API_KEY=...` vào `C:\NovelStudio_local\bi_mat.env`.

Chưa kiểm với máy chủ Google thật: tài liệu REST của Google đang ghi hai tên khác nhau cho phần cấu hình ảnh (`imageConfig` và `responseFormat.image`); app dùng `imageConfig`. Lần chạy thật đầu tiên nên thử với 1 tập nhỏ.

### Giai đoạn 4b: clip Kling cho cảnh cao trào

Khi mở thêm cổng `kling`, bước 5 lấy ảnh Gemini của vài shot cao trào rồi nhờ Kling (image-to-video, `kling-v3`, chế độ std 720p, 5 giây, không tiếng) làm thành clip động. Bước Dựng phim dùng clip cho đúng shot đó; lời đọc dài hơn 5 giây thì giữ khung cuối cho đủ.

- Chọn shot: Claude đánh dấu tối đa 1 shot cao trào mỗi chương khi viết kịch bản (bước 4). Muốn tự chọn thì ghi mã shot vào `cau_hinh.json`: `"wf4": {"clip_shot": ["C01S03", "C02S05"]}`. Tối đa `wf4.so_clip_toi_da` clip (mặc định 3). Kịch bản giả lập không có đánh dấu, nên chỉ làm clip khi có danh sách tay.
- Giá ~$0,084/giây (std 720p) ≈ $0,42 một clip, $0,112/giây cho pro 1080p (`wf4.clip_model`: `kling-v3-pro`). Nguồn bên thứ ba dẫn trang giá chính thức ngày 21/8/2026; anh đối chiếu ở https://kling.ai/dev/pricing trước khi xác minh. Clip Kling báo hỏng vẫn được tính đủ tiền trong ngân sách (cận trên an toàn).
- Kling làm clip mất vài phút; app chờ tối đa 15 phút mỗi clip. Quá giờ thì việc đó bị đánh dấu "không rõ kết quả" và app không tự gửi lại, để không trả tiền hai lần: xem ở trang Kling trước khi xử lý.
- Tổng một tập 12 shot, 3 clip: ảnh ≈ $0,41 + clip ≈ $1,26 ≈ $1,7.

Bật chạy thật (sau khi đã bật Gemini ở trên):

```
NovelStudio.exe xac-minh-gia kling-v3-std --nha-cung-cap kling
NovelStudio.exe ngan-sach NV001 3
NovelStudio.exe cong mo-api --nha-cung-cap kling --ngan-sach-usd 3 --tran-moi-viec-usd 1
```

Khóa: tạo API key ở https://kling.ai/dev/api-key (nạp tiền tài khoản API trước), lưu dòng `KLING_API_KEY=...` vào `C:\NovelStudio_local\bi_mat.env`. Chưa kiểm với máy chủ Kling thật; đường dẫn và trường dữ liệu lấy theo tài liệu bên thứ ba khớp nhau (CometAPI, AI SDK).

## Giai đoạn 5 (làm 12/12/2026): nhạc nền, Cài đặt, kiểm tra sẵn sàng

- **Nhạc nền thật:** chép file nhạc anh có quyền dùng (.mp3, .wav, .m4a, .ogg, .flac) vào `05_thu_vien_dung_chung\nhac\`, rồi chọn trong trang Cài đặt. Nhạc tự hạ nhỏ khi có lời đọc (ducking), mờ dần 2 giây cuối. Đổi nhạc chỉ cần chạy lại bước Dựng phim. Chưa chọn thì vẫn dùng nhạc thử, và báo cáo Xuất bản nhắc thay (không chặn).
- **Trang Cài đặt** (nút "Cài đặt" bên trái): model Claude cho bước 2 và 4, model ảnh Gemini, model clip Kling, phong cách ảnh, số clip tối đa, giọng dẫn và giọng thoại, nhạc nền, âm lượng nhạc. Chỉ lưu mục anh đổi vào `01_cau_hinh\cau_hinh.json`. Không có ô nhập khóa, không mở cổng, không đặt ngân sách: ba việc đó vẫn chỉ làm bằng dòng lệnh.
- **Kiểm tra sẵn sàng:** trong app, thẻ "Chạy thật 1 tập" (bấm Kiểm tra), hoặc lệnh `.\NovelStudio.exe san-sang NV001`. Cho biết đơn giá đang ghi, đã xác minh chưa, có khóa chưa (không in khóa), cổng mở chưa, ước tính tối đa cho tập 1, và in sẵn các lệnh còn phải chạy. Không gửi gì đi, không tốn tiền.

## Chạy thật tập 1 (NV001, 3 chương đầu)

Đơn giá (tra 11–12/12/2026, là cận trên app dùng để chặn ngân sách):

| Phần | Model mặc định | Đơn giá | Tập 1 ước tối đa |
|---|---|---|---|
| Visual Bible (bước 2) | Claude Haiku 5.5 | $0,10 vào / $0,50 ra mỗi 1 triệu token | ~$0,02 |
| Kịch bản (bước 4) | Claude Sonnet 5.5 | $2 vào / $10 ra mỗi 1 triệu token | ~$0,2 |
| Ảnh keyframe (bước 5) | Gemini 3.1 Flash-Lite Image | $0,0336 mỗi ảnh 1K (trang giá Google), app ghi $0,034 | 15–48 ảnh ≈ $0,5–1,7 |
| Lồng tiếng (bước 6) | Google TTS WaveNet | $4 mỗi 1 triệu ký tự (4 triệu ký tự đầu mỗi tháng miễn phí) | ~$0,03, thực tế thường 0 |
| Clip cao trào (tùy chọn) | Kling v3 std 720p | ~$0,084 mỗi giây (bên thứ ba) | 3 clip × 5 giây ≈ $1,26 |

Tổng không Kling ≈ $0,8–2; có Kling ≈ $2–3,3. Số chính xác cho truyện của anh: lệnh `san-sang`.

Các bước (PowerShell, trong thư mục NovelStudio):

1. Tắt app nếu đang mở. Tạo file `C:\NovelStudio_local\bi_mat.env` (ngoài OneDrive), mỗi khóa một dòng:
   ```
   ANTHROPIC_API_KEY=...
   GOOGLE_TTS_API_KEY=...
   GEMINI_API_KEY=...
   KLING_API_KEY=...
   ```
   Lấy khóa: Claude https://console.anthropic.com/settings/keys · Google TTS https://console.cloud.google.com/apis/credentials (bật "Cloud Text-to-Speech API") · Gemini https://aistudio.google.com/apikey (dự án phải bật thanh toán) · Kling https://kling.ai/dev/api-key (nạp tiền trước). Không dùng Kling thì bỏ dòng cuối.
2. `.\NovelStudio.exe san-sang NV001` để xem ước tính và danh sách việc.
3. Đối chiếu giá rồi xác nhận (mỗi lệnh hỏi tên anh và bắt gõ `CO`):
   ```
   .\NovelStudio.exe xac-minh-gia claude-haiku-5-5
   .\NovelStudio.exe xac-minh-gia claude-sonnet-5-5
   .\NovelStudio.exe xac-minh-gia wavenet --nha-cung-cap google_tts
   .\NovelStudio.exe xac-minh-gia gemini-3.1-flash-lite-image --nha-cung-cap gemini_anh
   .\NovelStudio.exe xac-minh-gia kling-v3-std --nha-cung-cap kling
   ```
4. Ngân sách dự án: `.\NovelStudio.exe ngan-sach NV001 5`
5. Mở cổng cho từng nhà cung cấp. Lần mở sau ghi đè ngân sách chung và trần mỗi việc, nên dùng cùng bộ số:
   ```
   .\NovelStudio.exe cong mo-api --nha-cung-cap anthropic --ngan-sach-usd 5 --tran-moi-viec-usd 1
   .\NovelStudio.exe cong mo-api --nha-cung-cap google_tts --ngan-sach-usd 5 --tran-moi-viec-usd 1
   .\NovelStudio.exe cong mo-api --nha-cung-cap gemini_anh --ngan-sach-usd 5 --tran-moi-viec-usd 1
   .\NovelStudio.exe cong mo-api --nha-cung-cap kling --ngan-sach-usd 5 --tran-moi-viec-usd 1
   ```
6. `.\NovelStudio.exe san-sang NV001` lần nữa: phải thấy "SẴN SÀNG".
7. Mở app, chọn NV001, bấm "Chạy cả quy trình" (hoặc `.\NovelStudio.exe chay NV001 tat_ca`). Nên chạy từng bước lần đầu để xem kết quả: Visual Bible → Nhân vật → Kịch bản (xem shot list) → Hình (xem ảnh) → Lồng tiếng (nghe) → Dựng phim.
8. Xong thì đóng cổng: `.\NovelStudio.exe cong dong-api`.

Lỗi giữa chừng: app dừng ở bước đó, không gửi lại mù (không trả tiền hai lần). Chụp thông báo lỗi gửi em để chỉnh.

## Nhãn nguồn của video (sửa 12/12/2026)

Bước Dựng phim ghi video là "thật" chỉ khi đủ 3 phần thật: kịch bản Claude (bước 4), ảnh Gemini (bước 5), giọng Google (bước 6). Còn phần nào giả lập thì video vẫn là giả lập, và báo cáo Xuất bản ghi rõ phần đó, ví dụ "phần còn giả lập: lồng tiếng". Bật API phần đó, chạy lại bước ấy rồi dựng phim lại. Cổng xuất bản chặn mọi nhãn khác "thật", kể cả video cũ không rõ nguồn. Video thật vẫn cần đủ các cổng khác: quyền, QC, phê duyệt của anh, STAGING_PILOT.

## Việc anh cần làm

- Tự khai quyền NV001 trong app (thẻ "Quyền sử dụng"): tên anh, bằng chứng xin phép (email, hợp đồng). App không tự điền.
- Khi muốn bật API: tạo khóa ở trang nhà cung cấp, lưu vào biến môi trường hoặc `C:\NovelStudio_local\bi_mat.env` (ngoài OneDrive), rồi chạy `cong mo-api` với ngân sách anh chọn.
- Có thể xóa `09_dau_ra_tam\nv001_chuong.tar` (file tạm dùng để đối chiếu).

## Giao diện hệ thống sản xuất (12/12/2026)

Giao diện làm lại thành 4 trang, nền tối, điều hướng bên trái (trên điện thoại thành thanh ngang):

- **Bảng điều khiển** (`#/tong-quan`): mỗi truyện là một cuộn phim 9 khung (xanh = xong, cam = cần chạy lại), chi phí đã chi và đang giữ so với ngân sách chung, trạng thái 4 nhà cung cấp, hoạt động gần đây, FFmpeg và tệp khóa.
- **Xưởng sản xuất** (`#/xuong/<MA>`): dải 9 bước như cũ, chia thẻ Sản xuất / Chạy thật và chi phí / Quyền sử dụng / Nhật ký. Mọi lệnh PowerShell có nút Chép.
- **Kết nối API** (`#/ket-noi`): Claude, Gemini ảnh, Google TTS, Kling; mỗi bên ba điều kiện (khóa, giá đã xác minh, cổng mở), đơn giá đang dùng, link lấy khóa và trang giá. Có ô dán khóa (Trí chọn 12/12/2026): app ghi vào `C:\NovelStudio_local\bi_mat.env` (thay dòng cũ, giữ dòng khác), từ chối nếu tệp khóa nằm trong dự án, không bao giờ hiện lại khóa. Biến môi trường cùng tên vẫn được ưu tiên.
- **Cài đặt sản xuất** (`#/cai-dat`): chia nhóm Viết, Hình, Giọng đọc, Nhạc nền.

API mới: `GET /api/bang_dieu_khien` (chỉ đọc) và `POST /api/ket_noi/<ncc>/khoa` (ghi khóa), trong `src/bang_dieu_khien.rs`. Cổng, ngân sách, xác minh giá vẫn chỉ bằng dòng lệnh. Mẫu bố cục tham khảo cách các phần mềm quản lý sản xuất phim (Flow Production Tracking/ShotGrid) hiện trạng thái theo từng shot, và nguyên tắc "hiện giá trước khi bấm chạy" của các app tạo video AI.

## Hội đồng thẩm định, biên tập và chấm điểm truyện (15/12/2026)

Làm TRƯỚC khi chuyển thể (tiền kỳ), tách riêng khỏi 9 bước làm phim. Trong app: Xưởng sản xuất → thẻ **Thẩm định truyện**. Dòng lệnh: `NovelStudio.exe hoi-dong <MA> [giai_doan] [--tu N --den M | --ca-truyen] [--uoc-tinh]`.

Đã có trước đây và được tận dụng (không làm trùng): bước 2 Visual Bible (nay trích thêm tuổi, tâm lý, động cơ, quá khứ, quan hệ, thay đổi của nhân vật; loại vật phẩm/vũ khí/trang phục; kiến trúc; thời đại; quy luật thế giới; sự kiện; phân cảnh; hội đồng dùng chung đúng request và bộ kiểm này), bộ điều phối job (cổng, ngân sách, không gửi lại mù), thư mục `02_danh_gia_truyen` (trước bỏ trống).

Năm giai đoạn, chạy theo lô 3 chương (đổi bằng `hoi_dong.so_chuong_moi_lo`):

| Giai đoạn | Làm gì | Gọi Claude mỗi lô 3 chương |
|---|---|---|
| `phan_tich` | Hồ sơ từng chương (Haiku, như bước 2) | 3 |
| `phan_bien` | 12 chuyên gia đọc độc lập: văn học, biên kịch, đạo diễn, thế giới, tâm lý, đối thoại, mỹ thuật, bối cảnh, phục trang, đạo cụ, lịch sử, logic. Chủ tọa ghi chỗ bất đồng, chốt vấn đề, phương án (giữ / nâng cấp / cắt) và chỉ dẫn viết lại từng chương | 12 + 1 |
| `viet_lai` | Viết lại từng chương theo phương án; giữ tiêu đề chương, cấm tóm tắt (bản mới phải dài ít nhất 60% bản gốc) | 3 |
| `cham_diem` | Hai giám khảo độc lập (biên tập viên NXB, nhà sản xuất phim) chấm bản gốc và bản biên tập | 4 |
| `xuat_ho_so` | 0 đồng: Character/World/Prop/Location Bible, Timeline, Scene Breakdown, mâu thuẫn chờ duyệt, tiểu thuyết đã biên tập, báo cáo tổng hợp | 0 |

Khung chấm (src/cham_diem.rs): 11 tiêu chí, trọng số cộng 100: cốt truyện 14, logic 12, nhân vật 12, cảm xúc 10, cấu trúc 8, nhịp độ 8, đối thoại 8, văn phong 8, nhất quán 8, tiềm năng điện ảnh 6, sức hấp dẫn 6. Điểm giám khảo chỉ bị luật hạ, không bao giờ được nâng:

- Trích dẫn bằng chứng được máy đối chiếu từng chữ với văn bản; trích bịa không tính. Không có trích dẫn kiểm được → tối đa 7; chỉ 1 → tối đa 8,9.
- Lỗi còn mở đặt trần: P0 → 4, P1 → 7, một P2 → 9, hai P2 → 8,5, ba P3 → 9,4. Còn P0 ở đâu đó → tổng tối đa 5.
- Hai giám khảo lệch quá 1,5 điểm → lấy điểm thấp, ghi "bất đồng, cần người đọc lại". Làm tròn luôn xuống 0,1.
- "Đạt mục tiêu" chỉ khi: tổng ≥ 9,5, mọi tiêu chí ≥ 9, không bất đồng, và mọi phần là Claude thật. Giả lập không bao giờ đạt (tối đa 8, chỉ đo 3 tiêu chí máy đo được).
- Báo cáo có kế hoạch nâng điểm xếp theo trọng số × khoảng cách tới 9,5, kèm đề xuất sửa cụ thể; tiêu chí tụt sau biên tập được ghi rõ.

Tiền: chạy thật chỉ khi cổng `anthropic` mở; trước khi gửi gì, cận trên của phần còn lại phải nằm trong ngân sách còn lại của truyện, không thì dừng và báo số. Việc đã xong được dùng lại, không trả lần hai. Cổng đóng thì giả lập 0 đồng, và bản giả lập không bao giờ ghi đè kết quả thật. Model đổi trong `cau_hinh.json`: `"hoi_dong": {"model_chuyen_gia", "model_chu_toa", "model_viet_lai", "model_giam_khao_a", "model_giam_khao_b", "chuyen_gia": [...], "so_chuong_moi_lo": 3}` (mặc định Sonnet 5.5; muốn rẻ hơn có thể bớt chuyên gia).

Ước tính với giá Sonnet 5.5 $2/$10 và Haiku 5.5 $0,10/$0,50 (lệnh `--uoc-tinh` cho số chính xác theo truyện của anh): một lô 3 chương khoảng 26 lần gọi. NV001 có 1.426 chương: chạy cả truyện là hàng chục nghìn lần gọi và vài trăm USD; nên chạy thử chương 1–3 trước, đọc báo cáo, rồi mới mở rộng.

Đầu ra: `02_danh_gia_truyen/` (phan_tich, hoi_dong/<lô>/bien_ban.md, ban_bien_tap, cham_diem/<lô>.md, tieu_thuyet_bien_tap.txt, bao_cao_tong_hop.json) và `03_so_tay_the_gioi/ho_so_tien_ky/` (README.md đọc được, các tệp JSON). Muốn làm phim từ bản đã biên tập: "Thêm truyện mới" rồi chọn `tieu_thuyet_bien_tap.txt` (bản gốc trong 01_tai_lieu_goc không đổi).
