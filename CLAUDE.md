# CLAUDE.md – hướng dẫn làm việc với DT Office Rust

## Mục tiêu và nguyên tắc
- Phát triển DT Office Rust 2.0 thành bộ Office desktop thực dụng, tối thiểu đáp ứng quy trình của DT Office 1.1.10. Ưu tiên Docs, bảo toàn dữ liệu và độ trung thực khi mở/sửa/lưu/in. Không coi bản alpha hay số lượng test là bằng chứng đủ chức năng.
- Xem [HANDOFF.md](HANDOFF.md) trước khi tiếp tục; đó là trạng thái mới nhất. Xem [RELEASE_GATE.md](docs/RELEASE_GATE.md) để biết tiêu chí nghiệm thu chưa đạt.
- Chỉ có dữ liệu thử tổng hợp và mã được phép công khai trong repo này. Không chép tài liệu riêng, mã riêng, thông tin xác thực hoặc số liệu nội bộ vào kho. Phát triển trên nhánh riêng, không tự ghép main hoặc phát hành bản ổn định.
- Giữ nguyên DT Office 1.x đang cài; app Rust có định danh riêng. Thử tệp sao, không ghi đè dữ liệu gốc. Bản nhập không sửa phải lưu nguyên bytes; nếu sửa, giới hạn XML/ZIP thay đổi đúng thao tác, kiểm tra trước khi ghi atomic. Nếu không hiểu cấu trúc, cảnh báo/hạn chế sửa thay vì phá hỏng tệp.
- Không đánh dấu tính năng là đạt chỉ vì có nút hoặc có UI. Chạy thao tác thực tế: mở → sửa/định dạng → hoàn tác/làm lại → lưu bản sao → mở lại → in/xuất. Với phần phức tạp, kiểm thành phần OOXML, dữ liệu/ngữ nghĩa và bố cục trên Office thực khi có môi trường được phép.

## Bản đồ mã nguồn
- `rust/desktop/src/main.rs`, `view.rs`, `picker.rs`: ứng dụng egui, điều hướng, hộp thoại.
- `composer.rs`: tài liệu mới, phân trang, bảng, đoạn và định dạng; `word.rs`: sửa DOCX nhập theo nguyên tắc bảo toàn cấu trúc; `word_layout.rs`: kế hoạch trang giấy nhập ước lượng, không ghi XML; `ooxml.rs`: xác minh ZIP/XML; `document.rs`: quản lý tài liệu, lưu atomic, undo ranh giới dán toàn DOCX; `doc_clipboard.rs`: snapshot toàn gói, kiểm HTML/nonce/text; `picture.rs`, `equation.rs`: ảnh và OMML.
- `xlsx_preserve.rs`: bản sao XLSX nhập, sửa giá trị/công thức và kiểm cache; `rust/dt-sheets`, `rust/xlsx-engine`: công cụ tính và xử lý workbook.
- `pdf.rs`, `pdf_export.rs`: đọc PDF và xuất nội dung cơ bản (chưa đạt in/xuất đúng bố cục).
- `packaging/macos-smoke.sh`: chạy ứng dụng Mac VM, chụp cửa sổ, kiểm hồi quy. `packaging/*-check.py`: kiểm độc lập dữ liệu tổng hợp.

## Lệnh kiểm thử
Từ thư mục gốc, Rust stable:
```sh
cargo fmt --manifest-path rust/Cargo.toml -p dt-office -p dt-sheets --check
cargo test --locked --manifest-path rust/Cargo.toml --workspace
bash -n packaging/macos-smoke.sh
git diff --check
```
Chạy test mục tiêu bằng `cargo test --locked --manifest-path rust/Cargo.toml --workspace <tên_test> -- --nocapture`. Dùng đúng cây mã đã kiểm thử để chạy CI macOS/Windows/Linux. Kiểm báo cáo/log và bằng chứng giao diện; Mac VM không phải máy vật lý. So hiệu năng với 1.1.10 chỉ khi cùng thiết bị/tệp/thao tác.

## Quy trình cập nhật mỗi bản
1. Đọc HANDOFF và release gate, kiểm tra nhánh/cây mã; chọn lỗi và quy trình ưu tiên.
2. Sửa từng nhóm có thể nghiệm thu, thêm kiểm thử hồi quy, cập nhật version/README/gate; không tạo bản cài để bàn giao nếu chưa đạt gate.
3. Chạy kiểm thử local và CI; ghi rõ số test, lỗi/skip, hệ điều hành và bằng chứng, không đánh đồng kiểm XML với chất lượng bố cục.
4. **Mỗi alpha mới cập nhật cả CLAUDE.md và HANDOFF.md**: cập nhật phần trạng thái ở đây; thêm mục phiên bản vào HANDOFF và link handoff chi tiết. Ghi CI đang chạy là đang chạy; ở lần cập nhật sau ghi kết luận, commit/run và tồn tại thật. Không xóa lịch sử hoặc đánh dấu hoàn thành trước khi CI xác minh.
5. Ghi bước tiếp theo đủ cụ thể để Claude/Codex hoặc người phát triển tiếp tục không phải làm lại. Khi nghiệm thu xong toàn bộ, mới đề xuất bản ổn định.

