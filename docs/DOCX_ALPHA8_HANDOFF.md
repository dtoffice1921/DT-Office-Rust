# DT Office Rust 2.0 Alpha 8 – công thức Word Equation

Alpha7 đã đạt CI cả ba hệ điều hành, ảnh Mac xác nhận chữ được đổi cỡ/màu/đậm/nghiêng/gạch dưới riêng; lưới bảng có bố cục dọc. Alpha8 bổ sung công thức cho tài liệu mới.

- Trong Chèn → Chèn công thức, tạo khối Equation chỉnh sửa. Mẫu phân số, lũy thừa, chỉ số, căn và ví dụ Vật lí; nhập biểu thức Unicode hoặc cú pháp nhỏ `\frac{a}{b}`, `\sqrt{x}`, `x^{2}`, `v_{0}`, `v_{0}^{2}`, biểu thức lồng, một số lệnh ký hiệu Hy Lạp/toán học. Chưa hỗ trợ toàn bộ LaTeX. Xem gần đúng trên màn hình; xuất thực các phần tử Office Math theo cấu trúc, không phải ảnh hoặc chuỗi LaTeX.
- Mô hình khối lưu trong phiên, có Undo/Redo xuyên Save và xóa/chèn. Cú pháp không hợp lệ cảnh báo và chặn ghi; tệp đã lưu không thay đổi, bản đang soạn vẫn giữ nguyên. Giới hạn 4096 byte, độ sâu 32.
- Mở lại ở WordDoc an toàn: công thức được đánh dấu chỉ đọc, hiển thị ký hiệu gốc (không dựng lại bố cục); toàn bộ OMML và ZIP giữ nguyên. Chưa cho sửa cấu trúc công thức của DOCX nhập, chưa có công thức nội tuyến giữa chữ hoặc render đúng toán học như Word. PDF cơ bản chỉ có dạng tuyến tính.
- Kiểm thử GUI headless click Chèn công thức, nhập biểu thức có chỉ số dưới/trên, phân số, căn lồng, ký hiệu Hy Lạp, Save qua Document; undo/redo, lỗi lưu không ghi đè, copy sau mở lại giống byte. Kiểm độc lập Python xác nhận OMML phân cấp thật, không có ảnh. Mac CI thêm ảnh composer và tài liệu mở lại.
- Tiếp theo: ảnh nội tuyến, WYSIWYG nhiều trang, công thức nội tuyến và thao tác cấu trúc bảng/section, rồi các module còn lại. Không giao bản alpha thay 1.1.9; xem RELEASE_GATE.md.
