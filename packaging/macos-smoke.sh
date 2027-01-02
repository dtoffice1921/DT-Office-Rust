#!/bin/bash
# Run only on a macOS graphical runner with synthetic/public fixtures.
set -euo pipefail
work="$(mktemp -d)"
pid=""
report="$PWD/mac-smoke-report"
mkdir -p "$report"
cleanup() {
  if [[ -n "$pid" ]] && kill -0 "$pid" 2>/dev/null; then
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf "$work"
}
trap cleanup EXIT
sw_vers
uname -m
sysctl -n hw.model hw.memsize hw.ncpu
archive="dist/DT-Office-macOS-$(uname -m).zip"
ditto -x -k "$archive" "$work"
app="$work/DT-Office.app"
bin="$app/Contents/MacOS/dt-office"
codesign --verify --deep --strict "$app"
file "$bin"
du -sk "$app"
stat -f '%z' "$archive"
cat > "$work/window.swift" <<'SWIFT'
import Foundation
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
for w in windows {
    guard let owner = w[kCGWindowOwnerPID as String] as? Int, owner == pid,
          let layer = w[kCGWindowLayer as String] as? Int, layer == 0,
          let rect = w[kCGWindowBounds as String] as? [String: Any],
          let width = rect["Width"] as? NSNumber, let height = rect["Height"] as? NSNumber,
          width.doubleValue > 100, height.doubleValue > 100,
          let id = w[kCGWindowNumber as String] as? NSNumber else { continue }
    print(id)
    exit(0)
}
exit(1)
SWIFT
swiftc "$work/window.swift" -o "$work/window"
python3 - "$work/sample.pdf" <<'PY'
import sys
objects = [
    b'<< /Type /Catalog /Pages 2 0 R >>',
    b'<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>',
    b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>',
    b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 7 0 R >>',
    b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>',
]
for i in (1, 2):
    stream = f'BT /F1 24 Tf 72 720 Td (Alpha smoke test - page {i}) Tj ET\n0.1 0.4 0.8 rg 72 550 120 80 re f\n'.encode()
    objects.append(b'<< /Length '+str(len(stream)).encode()+b' >>\nstream\n'+stream+b'endstream')
pdf = bytearray(b'%PDF-1.4\n')
offsets = [0]
for i, obj in enumerate(objects, 1):
    offsets.append(len(pdf))
    pdf += f'{i} 0 obj\n'.encode() + obj + b'\nendobj\n'
xref = len(pdf)
pdf += f'xref\n0 {len(offsets)}\n0000000000 65535 f \n'.encode()
for x in offsets[1:]:
    pdf += f'{x:010d} 00000 n \n'.encode()
pdf += f'trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n'.encode()
open(sys.argv[1], 'wb').write(pdf)
PY
run_case() {
  local name="$1"
  shift
  local log="$report/$name.log" window="" elapsed=0
  echo "=== $name ==="
  "$bin" "$@" >"$log" 2>&1 &
  pid=$!
  for ((elapsed=1; elapsed<=25; elapsed++)); do
    sleep 1
    if ! kill -0 "$pid" 2>/dev/null; then
      cat "$log"
      echo "SMOKE: $name process exited before window creation" >&2
      return 1
    fi
    if window="$("$work/window" "$pid")"; then break; fi
  done
  if [[ -z "$window" ]]; then
    cat "$log"
    echo "SMOKE: $name no visible app window within 25 seconds (runner display may be unavailable)" >&2
    return 1
  fi
  echo "SMOKE: $name visible window after about $elapsed seconds (window $window)"
  for interval in 2 10 18; do
    sleep "$interval"
    if ! kill -0 "$pid" 2>/dev/null; then cat "$log"; return 1; fi
    echo "SMOKE: $name process snapshot (RSS KiB, CPU percent)"
    ps -p "$pid" -o rss= -o %cpu=
  done
  if ! window="$("$work/window" "$pid")"; then
    echo "SMOKE: $name lost its visible window" >&2
    return 1
  fi
  if [[ "$name" == native_* ]]; then
    # The macOS open/save service can own a separate system window. A full
    # screenshot of this ephemeral CI desktop includes the native panel.
    screencapture -x "$report/$name.png" || echo "Screenshot unavailable"
  else
    screencapture -x -l "$window" "$report/$name.png" || echo "Screenshot unavailable"
  fi
  if grep -E 'panicked at|fatal runtime error' "$log"; then return 1; fi
  cat "$log"
  echo "SMOKE: $name PASS (visible window persisted 30 seconds)"
  kill "$pid"
  wait "$pid" 2>/dev/null || true
  pid=""
}
run_case home
export DT_PDF_TRACE=1
run_case pdf "$work/sample.pdf"
swift packaging/pdf-window-check.swift "$report/pdf.png"
cp rust/desktop/tests/data/pdf-dense-tiles.pdf "$work/dense.pdf"
run_case pdf_dense "$work/dense.pdf"
grep -E '^PDF surface: tiles=[1-9][0-9]* edge=512' "$report/pdf_dense.log"
swift packaging/pdf-window-check.swift "$report/pdf_dense.png" dense
mkdir -p "$work/print"
DT_WORD_PRINT_SMOKE_DIR="$work/print" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word_pdf -- --nocapture
cmp rust/desktop/tests/data/word-print.docx "$work/print/word-after-undo.docx"
swift packaging/word-print-check.swift "$work/print/word-print.pdf"
run_case word_print_pdf "$work/print/word-print.pdf"
swift packaging/pdf-window-check.swift "$report/word_print_pdf.png"
run_case word_print_preview rust/desktop/tests/data/word-print.docx --word-print-preview


