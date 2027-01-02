# DT Office Rust

DT Office 2.0 alpha 37 (phát triển nội bộ) là ứng dụng desktop viết bằng Rust. Giao diện tiếng Việt chạy bằng egui và OpenGL qua eframe. Ứng dụng mở tệp trên máy, không khởi động Electron, Node.js hay WebView.

![Trang chủ DT Office](docs/home.png)

## Chạy từ mã nguồn

Cài Rust stable từ 1.92 trở lên (Edition 2024). Trên Linux cần phiên làm việc X11 hoặc Wayland và trình điều khiển OpenGL. Chạy tại thư mục gốc của kho.

```sh
cargo run --locked --release --manifest-path rust/Cargo.toml -p dt-office
cargo run --locked --release --manifest-path rust/Cargo.toml -p dt-office -- rust/dt-sheets/tests/data/ha-long.xlsx
```

Nhấn **Ctrl+O** để mở, **Ctrl+N** để tạo văn bản, **Ctrl+S** để lưu và **Ctrl+Shift+S** để lưu thành tệp khác. macOS và Windows dùng hộp thoại hệ thống để mở/lưu (trên Linux dùng hộp chọn tích hợp). Trên Mac dùng phím Command thay Ctrl. Có thể kéo tệp vào cửa sổ hoặc truyền nhiều đường dẫn khi khởi động.

## Tính năng và giới hạn

| Định dạng | Có thể thử | Giới hạn của bản alpha |
|---|---|---|
| DOCX | Tạo văn bản có thanh Trang đầu/Chèn/Bố trí: chọn phông, cỡ, đậm/nghiêng/gạch dưới, màu, căn đoạn/giãn dòng, bảng nhập liệu có chèn/xóa hàng cột an toàn, gộp ngang/dọc và tách giữ định dạng và nội dung, chèn ảnh PNG/JPEG dạng khối (giữ bytes gốc), công thức Word Equation dạng khối (OMML), ngắt phần trang mới, đầu/chân thường/trang đầu riêng hoặc liên kết phần trước theo từng loại, PAGE nối hoặc bắt đầu lại, khổ/hướng/lề từng phần, trang giấy theo tỷ lệ, phân trang theo dòng của đoạn dài và ngắt trang thủ công; thân bài Enter/dán nhiều dòng tạo đoạn thật, Shift+Enter tạo ngắt dòng mềm, Backspace/Delete ghép đoạn liền nhau cùng căn/giãn hoặc xóa đúng cụm chữ qua mép trang xem trước. Tệp nhập: sửa đoạn liên tục xuyên run trong đoạn an toàn hoặc sửa riêng mảnh chữ, lưới bảng, xem bảng lồng/gộp và thông tin section, tìm/thay an toàn, hoàn tác/làm lại và lưu bản sao đã kiểm tra. | Định dạng ký tự theo vùng chọn trong đoạn/ô của tài liệu mới; căn đoạn và giãn dòng áp dụng cả đoạn. Tệp nhập có chọn nhiều đoạn đơn giản bằng đánh dấu hai đầu, định dạng và sao chép văn bản thuần; chưa chọn tự do qua bảng/ngắt phần hoặc giữ rich clipboard từng vùng; tệp nhập hiển thị gần đúng B/I/U/cỡ/màu trực tiếp và chỉnh B/I/U/cỡ/màu/phông vùng chọn một hoặc nhiều run đơn giản (tách chính xác phần được chọn), căn trái/giữa/phải/đều, giãn dòng 1/1,15/1,5/2 và khoảng cách trước/sau cho đoạn an toàn; Enter tách đoạn, dán nhiều dòng hoặc Backspace/Delete nối hai đoạn liền nhau cùng thuộc tính trong đoạn nhập đơn giản (chặn xóa định danh đoạn thứ hai hoặc cấu trúc không an toàn), giữ định dạng và bảng/section xung quanh; phông, căn và giãn đoạn xem trước chỉ gần đúng. Mở lại DOCX đã lưu vẫn là chế độ bảo toàn; đoạn dài phân trang theo dòng và sửa từng mảnh; bảng/ảnh vẫn theo khối, chưa chọn xuyên trang, chưa dựng trang nhập giống Word, tệp nhập chỉ chỉnh cấu trúc bảng thường trực tiếp: chèn hàng trống theo mẫu, xóa hàng trống không định danh, đổi rộng cột cố định bằng lấy/bù cột kế bên; thêm cột trống trái/phải bằng chia độ rộng mẫu, xóa cột trống bằng bù độ rộng vào cột bên cạnh; xóa hàng/cột có chữ thông thường sau xác nhận chính xác, bảo vệ ID/field/đối tượng; gộp ngang ô liền kề có thuộc tính tương thích và tách theo lưới giữ tất cả đoạn gốc, gộp/tách dọc và chữ nhật bảng fixed tương thích, giữ mọi đoạn và ID; chưa sửa bảng lồng hoặc đối tượng phức tạp. Bảng lồng giữ nguyên, chưa đổi cấu trúc. Tệp nhập hỗ trợ Shift+Enter và xóa ngắt dòng mềm trong đoạn đơn giản; giữ XML gốc của các ngắt không chỉnh sửa, sửa chữ quanh ngắt. Các đoạn phức tạp và tài liệu được bảo vệ vẫn khóa; đoạn/ô trống thông thường chưa có mảnh chữ mở bằng nút Nhập vào đoạn trống; cấu trúc field/section/đối tượng, ô tiếp nối gộp và run phức tạp vẫn bảo vệ. |
| XLSX | Chọn ô, sửa trên thanh công thức, nhấn Enter để tính lại, thêm trang tính, hoàn tác | Dùng IronCalc để xem/tính. XLSX nhập lưu bản sao nguyên byte khi không chỉnh; sửa giá trị ô thường hoặc thêm ô trong hàng/vùng có sẵn bằng patch XML giữ phần ZIP khác nguyên. Với công thức thông thường trong tập được kiểm chứng, cập nhật giá trị/định nghĩa và tính lại giá trị đệm số, logic hoặc chữ trên các sheet; giữ nguyên XML công thức không chỉnh sửa. Chặn công thức không hỗ trợ, bộ nhớ đệm nguồn không khớp, biểu đồ phụ thuộc, kiểu ô phức tạp hoặc cấu trúc chưa hỗ trợ; chưa hiển thị đầy đủ biểu đồ/định dạng. |
| PPTX | Tạo bài thuyết trình, thêm slide mới, sửa phần chữ, mở theo thứ tự trình chiếu | Chưa dựng hình và hiệu ứng, chưa cho đổi số slide trong tệp nhập. |
| CSV | Mở, sửa và lưu bảng UTF-8 phân tách bằng dấu phẩy | Tự suy luận kiểu giá trị. Số có các chữ số 0 đầu dòng có thể thay đổi. |
| PDF | Mở chỉ đọc, đổi trang, thu phóng; dựng ảnh một trang trên luồng riêng bằng Hayro | Chưa chọn/tìm văn bản trong trình đọc, chú thích, sửa hoặc giải mã PDF có mật khẩu. |
| TXT, Markdown, HTML | Chỉnh sửa mã nguồn UTF-8 | Chưa có trình xem HTML hoặc Markdown. |