## Trạng thái tại Alpha 34 (2/1/2027)
- Alpha26 đã qua CI 3 hệ điều hành 433 test; Alpha27 đã qua 437 test Linux, kiểm cache công thức số/logic/chữ giữa các sheet và ZIP bằng Python/openpyxl. CI Alpha27 đã đạt trên macOS, Windows và Linux (437 test) sau lần chạy lại; ảnh Mac VM đã đối chiếu. Alpha28 tách hộp văn bản/AlternateContent khỏi thân bài/bảng và nhân bản toàn bộ DOCX nhập từ snapshot; 440 test Linux đạt, 0 lỗi; Python kiểm ZIP/XML và LibreOffice render 3 trang giữ bố cục ngoài đúng hai dòng sửa. Alpha28 CI 53160461943 đạt 440 test trên macOS, Windows và Linux sau lần chạy lại Mac, đã đối chiếu ảnh Mac VM; Alpha29 thêm view Trang giấy ước lượng nhập DOCX, chỉnh thân bài/ô bảng, hiển thị section/khổ/lề/first-page/PAGE đơn giản; 443 kiểm thử Linux đạt, 0 lỗi (113 desktop, 4 dt-sheets, 326 sidecar); CI Alpha29 53171521609 đạt 443 test trên macOS, Windows và Linux sau lần chạy lại Mac; đã đối chiếu ảnh trang giấy/ô bảng trên Mac VM, commit 203169ddd532787acf240bf7f76e0e7a36396529. Alpha30 thêm Cmd/Ctrl+A/C/V toàn DOCX trong DT Office; 449 Linux test đạt, clipboard mock và ZIP/LibreOffice kiểm độc lập, CI Alpha30 53182651821 đạt 449 test trên cả ba hệ điều hành sau chạy lại Mac; smoke clipboard native HTML/chữ và ảnh bản paste đã kiểm trên Mac VM, commit 7361cf6f81a73a1f7a05bc178600d4fc044b1122. Alpha31 chọn từng phần qua các đoạn thân bài liền nhau, định dạng theo ký tự hoặc cả đoạn và sao chép chữ thuần, một bước Undo/Redo; giữ mọi XML ngoài vùng chọn. 452 kiểm thử Linux đạt, 0 lỗi (122 desktop, 4 dt-sheets, 326 sidecar), Python/LibreOffice kiểm độc lập; CI Alpha31 53193644221 đạt 452 test trên cả ba hệ điều hành, ảnh gạch dưới đúng vùng và clipboard/XLSX đã kiểm trên Mac VM, commit 76fbe72003da434d2722785b0ad96caefa5d6051. Alpha32 thêm cấu trúc bảng DOCX nhập thường: chèn/xóa hàng trống, đổi độ rộng hai cột cố định giữ tổng; kiểm XML/ZIP và thao tác thực. 456 kiểm thử Linux đạt, 0 lỗi (126 desktop, 4 dt-sheets, 326 sidecar), Python/LibreOffice kiểm độc lập; CI Alpha32 53199148118 đạt 456 test trên cả macOS, Windows và Linux ngay lần đầu; ảnh bảng/clipboard/vùng chọn/XLSX đã kiểm Mac VM, commit 4afa4a7466001ab73f2c82dcbd476d48a3189940. Alpha33 thêm chèn/xóa cột trống lưới cố định, giữ tổng và định dạng, remap toàn bộ đoạn trong các hàng, kiểm XML/ZIP độc lập; 460 kiểm thử Linux đạt, 0 lỗi (130 desktop, 4 dt-sheets, 326 sidecar). CI Alpha33 53208206066 đạt 460 test trên cả macOS, Windows và Linux ngay lần đầu; ảnh bảng 3 cột, clipboard và công thức XLSX kiểm Mac VM, commit 1f0ca4a0826e7bbcb60a83bb324c8feec72650de. Alpha34 cho nhập đoạn/ô Word trống còn thiếu w:t khi bấm nút, giữ ID/pPr/run hoặc kiểu dấu đoạn, thêm/xóa hàng/cột trống đơn giản, bảo vệ field/section/gộp tiếp; 464 kiểm thử Linux đạt, 0 lỗi (134 desktop, 4 dt-sheets, 326 sidecar), Python/LibreOffice kiểm độc lập. CI Alpha34 bắt đầu; chưa có kết quả. Chưa kiểm Word thật.
- Việc tiếp theo: hoàn thiện chọn kéo xuyên trang và thao tác vùng phức tạp, rich clipboard từng vùng, xóa hàng/cột có nội dung có xác nhận, gộp/tách bảng nhập, nâng bố cục nhập/in xuất trên tài liệu tổng hợp phức tạp (textbox/AlternateContent, OMML, bảng gộp, section/first-page/PAGE, tệp XML lỗi), sau đó hoàn thiện thao tác chọn/copy/paste toàn văn bản, layout nhập và in/xuất. Xem chi tiết HANDOFF.
