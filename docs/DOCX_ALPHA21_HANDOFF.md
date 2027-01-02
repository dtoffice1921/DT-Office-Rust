# DOCX alpha 21 – giãn dòng và khoảng cách đoạn nhập

Tiếp nối [Alpha 20](DOCX_ALPHA20_HANDOFF.md), chỉ dùng phát triển nội bộ.

- Đặt con trỏ trong đoạn nhập đơn giản (bao gồm ô bảng và đầu/chân trang có thể sửa), chọn giãn dòng 1/1,15/1,5/2; chọn khoảng cách trước hoặc sau đoạn 0/3/6/8/12/18/24 pt. Chỉ đổi đúng thuộc tính được chọn: line và lineRule=auto, before hoặc after (twips).
- Ghi nhận tám thuộc tính trực tiếp của w:spacing và vùng byte của **giá trị** trong thẻ rỗng. Kiểm namespace; giữ nguyên dấu nháy, khoảng trắng, thứ tự và toàn bộ thuộc tính không chọn. Thêm thuộc tính thiếu với tiền tố namespace cục bộ chưa được dùng; không ghi đè khai báo cũ. Chèn spacing theo thứ tự pPr trước ind/jc/sectPr; tạo/mở pPr nếu thiếu/rỗng. Khóa thuộc tính lạ/trùng, thẻ không rỗng, đoạn bảo vệ/phức tạp. Khoảng cách tự động hoặc tính theo dòng được giữ nguyên và không cho sửa khoảng cách điểm tương ứng.
- Materialize trước, dùng chung kiểm tra snapshot với căn đoạn; parse lại và so sánh tất cả đoạn, chữ, kiểu, bảng, section và spacing không chọn; kiểm tra lại khi Save. History snapshot hoàn tác xuyên lưu, phối hợp với sửa chữ/phông/căn đoạn. Không ghi đè tệp nguồn.
- Xem trước giãn dòng theo chiều cao glyph thực của phông cài sẵn và khoảng cách điểm trước/sau. Với exact/atLeast hoặc giá trị bất thường, hiển thị có giới hạn để tránh cắt glyph. contextualSpacing và khoảng cách theo dòng/tự động không giả lập. Không tái tạo chính xác bố cục Word.
- Kiểm thử trộn thuộc tính, dấu nháy, namespace strict, prefix trùng khai báo, pPr thiếu/rỗng/có section, chặn thuộc tính phức tạp, undo xuyên nhiều thao tác và đầu trang; GUI sử dụng ba menu thật, kiểm chiều cao dòng tăng, lưu/mở lại và đối chiếu ZIP/XML độc lập.
- Chưa dựng trang Word chính xác, chọn xuyên đoạn/trang hay sửa cấu trúc tệp nhập phức tạp. Không phát hành trước [chuẩn nghiệm thu](RELEASE_GATE.md).
