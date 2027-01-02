# DOCX alpha 16 – phân trang theo dòng

Tiếp nối [Alpha 15](DOCX_ALPHA15_HANDOFF.md), chỉ dùng phát triển nội bộ.

- Tài liệu mới: dùng cùng bộ layout chữ egui với trình sửa để đo dòng của đoạn văn (kể cả các run khác cỡ/đậm/màu). Ngắt đoạn dài theo dòng, section, khổ/lề thực và số trang; không chèn ngắt trang giả vào dữ liệu. Không cắt grapheme Unicode ở ranh giới trang.
- Một đoạn logic vẫn là một Para; mỗi trang có range ký tự gốc, không tạo đoạn dữ liệu mới. Sửa từng mảnh qua TextEdit, kiểm tra nội dung gốc trước khi áp dụng, ghép riêng vào range và giữ run bên ngoài; chỉ áp dụng sau khi hoàn tất dựng các trang để tránh sửa bằng range cũ. Caret sau sửa được ánh xạ về mảnh mới khi phân trang lại. Undo/Redo bảo toàn model qua lưu.
- Vẫn còn giới hạn: không chọn xuyên trang, Ctrl/Cmd+A chọn mảnh đang sửa; xóa/gộp ở ranh giới, widow/orphan, bố cục Word chính xác, in/PDF giống giao diện và WYSIWYG tệp nhập chưa hoàn chỉnh. Bảng/ảnh/công thức còn nguyên khối. Dòng quá lớn/đo không hợp lệ giữ nguyên editor thay vì bỏ dữ liệu; bảo toàn và thông báo vượt khối. Không tuyên bố phân trang chính xác như Word.
- Test model range, thủ công/section và số; sửa Unicode + run bên ngoài, stale range; GUI click trang thứ hai, chọn/sửa chữ, lưu, Undo/Redo, reopen; XML checker xác minh đúng một paragraph, không ngắt trang giả, chữ Unicode chính xác, B/I và PAGE. Mac VM smoke.
- Chưa phát hành: xem [chuẩn nghiệm thu](RELEASE_GATE.md).
