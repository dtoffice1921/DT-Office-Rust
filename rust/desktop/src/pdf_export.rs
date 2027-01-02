//! Basic, paginated native PDF export of the alpha's existing text and grid model.
//! It deliberately does not claim to reproduce Office page layout, images or charts.
use crate::document::Grid;
use ironcalc::base::expressions::utils::number_to_column;
use krilla::{
    Document,
    color::rgb,
    geom::{PathBuilder, Point, Rect},
    page::PageSettings,
    paint::{Fill, Stroke},
    text::{Font, TextDirection},
};
use rustybuzz::{Face, UnicodeBuffer, shape};
use std::collections::BTreeMap;
use unicode_segmentation::UnicodeSegmentation;

type Result<T> = std::result::Result<T, String>;
const FONT: &[u8] = include_bytes!("../assets/OpenSans-Regular.ttf");
const MAX_PAGES: usize = 1000;
const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
const MAX_CELLS: i64 = 50_000;
const MARGIN: f32 = 36.;
const GRID_FONT: f32 = 10.;
const GRID_LINE: f32 = 14.;
const GRID_COLS: i32 = 6;
const GRID_LABEL: f32 = 46.;

struct TextRun {
    x: f32,
    y: f32,
    size: f32,
    value: String,
}

struct Layout {
    width: f32,
    height: f32,
    runs: Vec<TextRun>,
    boxes: Vec<(f32, f32, f32, f32)>,
}

impl Layout {
    fn new(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            runs: vec![],
            boxes: vec![],
        }
    }

    fn text(&mut self, x: f32, y: f32, size: f32, value: impl Into<String>) {
        self.runs.push(TextRun {
            x,
            y,
            size,
            value: value.into(),
        });
    }
}

fn font_face() -> Result<Face<'static>> {
    Face::from_slice(FONT, 0).ok_or("Không đọc được phông chữ PDF".into())
}

fn width(face: &Face<'_>, value: &str, size: f32) -> Result<f32> {
    let mut buffer = UnicodeBuffer::new();
    buffer.push_str(value);
    buffer.guess_segment_properties();
    let glyphs = shape(face, &[], buffer);
    if glyphs.glyph_infos().iter().any(|g| g.glyph_id == 0) {
        return Err("Có ký tự không được phông chữ PDF hỗ trợ".into());
    }
    Ok(glyphs
        .glyph_positions()
        .iter()
        .map(|g| g.x_advance as f64)
        .sum::<f64>()
        .abs() as f32
        * size
        / face.units_per_em() as f32)
}

fn wrap(face: &Face<'_>, input: &str, size: f32, max: f32) -> Result<Vec<String>> {
    if input.len() > MAX_TEXT_BYTES {
        return Err("Văn bản vượt giới hạn xuất PDF thử nghiệm".into());
    }
    let normalized = input
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "    ");
    if normalized.chars().any(|c| c.is_control() && c != '\n') {
        return Err("Văn bản chứa ký tự điều khiển không hợp lệ".into());
    }
    let mut lines = vec![];
    for paragraph in normalized.split('\n') {
        let mut current = String::new();
        for token in paragraph.split_word_bounds() {
            // Tokens fit as words when possible; very long tokens are split on
            // grapheme boundaries, never in the middle of Vietnamese accents.
            let fits = token.len() <= 1024 && width(face, token, size)? <= max;
            if fits {
                let mut candidate = current.clone();
                candidate.push_str(token);
                if width(face, &candidate, size)? > max && !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                current.push_str(token);
            } else {
                for cluster in token.graphemes(true) {
                    if cluster.len() > 1024 || width(face, cluster, size)? > max {
                        return Err("Ký tự quá rộng để xuất PDF".into());
                    }
                    let mut candidate = current.clone();
                    candidate.push_str(cluster);
                    if width(face, &candidate, size)? > max && !current.is_empty() {
                        lines.push(std::mem::take(&mut current));
                    }
                    current.push_str(cluster);
                }
            }
        }
        lines.push(current);
        if lines.len() > MAX_PAGES * 100 {
            return Err("Văn bản quá dài để xuất PDF".into());
        }
    }
    Ok(lines)
}

fn push_page(layout: Layout, pages: &mut Vec<Layout>) -> Result<()> {
    if pages.len() >= MAX_PAGES {
        return Err("Tệp PDF vượt 1.000 trang; hãy chia tài liệu thành các phần nhỏ hơn".into());
    }
    pages.push(layout);
    Ok(())
}

