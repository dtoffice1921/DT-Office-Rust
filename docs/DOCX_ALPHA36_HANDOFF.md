# Alpha 36 — gộp/tách ngang bảng DOCX nhập bảo toàn nội dung

Bản phát triển nội bộ, mục tiêu tối thiểu 1.1.10. Chưa tương đương Word về bố cục hoặc in ấn.

## Thao tác và phạm vi
- Lưới Bảng, chọn hàng và cột bắt đầu ô, nhấn Gộp với ô phải. Hỗ trợ gộp tiếp ô ngang tương thích. Mọi đoạn trong ô trái và phải được giữ nguyên XML, thứ tự, ID, run và kiểu; không nối thành chữ thuần. Ô gộp có tổng độ rộng của các cột và gridSpan thật, tblGrid không đổi.
- Tách ô theo lưới: khôi phục số ô vật lý theo gridSpan, giữ toàn bộ nội dung/đoạn ở ô đầu, mỗi ô mới có đúng một đoạn trống lấy kiểu từ đoạn đầu. Chỉ bản sao đoạn mới bị bỏ ID/chữ. Có thể gõ vào ô mới. Không phân tán chữ tự đoán về các ô ban đầu; Undo mới khôi phục chính xác trạng thái trước gộp.
- Một Undo/Redo xuyên Save As. Chỉ bảng trực tiếp trong thân bài fixed, 1–256 hàng/1–64 cột, kích thước dxa hợp lệ; chọn cột đầu ô. Hai ô gộp phải có thẻ mở/đóng và tcPr giống nhau ngoài tcW/gridSpan (không làm mất shading/border/margin khác nhau). Chặn gộp dọc/nested/field/ảnh/Equation/đối tượng/track changes/namespace bất đồng, chiều rộng lệch. Hàng/cột/resize/xóa trước đây vẫn khóa khi bảng có ô gộp.
- `word.rs` simple_table(horizontal=true) chỉ mở nhánh riêng gộp/tách; ordinary_table giữ điều kiện cũ. horizontal_grid kiểm mỗi span/tcW/lưới; horizontal_cell_props patch đúng width/span theo namespace gốc. edit_table_horizontal kiểm raw XML từng đoạn trước/sau, ánh xạ bảng và section, parse và kiểm lưới kết quả rồi install một History::Part. Không ghi đè tệp gốc.

## Kiểm thử
- 472 Linux: 142 desktop + 4 dt-sheets + 326 sidecar, 0 lỗi; native clipboard có điều kiện, không chạy thật trên Linux không màn hình. Năm test mới gồm gộp/tách/Undo/Redo/mở lại gộp để tách; 3 cột, giữ ID và chỉnh sửa chưa lưu; từ chối ô khác thuộc tính, lưới sai/field/gộp dọc/lồng; namespace alias và Strict mặc định; UI bấm thật gộp/tách, Save As, Undo/Redo và gõ ô mới.
- `packaging/ordinary-horizontal-check.py`: độc lập dựng expected raw XML cho hai bản gộp/tách từ fixture ordinary-table.docx. Chỉ thay tcW, gridSpan, chuyển đoạn từ ô phải và khi tách thêm đúng ô có đoạn trống; tblGrid, mọi paragraph gốc và ZIP member khác nguyên byte. python-docx mở đúng bảng 2x2 với 2 ô logic cùng trỏ ô đã gộp (Đại lượng + Đơn vị); bản tách chữ nằm ô đầu, ô phải trống, hàng còn lại/bảng gộp lồng/HF giữ nguyên. LibreOffice cả ba 1 trang, hình ảnh thể hiện gộp/tách đường viền đúng; chữ hai ô cũ chuyển thành hai đoạn, hàng dưới dịch hợp lý; tổng rộng và nội dung khác giữ nguyên. Không phải Word hoặc Rust WYSIWYG.
- Mac smoke: test UI trên fixture với DT_WORD_HORIZONTAL_SMOKE_DIR, checker, horizontal_merged/ horizontal_split screenshots. CI Alpha36 chờ Alpha34/35; chưa có kết quả Mac/Windows.
- Lệnh: cargo fmt --manifest-path rust/Cargo.toml -p dt-office -p dt-sheets --check; cargo test --locked --manifest-path rust/Cargo.toml --workspace; DT_WORD_HORIZONTAL_SMOKE_DIR=/tmp/horizontal cargo test --locked --manifest-path rust/Cargo.toml --workspace horizontal_merge_split_gui_save -- --nocapture; python3 packaging/ordinary-horizontal-check.py /tmp/horizontal; bash -n packaging/macos-smoke.sh; git diff --check.

## Tiếp theo
Gộp/tách dọc và chữ nhật có kiểm chứng, giữ thứ tự nội dung/ID và cấu trúc vMerge, sau đó chỉnh section và header/footer nhập, dựng layout trang chính xác và in. Không nới lỏng bảo vệ đối tượng. Xem RELEASE_GATE. Cập nhật CLAUDE.md và HANDOFF.md mỗi bản.