if [[ -f rust/dt-sheets/tests/data/ha-long.xlsx ]]; then
  cp rust/dt-sheets/tests/data/ha-long.xlsx "$work/sample.xlsx"
  run_case sheets "$work/sample.xlsx"
  mkdir -p "$work/preserve-xlsx"
  DT_XLSX_SMOKE_DIR="$work/preserve-xlsx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace xlsx_preserve::tests::workbook_save_copy_keeps_chart_image_styles_hidden_and_merge -- --nocapture
  DT_XLSX_SMOKE_DIR="$work/preserve-xlsx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace xlsx_preserve::tests::formula_source_value_edit_recalculates_cross_sheet_and_keeps_formula_xml -- --nocapture
  python3 packaging/xlsx-preserve-check.py "$work/preserve-xlsx"
  run_case sheets_preserve_edited "$work/preserve-xlsx/edited.xlsx"
  run_case sheets_formula_edited "$work/preserve-xlsx/formula-edited.xlsx"
else
  echo "SMOKE: public XLSX fixture not found"
fi
mkdir -p "$work/exam"
DT_EXAM_SMOKE_DIR="$work/exam" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace complex_exam_fixture_edit_header_body_and_undo_preserves_exact_package -- --nocapture
python3 packaging/exam-docx-check.py "$work/exam"
run_case exam_table "$work/exam/exam-edited.docx" --word-table-view
DT_WORD_PAPER_SMOKE_DIR="$work/exam" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace paper_view_toolbar_edit_body_and_table_save_and_reopen -- --nocapture
python3 packaging/exam-paper-check.py "$work/exam"
run_case exam_paper "$work/exam/paper-edited.docx" --word-paper-exam-view
run_case exam_duplicate "$work/exam/exam-edited.docx" --word-duplicate-view
DT_DOC_CLIP_SMOKE_DIR="$work/exam" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace whole_doc_keyboard_copy_paste_keeps_unsaved_snapshot_and_undo_after_save -- --nocapture
python3 packaging/exam-clipboard-check.py "$work/exam"
DT_NATIVE_CLIPBOARD_SMOKE=1 cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace optional_native_html_clipboard_roundtrip_and_invalidation -- --nocapture
run_case exam_clipboard "$work/exam/clipboard-pasted.docx" --word-paper-exam-view
DT_WORD_MULTI_SMOKE_DIR="$work/exam" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::multiple_body_paragraphs_gui_click_selection_save -- --nocapture
python3 packaging/exam-multi-check.py "$work/exam"
run_case exam_multi "$work/exam/exam-multi.docx"
DT_WORD_TABLE_STRUCTURE_SMOKE_DIR="$work/ordinary-table" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::ordinary_table_gui_insert_resize_type_save -- --nocapture
python3 packaging/ordinary-table-check.py "$work/ordinary-table"
run_case ordinary_table "$work/ordinary-table/table-edited.docx" --word-table-view
DT_WORD_COLUMN_SMOKE_DIR="$work/ordinary-table" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::ordinary_column_gui_insert_delete_type_save -- --nocapture
python3 packaging/ordinary-column-check.py "$work/ordinary-table"
run_case ordinary_column "$work/ordinary-table/column-edited.docx" --word-table-view
DT_WORD_EMPTY_SMOKE_DIR="$work/empty" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::empty_paragraph_gui_body_and_cell_save -- --nocapture
python3 packaging/empty-paragraph-check.py "$work/empty"
run_case empty_body "$work/empty/empty-edited.docx"
run_case empty_cell "$work/empty/empty-edited.docx" --word-table-view
DT_WORD_DELETE_SMOKE_DIR="$work/delete" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::confirmed_table_deletion_gui_save -- --nocapture
python3 packaging/ordinary-delete-check.py "$work/delete"
run_case table_delete_preview rust/desktop/tests/data/ordinary-table.docx --word-table-delete-preview
run_case row_deleted "$work/delete/row-deleted.docx" --word-table-view
run_case column_deleted "$work/delete/column-deleted.docx" --word-table-view
DT_WORD_HORIZONTAL_SMOKE_DIR="$work/horizontal" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::horizontal_merge_split_gui_save -- --nocapture
python3 packaging/ordinary-horizontal-check.py "$work/horizontal"
run_case horizontal_merged "$work/horizontal/horizontal-merged.docx" --word-table-view
run_case horizontal_split "$work/horizontal/horizontal-split.docx" --word-table-view
DT_WORD_RECTANGLE_SMOKE_DIR="$work/rectangle" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::rectangle_merge_split_gui_save -- --nocapture
python3 packaging/ordinary-rectangle-check.py "$work/rectangle"
run_case vertical_merged "$work/rectangle/vertical-merged.docx" --word-table-view
run_case rectangle_merged "$work/rectangle/rectangle-merged.docx" --word-table-view
run_case rectangle_split "$work/rectangle/rectangle-split.docx" --word-table-view
DT_WORD_SECTION_SMOKE_DIR="$work/section" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::section_geometry_gui_save -- --nocapture
python3 packaging/imported-section-check.py "$work/section"
run_case section_edited "$work/section/section-edited.docx" --word-section-second-view
run_case section_paper "$work/section/section-edited.docx" --word-paper-section-view
DT_WORD_HF_SMOKE_DIR="$work/hf" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::hf::tests::section_hf -- --nocapture
python3 packaging/imported-hf-check.py "$work/hf"
run_case hf_picture "$work/hf/hf-edited.docx" --word-hf-last-header-view
run_case hf_section "$work/hf/hf-exam-separate.docx" --word-section-second-view
run_case hf_paper "$work/hf/hf-exam-separate.docx" --word-paper-section-view
DT_WORD_MEASURED_SMOKE_DIR="$work/measured" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace view::measured_import_tests -- --nocapture
python3 packaging/imported-measured-check.py "$work/measured"
run_case measured_paper "$work/measured/measured-edited.docx" --word-paper-measured-view
DT_WORD_STYLE_SMOKE_DIR="$work/style" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace inherited_style_measures_and_toolbar_explicit_off -- --nocapture
python3 packaging/imported-style-check.py "$work/style"
run_case style_inherited rust/desktop/tests/data/inherited-style.docx --word-paper-style-view
run_case style_direct_off "$work/style/style-edited.docx" --word-paper-style-view
mkdir -p "$work/inline"
DT_WORD_INLINE_SMOKE_DIR="$work/inline" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::images::tests -- --nocapture
python3 packaging/imported-inline-check.py "$work/inline/inline-edited.docx"
run_case inline_paper "$work/inline/inline-edited.docx" --word-paper-inline-view
run_case inline_header "$work/inline/inline-edited.docx" --word-hf-last-header-view
mkdir -p "$work/math"
DT_WORD_MATH_SMOKE_DIR="$work/math" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::math::tests -- --nocapture
python3 packaging/imported-math-check.py "$work/math/math-edited.docx"
run_case math_paper "$work/math/math-edited.docx" --word-paper-inline-view
run_case math_header "$work/math/math-edited.docx" --word-hf-last-header-view



