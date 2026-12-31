# DT Office 2.0 · Rust

Bước đầu tiên tích hợp bộ xử lý Excel của DT Office 1.1.9 vào Rust qua thư viện. Lệnh `dt-sheets` đọc tên và kích thước từng trang tính, đánh dấu trang đang mở bằng dấu sao và ghi rõ trang ẩn. Lệnh chỉ đọc tệp, chưa hỗ trợ chỉnh sửa hay tính lại công thức. Giữ nguyên tệp gốc khi thử nghiệm.

## Chạy tại thư mục gốc của dự án

Cài Rust stable có hỗ trợ Edition 2024. Lần chạy đầu cần tải các thư viện từ crates.io.

```sh
cargo run --locked --manifest-path rust/Cargo.toml -- rust/dt-sheets/tests/data/ha-long.xlsx
cargo test --locked --manifest-path rust/Cargo.toml
cargo test --locked --manifest-path apps/sheets/native/xlsx-engine/Cargo.toml
```

Tệp mẫu có ba trang tính. Trang đang mở là “Tổng hợp” và trang “Ghi chú” được ẩn. Để đọc tệp khác, thay đường dẫn sau `--`.

## Giao diện

Mở [DT-Office.html](prototype/DT-Office.html) sau khi tải về để xem thiết kế tiếng Việt. Bản mẫu chạy độc lập bằng trình duyệt. Phần giao diện native và kết nối với thư viện Rust đang chờ triển khai.

## Phạm vi

Mã ứng dụng 1.1.9 nằm tại `apps/` và `packages/`. Chức năng cập nhật và đóng gói ở đó vẫn dành cho nhánh sản phẩm 1.x. Không dùng chúng để xuất bản bản 2.0. Thư mục `rust/` có Cargo workspace riêng để phát triển 2.0 và dùng lại thư viện `xlsx-sidecar` qua đường dẫn cục bộ.
