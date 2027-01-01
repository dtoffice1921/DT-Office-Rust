# DT Office Rust 2.0 – bàn giao phát triển

**Cập nhật 2/1/2027 – Alpha 33 (đã kiểm local; bắt đầu CI).** Phiên bản chuẩn đối chiếu: DT Office 1.1.10. Rust đang là nhánh phát triển nội bộ, chưa đạt chuẩn bàn giao Office hoàn chỉnh. Xem [CLAUDE.md](CLAUDE.md) và [chuẩn nghiệm thu](docs/RELEASE_GATE.md). Giữ nguyên bản sản xuất 1.x.

## 1. Trạng thái mới nhất — Alpha 33
- Bảng nhập chữ nhật fixed grid: Chèn trái/phải tạo cột trống giữ định dạng từng ô mẫu và chia độ rộng cột đó; xóa cột trống không có ID bù độ rộng sang cột kế bên, giữ tổng chiều rộng. Một thao tác Undo/Redo xuyên Save.
- Patch chính xác gridCol, tcW và cell XML theo mỗi hàng; clone chỉ bỏ chữ và ID w14 ở ô mới, remap mọi đoạn/section và kiểm nguyên nội dung/định dạng bên ngoài. Không ghi đè nguồn. Giới hạn: tối đa 64 cột, 256 hàng, không bảng gộp/lồng/field/đối tượng; mỗi ô phải có đoạn chỉnh được. Không xóa cột có dữ liệu, không xóa cột cuối cùng; chưa gộp/tách hay kéo resize trực tiếp.
- **460 kiểm thử Linux đạt, 0 lỗi** (130 desktop, 4 dt-sheets, 326 sidecar; native clipboard điều kiện chưa chạy trên Linux không màn hình). Bốn test mới: chèn trái/phải, xóa cột trống, từ chối cột có chữ và bảng phức tạp, thay đổi độ rộng giữ tổng, giữ lịch sử chỉnh sửa chưa lưu, ánh xạ ô nhiều đoạn và không nhân đôi ID, từ chối lưới lệch, thao tác UI thật chèn/xóa/hoàn tác, gõ “Thời gian”, Save As và Undo/Redo. Python độc lập xác nhận chỉ thêm đúng cột trống, chữ mới và đổi lưới/ô 2592/3168 thành 1296/1296/3168 twip; mọi XML khác và ZIP member khác nguyên byte. python-docx mở lại 2×3 đúng, header/footer nguyên. LibreOffice trước/sau 1 trang: cột mới và chữ mới đúng, chữ cũ xuống dòng do cột hẹp; bảng tổng rộng không đổi, nội dung dưới bảng dịch xuống phù hợp, bảng gộp/lồng và đầu/chân vẫn đủ. Đây không phải Word hoặc Rust WYSIWYG. fmt, git diff, bash-n đạt. CI Alpha33 bắt đầu; chưa có kết quả. [Chi tiết Alpha 33](docs/DOCX_ALPHA33_HANDOFF.md).

## 2. Alpha 32
- Lưới Bảng file DOCX nhập: chọn hàng, chèn hàng trống trên/dưới theo định dạng mẫu, xóa hàng trống không định danh; đổi rộng cột cố định lấy/bù cột bên cạnh, giữ tổng độ rộng. Không dựng lại bảng bằng composer.
- Đối chiếu vị trí XML gốc bằng anchor đoạn, namespace và ánh xạ hàng/ô. Patch vùng hàng hoặc thuộc tính độ rộng chính xác; xóa chữ và ID khỏi bản sao hàng mới, không thay ID cũ. Kiểm remap các đoạn, bảng khác, section, tất cả nội dung/định dạng trước khi ghi. Một Undo/Redo xuyên Save, không ghi đè nguồn.
- Giới hạn: bảng chữ nhật trực tiếp trong thân bài, tối đa 256 hàng/64 cột, các ô có đoạn chỉnh sửa đơn giản; không bảng lồng/gộp/field/đối tượng/ngắt/đổi theo dõi. Chỉ xóa hàng hoàn toàn trống không có ID. Chưa thêm/xóa cột hay merge/split nhập; resize đòi fixed grid với tcW dxa đúng; nút ±0,5 cm gần đúng.
- **456 kiểm thử Linux đạt, 0 lỗi** (126 desktop, 4 dt-sheets, 326 sidecar; native clipboard điều kiện chưa chạy trên Linux không màn hình). Bốn test mới: chèn/xóa hàng, resize, từ chối bảng gộp/lồng và định danh không nhân đôi, lưới không khớp, Undo/Redo giữ chỉnh sửa chưa lưu; thao tác UI chèn, xóa hàng trống, hoàn tác, đổi rộng, gõ “Thời gian”, Save As và Undo/Redo. Python độc lập xác nhận XML chỉ đổi hàng mới và độ rộng từ 2592/3168 sang 2872/2888 twip; mọi ZIP member khác, bảng gộp/lồng và các đoạn ngoài bảng nguyên byte. python-docx mở lại đúng 3×2, header/footer nguyên. LibreOffice trước/sau 1 trang, text chỉ thêm “Thời gian”, ảnh kiểm thấy bảng thêm hàng và đổi ranh giới cột, tổng rộng giữ nguyên; phần sau dịch xuống đúng hàng mới. Đây không phải Word hay Rust WYSIWYG. fmt, bash -n, git diff đạt. [CI Alpha32](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53199148118) đạt 456 test trên cả macOS, Windows và Linux ngay lần đầu; Mac VM kiểm bảng 3 hàng, clipboard, vùng chọn và XLSX; commit `4afa4a7466001ab73f2c82dcbd476d48a3189940`. [Chi tiết Alpha 32](docs/DOCX_ALPHA32_HANDOFF.md).