Chế độ **Trang giấy (ước lượng)** của DOCX nhập hiển thị khổ/lề và ngắt trang theo section, lưới hàng bảng, đầu/chân trang và PAGE đơn giản; sửa thân bài/ô bảng ngay trên trang. Đối tượng được đánh dấu giữ nguyên, chưa là render Word hoặc in chính xác.

**Sao chép toàn bộ DOCX trong DT Office:** Cmd/Ctrl+A/C, tạo DOCX mới hoàn toàn trống rồi Cmd/Ctrl+V (hoặc menu Sao chép). Gói snapshot giữ cấu trúc cả chỉnh sửa chưa lưu; Undo/Redo xuyên Save. Clipboard không liên kết nếu HTML/nonce/chữ đã thay đổi; app ngoài chỉ nhận chữ/HTML văn bản, không phải rich DOCX. Chưa paste định dạng vào giữa tài liệu.

**Chọn một phần qua nhiều đoạn DOCX nhập:** đặt con trỏ, nhấn Đánh dấu đầu vùng, đặt con trỏ tại đoạn khác rồi nhấn Chọn tới con trỏ. Định dạng B/I/U, phông/cỡ/màu, căn cả đoạn, giãn dòng; Cmd/Ctrl+C sao chép chữ thuần. Vùng tô xanh chỉ dùng cho định dạng/sao chép, một thao tác hoàn tác xuyên Save; Esc bỏ chọn. Giới hạn tối đa 32 đoạn đơn giản liền nhau, không qua bảng, trường, ảnh/công thức, ngắt trang/phần hoặc đoạn được bảo vệ. Chưa kéo chọn tự do hay cắt/dán giàu định dạng từng vùng.

