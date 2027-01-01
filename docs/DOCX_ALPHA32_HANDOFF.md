# DOCX Alpha 32 — sửa cấu trúc bảng nhập thường

## Thao tác và giới hạn
Vào **Bảng** trong DOCX nhập, chọn số hàng, Chèn trên/dưới tạo một hàng trống có định dạng như hàng mẫu; xóa hàng trống chỉ tác động hàng trống không có định danh. Chọn cột, −/+ 0,5 cm (280 twip) đổi tổng độ rộng hai cột liền nhau, lấy/bù cột phải hoặc cột trái nếu ở cuối, giữ tổng kích thước bảng. Lưu bản sao, hoàn tác/làm lại từng thao tác, kể cả sau Save.

Bảng chữ nhật thân bài trực tiếp, 1–256 hàng, 1–64 cột, ô có đoạn sửa đơn giản. Chặn bảng gộp/lồng/lệch lưới, field/đối tượng/ngắt, thay đổi có track revisions; clone theo danh sách thuộc tính thông thường, không nhân đôi paragraph ID/text ID, giữ nguyên ID ở hàng gốc. Chỉ xóa hàng hoàn toàn trống không có ID, chưa xóa hàng có dữ liệu, thêm/xóa cột, gộp/tách bảng nhập. Đổi rộng chỉ trên bảng fixed với gridCol và mọi tcW dxa khớp, giữ tổng, tối thiểu 240 twip. Chưa phải kéo resize trực tiếp hoặc WYSIWYG Word.

## Mã nguồn và an toàn
- `word.rs`: lấy phần XML hiện đã patch (kể cả chỉnh chưa lưu), tái phân tích kiểm giống nội dung; dùng roxmltree xác định bảng bằng anchor vật lý của đoạn đầu, namespace, hàng/ô trực tiếp, không dùng index parser thứ hai một cách mù quáng. Row insertion clone đúng chuỗi XML mẫu và bỏ nội dung từng w:t, bỏ hai ID thuộc w14:paraId/textId chỉ trong bản sao mới. Row deletion chỉ xóa nguyên range hàng trống được kiểm. Width patch chỉ thay số w:w chính xác trên grid và từng cell của hai cột; không đổi tổng.
- Reparse phần XML đích, kiểm số đoạn, remap chỉ số đoạn trong toàn bộ bảng và section, style, dữ liệu các đoạn có sẵn; row mới phải trống và style giữ nguyên. Resize giữ toàn bộ đoạn/sections và mọi metadata ngoài grid. Cài một History::Part sau mọi kiểm chứng, Undo/Redo giữ lịch sử trước đó; khi lỗi không thay part hay history.
- `view.rs`: chọn hàng/cột và nút thao tác thật; bảo vệ bảng phức tạp, hiển thị độ rộng gần đúng, cập nhật nhóm hàng, đặt lại focus khi chỉ số đoạn đổi.
- `ordinary-table-fixture.py` tạo tài liệu tổng hợp: bảng fixed 2×2 có chữ đậm, màu và nền, bảng gộp/lồng khác, đoạn trước/sau, header/footer. `ordinary-table-check.py` độc lập kiểm byte XML ngoài đúng row thêm, text nhập, grid/cell width; mọi ZIP member khác nguyên vẹn. Mac smoke gọi thao tác UI và checker, chụp ordinary_table.png.
- Kiểm thêm tệp đề Vật lí tổng hợp có bảng gộp, AlternateContent, OMML, section: từ chối đổi cấu trúc, lưu nguyên bytes, không phá đối tượng.

## Kiểm thử
**456 kiểm thử Linux đạt, 0 lỗi** (126 desktop, 4 dt-sheets, 326 sidecar; native clipboard điều kiện chưa chạy trên Linux không màn hình). Bốn test mới: chèn/xóa hàng, resize, từ chối bảng gộp/lồng và định danh không nhân đôi, lưới không khớp, Undo/Redo giữ chỉnh sửa chưa lưu; thao tác UI chèn, xóa hàng trống, hoàn tác, đổi rộng, gõ “Thời gian”, Save As và Undo/Redo. Python độc lập xác nhận XML chỉ đổi hàng mới và độ rộng từ 2592/3168 sang 2872/2888 twip; mọi ZIP member khác, bảng gộp/lồng và các đoạn ngoài bảng nguyên byte. python-docx mở lại đúng 3×2, header/footer nguyên. LibreOffice trước/sau 1 trang, text chỉ thêm “Thời gian”, ảnh kiểm thấy bảng thêm hàng và đổi ranh giới cột, tổng rộng giữ nguyên; phần sau dịch xuống đúng hàng mới. Đây không phải Word hay Rust WYSIWYG. fmt, bash -n, git diff đạt

## Tiếp theo
Ưu tiên mở rộng bảng nhập (thêm/xóa cột, xóa hàng có dữ liệu có xác nhận, ô rỗng Word thông thường, gộp/tách giữ dữ liệu, bảng lồng), rồi thao tác đầu/chân/section, chọn kéo và clipboard giàu định dạng, bố cục thật, in/PDF và các module Sheets/Slides/PDF. Chưa đạt chuẩn bàn giao 1.1.10.
