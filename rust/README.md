# Phát triển DT Office

Các lệnh dưới đây chạy tại thư mục gốc của repository.

- `rust/desktop` chứa ứng dụng native, hộp chọn tệp và trình đọc ghi Office. Chỉ các ô bảng tính trong vùng nhìn thấy được vẽ. Thư viện IronCalc vẫn nạp dữ liệu sổ tính vào bộ nhớ.
- `rust/dt-sheets` cung cấp lệnh xem thông tin XLSX ở chế độ chỉ đọc.
- `rust/xlsx-engine` là thư viện và công cụ xử lý XLSX được giữ từ 1.1.9. Lệnh dt-sheets dùng thư viện này. Bản desktop gọi IronCalc trực tiếp và không cần chạy tiến trình phụ.

## Kiểm thử

```sh
cargo fmt --manifest-path rust/Cargo.toml -p dt-office -p dt-sheets --check
cargo test --locked --workspace --manifest-path rust/Cargo.toml
cargo run --locked --manifest-path rust/Cargo.toml -p dt-sheets -- rust/dt-sheets/tests/data/ha-long.xlsx
```

Tệp ví dụ có ba trang tính, trong đó “Ghi chú” được ẩn. Trong giao diện, mở “Ngân sách”, chọn ô B2 và đổi 2 thành 3. Ô tổng D6 phải chuyển từ 53000000 sang 61000000. Kiểm tra Hoàn tác, Làm lại rồi lưu một bản sao và mở lại để đối chiếu.

## Đóng gói

```sh
cargo build --release --locked --manifest-path rust/Cargo.toml -p dt-office
bash packaging/package.sh
```

Cần Python 3 để thu thập thông báo bản quyền. Windows dùng Git Bash. Kết quả nằm trong thư mục dist. Trên Mac, gói .app dùng chữ ký ad hoc cho kiểm thử nội bộ và chưa được Apple công chứng. Trên Windows, ứng dụng chưa có chữ ký phát hành.
