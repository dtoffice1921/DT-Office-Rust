# Alpha 23 — ghép đoạn Word nhập

- Backspace đầu đoạn hoặc Delete cuối đoạn (con trỏ thu gọn, không phím bổ trợ) xóa đúng dấu ngắt giữa hai đoạn anh em đơn giản. Chỉnh sau khi dựng giao diện, tránh lệch chỉ số ô bảng hoặc nhóm trang.
- Chỉ nối cùng phần, ô bảng, thuộc tính đoạn và phạm vi XML liền nhau. Không xóa định danh đoạn thứ hai, không nối xuyên section, đối tượng phức tạp hoặc đánh dấu chưa hỗ trợ. Giữ nguyên tag/pPr đoạn đầu, các run chữ của cả hai và nội dung ngoài ranh giới. Kiểm lại text/style, bảng và section; giữ nguyên nếu không đạt.
- Hoàn tác/làm lại qua lưu bản sao; con trỏ về vị trí dấu ngắt cũ. Kiểm thử bàn phím, ô bảng, nhóm đoạn, lưu/mở lại và so độc lập ZIP/XML.
- Hồi quy lưu DOCX nhiều ảnh: đổi tên nguồn, đặt tệp khác tại đường dẫn cũ rồi xóa nguồn; giữ hình ảnh và mọi thành phần ZIP không bị chỉnh.
- Chuẩn nghiệm thu nay lấy bản ổn định 1.1.10: mở rộng in, xuất PDF, kiểm hồi quy dữ liệu lớn và đo hiệu năng cùng môi trường. Chưa đạt chức năng tương đương và chưa phát hành.
- Còn thiếu chọn xuyên đoạn, cấu trúc phức tạp, định dạng đoạn khác nhau, định danh đoạn nhập, ngắt dòng mềm, WYSIWYG Word, in/PDF đúng bố cục và các nhóm chức năng Office khác.
