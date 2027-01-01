# DOCX alpha 20 – phông chữ và căn đoạn của tệp nhập

Tiếp nối [Alpha 19](DOCX_ALPHA19_HANDOFF.md), chỉ dùng phát triển nội bộ.

- Vùng chữ được bôi đen trong đoạn/ô/đầu chân trang nhập đơn giản có thể chọn Times New Roman, Arial, Calibri, Aptos hoặc Open Sans. Ghi trực tiếp cả bốn thuộc tính chữ viết ASCII, hAnsi, eastAsia và cs của w:rFonts trong đúng namespace, bỏ chỉ các thuộc tính theme tương ứng khi chọn phông rõ ràng. Không thay thuộc tính hint, lạ, trùng, hoặc nội dung phức tạp. Phông đã chỉ định giống đủ bốn thuộc tính không cần đổi; undo/redo giữ XML gốc. Cách hiển thị vẫn dùng phông cài sẵn; không mô phỏng phông Word.
- Đặt con trỏ hoặc bôi đen trong đoạn đơn giản, chọn Trái/Giữa/Phải/Đều. Chỉ đổi w:jc hoặc thêm vào pPr trước phần kế tiếp theo thứ tự chuẩn; bổ sung pPr khi thiếu, mở thẻ tự đóng khi cần. Không tái tạo toàn bộ pPr, giữ spacing/ind/section/định dạng khác. Chặn đoạn bảo vệ, thuộc tính không rõ, bidi hoặc textDirection, pPr sai vị trí/trùng, XML quá lớn. Giữa/phải được xem trước bằng căn khối chữ, đều gần đúng; chưa phải Word WYSIWYG.
- Materialize trong RAM, parse kiểm toàn bộ nội dung, run, bố cục bảng và section; chỉ chấp nhận thay đổi alignment đã yêu cầu, snapshot hoán đổi khi undo/redo. Tệp gốc vẫn copy-only.
- Kiểm phông theme/strict/định dạng vùng chọn, chặn hint/unknown, căn pPr thiếu/rỗng/có sẵn, section, guard, text/format xuyên undo/redo, GUI chọn một phần hai run qua menu phông và bấm căn giữa khi con trỏ không bôi đen, giữ nguyên ZIP và nội dung XML khác.
- Chưa giãn dòng tệp nhập, chọn xuyên đoạn/trang, bố cục Word chính xác hoặc thao tác phức tạp. Không phát hành trước [chuẩn nghiệm thu](RELEASE_GATE.md).
