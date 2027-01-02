# DT Office Rust 2.0 Alpha 6 – lưới bảng và chỉ mục section DOCX

Bản phát triển nội bộ tiếp nối Alpha 5; không phải bản thay thế DT Office 1.1.9.

- Bổ sung chỉ mục cấu trúc của DOCX nhập: bảng, hàng, ô, gridCol/gridSpan, gridBefore/gridAfter, vMerge, bảng lồng. Giao diện Bảng hiển thị theo lưới logic, mỗi ô sửa từng run chữ an toàn, bảng lồng điều hướng riêng, gộp dọc có dấu hiệu đầu/tiếp. Bố cục xem là gần đúng, chưa render kiểu dáng/chiều cao/hợp nhất theo Word.
- Xem thông tin section: khổ/hướng giấy, lề, điểm kết thúc, loại ngắt, trang đầu khác và đầu/chân trang tham chiếu; điều hướng tới phần header/footer thực qua relationship hợp lệ. Chưa xử lý hoàn chỉnh kế thừa giữa section hoặc bố cục trang thật. Không sửa cấu trúc section.
- Lưu vẫn chỉ sửa byte span chữ; thêm đối chiếu chỉ mục bảng/section trước khi ghi. Mảnh phức tạp được giữ nguyên, không tái tạo XML. Tệp gốc vẫn copy-only. Giới hạn hiển thị mỗi trang lưới, phần còn lại truy cập ở chế độ Đoạn văn.
- Kiểm thử Rust: chỉ mục bảng gộp/lồng và section, edit/save/reopen, undo, ánh xạ đầu/chân trang, nhập chữ qua sự kiện GUI egui vào ô gộp, kiểm dirty flag và Document save. Linux 362 kiểm thử đạt ở đợt đầu; kiểm độc lập 11 node chữ / 3 XML part, các thành phần khác giống nhau; python-docx mở lại ô gộp ngang, bảng lồng, 2 section và header/footer. CI macOS thêm ảnh ca DOCX Bảng; kiểm độc lập XML mẫu và regression tiếp tục dùng fixture tổng hợp.
- Các bước sau: WYSIWYG nhiều trang, định dạng vùng chọn, hình/Equation và thao tác cấu trúc bảng/section với cơ chế bảo toàn; kiểm Microsoft Office thực tế. Xem RELEASE_GATE.md.
