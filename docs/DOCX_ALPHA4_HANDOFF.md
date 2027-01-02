# DT Office Rust 2.0 Alpha 4 – bảo toàn DOCX

Nền tảng: Alpha 3 commit c43b452 (kiểm thử app đóng gói trên macOS). Mục tiêu của Alpha 4 là **không làm mất nội dung khi thử chỉnh sửa**, trước khi xây dựng trình soạn thảo WYSIWYG.

## Cơ chế

- `word.rs` là mô hình riêng cho DOCX nhập. Không dùng trình sửa văn bản phẳng của PPTX, không tự phân phối lại chữ giữa các run/đoạn/ô.
- Đọc namespace Word, xác định vị trí byte của từng `w:t`. Sửa từng mảnh chữ trực tiếp ở đúng thẻ; giữ nguyên định dạng của mảnh, bố cục XML, bảng gộp/lồng, ảnh, công thức, chú thích, style, quan hệ, ngắt phần và các thành phần khác. Thêm `xml:space="preserve"` nếu cần. Đoạn phức tạp (trường, tab, nội dung lồng, hình/công thức, tracked changes…) chỉ đọc. Tài liệu có bảo vệ/chữ ký số chỉ sao chép nguyên vẹn.
- Liệt kê phần nội dung, đầu/chân trang qua quan hệ của tài liệu; ghi chú vị trí hàng/ô/cấp bảng. Không cho thêm/xóa đoạn, hàng, cột hoặc sửa cấu trúc tài liệu nhập. Hộp chữ chỉ đọc được giữ nguyên, không dựng.
- DOCX nhập chỉ lưu bằng tên mới, kể cả khi đã lưu lần trước. Chưa sửa thì bản sao bằng từng byte bản gốc; sửa rồi thì lưu vào tệp tạm, phân tích lại XML, so sánh nội dung từng node, đọc lại ZIP và kiểm tra byte cho từng member không sửa, chỉ sau đó mới đồng bộ và chuyển sang tên đích không ghi đè. Nếu lỗi, không tạo tệp đích và giữ trạng thái chưa lưu.
- Giới hạn 64 MiB tệp nén/tổng XML Word đang mở, 32 MiB mỗi XML, 256 MiB giải nén; không hỗ trợ XML khác UTF-8, DTD, ZIP tên trùng. Không thay đổi định dạng ngoài phạm vi sửa chữ an toàn.
- Giao diện phân nhóm 30 đoạn; giữ nguyên thứ tự các phần, chọn phần đầu/chân trang riêng. Chưa có chỉnh sửa chân trang theo trang, đánh số trang, cách dựng lưới, định dạng kiểu Word, Undo xuyên lần lưu, in ấn hoặc khôi phục tự động.

## Kiểm thử

- Bài thử Rust: tệp không sửa giống từng byte; sửa nhiều phần và từng run; không thay đổi phần khác; bảng gộp/lồng, ngắt phần, header/footer, trường PAGE, textbox, tracked changes, khóa tài liệu ký số/bảo vệ, XML không hợp lệ, ZIP trùng tên, lưu sai không tạo tệp, không ghi đè bản sao đã lưu, mở lại và sửa lần nữa; giao diện headless mở ba phần.
- Mẫu độc lập bằng Python zipfile/ElementTree: sửa 11 mảnh chữ ở 3 XML, tên/thứ tự phần ZIP, mọi thành phần khác và các nút/thuộc tính XML không sửa đều giống. Bản mẫu chứa cả ảnh PNG, bảng gộp/lồng, phương trình và ngắt phần.
- Kiểm tra độc lập trên 20 DOCX do python-docx tạo có nhiều đoạn định dạng, bảng gộp/lồng, ảnh, công thức OMML, nhiều section, header/footer trang đầu và từng section: 2.620 mảnh chữ được thay đổi; các phần còn lại giống. python-docx mở lại đủ 20 bản, số bảng, section, ảnh, header/footer đúng. Đây là mẫu tổng hợp, không phải tài liệu riêng hay kiểm tra trực tiếp Microsoft Word.
- CI macOS: bổ sung mở DOCX trước và sau khi sửa bằng app đóng gói, lấy ảnh cửa sổ, RAM/CPU và kiểm tra độc lập như trên. Đối chiếu bố cục trực tiếp với Microsoft Word trên cùng máy vẫn là bước tiếp theo.

## Tiếp theo

Ưu tiên dựng mô hình trang và lưới bảng (gridSpan/vMerge/lồng), giữ dữ liệu gốc không bị chuyển đổi; rồi hỗ trợ thao tác cấu trúc có kiểm chứng, header/footer theo từng section và Undo/Redo. Chỉ mở khóa dần các cấu trúc đã có bài thử hồi quy. Không chuyển tính năng Alpha này vào bản phát hành 1.x.
