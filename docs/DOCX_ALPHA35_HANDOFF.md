# Alpha 35 — xóa hàng/cột có nội dung sau xác nhận

Đây là bản phát triển nội bộ, không thay thế DT Office 1.1.10. Phạm vi bảng Word nhập đơn giản, lưu bản sao bảo toàn gói OOXML. Không tuyên bố tính năng bố cục hay in đạt.

## Thao tác
1. Mở bản DOCX thử, chọn lưới Bảng thường. Chọn số hàng hoặc cột.
2. Nút Xóa hàng trống / Xóa cột trống vẫn từ chối nếu có chữ hoặc ID. Nút Xóa hàng… / Xóa cột… chuẩn bị riêng thao tác đã kiểm, hiển thị đích, số ô có dữ liệu (kể cả khoảng trắng) và tối đa bốn đoạn trích, mỗi đoạn tối đa 60 ký tự.
3. Bấm Hủy xóa hoặc Esc để bỏ. Đổi vùng/bảng/part/tab, edit kể cả phần khác, Undo/Redo hủy xác nhận; không áp dụng kế hoạch cũ. Bấm Xác nhận xóa chỉ ghi thay đổi vào model nếu đúng đích và XML hiện tại khớp bản đã kiểm. Một bước Undo/Redo, kể cả sau Save As. Tệp nguồn không đổi.

## Mã và giới hạn
- `word.rs`: TableDeletePlan chứa part, table, target, snapshot XML hiện hành (tối đa SPLIT_PART_LIMIT), Part kết quả đã parse/kiểm (SNAPSHOT_LIMIT), số ô/trích chữ. Build row/column thuần tách khỏi install; cờ allow_content chỉ dùng khi chuẩn bị xác nhận. Commit lấy plan một lần, kiểm đúng toàn bộ XML/đích, cài một History::Part. Không dùng hash yếu hay thay toàn bảng.
- Giữ whitelist row_template_safe, kiểm ordinary_table, không xóa định danh w14 hoặc thuộc tính lạ, field, đối tượng, ngắt, theo dõi thay đổi, bảng merged/nested. Không xóa hàng/cột cuối. Cột chỉ fixed grid, độ rộng dxa mỗi ô phải khớp; bù vào cột cạnh, tổng không đổi. Kiểm remap mọi đoạn/section/bảng; dữ liệu ngoài phạm vi nguyên XML.
- `view.rs` nút xác nhận trong lưới; `main.rs` hủy khi tab không active. Chuẩn bị không làm dirty. Xử lý lỗi trước khi install. Chưa xóa cấu trúc phức tạp, chưa gộp/tách bảng nhập, chưa WYSIWYG.
- Không có tài liệu thật trong kiểm thử; fixture ordinary-table.docx do dự án tự tạo.

## Kiểm thử
- 467 Linux: 137 desktop + 4 dt-sheets + 326 xlsx-sidecar, 0 lỗi; test clipboard native điều kiện không chạy thực ở Linux không màn hình. Ba test mới: sai đích/hủy/stale sau edit/Undo/Redo, từ chối ID/field/lưới sai, click UI thật xóa hàng và cột (hủy, chuyển view, xác nhận), Save As, Undo/Redo đúng byte và nguồn giữ nguyên.
- `packaging/ordinary-delete-check.py`: độc lập dựng expected XML thô chỉ xóa hàng/cột được xác nhận, cột bù 2592+3168 thành 5760 twip; ZIP member còn lại byte-identical. python-docx mở lại 1×2 (Quãng đường / m) và 2×1 (Đơn vị / m); bảng gộp/lồng, đầu/chân trang giữ nguyên. LibreOffice xuất mỗi tệp 1 trang, đối chiếu chữ và ảnh: row xóa hai ô tiêu đề và dịch phần sau lên đúng một hàng; column xóa đúng cột đầu, giữ tổng rộng bảng và phần còn lại. Đây không phải kiểm Word thật hay Rust WYSIWYG.
- Mac smoke: chạy cùng test UI và checker trên fixture, chụp table_delete_preview, row_deleted, column_deleted. CI Alpha35 chờ Alpha33/34; chưa có kết quả Mac/Windows.
- Lệnh:
  `cargo fmt --manifest-path rust/Cargo.toml -p dt-office -p dt-sheets --check`
  `cargo test --locked --manifest-path rust/Cargo.toml --workspace`
  `DT_WORD_DELETE_SMOKE_DIR=/tmp/delete cargo test --locked --manifest-path rust/Cargo.toml --workspace confirmed_table_deletion_gui_save -- --nocapture`
  `python3 packaging/ordinary-delete-check.py /tmp/delete`
  `bash -n packaging/macos-smoke.sh`
  `git diff --check`

## Tiếp theo
Ưu tiên gộp/tách ô nhập bảo toàn toàn bộ đoạn và định dạng (không tự bỏ ID/đối tượng), sau đó bảng phức tạp an toàn, header/footer/section, chọn và clipboard và dựng bố cục/in. Xem RELEASE_GATE.md. Cập nhật CLAUDE.md và HANDOFF.md mỗi alpha, ghi đúng kết quả CI.