## 3. Alpha 31
- Vùng chọn qua nhiều đoạn thân bài đơn giản: đánh dấu đầu, đặt con trỏ tại đoạn khác và chọn tới con trỏ. Tô màu chính xác ký tự đầu/cuối, B/I/U bật/tắt/phông/cỡ/màu, căn toàn đoạn, giãn dòng. Cmd/Ctrl+C sao chép văn bản thuần. Esc bỏ chọn; chưa cắt/xóa/dán vùng nhiều đoạn.
- Toàn bộ định dạng nhiều đoạn thực hiện trên phần XML tạm, dùng trình sửa đã kiểm của từng đoạn và kiểm lại ngữ nghĩa/cấu trúc; chỉ áp dụng sau khi tất cả đều hợp lệ, một bản snapshot Undo/Redo xuyên Save. Không qua bảng, ngắt phần/trang, soft break, field/ảnh/Equation, vùng được bảo vệ hoặc ranh giới XML không liên tiếp; tối đa 32 đoạn.
- Kết quả kiểm thử: **452 kiểm thử Linux đạt, 0 lỗi** (122 desktop, 4 dt-sheets, 326 sidecar; test native clipboard điều kiện không chạy trên Linux không màn hình). Ba test mới: chọn hai đầu qua UI, Cmd/Ctrl+C, định dạng gạch dưới từng ký tự, chặn gõ/xóa, Save As và Undo/Redo; căn/giãn, từ chối ngắt trang và giữ lịch sử chỉnh sửa chưa lưu. Python độc lập kiểm XML ngoài đúng ba đoạn và toàn bộ ZIP member khác nguyên byte; python-docx mở lại. LibreOffice xuất trước/sau đều 3 trang, text giống hệt; trang 2/3 giống từng pixel, vùng đổi trang 1 (65,110,298,161) ở 72 dpi chỉ phần gạch dưới. Đây không phải Word hay Rust WYSIWYG. fmt, git diff và bash -n đạt. [CI Alpha31](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53193644221) đạt 452 test trên cả macOS, Windows và Linux ngay lần đầu; ảnh Mac VM vùng gạch dưới, clipboard và công thức XLSX đã kiểm, commit `76fbe72003da434d2722785b0ad96caefa5d6051`. [Chi tiết Alpha 31](docs/DOCX_ALPHA31_HANDOFF.md).

## 4. Alpha 30
- Chọn toàn DOCX bằng Cmd/Ctrl+A khi soạn thảo hoặc menu; Cmd/Ctrl+C lưu snapshot gói DOCX (kể cả chỉnh sửa chưa lưu) vào RAM. Cmd/Ctrl+V dán toàn bộ vào DOCX mới trống, giữ ZIP/objects/section; Undo/Redo xuyên Save. Không dán đè đích có nội dung.
- Kiểm clipboard HTML+nonce+chữ hệ thống; chữ ngoài giống hệt không dán gói cũ. Fallback chữ/HTML văn bản qua ứng dụng khác, không cam kết rich clipboard liên ứng dụng. Chọn toàn bộ hiện chỉ copy, chưa chỉnh/cắt toàn file.
- **449 kiểm thử Linux đạt, 0 lỗi** (119 desktop, 4 dt-sheets, 326 sidecar; một test native điều kiện chưa chạy trên Linux không màn hình). UI bàn phím mock clipboard; Python bản paste giống byte với snapshot; LibreOffice nguồn/bản paste đều 3 trang, chỉ hai dòng sửa khác. [CI Alpha30](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53182651821) đạt 449 test trên cả macOS, Windows và Linux sau chạy lại Mac; smoke clipboard native HTML/chữ và ảnh bản paste đã kiểm trên Mac VM, commit `7361cf6f81a73a1f7a05bc178600d4fc044b1122`.
- [Chi tiết Alpha 30](docs/DOCX_ALPHA30_HANDOFF.md).

