# Alpha 37 — gộp/tách dọc và vùng chữ nhật của bảng DOCX nhập

Bản phát triển nội bộ, chưa thay thế 1.1.10. Gộp/tách thật trong XML Word, chưa hiển thị bố cục Word chính xác hoặc in.

## Thao tác
- Lưới Bảng: chọn hàng và cột bắt đầu ô, số hàng/cột (ít nhất 2 hàng, tối đa 256 ô lưới). Nhấn Gộp vùng dọc/chữ nhật. Vùng phải trọn các ô (có thể gồm ô ngang đã gộp nếu biên khớp); không gộp chồng vMerge. Tất cả đoạn gốc theo thứ tự hàng/cột di chuyển nguyên XML vào ô đầu. Mỗi hàng có gridSpan đúng độ rộng, vMerge restart hoặc continue; hàng tiếp nối có đúng một đoạn trống sao kiểu mẫu, không sao ID.
- Tách vùng gộp từ ô restart: kiểm toàn chuỗi vMerge cùng cột/span; xóa các marker, phục hồi từng ô vật lý, giữ mọi đoạn ở ô đầu mỗi hàng, các ô mới trống có kiểu. Nếu file nhập có dữ liệu ẩn trong ô tiếp nối, không xóa mà giữ nguyên khi tách. Không tự suy đoán lại vị trí cũ; Undo mới trả đúng bố cục và chữ trước gộp. Ô tiếp nối dọc chỉ đọc, bao gồm văn bản trong bảng lồng của ô nối.
- Một Undo/Redo xuyên Save As; không ghi đè tệp nguồn. Chỉ direct body fixed grid, dxa và span đúng, ô gộp tương thích raw tcPr trừ width/span/vMerge, thẻ mở/đóng và toàn scope namespace giống nhau. Chặn field, đối tượng, ngắt, tracked changes, lưới lệch, gộp chồng, nested, thuộc tính khác nhau; không cho các thao tác legacy hàng/cột/gộp ngang làm hỏng vùng dọc.

## Mã
- word.rs: Paragraph.merge_continuation, editable khóa ô nối; structured_table/table_grid nhánh riêng vertical, xác minh vMerge restart/continue và chain đúng ranh giới, legacy ordinary/horizontal vẫn giữ guard. merged_cell_props chỉ patch tcW/gridSpan/vMerge, namespace thật. edit_table_rectangle tạo patch cho vùng chính xác, kiểm toàn bộ XML đoạn gốc và thứ tự, bijective ledger remap paragraph IDs/table/section, chỉ thêm clone trống; parse và validate lưới lại trước install History::Part.
- view.rs: chọn kích thước vùng gộp và nút Tách vùng gộp, vẫn đánh dấu hàng tiếp nối thay vì dựng WYSIWYG dọc.

## Kiểm thử
- 477 bài Linux, 147 desktop + 4 dt-sheets + 326 sidecar, 0 lỗi. Native clipboard có điều kiện không chạy thật trong Linux headless. Năm test mới: 2×1 dọc, 2×2 rectangle, ID và dirty trước thao tác, tách sau reopen, từ chối vùng lệch và thuộc tính/field/nested, tách file có chữ trong ô nối (khóa khi còn gộp, giữ nguyên chữ), vùng ngang aligned, namespace Strict mặc định và p rỗng, UI click thực gộp/tách/lưu/Undo/Redo và gõ ô tách.
- packaging/ordinary-rectangle-check.py tạo expected XML độc lập cho vertical-merged, rectangle-merged, rectangle-split; chỉ sửa đúng vùng, tất cả đoạn gốc còn đúng một lần, mọi ZIP member khác nguyên byte. python-docx mở lại đúng Đại lượng/Quãng đường vs Đơn vị/m (dọc); 4 đoạn ô đầu (chữ nhật); tách giữ cả bốn đoạn tại ô đầu, ô kia trống; HF và bảng gộp/lồng khác nguyên vẹn. LibreOffice cả bốn tệp 1 trang, gộp dọc và chữ nhật hiển thị đúng đường viền/nội dung, tách đúng lưới, phần sau dịch phù hợp. Không phải kiểm Word thật.
- Mac smoke chạy cùng UI test/chương trình kiểm, ảnh vertical_merged, rectangle_merged, rectangle_split. CI Alpha37 chờ Alpha35/36.
- Lệnh fmt, cargo test --locked --manifest-path rust/Cargo.toml --workspace, DT_WORD_RECTANGLE_SMOKE_DIR=/tmp/rectangle cargo test --locked --manifest-path rust/Cargo.toml --workspace rectangle_merge_split_gui_save -- --nocapture, python3 packaging/ordinary-rectangle-check.py /tmp/rectangle, bash -n packaging/macos-smoke.sh, git diff --check.

## Tiếp theo
Ưu tiên section/header/footer của tệp nhập: chỉnh an toàn khổ giấy, hướng, lề, PAGE và liên kết đầu/chân trang theo từng section; sau đó bố cục trang chính xác và in. Không coi các test trên cấu trúc XML là nghiệm thu WYSIWYG. Cập nhật hai tệp CLAUDE.md/HANDOFF.md mỗi bản.
