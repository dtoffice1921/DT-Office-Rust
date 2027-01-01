# DT Office Rust 2.0 – bàn giao phát triển

**Cập nhật 1/1/2027 – Alpha 28 (đã kiểm local, chuyển sang CI).** Phiên bản chuẩn đối chiếu: DT Office 1.1.10. Rust đang là nhánh phát triển nội bộ, chưa đạt chuẩn bàn giao Office hoàn chỉnh. Xem [CLAUDE.md](CLAUDE.md) và [chuẩn nghiệm thu](docs/RELEASE_GATE.md). Giữ nguyên bản sản xuất 1.x.

## 1. Trạng thái mới nhất — Alpha 28
- Phân biệt nội dung hộp văn bản/AlternateContent (Choice và Fallback) khỏi thân bài và bảng/section thật; giữ nguyên nội dung đối tượng và khóa sửa trực tiếp. Thêm hai tệp tổng hợp kiểm lỗi mở XML.
- Nhân bản DOCX nhập ra tab độc lập, gồm chỉnh sửa chưa lưu, không chuyển thành text và không thay nguồn; chặn xuất PDF thiếu đối tượng. Chưa phải rich clipboard hoặc bố cục WYSIWYG.
- Bộ test: thao tác egui sửa thân bài và header trên mẫu 3 trang, lưu/mở lại, Undo/Redo, nút nhân bản, XML lỗi, kiểm ZIP/XML độc lập. **440 test Linux đạt, 0 lỗi** (110 desktop, 4 dt-sheets, 326 sidecar). Python kiểm từng phần ZIP và XML; python-docx mở lại đúng. LibreOffice độc lập xuất 3 trang ở cả hai tệp, so text chỉ đúng hai dòng đã sửa; trang 1 pixel-identical, vùng khác biệt trang 2 và 3 chỉ ở thân bài/đầu trang đã sửa. Alpha27 đã nghiệm thu lại cả ba nền tảng; Alpha28 chuyển sang CI tại commit này.
- [Chi tiết Alpha 28](docs/DOCX_ALPHA28_HANDOFF.md).

## 2. Alpha 27
- **Đã sửa:** lưu XLSX nhập có công thức thông thường, thay đổi giá trị/định nghĩa công thức trong vùng/hàng hỗ trợ, tính lại cache số/logic/chữ trên nhiều sheet. Kiểm tra cache nguồn, giữ nguyên XML công thức không sửa, bảo toàn phần ZIP không liên quan. Mở lại chính bản xuất để tính kiểm tra trước khi xác nhận lưu; không ghi đè nguồn.
- **An toàn:** bản không đổi/undo về ban đầu lưu nguyên bytes. Chặn công thức ngoài phạm vi hỗ trợ, cache gốc sai khác, lỗi tính, 1904, tính lặp, mảng/dynamic/shared/ngoài workbook và nguồn biểu đồ trực tiếp/gián tiếp. Không chuyển công thức thành số hoặc fallback bằng ghi lại toàn workbook.
- **Kiểm thử local:** 437 đạt, 0 lỗi (107 desktop, 4 dt-sheets, 326 xlsx-sidecar), 9 kiểm thử nhóm xlsx_preserve. fmt, git diff check, bash -n đạt. Python kiểm các phần ZIP, cache và Undo; openpyxl độc lập mở lại xác minh số 12/18/13, TRUE, chữ “Đạt”, công thức và kiểu ô. Có test thực tế thanh công thức egui; nguồn bị xóa sau mở vẫn lưu đúng. **CI:** 437 test đạt trên macOS, Windows và Linux sau lần chạy lại; job Mac lần đầu bị hủy không có log. Kiểm ảnh Mac VM của công thức sau lưu và hồi quy Docs. [CI](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53150049028), commit `83d59a0aaa11161c3316724c5a1ba12c4c609913`.
- **Tồn tại:** không phải toàn bộ hàm Excel; chart/image giữ dữ liệu nhưng chưa dựng đầy đủ giao diện; cấu trúc hàng/sheet nâng cao/pivot, in/PDF còn thiếu. Không gọi đây bản hoàn chỉnh.
- [Chi tiết Alpha 27](docs/XLSX_ALPHA27_HANDOFF.md).

## 3. Alpha 26 — đã xác minh
- Giá trị ô thông thường trong XLSX nhập được sửa bằng patch XML giữ nguyên định dạng, chart/image, ô gộp, trang ẩn, cấu trúc ZIP; lưu bản sao nguyên byte khi không đổi hoặc hoàn tác.
- 433 bài kiểm thử đạt trên macOS, Windows và Linux, [CI](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53143818669), commit `dd55352f0f28314fa66d942c0111df4458ea256a`. Mac VM mở bản lưu, kiểm giá trị đã thay đổi và hồi quy Docs; không phải test trên Mac vật lý.
- [Chi tiết Alpha 26](docs/XLSX_ALPHA26_HANDOFF.md).

