# DOCX alpha 15 – liên kết đầu/chân trang

Tiếp nối [Alpha 14](DOCX_ALPHA14_HANDOFF.md), chỉ dùng phát triển nội bộ.

- Thanh Chèn, chọn phần sau phần đầu: bốn nút liên kết độc lập cho đầu/chân thường và đầu/chân trang đầu. Mỗi nút sáng khi đang liên kết. Bấm lại để bỏ liên kết, tạo bản sao văn bản, định dạng và PAGE của phần nguồn. Khóa nút khi liên kết sẽ bỏ nội dung, định dạng hoặc trường PAGE khác phần trước.
- Liên kết theo thứ tự section trong tài liệu (không theo ID); một chuỗi liên kết dùng chung một phần nguồn. Xem trước ghi rõ phần nguồn. Sửa chữ hoặc định dạng trên header/footer đang liên kết cập nhật nguồn. PAGE xem theo số trang của section đang hiển thị, nút đổi PAGE bị khóa đến khi bỏ liên kết chân trang. Cờ trang đầu khác thuộc từng section, không kích hoạt trang đầu khác ở section nguồn khi sửa variant ẩn.
- DOCX tạo: không ghi reference hay part/relationship trùng cho variant liên kết; Word kế thừa đúng loại từ phần trước. Variant không liên kết có part riêng kể cả khi trống. Chế độ tệp nhập bảo toàn byte/XML và hiển thị liên kết kế thừa, nhảy tới part nguồn. Không sửa cấu trúc section trong tệp nhập.
- Undo/Redo giữ trạng thái và phần nguồn. Khi chia một section đang liên kết, các phần mới vẫn kế thừa đúng nguồn theo thứ tự tài liệu.
- Kiểm thử GUI bấm bốn liên kết, nhập chữ thật, bỏ liên kết, PAGE, định dạng, bảo vệ chữ khác, lưu và mở lại; kiểm XML độc lập; Mac VM smoke. Mọi fixture tổng hợp.
- Chưa có đầu/chân chẵn lẻ trong composer, phân trang theo dòng/rich import, chỉnh section trong DOCX nhập; xem [chuẩn nghiệm thu](RELEASE_GATE.md). Chưa phát hành.
