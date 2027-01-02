# Alpha 29 — Trang giấy cho DOCX nhập (ước lượng)

## Thao tác mới
- Nút **Trang giấy (ước lượng)** trong Docs nhập; chuyển về Đoạn văn/Bảng bất cứ lúc nào. Hiển thị giấy theo khổ/lề có trong section (dùng hình học mặc định/an toàn nếu không xác định), cuộn trong nhóm 8 trang.
- `word_layout.rs` dựng kế hoạch hiển thị thuần đọc từ đoạn thân bài, lưới bảng gốc, section và ngắt trang/pageBreakBefore thật. Bảng giữ thứ tự so với các đoạn; hàng/cell có thể sửa qua editor bảo toàn XML hiện có. Bảng lồng mở lưới riêng; hộp/ảnh/Equation chỉ đánh dấu giữ nguyên, không giả lập bố cục chính xác.
- Header/footer hiển thị theo section, first-page hoặc default và liên kết phần trước. Nút sửa mở đúng phần. Số trang xem trước nối hoặc khởi đầu theo pgNumType; field PAGE đơn giản hiển thị số ước lượng trong preview, không sửa kết quả cache gốc. Chưa hiển thị đúng chẵn/lẻ và field phức tạp.
- Sửa đoạn/ô bảng ngay trên trang, dùng cùng logic chọn, định dạng, Enter/Shift+Enter, hoàn tác nếu cấu trúc đơn giản. Tìm tiếp nhảy tới trang/đoạn; nếu là đối tượng/đoạn lồng không dựng trong trang thì về chế độ Đoạn văn. Không lưu thêm ngắt trang ước lượng, không ghi lại bố cục.
- Khối quá cao được hiển thị đầy đủ (giấy kéo dài), không cắt chữ. Tài liệu >10.000 đoạn, >400 bảng hoặc >2.000 trang ước lượng chuyển về chế độ Đoạn văn/Bảng; chưa có phân trang dòng xuyên trang cho DOCX nhập.

## Kiểm thử
- Bộ đề Vật lí mô phỏng Alpha28: kiểm kế hoạch 3 trang, bảng 3 hàng nằm đúng giữa đoạn, 2 section, trang đầu riêng và số trang 1,2,1; đối tượng không trộn vào thân bài. Kiểm đoạn dài vượt trang không ghi ngắt giả.
- Test UI thực nút Trang giấy, sửa thân bài và ô bảng, focus, Save As, mở lại; chỉ đúng hai w:t trong word/document.xml đổi, mọi bytes còn lại của các phần ZIP giữ nguyên. Kiểm bản không sửa byte-identical.
- 443 kiểm thử Linux đạt, 0 lỗi (113 desktop, 4 dt-sheets, 326 sidecar), fmt/bash-n/git diff check. Python `exam-paper-check.py` kiểm độc lập bản test thực do UI lưu. LibreOffice độc lập đọc nguồn và bản lưu đều 3 trang: chỉ hai dòng sửa khác trong text, ảnh 72 dpi trang 1/3 giống từng pixel, vùng khác biệt trang 2 (70,185,343,252). Không phải bằng chứng render Rust hoặc Word thật. Mac smoke mở chính bản đó và thêm ảnh exam_paper, vẫn giữ hồi quy Alpha28/Sheets/Docs. CI Alpha29 chờ Alpha28, chưa được xác minh khi viết.

## Giới hạn
Đây là view chỉnh sửa gần trang giấy, không phải render WYSIWYG Word. Đo chiều cao dòng/khối gần đúng; chưa tái tạo style kế thừa, bảng gộp dọc/nested tại đúng tọa độ, hình/Equation/textbox, section liên tục, số trang chẵn/lẻ, chọn qua đoạn/trang, rich clipboard hoặc in/PDF. Ưu tiên tiếp theo: vùng chọn/chỉnh sửa liên đoạn và clipboard giàu định dạng, sau đó render bố cục và in/xuất đúng. Không phát hành ứng viên ổn định trước chuẩn nghiệm thu.
