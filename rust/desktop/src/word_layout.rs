//! Non-authoritative paged layout for imported DOCX. Never writes XML.
use crate::word::{Paragraph, SectionLayout, TableLayout, WordDoc};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Text(usize),
    Fragment {
        paragraph: usize,
        start: usize,
        end: usize,
    },
    Row {
        table: usize,
        row: usize,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub margins: [u32; 4],
}
impl Geometry {
    fn new(s: Option<&SectionLayout>) -> Self {
        let (width, height) = s
            .and_then(|s| s.size)
            .filter(|(w, h)| (2000..=86400).contains(w) && (2000..=86400).contains(h))
            .unwrap_or((11906, 16838));
        let mut margins = [1440; 4];
        if let Some(s) = s {
            for (i, v) in s.margins.into_iter().enumerate() {
                margins[i] = v.map(|v| v.max(0) as u32).unwrap_or(1440);
            }
        }
        // Keep valid margins exactly. Invalid/negative/oversized pairs
        // cannot be previewed, so fall back to a bounded safe geometry.
        for (a, b, dim) in [(0, 2, height), (1, 3, width)] {
            if margins[a].saturating_add(margins[b]) > dim.saturating_sub(600) {
                margins[a] = 1440.min(dim / 4);
                margins[b] = 1440.min(dim / 4);
            }
        }
        Self {
            width,
            height,
            margins,
        }
    }
    pub fn body_width(self) -> u32 {
        self.width
            .saturating_sub(self.margins[1] + self.margins[3])
            .max(600)
    }
    pub fn body_height(self) -> u32 {
        self.height
            .saturating_sub(self.margins[0] + self.margins[2])
            .max(600)
    }
}
#[derive(Clone, Debug)]
pub struct Page {
    pub section: usize,
    pub number: u32,
    pub first: bool,
    pub geometry: Geometry,
    pub header: Option<usize>,
    pub footer: Option<usize>,
    pub items: Vec<Item>,
    pub estimated_height: u32,
    pub overfull: bool,
}
impl Page {
    pub fn contains(&self, word: &WordDoc, idx: usize) -> bool {
        self.items.iter().any(|i| match *i {
            Item::Text(p) => p == idx,
            Item::Fragment { paragraph, .. } => paragraph == idx,
            Item::Row { table, row } => word.parts[0].tables[table].rows[row]
                .cells
                .iter()
                .any(|c| c.paragraphs.contains(&idx)),
        })
    }
}
/// Heights are physical twips; line ends are Unicode scalar offsets, always
/// grapheme boundaries verified by the renderer. No XML breaks are inserted.
#[derive(Clone, Copy, Debug)]
pub struct MeasuredLine {
    pub end: usize,
    pub height: u32,
}
#[derive(Clone, Debug)]
pub struct MeasuredParagraph {
    pub lines: Vec<MeasuredLine>,
    pub before: u32,
    pub after: u32,
    pub padding: u32,
}
impl MeasuredParagraph {
    fn total(&self) -> u32 {
        self.lines.iter().fold(
            self.before
                .saturating_add(self.after)
                .saturating_add(self.padding),
            |n, l| n.saturating_add(l.height),
        )
    }
    fn valid_whole(&self, p: &Paragraph) -> bool {
        self.valid(p)
            || (p.has_equation
                && self.lines.len() == 1
                && self.lines[0].end == p.plain().chars().count()
                && self.lines[0].height > 0)
    }
    fn valid(&self, p: &Paragraph) -> bool {
        let text = p.plain();
        if self.lines.is_empty()
            || self.lines.len() > 20000
            || self
                .lines
                .last()
                .is_none_or(|l| l.end != text.chars().count())
            || self.lines.iter().any(|l| l.height == 0)
        {
            return false;
        }
        use unicode_segmentation::UnicodeSegmentation;
        let mut clusters = text.graphemes(true);
        let mut boundary = 0usize;
        let mut prior = 0usize;
        for l in &self.lines {
            if l.end <= prior {
                return false;
            }
            while boundary < l.end {
                let Some(g) = clusters.next() else {
                    return false;
                };
                boundary += g.chars().count();
            }
            if boundary != l.end {
                return false;
            }
            prior = l.end;
        }
        true
    }
}
pub fn column_widths(t: &TableLayout, available: u32) -> Vec<u32> {
    let count = t
        .rows
        .iter()
        .map(|r| r.before + r.after + r.cells.iter().map(|c| c.span).sum::<usize>())
        .max()
        .unwrap_or(1)
        .max(t.widths.len())
        .clamp(1, 512);
    let raw = (0..count)
        .map(|i| t.widths.get(i).copied().unwrap_or(1440).max(1) as u64)
        .collect::<Vec<_>>();
    let sum = raw.iter().sum::<u64>();
    raw.iter()
        .map(|v| ((v * available as u64) / sum).max(1) as u32)
        .collect()
}
pub fn cell_width(widths: &[u32], col: usize, span: usize) -> u32 {
    (col..col.saturating_add(span).min(widths.len()))
        .map(|i| widths[i])
        .sum::<u32>()
        .max(120)
}
fn text_height(word: &WordDoc, p: &Paragraph, width: u32) -> u32 {
    let effective = word.styles.paragraph(p);
    let font = p
        .runs
        .iter()
        .filter_map(|r| word.styles.run(&effective, r).half_points)
        .max()
        .unwrap_or(24) as u32
        * 10;
    let chars = (width.max(300) / (font / 2).max(50)).max(1) as usize;
    let mut lines = 0usize;
    let mut count = 0usize;
    for run in &p.runs {
        for ch in run.text.chars() {
            if ch == '\n' {
                lines = lines.saturating_add(count.div_ceil(chars).max(1));
                count = 0;
            } else {
                count = count.saturating_add(1);
            }
        }
    }
    let lines = lines
        .saturating_add(count.div_ceil(chars).max(1))
        .min(100_000) as u32;
    let spacing = effective.spacing.as_ref();
    let line = spacing
        .and_then(|s| s.auto_line())
        .map_or(1.2, |v| (v as f32 / 240.).clamp(1., 4.));
    let gaps = if effective.contextual {
        0
    } else {
        spacing.and_then(|s| s.before()).unwrap_or(0) as u32
            + spacing.and_then(|s| s.after()).unwrap_or(0) as u32
    };
    let image_height = p
        .picture_slots
        .iter()
        .map(|s| s.picture.as_ref().map_or(320, |im| im.fitted(width).1))
        .fold(0u32, u32::saturating_add);
    let unsupported = if p.picture_other || p.has_picture && p.picture_slots.is_empty() {
        320
    } else {
        0
    };
    let line_height = (font as f32 * line).ceil() as u32 + 40;
    let text = if p.has_picture && p.plain().is_empty() {
        0
    } else {
        lines
            .saturating_add(if p.has_picture {
                p.picture_slots.len() as u32
            } else {
                0
            })
            .saturating_mul(line_height)
    };
    text.saturating_add(gaps)
        .saturating_add(image_height)
        .saturating_add(unsupported)
        .saturating_add(if p.has_equation { 400 } else { 0 })
        .max(240)
}
fn row_height(
    word: &WordDoc,
    t: usize,
    r: usize,
    width: u32,
    measure: &mut impl FnMut(&Paragraph, u32) -> Option<MeasuredParagraph>,
) -> u32 {
    let body = &word.parts[0];
    let table = &body.tables[t];
    let widths = column_widths(table, width);
    let row = &table.rows[r];
    let mut col = row.before;
    let mut height = 400;
    for (ci, c) in row.cells.iter().enumerate() {
        let cw = cell_width(&widths, col, c.span)
            .saturating_sub(160)
            .max(120);
        let h = c
            .paragraphs
            .iter()
            .filter_map(|i| body.paragraphs.get(*i))
            .map(|p| {
                measure(p, cw)
                    .filter(|m| m.valid_whole(p))
                    .map_or_else(|| text_height(word, p, cw), |m| m.total())
            })
            .fold(180u32, u32::saturating_add);
        let nested = body
            .tables
            .iter()
            .any(|nested| nested.parent == Some((t, r, ci)));
        height = height.max(h.saturating_add(if nested { 360 } else { 0 }));
        col = col.saturating_add(c.span);
    }
    height
}
fn hf(word: &WordDoc, section: usize, first: bool, kind: &str) -> Option<usize> {
    let sections = &word.parts[0].sections;
    let first_variant = first && sections.get(section).is_some_and(|s| s.first_page);
    let variant = if first_variant { "first" } else { "default" };
    sections
        .iter()
        .take(section + 1)
        .rev()
        .find_map(|s| {
            s.references
                .iter()
                .find(|(k, v, _)| k == kind && v == variant)
        })
        .and_then(|(_, _, rid)| word.section_part(kind, rid))
}
fn root_table(tables: &[TableLayout], mut i: usize) -> Option<usize> {
    for _ in 0..tables.len().min(256) {
        if let Some((p, _, _)) = tables.get(i)?.parent {
            if p >= i {
                return None;
            }
            i = p;
        } else {
            return Some(i);
        }
    }
    None
}
fn push_page(
    out: &mut Vec<Page>,
    word: &WordDoc,
    section: usize,
    g: Geometry,
) -> Result<(), String> {
    let first = out.last().is_none_or(|p| p.section != section);
    let inherited = out.last().map_or(1, |p| p.number.saturating_add(1));
    let number = if first {
        word.parts[0]
            .sections
            .get(section)
            .and_then(|s| s.page_start)
            .unwrap_or(inherited)
    } else {
        inherited
    };
    if out.len() >= 2000 {
        return Err("Quá 2.000 trang xem trước; dùng chế độ Đoạn văn.".into());
    }
    out.push(Page {
        section,
        number,
        first,
        geometry: g,
        header: hf(word, section, first, "headerReference"),
        footer: hf(word, section, first, "footerReference"),
        items: vec![],
        estimated_height: 0,
        overfull: false,
    });
    Ok(())
}
#[cfg(test)]
pub fn pages(word: &WordDoc) -> Result<Vec<Page>, String> {
    pages_measured(word, |_, _| None)
}
/// A renderer supplies measured glyph rows using its font/layout engine.
/// Unknown or structurally complex blocks retain the conservative estimate.
pub fn pages_measured(
    word: &WordDoc,
    mut measure: impl FnMut(&Paragraph, u32) -> Option<MeasuredParagraph>,
) -> Result<Vec<Page>, String> {
    let b = &word.parts[0];
    if b.paragraphs.len() > 10_000 || b.tables.len() > 400 {
        return Err("Tài liệu lớn: dùng chế độ Đoạn văn/Bảng để không làm chậm.".into());
    }
    let mut mapped = HashMap::new();
    let mut anchors = BTreeMap::<usize, usize>::new();
    for (ti, t) in b.tables.iter().enumerate() {
        let Some(root) = root_table(&b.tables, ti) else {
            return Err("Không xác định được bảng lồng".into());
        };
        for row in &t.rows {
            for c in &row.cells {
                for &idx in &c.paragraphs {
                    if idx >= b.paragraphs.len() {
                        return Err("Chỉ số bảng không hợp lệ".into());
                    }
                    if mapped.insert(idx, root).is_some() {
                        return Err("Đoạn thuộc nhiều ô bảng; dùng chế độ Đoạn văn.".into());
                    }
                    let old = anchors.iter().find_map(|(&p, &t)| (t == root).then_some(p));
                    if old.is_none_or(|p| idx < p) {
                        if let Some(p) = old {
                            anchors.remove(&p);
                        }
                        anchors.insert(idx, root);
                    }
                }
            }
        }
    }
    if b.tables.iter().filter(|t| t.parent.is_none()).count() != anchors.len() {
        return Err("Có bảng chưa xác định vị trí; dùng chế độ Bảng/Đoạn văn.".into());
    }
    let mut items = vec![];
    for (idx, p) in b.paragraphs.iter().enumerate() {
        if let Some(&table) = anchors.get(&idx) {
            for row in 0..b.tables[table].rows.len() {
                items.push((idx, Item::Row { table, row }));
            }
        }
        if !p.embedded && !mapped.contains_key(&idx) {
            items.push((idx, Item::Text(idx)));
        }
    }
    let section_at = |idx: usize| {
        b.sections
            .iter()
            .position(|s| s.end_paragraph.is_none_or(|end| idx <= end))
            .unwrap_or_else(|| b.sections.len().saturating_sub(1))
    };
    let mut out = Vec::<Page>::new();
    let mut manual = false;
    for (idx, item) in items {
        let section = section_at(idx);
        let props = b.sections.get(section);
        let g = Geometry::new(props);
        let before = matches!(item,Item::Text(p) if b.paragraphs[p].page_break_before);
        let new_section = out.last().is_none_or(|p| p.section != section);
        let force = new_section || manual || before;
        let measured = if let Item::Text(p) = item {
            let p = &b.paragraphs[p];
            if p.continuous_editable()
                && !p.has_picture
                && !p.has_equation
                && !p.has_page_break
                && !p.runs.iter().any(|r| r.soft_break)
            {
                measure(p, g.body_width()).filter(|m| m.valid(p))
            } else {
                None
            }
        } else {
            None
        };
        if let (Item::Text(paragraph), Some(m)) = (item, measured) {
            let room = if force {
                g.body_height()
            } else {
                out.last().map_or(g.body_height(), |p| {
                    g.body_height().saturating_sub(p.estimated_height)
                })
            };
            if m.total() <= room {
                if force {
                    push_page(&mut out, word, section, g)?;
                }
                let page = out.last_mut().ok_or("Không tạo được trang")?;
                page.estimated_height = page.estimated_height.saturating_add(m.total());
                page.items.push(item);
            } else {
                // Pack complete measured lines into each page. Before/after
                // spacing belongs only to first/last fragments. A single
                // oversized line is displayed with an explicit warning.
                let mut line = 0usize;
                let mut start = 0usize;
                let mut needs_page = force;
                while line < m.lines.len() {
                    if needs_page || out.is_empty() {
                        push_page(&mut out, word, section, g)?;
                    }
                    let page = out.last_mut().unwrap();
                    let gap = if line == 0 { m.before } else { 0 };
                    let available = g.body_height().saturating_sub(page.estimated_height);
                    let mut used = m.padding.saturating_add(gap);
                    let mut last = line;
                    while last < m.lines.len() {
                        let next = used.saturating_add(m.lines[last].height).saturating_add(
                            if last + 1 == m.lines.len() {
                                m.after
                            } else {
                                0
                            },
                        );
                        if next > available {
                            break;
                        }
                        used = next;
                        last += 1;
                    }
                    if last == line {
                        if !page.items.is_empty() {
                            needs_page = true;
                            continue;
                        }
                        used = used.saturating_add(m.lines[line].height).saturating_add(
                            if line + 1 == m.lines.len() {
                                m.after
                            } else {
                                0
                            },
                        );
                        last += 1;
                    }
                    let end = m.lines[last - 1].end;
                    let fragment = if start == 0 && last == m.lines.len() {
                        item
                    } else {
                        Item::Fragment {
                            paragraph,
                            start,
                            end,
                        }
                    };
                    page.items.push(fragment);
                    page.estimated_height = page.estimated_height.saturating_add(used);
                    page.overfull = page.estimated_height > g.body_height();
                    line = last;
                    start = end;
                    needs_page = true;
                }
            }
            manual = false;
            continue;
        }
        let h = match item {
            Item::Text(p) => {
                let para = &b.paragraphs[p];
                if para.has_equation {
                    measure(para, g.body_width())
                        .filter(|m| m.valid_whole(para))
                        .map_or_else(|| text_height(word, para, g.body_width()), |m| m.total())
                } else {
                    text_height(word, para, g.body_width())
                }
            }
            Item::Row { table, row } => row_height(word, table, row, g.body_width(), &mut measure),
            Item::Fragment { .. } => unreachable!(),
        };
        let overflow = out.last().is_some_and(|p| {
            !p.items.is_empty() && p.estimated_height.saturating_add(h) > g.body_height()
        });
        if force || overflow {
            push_page(&mut out, word, section, g)?;
        }
        let page = out.last_mut().ok_or("Không tạo được trang")?;
        page.estimated_height = page.estimated_height.saturating_add(h);
        page.overfull = page.estimated_height > g.body_height();
        manual = matches!(item,Item::Text(p) if b.paragraphs[p].has_page_break);
        page.items.push(item);
    }
    if out.is_empty() {
        out.push(Page {
            section: 0,
            number: 1,
            first: true,
            geometry: Geometry::new(b.sections.first()),
            header: hf(word, 0, true, "headerReference"),
            footer: hf(word, 0, true, "footerReference"),
            items: vec![],
            estimated_height: 0,
            overfull: false,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAM: &[u8] = include_bytes!("../tests/data/exam-synthetic.docx");
    #[test]
    fn synthetic_exam_has_three_estimated_pages_and_real_section_numbering() {
        let w = WordDoc::open(EXAM.to_vec()).unwrap();
        let p = pages(&w).unwrap();
        assert_eq!(p.len(), 3, "{p:?}");
        assert_eq!(
            p.iter()
                .map(|p| (p.section, p.number, p.first))
                .collect::<Vec<_>>(),
            vec![(0, 1, true), (0, 2, false), (1, 1, true)]
        );
        assert_eq!(p[0].geometry, Geometry::new(w.parts[0].sections.first()));
        assert_ne!(p[0].header, p[2].header);
        assert_eq!(p[0].header, p[1].header);
        let footer = p[1].footer.unwrap();
        assert!(
            w.parts[footer]
                .paragraphs
                .iter()
                .any(|p| p.preview_page_text(2).contains("Trang 2"))
        );
        assert!(
            w.parts[p[2].header.unwrap()]
                .paragraphs
                .iter()
                .any(|p| p.plain().contains("ĐẦU TRANG ĐẦU RIÊNG"))
        );
        let after = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain().starts_with("DÒNG THÂN BÀI SAU HỘP"))
            .unwrap();
        assert!(p[1].contains(&w, after));
        let rows = p[1]
            .items
            .iter()
            .filter_map(|i| {
                if let Item::Row { table, row } = i {
                    Some((*table, *row))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(rows, vec![(0, 0), (0, 1), (0, 2)]);
        assert_eq!(
            p.iter()
                .flat_map(|p| p.items.iter())
                .filter(|i| matches!(i,Item::Text(idx) if w.parts[0].paragraphs[*idx].embedded))
                .count(),
            0
        );
    }
    #[test]
    fn long_unbroken_paragraph_is_kept_as_overflow_not_fake_xml_breaks() {
        let mut w = WordDoc::open(EXAM.to_vec()).unwrap();
        let i = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain().starts_with("DÒNG THÂN BÀI SAU HỘP"))
            .unwrap();
        let text = "Đoạn dài ".repeat(1500);
        w.edit_paragraph(0, i, text.clone(), None, None).unwrap();
        let plan = pages(&w).unwrap();
        let page = plan.iter().find(|p| p.contains(&w, i)).unwrap();
        assert!(page.overfull);
        assert_eq!(w.parts[0].paragraphs[i].plain(), text);
        assert_eq!(
            plan.iter()
                .flat_map(|p| &p.items)
                .filter(|item| **item == Item::Text(i))
                .count(),
            1
        );
        assert!(w.undo());
        assert_eq!(pages(&w).unwrap().len(), 3);
    }
    #[test]
    fn paper_view_toolbar_edit_body_and_table_save_and_reopen() {
        use crate::document::{Content, Document};
        use eframe::egui::{
            self, Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        use std::fs;
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("source.docx");
        fs::write(&source, EXAM).unwrap();
        let mut doc = Document::open(290, &source).unwrap();
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("strong".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |doc: &mut Document, events| {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 0.65, true).unwrap(),
            );
            assert!(!out.shapes.is_empty());
        };
        render(&mut doc, vec![]);
        render(&mut doc, vec![]);
        let pos = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("word-paper-button", 290u64))))
            .unwrap()
            .center();
        render(&mut doc, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            render(
                &mut doc,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        let Content::Word(w) = &doc.content else {
            panic!()
        };
        assert!(w.show_paper);
        assert_eq!(
            ctx.data(|d| d.get_temp::<usize>(Id::new(("word-paper-count", 290u64)))),
            Some(3)
        );
        let unchanged = d.path().join("unchanged.docx");
        doc.save(&unchanged).unwrap();
        assert_eq!(fs::read(unchanged).unwrap(), EXAM);
        for (old, new, grid) in [
            (
                "DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN",
                "DÒNG THÂN BÀI SAU HỘP: TRANG GIẤY",
                false,
            ),
            ("DÒNG Ô BẢNG SAU HỘP", "Ô BẢNG ĐÃ SỬA", true),
        ] {
            let Content::Word(w) = &doc.content else {
                panic!()
            };
            let idx = w.parts[0]
                .paragraphs
                .iter()
                .position(|p| p.plain() == old)
                .unwrap();
            let widget = Id::new(("word-paragraph", 290u64, 0usize, idx, grid));
            let mut state = TextEdit::load_state(&ctx, widget).unwrap();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(old.chars().count()),
            )));
            state.store(&ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
            render(&mut doc, vec![]);
            render(&mut doc, vec![Event::Text(new.into())]);
            let Content::Word(w) = &doc.content else {
                panic!()
            };
            assert_eq!(w.parts[0].paragraphs[idx].plain(), new);
            assert!(ctx.memory(|m| m.has_focus(widget)));
        }
        let saved = d.path().join("paper.docx");
        doc.save(&saved).unwrap();
        let Content::Word(w) = Document::open(291, &saved).unwrap().content else {
            panic!()
        };
        assert!(w.body_text().contains("DÒNG THÂN BÀI SAU HỘP: TRANG GIẤY"));
        assert!(w.body_text().contains("Ô BẢNG ĐÃ SỬA"));
        assert_eq!(pages(&w).unwrap().len(), 3);
        assert_eq!(fs::read(&source).unwrap(), EXAM);
        if let Some(out) = std::env::var_os("DT_WORD_PAPER_SMOKE_DIR") {
            let out = std::path::PathBuf::from(out);
            fs::create_dir_all(&out).unwrap();
            fs::copy(&source, out.join("paper-source.docx")).unwrap();
            fs::copy(&saved, out.join("paper-edited.docx")).unwrap();
        }
        // Only the two original w:t leaves are modified; all other bytes remain.
        let mut a = zip::ZipArchive::new(std::io::Cursor::new(EXAM)).unwrap();
        let mut b = zip::ZipArchive::new(std::io::Cursor::new(fs::read(saved).unwrap())).unwrap();
        use std::io::Read;
        for i in 0..a.len() {
            let mut l = a.by_index(i).unwrap();
            let mut r = b.by_index(i).unwrap();
            assert_eq!(l.name().unwrap(), r.name().unwrap());
            let name = l.name().unwrap().into_owned();
            let mut x = vec![];
            let mut y = vec![];
            l.read_to_end(&mut x).unwrap();
            r.read_to_end(&mut y).unwrap();
            if name == "word/document.xml" {
                assert_eq!(
                    String::from_utf8(y).unwrap(),
                    String::from_utf8(x)
                        .unwrap()
                        .replace(
                            "DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN",
                            "DÒNG THÂN BÀI SAU HỘP: TRANG GIẤY"
                        )
                        .replace("DÒNG Ô BẢNG SAU HỘP", "Ô BẢNG ĐÃ SỬA")
                );
            } else {
                assert_eq!(x, y, "{name}");
            }
        }
    }
}
