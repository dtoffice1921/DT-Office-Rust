# DT Office Rust 2.0 Alpha 9 – ảnh trong DOCX và xem Equation

Alpha8 đạt CI Mac/Win/Linux; ảnh Mac phát hiện đường phân số bị dàn ngang lệch. Alpha9 dùng bố cục đo các glyph, tử/mẫu/đường phân số, căn và chỉ số cùng tọa độ/baseline, không dùng separator ngang của UI. Mô hình OMML không thay đổi.

- Chèn → Chèn ảnh mở hộp chọn hệ thống Mac/Windows (Linux chọn tích hợp) lọc PNG/JPEG. Kết quả gắn đúng ID tài liệu DOCX mới; hủy không sửa tài liệu. Đọc tối đa 8 MiB/ảnh, kiểm định dạng thực, kích thước tối đa 8192 px / 20 MP, tổng media/preview 24 MiB, không lưu đường dẫn tệp ảnh. Thumbnails tối đa 768 px cho xem; ảnh nguồn giữ byte nguyên.
- Khối ảnh hiển thị ảnh thật, chỉnh chiều rộng cm, giữ tỷ lệ, khống chế theo khổ giấy/lề. Undo/Redo xuyên lần lưu; ảnh tồn tại trong mô hình sau khi xóa tệp nguồn. Xuất word/media ảnh gốc, Relationship, Content Types và DrawingML wp:inline trong đoạn riêng (chưa chèn giữa chữ, chưa wrap text/crop/rotate). Chưa áp dụng xoay EXIF. PDF cơ bản chỉ có mô tả ảnh.
- DOCX nhập giữ ảnh/đối tượng nguyên trong ZIP; nhãn ảnh giữ nguyên chỉ đọc, chưa render hình thực tế của tệp nhập. Sửa đoạn chữ không làm thay đổi media/drawing.
- Kiểm qua GUI headless click nút Chèn ảnh, mô phỏng đường dẫn được chọn, đọc PNG/JPEG mẫu, render texture, đổi kích thước, Save qua Document, Undo/Redo, mở lại và sửa đoạn chữ đối chiếu tất cả ZIP member. Kiểm độc lập Python byte ảnh, liên kết, kích thước 2:1; CI Mac kiểm ảnh composer, saved và hộp native_image. Không khẳng định tự chọn/hủy tệp bằng UI hệ thống.
- Tiếp tục WYSIWYG nhiều trang, sửa bảng/section, rich edit tệp nhập, các module còn lại. Chưa đủ chuẩn 1.1.9; không bàn giao alpha.
