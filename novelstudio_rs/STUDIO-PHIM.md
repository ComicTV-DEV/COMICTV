# NovelStudio thành hãng phim hoạt hình AI: kiểm toán, kiến trúc, lộ trình

Cập nhật 15/12/2026. Viết cho chủ dự án (Trí). Giá và giấy phép tra trên web ngày 15/12/2026; mục nào là nguồn bên thứ ba đã ghi rõ, phải đối chiếu lại trước khi trả tiền.

## 1. Kết luận ngắn

- App hiện tại làm được **animatic / motion comic 2D có lồng tiếng**: Claude viết kịch bản, Gemini vẽ khung hình, Kling làm vài clip, Google đọc lời, FFmpeg dựng. Chưa có gì là 3D.
- Làm thẳng một bộ phim 3D đầy đủ (dựng mô hình, rig, diễn hoạt từng nhân vật) cho 1.426 chương là **không thực tế** với một người và một máy tính cá nhân: mỗi phút hoạt hình 3D chuẩn điện ảnh vẫn cần người chỉnh tay, và GPU đủ mạnh để chạy model 3D mở hiện rất đắt (RTX 5090 giá bán lẻ khoảng 6.500 USD đầu tháng 12/2026, giá niêm yết của NVIDIA là 1.999 USD).
- Hướng đề xuất: **phim lai 3D**. Blender dựng bố cục, máy quay, ánh sáng đúng từng shot (miễn phí, chạy nền bằng dòng lệnh như FFmpeg), nhân vật chính có mô hình 3D lấy từ dịch vụ AI, rồi model video AI "phủ" phong cách lên hình dựng sẵn. Nhờ vậy góc máy, tỷ lệ, bối cảnh nhất quán thật (vì có hình học 3D), còn chi phí vẫn ở mức vài chục USD mỗi tập.
- Giai đoạn 1 (PR này) làm **lớp não và lớp kiểm soát** mà mọi hướng 3D đều cần: ngôn ngữ điện ảnh cho từng shot, 7 cuốn Bible, QA từng shot có bằng chứng và chặn bản dựng cuối, Style DNA văn học. Toàn bộ chạy 0 đồng, có kiểm thử.

## 2. Kiểm toán: đã có, còn thiếu, cần nâng cấp

| Mảng | Đã có (trước PR này) | Còn thiếu / cần nâng cấp |
|---|---|---|
| Quản trị | Cổng API, ngân sách theo dự án, hồ sơ quyền, nhật ký băm chuỗi, phê duyệt chỉ của người | Giữ nguyên, không đụng |
| Tiền kỳ văn học | Hội đồng 12 chuyên gia, viết lại, 2 giám khảo, khung chấm 11 tiêu chí (PR 9, chưa gộp) | Đo Style DNA, giọng nhân vật, chống văn AI → **đã thêm** |
| Kịch bản | Shot có lời, mô tả hình, chuyển động Ken Burns | Cỡ cảnh, góc máy, tiêu cự, chuyển động máy, ánh sáng, trục 180 độ, lý do nghệ thuật → **đã thêm** |
| Nhất quán | Visual Bible (nhân vật, bối cảnh, đạo cụ) | Camera, ánh sáng, màu, hoạt hình Bible; mục cần người chốt → **đã thêm** |
| Hình | Ảnh Gemini mỗi shot, clip Kling cho cao trào | Ảnh tham chiếu nhân vật theo Bible; dựng 3D |
| Âm thanh | Google TTS, nhạc nền | Tiếng động, khẩu hình |
| Hậu kỳ | FFmpeg dựng 16:9 và 9:16, phụ đề | Chỉnh màu theo Color Bible |
| Kiểm định | Kiểm kỹ thuật video (khung đen, im lặng, độ to) | QA điện ảnh từng shot, chặn shot chưa duyệt → **đã thêm** |

## 3. Giai đoạn 1 đã làm trong PR này

