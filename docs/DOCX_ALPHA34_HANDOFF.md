# DOCX Alpha 34 — nhập vào các đoạn và ô Word trống

## Thao tác
Trong DOCX nhập, chế độ Đoạn văn, Trang giấy ước lượng hoặc lưới Bảng, bấm **Nhập vào đoạn trống** để tạo đúng một mảnh chữ chỉnh sửa được, focus con trỏ. Hỗ trợ w:p tự đóng (có ID), p chỉ có pPr, p có một run chưa có w:t, gồm thân bài, ô bảng và đầu/chân trang hiện có. Giữ định dạng đoạn và run hiện có; nếu chưa có run, sao thuộc tính dấu đoạn thông thường vào run mới khi scope namespace không đổi. Không tự động sửa khi mở, xem hoặc lưu. Undo/Redo qua Save gồm thao tác khởi tạo và nhập chữ.

Chặn tài liệu bảo vệ, active/malformed field, section, ô tiếp nối merge, bookmark/đối tượng, đoạn có nhiều run phức tạp, thuộc tính/namespace lạ; chưa xử lý mọi kiểu w:t tự đóng hoặc cấu trúc phức tạp. Bảng thường có các đoạn trống hợp lệ cũng có thể dùng thao tác hàng/cột từ Alpha32/33; clone giữ ô trống chưa có run, chỉ kích hoạt ô khi bấm. Chặn xóa hàng/cột có nội dung và ID, bảng gộp/lồng cấu trúc vẫn hạn chế. Không WYSIWYG Word.

## Mã và an toàn
- `word.rs`: blank_context xác định ancestor trực tiếp, trường đang mở, MC/embedded, merge continuation; tài liệu có field không cân bằng khóa toàn bộ. Cheap candidate UI và kiểm chứng lại XML roxmltree chính xác theo anchor khi bấm; whitelist pPr/rPr/thuộc tính thường, không nhân đôi hoặc mất ID. Tạo t theo prefix thực, mở rộng thẻ tự đóng nguyên thuộc tính, giữ raw ngoài đúng đoạn/run; không sửa đoạn khác.
- Parse lại, kiểm bảng/section, toàn bộ đoạn khác (metadata, text và style), đúng một run trống có thể gõ; atomically cài snapshot History::Part. Undo/Redo đặt lại focus khi trạng thái editable thay đổi; bảo toàn lịch sử sửa trước.
- `ordinary_table`: cho phép p trống an toàn (không run), giữ nguyên khi clone/resize, vẫn không xóa ô có chữ/ID. `view.rs`: explicit button, xử lý deferred sau khi render, focus đúng ID editor.
- Fixture tổng hợp `empty-paragraphs.docx`, generator `empty-paragraph-fixture.py`: body p tự đóng có ID, pPr mark bold/color/center, run rỗng italic 14, bảng 2×2 có các ô trống và một ô có chữ, bảng gộp dọc tiếp nối, header rỗng/footer chữ. Kiểm độc lập `empty-paragraph-check.py` và Mac smoke ảnh empty_body/empty_cell.
 
## Kiểm thử
**464 kiểm thử Linux đạt, 0 lỗi** (134 desktop, 4 dt-sheets, 326 sidecar; clipboard native điều kiện chưa chạy ở Linux không màn hình). Bốn test mới: khởi tạo p/r trống giữ kiểu dấu đoạn và đầu trang; hàng/cột trên bảng có ô trống, chặn ô gộp tiếp nối, Undo/Redo; từ chối field/section/namespace hoặc cấu trúc khóa, kiểm cả namespace Strict mặc định; thao tác UI thật bấm vào thân bài/ô trống, focus đúng, gõ “Dòng mới”/“Ô mới”, Save As và Undo/Redo nguyên tệp. Python kiểm chính xác chỉ mở hai thẻ p có ID, chèn chữ; mọi XML/ZIP member khác nguyên byte. python-docx mở lại đúng chữ, bảng gộp và footer giữ nguyên. LibreOffice trước/sau 1 trang, hai chữ mới ở đúng vị trí trống, nội dung khác đủ; ảnh đã kiểm. Không phải Word hay Rust WYSIWYG. fmt, git diff, bash-n đạt

## Tiếp theo
Xóa hàng/cột có nội dung với xác nhận trong ứng dụng, gộp/tách bảng nhập, bảng lồng/đầu chân trang/section, rich clipboard và bố cục/in, các module còn thiếu. Không giao alpha như bản hoàn chỉnh trước chuẩn 1.1.10.
