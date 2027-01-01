# Alpha 24 — thao tác đoạn trong trình tạo DOCX

- Enter và dán nhiều dòng trong thân bài tạo các Block::Paragraph thật; Shift+Enter tạo ngắt dòng mềm OOXML w:br trong cùng w:p.
- Xử lý thao tác theo vị trí vùng chọn của widget, giữ nguyên nội dung/style phía trước và sau, giữ căn và giãn đoạn, giới hạn dữ liệu, Unicode grapheme và hoàn tác/làm lại qua Save. Không nối qua bảng, ảnh, công thức, ngắt trang/section hoặc hai đoạn khác căn/giãn.
- Thao tác bố cục sau khi vẽ trang: ghép đoạn thật khi Backspace/Delete ở đầu/cuối đoạn, xóa đúng cụm chữ ở mép mảnh trang của cùng đoạn. Con trỏ được chuyển về vị trí mới khi nội dung phân trang lại.
- Kiểm thử thao tác bàn phím và dán, Undo/Redo, lưu/mở lại, XML độc lập, ảnh xem thử trên macOS. Không tạo ngắt trang giả.
- Mở lại Word có ngắt dòng mềm: xem đúng ngắt dòng và giữ nguyên XML; đoạn được bảo vệ, chưa chỉnh được. Ô bảng và đầu/chân trang vẫn chỉnh theo khối; chưa chọn xuyên đoạn/trang.
- Tiếp tục chuẩn nghiệm thu 1.1.10: chưa đạt đầy đủ Office, chưa phát hành ổn định.
