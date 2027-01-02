# Alpha 38 – Bố cục và số trang section trong DOCX nhập

## Thao tác
Trong DOCX nhập, bấm **Các phần / khổ giấy**, chọn đúng phần qua danh sách. Các nút A3/A4/A5/Letter/Legal đổi khổ theo hướng đang dùng; Dọc/Ngang đổi hướng theo khổ hiện tại. Nhập riêng bốn lề cm rồi áp dụng (chuyển twip). Bắt đầu tại số này (1–99999) đặt PAGE restart; Tiếp tục phần trước chỉ bỏ thuộc tính start, không bỏ format. Một thao tác là một Undo/Redo, kể cả sau Save As. Bản nguồn không ghi đè.

## An toàn
- `word.rs`: SectionEdit và section_nodes định vị roxmltree tất cả sectPr thuộc pPr của đoạn trực tiếp trong body hoặc sectPr cuối, đối chiếu mốc model. Chặn mốc lệch/trùng, revision, section children mở rộng hoặc trật tự sai. Patch đúng byte range giá trị hoặc attribute, chèn pgNumType đúng thứ tự bằng prefix Word không xung đột; xóa riêng start. Không serialize phần khác.
- Khổ/lề cần thuộc tính twip cụ thể, mã giấy máy in hoặc vùng soạn thảo quá nhỏ bị từ chối; kiểm cả gutter. Không diễn dịch khổ có đơn vị/phần phức tạp. Giữ nguyên section break, titlePg, khoảng cách header/footer, gutter, references/relationships, pgNumType fmt và chapter, toàn bộ body/table/ảnh/OMML và các phần ZIP khác.
- Parse lại XML, kiểm tất cả section metadata đích và ngoài đích, đoạn/runs/bảng, cài Part đã kiểm và một history. Giữ chỉnh sửa chưa lưu. Không thay nội dung khi chỉ mở/xem. `view.rs` hiện đầy đủ nút thực, draft lề/chỉ số reset khi section đổi; xem trang ước lượng cập nhật.

## Kiểm chứng
481 test Linux, 0 lỗi (151 desktop, 4 dt-sheets, 326 sidecar). Bốn test mới:
- section_geometry_numbering_preserves_exam_package_and_history: section thứ hai của đề giả lập A4 ngang, lề 1000/1200/1000/1200, restart 7 rồi tiếp tục; page plan, giữ phần trước/HF/section break, Undo/Redo và mở lại.
- section_edit_preserves_prior_edits_and_number_format_strict_namespace: section đầu chèn pgNumType trước cols, phần cuối bỏ start giữ upperRoman; giữ chỉnh sửa chưa lưu, Undo nguyên byte.
- section_edit_refuses_ambiguous_or_invalid_properties: từ chối size/lề/số không hợp lệ, section không tồn tại, trùng thuộc tính, revision, số sai, namespace sai; không sửa hay tạo history.
- section_geometry_gui_save: click thực egui nút hướng/lề/số/tiếp tục, lưu 2 bản, Undo/Redo qua Save.
- `packaging/imported-section-check.py`: exact XML chỉ đổi 3 thuộc tính section cuối và phần ZIP khác nguyên byte. python-docx độc lập mở lại đúng kích thước/lề/đầu trang thường và trang đầu riêng.
- LibreOffice độc lập render đề nguồn và 2 bản sửa đều 3 trang: trang 1/2 dọc giống từng pixel, trang 3 ngang (842×596 px ở 72 dpi thay vì 596×842), chữ và HF riêng giữ nguyên; số trong footer tương ứng 7 / 3. Không phải kiểm Word thật hay Rust WYSIWYG.
- CI macOS/Windows/Linux chờ A36–37; smoke Mac VM section_edited.png, section_paper.png và checker.

## Tiếp theo
Chỉnh đầu/chân liên kết và trang đầu riêng trong DOCX nhập, không mất part hoặc relationship; sau đó tập trung bố cục đo dòng thật, in/PDF, tương đương quy trình 1.1.10. Chưa tạo/xóa section, chẵn/lẻ, tùy ý đổi khổ thiếu thuộc tính, chưa Word thật hoặc in chính xác.