## 5. Alpha 29
- Trang giấy (ước lượng) cho DOCX nhập: hình học section, ngắt trang thật, dòng bảng theo thứ tự, header/footer theo section/first-page, số trang PAGE đơn giản. Chỉnh nội dung thân bài/ô bảng ngay trên trang và chuyển mở phần đầu/chân trang.
- Không tạo XML ngắt trang ảo hay ghi lại bố cục; không cắt khối dài, hiển thị cảnh báo nếu khối vượt giấy. Đối tượng/hộp/ảnh/Equation chỉ đánh dấu giữ nguyên. Chưa có WYSIWYG Word, chọn xuyên đoạn/trang hoặc in đúng bố cục.
- Test fixture đề 3 trang, kế hoạch/số trang, thao tác nút và sửa đoạn/ô, save/reopen ZIP. **443 test Linux đạt, 0 lỗi** (113 desktop, 4 dt-sheets, 326 sidecar). Ba test mới kiểm đề 3 trang/số trang 1,2,1, đoạn vượt giấy không thêm ngắt ảo, thao tác thật sửa thân bài/ô bảng trong view và mở lại. Python độc lập kiểm ZIP chỉ đổi hai chuỗi; LibreOffice đọc bản lưu vẫn 3 trang, pixel trang 1/3 giống hệt và hai dòng sửa ở trang 2. [CI Alpha29](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53171521609) đạt 443 test trên cả macOS, Windows và Linux sau lần chạy lại Mac; ảnh trang giấy ước lượng, ô bảng và dòng thân bài đã đối chiếu Mac VM, commit `203169ddd532787acf240bf7f76e0e7a36396529`.
- [Chi tiết Alpha 29](docs/DOCX_ALPHA29_HANDOFF.md).

## 6. Alpha 28
- Phân biệt nội dung hộp văn bản/AlternateContent (Choice và Fallback) khỏi thân bài và bảng/section thật; giữ nguyên nội dung đối tượng và khóa sửa trực tiếp. Thêm hai tệp tổng hợp kiểm lỗi mở XML.
- Nhân bản DOCX nhập ra tab độc lập, gồm chỉnh sửa chưa lưu, không chuyển thành text và không thay nguồn; chặn xuất PDF thiếu đối tượng. Chưa phải rich clipboard hoặc bố cục WYSIWYG.
- Bộ test: thao tác egui sửa thân bài và header trên mẫu 3 trang, lưu/mở lại, Undo/Redo, nút nhân bản, XML lỗi, kiểm ZIP/XML độc lập. **440 test Linux đạt, 0 lỗi** (110 desktop, 4 dt-sheets, 326 sidecar). Python kiểm từng phần ZIP và XML; python-docx mở lại đúng. LibreOffice độc lập xuất 3 trang ở cả hai tệp, so text chỉ đúng hai dòng đã sửa; trang 1 pixel-identical, vùng khác biệt trang 2 và 3 chỉ ở thân bài/đầu trang đã sửa. Alpha27 đã nghiệm thu lại cả ba nền tảng; [CI Alpha28](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53160461943) đạt 440 test trên cả macOS, Windows và Linux sau lần chạy lại Mac; ảnh bảng/hộp, nhân bản, công thức XLSX và hồi quy ngắt mềm/composer đã đối chiếu trên Mac VM, commit `85bfcc20e0605d6fdb4ecf2521660509bd585003`.
- [Chi tiết Alpha 28](docs/DOCX_ALPHA28_HANDOFF.md).