| Phần | Tệp | Làm gì |
|---|---|---|
| Ngôn ngữ điện ảnh | `src/dien_anh.rs` | Mỗi shot có khối `dien_anh`: phân cảnh, cỡ cảnh (EWS…ECU, OTS, POV), góc máy, tiêu cự mm, 15 kiểu chuyển động máy (pan, tilt, dolly, truck, crane, tracking, orbit, zoom), bố cục, kiểu ánh sáng, nhiệt màu, chiều sâu trường ảnh, chuyển cảnh, hướng trục 180 độ, thời điểm, nhân vật/bối cảnh/đạo cụ trong khung, chỉ dẫn diễn xuất, cảm xúc, **lý do nghệ thuật** và **mục đích kể chuyện**. Claude bắt buộc trả đủ (schema chặt); thiếu là không nhận. Trình dựng 2D quy đổi chuyển động máy sang Ken Burns; mã gốc giữ lại cho Blender. |
| 7 Bible | `src/bible_phim.rs` | Character, Environment, Prop, Animation, Camera, Lighting, Color Bible ở `03_so_tay_the_gioi/bible_dien_anh/`. Lấy từ Visual Bible + hồ sơ tiền kỳ của hội đồng + kịch bản. Thông tin người chốt trong `cau_hinh.json` mục `phim` luôn thắng. Mục chưa có ghi vào `can_bo_sung`, không bịa. |
| QA từng shot | `src/qa_phim.rs` | 10 tiêu chí: diễn xuất, chuyển động, vật lý, camera, ánh sáng, bố cục, continuity, cảm xúc, âm thanh, hình ảnh. Bắt jump cut, vượt trục 180 độ, thiếu shot thiết lập, ống kính lệch cỡ cảnh, đổi địa điểm/thời điểm giữa phân cảnh, nhiệt màu nhảy, tên không có trong Bible, lời đọc không kịp, ảnh thiếu hoặc giả lập. Mỗi lỗi có mức P0–P3, bằng chứng, cách sửa. Chuyển động và vật lý máy không đo được thì để trống, không giả vờ đạt. |
| Duyệt và chặn | `qa_phim::duyet`, `quy_trinh` bước 8, 9 | Người duyệt từng shot (`duyet-shot`); AI không được duyệt; shot còn lỗi P0/P1 hoặc dưới 7 điểm bị từ chối. Phê duyệt gắn mã băm của shot + ảnh + mục Bible liên quan: sửa shot hoặc đổi ngoại hình nhân vật thì phải duyệt lại. Cổng xuất bản chặn khi còn bất kỳ shot nào chưa duyệt. |
| Style DNA văn học | `src/van_phong.rs`, `hoi_dong.rs` | Đo bản gốc: nhịp câu, nhịp đoạn, tỷ lệ thoại, dấu câu, từ nhấn mạnh, giải thích cảm xúc, 32 cụm văn AI, lặp cấu trúc, giọng từng nhân vật (xưng hô, độ dài câu thoại, hỏi/cảm thán). Đưa DNA + luật văn phong vào prompt viết lại. Sau khi viết lại, so với gốc: mất tên riêng, đổi xưng hô (lỗi nặng), văn AI tăng, mỹ từ tăng, giải thích cảm xúc tăng, nhịp lệch, thoại giảm. Kết quả vào báo cáo chấm điểm cạnh điểm của hai giám khảo (biên tập viên văn học và nhà phê bình độc lập). |
| Hãng phim | `src/hang_phim.rs` | 31 vai của hội đồng sản xuất, mỗi vai ghi rõ phần nào trong app đang đảm nhận và mức thật sự (`co`, `ban_2d`, `chua`). 14 công đoạn Concept Art → Final Cut kèm trạng thái của từng dự án. Danh mục 21 công cụ có giấy phép, giá, khả năng chạy máy nhà. Tự phát hiện Blender trên máy. |

Lệnh mới (0 đồng, không gọi API):

```
NovelStudio.exe hang-phim NV001        # vai, công đoạn, công cụ, tiến độ dự án
NovelStudio.exe bible-phim NV001       # ghi 7 Bible
NovelStudio.exe qa-phim NV001          # báo cáo QA từng shot (.json + .md)
NovelStudio.exe duyet-shot NV001 C01S01 C01S02   # hoặc: tat_ca
NovelStudio.exe van-phong NV001 --tu 1 --den 3   # Style DNA + độ lệch bản biên tập
```

Giao diện có thêm đường đọc `GET /api/du_an/<MA>/hang_phim` (tiến độ + QA). Nút trên giao diện: xem mục 3b.

Đổi hành vi cần biết:
- Bước 4 thật: trần đầu ra mặc định 32.000 token (thêm khối điện ảnh); `wf3.max_tokens` vẫn ghi đè được. Cận trên chi phí bước 4 vì vậy tăng (Sonnet 5.5: tối đa khoảng 0,32 USD phần đầu ra mỗi tập).
- Viết lại của hội đồng: prompt thêm Style DNA (tối đa 3.000 ký tự); ước tính chi phí đã cộng phần này.
- Cổng xuất bản: thêm điều kiện "mọi shot đã duyệt". Bản giả lập vốn đã bị chặn, nay có thêm lý do rõ.


## 3b. Giai đoạn 2 (đã làm)

