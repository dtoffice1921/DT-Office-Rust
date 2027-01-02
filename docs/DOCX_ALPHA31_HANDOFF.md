# DOCX Alpha 31 — định dạng an toàn một vùng nhiều đoạn

## Thao tác
- Tệp DOCX nhập, chế độ Đoạn văn hoặc Trang giấy (ước lượng): đặt con trỏ trong một đoạn thân bài, chọn **Đánh dấu đầu vùng**, đặt con trỏ trong đoạn khác (có thể ở nhóm trang khác), chọn **Chọn tới con trỏ**. Các ký tự đầu/cuối và nội vùng được tô xanh; chế độ xem tạm khóa nội dung khi vùng chọn đang hoạt động.
- B/I/U bật/tắt, phông/cỡ/màu: chỉ ký tự trong vùng chọn; căn và giãn dòng: toàn bộ các đoạn được chạm. Một thao tác, một Undo/Redo qua Save. **Sao chép chữ** hoặc Cmd/Ctrl+C trả văn bản thuần với ngắt đoạn; Esc hoặc Bỏ chọn. Cmd/Ctrl+A chuyển sang chế độ chọn toàn DOCX đã có.
- Từ chối vùng vượt 32 đoạn, phần lớn hơn giới hạn snapshot, vị trí Unicode cắt cụm ký tự, đoạn khóa, bảng, trường, hộp/ảnh/Equation, page/section/soft break, khoảng XML giữa hai đoạn không chỉ là whitespace. Không cho cắt/xóa/dán/gõ vào vùng chọn. Chưa hỗ trợ rich clipboard từng vùng, kéo chọn trực tiếp, đối tượng, định dạng qua ngắt phần hay bố cục Word chính xác.

## Mã và an toàn
- `word.rs`: BodyRange/BodyFormat, kiểm ranh giới và vị trí ký tự, xác minh tất cả đoạn trước khi sửa. Dùng phần XML đã patch từ snapshot hiện hành, tái phân tích và so khớp; swap phần tạm rồi chạy bộ sửa lossless từng đoạn. Giữ nguyên stack Undo/Redo cũ nếu bất kỳ thao tác lỗi; khi thành công chỉ thêm một History::Part, khôi phục nguyên bản khi hoàn tác và giữ dữ liệu đã sửa trước đó.
- `view.rs`: thao tác hai điểm con trỏ, tô vùng đúng ký tự theo run, nút định dạng, copy-only và khóa sự kiện phá hủy; xóa vùng khi đổi bảng/phần hoặc chỉnh cấu trúc, Undo/Redo. `main.rs`: chọn toàn bộ DOCX loại bỏ vùng nhiều đoạn trước.
- Kiểm trên fixture đề Vật lí tổng hợp 3 trang đã có (bảng gộp, hộp AlternateContent, OMML, section và PAGE): gạch dưới phần cuối đoạn 2, toàn đoạn 3, phần đầu đoạn 4; tệp gốc không đổi. Python kiểm ngoài đúng ba paragraph XML giữ nguyên byte cùng mọi ZIP member khác, ký tự gạch dưới đúng; python-docx mở lại.
- `packaging/macos-smoke.sh` gọi test giao diện xuất tệp thật, Python checker và ảnh exam_multi. CI macOS/Windows/Linux chưa xác minh Alpha31.

## Kiểm thử
**452 kiểm thử Linux đạt, 0 lỗi** (122 desktop, 4 dt-sheets, 326 sidecar; test native clipboard điều kiện không chạy trên Linux không màn hình). Ba test mới: chọn hai đầu qua UI, Cmd/Ctrl+C, định dạng gạch dưới từng ký tự, chặn gõ/xóa, Save As và Undo/Redo; căn/giãn, từ chối ngắt trang và giữ lịch sử chỉnh sửa chưa lưu. Python độc lập kiểm XML ngoài đúng ba đoạn và toàn bộ ZIP member khác nguyên byte; python-docx mở lại. LibreOffice xuất trước/sau đều 3 trang, text giống hệt; trang 2/3 giống từng pixel, vùng đổi trang 1 (65,110,298,161) ở 72 dpi chỉ phần gạch dưới. Đây không phải Word hay Rust WYSIWYG. fmt, git diff và bash -n đạt.

## Tiếp theo
Vẫn chưa đạt chuẩn 1.1.10. Ưu tiên thao tác cấu trúc bảng nhập giữ XML, chọn/copy rich fragment và chỉnh sửa qua nhiều đoạn có bảng/section, hiện ảnh/công thức và WYSIWYG thực tế, in/PDF đúng bố cục, sau đó các nhóm Sheets/Slides/PDF. Xem RELEASE_GATE.
