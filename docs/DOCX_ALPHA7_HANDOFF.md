# DT Office Rust 2.0 Alpha 7 – định dạng ký tự theo vùng chọn

Bản thử nghiệm nội bộ. Alpha 6 CI Mac, Windows, Linux đạt; ảnh lưới bảng Mac cho thấy nội dung ô bị dàn ngang, đã đổi layout trong ô sang dọc.

- Composer tạo DOCX mới giữ mô hình chữ Unicode có các đoạn định dạng riêng. Bôi đen trong một đoạn, ô bảng, đầu/chân trang: phông, cỡ, đậm, nghiêng, gạch dưới và màu chỉ áp dụng ký tự được chọn. Căn đoạn và giãn dòng vẫn thuộc cả đoạn. Nếu không bôi đen, công cụ áp dụng cả đoạn/ô. Không tuyên bố tạo typing style giống Word hoặc chọn xuyên nhiều đoạn.
- Chèn/xóa chữ sử dụng vị trí chọn/caret và giữ định dạng phần không bị sửa; có Undo/Redo trên mô hình, kể cả sau lần lưu trong phiên hiện tại. Định dạng phong phú lưu thành nhiều OOXML run, giữ tab, dòng mới, ký tự Unicode, khoảng trắng và escape XML.
- UI xem trước render màu/cỡ/đậm/nghiêng/gạch dưới từng run, phông thực tế vẫn dùng phông nội bộ; tên phông lưu đúng DOCX. Clipboard đang là văn bản thuần. Chưa render bố cục nhiều trang thật, chưa sửa định dạng nhập, chưa chỉnh cấu trúc bảng/section hoặc chèn Equation/ảnh.
- Tài liệu nhập tiếp tục cơ chế WordDoc bảo toàn XML/ZIP, chỉ sửa chữ trong run an toàn, không đưa qua serializer Composer.
- Bài kiểm thử chọn chữ Unicode trong field egui và phím B/I/U, áp dụng font/cỡ/màu; lưu qua Document, Undo/Redo xuyên Save và mở lại. Kiểm độc lập Python XML xác nhận chỉ vùng chọn có thuộc tính, hai vùng còn lại nguyên định dạng. Kiểm thêm sửa/xóa chữ lặp theo caret, thay chữ tiếng Việt, giữ format ngoài vùng thao tác.

Tiếp tục chuẩn nghiệm thu trong RELEASE_GATE.md; không phát hành cho đến khi đạt các chức năng cần thiết.