| Phần | Tệp | Làm gì |
|---|---|---|
| Bộ nối Blender | `src/dung_3d.rs`, `src/blender/dung_canh.py` | Từ shot list + Bible dựng cảnh 3D khối và render animatic bằng Blender chạy nền (`blender -b -P`), 0 đồng. Rust tính hết: khoảng cách máy theo cỡ cảnh và tiêu cự (cảm biến full-frame 36 mm), phía máy theo luật 180 độ, độ cao và nghiêng theo góc máy, khóa chuyển động (dolly, pan, tilt, truck, crane, tracking, orbit 5 khóa, zoom), bố cục một phần ba, qua vai, góc nhìn nhân vật, vật cản tiền cảnh, đèn theo kiểu sáng (high key, low key, chiaroscuro, ngược sáng, viền sáng, nguồn sáng thực, màu kỳ ảo) và nhiệt màu, độ sâu trường ảnh, nền trời theo thời điểm, nhân vật cao và màu theo Character Bible. Tệp Python chỉ dựng đúng những gì JSON ghi (Blender chỉ có API Python). |
| Render từng shot | `dung_3d::dung` | Mỗi shot một lần chạy Blender, báo tiến độ; shot không đổi (cùng mã băm) thì giữ bản cũ, chỉ render shot đã sửa. Ra `12_dung_phim_va_render/animatic_3d/<shot>.mp4` có dòng chú thích (cỡ cảnh, tiêu cự, chuyển động, ánh sáng, nhân vật) và ảnh khung giữa. |
| Ghép vào Dựng phim | `quy_trinh` bước 7 | Bật `wf7.dung_3d` (Cài đặt sản xuất) thì bước Dựng phim dùng animatic thay ảnh tĩnh; clip Kling vẫn ưu tiên. Kịch bản, Bible hay cấu hình đổi sau khi render thì báo animatic cũ, không lặng lẽ dùng. Video dùng animatic luôn gắn nhãn giả lập: cổng xuất bản chặn cho tới khi có nhân vật thật (giai đoạn 3). |
| Ảnh tham chiếu nhân vật | `hinh_anh::tao_tham_chieu`, `gemini_anh` | Gemini vẽ tờ turnaround 4 góc cho từng nhân vật theo Character Bible (tốn tiền: sau cổng `gemini_anh`, giá đã xác minh, ngân sách, nhật ký như bước 5). Character Bible tự nhận ảnh. Bước 5 gửi kèm ảnh tham chiếu (tối đa 3) khi vẽ shot có nhân vật đó, để giữ đúng mặt, tóc, trang phục. Ảnh người chốt (`phim.nhan_vat.<tên>.anh_tham_chieu`, đường dẫn trong dự án) luôn thắng. |
| Giao diện | `src/ui.rs`, `src/ui/index.html` | Thẻ "Hãng phim 3D" trong Xưởng sản xuất: nút Dựng 7 Bible, QA từng shot, Dựng animatic 3D, Vẽ ảnh tham chiếu (có ước tính USD); bảng 14 công đoạn; Bible còn thiếu gì; xem clip animatic từng shot; chọn shot, ghi tên người duyệt rồi duyệt. Cài đặt sản xuất có bật/tắt animatic và khung render. |
| Tìm Blender | `hang_phim::tim_blender` | `media.blender`, thư mục `blender\` cạnh exe, PATH, rồi `Program Files\Blender Foundation\Blender x.y` (bản mới nhất). Cài Blender bản thường là đủ, không cần cấu hình. |

Lệnh mới:

```
NovelStudio.exe dung-3d NV001                 # render animatic 3D (cần Blender)
NovelStudio.exe dung-3d NV001 --chi-ke-hoach  # chỉ ghi kế hoạch cảnh, không cần Blender
```

Kiểm: test đơn vị cho quang học (khoảng cách theo tiêu cự), luật 180 độ, góc máy, chuyển động, ánh sáng, màu; test tích hợp render thật bằng Blender 4.0.2 (2 shot ra MP4 đúng khung và độ dài, ghép vào Dựng phim, phát hiện animatic cũ, chỉ render lại shot đổi); test máy chủ Gemini giả cho ảnh tham chiếu (vẽ, Bible nhận, chạy lại không gửi lại, bước 5 gửi kèm ảnh). Chạy thử cả tập mẫu 12 shot qua giao diện.

Hiệu năng: máy không GPU (render phần mềm) mất khoảng 10 phút cho 1.700 khung ở 320x180. Máy có card đồ họa nhanh hơn nhiều lần; khung mặc định 1280x720, chỉnh ở Cài đặt.

## 3c. Giai đoạn 3 (đã làm)

| Phần | Tệp | Làm gì |
|---|---|---|
| Kiểm hình bằng AI | `src/qa_thi_giac.rs`, `src/claude.rs` | Claude xem khung hình bước 5 của từng shot, so với khối điện ảnh, Character Bible và ảnh tham chiếu (tối đa 2), báo lỗi nhìn thấy được (mặt, tóc, trang phục, ánh sáng, cỡ cảnh, bố cục, liên tục, cảm xúc) kèm vị trí trong khung, mức P0-P3 và cách sửa. Tốn tiền: sau cổng `anthropic`, giá đã xác minh, ngân sách, nhật ký. Ảnh chỉ ghi trong request bằng đường dẫn + sha256, bộ chuyển đổi đọc ảnh lúc gửi; ảnh không đổi thì không gửi lại. Mỗi ảnh dự trù 5.000 token. Mặc định `claude-haiku-5-5` (`qa_thi_giac.model`). Kết quả là gợi ý hiện cạnh shot trong QA, không hạ điểm máy và không thay phê duyệt của người. |
| Biên tập văn học | `src/bien_tap_van.rs`, `hoi_dong` | Trước khi viết lại: đánh dấu từng chỗ văn thiếu tự nhiên trong chương, có trích nguyên văn, vị trí (đoạn, ký tự), loại, lý do, gợi ý sửa. Máy luôn chạy (0 đồng): cụm sáo mòn nặng, câu dồn cụm khuôn mẫu hoặc gọi tên cảm xúc, chồng từ nhấn mạnh, ba câu liền cùng mở đầu. Cổng Claude mở thì biên tập viên Claude (`claude-sonnet-5-5`, `bien_tap_van.model`) đọc cả chương kèm Style DNA của chính bản gốc; trích dẫn không có nguyên văn bị loại. Bước Viết lại của hội đồng nhận các chỗ đã kiểm được (khi bản gốc chưa đổi) và sửa đúng chỗ đó. Ra `02_danh_gia_truyen/bien_tap_van/<chương>.json` và `.md`. |
| Nhân vật 3D thật | `dung_3d`, `blender/dung_canh.py`, `bible_phim` | Ghi `phim.nhan_vat.<tên>.mo_hinh_3d` = đường dẫn tệp `.glb`/`.gltf` trong dự án (ví dụ tải từ Meshy, Sketchfab hoặc tự dựng). Animatic nhập mô hình, đặt chân chạm sàn, chỉnh đúng chiều cao Bible, giữ hướng và chuyển động; nhân vật chưa có mô hình vẫn là khối. Đổi tệp mô hình thì shot được render lại. Nhập lỗi thì dùng khối và ghi lý do vào `canh_bao` của shot. Bảng công đoạn "Modeling" cho biết nhân vật nào đã có mô hình. |
| Giao diện | `ui.rs`, `index.html` | Nút "Kiểm hình bằng AI" (có ước tính USD) và gợi ý AI trong bảng QA ở thẻ Hãng phim 3D; khối "Biên tập văn học" (nút "Đánh dấu đoạn văn cần sửa", có ước tính) ở thẻ Thẩm định truyện. |

Lệnh mới:

```
NovelStudio.exe qa-thi-giac NV001 --uoc-tinh   # ước tính, không gửi gì
NovelStudio.exe qa-thi-giac NV001              # kiểm hình (cần cổng anthropic)
NovelStudio.exe bien-tap NV001 --tu 1 --den 3  # đánh dấu đoạn văn (cổng đóng: chỉ máy, 0 đồng)
```

Ví dụ gắn mô hình 3D trong `01_cau_hinh/cau_hinh.json`:

```json
"phim": {"nhan_vat": {"Tô Bình": {"chieu_cao_cm": 175, "mo_hinh_3d": "05_thu_vien_dung_chung/mo_hinh/to_binh.glb"}}}
```

Kiểm: máy chủ Claude giả cho kiểm hình (cổng đóng từ chối, giá chưa xác minh dừng trước khi gửi, ảnh base64 PNG đúng thứ tự, nhật ký không chứa dữ liệu ảnh, chạy lại không gửi, ảnh đổi thì chỉ gửi lại shot đó, khóa không lọt) và cho biên tập (máy 0 đồng khi cổng đóng, trích dẫn bịa bị loại, viết lại chỉ nhận chỗ kiểm được, bản gốc không đổi); render thật bằng Blender 4.0.2 với tệp GLB (mô hình hiện trong khung, đổi tệp thì mã băm đổi).

Chưa làm ở giai đoạn này và vì sao:
- Gọi Meshy API để tự tạo mô hình: cần khóa trả phí và giá đã xác minh; hiện anh tải GLB từ trang Meshy rồi ghi đường dẫn là đủ.
- Khẩu hình Rhubarb: cần tải công cụ Rhubarb Lip Sync (miễn phí, MIT) về máy; chờ anh đồng ý.
- Rig và thư viện động tác: mô hình GLB đã rig vẫn nhập được nhưng app chưa điều khiển xương; nhân vật chỉ di chuyển theo khối điện ảnh.
- Blender bản Debian thiếu numpy nên không nhập được glTF (bản Windows chính thức có sẵn, không ảnh hưởng máy anh).

## 3d. Giai đoạn 4 (đã làm)

| Phần | Tệp | Làm gì |
|---|---|---|
| Khẩu hình | `src/khau_hinh.rs`, `blender/dung_canh.py` | Rhubarb Lip Sync 1.14 (MIT, 0 đồng, chạy trên máy) đọc lời đọc bước 6, cắt đúng đoạn của từng shot thoại (người nói phải có trong shot), bộ nhận dạng `phonetic` vì lời thoại là tiếng Việt, ra chuỗi 9 hình miệng A-H, X. Animatic: khối thay thế có miệng mở/khép theo khung; mô hình GLB có shape key tên `A..H/X`, `mouth_A`, `viseme_A` thì bật đúng key. Âm thanh không đổi thì dùng lại. Ra `12_dung_phim_va_render/khau_hinh/<shot>.json`; khẩu hình đổi thì shot render lại. Rhubarb tìm ở `media.rhubarb`, `rhubarb/` cạnh exe, `C:/NovelStudio_local/rhubarb`, PATH. |
| Nhân vật có xương | `blender/dung_canh.py`, `bible_phim` | GLB có xương và động tác: chạy lặp động tác `phim.nhan_vat.<tên>.dong_tac` (trống = động tác đầu tiên) suốt shot. Vật phụ của bộ nhập (hình dáng xương ẩn) không tính vào chiều cao. |
| Render card đồ họa | `dung_3d`, `blender/dung_canh.py`, Cài đặt | `phim3d.thiet_bi` = `GPU`: Cycles tự chọn OPTIX, CUDA, HIP, ONEAPI hoặc METAL; không có thì CPU và ghi cảnh báo. `phim3d.dong_co` chọn EEVEE hoặc Cycles. Khử nhiễu chỉ bật khi bản Blender có OpenImageDenoise. Thiết bị không nằm trong mã băm (không đổi nội dung hình). Máy anh hiện có Intel UHD 730 nên Cycles chạy CPU; EEVEE vẫn dùng card. |
| Meshy | `src/meshy.rs`, `src/mo_hinh_3d.rs` | Nhà cung cấp `meshy` (khóa `MESHY_API_KEY`, dán ở trang Kết nối API). Ảnh nguồn: `phim.nhan_vat.<tên>.anh_3d`, ảnh tham chiếu người chốt, hoặc tờ 4 góc app vẽ được cắt lấy góc chính diện. REST v2: `image-to-3d` (meshy-7.5, texture 2K, a-pose) rồi `rigging` (người hai chân, hoặc `loai_xuong` = `quadruped`/`khong`), tải GLB gốc, bản có xương, bản đi bộ vào `05_thu_vien_dung_chung/mo_hinh/`. Character Bible tự dùng bản có xương (người chọn tệp vẫn thắng). Gắn xương hỏng vẫn giữ mô hình. Tốn tiền: cổng `meshy`, giá đã xác minh, ngân sách, nhật ký; đã gửi mà hết giờ thì không gửi lại mù. Giá ghi: 1 credit ~ 0,02 USD, 30 credit/mô hình + 5 gắn xương (~0,70 USD/nhân vật), CHƯA xác minh. |
| Giao diện | `ui.rs`, `index.html`, `cai_dat.rs`, `hang_phim.rs` | Nút "Khẩu hình" và "Tạo mô hình 3D" (có ước tính USD, thiếu khóa/cổng/giá thì nói rõ) ở thẻ Hãng phim 3D; Cài đặt có bộ render, thiết bị render, model Meshy; Meshy có ô dán khóa ở Kết nối API; công đoạn Rigging, Animation báo đúng hiện trạng. |
| Máy anh | `C:/NovelStudio_local/` | Đã cài Blender 5.3.1 bản không cần cài (khớp SHA-256 chính thức) và Rhubarb 1.14.0 (khớp SHA-256 bản phát hành GitHub), ngoài OneDrive. App tự tìm cả hai. |

Lệnh mới:

```
NovelStudio.exe khau-hinh NV001                # khẩu hình, 0 đồng (cần lời đọc bước 6)
NovelStudio.exe mo-hinh-3d NV001 --uoc-tinh    # ước tính Meshy, không gửi gì
NovelStudio.exe xac-minh-gia meshy-7.5 --nha-cung-cap meshy
NovelStudio.exe cong mo-api --nha-cung-cap meshy --ngan-sach-usd 5 --tran-moi-viec-usd 1
NovelStudio.exe mo-hinh-3d NV001               # tạo mô hình + gắn xương (tốn tiền)
```

Kiểm: Rhubarb thật trên âm thanh có nhịp (khẩu hình gắn đúng người nói, người dẫn truyện và shot không thoại không gắn, chạy lại dùng lại, render Blender ghi `khau_hinh`); GLB có xương + shape key dựng bằng Blender (động tác chạy, chiều cao đúng, shape key bật, GPU không có thì về CPU); máy chủ Meshy giả (cổng đóng, giá chưa xác minh không gửi; ảnh người chốt gửi nguyên, tờ 4 góc cắt còn 336 px; gắn xương người hai chân có chiều cao, thú bốn chân hỏng vẫn giữ mô hình; tải không kèm khóa; chi phí 0,70 và 0,60 USD theo credit; Bible tự dùng mô hình; chạy lại không gửi; khóa không lọt vào dự án).

Chưa làm và vì sao:
- Gọi Meshy thật: chờ anh dán khóa, đối chiếu giá và mở cổng.
- Diễn xuất thân và mặt chi tiết (text-to-motion, Audio2Face): cần GPU mạnh, để sau khi anh nâng cấp máy.
- AI stylize video từ animatic: làm ở giai đoạn 5 (mục 3e).

## 3e. Giai đoạn 5 (đã làm)

Phủ phong cách AI lên animatic cho shot quan trọng (`src/phu_phong_cach.rs`, lệnh `phu-phong-cach <MA> [--uoc-tinh]`, nút "Phủ phong cách AI" ở tab Hãng phim 3D):
1. FFmpeg lấy khung đầu và khung cuối của clip animatic từng shot (0 đồng).
2. Gemini vẽ lại từng khung theo `wf4.phong_cach` và ảnh tham chiếu nhân vật, giữ đúng bố cục, góc máy, vị trí, tư thế của bản Blender.
3. Kling dựng clip từ khung đầu đã vẽ (và khung cuối đã vẽ qua `image_tail`), lời nhắc lấy từ khối điện ảnh (chuyển động máy, diễn xuất). Shot dài hơn 5,5 giây làm clip 10 giây. Khung cuối mặc định chỉ bật với Kling bản `-pro` (tài liệu không ghi rõ bản `-std` nhận `image_tail`); bật tay bằng `phim3d.phu_khung_cuoi`.

Vì sao không dùng video-to-video (Kling Omni, `refer_type: base`): API đó chỉ nhận video qua đường dẫn công khai, tức phải đưa bản dựng lên máy chủ ngoài. Cách hai khung giữ dữ liệu tác phẩm trên máy, dùng lại hai API đã có cổng, ngân sách và nhật ký.

Chọn shot: `phim3d.phu_shot` (danh sách mã shot) hoặc shot Claude đánh dấu `cao_trao`; tối đa `phim3d.so_shot_phu_toi_da` (mặc định 3). Cần cả cổng `gemini_anh` lẫn `kling` mở, giá đã xác minh và ngân sách dự án. Ước tính mỗi shot (Kling std, 1 khung) ≈ 1 ảnh Gemini + 5 giây Kling ≈ 0,45 USD; bản pro có khung cuối ≈ 2 ảnh + 5 giây × 0,112 ≈ 0,63 USD (giá tham khảo, cần đối chiếu).

Dựng phim: shot đã phủ dùng clip đã phủ. Shot chưa phủ dùng khối animatic (bản xem thử, cổng xuất bản chặn) hoặc ảnh bước 5 (`phim3d.shot_chua_phu = "anh_buoc_5"`, phim lai xuất bản được). Animatic đổi sau khi phủ thì clip phủ cũ không được dùng (shot lùi về khối hoặc ảnh bước 5, xem thử vẫn dựng được 0 đồng); timeline ghi `phu_phong_cach_cu` để biết shot nào cần phủ lại. Mỗi khung và clip lưu theo dấu của chính request, nên chạy lại dùng job cũ không bao giờ trỏ nhầm tệp của job khác.

Kiểm: máy chủ Gemini/Kling giả (cổng đóng không gửi; giá chưa xác minh chặn trước khi gửi; Gemini nhận khung animatic làm ảnh đầu; Kling nhận khung đầu và khung cuối đã vẽ; chạy lại không gửi lại; dựng phim thay khối, nhãn nguồn đúng; animatic đổi thì báo cũ; khóa không lọt vào dự án).

Cùng PR: sửa 7 lỗi do review lần hai của PR 13 tìm ra (Codex hết lượt nên dùng Claude review):
- Khẩu hình: kịch bản đổi sau lồng tiếng thì báo lỗi (trước đây cắt sai đoạn âm thanh); chỉ shot THOẠI mới mấp máy (lời dẫn có người nói không tính); khẩu hình của shot không còn là thoại thì xóa; animatic chỉ dùng khẩu hình khi người nói và lời còn đúng như lúc làm.
- Meshy: lần sau gắn xương hỏng thì xóa tệp xương cũ (không dùng nhầm mô hình cũ); mục lục ghi sau mỗi nhân vật và giữ nhân vật của lần trước; nhân vật có `phim.nhan_vat.<tên>.dong_tac` dùng bản có động tác đi.
- Blender: mô hình có xương mà không có động tác thì không lấy nhầm động tác của vật khác.

Review lần hai của PR 14 (Claude) thêm 6 sửa: clip phủ thắng clip Kling bước 5 của cùng shot; tệp theo dấu request; clip phủ cũ lùi về thay vì chặn dựng phim; khung cuối mặc định theo bản Kling; khẩu hình làm từ bản trước (chưa có `bam_loi`) vẫn dùng; Blender chỉ lấy động tác đi kèm chính tệp GLB vừa nhập (nhân vật khác dùng chung tên xương như Hips).

## 4. Kiến trúc đích

```
            Tiểu thuyết (01_tai_lieu_goc, không sửa)
                         │
      ┌──────────────────┴───────────────────┐
      │ Tiền kỳ văn học (Claude + máy)        │  hội đồng 12 chuyên gia → Style DNA → viết lại
      │ hoi_dong · van_phong · cham_diem      │  → 2 giám khảo chấm chéo + máy đo độ lệch
      └──────────────────┬───────────────────┘
                         │ bản biên tập + hồ sơ tiền kỳ
      ┌──────────────────┴───────────────────┐
      │ Phòng đạo diễn (Claude)               │  kịch bản + khối dien_anh từng shot
      │ buoc_claude · dien_anh                │
      └──────────────────┬───────────────────┘
                         │
      ┌──────────────────┴───────────────────┐
      │ 7 Bible (bible_phim) ←── người chốt trong cau_hinh.json "phim"
      └──────┬─────────────┬─────────────────┘
             │             │
   ┌─────────┴───┐   ┌─────┴─────────────────────────────┐
   │ Nhánh 2D    │   │ Nhánh 3D (giai đoạn 2-4)          │
   │ (đang chạy) │   │ bộ nối công cụ: tiến trình con    │
   │ Gemini ảnh  │   │  Blender -b -P layout.py shot.json│ ← camera, ánh sáng, blocking
   │ Kling clip  │   │  Meshy/TRELLIS.2: ảnh → .glb      │ ← nhân vật, đạo cụ
   │ Ken Burns   │   │  rig + motion + khẩu hình         │
   └─────┬───────┘   │  video AI phủ phong cách lên render│
         │           └─────┬─────────────────────────────┘
         └──────┬──────────┘
                │ khung hình / clip từng shot
      ┌─────────┴────────────────────────────┐
      │ Lồng tiếng (Google TTS) · Dựng (FFmpeg) │
      └─────────┬────────────────────────────┘
                │
      ┌─────────┴────────────────────────────┐
      │ QA từng shot (máy) → người duyệt shot  │ ← chặn shot lỗi/chưa duyệt
      │ QA kỹ thuật video → cổng xuất bản      │ ← quyền, giả lập, phê duyệt
      └──────────────────────────────────────┘
