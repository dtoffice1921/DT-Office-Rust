# Alpha 39 – Liên kết đầu/chân, tách part và trang đầu khác của DOCX nhập

## Thao tác
- Các phần / khổ giấy, chọn section, loại đầu/chân và biến thể thường/trang đầu/chẵn. Chỉnh nội dung mở đúng part; nếu cùng phần trước thì sửa chung.
- Trang đầu khác bật/tắt titlePg; dữ liệu đầu/chân trang đầu riêng vẫn giữ, không hiển thị khi tắt. Nếu bật mà chưa có part first tương ứng thì trang đầu có thể trống; tạo part riêng nếu cần.
- Liên kết phần trước: xác nhận dùng nội dung phần trước, giữ part cũ trong ZIP, bỏ đúng một reference. Phần sau đang kế thừa sẽ dùng chung. Không link nếu không có đích phần trước hợp lệ.
- Tách riêng sao chép part đang kế thừa hoặc tạo riêng trống nếu không có; không thay part đã có reference. Mở part mới để sửa độc lập. Hỗ trợ ảnh inline đơn giản, hyperlink, văn bản, PAGE và bảng thường; chưa clone textbox/anchor/shape, revisions, bookmarks/comments/định danh phức tạp hoặc loại relationship ngoài image/hyperlink. Không đổi thiết lập chẵn/lẻ toàn tệp; xem trước chẵn/lẻ còn thiếu.

## Mã và an toàn
- `word_hf.rs`: kiểm sectPr qua anchor gốc và từng reference namespace chính xác, loại và ID duy nhất. Link loại header/footer phải xác định quan hệ gốc và đích hợp lệ, không xóa part/relationship. Clone part cùng thư mục để giữ target tương đối; kiểm đường dẫn và content type, tạo tên part/rId không xung đột, append relationship/Override và reference đúng vị trí. Clone relationships raw của part, dùng chung media/hyperlink hiện có, không truy cập link ngoài. Scan XML Word giới hạn để cấp docPr/cNvPr mới; bỏ ID chỉnh sửa tùy chọn paraId/textId/anchorId/editId chỉ ở bản clone; chặn loại cấu trúc không xác minh được. Giữ toàn bộ XML/ZIP ngoài phạm vi.
- Snapshot lưu tất cả sửa chưa lưu và kiểm model; viết ZIP mới trong bộ nhớ, raw-copy thành phần cũ và so byte từng thành phần, so nội dung mới, mở/kiểm mô hình và references trước khi swap. History::Package giữ bytes/parts/map cũ và đổi qua lại trong Undo/Redo, kể cả sau Save. Giới hạn 16 MiB mỗi snapshot để không mất undo toàn gói; không ghi đè nguồn. Link/titlePg chỉ dùng History::Part.
- `view.rs`: controls chọn section, loại đầu/chân, trạng thái kế thừa, Chỉnh nội dung, Tách/Tạo, checkbox xác nhận trước Link; titlePg thay đổi qua lời gọi model, cập nhật page plan. Không tự sửa khi mở.

## Kiểm chứng
- 486 test Linux (156 desktop, 4 dt-sheets, 326 sidecar), 0 lỗi. Năm test mới: link/toggle giữ part cũ; clone ảnh/hyperlink và sửa header riêng sau chỉnh chưa lưu; tạo/chỉnh footer trang đầu riêng; từ chối bookmark/anchor/đích ảnh sai; UI thật click link, tách, mở part mới, nhập chữ, tắt trang đầu, lưu và Undo/Redo xuyên Save.
- `packaging/hf-linked-fixture.py`: mẫu giả lập 2 trang dùng đầu/chân chung, ảnh inline tự tạo, link example.invalid, PAGE; không tải ngoài.
- `packaging/imported-hf-check.py`: xác minh chỉ patch reference/titlePg/relationship/ContentType và thêm part dự kiến, clone XML chỉ đổi ID hình và chữ đã nhập, nguyên dữ liệu ảnh/relationships/part cũ. python-docx mở lại đúng hai header khác nhau, ảnh/link và part first-page còn nguyên.
- LibreOffice độc lập: mẫu ảnh 2 trang, trang 1 giống từng pixel với snapshot trước tách, trang 2 chỉ khác vùng chữ đầu trang (110,36,177,49 ở 72 dpi); ảnh, hyperlink, số trang giữ. Đề 3 trang, 1/2 pixel-identical; trang 3 dùng đầu trang mới và chân thường PAGE 1 khi tắt first. Chưa Word thật/Rust WYSIWYG. Mac smoke hf_picture, hf_section, hf_paper + checker; CI chờ Alpha37–38.

## Tiếp theo
Bố cục nhập đúng thực tế là ưu tiên tiếp: dùng phông/style direct và inherited, đo đoạn/dòng theo chiều rộng phần, phân trang chính xác, hiển thị inline ảnh/Equation và bảng theo dòng/hàng, trích lộ rõ giới hạn. In/PDF cần chung một layout engine và phương án chia mặt giấy; chưa đủ 1.1.10. Sau đó hoàn thiện tạo/xóa section, chẵn/lẻ, chọn vùng/clipboard, các app khác và in.
