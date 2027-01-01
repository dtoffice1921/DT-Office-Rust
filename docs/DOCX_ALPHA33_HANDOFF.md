# DOCX Alpha 33 — chèn và xóa cột trống an toàn

## Thao tác
Mở lưới **Bảng** trong DOCX nhập, chọn cột, **Chèn trái/phải** để sao mẫu định dạng riêng từng ô và thêm cột trống: chia độ rộng nguồn thành hai, giữ tổng cả bảng. **Xóa cột trống** chỉ xóa cột toàn bộ ô trống không ID, chuyển độ rộng sang cột phải (trái nếu là cột cuối cùng). Các thao tác có Undo/Redo qua Save; tệp gốc không đổi. Các nút thêm/xóa hàng trống và resize đã có từ Alpha32.

Chỉ bảng thân bài trực tiếp, lưới chữ nhật cố định, gridCol/tcW dxa khớp trên mọi hàng, tối đa 64 cột/256 hàng; độ rộng mới 240–14400 twip. Không bảng lồng/gộp, revisions, field/ảnh/công thức/đoạn khóa/ngắt, định danh lạ. Ô Word rỗng chưa có mảnh chữ chưa hỗ trợ; không xóa cột có nội dung/ID hoặc cột duy nhất. Chưa kéo chọn/resize trực tiếp, gộp/tách bảng nhập hay WYSIWYG Word.

## Mã và an toàn
- `word.rs` dùng kiểm chứng bảng thường ở Alpha32 (anchor vật lý, namespace, hàng/ô, giới hạn kích thước). Kiểm toàn bộ grid/ô trước khi ghi. Chèn gridCol nguyên mẫu và chỉnh số độ rộng; clone XML từng cell bằng whitelist, bỏ chính xác nội dung w:t và w14:paraId/textId của bản sao, giữ ID gốc. Xóa chỉ cell XML trống hợp lệ ở mỗi hàng. Patch số độ rộng trên các ô liên quan, giữ tổng.
- Hàm patch fragment theo raw byte ranges, xác minh không chồng lấp/ngoài phạm vi. Parse lại phần sau chỉnh; tạo ánh xạ từng đoạn cũ và đoạn clone trên mọi hàng, remap mọi bảng khác và section; kiểm đúng số, style, text, bảng, section, mọi nội dung chưa được yêu cầu thay. Một History::Part khi tất cả đạt; không thay history khi từ chối.
- `view.rs`: công cụ Chèn trái/phải, Xóa cột trống, cập nhật lựa chọn, focus; bảng phức tạp khóa cấu trúc.
- Tái dùng fixture tổng hợp ordinary-table.docx từ Alpha32 và kiểm thêm XML giả lập nhiều đoạn/ô có ID. `packaging/ordinary-column-check.py` kiểm chính xác ZIP và raw XML chỉ thêm cột/đổi grid, một text mới, không thay bảng gộp/lồng, header/footer. Mac smoke gọi thao tác UI và checker, ảnh ordinary_column.png.

## Kiểm thử
**460 kiểm thử Linux đạt, 0 lỗi** (130 desktop, 4 dt-sheets, 326 sidecar; native clipboard điều kiện chưa chạy trên Linux không màn hình). Bốn test mới: chèn trái/phải, xóa cột trống, từ chối cột có chữ và bảng phức tạp, thay đổi độ rộng giữ tổng, giữ lịch sử chỉnh sửa chưa lưu, ánh xạ ô nhiều đoạn và không nhân đôi ID, từ chối lưới lệch, thao tác UI thật chèn/xóa/hoàn tác, gõ “Thời gian”, Save As và Undo/Redo. Python độc lập xác nhận chỉ thêm đúng cột trống, chữ mới và đổi lưới/ô 2592/3168 thành 1296/1296/3168 twip; mọi XML khác và ZIP member khác nguyên byte. python-docx mở lại 2×3 đúng, header/footer nguyên. LibreOffice trước/sau 1 trang: cột mới và chữ mới đúng, chữ cũ xuống dòng do cột hẹp; bảng tổng rộng không đổi, nội dung dưới bảng dịch xuống phù hợp, bảng gộp/lồng và đầu/chân vẫn đủ. Đây không phải Word hoặc Rust WYSIWYG. fmt, git diff, bash-n đạt

## Tiếp theo
Ô Word trống chưa có w:t, xác nhận xóa hàng/cột có nội dung, gộp/tách bảng nhập, bảng lồng; tiếp tục header/footer/section, clipboard rich, bố cục chính xác, in/PDF, Sheets/Slides/PDF. Không phát hành trước khi đạt chuẩn 1.1.10.
