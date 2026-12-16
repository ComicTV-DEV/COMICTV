# NovelStudio 2: Văn phòng agent (kế hoạch, chờ Trí duyệt)

Ngày: 16/12/2026. Gốc: `main` sau PR 15. Chưa viết code.

## 1. Kết luận ngắn

- **Giữ lõi xử lý đã có** (23.400 dòng Rust, 9 bước sản xuất, hội đồng thẩm định, hãng phim 3D, cổng chi phí, nhật ký băm chuỗi). Lõi này đã có test và đang đúng; viết lại từ đầu là mất vài tuần để quay về chỗ cũ.
- **Làm lại toàn bộ phần nhìn và phần điều phối:** giao diện mới tông tím (theo ảnh mẫu anh thích, không chép thương hiệu), menu chia 3 nhóm **Sản xuất / Xuất bản / Quản lý**, màn hình chính là **Văn phòng agent**: mỗi phòng ban là một phòng, mỗi agent là một nhân vật nhỏ đi lại, ngồi bàn, hiện bong bóng "đang làm gì" theo dữ liệu thật.
- **Thêm 3 đội mới:** Xuất bản (đăng YouTube, Facebook, TikTok), Marketing (poster + clip ngắn quảng bá trước ngày ra tập), Cộng đồng (đọc bình luận, tự trả lời theo luật, tóm tắt cho anh mỗi ngày).
- Vẫn **một file `NovelStudio.exe`**. Cập nhật: đóng app, chép đè.

## 2. Sự thật về 3 nền tảng (tra 16/12/2026, cần anh biết trước)

| Nền tảng | Đăng bài bằng API chính thức | Giới hạn quan trọng | Đọc và trả lời bình luận |
|---|---|---|---|
| YouTube | Được (YouTube Data API v3, đăng nhập Google OAuth của anh) | Cập nhật 16/12/2026: trang videos.insert hiện ghi video từ dự án API chưa xác minh **không còn bị giới hạn ở chế độ Riêng tư** (trước đây bị khóa riêng tư tới khi audit). App vẫn để mặc định Riêng tư, anh chọn Công khai khi tạo bài. Hạn mức 10.000 đơn vị/ngày; đăng video có hạn riêng 100 lần/ngày | Được: đọc 1 đơn vị/lần, trả lời 50 đơn vị/lần (khoảng 150–190 câu trả lời/ngày) |
| Facebook (Trang) | Được (Graph API, video và Reels cho Trang anh quản lý) | App Meta để ở chế độ phát triển vẫn đăng được lên **Trang của chính anh** (anh là quản trị app). Không đăng được lên trang cá nhân | Được (quyền `pages_read_engagement`, `pages_manage_engagement`) |
| TikTok | Có API (Content Posting) nhưng **khó nhất** | App **chưa audit chỉ đăng được ở chế độ Riêng tư**, tài khoản phải để riêng tư lúc đăng, tối đa 5 người/ngày. TikTok **thường từ chối audit cho công cụ chỉ đăng lên tài khoản của chính mình**. Cách thực tế: app đẩy video vào **hộp nháp TikTok** của anh, anh mở điện thoại bấm Đăng (10 giây) | API bình luận chỉ có ở **TikTok API for Business** cho tài khoản doanh nghiệp; cần kiểm lại trước khi làm |

