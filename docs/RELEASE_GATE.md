# DT Office Rust 2.0 – chuẩn nghiệm thu nội bộ

Mục tiêu: người dùng DT Office 1.1.9 có thể chuyển sang Rust mà vẫn thực hiện hoàn chỉnh các quy trình Office đang dùng và không mất dữ liệu. Không lấy việc có nút trên giao diện hoặc chỉ mở được tệp làm tiêu chí đạt. Đây không phải cam kết tương đương mọi tính năng Microsoft 365. Bản alpha chỉ dùng phát triển nội bộ; không phát hành ổn định trước khi kiểm chứng đầy đủ.

| Nhóm | Tiêu chí cần kiểm qua thao tác thực tế | Trạng thái hiện tại |
|---|---|---|
| Docs – bố cục | WYSIWYG nhiều trang, phân trang theo giấy/lề, đúng phông, căn dòng, ngắt trang/phần, zoom, in | Một phần; giấy/lề/hướng từng phần theo tỷ lệ, trang xem trước, ngắt trang và ngắt phần nextPage thật và đầu/chân trang lặp ở tài liệu mới; đo dòng theo layout thực của đoạn dài, sửa từng mảnh, không ghi ngắt trang giả vào DOCX; bảng/ảnh vẫn theo khối, chưa chọn xuyên trang. Tệp nhập sửa đoạn liên tục và định dạng trực tiếp, chưa WYSIWYG Word |
| Docs – sửa chữ | Chọn vùng, chèn/xóa, B/I/U, phông/cỡ/màu, đoạn, style, danh sách, clipboard, tìm/thay, Undo/Redo xuyên Save | Một phần; định dạng ký tự theo vùng chọn trong một đoạn/ô khi tạo mới, sửa liên tục xuyên run trong đoạn đơn giản nhập, sửa chữ chỉ patch w:t và giữ rPr, hiển thị kiểu trực tiếp gần đúng, chỉnh B/I/U/cỡ/màu/phông theo vùng chọn trong run đơn giản, tách đúng ký tự, snapshot hoàn tác, căn đoạn trái/giữa/phải/đều an toàn cho tệp nhập. Giãn dòng, khoảng cách trước/sau và Enter/dán nhiều dòng tạo đoạn thật trong DOCX nhập đơn giản, giữ định dạng/thuộc tính và cấu trúc xung quanh; phông Word và bố cục xem trước gần đúng. Chưa chọn xuyên nhiều đoạn, rich clipboard hay định dạng run nhập phức tạp |
| Docs – bảng | Chèn/xóa hàng/cột, resize, merge/split, bảng lồng, bố cục gộp dọc/ngang, sửa ô | Một phần; tài liệu mới chèn/xóa hàng cột an toàn, gộp ngang/dọc hình chữ nhật và tách giữ từng đoạn, ghi gridSpan/vMerge thật; nhập lưới ô + chỉ sửa chữ an toàn. Chưa resize, bảng lồng hoặc sửa cấu trúc tệp nhập |
| Docs – đầu/chân trang | Section riêng, đầu/chân khác trang đầu/chẵn/lẻ, liên kết phần, số trang, trường | Một phần; tạo section nextPage, đầu/chân thường/trang đầu riêng từng phần, PAGE nối hoặc bắt đầu lại, liên kết từng loại đầu/chân với phần trước, bỏ liên kết sao chép nội dung/định dạng/PAGE và chặn mất dữ liệu; nhập giữ nguyên và xem liên kết section. Chưa chẵn/lẻ, sửa cấu trúc tệp nhập hoặc phân trang Word chính xác |
| Docs – đối tượng | Chèn/sửa ảnh, shape, hyperlink, Equation/OMML, công thức Word và nội dung phức tạp | Một phần; công thức OMML dạng khối và ảnh PNG/JPEG inline trong đoạn riêng của tài liệu mới, giữ ảnh gốc và tỷ lệ. Tệp nhập giữ nguyên. Chưa chỉnh Equation/ảnh nhập, chèn giữa dòng, shape, hyperlink |
| Docs – xuất | DOCX mở lại Word, PDF đúng bố cục, in | Chưa đạt; DOCX mới đơn giản, PDF cơ bản |
| Sheets | Vùng/định dạng, nhiều hàm, recalc, bảng/sheet/hàng/cột, merge, chart, pivot, sort/filter, copy/paste, undo, in/xuất | Một phần; cần kiểm toàn bộ |
| Slides | Tạo/chỉnh nội dung, hình/shape/theme, master/layout, trình chiếu, in/xuất | Chưa đạt |
| PDF | Đọc nhiều trang, zoom, điều hướng, chọn/tìm, in | Một phần; raster đọc, cần chọn/tìm/in |
| Module khác | TXT/HTML/Markdown, AI, tích hợp và chức năng thực tế của phiên bản trước | Chưa đánh giá đủ |
| An toàn lưu | Tệp gốc không đổi khi lỗi, lưu bản sao/atomic, giữ ZIP/XML, báo hạn chế rõ, khôi phục khi lưu thất bại | Một phần; DOCX nhập copy-only, kiểm byte/XML; cần phục hồi và kiểm tài liệu thực |
| Tương thích | Mở, sửa, lưu, mở lại tài liệu thực trên Microsoft Word/Excel/PowerPoint; đối chiếu hình, bảng, style, trường, ảnh, liên kết, công thức, section | Chưa chạy đầy đủ trên desktop Office thật |
| macOS | Hộp thoại hệ thống mở/lưu/chọn/hủy, clipboard, phím tắt, chạy song song 1.1.9, file lớn, RAM/CPU, ổn định, test regression | Một phần; CI Mac hộp mở/lưu đã hiển thị nhưng không tự chọn/hủy |

## Quy trình chặn phát hành

- Mỗi mục chỉ đạt khi có thao tác cụ thể, kết quả mong đợi, bằng chứng thực tế và regression tự động phù hợp.
- Tài liệu thử tổng hợp công khai được tạo riêng; không đưa tệp riêng, mã hoặc dữ liệu người dùng lên kho công khai.
- Với tệp Office nhập: giữ bản gốc; thử trên bản sao được phép. So sánh nội dung hiển thị và thành phần ZIP/XML trước/sau, kiểm Word/Excel/PowerPoint thật. Chặn mất dữ liệu hoặc thay đổi ngoài thao tác.
- Kiểm thử lỗi ghi, xung đột, đóng khi chưa lưu, undo/redo, mở lại, đồng thời mở phiên bản cũ, tài liệu nhiều trang và bảng lồng/gộp.
- Chỉ chuyển ứng viên sang bản ổn định khi tất cả mục áp dụng đạt trên hệ điều hành mục tiêu; ghi rõ mục nào chưa đạt. Không ghép nhánh phát triển vào nhánh chính khi chưa được duyệt.
