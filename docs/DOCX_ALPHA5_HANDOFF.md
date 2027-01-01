# DT Office Rust 2.0 Alpha 5 – Native dialog và Docs ribbon

Nền tảng: Alpha 4 commit 2af9bdb. Phản hồi thử trên macOS: hộp chọn tệp tự dựng không thuận tiện như Finder; Docs mới thiếu thanh công cụ. Bản này xử lý trực tiếp hai việc đó mà không bỏ cơ chế lưu bảo toàn của Alpha 4.

## Thay đổi

- macOS và Windows sử dụng RFD 0.18 (hộp thoại mở/lưu của hệ điều hành), Linux giữ hộp thoại tích hợp. Hủy hộp thoại không đổi tài liệu. Bộ lọc định dạng được cung cấp và chỉ bổ sung phần mở rộng khi thiếu; Document vẫn kiểm tra loại tập tin, không ghi đè DOCX nhập hay PDF xuất. Không thêm quyền truy cập hệ thống hoặc yêu cầu tắt bảo mật.
- Docs tạo mới dùng mô hình soạn thảo riêng `composer.rs` và thanh chức năng Trang đầu/Chèn/Bố trí. Chọn phông, cỡ, đậm/nghiêng/gạch dưới, màu, căn trái/giữa/phải/đều, giãn dòng; chèn và xóa đoạn/bảng có thể hoàn tác; bảng có ô riêng, đầu/chân trang, số trang tự động PAGE, khổ A4/A5/Letter, dọc/ngang và lề. Các thuộc tính được ghi thật vào tệp DOCX mới, không chỉ thay đổi hình thức màn hình.
- Định dạng hiện áp dụng trên cả đoạn/ô được chọn; phông thực tế được lưu đúng tên nhưng giao diện xem trước dùng font cài sẵn. Căn đều và ngắt trang thực do Word xử lý, không khẳng định bản xem alpha là bố cục Word.
- Docs nhập giữ nguyên mô hình an toàn Alpha 4, không chuyển đổi thành mô hình tài liệu mới. Bổ sung tìm tiếp qua các phần, thay thế literal chỉ trong từng mảnh chữ chỉnh sửa được (không qua run/ô/đoạn/field), hoàn tác/làm lại và lịch sử qua lần lưu trong phiên mở tài liệu. Tài liệu mới khi mở lại từ đĩa cũng ở chế độ an toàn. Chưa có sửa định dạng theo vùng chọn, thao tác cấu trúc tệp nhập, in, chèn ảnh hoặc công thức vào tài liệu mới, tự phục hồi.
- Lịch sử Undo có giới hạn bộ nhớ; không lưu lịch sử vào DOCX. Mọi thay đổi ở Docs gốc vẫn chỉ lưu bản sao mới và kiểm tra các thành phần ZIP/XML trước commit file.

## Kiểm thử

- Bộ Rust test kiểm tra tạo, lưu qua Document, các thuộc tính định dạng, bảng 2×3, hướng giấy/lề, header/footer, PAGE, mở lại bằng WordDoc; kiểm tra undo qua save và thử phần Trang đầu, Chèn, Bố trí trong egui headless; thay thế không vượt qua run và không sửa trường được bảo vệ. Bộ kiểm tra độc lập bằng Python chuẩn xác nhận XML; python-docx mở lại mẫu và xác nhận font Arial 18, đậm/nghiêng/gạch dưới, căn giữa, giãn dòng 1,5, bảng 2×3, đầu/chân trang và lề hẹp.
- CI macOS chạy gói .app, mở DOCX trước/sau sửa Alpha 4, mở Docs mới có ribbon, mở hộp thoại native mở/lưu và ghi ảnh CI, xác minh độc lập DOCX mới. Kiểm thử hộp thoại này không tự chọn tập tin; lựa chọn và hủy bằng thao tác thực tế cần kiểm tra tiếp trên MacBook.
