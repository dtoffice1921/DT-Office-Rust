# Đo thử DT Office alpha 2

Môi trường Linux x86-64, 2 CPU ảo, màn hình Xvfb 1440 × 940, cửa sổ 1220 × 800. Biên dịch bằng Cargo release với thin LTO. Số liệu là một lượt đo mỗi trường hợp trong lúc máy cũng đang biên dịch. Các con số không đại diện cho Windows, macOS hoặc hiệu năng trên máy thật.

| Khi khởi động | Cửa sổ xuất hiện | RSS | RSS cao nhất |
|---|---:|---:|---:|
| Trang chủ | 303 ms | 81,7 MiB | 84,5 MiB |
| ha-long.xlsx | 315 ms | 84,8 MiB | 86,3 MiB |
| 01-simple-english.docx | 285 ms | 82,9 MiB | 84,9 MiB |
| 01_standard_business.pptx | 321 ms | 84,5 MiB | 87,9 MiB |

Thời gian được tính từ khi khởi tạo tiến trình tới khi X11 báo cửa sổ có thể hiển thị. Số đo này không bao gồm xác nhận hoàn tất khung hình cuối. RSS lấy từ VmRSS và VmHWM trong /proc sau khi cửa sổ hiện. Trong ba giây đứng yên ở mỗi trường hợp, tổng số tick CPU chế độ user và kernel của ứng dụng không tăng. Số đo không tính tiến trình máy chủ hiển thị. Cần đo tiếp khi cuộn, nhập tiếng Việt, tính lại bảng lớn và lưu.

Tệp XLSX nằm trong rust/dt-sheets/tests/data. Hai tệp còn lại có trong bộ thử 1.1.9 tại commit 652cb64.