**Cấu trúc bảng DOCX nhập:** mở lưới Bảng, chọn hàng và Chèn trên/dưới để thêm hàng trống giữ định dạng mẫu. Xóa hàng trống chỉ khi không có nội dung hoặc định danh. Chọn cột, Chèn trái/phải chia độ rộng cột mẫu và tạo ô trống theo định dạng từng hàng; Xóa cột trống bù độ rộng cho cột kế bên. Xóa hàng… / Xóa cột… hiển thị số ô có nội dung và trích chữ, chỉ xóa sau xác nhận đúng vùng và snapshot; đổi vùng/tab, edit, Undo/Redo hoặc Hủy vô hiệu xác nhận. Không xóa định danh, đối tượng hoặc hàng/cột cuối. −/+ 0,5 cm đổi lưới cố định và ô, giữ tổng chiều rộng bảng. Undo/Redo xuyên Save. Gộp với ô phải và Tách ô theo lưới dùng hàng/cột đầu ô: chỉ gộp ngang bảng fixed cùng thuộc tính ô, giữ mọi đoạn/ID; tách giữ chữ ô đầu và tạo ô trống có kiểu. Gộp vùng dọc/chữ nhật: chọn ô đầu, số hàng/cột (tối đa 256 ô); giữ mọi đoạn theo thứ tự hàng/cột ở ô đầu, tạo vMerge và gridSpan. Tách vùng gộp theo lưới, giữ nội dung ô đầu mỗi hàng; ô nối chỉ đọc cho tới khi tách. Không gộp chồng vùng dọc, bảng lồng, field/đối tượng hoặc thuộc tính/lưới không khớp. Các thao tác hàng/cột/resize cũ chặn khi có ô gộp.

**Đoạn và ô Word trống:** nút Nhập vào đoạn trống khởi tạo đúng một mảnh chữ trong XML gốc và đặt con trỏ vào đó, giữ ID/định dạng dấu đoạn hoặc run trống. Hoàn tác cả khởi tạo và chữ qua Save. Không tạo lại nội dung khi chỉ mở/lưu; bảng thường có thể chèn/xóa hàng/cột trống chưa có run nếu cấu trúc an toàn.

DOCX nhập vào luôn lưu thành **bản sao mới**, kể cả sau khi lưu lần đầu: không ghi đè tệp có sẵn. Nếu chưa chỉnh sửa, bản sao giống nguyên tệp từng byte. Khi sửa chữ, chỉ các thẻ chữ liên quan thay đổi; khi định dạng chỉ patch thuộc tính run và tách đúng vùng chọn nếu an toàn. Kiểm tra XML và từng phần ZIP trước khi lưu. XLSX, PPTX và CSV nhập vào mặc định lưu thành bản sao. Hãy so sánh bản xuất trước khi dùng cho tài liệu quan trọng. Tệp Office và PDF tối đa 64 MiB, tệp văn bản tối đa 8 MiB. Quá trình mở, tính toán và lưu hiện chạy trên luồng giao diện. Các tệp lớn có thể gây gián đoạn.

Nút **Xuất PDF…** tạo một tệp PDF nội dung cơ bản từ Docs, Sheets hoặc Slides (và tệp chữ UTF-8). PDF được nhúng phông Open Sans, hỗ trợ tiếng Việt và có thể chọn/sao chép chữ trong trình đọc PDF hỗ trợ văn bản. Xuất bảng tính gồm các trang tính hiển thị và giá trị đã tính, chia hàng/cột theo trang. Không ghi đè tệp đã tồn tại hoặc thay đổi trạng thái lưu của nguồn. DOCX nhập có ảnh/hình vẽ/hộp văn bản/Equation bị chặn xuất PDF thiếu nội dung. Bản xuất **chưa** tái tạo bố cục trang, ảnh, biểu đồ, hiệu ứng, kiểu ô hoặc công thức gốc như Office. Giới hạn: 50.000 ô trong vùng xuất, 2 MiB chữ và 1.000 trang. Hãy mở bản PDF để đối chiếu trước khi sử dụng.

Ứng dụng đang phát triển. In ấn, AI, định dạng qua vùng Word phức tạp trong tệp nhập, chèn ảnh/công thức giữa dòng chữ, đối tượng nâng cao, dựng bố cục trang chính xác và khôi phục tự động chưa có trong bản này. Xem [kiến trúc và cách kiểm thử](rust/README.md), [chuẩn nghiệm thu trước phát hành](docs/RELEASE_GATE.md), [handoff Alpha 37](docs/DOCX_ALPHA37_HANDOFF.md), [bàn giao tổng](HANDOFF.md) và [hướng dẫn Claude/Codex](CLAUDE.md).

## Nguồn gốc

Bản [DT Office 1.1.9 đã rà soát](https://github.com/dtoffice1921/DT-Office-Rust/tree/652cb642be8db3bf2331d197ae7f2e3d8d20150a) và [nguyên mẫu giao diện](https://github.com/dtoffice1921/DT-Office-Rust/tree/4e773e2c24e4f95aa5a843e5711bfb65195328c7/rust/prototype) vẫn có trong lịch sử Git. Mã ứng dụng và các bước dựng 1.x đã được tách khỏi cây mã hiện tại. Để tải riêng mã hiện hành, dùng `git clone --depth 1 https://github.com/dtoffice1921/DT-Office-Rust.git`.

Giấy phép [Apache 2.0](LICENSE) và [thông báo bản quyền](NOTICE). Tài nguyên và thư viện bên thứ ba giữ giấy phép tương ứng.
