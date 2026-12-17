# NovelStudio V4 · Bàn giao giao diện cho Claude

**Đã duyệt** ngày 17/12/2026 — mẫu sáng Liquid Glass bên dưới là chuẩn thị giác. Phạm vi gồm dashboard và hệ giao diện dùng chung cho 15 mục. Chỉ dashboard có ảnh duyệt. Các thông số CSS, bố cục thu gọn và cách áp dụng cho 14 mục còn lại là đề xuất triển khai. Chưa thay đổi ứng dụng.

![Dashboard đã duyệt, nền hồ xanh sáng, khối kính nổi, thanh tiến độ xanh](dashboard.png)

## Nhiệm vụ triển khai

Đọc tài liệu này, mở [PNG gốc 1586 × 992](dashboard.png) ở 100% và xem [CSS tham chiếu](liquid-glass.css). Tạo nhánh triển khai riêng từ main mới nhất, mang theo thư mục này nếu PR bàn giao chưa gộp. Giữ Rust và giao diện HTML/CSS/JS hiện có. Làm khung chung và Tổng quan trước, sau đó áp dụng cùng hệ thành phần cho đủ 15 mục. Gửi ảnh đối chiếu, kết quả kiểm thử và các khác biệt còn lại trong PR triển khai. Không tự gộp.

Mốc khảo sát `62f482a9` · [novelstudio_rs/src/ui/index.html](../../novelstudio_rs/src/ui/index.html). Tìm theo tên hàm vì dòng có thể đổi. Đối chiếu lại với nhánh mới nhất trước khi sửa.

- Giữ `dinhTuyen()`, `danhDau()`, hash, lịch sử Back/Forward, dự án đang chọn, mặc định Văn phòng và trạng thái `aria-current`. Dashboard ở `#/tong-quan`. Nhóm lại menu khi cần nhưng luôn truy cập được toàn bộ mục. Giữ trạng thái API, FFmpeg, danh sách truyện và thông báo.
- Tập trung vào `.ray`, `#chinh`, `.dau`, `.khoi`, `.so-o`, `.nut`, `.thanh`, biểu mẫu, hộp thoại và thông báo. Hợp nhất cả khối CSS cuối ghi đè bóng cứng và nền `.canh`. Giữ nút đổi sáng/tối, `data-giao-dien` và lựa chọn đã lưu. Bản tối kế thừa dùng xanh thép, tránh tím kể cả nền và trạng thái focus.
- CSS tham chiếu nằm trong docs, không tự nạp lúc chạy. Tích hợp các quy tắc phù hợp vào UI được đóng gói cùng exe. Không yêu cầu CDN, font Apple độc quyền, thư viện mới hay mạng để hiển thị. Dùng SVG tự vẽ đồng bộ. Không giả lập ba nút cửa sổ macOS, thông báo, tài khoản hay nút xuất báo cáo nếu chưa có hành vi thực.
- Ảnh là chuẩn đối chiếu, không đặt nguyên ảnh làm giao diện hoặc cắt chữ/nút từ ảnh. Dùng ảnh dự án được phép sử dụng cho banner, nền cục bộ dịu khi thiếu ảnh. Không tự gọi API tạo hình, tự đọc tệp ngoài dự án hay đưa khóa vào giao diện.

## Hình thức và bố cục

1. Nền hồ trời xanh sáng mất nét, trắng bạc và xanh dương. Sidebar kính nổi cách mép khoảng 20 px, rộng khoảng 240 px ở khung mẫu. Thân trang cách sidebar 24 px. Khối lớn bo liên tục 28–36 px, viền trắng mảnh, bóng mềm lan xuống, phản sáng cạnh trên. Chừa khoảng trống giữa các khối để thấy nền. Không tím, không viền đen dày, không phát sáng neon.
2. Trên cùng là chọn dự án, tiêu đề “Tiến độ sản xuất” và thao tác thật. Banner ngang cao khoảng 180–245 px với ảnh bên phải, phủ tối cục bộ sau tên truyện, tập và nút “Tiếp tục dựng” ở trái. Dùng chữ có chân cho tên phim, sans hệ thống hỗ trợ tiếng Việt cho phần làm việc. Không che mặt nhân vật. Nút đi đúng `#/xuong/<ma>` của truyện đã chọn.
3. Bốn số liệu cùng hàng, nhãn trên số, biểu tượng nét tròn trên đĩa màu theo ý nghĩa. Bên dưới là báo cáo hai cột khoảng 62/38. Thanh ngang đầu tròn có rãnh và lớp phản sáng mảnh. Phần trăm thẳng cột, số rộng đều. Vòng tiến độ bắt đầu ở 12 giờ, theo chiều kim đồng hồ, số và phân số ở tâm. Xanh dương cho tiến độ, xanh lá cho hoàn thành, cam cho chờ, đỏ cho lỗi. Luôn kèm chữ.
4. Ưu tiên kính ở lớp ngoài. Bảng, log và vùng đọc dùng nền đặc hơn. Tránh xếp nhiều lớp blur. Hover chỉ nâng nhẹ, nhấn lún, chuyển trang mờ dần, thanh cập nhật từ giá trị trước. Không chạy lại hiệu ứng khi polling không thay đổi. Tắt chuyển động theo hệ điều hành. Không dùng blur trên video, canvas hay ảnh cần kiểm màu.

## Dữ liệu và hành vi