## 4. Lịch sử các nhóm cải tiến trước
Các handoff chi tiết giữ nguyên trong docs; không xóa hoặc ghi đè khi bổ sung phiên bản mới.

| Alpha | Nhóm đã triển khai | Handoff |
|---|---|---|
| 3 | Đọc PDF raster, xuất PDF Unicode cơ bản | [3](docs/PDF_ALPHA3_HANDOFF.md) |
| 4–6 | Save As DOCX bảo toàn, hộp mở/lưu native, ribbon và lưới bảng nhập | [4](docs/DOCX_ALPHA4_HANDOFF.md), [5](docs/DOCX_ALPHA5_HANDOFF.md), [6](docs/DOCX_ALPHA6_HANDOFF.md) |
| 7–10 | Định dạng ký tự, OMML, ảnh PNG/JPEG, trang và ngắt trang thật | [7](docs/DOCX_ALPHA7_HANDOFF.md), [8](docs/DOCX_ALPHA8_HANDOFF.md), [9](docs/DOCX_ALPHA9_HANDOFF.md), [10](docs/DOCX_ALPHA10_HANDOFF.md) |
| 11–15 | Hàng/cột, merge/split bảng, đầu/chân trang đầu riêng, section, PAGE và liên kết phần trước | [11](docs/DOCX_ALPHA11_HANDOFF.md), [12](docs/DOCX_ALPHA12_HANDOFF.md), [13](docs/DOCX_ALPHA13_HANDOFF.md), [14](docs/DOCX_ALPHA14_HANDOFF.md), [15](docs/DOCX_ALPHA15_HANDOFF.md) |
| 16–19 | Phân trang đoạn dài, sửa xuyên run nhập, định dạng cả run và vùng chọn | [16](docs/DOCX_ALPHA16_HANDOFF.md), [17](docs/DOCX_ALPHA17_HANDOFF.md), [18](docs/DOCX_ALPHA18_HANDOFF.md), [19](docs/DOCX_ALPHA19_HANDOFF.md) |
| 20–23 | Phông/căn/giãn đoạn, Enter tách đoạn, Backspace/Delete nối đoạn và bảo toàn nguồn đã dời/xóa | [20](docs/DOCX_ALPHA20_HANDOFF.md), [21](docs/DOCX_ALPHA21_HANDOFF.md), [22](docs/DOCX_ALPHA22_HANDOFF.md), [23](docs/DOCX_ALPHA23_HANDOFF.md) |
| 24 | Enter/dán nhiều dòng trong composer, Shift+Enter, ghép đoạn, sửa mép trang (424 test trên 3 OS) | [24](docs/DOCX_ALPHA24_HANDOFF.md) |
| 25 | DOCX nhập: Shift+Enter tạo w:br, sửa chữ/quanh ngắt và xóa ngắt mềm; 428 test trên 3 OS | [25](docs/DOCX_ALPHA25_HANDOFF.md) |

## 5. Việc tiếp theo (ưu tiên Docs)
1. Dùng hai DOCX tổng hợp Alpha 28 để tiếp tục đối chiếu 1.1.10: tệp hợp lệ có 3 trang, tiếng Việt, OMML chỉnh sửa được, bảng số liệu gộp, textbox/drawing mc:AlternateContent, dòng văn bản ngay sau hộp, section có first-page header riêng và số trang bắt đầu lại; bản lỗi thiếu thẻ đóng XML trong hộp. Không sử dụng tài liệu thật. Kiểm rõ lỗi và không ghi bản hỏng/mất dữ liệu.
2. Tệp hợp lệ: sửa dòng thân bài và header/footer, save copy, undo/redo xuyên Save, mở lại, so ZIP/XML; kiểm toàn văn bản copy/paste vào tài liệu mới, in/xuất PDF. Chức năng chưa hỗ trợ phải ghi gap; mở Word thật và kiểm bố cục khi có môi trường được phép.
3. Hoàn thiện chọn xuyên đoạn, rich clipboard, nhập hiển thị WYSIWYG nhiều trang; sau đó bảng nhập, header/footer nhiều đoạn, ảnh/Equation/đối tượng và in/PDF chính xác.
4. Mở rộng Sheets vùng/định dạng/chart/filter/pivot/công thức; Slides layout/shape/master/trình chiếu/in; PDF tìm/chọn/in; các chế độ và phục hồi còn thiếu. Ghi kiểm thử thật theo từng nhóm.
5. Chỉ bàn giao bản hoàn chỉnh khi toàn bộ gate đạt. Đo hiệu năng cùng máy, cùng tệp, cùng thao tác với bản chuẩn; không so số liệu các máy khác nhau như bằng chứng tốc độ.

## 6. Quy trình duy trì
Mỗi bản mới thêm mục vào HANDOFF, lưu lịch sử và link handoff chi tiết; cập nhật trạng thái/hướng dẫn dự án trong CLAUDE.md, README và RELEASE_GATE. Ghi rõ kết quả local/CI, commit, hạn chế, thao tác kiểm chứng, bước sau. Không tự merge main. Chỉ có fixture tổng hợp trong repo công khai.