fn serialize(pages: Vec<Layout>) -> Result<Vec<u8>> {
    let font = Font::new(FONT.to_vec().into(), 0).ok_or("Không thể nhúng phông chữ PDF")?;
    let mut document = Document::new();
    for layout in pages {
        let settings = PageSettings::from_wh(layout.width, layout.height)
            .ok_or("Kích thước trang xuất không hợp lệ")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        if !layout.boxes.is_empty() {
            surface.set_fill(None);
            surface.set_stroke(Some(Stroke {
                paint: rgb::Color::new(174, 183, 195).into(),
                width: 0.55,
                ..Default::default()
            }));
            for (x, y, w, h) in layout.boxes {
                let rect = Rect::from_xywh(x, y, w, h).ok_or("Ô bảng không hợp lệ")?;
                let mut path = PathBuilder::new();
                path.push_rect(rect);
                surface.draw_path(&path.finish().ok_or("Không thể dựng ô bảng")?);
            }
        }
        surface.set_stroke(None);
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(25, 32, 41).into(),
            ..Default::default()
        }));
        for run in layout.runs {
            if !run.value.is_empty() {
                surface.draw_text(
                    Point::from_xy(run.x, run.y),
                    font.clone(),
                    run.size,
                    &run.value,
                    false,
                    TextDirection::Auto,
                );
            }
        }
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|e| format!("Không thể tạo PDF: {e}"))
}

pub fn text_pdf(text: &[String], slides: bool) -> Result<Vec<u8>> {
    if text
        .iter()
        .try_fold(0usize, |n, s| n.checked_add(s.len()))
        .unwrap_or(usize::MAX)
        > MAX_TEXT_BYTES
    {
        return Err("Tổng văn bản vượt giới hạn xuất PDF thử nghiệm".into());
    }
    let face = font_face()?;
    let mut pages = vec![];
    let (w, h, size, line) = if slides {
        (720., 405., 16., 23.)
    } else {
        (595.28, 841.89, 12., 18.)
    };
    for (index, content) in text.iter().enumerate() {
        let lines = wrap(&face, content, size, w - 2. * MARGIN)?;
        let top = if slides { MARGIN + 37. } else { MARGIN + size };
        let per_page = ((h - MARGIN - top) / line).floor() as usize + 1;
        for (part, chunk) in lines.chunks(per_page).enumerate() {
            let mut layout = Layout::new(w, h);
            if slides {
                layout.text(
                    MARGIN,
                    MARGIN + 14.,
                    14.,
                    format!(
                        "Trang chiếu {}{}",
                        index + 1,
                        if part > 0 { " (tiếp)" } else { "" }
                    ),
                );
            }
            for (row, value) in chunk.iter().enumerate() {
                layout.text(MARGIN, top + row as f32 * line, size, value);
            }
            push_page(layout, &mut pages)?;
        }
    }
    if pages.is_empty() {
        push_page(Layout::new(w, h), &mut pages)?;
    }
    serialize(pages)
}

fn grid_page(sheet: &str, start_col: i32, end_col: i32) -> (Layout, f32, f32) {
    let mut p = Layout::new(841.89, 595.28);
    let count = (end_col - start_col + 1) as f32;
    let cell_width = (p.width - 2. * MARGIN - GRID_LABEL) / count;
    p.text(MARGIN, 32., 13., format!("Trang tính: {sheet}"));
    p.boxes.push((MARGIN, 44., GRID_LABEL, 20.));
    p.text(MARGIN + 5., 58., GRID_FONT, "Hàng");
    for col in start_col..=end_col {
        let x = MARGIN + GRID_LABEL + (col - start_col) as f32 * cell_width;
        p.boxes.push((x, 44., cell_width, 20.));
        p.text(
            x + 5.,
            58.,
            GRID_FONT,
            number_to_column(col).unwrap_or_default(),
        );
    }
    (p, 64., cell_width)
}

