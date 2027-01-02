# Alpha 40 – Đo dòng thực và sửa đoạn DOCX nhập xuyên trang

## Tính năng
Trang giấy trong Docs nhập dùng glyph rows của egui ở khổ giấy vật lý 100%, direct run style, độ rộng giấy/lề và khoảng cách đoạn. Zoom chỉ hiển thị, không dời điểm chia trang. Một đoạn dài thường được chia qua nhiều trang ở ranh giới dòng và grapheme Unicode, không tạo w:br hay p mới. Giữ page break gốc, section/first-page/PAGE, bảng theo hàng và ước lượng khối phức tạp; không bỏ chữ khi khối quá cao.

Có thể đặt con trỏ, gõ/xóa, chọn/định dạng vùng trong từng mảnh trang. Chuyển offset cục bộ về đoạn gốc chính xác, áp dụng một lần sau render, reflow và đưa con trỏ vào mảnh mới. Arrow trái/phải và Backspace/Delete qua mép trang của cùng đoạn di chuyển/xóa một grapheme, không xóa ngắt trang giả. Enter, ngắt mềm hoặc dán nhiều dòng trong mảnh dài hiện từ chối; chế độ Đoạn văn còn đầy đủ thao tác cũ. Undo/Redo qua Save As, nguồn bất biến.

## Mã
- `word_layout.rs`: MeasuredLine/MeasuredParagraph và pages_measured nhận số đo thực từ view, xác minh line ends cover đủ chữ tại grapheme; Item::Fragment chứa paragraph/start/end, trước/sau đoạn chỉ ở đầu/cuối, page number/HF theo section, giới hạn trang và cảnh báo overfull. Các đo sai hoặc khối không hỗ trợ dùng ước lượng cũ. Đo ô bảng thường bằng cùng số đo, chưa cắt hàng.
- `view.rs`: imported_run_job dùng chung cho editor và đo; imported_measure lấy glyph row, canonical 100%, coalesce ranh giới cluster; word_fragment_editor giữ direct styles và mapped selection, kiểm expected/full replacement, deferred edit, reflow focus. Vùng highlight dùng offset global, search bên trong mảnh. Không dùng số đo này làm bằng chứng khớp Word; hiện dùng font cài sẵn, chưa resolve style kế thừa, đối tượng, ngắt mềm/nested table hay in.
- Fixture `packaging/measured-word-fixture.py`: đoạn 72 run, tiếng Việt, chữ ghép và emoji ZWJ, cỡ chữ luân phiên, hai khổ giấy section và PAGE restart 7. Chỉ dữ liệu tổng hợp.

## Kiểm chứng
489 test Linux, 159 desktop + 4 dt-sheets + 326 sidecar, 0 lỗi. Ba test mới: actual glyph narrow/wide, coverage đủ cluster, section B PAGE 7; reject đo cắt cluster và oversized không mất text; thao tác UI thật ở mảnh trang sau gõ "[SỬA]", con trỏ reflow, zoom 0,8 không đổi ranh giới, Undo/Redo xuyên Save, Backspace/Arrow qua seam, chọn ba ký tự rồi gạch dưới đúng vùng, từ chối paste nhiều dòng. Mô hình đo với font test Linux cho 6 trang (5 section A, 1 B); chưa phải Word / font thật.

`packaging/imported-measured-check.py`: tệp xuất byte-identical ngoài đúng một marker trong w:t, 72 nhãn/runs gốc, không sinh break; ZIP/HF/section nguyên. python-docx mở đúng 72 run direct style. LibreOffice độc lập cả hai 6 trang, 72 nhãn đủ, trang cuối section B PAGE 7 pixel-identical; các trang section A reflow tự nhiên do thêm chữ. LO có thể đặt marker ở vị trí trang khác Rust do font/layout chưa đồng nhất. Mac smoke measured_paper.png và checker. CI chờ Alpha38–39.

## Tiếp theo
Resolve style và font kế thừa đọc-only (docDefaults, basedOn, pStyle/rStyle, direct override) và phông có sẵn theo máy; dùng chung đo/render, giữ XML nguyên. Hiển thị đúng đối tượng/Equation/ảnh và bảng, HF spacing, chọn vùng xuyên trang; triển khai PDF/in từ cùng plan với kiểm so sánh Word thật, đừng gọi bản xem trước này là WYSIWYG. Hoàn thiện toàn bộ Sheets/Slides/PDF và gate 1.1.10 sau Docs.