- `taiTongQuan()` đọc `/api/tong_quan` cho thanh bên. `moBangDieuKhien()` đọc `/api/bang_dieu_khien` cho báo cáo. Giữ `veXuongTrong()`, tạo mẫu, thêm truyện, hoạt động gần đây, chi phí gồm phần giữ chỗ, nhà cung cấp, cảnh báo quyền, nhật ký hỏng và lỗi dự án. Thông tin toàn xưởng và từng truyện phải ghi rõ phạm vi.
- “Bến sương”, 24 cảnh, 18 đã duyệt, 4 đang dựng, 2 chờ và 75% là **dữ liệu minh họa**. Chỉ dùng bộ chỉ số cảnh khi có nguồn đếm đúng theo tập và trạng thái. Không suy ra cảnh đã duyệt từ số bước hoàn tất. Không biến 5 dòng minh họa thành quy trình mới.
- Khi chỉ có số liệu hiện tại, đặt nhãn “Toàn xưởng” cho 4 ô Truyện / Bước đã xong / Tổng số bước / Tập đã dựng tương ứng `bdk.chi_so.{so_truyen,so_buoc_xong,tong_buoc,so_tap_da_dung}`. Vòng “Tiến độ toàn xưởng” dùng số bước xong trên tổng bước. Các thanh bên trái theo từng truyện từ `bdk.du_an`, dùng `d.so_buoc_xong` và tổng bước hợp lệ trong `d.buoc`. Giữ chi tiết tên và trạng thái từng bước có thể mở bằng bàn phím. Nếu chỉ có trạng thái, hiển thị trạng thái thay vì bịa phần trăm.
- Tính một tỷ lệ cho cả hình, nhãn và trợ năng. Mẫu số bằng 0, thiếu số hoặc số không hợp lệ thì báo “Chưa có dữ liệu” hoặc lỗi tương ứng. Không hiện NaN hay báo hoàn thành sai. Khi chuyển dự án nhanh, bỏ phản hồi cũ. Giữ escape `e()` cho dữ liệu ngoài. Không thay logic ghi, cổng chi phí, quyền tư liệu, duyệt và chặn xuất bản giả lập.

## Ma trận 15 mục

| Hash sau #/ | Bố cục và hành vi cần giữ |
|---|---|
| tong-quan | Dashboard theo mẫu, chi tiết xưởng bên dưới, chọn đúng truyện |
| van-phong | Không gian agent, việc chờ quyết định và bảng chi tiết, không che vùng tương tác |
| tro-chuyen | Hội thoại có chiều rộng đọc vừa phải, ô soạn luôn tiếp cận được, giữ bản nháp |
| xuong | 9 bước, xem trước trung tâm, thao tác và nhật ký, cảnh báo quyền dễ thấy |
| tham-dinh | Thẻ Xưởng, đối chiếu nội dung và quyết định duyệt, xếp dọc khi hẹp |
| phim-3d | Thẻ Xưởng, ưu tiên vùng xem và trạng thái tác vụ, giữ tỉ lệ hình |
| tu-lieu | Lọc, danh sách, chi tiết nguồn và giấy phép hiển thị trước khi dùng |
| lich | Lịch rộng, danh sách theo ngày ở màn hẹp, giữ thời điểm đăng |
| marketing | Giữ trạng thái sắp có theo SAP_CO, không thêm dữ liệu giả |
| dang-bai | Xem trước, kênh, lịch và xác nhận, giữ điều kiện chặn đăng |
| binh-luan | Giữ trạng thái sắp có theo SAP_CO, không tạo bình luận giả |
| tai-khoan | Kênh và trạng thái kết nối rõ ràng, không hiển thị bí mật |
| ket-noi | Nhà cung cấp, ngân sách, chế độ thật/giả lập và lỗi có chữ |
| cai-dat | Gom theo chức năng, giữ lựa chọn và phản hồi khi lưu |
| huong-dan | Mục lục gọn, văn bản dễ đọc và ví dụ cuộn trong khối |

## Kiểm thử trước khi gửi lại

- [ ] Chụp Tổng quan ở 1586×992 để so cạnh nhau với PNG. Thử 1366×768, 1024×768, 390×844, 360×800 và zoom 200%. Không tràn ngang toàn trang, mất nút hoặc khóa cuộn. Laptop thấp giảm chiều cao banner trước, cho phép cuộn dọc. Tablet dùng sidebar thu gọn và ô 2×2. Điện thoại dùng menu trượt, báo cáo một cột, tiêu đề dài xuống dòng.
- [ ] Duyệt 15 hash bằng bàn phím và chuột. Tab rõ vị trí, Escape đóng menu/hộp thoại và trả focus. Tương phản chữ thường ít nhất 4.5:1. Test nền sáng/tối, thiếu backdrop-filter, giảm chuyển động, tên tiếng Việt dài và không có ảnh.
- [ ] Kiểm tra rỗng, đang tải, lỗi, mất kết nối, 0/0, 0/24, 18/24, 24/24, đổi truyện khi đang tải. So góc vòng 270° với 18/24. Kiểm tra cả 9 trạng thái bước trên dự án mẫu, không nhầm dữ liệu toàn xưởng với từng tập.
- [ ] Từ thư mục novelstudio_rs chạy `cargo test --release`, `cargo build --release` và thử bản đóng gói ở chế độ giả lập. Kiểm tra không tải tài nguyên ngoài, không gọi dịch vụ trả phí hay đăng thật. Đính kèm ảnh desktop và mobile, báo rõ phần chưa kiểm chứng.