pub fn grid_pdf(grid: &mut Grid) -> Result<Vec<u8>> {
    grid.commit()?;
    let face = font_face()?;
    let mut pages = vec![];
    let mut total_cells = 0i64;
    let mut total_text = 0usize;
    let all = grid.model.get_model().get_all_cells();
    for (si, sheet) in grid
        .model
        .get_worksheets_properties()
        .into_iter()
        .enumerate()
    {
        if sheet.state != "visible" {
            continue;
        }
        // The sheet name is also emitted as text and must be representable.
        width(&face, &sheet.name, 13.)?;
        // Export formatted values, not hidden sheets or the underlying formulas.
        let mut values = BTreeMap::new();
        for cell in all.iter().filter(|c| c.index == si as u32) {
            let value = grid
                .model
                .get_formatted_cell_value(cell.index, cell.row, cell.column)?;
            if !value.is_empty() {
                total_text = total_text.saturating_add(value.len());
                if total_text > MAX_TEXT_BYTES {
                    return Err("Dữ liệu bảng tính vượt giới hạn xuất PDF".into());
                }
                values.insert((cell.row, cell.column), value);
                if values.len() as i64 > MAX_CELLS {
                    return Err("Bảng tính quá lớn để xuất PDF thử nghiệm".into());
                }
            }
        }
        let first_row = values.keys().map(|(r, _)| *r).min().unwrap_or(1);
        let last_row = values.keys().map(|(r, _)| *r).max().unwrap_or(1);
        let first_col = values.keys().map(|(_, c)| *c).min().unwrap_or(1);
        let last_col = values.keys().map(|(_, c)| *c).max().unwrap_or(1);
        total_cells += (last_row - first_row + 1) as i64 * (last_col - first_col + 1) as i64;
        if total_cells > MAX_CELLS {
            return Err("Vùng xuất vượt 50.000 ô; hãy chia bảng tính thành phần nhỏ hơn".into());
        }

        for start_col in (first_col..=last_col).step_by(GRID_COLS as usize) {
            let end_col = (start_col + GRID_COLS - 1).min(last_col);
            let (mut p, mut y, cell_width) = grid_page(&sheet.name, start_col, end_col);
            for row in first_row..=last_row {
                let cells = (start_col..=end_col)
                    .map(|col| {
                        wrap(
                            &face,
                            values.get(&(row, col)).map(String::as_str).unwrap_or(""),
                            GRID_FONT,
                            cell_width - 10.,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                let row_lines = cells.iter().map(Vec::len).max().unwrap_or(1);
                let mut offset = 0;
                while offset < row_lines {
                    let available =
                        ((p.height - MARGIN - y - 8.) / GRID_LINE).floor().max(0.) as usize;
                    if available == 0 {
                        push_page(p, &mut pages)?;
                        (p, y, _) = grid_page(&sheet.name, start_col, end_col);
                        continue;
                    }
                    let take = (row_lines - offset).min(available);
                    let row_height = take as f32 * GRID_LINE + 8.;
                    p.boxes.push((MARGIN, y, GRID_LABEL, row_height));
                    p.text(
                        MARGIN + 5.,
                        y + 14.,
                        GRID_FONT,
                        if offset == 0 {
                            row.to_string()
                        } else {
                            format!("{row}…")
                        },
                    );
                    for (i, lines) in cells.iter().enumerate() {
                        let x = MARGIN + GRID_LABEL + i as f32 * cell_width;
                        p.boxes.push((x, y, cell_width, row_height));
                        for (n, line) in lines.iter().skip(offset).take(take).enumerate() {
                            p.text(x + 5., y + 14. + n as f32 * GRID_LINE, GRID_FONT, line);
                        }
                    }
                    y += row_height;
                    offset += take;
                }
            }
            push_page(p, &mut pages)?;
        }
    }
    if pages.is_empty() {
        return Err("Không có trang tính hiển thị để xuất PDF".into());
    }
    serialize(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_vietnamese_combining_graphemes_and_long_words() {
        let face = font_face().unwrap();
        let value = format!(
            "Tiếng Việt: {}{}",
            "a\u{0306}\u{0301}".repeat(25),
            "abcdefgh".repeat(30)
        );
        let lines = wrap(&face, &value, 12., 100.).unwrap();
        assert_eq!(lines.concat(), value);
        assert!(lines.iter().all(|l| width(&face, l, 12.).unwrap() <= 100.));
    }

    #[test]
    fn text_and_slide_export_pdf() {
        for slides in [false, true] {
            let pdf = text_pdf(&["Trường học Việt Nam\nVật lí nhiệt".into()], slides).unwrap();
            assert!(pdf.starts_with(b"%PDF-"));
            let parsed = hayro::hayro_syntax::Pdf::new(pdf).unwrap();
            assert_eq!(parsed.pages().len(), 1);
        }
    }

    #[test]
    fn grid_export_paginates_columns_and_long_cells() {
        let mut g = Grid::open(None, false).unwrap();
        g.model
            .set_user_input(0, 1, 1, "Kiểm tra học kỳ".into())
            .unwrap();
        g.model.set_user_input(0, 1, 7, "Cột G".into()).unwrap();
        g.model
            .set_user_input(0, 2, 1, &"Dữ liệu ".repeat(1500))
            .unwrap();
        let bytes = grid_pdf(&mut g).unwrap();
        let pdf = hayro::hayro_syntax::Pdf::new(bytes).unwrap();
        assert!(pdf.pages().len() > 2);
    }
}