## 7. Alpha 27
- **Đã sửa:** lưu XLSX nhập có công thức thông thường, thay đổi giá trị/định nghĩa công thức trong vùng/hàng hỗ trợ, tính lại cache số/logic/chữ trên nhiều sheet. Kiểm tra cache nguồn, giữ nguyên XML công thức không sửa, bảo toàn phần ZIP không liên quan. Mở lại chính bản xuất để tính kiểm tra trước khi xác nhận lưu; không ghi đè nguồn.
- **An toàn:** bản không đổi/undo về ban đầu lưu nguyên bytes. Chặn công thức ngoài phạm vi hỗ trợ, cache gốc sai khác, lỗi tính, 1904, tính lặp, mảng/dynamic/shared/ngoài workbook và nguồn biểu đồ trực tiếp/gián tiếp. Không chuyển công thức thành số hoặc fallback bằng ghi lại toàn workbook.
- **Kiểm thử local:** 437 đạt, 0 lỗi (107 desktop, 4 dt-sheets, 326 xlsx-sidecar), 9 kiểm thử nhóm xlsx_preserve. fmt, git diff check, bash -n đạt. Python kiểm các phần ZIP, cache và Undo; openpyxl độc lập mở lại xác minh số 12/18/13, TRUE, chữ “Đạt”, công thức và kiểu ô. Có test thực tế thanh công thức egui; nguồn bị xóa sau mở vẫn lưu đúng. **CI:** 437 test đạt trên macOS, Windows và Linux sau lần chạy lại; job Mac lần đầu bị hủy không có log. Kiểm ảnh Mac VM của công thức sau lưu và hồi quy Docs. [CI](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53150049028), commit `83d59a0aaa11161c3316724c5a1ba12c4c609913`.
- **Tồn tại:** không phải toàn bộ hàm Excel; chart/image giữ dữ liệu nhưng chưa dựng đầy đủ giao diện; cấu trúc hàng/sheet nâng cao/pivot, in/PDF còn thiếu. Không gọi đây bản hoàn chỉnh.
- [Chi tiết Alpha 27](docs/XLSX_ALPHA27_HANDOFF.md).

## 8. Alpha 26 — đã xác minh
- Giá trị ô thông thường trong XLSX nhập được sửa bằng patch XML giữ nguyên định dạng, chart/image, ô gộp, trang ẩn, cấu trúc ZIP; lưu bản sao nguyên byte khi không đổi hoặc hoàn tác.
- 433 bài kiểm thử đạt trên macOS, Windows và Linux, [CI](https://github.com/dtoffice1921/DT-Office-Rust/actions/runs/53143818669), commit `dd55352f0f28314fa66d942c0111df4458ea256a`. Mac VM mở bản lưu, kiểm giá trị đã thay đổi và hồi quy Docs; không phải test trên Mac vật lý.
- [Chi tiết Alpha 26](docs/XLSX_ALPHA26_HANDOFF.md).

## 9. Lịch sử các nhóm cải tiến trước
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

## 10. Việc tiếp theo (ưu tiên Docs)
1. Dùng hai DOCX tổng hợp Alpha 28 để tiếp tục đối chiếu 1.1.10: tệp hợp lệ có 3 trang, tiếng Việt, OMML chỉnh sửa được, bảng số liệu gộp, textbox/drawing mc:AlternateContent, dòng văn bản ngay sau hộp, section có first-page header riêng và số trang bắt đầu lại; bản lỗi thiếu thẻ đóng XML trong hộp. Không sử dụng tài liệu thật. Kiểm rõ lỗi và không ghi bản hỏng/mất dữ liệu.
2. Tệp hợp lệ: sửa dòng thân bài và header/footer, save copy, undo/redo xuyên Save, mở lại, so ZIP/XML; kiểm toàn văn bản copy/paste vào tài liệu mới, in/xuất PDF. Chức năng chưa hỗ trợ phải ghi gap; mở Word thật và kiểm bố cục khi có môi trường được phép.
3. Hoàn thiện chọn kéo xuyên đoạn/trang, rich clipboard từng vùng, nhập hiển thị WYSIWYG nhiều trang; sau đó bảng nhập, header/footer nhiều đoạn, ảnh/Equation/đối tượng và in/PDF chính xác.
4. Mở rộng Sheets vùng/định dạng/chart/filter/pivot/công thức; Slides layout/shape/master/trình chiếu/in; PDF tìm/chọn/in; các chế độ và phục hồi còn thiếu. Ghi kiểm thử thật theo từng nhóm.
5. Chỉ bàn giao bản hoàn chỉnh khi toàn bộ gate đạt. Đo hiệu năng cùng máy, cùng tệp, cùng thao tác với bản chuẩn; không so số liệu các máy khác nhau như bằng chứng tốc độ.

## 11. Quy trình duy trì
Mỗi bản mới thêm mục vào HANDOFF, lưu lịch sử và link handoff chi tiết; cập nhật trạng thái/hướng dẫn dự án trong CLAUDE.md, README và RELEASE_GATE. Ghi rõ kết quả local/CI, commit, hạn chế, thao tác kiểm chứng, bước sau. Không tự merge main. Chỉ có fixture tổng hợp trong repo công khai.
