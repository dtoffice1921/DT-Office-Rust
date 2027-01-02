# Alpha 41 – Style kế thừa và phông hệ thống của DOCX nhập

## Làm được
- Hiển thị và đo dòng theo style hiệu lực đọc-only: docDefaults, paragraph style mặc định/pStyle và basedOn hợp lệ, character style mặc định/rStyle, direct run và direct paragraph overrides; b/i toggle trong style, direct off ghi chính xác; font/cỡ/U/màu, căn và giãn/khoảng cách đoạn. Theme major/minor Latin, dùng màu RGB gốc/cached hoặc auto.
- Tìm phông theo tên và biến thể từ phông có trên máy, lazy load sau khi mở DOCX, dùng phông thay thế nếu thiếu. Font bytes chỉ trong RAM, không tải ngoài hoặc chép vào tài liệu/repo. Hỗ trợ tên phông Latin, gồm tiếng Việt; chưa xử lý đầy đủ từng script, font theme color transform hoặc weight variations.
- Đo dòng và editor fragment/full dùng chung style hiệu lực; HF/PAGE, đoạn chỉ đọc và ô thường dùng giá trị hiển thị kế thừa. Toolbar B/I/U nhận biết trạng thái hiệu lực nhưng thao tác chỉ patch XML direct của vùng chọn, không materialize all style. Undo/Redo qua Save, nguồn bất biến.

## Kỹ thuật và giới hạn
- word_styles.rs: đọc styles/theme relationship có namespace/target hợp lệ (fallback part thường), giới hạn XML và chain 32, duplicate/wrong kind/cycle/missing dùng default có cảnh báo. Hints đọc theo mốc đoạn và t/br vật lý, nearest p/r và namespace từ XML gốc; reparse tự cập nhật khi tách/gộp/format, overrides đang sửa dùng model trực tiếp. Không sửa DirectStyle, style anchor hay lịch sử dữ liệu để biến kế thừa thành trực tiếp. Không ghi style/theme khi lưu; package clone đầu/chân giữ nguyên stylesheet.
- word_fonts.rs: fontdb query family/weight/italic, kiểm data bằng ab_glyph và face index; chỉ nạp face phù hợp, 16 MiB/face, 64 MiB tổng, tối đa 64 lần thử, giới hạn pending. Đăng ký family egui với fallback, metric/render cùng face sau pass cập nhật; không so sánh speed giữa máy. Thêm fontdb/ab_glyph vào lock (các notices tự thu thập).
- Chưa có style table/numbering/thụt lề đầy đủ, theme color tint/shade, script-specific, đối tượng/Equation thật và in/PDF đúng layout. LibreOffice không phải Word; toggle style theo mô hình Word, cách render khác có thể khác ở style phức tạp.

## Kiểm chứng
493 test Linux, 163 desktop + 4 dt-sheets + 326 sidecar, 0 lỗi. 4 test mới:
- Đề giả lập style đoạn nhiều cấp, character style, direct off/cỡ/màu, HF và khoảng cách; xác nhận direct model không chứa inherited, sửa/Undo/Redo.
- Strict XML theme minor, cycle/sai loại fallback và toggle true/false style; direct false khác style false.
- Nạp phông hệ thống có sẵn thực vào egui và đo/hiển thị ký tự Việt; fallback nếu máy không có face hợp lệ.
- UI: cùng đoạn dài và kích thước kế thừa cho nhiều dòng hơn mặc định, chọn run kế thừa bold và click B tắt, lưu/Undo/Redo. Điều chỉnh regression khoảng cách từ giá trị kế thừa trước đó, vẫn kiểm chênh lệch hình học và giá trị XML direct chính xác.

Fixture packaging/inherited-style-fixture.py chỉ synthetic. packaging/imported-style-check.py exact raw XML chỉ thêm một rPr/b=0; styles/theme/ZIP member khác và toàn bộ chữ nguyên. python-docx mở lại đúng paragraph/character style và direct b=false. LibreOffice cả hai 4 trang, khác vùng chữ đầu trang 1 (39,74,258,92 ở 72 dpi; chữ giảm đậm và căn giữa lại), trang 2–4 pixel-identical. Chưa Word thật. Mac smoke style_inherited.png, style_direct_off.png và checker; CI chờ Alpha39–40.

## Tiếp theo
Hiển thị ảnh inline thực trong DOCX nhập và HF (đúng relationship/media/size, không fetch ngoài, bảo toàn XML), hình học theo kích thước ảnh và cùng plan đo dòng. OMML đơn giản, bảng/lề/danh sách/đối tượng, sau đó xuất/in bằng layout chung và đối chiếu Word thật. Hoàn thiện các ứng dụng khác, chưa đạt chuẩn 1.1.10.