python3 packaging/docx-smoke.py create "$work/sample.docx"
DT_WORD_SMOKE_INPUT="$work/sample.docx" DT_WORD_SMOKE_OUTPUT="$work/sample-edited.docx" \
  cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::optional_independent_fixture -- --nocapture
python3 packaging/docx-smoke.py verify "$work/sample.docx" "$work/sample-edited.docx"
run_case docs "$work/sample.docx"
run_case docs_saved "$work/sample-edited.docx"
run_case docs_table "$work/sample-edited.docx" --word-table-view

# Open the actual native dialogs and capture their frontmost windows. No file is
# chosen in these smoke cases; path and no-clobber behavior is tested separately.
run_case new_docs --new-docx
run_case native_open --open-dialog
run_case native_save --save-dialog
DT_COMPOSER_SMOKE_OUTPUT="$work/created.docx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::new_doc_entry_point_saves_and_keeps_undo_after_save -- --nocapture
python3 packaging/created-docx-check.py "$work/created.docx"
run_case created_docx "$work/created.docx"
DT_RICH_SMOKE_OUTPUT="$work/rich.docx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::rich_selection_keyboard_save_and_roundtrip -- --nocapture
python3 packaging/rich-docx-check.py "$work/rich.docx"
run_case rich_docx_saved "$work/rich.docx"
run_case rich_composer --rich-docx-preview
DT_EQUATION_SMOKE_OUTPUT="$work/equation.docx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::equation_gui_insert_edit_save_and_preserve -- --nocapture
python3 packaging/equation-docx-check.py "$work/equation.docx"
run_case equation_saved "$work/equation.docx"
run_case equation_composer --equation-docx-preview
mkdir -p "$work/picture"
DT_PICTURE_SMOKE_DIR="$work/picture" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::picture_gui_request_embed_save_and_preserve -- --nocapture
python3 packaging/picture-docx-check.py "$work/picture"
run_case picture_saved "$work/picture/picture.docx"
run_case picture_composer --image-preview "$work/picture/synthetic.png"
run_case native_image --image-dialog
DT_PAGES_SMOKE_OUTPUT="$work/pages.docx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::page_break_gui_two_pages_shared_header_footer_and_save -- --nocapture
python3 packaging/pages-docx-check.py "$work/pages.docx"
run_case pages_saved "$work/pages.docx"
run_case pages_composer --paged-docx-preview
DT_TABLE_SMOKE_OUTPUT="$work/table.docx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::table_gui_merge_insert_delete_split_and_roundtrip -- --nocapture
python3 packaging/table-docx-check.py "$work/table.docx"
run_case table_saved "$work/table.docx" --word-table-view
run_case table_composer --table-docx-preview
DT_RECT_TABLE_SMOKE_OUTPUT="$work/rectangle.docx" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::table_gui_rectangular_merge_save_reopen_and_split -- --nocapture
python3 packaging/rect-table-docx-check.py "$work/rectangle.docx"
run_case rect_table_saved "$work/rectangle.docx" --word-table-view
run_case rect_table_composer --rect-table-docx-preview
mkdir -p "$work/first-page"
DT_FIRST_PAGE_SMOKE_DIR="$work/first-page" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::different_first_page_gui_save_reopen_and_restore_hidden_parts -- --nocapture
python3 packaging/first-page-docx-check.py "$work/first-page"
run_case first_page_saved "$work/first-page/first-page.docx" --word-section-view
run_case first_page_composer --first-page-preview
mkdir -p "$work/sections"
DT_SECTIONS_SMOKE_DIR="$work/sections" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::section_break_gui_independent_headers_layout_and_numbering -- --nocapture
python3 packaging/sections-docx-check.py "$work/sections"
run_case sections_saved "$work/sections/sections.docx" --word-section-view
run_case sections_composer --sections-preview
mkdir -p "$work/linked-hf"
DT_LINKED_HF_SMOKE_DIR="$work/linked-hf" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::linked_headers_gui_preserves_text_styles_and_page_fields -- --nocapture
python3 packaging/linked-hf-docx-check.py "$work/linked-hf"
run_case linked_hf_saved "$work/linked-hf/linked.docx" --word-section-view
run_case linked_hf_composer --linked-hf-preview
mkdir -p "$work/wrapped"
DT_WRAPPED_SMOKE_DIR="$work/wrapped" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::wrapped_docx_gui_edits_second_page_and_saves_one_paragraph -- --nocapture
python3 packaging/wrapped-docx-check.py "$work/wrapped"
run_case wrapped_docx_saved "$work/wrapped/wrapped.docx"
run_case wrapped_docx_composer --wrapped-docx-preview
mkdir -p "$work/composer-body"
DT_BODY_SMOKE_DIR="$work/composer-body" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace composer::tests::body_enter_paste_soft_break_join_gui_roundtrip -- --nocapture
python3 packaging/composer-body-check.py "$work/composer-body" "$work/wrapped"
run_case composer_body_editor --body-docx-preview
run_case composer_body_split "$work/composer-body/split.docx"
run_case composer_body_joined "$work/composer-body/joined.docx"
run_case composer_wrapped_split "$work/wrapped/wrapped_split.docx"
mkdir -p "$work/imported-paragraph"
DT_IMPORTED_SMOKE_DIR="$work/imported-paragraph" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::imported_continuous_gui_cross_run_save_copy_and_reopen -- --nocapture
python3 packaging/imported-paragraph-check.py "$work/imported-paragraph"
run_case imported_paragraph_before "$work/imported-paragraph/source.docx"
run_case imported_paragraph_after "$work/imported-paragraph/edited.docx"
mkdir -p "$work/imported-format"
DT_FORMAT_SMOKE_DIR="$work/imported-format" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::imported_format_gui_select_runs_click_ribbon_save_and_reopen -- --nocapture
python3 packaging/imported-format-check.py "$work/imported-format"
run_case imported_format_before "$work/imported-format/source.docx"
run_case imported_format_after "$work/imported-format/formatted.docx"
mkdir -p "$work/imported-partial-format"
DT_PARTIAL_FORMAT_SMOKE_DIR="$work/imported-partial-format" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::imported_partial_format_gui_cross_runs_save_and_reopen -- --nocapture
python3 packaging/imported-partial-format-check.py "$work/imported-partial-format"
run_case imported_partial_before "$work/imported-partial-format/source.docx"
run_case imported_partial_after "$work/imported-partial-format/partial.docx"
mkdir -p "$work/imported-font"
DT_FONT_SMOKE_DIR="$work/imported-font" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::imported_font_gui_cross_runs_save_and_reopen -- --nocapture
python3 packaging/imported-font-align-check.py "$work/imported-font"
run_case imported_font_after "$work/imported-font/font.docx"
run_case imported_align_after "$work/imported-font/aligned.docx"
mkdir -p "$work/imported-spacing"
DT_SPACING_SMOKE_DIR="$work/imported-spacing" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::imported_spacing_gui_changes_line_and_gaps_and_reopens -- --nocapture
python3 packaging/imported-spacing-check.py "$work/imported-spacing"
run_case imported_spacing_before "$work/imported-spacing/source.docx"
run_case imported_spacing_after "$work/imported-spacing/spaced.docx"
mkdir -p "$work/imported-split"
DT_SPLIT_SMOKE_DIR="$work/imported-split" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::imported_enter_and_multiline_paste_gui_save_reopen -- --nocapture
python3 packaging/imported-split-check.py "$work/imported-split"
run_case imported_split_after "$work/imported-split/split.docx"
run_case imported_paste_after "$work/imported-split/pasted.docx"
run_case imported_join_after "$work/imported-split/joined.docx"
mkdir -p "$work/imported-soft"
DT_SOFT_SMOKE_DIR="$work/imported-soft" cargo +stable test --locked --manifest-path rust/Cargo.toml --workspace word::tests::imported_soft_break_gui_insert_type_delete_save_and_reopen -- --nocapture
python3 packaging/imported-soft-check.py "$work/imported-soft"
run_case imported_soft_after "$work/imported-soft/soft.docx"
run_case imported_soft_deleted "$work/imported-soft/joined.docx"
