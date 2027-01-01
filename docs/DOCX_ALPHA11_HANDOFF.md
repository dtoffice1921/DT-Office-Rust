# Alpha11 – bảng trong tài liệu mới
- Chọn ô, thanh thao tác bảng xuất hiện với chèn hàng trên/dưới, cột trái/phải, xóa hàng/cột, gộp ô bên phải, tách ô. Undo/Redo dùng lịch sử model, kể cả sau Save.
- Xóa hàng/cột chỉ khi tất cả ô bị xóa không có nội dung; không xóa cột thuộc span hoặc chèn cột cắt ngang span ở hàng khác, yêu cầu tách trước. Giới hạn 20 hàng/12 cột.
- Gộp ngang ghi w:gridSpan thật; mỗi ô nguồn giữ một đoạn (và các run định dạng) bên trong ô gộp. Tách trong phiên composer khôi phục ô nguồn, giữ nội dung đã sửa. Không gộp dọc/resize/bảng lồng; mở lại tệp đã lưu dùng WordDoc copy-only (chưa sửa cấu trúc).
- UI theo nhóm ô ngang, không phải bảng Word WYSIWYG chính xác. Không thay đổi cơ chế bảo toàn XML tệp nhập. Không đủ cổng phát hành.
- Test model bao phủ chỉnh bảng, từ chối xóa có chữ, ngăn span giao nhau, split/undo; test qua click thật trong egui, save/reopen; script XML độc lập kiểm gridSpan, đoạn, số hàng/cột và định dạng. Mac smoke mở composer và tệp mẫu đã lưu.
- Bước sau: gộp dọc giữ toàn bộ nội dung và vMerge thật; tiếp tục header/footer theo section và trang đầu.
