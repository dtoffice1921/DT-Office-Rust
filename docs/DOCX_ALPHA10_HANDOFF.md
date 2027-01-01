# DT Office Rust 2.0 Alpha 10 – bố cục trang và ngắt trang

Alpha9 CI Mac/Win/Linux đạt 370 test; ảnh Mac xác nhận đường phân số đúng vị trí, ảnh PNG/JPEG hiển thị thật, hộp chọn ảnh hệ thống và tệp mở lại bảo toàn.

- Composer tài liệu mới dùng kích thước giấy A4/A5/Letter, dọc/ngang, lề và zoom theo tỷ lệ 96 px/in (logical pixel); hiển thị tờ giấy trắng riêng từng trang, vùng nội dung theo lề. Header/footer dùng chung lặp từng trang xem trước, chỉnh nội dung bằng các trường có ID riêng; số trang xem trước theo nhóm trang, DOCX ghi field PAGE thật.
- Chèn → Ngắt trang (Cmd/Ctrl+Enter): ngắt sau khối hiện tại, tạo đoạn mới nếu cuối tài liệu. Ghi thật `w:br w:type="page"`, không chỉ ngắt giao diện. Xóa marker để nối trang; Undo/Redo trên mô hình, kể cả sau Save. Tệp nhập đánh dấu ngắt trang và giữ nguyên XML.
- Preview tự chia **giữa các khối** dựa trên chiều cao giao diện đo được; không ghi các ngắt ước lượng vào DOCX (Word tự phân trang). Khối quá lớn được hiển thị đầy đủ, cảnh báo vượt vùng giấy thay vì cắt; chưa chia đoạn dài/bảng qua nhiều trang, chưa khớp ngắt trang Word, phông chữ và line height vẫn gần đúng, chưa WYSIWYG tệp nhập. Header/footer quá dài có thể làm trang preview mở rộng; chưa section khác nhau/đầu trang khác trang đầu/chẵn/lẻ.
- Kiểm thử headless click ngắt trang, nhập trang hai, đo rectangle giấy theo kích thước, lưu DOCX, Undo/Redo; mở lại bảo toàn ngắt trang, sửa chữ khác không đổi cấu trúc. Kiểm độc lập XML A5 ngang, lề, ngắt trang thật và trường PAGE. Mac CI thêm ảnh composer nhiều trang và mở lại.
- Chưa đủ chuẩn DT Office 1.1.9. Tiếp tục sửa bảng/section cấu trúc, phân trang theo dòng và rich edit tệp nhập; xem RELEASE_GATE.md.
