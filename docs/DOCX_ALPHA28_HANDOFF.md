# Alpha 28 — hộp văn bản, bản sao toàn DOCX và nghiệm thu tài liệu tổng hợp

## Sửa vấn đề
- Trước đây các đoạn w:p bên trong hộp văn bản (kể cả hai biến thể mc:Choice/Fallback), và bảng nằm trong hộp, bị liệt kê như đoạn/bảng thường. Hộp nằm trong ô bảng còn làm đoạn bên trong hộp bị gắn vào ô của bảng thân bài. Giữ XML nhưng sai mô hình hiển thị.
- Phân biệt namespace MC thực; đánh dấu đoạn thuộc drawing/pict/object/txbxContent hoặc AlternateContent là nội dung đối tượng. Hộp và biến thể Choice/Fallback được dán nhãn, chỉ đọc, không trộn với nội dung thân bài, không đưa bảng trong hộp vào lưới bảng thân bài hoặc section giả. Bảo toàn cả hai biến thể.
- Kiểm thuộc tính XML và thực thể ngay cả khi nằm trong đối tượng chưa hiểu. XML bị thiếu thẻ được báo lỗi, không mở để ghi. Save kiểm lại phân loại đoạn/đối tượng và vị trí.
- Lệnh **Nhân bản DOCX** tạo tab độc lập chưa lưu từ *toàn bộ* DOCX nhập đang mở, gồm cả thay đổi chưa lưu. Dùng cùng serializer Save As đã kiểm, không dùng clipboard text hoặc serialize lại bố cục. Bản mới giữ toàn bộ ZIP/XML của snapshot; lịch sử hoàn tác riêng, không ghi đè tệp gốc. Chưa phải Cmd+A/Cmd+C/Cmd+V rich clipboard.
- Xuất PDF chữ cơ bản trước đây có thể bỏ qua hình, hộp hoặc Equation; với DOCX nhập chứa các đối tượng này, từ chối rõ ngay trước hộp thoại và ở đường dẫn xuất. Không tạo PDF thiếu đối tượng. Chưa hỗ trợ in/xuất WYSIWYG.

## Bộ kiểm thử
- `packaging/exam-docx-fixture.py` tạo hai mẫu tổng hợp độc lập, không có tài liệu thật: một DOCX mô phỏng 3 trang với bảng gộp 3 ô, hai biến thể hộp văn bản WPS/VML và bảng trong hộp, một dòng trong ô sau hộp, một dòng thân bài ngay sau bảng; OMML phân số, section2 đầu/chân riêng trang đầu và PAGE restart=1. Twin lỗi bỏ thẻ đóng w:txbxContent.
- Mở qua Document::open; kiểm bảng thân bài đúng 1, 6 đoạn đối tượng tách riêng, không lẫn vào ô hoặc thân bài, giữ hai section, header riêng/PAGE và Equation.
- Kiểm egui thực: chọn/nhập lại dòng thân bài và đầu trang, kiểm focus, Save As, Cmd/Ctrl-Z và redo sau lưu. XML chỉ thay đúng hai chuỗi, mọi thành phần ZIP khác nguyên vẹn; undo byte-identical. Mở lại bản đã chỉnh.
- Test nút toolbar Nhân bản DOCX qua click egui, chỉnh chưa lưu được giữ trong tab mới; lưu bản sao giống bản lưu của nguồn đang mở; chỉnh bản sao không đổi nguồn, XML lỗi không tạo tab, chặn PDF thiếu đối tượng.
- Python `packaging/exam-docx-check.py` kiểm độc lập XML/ZIP/undo. Mac smoke dự kiến mở bản đã lưu ở lưới bảng và tab nhân bản. 440 kiểm thử Linux đạt (110 desktop, 4 dt-sheets, 326 sidecar), 0 lỗi; fmt, bash -n và git diff --check đạt. Python-docx mở lại; `packaging/exam-layout-check.py` dùng LibreOffice + Poppler render nguồn/bản lưu đều 3 trang, ngoài hai dòng sửa text giống hệt; ảnh trang 1 giống từng pixel, vùng khác biệt trang 2 (220,241,343,252) và trang 3 (223,36,269,48) ở 72 dpi. Đây là bằng chứng render độc lập trên fixture, không phải Rust render hoặc Word thật. CI Alpha28 chưa chạy; Word thật và in thực chưa được kiểm; bố cục vẫn chưa WYSIWYG trong Rust.

## Tồn tại và bước tiếp
- Đối tượng chỉ là vùng xem/giữ nguyên, chưa chỉnh hình/hộp hoặc Equation nhập. Cả Choice/Fallback hiện được dán nhãn như các biến thể XML, chưa chọn nhánh dựng đúng như Word.
- Tiếp tục chọn xuyên đoạn, rich clipboard, trang giấy nhập đúng kích thước và section/HF, table layout và chỉnh đối tượng. Phải hoàn thiện in/PDF chính xác trước phát hành.
