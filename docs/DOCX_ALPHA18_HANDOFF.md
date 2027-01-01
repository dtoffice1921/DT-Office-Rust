# DOCX alpha 18 – định dạng trực tiếp tệp nhập

Tiếp nối [Alpha 17](DOCX_ALPHA17_HANDOFF.md), chỉ dùng phát triển nội bộ.

- Thanh định dạng trực tiếp B/I/U, cỡ (8–72 pt) và màu chữ: bôi đen trọn một/nhiều mảnh chữ liên tiếp trong một đoạn, ô bảng hoặc đầu/chân trang có thể sửa. Nếu chọn một phần mảnh, các nút định dạng bị khóa; nút Chọn trọn mảnh cho phép mở rộng vùng chọn rõ ràng, không tự đổi nội dung. Chưa tách một phần run hoặc chọn xuyên đoạn/trang.
- Chỉ định dạng physical w:r có đúng một w:t, không thêm/đổi run khác. Ghi patch chính xác vào rPr: thêm vào rPr còn thiếu hoặc tự đóng, hoặc chỉ thay property trực tiếp đơn giản được chọn. Chặn property có nhiều thẻ, thuộc tính phụ, namespace sai hay nội dung phức tạp. Tạo property trong đúng namespace Word strict/transitional; giữ thứ tự property gốc và đặt property mới trước phần tử kế tiếp theo thứ tự thường dùng. Không xóa các tính chất chưa hỗ trợ hay XML khác. Size hiện sửa w:sz, không tự sửa w:szCs.
- Ghi explicit off (0/none) khi bỏ B/I/U kể cả khi chưa có property; khi khôi phục một property vốn explicit thì giữ nguyên byte gốc. DirectStyle preview cập nhật ngay; chưa giải style kế thừa, phông hay định dạng Word hoàn chỉnh. Source giữ nguyên, lưu bản sao. Text và format history chung, hoàn tác/làm lại sau Save; reparse kiểm chứng từng run/style và cấu trúc trước ghi.
- Test model nhiều run, no-op byte exact, XML namespace strict/default, rPr thiếu/tự đóng, định dạng + sửa chữ, từ chối partial/multi-w:t/property phức tạp, undo/redo. GUI chọn rồi bấm B/U, lưu, mở lại, size/color và table/HF. Kiểm XML độc lập và Mac VM smoke.
- Chưa phát hành: xem [chuẩn nghiệm thu](RELEASE_GATE.md).