Nguồn: [YouTube quota](https://developers.google.com/youtube/v3/determine_quota_cost), [YouTube videos.insert (chế độ riêng tư, bản tháng 10/2026)](https://developers.google.com/youtube/v3/docs/videos/insert), [Facebook Pages API](https://developers.facebook.com/documentation/pages-api/posts), [Facebook Reels Publishing](https://developers.facebook.com/docs/video-api/guides/reels-publishing), [TikTok Direct Post](https://developers.tiktok.com/doc/content-posting-api-reference-direct-post), [TikTok giới hạn app chưa audit (nguồn phụ)](https://www.socialync.io/blog/tiktok-content-posting-api-guide-2026).

Hệ quả: TikTok sẽ vào nháp để anh bấm Đăng; YouTube nên thử một video Riêng tư trước, rồi mới đăng Công khai. Facebook Trang đăng công khai được ngay. Không dùng cách "giả trình duyệt" để lách, vì dễ bị khóa tài khoản và trái điều khoản.

Phương án dự phòng cho TikTok: dịch vụ trung gian đã có app được duyệt (ví dụ Postiz bản cloud, khoảng 29 USD/tháng). Chỉ cân nhắc nếu anh cần TikTok đăng công khai tự động hoàn toàn.

## 3. Sơ đồ văn phòng (phòng ban và agent)

Mỗi agent là một "vai" có: tên, phòng, việc đang làm, model AI dùng, chi phí hôm nay, nút xem kết quả. Trạng thái lấy từ hàng đợi việc và nhật ký thật, không vẽ giả.

| Phòng | Agent (vai) | Làm gì | Dùng gì |
|---|---|---|---|
| **Ban giám đốc** | Giám đốc sản xuất | Chia việc, xếp lịch, giữ ngân sách, gom báo cáo ngày | Luật cứng + Claude Haiku tóm tắt |
| **Phòng Thẩm định** | Hội đồng 12 chuyên gia + Chủ tọa (đã có) | Chấm truyện, đề xuất hướng viết lại | Claude (đã có) |
| **Phòng Biên kịch** | Biên kịch, Biên tập văn (đã có) | Visual Bible, kịch bản, soát văn | Claude Sonnet (đã có) |
| **Phòng Hình ảnh** | Họa sĩ concept, Storyboard, Quay phim (đã có) | Ảnh cảnh, ảnh nhân vật, clip cao trào | Gemini ảnh, Kling (đã có) |
| **Phòng Âm thanh** | Lồng tiếng, Khẩu hình (đã có) | Giọng đọc, nhép miệng | Google TTS, Rhubarb (đã có) |
| **Xưởng 3D và Dựng phim** | Dựng 3D, Phủ phong cách, Dựng phim, QA phim (đã có) | Animatic, dựng video 16:9 và 9:16 | Blender, FFmpeg (đã có) |
| **Phòng Marketing** (mới) | Thiết kế poster, Dựng teaser, Viết nội dung quảng bá, Lên lịch chiến dịch | Poster nhiều cỡ, clip 15–45 giây, tiêu đề, mô tả, hashtag, lịch đếm ngược trước ngày ra tập | Gemini ảnh (nền) + app tự đặt chữ; FFmpeg cắt từ tập phim; Claude viết chữ |
| **Phòng Xuất bản** (mới) | Đăng YouTube, Đăng Facebook, Đăng TikTok | Đăng đúng giờ, gắn tiêu đề, ảnh bìa, danh sách phát; kiểm tra đăng thành công | API chính thức + OAuth tài khoản anh |
| **Phòng Cộng đồng** (mới) | Đọc bình luận, Trả lời, Phân tích, Báo cáo | Quét bình luận theo lịch, phân loại (khen, góp ý, hỏi, spam, tiêu cực), trả lời theo luật, tóm tắt hằng ngày và theo tập | API nền tảng + Claude Haiku |
| **Phòng Kế toán** | Thủ quỹ (đã có phần số dư PR 15) | Số dư API, chi phí theo ngày/tập/phòng, cảnh báo sắp hết tiền | Nhật ký chi phí (đã có) |

## 4. Màn hình (giao diện mới)

Menu trái 3 nhóm, giống bố cục anh thích:

- **Sản xuất:** Văn phòng agent (trang chủ), Truyện và tập phim, Thẩm định truyện, Hãng phim 3D.
- **Xuất bản:** Lịch ra bài (lịch tuần, kéo thả), Marketing (poster, teaser chờ duyệt), Đăng bài (hàng đợi, trạng thái từng nền tảng), Bình luận và báo cáo.
- **Quản lý:** Tài khoản kênh (thẻ YouTube/Facebook/TikTok kiểu thẻ tài khoản trong ảnh mẫu: đang kết nối, hạn mức hôm nay, nút Kết nối lại), Kết nối API và số dư, Cài đặt, Hướng dẫn.

Trang **Văn phòng agent**:

- Mặt bằng nhìn từ trên xuống, vẽ bằng Canvas 2D, nhân vật pixel tự vẽ (không dùng ảnh của người khác). Mỗi phòng có biển tên, đèn trạng thái.
- Nhân vật có 5 trạng thái: **ngồi gõ** (đang làm), **đi sang phòng khác** (bàn giao việc, đi theo đường hầm có tìm đường), **bong bóng chấm than vàng** (chờ anh duyệt), **khói đỏ trên đầu** (lỗi, bấm để xem), **ngồi nghỉ uống cà phê** (rảnh).
- Bấm vào nhân vật: khung bên phải hiện việc đang làm, tiến độ, model, tiền đã tiêu, kết quả gần nhất, nút Tạm dừng / Chạy lại / Duyệt.
- Dải dưới cùng: "Nhật ký văn phòng" chạy chữ theo thời gian thật (giống thanh Nhật ký trong ảnh mẫu).
- Góc trên: 4 thẻ số: việc đang chạy, chờ anh duyệt, tiền hôm nay, bình luận mới.
- Có nút tắt chuyển động (máy yếu hoặc anh muốn nhìn dạng danh sách). Máy anh là Intel UHD 730: Canvas 2D nhẹ, 30 khung hình/giây là đủ, tự giảm khi tab ẩn.

Tham khảo (chỉ học cách làm, không chép hình): [Pixel Agents](https://github.com/pablodelucca/pixel-agents) (MIT, Canvas 2D, tìm đường, máy trạng thái nhân vật, khoảng 9.900 sao), [Agents in the office](https://github.com/gukosowa/agents-in-the-office), [PixelOffice](https://github.com/KalebKE/PixelOffice). Hình nhân vật của Pixel Agents lấy từ bộ hình của bên thứ ba chưa rõ giấy phép, nên mình tự vẽ hoặc dùng bộ hình CC0 (Kenney).

## 5. Kiến trúc thêm vào lõi Rust

1. **Hàng đợi việc và lịch** (`src/van_phong/`): mỗi việc có agent, phòng, trạng thái, phụ thuộc, giờ chạy. Một bộ lập lịch tokio chạy nền khi app mở (đăng đúng giờ, quét bình luận mỗi 15–30 phút). Việc lưu ra file JSON trong dự án, mở lại app thì chạy tiếp.
2. **Luồng sự kiện trực tiếp** `GET /api/su_kien` (Server-Sent Events): văn phòng nhận "agent X bắt đầu / xong / lỗi / chờ duyệt" ngay lập tức, không phải tải lại.
3. **Hộp chờ duyệt**: mọi việc ra ngoài (đăng bài, trả lời bình luận nhạy cảm, tiêu tiền vượt mức) vào đây trước. Mặc định giai đoạn đầu: **đăng bài cần anh bấm duyệt**, trả lời bình luận an toàn thì tự động, bình luận nhạy cảm thì chờ anh. Anh đổi được thành tự động hoàn toàn từng phần trong Cài đặt.
4. **Kết nối tài khoản (OAuth)**: bấm "Kết nối YouTube" thì app mở trang đăng nhập chính thức của Google; anh đăng nhập, Google trả mã về `127.0.0.1`. App không bao giờ thấy mật khẩu. Mã truy cập lưu ở `C:\NovelStudio_local\` (ngoài dự án, không vào git), (GĐ3: tệp thường cạnh tệp khóa API; mã hóa DPAPI để sau).
5. **Cổng an toàn giữ nguyên tinh thần cũ**: thêm cổng đăng `youtube`, `facebook` (GĐ3), `tiktok` (GĐ6) mở bằng dòng lệnh `cong mo-dang`, tách khỏi ngân sách API trả phí; video còn nhãn `gia_lap` vẫn bị chặn đăng; truyện chưa có tờ khai quyền do **chính anh** điền thì không đăng được (Claude không điền tờ khai này).
6. **Marketing**: poster = ảnh nền Gemini + chữ do app đặt (font Việt, nhiều cỡ: 16:9 ảnh bìa YouTube, 1:1 Facebook, 9:16 TikTok); teaser = FFmpeg cắt cảnh cao trào từ tập đã dựng, thêm chữ, nhạc, đuôi "Ra mắt 20:00 thứ Bảy". Không tốn tiền nếu không tạo ảnh mới.
7. **Cộng đồng**: Claude Haiku phân loại và soạn trả lời theo "giọng kênh" anh duyệt một lần. Luật cứng: không hứa hẹn, không tiết lộ nội dung chưa ra, không trả lời bình luận chính trị/xúc phạm (chỉ báo anh), không trả lời quá N câu/giờ để không bị coi là spam. Báo cáo ngày: số bình luận, cảm xúc chung, 5 góp ý đáng chú ý, câu hỏi chưa trả lời, tập nào được thích nhất.
8. **Giao diện tách file** (`src/ui/*.html, *.js, *.css` nhúng vào exe bằng `include_str!`) để dễ sửa; vẫn một exe.

Ước tính chi phí AI cho đội mới (giá Haiku 5.5 trong KE-HOACH.md): 1.000 bình luận/ngày phân loại + trả lời khoảng 0,05–0,10 USD/ngày. Teaser và poster từ cảnh có sẵn: 0 đồng; mỗi poster nền mới bằng Gemini khoảng 0,03–0,04 USD (giá cần kiểm lại).

## 6. Lộ trình (mỗi giai đoạn một PR, test xong mới gộp)

| GĐ | Làm gì | Anh thấy được gì |
|---|---|---|
| 1 | Giao diện tím mới, menu 3 nhóm, chuyển các trang cũ sang khung mới | App mở ra giao diện mới, mọi chức năng cũ vẫn chạy |
| 2 | Hàng đợi việc, lịch, luồng sự kiện, Văn phòng agent (Canvas, nhân vật, bấm xem chi tiết), Hộp chờ duyệt | Chạy truyện mẫu, nhìn agent đi lại làm việc thật |
| 3 | Tài khoản kênh + đăng YouTube + Facebook Trang (OAuth, đăng lịch, ảnh bìa, kiểm tra kết quả) | Một tập lên YouTube (riêng tư) và Trang Facebook |
| 4 | Phòng Marketing: poster 3 cỡ, teaser 9:16, lịch đếm ngược | Lịch ra bài có poster và teaser tự lên trước ngày ra tập |
| 5 | Phòng Cộng đồng: quét bình luận YouTube + Facebook, trả lời theo luật, báo cáo ngày | Trang Bình luận và báo cáo, tóm tắt mỗi sáng |
| 6 | TikTok: đẩy vào hộp nháp (chắc chắn làm được); đăng thẳng và bình luận nếu app được duyệt | Teaser có sẵn trong nháp TikTok |
| 7 | Hoàn thiện chuyển động, chạy thử trên máy Windows của anh, hướng dẫn sử dụng | Bản exe cuối |

Mỗi giai đoạn: `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, chụp màn hình giao diện (máy tính và điện thoại), review bằng skill code-review (Codex đang hết lượt), rồi build exe Windows.

## 6b. Đã làm

- **GĐ1 (PR 16, đã gộp):** giao diện tím, menu 3 nhóm, trang Sắp có, trang Hướng dẫn.
- **GĐ2:** trang Văn phòng agent là trang chủ. 10 phòng, 22 vai (15 vai đã có trong app, 7 vai của GĐ3–5 hiện mờ "sắp có"). Trạng thái lấy từ việc nền thật của app (`src/van_phong_agent.rs`, `GET /api/van_phong`), trang nhận tín hiệu đổi qua luồng sự kiện `GET /api/van_phong/su_kien` (mỗi giây so chữ ký việc nền, chỉ tải lại khi có đổi). Khi cả quy trình chuyển bước, một nhân vật đi mang việc sang phòng mới. Hộp chờ duyệt gom: truyện chưa khai quyền, bước cần chạy lại, shot chờ duyệt, việc lỗi. Vẽ bằng HTML/CSS thay vì Canvas: nhẹ hơn cho máy Intel UHD 730, đọc được bằng bàn phím và trình đọc màn hình.
- **GĐ3:** `src/tai_khoan_kenh.rs` (OAuth Google loopback có PKCE, Facebook Login lấy token Trang dài hạn; thông tin ứng dụng và token lưu ở `C:\NovelStudio_local\kenh\`, ngoài dự án, không trả về trang web), `src/dang_bai.rs` (hàng đợi `14_ban_xuat_ban/dang_bai/hang_doi.json`: chỉ tạo bài từ video đã qua bước 9, mỗi bài cần người ghi tên duyệt, lúc đăng kiểm lại mã băm video; YouTube tải resumable có khai `containsSyntheticMedia`, Facebook đăng `/{page}/videos` Graph v26.0), `src/lich_chay.rs` (mỗi 20 giây đăng bài đã duyệt tới giờ, chỉ khi app mở; bài đang đăng mà app tắt thành lỗi để anh kiểm tra trước khi đăng lại). Trang Tài khoản kênh, Đăng bài, Lịch ra bài; vai Đăng bài hoạt động trong văn phòng. Cổng đăng: `NovelStudio.exe cong mo-dang --nen-tang youtube|facebook` (hỏi tên, gõ CO; ghi `01_cau_hinh/cong_dang_bai.json`, trang web không có đường ghi), đóng bằng `cong dong-dang`; lúc đăng còn kiểm STAGING_PILOT = AUTHORIZED. Chỉ một cửa sổ app giữ lịch đăng (khóa tệp), hàng đợi có khóa tệp; không chạy việc sản xuất của truyện đang đăng (tránh ghi đè video), và băm lại video sau khi tải. Chưa mã hóa DPAPI: token nằm dạng tệp thường cạnh tệp khóa API (cùng mức bảo vệ với khóa API hiện tại). Ảnh bìa (thumbnails.set) làm ở GĐ4 cùng poster.

## 6c. Trò chuyện (bộ não kiểu Jarvis), thêm 16/12/2026

Trí muốn một khung chat để nói chuyện với Giám đốc sản xuất hoặc Claude ngay trong app. Đã học từ:
OpenJarvis (Stanford, Apache 2.0: dữ liệu ở lại trên máy, chỉ lên mây khi cần, theo dõi chi phí, công cụ
và bộ nhớ là một khối) và mẫu "người trong vòng duyệt" của các hệ agent (Cloudflare Agents, MCP: việc có hậu
quả phải để người bấm, hiện rõ việc sẽ làm, ghi lại quyết định).

- `src/tro_chuyen.rs`: sổ công cụ (plugin) `SO_CONG_CU` với 3 mức: Tự đọc (ảnh chụp văn phòng, tiến độ,
  chi phí, kết nối, hoạt động), Anh bấm mới chạy (mở trang, chạy một bước, ghi nhớ), Không bao giờ tự làm
  (cổng chi phí, ngân sách, khóa API, duyệt hoặc đăng bài, khai quyền). Thêm năng lực = thêm một dòng.
- Tầng nội bộ miễn phí luôn chạy: hiểu các câu hỏi thường gặp (tình hình, chờ duyệt, lỗi, chi phí, kết nối,
  tiến độ, nên làm gì tiếp, ghi nhớ) từ dữ liệu app.
- Tầng Claude (mặc định claude-haiku-5-5, `tro_chuyen.model/effort/max_tokens` trong cau_hinh.json) chỉ khi
  có khóa, cổng `anthropic` mở và giá đã xác minh; đi qua cùng bộ điều phối (ước tính, ngân sách, nhật ký chi
  phí của truyện anh chọn). Trả lời có cấu trúc `{tra_loi, de_xuat}`; đề xuất bị lọc lại trên máy (loại lạ,
  trang lạ, truyện không có thật đều bỏ).
- Lịch sử (200 tin mỗi người) và ghi nhớ (50 dòng) ở `<thư mục máy cục bộ>/tro_chuyen/`, ngoài OneDrive.
- "Ai trả lời" có 3 lựa chọn: Dữ liệu trong app (miễn phí), Claude Code tài khoản của anh, Claude qua khóa API.
  Claude Code: `src/claude_code.rs` gọi đúng chương trình `claude` chính hãng anh đã cài và đăng nhập
  (`claude -p --output-format json --json-schema ... --tools "" --strict-mcp-config --no-session-persistence`),
  không có công cụ, không MCP, bỏ ANTHROPIC_API_KEY khỏi môi trường để chắc dùng gói của anh. App không bao giờ
  đọc hay lưu phiên đăng nhập Claude. Tính vào quỹ Agent SDK hằng tháng của gói. Tìm `claude` ở
  NOVELSTUDIO_CLAUDE_CODE, `media.claude_code`, `~/.local/bin`, PATH; model `tro_chuyen.claude_code_model` (mặc định sonnet).
- Sau này: thêm công cụ đọc cho Marketing (GĐ4) và Bình luận (GĐ5); có thể mở cổng MCP để bộ não dùng
  công cụ ngoài, vẫn theo 3 mức trên.

## 7. Anh cần làm (khi tới giai đoạn đó, mình sẽ hướng dẫn từng bước kèm link)

- GĐ3: tạo dự án Google Cloud, bật YouTube Data API v3, tạo OAuth client loại "Desktop app"; nộp form audit YouTube để đăng công khai. Tạo app Meta (miễn phí), nối với Trang Facebook của anh.
- GĐ6: tạo app TikTok for Developers; nếu muốn bình luận TikTok thì chuyển tài khoản sang tài khoản doanh nghiệp.
- Tự điền tờ khai quyền cho mỗi truyện trước khi đăng.
- Viết (hoặc duyệt bản mình soạn) "giọng kênh" và danh sách điều không được nói khi trả lời bình luận.

## 8. Skill, plugin, agent đã kiểm

| Có sẵn | Dùng vào đâu |
|---|---|
| `frontend-design` | Thiết kế giao diện mới (GĐ1, GĐ2) |
| `superpowers` (brainstorming, writing-plans, TDD, verification) | Quy trình từng giai đoạn |
| `code-review` (Claude) | Review mỗi PR thay Codex đang hết lượt |
| `marketing:campaign-plan`, `marketing:content-creation` | Mẫu cách nghĩ cho prompt của Phòng Marketing |
| `dataviz` | Biểu đồ trong báo cáo Cộng đồng và chi phí |
| `postiz` | Chỉ là phương án dự phòng TikTok (dịch vụ trả phí); không dùng mặc định |
| Canva, Adobe Express, ElevenLabs, Kling (kết nối của Claude) | Chỉ dùng khi anh nhờ Claude làm tay một poster/âm thanh; app chạy độc lập không phụ thuộc chúng |
| `ui-ux-pro-max`, `motionsites` (skill /code nhắc tới) | **Không có trong phiên này**; dùng `frontend-design` thay |

Không cài thêm gì. Không dùng công cụ cào dữ liệu (Bright Data) cho bình luận vì API chính thức đã đủ và an toàn hơn.

## 9. Chưa chắc (sẽ kiểm trước khi làm giai đoạn đó)

- TikTok: API bình luận cho tài khoản doanh nghiệp và việc cho phép địa chỉ `127.0.0.1` khi đăng nhập.
- YouTube: thời gian xét audit (thường vài tuần).
- Giá Gemini ảnh và Kling vẫn là giá bên thứ ba như ghi trong KE-HOACH.md.
