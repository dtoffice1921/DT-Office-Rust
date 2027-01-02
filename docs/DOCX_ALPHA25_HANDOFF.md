# Alpha 25 — ngắt dòng mềm trong DOCX nhập

- Nhận diện thẻ w:br trực tiếp, rỗng, loại textWrapping đơn giản. Giữ nguyên các byte XML và hiển thị ngắt dòng trong cùng đoạn. Nội dung chữ xung quanh có thể sửa; ngắt dòng là nút bất biến đối với các sửa chữ/định dạng thông thường.
- Shift+Enter chèn run chứa w:br thật với định dạng từ run gốc, không tạo đoạn w:p. Bảo toàn chữ/định dạng hai bên, thêm mảnh chữ rỗng ở dòng mới nếu cần. Backspace/Delete tại ngắt dòng xóa chính xác nút ngắt, giữ run khác và cấu trúc. Ngắt trong run hỗn hợp giữ toàn bộ thẻ còn lại.
- Chỉ thực hiện khi XML và vị trí xác định an toàn; giữ nguyên nếu thuộc tính ngắt không hỗ trợ, vùng lựa chọn không xác định hoặc đoạn phức tạp. Các dòng trống của tệp nhập vốn không có mảnh chữ có thể chưa chèn được chữ. Chưa định dạng vùng chọn bao gồm ngắt dòng, chưa thao tác xuyên đoạn tự do.
- Enter và ghép đoạn an toàn nay cũng bảo toàn run ngắt dòng độc lập. Hoàn tác/làm lại xuyên lưu bản sao; kiểm từng thành phần ZIP/XML và kiểm bàn phím thật.
- Vẫn đang phát triển theo chuẩn 1.1.10; chưa phát hành ổn định.
