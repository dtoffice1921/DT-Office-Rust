# DOCX alpha 17 – sửa liên tục đoạn Word nhập

Tiếp nối [Alpha 16](DOCX_ALPHA16_HANDOFF.md), chỉ dùng phát triển nội bộ.

- DOCX nhập, đoạn đơn giản: một vùng nhập chữ liên tục qua các run, không cần chọn từng mảnh. Sửa đoạn, đầu/chân trang, ô bảng qua cùng model. Nút Mảnh chữ gốc trở về cách sửa từng w:t; đoạn phức tạp hoặc tài liệu được bảo vệ chỉ đọc.
- Từ vùng chọn/caret trước thao tác và nội dung sau sửa, xác định vùng thay thế liên tục theo ký tự Unicode. Khi thay thế, chữ mới dùng định dạng của run chứa ký tự đầu vùng chọn; khi chèn tại ranh giới dùng run bên trái (đầu đoạn dùng run đầu). Giữ phần chữ không sửa, các run rỗng và mọi rPr. Xác minh ghép lại đúng nội dung mới, kiểm mọi thay đổi trước khi áp dụng; chặn xuống dòng/tab/ký tự XML không hợp lệ và thay đổi vi phạm xml:space=default. Hoàn tác nhóm thay đổi một lần; lưu bản sao, không đổi nguồn.
- Xem gần đúng B/I/U, màu, cỡ chữ trực tiếp từ rPr khi có. Không diễn giải phông/style kế thừa hoặc bố cục Word; chưa chỉnh rPr. Tài liệu nhiều định dạng phức tạp vẫn giữ byte nguyên.
- Tinh chỉnh khoảng dự phòng khi chia đoạn dài theo dòng (tính khung và khoảng cách trình nhập), thêm regression đo tràn trang. Chưa tuyên bố giống Word.
- Test sửa vùng xuyên hai run, xóa ký tự lặp đúng run, run trống, Unicode, Undo/Redo, xml:space và bảo vệ, giao diện chọn đoạn và lưu/mở lại; XML độc lập so từng byte hai w:t thay đổi và các thành phần ZIP còn lại. Mac VM smoke.
- Chưa phát hành; xem [chuẩn nghiệm thu](RELEASE_GATE.md).
