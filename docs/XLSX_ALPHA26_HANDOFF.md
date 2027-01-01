# Alpha 26 — lưu XLSX nhập bảo toàn gói nguồn

XLSX nhập không còn ghi lại toàn sổ bằng bộ xuất IronCalc. Giữ bản chụp byte nguồn và dữ liệu ô lúc mở, so trạng thái thực sau Undo/Redo. Không đổi thì lưu bản sao đúng từng byte, kể cả khi nguồn đã đổi tên hoặc bị xóa. Không ghi đè nguồn hoặc bản sao trước đó.

- Giá trị số, logic, chuỗi đơn giản và ô trống được sửa qua XML phần trang tính được ánh xạ bằng workbook/relationships. Giữ thuộc tính kiểu ô gốc, phần XML ngoài vùng sửa; thêm ô trong hàng và dimension sẵn có nếu xác định an toàn.
- Xác minh tên/thứ tự, mọi phần ZIP không sửa từng byte, và giá trị ô đã patch. Chuỗi dùng chung đơn giản được kiểm tra, cập nhật count nếu có; không xóa bảng chuỗi gốc.
- Chặn sửa trên sổ có công thức, bộ nhớ đệm biểu đồ bị ảnh hưởng, pivot cache, liên kết ngoài, chữ ký, vùng gộp không phải ô đầu, trang bảo vệ, rich text, kiểu dữ liệu/kiểu ô phức tạp hoặc mở rộng cấu trúc chưa hỗ trợ. Bản gốc luôn giữ nguyên. Các hạn chế này cần tiếp tục hoàn thiện, chưa đủ chuẩn Sheets 1.1.10.
- Kiểm trên XLSX tổng hợp tự tạo có biểu đồ, ảnh, định dạng, ô gộp, trang ẩn; lưu, mở lại, sửa ô bằng giao diện, Undo/Redo xuyên lưu và so XML/ZIP độc lập.
