# DOCX alpha 19 – định dạng một phần run nhập

Tiếp nối [Alpha 18](DOCX_ALPHA18_HANDOFF.md), chỉ dùng phát triển nội bộ.

- Bôi đen vùng chữ tùy ý trong một đoạn đơn giản, ô bảng hoặc đầu/chân trang nhập. B/I/U, cỡ và màu tách đúng ranh giới một/hai run khi chọn một phần; giữ nội dung và kiểu chữ phần bên ngoài. Chọn trọn mảnh vẫn có sẵn cho dữ liệu khó tách.
- Chỉ tách physical w:r có đúng một w:t và thuộc tính/children đơn giản nhận diện được. Sao chép byte XML run còn lại, chỉ chia chữ và rPr của phần chọn; chặn history/thuộc tính phức tạp, namespace sai, ký tự grapheme cắt dở, xml:space=default ở biên khoảng trắng. Khi khoảng trắng nội bộ trở thành biên mới, thêm xml:space=preserve nếu cần. Không nhân đôi đối tượng/ID không rõ. Phần vượt 2 MiB hoặc bộ đệm hoàn tác vượt giới hạn không tách; định dạng trọn run vẫn dùng được.
- Materialize các thay đổi trước đó trong RAM, phân tích lại XML, xác minh từng đoạn/nội dung/kiểu ngoài lựa chọn, bảng và section; chỉ khi toàn bộ thành công cập nhật Part. History snapshot hoán đổi Part trước/sau, nên undo/redo xuyên lưu và qua text/format trước/sau splitting giữ đúng baseline. Nếu hoàn tác mọi sửa, lưu bản sao giống byte gốc. Không ghi đè nguồn.
- Kiểm model tách giữa run, xuyên hai run và khoảng trắng, Unicode/structure guard, sửa trước/sau tách, undo toàn bộ byte exact, redo; GUI bôi đen một phần hai run, bấm U, lưu và mở lại; kiểm XML độc lập và Mac VM smoke.
- Chưa chọn xuyên đoạn/trang, chưa chỉnh run phức tạp hay bố cục Word chính xác. Chưa phát hành; xem [chuẩn nghiệm thu](RELEASE_GATE.md).
