# DT Office Rust 2.0 alpha 3 – PDF

Nền tảng: commit alpha 2 `db49a08`. Bản này tiếp tục desktop native Rust, không nhập lại Electron hoặc kho nguồn riêng.

## Thay đổi
- Hayro 0.10: mở PDF chỉ đọc từ hộp chọn tệp, thả tệp hoặc dòng lệnh. Đổi trang và thu phóng; đọc/dựng trang trong worker, chỉ tải texture của trang hiện tại; bỏ texture của tab không hoạt động. Cạnh raster tối đa 1.800 px; tệp đầu vào tối đa 64 MiB.
- Krilla 0.8: xuất PDF nội dung cơ bản DOCX, XLSX, PPTX và tệp chữ. Nhúng Open Sans dạng văn bản với ánh xạ Unicode; ngắt dòng theo cụm ký tự, chia trang văn bản, trang chiếu, hàng và cột. Bảng xuất giá trị đã tính của trang tính hiển thị.
- Xuất tệp mới nguyên tử, không ghi đè và không đổi đường dẫn hay trạng thái lưu tài liệu gốc.
- Thông báo giấy phép gói binary bao gồm tài nguyên font/CMap/ICC lồng trong các crate PDF.

## Kiểm thử Linux
- 344 bài kiểm thử workspace thành công, gồm 14 bài desktop. Kiểm tra worker, chuyển trang bằng egui headless, tệp hỏng, giới hạn raster, phân trang, chống ghi đè.
- Xuất từ ba tệp Office mẫu đã lưu rồi mở lại. Poppler (`pdftotext`, `pdffonts`) đọc đúng "Trường học Việt Nam – Vật lí nhiệt"; XLSX giữ giá trị công thức 13; PPTX giữ hai trang. Phông được nhúng, subset và có ánh xạ Unicode.
- Native window thực tế và đo RAM/CPU toàn ứng dụng cần môi trường X11/Wayland hoặc macOS/Windows có phiên đồ họa. Kiểm thử egui headless không thay thế kiểm tra cửa sổ thật.
- CI macOS/Windows của alpha 2 đã xanh; alpha 3 phải kiểm tra độc lập.

## Chưa hoàn thiện
PDF chỉ đọc dạng raster, chưa tìm kiếm/chọn chữ ngay trong trình đọc, chưa sửa/ghi chú PDF hay nhập mật khẩu. PDF xuất từ mô hình chữ/bảng alpha chưa dựng bố cục Office chính xác (ảnh, biểu đồ, style, pagination phức tạp). Cần kiểm tra thực tế tệp lớn; tối ưu thêm nếu cần. Xuất nội dung vẫn chạy đồng bộ như luồng lưu alpha 2.

Bước sau: CI ba hệ điều hành, mở mẫu PDF nhiều trang trên macOS, đo RAM/CPU và dung lượng bản release, sau đó tiếp tục xây dựng mô hình layout và in ấn.