```

Nguyên tắc nối công cụ (giữ đúng kiến trúc đã xác nhận):
- Mọi công cụ ngoài là **tiến trình con** (như FFmpeg) hoặc **API qua bộ điều phối job** (như Claude, Gemini): có cổng, ước tính chi phí, ngân sách, không gửi lại mù, nhật ký.
- Dữ liệu trao đổi là JSON của app (shot list có `dien_anh`, Bible). Blender nhận `shot.json`, trả ảnh/clip + `ket_qua.json`; app không phụ thuộc phiên bản Python bên trong Blender.
- Blender là GPL: app gọi nó như chương trình riêng, không nhúng. Các script `bpy` sẽ để ở thư mục riêng, ghi giấy phép GPL cho phần đó.
- MCP (ví dụ Blender MCP) chỉ dùng khi Trí làm tay cùng Claude. Không đưa vào dây chuyền tự động: cổng socket của nó không có xác thực, và nó cho chạy mã Python tùy ý.

## 5. Công cụ đã so sánh (chọn theo chất lượng, giá, giấy phép, chạy máy nhà, khả năng nối)

| Công đoạn | Lựa chọn đề xuất | Vì sao | Phương án khác và lý do chưa chọn |
|---|---|---|---|
| Layout, camera, ánh sáng, render | **Blender 5.x** (GPL, 0 đồng) | Chạy nền `blender -b -P`, Python đầy đủ, EEVEE render nhanh trên GPU tầm trung | Unreal 5: đẹp hơn, miễn phí cho phim tuyến tính (kiểm lại EULA), nhưng nặng, khó tự động hơn → giai đoạn 4 |
| Nhân vật, đạo cụ 3D từ ảnh | **Meshy API** (thương mại) | Có cả ảnh→3D, rig tự động (5 credit), animation (3 credit/động tác), không cần GPU | TRELLIS.2 (MIT, tốt) cần GPU ≥24 GB và Linux. Hunyuan3D rẻ (~0,38 USD/mô hình qua API) nhưng giấy phép **cấm dùng ở EU, Anh, Hàn Quốc**, kể cả hiển thị kết quả: rủi ro khi đăng YouTube toàn cầu |
| Rig | Meshy rig hoặc **AccuRIG** (miễn phí) | Rẻ, xuất FBX | UniRig: repo không ghi rõ giấy phép → chưa dùng |
| Chuyển động từ chữ | **Kimodo bản SOMA** (code Apache-2.0, model NVIDIA Open Model) | Dùng thương mại được | Bản SMPL-X của Kimodo chỉ cho nghiên cứu; HY-Motion vướng giấy phép lãnh thổ như Hunyuan |
| Mocap từ video | Để sau | GVHMR và nhiều model dựa trên SMPL có giới hạn thương mại | Dịch vụ trả phí (Move AI, Rokoko…) khi cần |
| Khẩu hình | **Rhubarb Lip Sync** (MIT, chạy máy nhà) | 9 hình miệng, nối dễ vào Blender | Audio2Face (NVIDIA, mã mở) đẹp hơn nhưng plugin cho Maya/Unreal, cần GPU NVIDIA; tiếng Việt phải thử |
| Phủ phong cách / chuyển động AI | **Kling** (đã nối) | Đang dùng, ~0,084 USD/giây (nguồn bên thứ ba) | Wan 2.2 (Apache-2.0) tự chạy được nhưng bản 14B cần GPU lớn; Wan 2.5 trở lên chỉ qua API |
| VFX | Blender (hạt, khói đơn giản) | Đủ cho giai đoạn đầu | Houdini Indie 299 USD/năm khi cần mô phỏng phức tạp |
| Chỉnh màu | **FFmpeg + LUT** theo Color Bible | Tự động, 0 đồng | DaVinci Resolve: từ bản 21.1 chỉ bản Studio (295 USD) mới có Python API |
| Texture | Meshy / TRELLIS.2 tự sinh PBR | Đủ cho phim lai | Substance 3D Painter (thuê bao Adobe) khi chỉnh tay |

Nguồn: [Meshy API pricing](https://docs.meshy.ai/en/api/pricing), [TRELLIS.2](https://huggingface.co/microsoft/TRELLIS.2-4B), [giấy phép Hunyuan3D](https://huggingface.co/tencent/Hunyuan3D-2/blob/main/LICENSE), [Kimodo](https://github.com/nv-tlabs/kimodo), [UniRig](https://github.com/VAST-AI-Research/UniRig), [Blender MCP](https://github.com/ahujasid/blender-mcp), [Audio2Face](https://developer.nvidia.com/blog/nvidia-open-sources-audio2face-animation-model), [Wan 2.2 và các bản sau](https://www.issoh.co.jp/tech/details/9955/), [giá phần mềm 3D 2026](https://superrendersfarm.com/article/what-3d-software-costs-2026), [DaVinci 21.1 bỏ scripting bản miễn phí](https://www.pugetsystems.com/blog/2026/09/10/how-davinci-resolve-free-v21-1-scripting-changes-affect-puget-bench/), [giá RTX 5090 12/2026](https://aliteq.com/rtx-5090-price.md), [so sánh giá AI 3D (bên thứ ba)](https://www.3daistudio.com/3d-generator-ai-comparison-alternatives-guide/ai-3d-generator-pricing-compared).

## 6. Chi phí và phần cứng (ước tính, cần kiểm lại)

| Hướng | Một tập ~5-6 phút (~40 shot) | Ghi chú |
|---|---|---|
| 2D hiện tại | ~0,5–2 USD | Đã có |
| Phim lai 3D (đề xuất) | Tài sản một lần: ~5 nhân vật chính × (mô hình + rig + 10 động tác ≈ 65 credit Meshy). Mỗi tập: Blender 0 đồng; video AI phủ phong cách nếu làm mọi shot ≈ 40 × 0,42 ≈ 17 USD | Giá credit Meshy theo gói (Pro 20 USD/1.000 credit theo nguồn bên thứ ba); chỉ phủ AI cho shot quan trọng thì rẻ hơn nhiều |
| 3D đầy đủ (rig + diễn hoạt từng shot) | Chủ yếu là công người chỉnh tay | Không đề xuất cho 1.426 chương |

Phần cứng:
- Tối thiểu cho Blender layout/EEVEE: GPU 8 GB, RAM 16–32 GB.
- Tự chạy model 3D mở (TRELLIS.2): GPU ≥ 24 GB, Linux. Thuê GPU đám mây theo giờ rẻ hơn mua RTX 5090 ở giá hiện tại.
- Chưa đọc được cấu hình máy của Trí (máy chưa kết nối lúc làm). Bước đầu giai đoạn 2 là chạy `hang-phim NV001` để app tự tìm Blender, rồi gửi cấu hình GPU.

## 7. Lộ trình

**MUST HAVE**
1. ✅ Giai đoạn 1 (PR này): `dien_anh`, 7 Bible, QA từng shot + duyệt người + chặn bản dựng cuối, Style DNA, bảng hãng phim.
2. ✅ Giai đoạn 2: **bộ nối Blender** - đọc `shot.json` + Bible, đặt máy đúng cỡ cảnh/tiêu cự/chuyển động, ánh sáng theo Lighting Bible, khối thay thế cho nhân vật, render EEVEE → thay ảnh Ken Burns bằng animatic 3D thật. Kiểm bằng ảnh render (ống kính, khung hình) và test tự động khi máy có Blender.
3. ✅ Giai đoạn 2: ảnh tham chiếu nhân vật theo Character Bible (Gemini, có ảnh mẫu) để khung hình giữ đúng mặt, trang phục.
4. ✅ Giai đoạn 2: nút trên giao diện cho Bible, QA shot, duyệt shot.

**SHOULD HAVE**
5. ✅ Giai đoạn 3-4: nhân vật chính 3D qua Meshy API (sau cổng) hoặc tệp GLB, gắn xương tự động, chạy động tác trong GLB, khẩu hình Rhubarb, render Blender có nhân vật thật, render bằng card đồ họa khi có. Còn lại: diễn xuất thân/mặt chi tiết.
6. ✅ Giai đoạn 3: QA bằng AI thị giác (Claude đọc ảnh render so với Character Bible), sau cổng và ngân sách như các bước trả phí khác; vẫn cần người duyệt cuối.
7. ✅ Biên tập văn học: bước Claude đánh dấu từng đoạn thiếu tự nhiên (có vị trí, lý do) trước khi viết lại.
8. ✅ Giai đoạn 5: phủ phong cách bằng video AI lên render Blender cho shot quan trọng (Gemini vẽ lại khung đầu/cuối, Kling dựng clip giữa hai khung).

**OPTIONAL**
9. Unreal Engine + Movie Render Queue cho cảnh lớn.
10. Houdini cho VFX phức tạp; DaVinci Resolve Studio cho chỉnh màu tay.
11. Audio2Face cho khẩu hình đẹp hơn; mocap từ video bằng dịch vụ có giấy phép thương mại.

## 8. Chưa làm và chưa kiểm (nói thẳng)

- Blender đã chạy thật (animatic khối, nhập GLB, khẩu hình, động tác) trong container bằng Blender 4.0.2; trên máy anh đã cài Blender 5.3.1. Meshy mới kiểm bằng máy chủ giả, chưa gọi thật (chờ khóa, giá, cổng).
- Chưa chạy bước 4 với Claude thật để xem khối điện ảnh có đủ hay; test dùng máy chủ Claude giả.
- QA máy chưa chấm được chuyển động và vật lý (cần hình động): luôn cần người xem rồi duyệt.
- Danh sách 32 cụm "văn AI" là bộ khởi đầu, đo tương đối với bản gốc; cần chỉnh theo phản hồi khi đọc bản viết lại thật.
