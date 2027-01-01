//! Structured authoring for *new* DOCX documents. Imported files remain in the
//! conservative WordDoc editor; they never pass through this serializer.
use crate::ooxml;
use quick_xml::escape::escape;
use std::{collections::HashMap, fs::File, io::Cursor, ops::Range};
use zip::ZipArchive;

type Result<T> = std::result::Result<T, String>;
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_BLOCKS: usize = 200;
pub const FONTS: [&str; 5] = ["Times New Roman", "Arial", "Calibri", "Aptos", "Open Sans"];
pub const SIZES: [u16; 13] = [8, 9, 10, 11, 12, 13, 14, 16, 18, 20, 24, 28, 36];
pub const COLORS: [(&str, &str); 6] = [
    ("Đen", "000000"),
    ("Xanh", "2458B3"),
    ("Đỏ", "B91C1C"),
    ("Lục", "13795B"),
    ("Tím", "7138A0"),
    ("Xám", "555555"),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Justify,
}
impl Align {
    fn xml(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Right => "right",
            Self::Justify => "both",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub font: usize,
    pub size: u16,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align: Align,
    pub spacing: u16,
    pub color: usize,
}
impl Default for Format {
    fn default() -> Self {
        Self {
            font: 0,
            size: 12,
            bold: false,
            italic: false,
            underline: false,
            align: Align::Left,
            spacing: 276,
            color: 0,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharStyle {
    pub font: usize,
    pub size: u16,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: usize,
}
impl From<Format> for CharStyle {
    fn from(f: Format) -> Self {
        Self {
            font: f.font,
            size: f.size,
            bold: f.bold,
            italic: f.italic,
            underline: f.underline,
            color: f.color,
        }
    }
}
impl CharStyle {
    fn put(self, f: &mut Format) {
        f.font = self.font;
        f.size = self.size;
        f.bold = self.bold;
        f.italic = self.italic;
        f.underline = self.underline;
        f.color = self.color;
    }
    fn changed(self, before: Self, after: Self, clear: bool) -> Self {
        if clear {
            return after;
        }
        Self {
            font: if before.font != after.font {
                after.font
            } else {
                self.font
            },
            size: if before.size != after.size {
                after.size
            } else {
                self.size
            },
            bold: if before.bold != after.bold {
                after.bold
            } else {
                self.bold
            },
            italic: if before.italic != after.italic {
                after.italic
            } else {
                self.italic
            },
            underline: if before.underline != after.underline {
                after.underline
            } else {
                self.underline
            },
            color: if before.color != after.color {
                after.color
            } else {
                self.color
            },
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Span {
    len: usize,
    style: CharStyle,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Para {
    pub text: String,
    pub format: Format,
    // Contiguous character-count runs covering the whole text. Empty means
    // uniform formatting from format. Positions match egui's character indices.
    spans: Vec<Span>,
}
fn push_span(out: &mut Vec<Span>, len: usize, style: CharStyle) {
    if len == 0 {
        return;
    }
    if let Some(last) = out.last_mut().filter(|r| r.style == style) {
        last.len += len;
    } else {
        out.push(Span { len, style });
    }
}
fn grapheme_boundary(text: &str, index: usize) -> bool {
    use unicode_segmentation::UnicodeSegmentation;
    index == 0
        || text
            .graphemes(true)
            .scan(0usize, |n, g| {
                *n += g.chars().count();
                Some(*n)
            })
            .any(|n| n == index)
}
impl Para {
    fn runs(&self) -> Vec<Span> {
        if self.spans.is_empty() {
            let mut out = vec![];
            push_span(&mut out, self.text.chars().count(), self.format.into());
            out
        } else {
            self.spans.clone()
        }
    }
    fn set_runs(&mut self, runs: Vec<Span>) {
        if runs.len() == 1 {
            runs[0].style.put(&mut self.format);
            self.spans.clear();
        } else {
            self.spans = runs;
        }
    }
    fn style_at(&self, i: usize) -> CharStyle {
        let mut offset = 0;
        for r in &self.spans {
            offset += r.len;
            if i < offset {
                return r.style;
            }
        }
        self.spans
            .last()
            .map(|r| r.style)
            .unwrap_or(self.format.into())
    }
    fn subset(&self, range: Range<usize>, out: &mut Vec<Span>) {
        let mut offset = 0;
        for r in self.runs() {
            let end = offset + r.len;
            let len = end.min(range.end).saturating_sub(offset.max(range.start));
            push_span(out, len, r.style);
            offset = end;
            if offset >= range.end {
                break;
            }
        }
    }
    fn apply_partial(&mut self, range: Range<usize>, before: Format, after: Format, clear: bool) {
        let len = self.text.chars().count();
        let range = range.start.min(len)..range.end.min(len);
        if range.is_empty() {
            return;
        }
        let mut out = vec![];
        self.subset(0..range.start, &mut out);
        let mut selected = vec![];
        self.subset(range.clone(), &mut selected);
        for r in selected {
            push_span(
                &mut out,
                r.len,
                r.style.changed(before.into(), after.into(), clear),
            );
        }
        self.subset(range.end..len, &mut out);
        self.set_runs(out);
    }
    fn replace_text(
        &mut self,
        text: String,
        selection: Option<Range<usize>>,
        new_caret: Option<usize>,
    ) {
        if self.text == text {
            return;
        }
        if self.spans.is_empty() {
            self.text = text;
            return;
        }
        // Prefer the actual pre-edit selection when the unchanged prefix and
        // suffix match. Otherwise compute a contiguous edit from common edges.
        let old: Vec<char> = self.text.chars().collect();
        let new: Vec<char> = text.chars().collect();
        let selection = selection.map(|r| {
            if r.is_empty() && new.len() < old.len() {
                let removed = old.len() - new.len();
                if new_caret.is_some() && new_caret == r.start.checked_sub(removed) {
                    return r.start.saturating_sub(removed)..r.start;
                }
                if new_caret == Some(r.start) {
                    return r.start..r.start.saturating_add(removed);
                }
            }
            r
        });
        let exact = selection.filter(|r| {
            r.start <= r.end
                && r.end <= old.len()
                && new.len() >= r.start + old.len() - r.end
                && old[..r.start] == new[..r.start]
                && old[r.end..] == new[new.len() - (old.len() - r.end)..]
        });
        let (prefix, suffix) = if let Some(r) = exact {
            (r.start, old.len() - r.end)
        } else {
            let p = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
            let s = old[p..]
                .iter()
                .rev()
                .zip(new[p..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            (p, s)
        };
        let mut out = vec![];
        self.subset(0..prefix, &mut out);
        let insertion_style = if prefix < old.len() - suffix {
            self.style_at(prefix)
        } else {
            self.style_at(prefix.saturating_sub(1))
        };
        push_span(&mut out, new.len() - prefix - suffix, insertion_style);
        self.subset(old.len() - suffix..old.len(), &mut out);
        self.text = text;
        if out.is_empty() {
            insertion_style.put(&mut self.format);
        }
        self.set_runs(out);
    }
    fn byte_range(&self, range: Range<usize>) -> Option<Range<usize>> {
        let len = self.text.chars().count();
        if range.start > range.end || range.end > len {
            return None;
        }
        let byte = |i| {
            self.text
                .char_indices()
                .nth(i)
                .map_or(self.text.len(), |(n, _)| n)
        };
        Some(byte(range.start)..byte(range.end))
    }
    pub fn fragment(&self, range: Range<usize>) -> Option<Self> {
        let bytes = self.byte_range(range.clone())?;
        let mut f = Self {
            text: self.text[bytes].to_owned(),
            format: self.format,
            spans: vec![],
        };
        self.style_at(range.start).put(&mut f.format);
        let mut spans = vec![];
        self.subset(range, &mut spans);
        f.set_runs(spans);
        Some(f)
    }
    // Operate strictly on the original character range. Even repeated text at
    // page seams must not cause a diff to alter formatting outside the page.
    fn replace_fragment(
        &mut self,
        range: Range<usize>,
        expected: &str,
        text: String,
        selection: Option<Range<usize>>,
        caret: Option<usize>,
    ) -> bool {
        let Some(bytes) = self.byte_range(range.clone()) else {
            return false;
        };
        if self.text[bytes.clone()] != *expected || expected == text {
            return false;
        }
        let Some(mut part) = self.fragment(range.clone()) else {
            return false;
        };
        part.replace_text(text, selection, caret);
        let len = self.text.chars().count();
        let mut runs = vec![];
        self.subset(0..range.start, &mut runs);
        for r in part.runs() {
            push_span(&mut runs, r.len, r.style);
        }
        self.subset(range.end..len, &mut runs);
        self.text.replace_range(bytes, &part.text);
        if runs.is_empty() {
            CharStyle::from(part.format).put(&mut self.format);
        }
        self.set_runs(runs);
        true
    }
    pub fn styled_text(&self) -> Vec<(&str, CharStyle)> {
        if self.spans.is_empty() {
            return vec![(&self.text, self.format.into())];
        }
        let mut iter = self.text.char_indices();
        let mut start = 0;
        let mut end = 0;
        let mut out = vec![];
        for r in &self.spans {
            for _ in 0..r.len {
                if let Some((i, c)) = iter.next() {
                    end = i + c.len_utf8();
                }
            }
            out.push((&self.text[start..end], r.style));
            start = end;
        }
        if end < self.text.len() {
            out.push((&self.text[end..], self.format.into()));
        }
        out
    }
    pub fn preview(&self, text: &str, selection: Option<Range<usize>>) -> Self {
        let mut p = self.clone();
        p.replace_text(text.to_owned(), selection, None);
        p
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<Para>,
    // Rectangular spans retain every source paragraph in its logical slot.
    // Only the anchor serializes the members, in row-major order.
    pub spans: Vec<(usize, usize, usize, usize)>, // top, left, height, width
}
impl Table {
    pub fn region(&self, r: usize, c: usize) -> (usize, usize, usize, usize) {
        self.spans
            .iter()
            .copied()
            .find(|&(a, b, h, w)| a <= r && r < a + h && b <= c && c < b + w)
            .unwrap_or((r, c, 1, 1))
    }
    pub fn runs(&self, row: usize) -> Vec<(usize, usize)> {
        let mut result = vec![];
        let mut col = 0;
        while col < self.cols {
            let (_, _, _, w) = self.region(row, col);
            result.push((col, w));
            col += w;
        }
        result
    }
    fn valid(&self) -> bool {
        if self.rows == 0
            || self.cols == 0
            || self.rows > 20
            || self.cols > 12
            || self.cells.len() != self.rows * self.cols
        {
            return false;
        }
        let mut covered = vec![false; self.cells.len()];
        for &(r, c, h, w) in &self.spans {
            if r >= self.rows
                || c >= self.cols
                || h == 0
                || w == 0
                || (h == 1 && w == 1)
                || h > self.rows - r
                || w > self.cols - c
            {
                return false;
            }
            for a in r..r + h {
                for b in c..c + w {
                    if std::mem::replace(&mut covered[a * self.cols + b], true) {
                        return false;
                    }
                }
            }
        }
        true
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableAction {
    RowBefore,
    RowAfter,
    ColBefore,
    ColAfter,
    DeleteRow,
    DeleteCol,
    MergeRight,
    MergeDown,
    Split,
}
impl TableAction {
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::RowBefore, "Hàng trên"),
        (Self::RowAfter, "Hàng dưới"),
        (Self::ColBefore, "Cột trái"),
        (Self::ColAfter, "Cột phải"),
        (Self::DeleteRow, "Xóa hàng"),
        (Self::DeleteCol, "Xóa cột"),
        (Self::MergeRight, "Gộp ô bên phải"),
        (Self::MergeDown, "Gộp ô bên dưới"),
        (Self::Split, "Tách ô"),
    ];
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(Para),
    Table(Table),
    Equation(String),
    Picture(crate::picture::Picture),
    PageBreak,
    SectionBreak(u32),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Paragraph(usize),
    Cell(usize, usize),
    Equation(usize),
    Picture(usize),
    PageBreak(usize),
    Header,
    Footer,
    FirstHeader,
    FirstFooter,
    SectionBreak(usize),
    SectionHf(u32, HfKind),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HfKind {
    Header,
    Footer,
    FirstHeader,
    FirstFooter,
}
impl HfKind {
    pub const ALL: [Self; 4] = [
        Self::Header,
        Self::Footer,
        Self::FirstHeader,
        Self::FirstFooter,
    ];
    fn index(self) -> usize {
        match self {
            Self::Header => 0,
            Self::Footer => 1,
            Self::FirstHeader => 2,
            Self::FirstFooter => 3,
        }
    }
    pub fn first(self) -> bool {
        matches!(self, Self::FirstHeader | Self::FirstFooter)
    }
    pub fn header(self) -> bool {
        matches!(self, Self::Header | Self::FirstHeader)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    A4,
    A5,
    Letter,
}
impl Paper {
    pub fn size(self) -> (u32, u32) {
        match self {
            Self::A4 => (11906, 16838),
            Self::A5 => (8391, 11906),
            Self::Letter => (12240, 15840),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionProps {
    pub header: Option<Para>,
    linked: [bool; 4],
    pub footer: Option<Para>,
    pub page_number: bool,
    pub different_first: bool,
    pub first_header: Option<Para>,
    pub first_footer: Option<Para>,
    pub first_page_number: bool,
    pub page_start: u32,
    pub restart_numbering: bool,
    pub paper: Paper,
    pub landscape: bool,
    pub margin: u32,
}
impl Default for SectionProps {
    fn default() -> Self {
        Self {
            header: None,
            linked: [false; 4],
            footer: None,
            page_number: false,
            different_first: false,
            first_header: None,
            first_footer: None,
            first_page_number: false,
            page_start: 1,
            restart_numbering: true,
            paper: Paper::A4,
            landscape: false,
            margin: 1440,
        }
    }
}
impl SectionProps {
    pub fn width_height(&self) -> (u32, u32) {
        let (w, h) = self.paper.size();
        if self.landscape { (h, w) } else { (w, h) }
    }
    fn para(&self, k: HfKind) -> Option<&Para> {
        match k {
            HfKind::Header => self.header.as_ref(),
            HfKind::Footer => self.footer.as_ref(),
            HfKind::FirstHeader => self.first_header.as_ref(),
            HfKind::FirstFooter => self.first_footer.as_ref(),
        }
    }
    fn para_mut(&mut self, k: HfKind) -> Option<&mut Para> {
        match k {
            HfKind::Header => self.header.as_mut(),
            HfKind::Footer => self.footer.as_mut(),
            HfKind::FirstHeader => self.first_header.as_mut(),
            HfKind::FirstFooter => self.first_footer.as_mut(),
        }
    }
    pub fn linked(&self, k: HfKind) -> bool {
        self.linked[k.index()]
    }
    fn para_slot(&mut self, k: HfKind) -> &mut Option<Para> {
        match k {
            HfKind::Header => &mut self.header,
            HfKind::Footer => &mut self.footer,
            HfKind::FirstHeader => &mut self.first_header,
            HfKind::FirstFooter => &mut self.first_footer,
        }
    }
    fn number(&self, k: HfKind) -> bool {
        match k {
            HfKind::Footer => self.page_number,
            HfKind::FirstFooter => self.first_page_number,
            _ => false,
        }
    }
    fn set_number(&mut self, k: HfKind, value: bool) {
        match k {
            HfKind::Footer => self.page_number = value,
            HfKind::FirstFooter => self.first_page_number = value,
            _ => {}
        }
    }
    fn ensure_first(&mut self) {
        self.different_first = true;
        for k in [HfKind::FirstHeader, HfKind::FirstFooter] {
            if !self.linked(k) {
                self.para_slot(k).get_or_insert_with(Para::default);
            }
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub blocks: Vec<Block>,
    pub last: SectionProps,
    pub sections: HashMap<u32, SectionProps>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            blocks: vec![Block::Paragraph(Para::default())],
            last: SectionProps::default(),
            sections: HashMap::new(),
        }
    }
}
impl std::ops::Deref for State {
    type Target = SectionProps;
    fn deref(&self) -> &SectionProps {
        &self.last
    }
}
impl std::ops::DerefMut for State {
    fn deref_mut(&mut self) -> &mut SectionProps {
        &mut self.last
    }
}
impl State {
    pub fn section(&self, id: u32) -> &SectionProps {
        if id == 0 {
            &self.last
        } else {
            self.sections.get(&id).expect("valid section")
        }
    }
    fn section_mut(&mut self, id: u32) -> &mut SectionProps {
        if id == 0 {
            &mut self.last
        } else {
            self.sections.get_mut(&id).expect("valid section")
        }
    }
    pub fn section_at(&self, block: usize) -> u32 {
        self.blocks
            .iter()
            .skip(block)
            .find_map(|b| {
                if let Block::SectionBreak(id) = b {
                    Some(*id)
                } else {
                    None
                }
            })
            .unwrap_or(0)
    }
    pub fn section_order(&self) -> Vec<u32> {
        self.blocks
            .iter()
            .filter_map(|b| {
                if let Block::SectionBreak(id) = b {
                    Some(*id)
                } else {
                    None
                }
            })
            .chain(std::iter::once(0))
            .collect()
    }
    // Resolve by document order, not the numeric IDs assigned when splitting.
    pub fn hf_source(&self, id: u32, k: HfKind) -> u32 {
        let order = self.section_order();
        let Some(mut i) = order.iter().position(|&s| s == id) else {
            return id;
        };
        while i > 0 && self.section(order[i]).linked(k) {
            i -= 1;
        }
        order[i]
    }
    pub fn effective_number(&self, id: u32, k: HfKind) -> bool {
        self.section(self.hf_source(id, k)).number(k)
    }
    pub fn can_link(&self, id: u32, k: HfKind) -> bool {
        let order = self.section_order();
        let Some(i) = order.iter().position(|&s| s == id) else {
            return false;
        };
        if i == 0 {
            return false;
        }
        let local = self.section(id);
        if local.linked(k) {
            return true;
        }
        let source = self.section(self.hf_source(order[i - 1], k));
        // Never silently throw away distinct text, rich formatting, or a PAGE field.
        let safe_para = local
            .para(k)
            .is_none_or(|p| *p == Para::default() || Some(p) == source.para(k));
        safe_para && (!local.number(k) || source.number(k))
    }
    pub fn section_for(&self, target: Target) -> u32 {
        match target {
            Target::SectionHf(id, _) if self.sections.contains_key(&id) => id,
            Target::Paragraph(i)
            | Target::Cell(i, _)
            | Target::Equation(i)
            | Target::Picture(i)
            | Target::PageBreak(i)
            | Target::SectionBreak(i) => self.section_at(i),
            _ => 0,
        }
    }
    pub fn hf_target(id: u32, k: HfKind) -> Target {
        if id != 0 {
            return Target::SectionHf(id, k);
        }
        match k {
            HfKind::Header => Target::Header,
            HfKind::Footer => Target::Footer,
            HfKind::FirstHeader => Target::FirstHeader,
            HfKind::FirstFooter => Target::FirstFooter,
        }
    }
    pub fn hf_kind(t: Target) -> Option<HfKind> {
        match t {
            Target::Header => Some(HfKind::Header),
            Target::Footer => Some(HfKind::Footer),
            Target::FirstHeader => Some(HfKind::FirstHeader),
            Target::FirstFooter => Some(HfKind::FirstFooter),
            Target::SectionHf(_, k) => Some(k),
            _ => None,
        }
    }
    pub fn target_for_block(&self, i: usize) -> Target {
        match &self.blocks[i] {
            Block::Paragraph(_) => Target::Paragraph(i),
            Block::Table(_) => Target::Cell(i, 0),
            Block::Equation(_) => Target::Equation(i),
            Block::Picture(_) => Target::Picture(i),
            Block::PageBreak => Target::PageBreak(i),
            Block::SectionBreak(_) => Target::SectionBreak(i),
        }
    }
}
impl State {
    pub fn para(&self, target: Target) -> Option<&Para> {
        match target {
            Target::Paragraph(i) => match self.blocks.get(i)? {
                Block::Paragraph(p) => Some(p),
                _ => None,
            },
            Target::Cell(i, j) => match self.blocks.get(i)? {
                Block::Table(t) => t.cells.get(j),
                _ => None,
            },
            Target::Equation(_)
            | Target::Picture(_)
            | Target::PageBreak(_)
            | Target::SectionBreak(_) => None,
            Target::SectionHf(id, _) if !self.sections.contains_key(&id) => None,
            t => {
                let k = Self::hf_kind(t)?;
                self.section(self.hf_source(self.section_for(t), k)).para(k)
            }
        }
    }
    pub fn para_mut(&mut self, target: Target) -> Option<&mut Para> {
        match target {
            Target::Paragraph(i) => match self.blocks.get_mut(i)? {
                Block::Paragraph(p) => Some(p),
                _ => None,
            },
            Target::Cell(i, j) => match self.blocks.get_mut(i)? {
                Block::Table(t) => t.cells.get_mut(j),
                _ => None,
            },
            Target::Equation(_)
            | Target::Picture(_)
            | Target::PageBreak(_)
            | Target::SectionBreak(_) => None,
            Target::SectionHf(id, _) if !self.sections.contains_key(&id) => None,
            t => {
                let k = Self::hf_kind(t)?;
                let source = self.hf_source(self.section_for(t), k);
                self.section_mut(source).para_mut(k)
            }
        }
    }
    pub fn targets(&self) -> Vec<Target> {
        let mut out = vec![];
        if self.first_header.is_some() {
            out.push(Target::FirstHeader);
        }
        if self.header.is_some() {
            out.push(Target::Header);
        }
        for (i, b) in self.blocks.iter().enumerate() {
            match b {
                Block::Paragraph(_) => out.push(Target::Paragraph(i)),
                Block::Table(t) => out.extend((0..t.cells.len()).map(|j| Target::Cell(i, j))),
                Block::Equation(_) => out.push(Target::Equation(i)),
                Block::Picture(_) => out.push(Target::Picture(i)),
                Block::PageBreak => out.push(Target::PageBreak(i)),
                Block::SectionBreak(id) => {
                    out.push(Target::SectionBreak(i));
                    if let Some(p) = self.sections.get(id) {
                        for k in [
                            HfKind::Header,
                            HfKind::Footer,
                            HfKind::FirstHeader,
                            HfKind::FirstFooter,
                        ] {
                            if p.para(k).is_some() {
                                out.push(Target::SectionHf(*id, k));
                            }
                        }
                    }
                }
            }
        }
        if self.footer.is_some() {
            out.push(Target::Footer);
        }
        if self.first_footer.is_some() {
            out.push(Target::FirstFooter);
        }
        out
    }
    #[cfg(test)]
    pub fn header_for_page(&self, page: usize) -> Target {
        if page == 0 && self.different_first {
            Target::FirstHeader
        } else {
            Target::Header
        }
    }
    #[cfg(test)]
    pub fn footer_for_page(&self, page: usize) -> Target {
        if page == 0 && self.different_first {
            Target::FirstFooter
        } else {
            Target::Footer
        }
    }
    #[cfg(test)]
    pub fn page_number_for(&self, page: usize) -> Option<u32> {
        let show = if page == 0 && self.different_first {
            self.first_page_number
        } else {
            self.page_number
        };
        show.then(|| self.page_start.saturating_add(page as u32))
    }
    fn valid_target(&self, target: Target) -> bool {
        match target {
            Target::Equation(i) => matches!(self.blocks.get(i), Some(Block::Equation(_))),
            Target::Picture(i) => matches!(self.blocks.get(i), Some(Block::Picture(_))),
            Target::PageBreak(i) => matches!(self.blocks.get(i), Some(Block::PageBreak)),
            Target::SectionBreak(i) => matches!(self.blocks.get(i), Some(Block::SectionBreak(_))),
            Target::SectionHf(id, k) => self
                .sections
                .get(&id)
                .is_some_and(|p| (!k.first() || p.different_first) && self.para(target).is_some()),
            Target::FirstHeader | Target::FirstFooter => {
                self.different_first && self.para(target).is_some()
            }
            _ => self.para(target).is_some(),
        }
    }
    fn media_mem(&self) -> usize {
        self.blocks
            .iter()
            .filter_map(|b| {
                if let Block::Picture(p) = b {
                    Some(p.mem())
                } else {
                    None
                }
            })
            .sum()
    }
    fn mem(&self) -> usize {
        self.blocks.len() * 64
            + self
                .blocks
                .iter()
                .filter_map(|b| {
                    if let Block::Equation(s) = b {
                        Some(s.len())
                    } else {
                        None
                    }
                })
                .sum::<usize>()
            + self
                .targets()
                .into_iter()
                .filter_map(|t| self.para(t))
                .map(|p| p.text.len() + 96 + p.spans.len() * std::mem::size_of::<Span>())
                .sum::<usize>()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewPage {
    pub blocks: Vec<usize>,
    // Only for paragraphs split between visual pages; never serialized.
    pub fragments: HashMap<usize, Range<usize>>,
    pub manual_start: Option<usize>,
    pub section_start: Option<usize>,
    pub section: u32,
    pub section_page: usize,
    pub number: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct PreviewLine {
    pub end: usize,
    pub height: f32,
    pub newline: bool,
}
impl State {
    #[cfg(test)]
    pub fn preview_pages(&self, heights: &[f32], body_height: f32) -> Vec<PreviewPage> {
        self.preview_pages_by(heights, |_| body_height)
    }
    pub fn preview_pages_by(
        &self,
        heights: &[f32],
        body_height: impl Fn(u32) -> f32,
    ) -> Vec<PreviewPage> {
        self.preview_pages_with_lines(heights, &[], body_height)
    }
    pub fn preview_pages_with_lines(
        &self,
        heights: &[f32],
        lines: &[Vec<PreviewLine>],
        body_height: impl Fn(u32) -> f32,
    ) -> Vec<PreviewPage> {
        let mut out = vec![];
        let mut page = PreviewPage {
            section: self.section_at(0),
            ..Default::default()
        };
        let mut used = 0.;
        for (i, block) in self.blocks.iter().enumerate() {
            if matches!(block, Block::SectionBreak(_)) {
                out.push(page);
                page = PreviewPage {
                    section: self.section_at(i + 1),
                    section_start: Some(i),
                    ..Default::default()
                };
                used = 0.;
                continue;
            }
            if matches!(block, Block::PageBreak) {
                let section = page.section;
                out.push(page);
                page = PreviewPage {
                    section,
                    manual_start: Some(i),
                    ..Default::default()
                };
                used = 0.;
                continue;
            }
            let h = heights.get(i).copied().unwrap_or(36.).max(1.);
            let limit = body_height(page.section).max(1.);
            if let (Block::Paragraph(p), Some(rows)) = (block, lines.get(i)) {
                // Verify full coverage; malformed/overlarge measured layouts
                // fall back to the intact, unsplit editor rather than lose text.
                let len = p.text.chars().count();
                const PAD: f32 = 24.;
                let total = rows.iter().map(|r| r.height).sum::<f32>() + PAD;
                if rows.len() > 1
                    && rows.len() <= 20_000
                    && rows.last().is_some_and(|r| r.end == len)
                    && rows.windows(2).all(|w| w[0].end <= w[1].end)
                    && rows.iter().all(|r| r.height.is_finite() && r.height > 0.)
                    && used + total > limit
                {
                    let mut first = 0;
                    while first < rows.len() {
                        let start = if first == 0 { 0 } else { rows[first - 1].end };
                        // A terminal empty row is already displayed by the
                        // trailing newline on the preceding fragment.
                        if start == len && first > 0 {
                            break;
                        }
                        let mut end = first;
                        let mut height = 0.;
                        while end < rows.len() {
                            let next = height + rows[end].height;
                            // Egui renders an extra blank row when a fragment
                            // ends in a real newline. Reserve that space.
                            let extra = if rows[end].newline && end + 1 < rows.len() {
                                rows[end + 1].height
                            } else {
                                0.
                            };
                            if used + next + extra + PAD > limit {
                                break;
                            }
                            height = next;
                            end += 1;
                        }
                        if end == first {
                            if !page.blocks.is_empty() {
                                let section = page.section;
                                out.push(page);
                                page = PreviewPage {
                                    section,
                                    ..Default::default()
                                };
                                used = 0.;
                                continue;
                            }
                            // A single oversized visual line still stays intact.
                            height = rows[first].height;
                            end = first + 1;
                        }
                        let range = start..rows[end - 1].end;
                        page.blocks.push(i);
                        if first != 0 || end != rows.len() {
                            page.fragments.insert(i, range);
                        }
                        used += height
                            + PAD
                            + if rows[end - 1].newline && end < rows.len() {
                                rows[end].height
                            } else {
                                0.
                            };
                        first = end;
                        if first < rows.len() && rows[first - 1].end < len {
                            let section = page.section;
                            out.push(page);
                            page = PreviewPage {
                                section,
                                ..Default::default()
                            };
                            used = 0.;
                        }
                    }
                    continue;
                }
            }
            if !page.blocks.is_empty() && used + h > body_height(page.section).max(1.) {
                let section = page.section;
                out.push(page);
                page = PreviewPage {
                    section,
                    ..Default::default()
                };
                used = 0.;
            }
            page.blocks.push(i);
            used += h;
        }
        out.push(page);
        let mut prev = None;
        let mut n = 0;
        let mut local = 0;
        for p in &mut out {
            let props = self.section(p.section);
            if prev != Some(p.section) {
                local = 0;
                n = if prev.is_none() || props.restart_numbering {
                    props.page_start
                } else {
                    n + 1
                };
            } else {
                local += 1;
                n += 1;
            }
            p.section_page = local;
            p.number = n;
            prev = Some(p.section);
        }
        out
    }
    pub fn page_hf(&self, p: &PreviewPage, header: bool) -> Target {
        let first = p.section_page == 0 && self.section(p.section).different_first;
        Self::hf_target(
            p.section,
            match (header, first) {
                (true, true) => HfKind::FirstHeader,
                (true, false) => HfKind::Header,
                (false, true) => HfKind::FirstFooter,
                _ => HfKind::Footer,
            },
        )
    }
    pub fn show_number(&self, p: &PreviewPage) -> bool {
        self.effective_number(p.section, Self::hf_kind(self.page_hf(p, false)).unwrap())
    }
}
pub struct Composer {
    pub state: State,
    pub active: Target,
    pub selection: Option<Range<usize>>,
    pub request_picture: bool,
    pub table_message: String,
    pub preview_heights: Vec<f32>,
    pub preview_geometry: Option<(f32, f32)>,
    pub fragment_focus: Option<(usize, usize)>,
    pub reset_body_focus: bool,
    pub body_notice: String,
    pub picture_textures: HashMap<usize, (std::sync::Arc<Vec<u8>>, eframe::egui::TextureHandle)>,
    pub ribbon: usize,
    pub rows: usize,
    pub cols: usize,
    undo: Vec<State>,
    redo: Vec<State>,
}
impl Default for Composer {
    fn default() -> Self {
        Self {
            state: State::default(),
            active: Target::Paragraph(0),
            selection: None,
            request_picture: false,
            table_message: String::new(),
            preview_heights: vec![],
            preview_geometry: None,
            fragment_focus: None,
            reset_body_focus: false,
            body_notice: String::new(),
            picture_textures: HashMap::new(),
            ribbon: 0,
            rows: 2,
            cols: 2,
            undo: vec![],
            redo: vec![],
        }
    }
}
impl Composer {
    fn normalize(&mut self) {
        if !self.state.valid_target(self.active) {
            self.selection = None;
            self.active = self
                .state
                .targets()
                .into_iter()
                .find(|&t| self.state.valid_target(t))
                .unwrap_or(Target::Paragraph(0));
        }
    }
    fn push(stack: &mut Vec<State>, s: State) {
        stack.push(s);
        while stack.len() > 32
            || stack.iter().map(|s| s.mem() + s.media_mem()).sum::<usize>() > 64 * 1024 * 1024
        {
            stack.remove(0);
        }
    }
    pub fn change(&mut self, action: impl FnOnce(&mut State)) -> bool {
        let old = self.state.clone();
        action(&mut self.state);
        if self.state.mem() > MAX_BYTES || self.state.media_mem() > crate::picture::MAX_MEDIA_BYTES
        {
            self.state = old;
            return false;
        }
        if self.state == old {
            return false;
        }
        Self::push(&mut self.undo, old);
        self.redo.clear();
        self.normalize();
        true
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else {
            return false;
        };
        self.reset_body_focus |= self.state.blocks.len() != prev.blocks.len();
        Self::push(&mut self.redo, std::mem::replace(&mut self.state, prev));
        self.preview_geometry = None;
        self.fragment_focus = None;
        self.selection = None;
        self.normalize();
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.reset_body_focus |= self.state.blocks.len() != next.blocks.len();
        Self::push(&mut self.undo, std::mem::replace(&mut self.state, next));
        self.preview_geometry = None;
        self.fragment_focus = None;
        self.selection = None;
        self.normalize();
        true
    }
    pub fn format(&self) -> Format {
        self.state.para(self.active).map_or(Format::default(), |p| {
            let mut f = p.format;
            if let Some(r) = &self.selection {
                p.style_at(r.start).put(&mut f);
            }
            f
        })
    }
    #[cfg(test)]
    pub fn apply_format(&mut self, f: Format) -> bool {
        let target = self.active;
        self.change(|s| {
            if let Some(p) = s.para_mut(target) {
                p.format = f;
                p.spans.clear();
            }
        })
    }
    pub fn apply_ribbon(&mut self, before: Format, after: Format, clear: bool) -> bool {
        let target = self.active;
        let selection = self.selection.clone();
        self.change(|s| {
            if let Some(p) = s.para_mut(target) {
                if let Some(r) = selection.filter(|r| !r.is_empty()) {
                    p.apply_partial(r, before, after, clear);
                } else {
                    let len = p.text.chars().count();
                    if len == 0 {
                        CharStyle::from(after).put(&mut p.format);
                    } else {
                        p.apply_partial(0..len, before, after, clear);
                    }
                }
                // Paragraph-level properties remain independent of text selection.
                if before.align != after.align {
                    p.format.align = after.align;
                }
                if before.spacing != after.spacing {
                    p.format.spacing = after.spacing;
                }
            }
        })
    }
    pub fn edit_text(&mut self, target: Target, text: String) -> bool {
        self.edit_text_at(target, text, None)
    }
    pub fn edit_text_at(&mut self, target: Target, text: String, new_caret: Option<usize>) -> bool {
        let old = self.state.para(target).map_or(0, |p| p.text.len());
        if self
            .state
            .mem()
            .saturating_sub(old)
            .saturating_add(text.len())
            > MAX_BYTES
        {
            return false;
        }
        let selection = if self.active == target {
            self.selection.clone()
        } else {
            None
        };
        self.change(|s| {
            if let Some(p) = s.para_mut(target) {
                p.replace_text(text, selection, new_caret);
            }
        })
    }
    pub fn edit_fragment(
        &mut self,
        block: usize,
        range: Range<usize>,
        expected: &str,
        text: String,
        selection: Option<Range<usize>>,
        caret: Option<usize>,
    ) -> bool {
        let target = Target::Paragraph(block);
        let start = range.start;
        let new_caret = caret
            .unwrap_or_else(|| text.chars().count())
            .min(text.chars().count());
        let mut edited = false;
        let changed = self.change(|s| {
            if let Some(p) = s.para_mut(target) {
                edited = p.replace_fragment(range, expected, text, selection, Some(new_caret));
            }
        });
        if changed && edited {
            self.active = target;
            self.selection = Some(start + new_caret..start + new_caret);
            self.fragment_focus = Some((block, start + new_caret));
            self.preview_geometry = None;
        }
        changed && edited
    }
    fn set_body_caret(&mut self, block: usize, caret: usize) {
        self.active = Target::Paragraph(block);
        self.selection = Some(caret..caret);
        self.fragment_focus = Some((block, caret));
        self.preview_geometry = None;
        self.preview_heights.clear();
    }
    // A real paragraph separator is a Block boundary, not a character in
    // a paragraph. Retain the exact text/style on either side of the selection.
    pub fn split_body(&mut self, block: usize, range: Range<usize>, insert: &str) -> Result<()> {
        let insert = insert.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<&str> = insert.split('\n').collect();
        if !(2..=64).contains(&lines.len())
            || !insert.chars().all(xml_char)
            || self.state.blocks.len() + lines.len() - 1 > MAX_BLOCKS
            || insert.len() > MAX_BYTES
        {
            return Err("Vượt giới hạn đoạn hoặc ký tự không hợp lệ".into());
        }
        let p = self
            .state
            .para(Target::Paragraph(block))
            .ok_or("Không còn đoạn")?;
        let len = p.text.chars().count();
        if range.start > range.end
            || range.end > len
            || !grapheme_boundary(&p.text, range.start)
            || !grapheme_boundary(&p.text, range.end)
        {
            return Err("Vùng chọn đoạn không hợp lệ".into());
        }
        let prefix = p
            .fragment(0..range.start)
            .ok_or("Vùng trước không hợp lệ")?;
        let suffix = p.fragment(range.end..len).ok_or("Vùng sau không hợp lệ")?;
        let style = p.style_at(if range.is_empty() {
            range.start.saturating_sub(1)
        } else {
            range.start
        });
        let mut parts = Vec::with_capacity(lines.len());
        for (i, line) in lines.iter().enumerate() {
            let mut next = Para {
                text: String::new(),
                format: p.format,
                spans: vec![],
            };
            style.put(&mut next.format);
            let mut runs = vec![];
            if i == 0 {
                next.text.push_str(&prefix.text);
                for r in prefix.runs() {
                    push_span(&mut runs, r.len, r.style);
                }
            }
            next.text.push_str(line);
            push_span(&mut runs, line.chars().count(), style);
            if i + 1 == lines.len() {
                next.text.push_str(&suffix.text);
                for r in suffix.runs() {
                    push_span(&mut runs, r.len, r.style);
                }
            }
            next.set_runs(runs);
            parts.push(Block::Paragraph(next));
        }
        let next = block + parts.len() - 1;
        let caret = lines.last().unwrap().chars().count();
        if !self.change(|s| {
            s.blocks.splice(block..=block, parts);
        }) {
            return Err("Không thể tách đoạn: vượt giới hạn tài liệu".into());
        }
        self.set_body_caret(next, caret);
        Ok(())
    }
    // Join only adjacent real body paragraphs. Keep the first paragraph's
    // alignment and spacing; reject incompatible paragraph-level properties.
    pub fn join_body(&mut self, first: usize) -> Result<()> {
        let second = first.checked_add(1).ok_or("Không có đoạn kế")?;
        let a = self
            .state
            .para(Target::Paragraph(first))
            .ok_or("Không ghép qua bảng, ảnh hoặc ngắt phần/trang")?;
        let b = self
            .state
            .para(Target::Paragraph(second))
            .ok_or("Không ghép qua bảng, ảnh hoặc ngắt phần/trang")?;
        if a.format.align != b.format.align || a.format.spacing != b.format.spacing {
            return Err("Hai đoạn khác căn/giãn dòng; giữ nguyên".into());
        }
        let caret = a.text.chars().count();
        let mut p = a.clone();
        p.text.push_str(&b.text);
        if !grapheme_boundary(&p.text, caret) {
            return Err("Không ghép giữa cụm Unicode".into());
        }
        let mut runs = a.runs();
        for r in b.runs() {
            push_span(&mut runs, r.len, r.style);
        }
        p.set_runs(runs);
        if !self.change(|s| {
            s.blocks.splice(first..=second, [Block::Paragraph(p)]);
        }) {
            return Err("Không thể ghép đoạn".into());
        }
        self.set_body_caret(first, caret);
        Ok(())
    }
    // At a preview-fragment seam, delete the real neighboring grapheme in
    // the same paragraph. Only true paragraph start/end can join blocks.
    pub fn body_boundary_delete(
        &mut self,
        block: usize,
        caret: usize,
        backward: bool,
    ) -> Result<()> {
        let p = self
            .state
            .para(Target::Paragraph(block))
            .ok_or("Không còn đoạn")?;
        let len = p.text.chars().count();
        if caret > len || !grapheme_boundary(&p.text, caret) {
            return Err("Vị trí con trỏ không hợp lệ".into());
        }
        if backward && caret == 0 {
            return self.join_body(block.checked_sub(1).ok_or("Đầu tài liệu")?);
        }
        if !backward && caret == len {
            return self.join_body(block);
        }
        use unicode_segmentation::UnicodeSegmentation;
        let mut boundaries = vec![0];
        for g in p.text.graphemes(true) {
            boundaries.push(boundaries.last().unwrap() + g.chars().count());
        }
        let i = boundaries
            .binary_search(&caret)
            .map_err(|_| "Vị trí con trỏ không hợp lệ")?;
        let range = if backward {
            boundaries[i - 1]..caret
        } else {
            caret..boundaries[i + 1]
        };
        let expected = p.fragment(range.clone()).ok_or("Không còn cụm chữ")?.text;
        let size = range.len();
        if self.edit_fragment(
            block,
            range,
            &expected,
            String::new(),
            Some(0..size),
            Some(0),
        ) {
            Ok(())
        } else {
            Err("Không thể xóa cụm chữ".into())
        }
    }
    pub fn active_section(&self) -> u32 {
        self.state.section_for(self.active)
    }
    pub fn active_props(&self) -> &SectionProps {
        self.state.section(self.active_section())
    }
    pub fn set_layout(&mut self, paper: Paper, landscape: bool, margin: u32) -> bool {
        let id = self.active_section();
        let changed = self.change(|s| {
            let p = s.section_mut(id);
            p.paper = paper;
            p.landscape = landscape;
            p.margin = margin;
        });
        if changed {
            self.preview_geometry = None;
        }
        changed
    }
    fn insert_index(&self) -> usize {
        match self.active {
            Target::Paragraph(i)
            | Target::Cell(i, _)
            | Target::Equation(i)
            | Target::Picture(i)
            | Target::PageBreak(i)
            | Target::SectionBreak(i) => i + 1,
            Target::SectionHf(id, _) => self
                .state
                .blocks
                .iter()
                .position(|b| matches!(b,Block::SectionBreak(sid) if *sid==id))
                .unwrap_or(self.state.blocks.len()),
            _ => self.state.blocks.len(),
        }
        .min(self.state.blocks.len())
    }
    pub fn insert_para(&mut self) -> bool {
        if self.state.blocks.len() >= MAX_BLOCKS {
            return false;
        }
        let i = self.insert_index();
        let f = self.format();
        let changed = self.change(|s| {
            s.blocks.insert(
                i,
                Block::Paragraph(Para {
                    text: String::new(),
                    format: f,
                    spans: vec![],
                }),
            )
        });
        self.active = Target::Paragraph(i);
        self.selection = None;
        changed
    }
    pub fn insert_table(&mut self, rows: usize, cols: usize) -> bool {
        if rows == 0 || cols == 0 || rows > 20 || cols > 12 || self.state.blocks.len() >= MAX_BLOCKS
        {
            return false;
        }
        let i = self.insert_index();
        let f = self.format();
        let changed = self.change(|s| {
            s.blocks.insert(
                i,
                Block::Table(Table {
                    rows,
                    cols,
                    cells: vec![
                        Para {
                            text: String::new(),
                            format: f,
                            spans: vec![],
                        };
                        rows * cols
                    ],
                    spans: vec![],
                }),
            )
        });
        self.active = Target::Cell(i, 0);
        self.selection = None;
        changed
    }
    /// Only explicit empty row/column deletion is permitted. Never discard
    /// a merged member or its formatting to make a structural edit fit.
    pub fn table_edit(&mut self, action: TableAction) -> Result<bool> {
        use TableAction::*;
        let Target::Cell(i, j) = self.active else {
            return Err("Chọn một ô trong bảng.".into());
        };
        let Some(Block::Table(original)) = self.state.blocks.get(i) else {
            return Err("Không tìm thấy bảng.".into());
        };
        if !original.valid() || j >= original.cells.len() {
            return Err("Bảng không hợp lệ.".into());
        }
        let mut t = original.clone();
        let (mut r, mut c) = (j / t.cols, j % t.cols);
        let (top, left, height, width) = t.region(r, c);
        let empty = Para {
            format: self.format(),
            ..Default::default()
        };
        match action {
            RowBefore | RowAfter => {
                if t.rows >= 20 {
                    return Err("Tối đa 20 hàng trong Alpha.".into());
                }
                let k = if action == RowBefore {
                    top
                } else {
                    top + height
                };
                if t.spans.iter().any(|&(a, _, h, _)| a < k && k < a + h) {
                    return Err("Vị trí hàng cắt qua ô gộp dọc; tách ô trước.".into());
                }
                t.cells.splice(k * t.cols..k * t.cols, vec![empty; t.cols]);
                for (a, _, _, _) in &mut t.spans {
                    if *a >= k {
                        *a += 1;
                    }
                }
                t.rows += 1;
                r = k;
            }
            DeleteRow => {
                if t.rows <= 1 {
                    return Err("Bảng phải còn ít nhất một hàng.".into());
                }
                if t.cells[r * t.cols..(r + 1) * t.cols]
                    .iter()
                    .any(|p| !p.text.is_empty())
                {
                    return Err("Hàng còn nội dung. Xóa chữ có chủ ý trước khi xóa hàng.".into());
                }
                if t.spans.iter().any(|&(a, _, h, _)| a <= r && r < a + h) {
                    return Err("Hàng thuộc ô gộp; tách ô trước.".into());
                }
                t.cells.drain(r * t.cols..(r + 1) * t.cols);
                for (a, _, _, _) in &mut t.spans {
                    if *a > r {
                        *a -= 1;
                    }
                }
                t.rows -= 1;
                r = r.min(t.rows - 1);
            }
            ColBefore | ColAfter => {
                if t.cols >= 12 {
                    return Err("Tối đa 12 cột trong Alpha.".into());
                }
                let k = if action == ColBefore {
                    left
                } else {
                    left + width
                };
                if t.spans.iter().any(|&(_, a, _, n)| a < k && k < a + n) {
                    return Err("Vị trí cột cắt qua ô gộp ở hàng khác; tách ô trước.".into());
                }
                for row in (0..t.rows).rev() {
                    t.cells.insert(row * t.cols + k, empty.clone());
                }
                for (_, a, _, _) in &mut t.spans {
                    if *a >= k {
                        *a += 1;
                    }
                }
                t.cols += 1;
                c = k;
            }
            DeleteCol => {
                if t.cols <= 1 {
                    return Err("Bảng phải còn ít nhất một cột.".into());
                }
                if t.spans.iter().any(|&(_, a, _, n)| a <= c && c < a + n) {
                    return Err("Cột thuộc ô gộp; tách ô trước.".into());
                }
                if (0..t.rows).any(|row| !t.cells[row * t.cols + c].text.is_empty()) {
                    return Err("Cột còn nội dung. Xóa chữ có chủ ý trước khi xóa cột.".into());
                }
                for row in (0..t.rows).rev() {
                    t.cells.remove(row * t.cols + c);
                }
                for (_, a, _, _) in &mut t.spans {
                    if *a > c {
                        *a -= 1;
                    }
                }
                t.cols -= 1;
                c = c.min(t.cols - 1);
            }
            MergeRight | MergeDown => {
                let next = if action == MergeRight {
                    if left + width >= t.cols {
                        return Err("Không còn ô bên phải để gộp.".into());
                    }
                    let b = t.region(top, left + width);
                    if b.0 != top || b.1 != left + width || b.2 != height {
                        return Err("Hai ô phải cùng chiều cao, không tạo hình chữ L.".into());
                    }
                    b
                } else {
                    if top + height >= t.rows {
                        return Err("Không còn ô bên dưới để gộp.".into());
                    }
                    let b = t.region(top + height, left);
                    if b.0 != top + height || b.1 != left || b.3 != width {
                        return Err("Hai ô phải cùng chiều rộng, không tạo hình chữ L.".into());
                    }
                    b
                };
                t.spans
                    .retain(|&a| a != (top, left, height, width) && a != next);
                t.spans.push(if action == MergeRight {
                    (top, left, height, width + next.3)
                } else {
                    (top, left, height + next.2, width)
                });
                r = top;
                c = left;
            }
            Split => {
                if height == 1 && width == 1 {
                    return Err("Ô đang chọn chưa gộp.".into());
                }
                t.spans.retain(|&a| a != (top, left, height, width));
                r = top;
                c = left;
            }
        }
        if !t.valid() {
            return Err("Không thể sửa cấu trúc bảng an toàn.".into());
        }
        let target = Target::Cell(i, r * t.cols + c);
        let changed = self.change(|s| s.blocks[i] = Block::Table(t));
        if !changed {
            return Err("Bảng vượt giới hạn tài liệu Alpha.".into());
        }
        self.active = target;
        self.selection = None;
        Ok(true)
    }
    pub fn insert_equation(&mut self) -> bool {
        if self.state.blocks.len() >= MAX_BLOCKS {
            return false;
        }
        let i = self.insert_index();
        let changed = self.change(|s| s.blocks.insert(i, Block::Equation(r"\frac{a}{b}".into())));
        if changed {
            self.active = Target::Equation(i);
            self.selection = None;
        }
        changed
    }
    pub fn edit_equation(&mut self, index: usize, source: String) -> bool {
        if source.len() > 4096 {
            return false;
        }
        self.change(|s| {
            if let Some(Block::Equation(v)) = s.blocks.get_mut(index) {
                *v = source;
            }
        })
    }
    pub fn insert_picture(&mut self, pic: crate::picture::Picture) -> bool {
        if self.state.blocks.len() >= MAX_BLOCKS {
            return false;
        }
        let i = self.insert_index();
        let changed = self.change(|s| s.blocks.insert(i, Block::Picture(pic)));
        if changed {
            self.active = Target::Picture(i);
            self.selection = None;
        }
        changed
    }
    pub fn picture_width(&mut self, i: usize, width: u32) -> bool {
        self.change(|s| {
            if let Some(Block::Picture(p)) = s.blocks.get_mut(i) {
                p.width_twips = width.clamp(120, 14400);
            }
        })
    }
    pub fn insert_page_break(&mut self) -> bool {
        let i = self.insert_index();
        let append = i == self.state.blocks.len();
        if self.state.blocks.len() + 1 + usize::from(append) > MAX_BLOCKS {
            return false;
        }
        let f = self.format();
        let changed = self.change(|s| {
            s.blocks.insert(i, Block::PageBreak);
            if append {
                s.blocks.push(Block::Paragraph(Para {
                    text: String::new(),
                    format: f,
                    spans: vec![],
                }));
            }
        });
        if changed {
            self.active = if append {
                Target::Paragraph(i + 1)
            } else {
                Target::PageBreak(i)
            };
            self.selection = None;
        }
        changed
    }
    pub fn insert_section_break(&mut self) -> bool {
        if !matches!(
            self.active,
            Target::Paragraph(_)
                | Target::Cell(_, _)
                | Target::Equation(_)
                | Target::Picture(_)
                | Target::PageBreak(_)
        ) {
            return false;
        }
        let i = self.insert_index();
        let after = self.active_section();
        let append = i == self.state.blocks.len();
        if self.state.sections.len() >= 20
            || self.state.blocks.len() + 1 + usize::from(append) > MAX_BLOCKS
        {
            return false;
        }
        let id = self.state.sections.keys().copied().max().unwrap_or(0) + 1;
        let props = self.state.section(after).clone();
        let f = self.format();
        let changed = self.change(|s| {
            s.sections.insert(id, props);
            s.blocks.insert(i, Block::SectionBreak(id));
            s.section_mut(after).restart_numbering = false;
            if append {
                s.blocks.push(Block::Paragraph(Para {
                    format: f,
                    ..Default::default()
                }));
            }
        });
        if changed {
            self.active = self.state.target_for_block(i + 1);
            self.selection = None;
            self.preview_geometry = None;
        }
        changed
    }
    pub fn delete_block(&mut self) -> bool {
        let i = match self.active {
            Target::Paragraph(i)
            | Target::Cell(i, _)
            | Target::Equation(i)
            | Target::Picture(i)
            | Target::PageBreak(i) => i,
            _ => return false,
        };
        let changed = self.change(|s| {
            if i < s.blocks.len() {
                s.blocks.remove(i);
            }
            if s.blocks.is_empty() || matches!(s.blocks.last(), Some(Block::SectionBreak(_))) {
                s.blocks.push(Block::Paragraph(Para::default()));
            }
        });
        self.selection = None;
        self.normalize();
        changed
    }
    fn select_hf(&mut self, k: HfKind) -> bool {
        let id = self.active_section();
        let changed = self.change(|s| {
            if k.first() {
                s.section_mut(id).ensure_first();
            }
            let source = s.hf_source(id, k);
            s.section_mut(source)
                .para_slot(k)
                .get_or_insert_with(Para::default);
        });
        self.active = State::hf_target(id, k);
        self.selection = None;
        changed
    }
    pub fn select_header(&mut self) -> bool {
        self.select_hf(HfKind::Header)
    }
    pub fn select_footer(&mut self) -> bool {
        self.select_hf(HfKind::Footer)
    }
    pub fn select_first_header(&mut self) -> bool {
        self.select_hf(HfKind::FirstHeader)
    }
    pub fn select_first_footer(&mut self) -> bool {
        self.select_hf(HfKind::FirstFooter)
    }
    pub fn effective_number(&self, k: HfKind) -> bool {
        self.state.effective_number(self.active_section(), k)
    }
    pub fn toggle_hf_link(&mut self, k: HfKind) -> bool {
        let id = self.active_section();
        if !self.state.can_link(id, k) {
            return false;
        }
        let linked = self.state.section(id).linked(k);
        let changed = self.change(|s| {
            if linked {
                let source = s.section(s.hf_source(id, k));
                let para = source.para(k).cloned().or_else(|| Some(Para::default()));
                let number = source.number(k);
                let local = s.section_mut(id);
                local.linked[k.index()] = false;
                *local.para_slot(k) = para;
                local.set_number(k, number);
            } else {
                let local = s.section_mut(id);
                local.linked[k.index()] = true;
                *local.para_slot(k) = None;
                local.set_number(k, false);
                let source = s.hf_source(id, k);
                s.section_mut(source)
                    .para_slot(k)
                    .get_or_insert_with(Para::default);
            }
        });
        if changed {
            self.selection = None;
            let target = State::hf_target(id, k);
            if self.state.valid_target(target) {
                self.active = target;
            }
        }
        changed
    }
    pub fn toggle_page_number(&mut self) -> bool {
        let id = self.active_section();
        // Linked footer PAGE is shared. Require unlink to change it, so a
        // toolbar click does not silently change all preceding sections.
        if self.state.section(id).linked(HfKind::Footer) {
            return false;
        }
        self.change(|s| {
            let p = s.section_mut(id);
            p.page_number = !p.page_number;
            if p.page_number {
                p.footer.get_or_insert_with(Para::default);
            }
        })
    }
    pub fn toggle_different_first(&mut self) -> bool {
        let id = self.active_section();
        let changed = self.change(|s| {
            let p = s.section_mut(id);
            if p.different_first {
                p.different_first = false;
            } else {
                p.ensure_first();
            }
        });
        if changed && State::hf_kind(self.active).is_some_and(|k| k.first()) {
            self.active = State::hf_target(id, HfKind::Header);
            self.normalize();
        }
        self.selection = None;
        changed
    }
    pub fn toggle_first_page_number(&mut self) -> bool {
        let id = self.active_section();
        if self.state.section(id).linked(HfKind::FirstFooter) {
            return false;
        }
        self.change(|s| {
            let p = s.section_mut(id);
            p.ensure_first();
            p.first_page_number = !p.first_page_number;
        })
    }
    pub fn set_page_start(&mut self, n: u32) -> bool {
        if n > 999999 {
            return false;
        }
        let id = self.active_section();
        self.change(|s| {
            let p = s.section_mut(id);
            p.page_start = n;
            p.restart_numbering = true;
        })
    }
    pub fn continue_numbering(&mut self) -> bool {
        let id = self.active_section();
        if self.state.section_order().first() == Some(&id) {
            return false;
        }
        self.change(|s| s.section_mut(id).restart_numbering = false)
    }
    pub fn body_text(&self) -> String {
        self.state
            .blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(p) => p.text.clone(),
                Block::Equation(source) => crate::equation::linear(source),
                Block::Picture(pic) => format!("[Ảnh: {}]", pic.name),
                Block::PageBreak | Block::SectionBreak(_) => String::new(),
                Block::Table(t) => t
                    .cells
                    .chunks(t.cols)
                    .map(|r| {
                        r.iter()
                            .map(|p| p.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\t")
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn save(&self, out: &mut File) -> Result<()> {
        let s = &self.state;
        let order = s.section_order();
        if order.len() != s.sections.len() + 1
            || order
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != order.len()
            || order
                .iter()
                .any(|&id| id != 0 && !s.sections.contains_key(&id))
        {
            return Err("Cấu trúc section không hợp lệ".into());
        }
        if order.iter().any(|&id| s.section(id).page_start > 999999) {
            return Err("Số trang bắt đầu vượt giới hạn Alpha.".into());
        }
        if s.mem() > MAX_BYTES
            || s.media_mem() > crate::picture::MAX_MEDIA_BYTES
            || s.blocks.is_empty()
            || s.blocks.len() > MAX_BLOCKS
        {
            return Err("Tài liệu mới vượt giới hạn Alpha".into());
        }
        let mut body = String::new();
        let mut changes = HashMap::new();
        let mut rels = String::new();
        let mut types = String::new();
        let mut media = HashMap::new();
        let mut ordinal = 0;
        for (index, block) in s.blocks.iter().enumerate() {
            let props = s.section(s.section_at(index));
            let (w, h) = props.width_height();
            let width = w.saturating_sub(props.margin * 2);
            match block {
                Block::Paragraph(p) => body.push_str(&body_paragraph(p)?),
                Block::Equation(source) => body.push_str(&crate::equation::paragraph(source)?),
                Block::Picture(pic) => {
                    let n = index + 1;
                    let filename = format!("dtimage{n}.{}", pic.extension);
                    body.push_str(&pic.drawing(n, width, h.saturating_sub(props.margin * 2)));
                    rels.push_str(&format!(r#"<Relationship Id="rIdDTImage{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{filename}"/>"#));
                    types.push_str(&format!(
                        r#"<Override PartName="/word/media/{filename}" ContentType="{}"/>"#,
                        pic.mime()
                    ));
                    media.insert(format!("word/media/{filename}"), pic.bytes.clone());
                }
                Block::Table(t) => body.push_str(&table(t, width)?),
                Block::PageBreak => body.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#),
                Block::SectionBreak(_) => {
                    let sect = section_xml(
                        props,
                        ordinal,
                        order.len() > 1,
                        &mut rels,
                        &mut types,
                        &mut changes,
                    )?;
                    body.push_str(&format!("<w:p><w:pPr>{sect}</w:pPr></w:p>"));
                    ordinal += 1;
                }
            }
        }
        let section = section_xml(
            &s.last,
            ordinal,
            order.len() > 1,
            &mut rels,
            &mut types,
            &mut changes,
        )?;
        let bytes = include_bytes!("../assets/blank.docx");
        let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
        let mut doc = ooxml::read(&mut z, "word/document.xml")?;
        let start = doc.find("<w:sectPr>").ok_or("Mẫu thiếu thông tin trang")?;
        let end = doc.find("</w:sectPr>").ok_or("Mẫu thiếu thông tin trang")? + "</w:sectPr>".len();
        doc.replace_range(start..end, &section);
        if !doc.contains("<w:p/>") {
            return Err("Mẫu DOCX không hợp lệ".into());
        }
        changes.insert("word/document.xml".into(), doc.replacen("<w:p/>", &body, 1));
        if !rels.is_empty() {
            let part = "word/_rels/document.xml.rels";
            changes.insert(
                part.into(),
                ooxml::read(&mut z, part)?
                    .replace("</Relationships>", &(rels + "</Relationships>")),
            );
            let part = "[Content_Types].xml";
            changes.insert(
                part.into(),
                ooxml::read(&mut z, part)?.replace("</Types>", &(types + "</Types>")),
            );
        }
        ooxml::write_with_media(bytes, changes, media, out)
    }
}
fn section_xml(
    s: &SectionProps,
    ordinal: usize,
    multi: bool,
    rels: &mut String,
    types: &mut String,
    changes: &mut HashMap<String, String>,
) -> Result<String> {
    let mut section = String::from("<w:sectPr>");
    // First-page references remain in the file even when titlePg is
    // turned off. They are inactive, not discarded; Word can re-enable.
    for (k, kind, variant, number) in [
        (HfKind::Header, "header", "default", 1),
        (HfKind::FirstHeader, "header", "first", 2),
        (HfKind::Footer, "footer", "default", 1),
        (HfKind::FirstFooter, "footer", "first", 2),
    ] {
        // OOXML inherits each omitted reference from the preceding section.
        if s.linked(k) {
            if ordinal == 0 || s.para(k).is_some() || s.number(k) {
                return Err(
                    "Liên kết đầu/chân trang không hợp lệ; giữ nguyên tệp thay vì bỏ dữ liệu"
                        .into(),
                );
            }
            continue;
        }
        let para = s.para(k);
        let extra = s.number(k);
        if para.is_none() && !extra && !multi {
            continue;
        }
        let id = if number == 1 {
            if kind == "header" {
                "rIdHeader"
            } else {
                "rIdFooter"
            }
        } else if kind == "header" {
            "rIdFirstHeader"
        } else {
            "rIdFirstFooter"
        };
        let id = if ordinal == 0 {
            id.to_owned()
        } else {
            format!("{id}S{}", ordinal + 1)
        };
        let filename_number = ordinal * 2 + number;
        let root = if kind == "header" { "hdr" } else { "ftr" };
        let mut content = match para {
            Some(p) => paragraphs(p)?,
            None => "<w:p/>".into(),
        };
        if extra {
            let cached = s.page_start + u32::from(number == 1 && s.different_first);
            content.push_str(&format!(r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:fldSimple w:instr=" PAGE " w:dirty="true"><w:r><w:t>{cached}</w:t></w:r></w:fldSimple></w:p>"#));
        }
        section.push_str(&format!(
            r#"<w:{kind}Reference w:type="{variant}" r:id="{id}"/>"#
        ));
        rels.push_str(&format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{kind}{filename_number}.xml"/>"#));
        types.push_str(&format!(r#"<Override PartName="/word/{kind}{filename_number}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"/>"#));
        changes.insert(format!("word/{kind}{filename_number}.xml"),format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{root} xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{content}</w:{root}>"#));
    }
    if multi {
        section.push_str(r#"<w:type w:val="nextPage"/>"#);
    }
    let (w, h) = s.width_height();
    let orientation = if s.landscape { "landscape" } else { "portrait" };
    let m = s.margin;
    section.push_str(&format!(r#"<w:pgSz w:w="{w}" w:h="{h}" w:orient="{orientation}"/><w:pgMar w:top="{m}" w:right="{m}" w:bottom="{m}" w:left="{m}" w:header="360" w:footer="360" w:gutter="0"/>"#));
    if ordinal == 0 || s.restart_numbering {
        section.push_str(&format!(r#"<w:pgNumType w:start="{}"/>"#, s.page_start));
    }
    if s.different_first {
        section.push_str("<w:titlePg/>");
    }
    section.push_str("</w:sectPr>");
    Ok(section)
}
fn xml_char(c: char) -> bool {
    matches!(c as u32,0x9|0xA|0xD|0x20..=0xD7FF|0xE000..=0xFFFD|0x10000..=0x10FFFF)
}
fn run_xml(text: &str, f: CharStyle) -> Result<String> {
    run_xml_content(text, f, false)
}
fn run_xml_content(text: &str, f: CharStyle, line_break: bool) -> Result<String> {
    let font = FONTS.get(f.font).ok_or("Phông chữ không hợp lệ")?;
    let color = COLORS.get(f.color).ok_or("Màu không hợp lệ")?.1;
    let size = f.size.clamp(8, 72) * 2;
    let mut fmt = format!(
        r#"<w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:eastAsia="{font}" w:cs="{font}"/>"#
    );
    if f.bold {
        fmt.push_str("<w:b/>");
    }
    if f.italic {
        fmt.push_str("<w:i/>");
    }
    fmt.push_str(&format!(
        r#"<w:color w:val="{color}"/><w:sz w:val="{size}"/><w:szCs w:val="{size}"/>"#
    ));
    if f.underline {
        fmt.push_str(r#"<w:u w:val="single"/>"#);
    }
    let mut out = format!("<w:r><w:rPr>{fmt}</w:rPr>");
    if line_break {
        out.push_str("<w:br/>");
    } else {
        for (i, segment) in text.split('\t').enumerate() {
            if i > 0 {
                out.push_str("<w:tab/>");
            }
            out.push_str(&format!(
                r#"<w:t xml:space="preserve">{}</w:t>"#,
                escape(segment)
            ));
        }
    }
    out.push_str("</w:r>");
    Ok(out)
}
// New body blocks are true paragraphs. Embedded line breaks in a block
// come from Shift+Enter and are written as w:br, not a second w:p.
fn body_paragraph(p: &Para) -> Result<String> {
    if !p.text.chars().all(xml_char) {
        return Err("Văn bản chứa ký tự XML không hợp lệ".into());
    }
    let align = p.format.align.xml();
    let spacing = p.format.spacing.clamp(240, 480);
    let mut out = format!(
        r#"<w:p><w:pPr><w:spacing w:line="{spacing}" w:lineRule="auto"/><w:jc w:val="{align}"/></w:pPr>"#
    );
    let mut prev_cr = false;
    for (text, style) in p.styled_text() {
        let mut pending = String::new();
        for c in text.chars() {
            if c == '\n' && prev_cr {
                prev_cr = false;
                continue;
            }
            prev_cr = c == '\r';
            if c == '\r' || c == '\n' {
                if !pending.is_empty() {
                    out.push_str(&run_xml(&pending, style)?);
                    pending.clear();
                }
                // Derive a run with the exact character style on the break.
                out.push_str(&run_xml_content("", style, true)?);
            } else {
                pending.push(c);
            }
        }
        if !pending.is_empty() {
            out.push_str(&run_xml(&pending, style)?);
        }
    }
    if p.text.is_empty() {
        out.push_str(&run_xml("", p.format.into())?);
    }
    out.push_str("</w:p>");
    Ok(out)
}
fn paragraphs(p: &Para) -> Result<String> {
    if !p.text.chars().all(xml_char) {
        return Err("Văn bản chứa ký tự XML không hợp lệ".into());
    }
    let align = p.format.align.xml();
    let spacing = p.format.spacing.clamp(240, 480);
    let opening = format!(
        r#"<w:p><w:pPr><w:spacing w:line="{spacing}" w:lineRule="auto"/><w:jc w:val="{align}"/></w:pPr>"#
    );
    let mut out = opening.clone();
    let mut prev_cr = false;
    let mut pending = String::new();
    for (text, style) in p.styled_text() {
        for c in text.chars() {
            if c == '\n' && prev_cr {
                prev_cr = false;
                continue;
            }
            prev_cr = c == '\r';
            if c == '\n' || c == '\r' {
                if !pending.is_empty() {
                    out.push_str(&run_xml(&pending, style)?);
                    pending.clear();
                }
                out.push_str("</w:p>");
                out.push_str(&opening);
            } else {
                pending.push(c);
            }
        }
        if !pending.is_empty() {
            out.push_str(&run_xml(&pending, style)?);
            pending.clear();
        }
    }
    if p.text.is_empty() {
        out.push_str(&run_xml("", p.format.into())?);
    }
    out.push_str("</w:p>");
    Ok(out)
}
fn table(t: &Table, width: u32) -> Result<String> {
    if !t.valid() {
        return Err("Kích thước bảng không hợp lệ".into());
    }
    let cell = (width / t.cols as u32).max(1);
    let mut out = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="{width}" w:type="dxa"/><w:tblBorders>"#);
    for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
        out.push_str(&format!(
            r#"<w:{side} w:val="single" w:sz="4" w:color="808080"/>"#
        ));
    }
    out.push_str("</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>");
    for _ in 0..t.cols {
        out.push_str(&format!(r#"<w:gridCol w:w="{cell}"/>"#));
    }
    out.push_str("</w:tblGrid>");
    for r in 0..t.rows {
        out.push_str("<w:tr>");
        for (c, n) in t.runs(r) {
            let w = cell * n as u32;
            out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/>"#));
            let (top, left, h, w) = t.region(r, c);
            if n > 1 {
                out.push_str(&format!(r#"<w:gridSpan w:val="{n}"/>"#));
            }
            if h > 1 {
                if r == top {
                    out.push_str(r#"<w:vMerge w:val="restart"/>"#);
                } else {
                    out.push_str(r#"<w:vMerge/>"#);
                }
            }
            out.push_str("</w:tcPr>");
            if r == top {
                for a in top..top + h {
                    for p in &t.cells[a * t.cols + left..a * t.cols + left + w] {
                        out.push_str(&paragraphs(p)?);
                    }
                }
            } else {
                out.push_str("<w:p/>");
            }
            out.push_str("</w:tc>");
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek};
    #[test]
    fn table_structure_safe_and_undo() {
        use TableAction::*;
        let mut c = Composer::default();
        assert!(c.insert_table(2, 3));
        c.edit_text(Target::Cell(1, 0), "Hàng đầu".into());
        c.edit_text(Target::Cell(1, 1), "Định dạng".into());
        c.active = Target::Cell(1, 1);
        c.apply_format(Format {
            bold: true,
            italic: true,
            color: 2,
            ..Default::default()
        });
        c.active = Target::Cell(1, 0);
        let original = c.state.clone();
        assert!(c.table_edit(DeleteRow).is_err());
        assert!(c.table_edit(DeleteCol).is_err());
        assert_eq!(c.state, original);
        assert!(c.table_edit(MergeRight).unwrap());
        let merged = c.state.clone();
        let Block::Table(t) = &c.state.blocks[1] else {
            panic!()
        };
        assert_eq!(t.runs(0), vec![(0, 2), (2, 1)]);
        assert_eq!(t.runs(1), vec![(0, 1), (1, 1), (2, 1)]);
        assert!(c.table_edit(DeleteCol).is_err());
        c.active = Target::Cell(1, 4);
        assert!(c.table_edit(ColBefore).is_err());
        assert_eq!(c.state, merged);
        c.active = Target::Cell(1, 0);
        assert!(c.table_edit(ColAfter).unwrap());
        assert_eq!(c.active, Target::Cell(1, 2));
        assert!(c.table_edit(DeleteCol).unwrap());
        assert_eq!(c.state, merged);
        c.active = Target::Cell(1, 0);
        assert!(c.table_edit(RowBefore).unwrap());
        assert_eq!(c.active, Target::Cell(1, 0));
        assert!(c.table_edit(DeleteRow).unwrap());
        assert_eq!(c.state, merged);
        c.active = Target::Cell(1, 1);
        assert!(c.table_edit(Split).unwrap());
        assert_eq!(c.state, original);
        assert!(c.undo());
        assert_eq!(c.state, merged);
        assert!(c.redo());
        assert_eq!(c.state, original);
        let Block::Table(mut t) = c.state.blocks[1].clone() else {
            panic!()
        };
        t.spans = vec![(0, 0, 1, 2), (0, 1, 1, 2)];
        assert!(table(&t, 9000).is_err());
    }
    #[test]
    fn rectangular_table_spans_preserve_all_cells_and_reject_conflicts() {
        use TableAction::*;
        let mut c = Composer::default();
        c.insert_table(3, 3);
        for j in 0..9 {
            c.edit_text(Target::Cell(1, j), format!("Ô {j}"));
        }
        let original = c.state.clone();
        c.active = Target::Cell(1, 0);
        c.table_edit(MergeRight).unwrap();
        let horizontal = c.state.clone();
        assert!(c.table_edit(MergeDown).is_err()); // L-shape rejected
        assert_eq!(c.state, horizontal);
        c.active = Target::Cell(1, 3);
        c.table_edit(MergeRight).unwrap();
        c.active = Target::Cell(1, 0);
        c.table_edit(MergeDown).unwrap();
        let rect = c.state.clone();
        let Block::Table(t) = &c.state.blocks[1] else {
            panic!()
        };
        assert_eq!(t.spans, vec![(0, 0, 2, 2)]);
        assert_eq!(t.region(1, 1), (0, 0, 2, 2));
        assert_eq!(t.runs(1), vec![(0, 2), (2, 1)]);
        c.active = Target::Cell(1, 5);
        assert!(c.table_edit(RowBefore).is_err()); // intersects vertical span
        c.active = Target::Cell(1, 7);
        assert!(c.table_edit(ColBefore).is_err()); // intersects horizontal span
        assert_eq!(c.state, rect);
        c.active = Target::Cell(1, 4);
        c.table_edit(RowBefore).unwrap(); // insert above entire selected span
        let Block::Table(t) = &c.state.blocks[1] else {
            panic!()
        };
        assert_eq!(t.spans, vec![(1, 0, 2, 2)]);
        c.table_edit(DeleteRow).unwrap();
        assert_eq!(c.state, rect);
        c.active = Target::Cell(1, 4);
        c.table_edit(Split).unwrap();
        assert_eq!(c.state, original);
        assert!(c.undo());
        assert_eq!(c.state, rect);
        assert!(c.redo());
        assert_eq!(c.state, original);
        // Two adjacent vertical merges may also merge horizontally.
        c.active = Target::Cell(1, 0);
        c.table_edit(MergeDown).unwrap();
        c.active = Target::Cell(1, 1);
        c.table_edit(MergeDown).unwrap();
        c.active = Target::Cell(1, 3);
        c.table_edit(MergeRight).unwrap();
        assert_eq!(c.state, rect);
    }
    #[test]
    fn table_gui_rectangular_merge_save_reopen_and_split() {
        use eframe::egui::{self, Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rectangle.docx");
        let mut doc = crate::document::Document::new(16, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(Target::Paragraph(0), "Bảng gộp dọc".into());
        c.insert_table(3, 3);
        for (j, text) in ["A1", "B1", "C1", "A2", "B2", "C2", "A3", "B3", "C3"]
            .into_iter()
            .enumerate()
        {
            c.edit_text(Target::Cell(1, j), text.into());
        }
        c.active = Target::Cell(1, 4);
        c.apply_format(Format {
            bold: true,
            italic: true,
            ..Default::default()
        });
        c.active = Target::Cell(1, 0);
        c.ribbon = 1;
        let original = c.state.clone();
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("strong".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024., 768.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.65, true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        let click_id = |doc: &mut crate::document::Document, key: Id| {
            render(doc, RawInput::default());
            render(doc, RawInput::default());
            let pos = ctx.data(|d| d.get_temp::<Rect>(key)).unwrap().center();
            render(
                doc,
                RawInput {
                    events: vec![Event::PointerMoved(pos)],
                    ..Default::default()
                },
            );
            for pressed in [true, false] {
                render(
                    doc,
                    RawInput {
                        events: vec![Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                );
            }
        };
        let cell = |doc: &mut crate::document::Document, j| {
            click_id(doc, Id::new(("compose-rect", 16u64, Target::Cell(1, j))))
        };
        let button = |doc: &mut crate::document::Document, label: &str| {
            click_id(doc, Id::new(("table-action", 16u64, label)))
        };
        cell(&mut doc, 0);
        button(&mut doc, "Gộp ô bên phải");
        cell(&mut doc, 3);
        button(&mut doc, "Gộp ô bên phải");
        cell(&mut doc, 0);
        button(&mut doc, "Gộp ô bên dưới");
        render(&mut doc, RawInput::default());
        render(&mut doc, RawInput::default());
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        let Block::Table(t) = &c.state.blocks[1] else {
            panic!()
        };
        assert_eq!(t.spans, vec![(0, 0, 2, 2)]);
        let merged = c.state.clone();
        let page = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("page-rect", 16u64, 0usize))))
            .unwrap();
        let (tw, th) = c.state.width_height();
        assert!(
            (page.width() - tw as f32 * 0.65 / 15.).abs() < 16.,
            "{page:?}"
        );
        assert!(
            (page.height() - th as f32 * 0.65 / 15.).abs() < 25.,
            "{page:?}"
        );
        // Member originally in row two remains editable through its real field.
        cell(&mut doc, 4);
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.active, Target::Cell(1, 4));
        doc.save(&path).unwrap();
        button(&mut doc, "Tách ô");
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.state, original);
        assert!(c.undo());
        assert_eq!(c.state, merged);
        assert!(c.redo());
        assert_eq!(c.state, original);
        assert!(c.undo());
        let mut z = ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let xml = ooxml::read(&mut z, "word/document.xml").unwrap();
        assert_eq!(xml.matches("w:gridSpan w:val=\"2\"").count(), 2);
        assert_eq!(xml.matches("<w:vMerge w:val=\"restart\"/>").count(), 1);
        assert_eq!(xml.matches("<w:vMerge/>").count(), 1);
        for text in ["A1", "B1", "C1", "A2", "B2", "C2", "A3", "B3", "C3"] {
            assert_eq!(xml.matches(&format!(">{text}<")).count(), 1);
        }
        drop(z);
        let crate::document::Content::Word(mut w) =
            crate::document::Document::open(17, &path).unwrap().content
        else {
            panic!()
        };
        for text in ["A1", "B1", "A2", "B2"] {
            assert!(w.body_text().contains(text));
        }
        let original_bytes = std::fs::read(&path).unwrap();
        let p = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "B2")
            .unwrap();
        assert!(w.edit_run(0, p, 0, "B2 sửa".into()).unwrap());
        let copy = dir.path().join("rectangle-copy.docx");
        w.save(
            &mut std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&copy)
                .unwrap(),
        )
        .unwrap();
        let mut before = ZipArchive::new(Cursor::new(&original_bytes)).unwrap();
        let mut after = ZipArchive::new(File::open(&copy).unwrap()).unwrap();
        let names: Vec<_> = before
            .file_names()
            .map(|n| n.unwrap().into_owned())
            .collect();
        assert_eq!(before.len(), after.len());
        for name in names {
            let mut b = vec![];
            let mut a = vec![];
            before.by_name(&name).unwrap().read_to_end(&mut b).unwrap();
            after.by_name(&name).unwrap().read_to_end(&mut a).unwrap();
            if name == "word/document.xml" {
                assert_eq!(
                    String::from_utf8(a).unwrap(),
                    xml.replace(">B2<", ">B2 sửa<")
                );
            } else {
                assert_eq!(a, b, "{name}");
            }
        }
        assert_eq!(std::fs::read(&path).unwrap(), original_bytes);
        if let Some(dest) = std::env::var_os("DT_RECT_TABLE_SMOKE_OUTPUT") {
            std::fs::copy(&path, dest).unwrap();
        }
    }
    #[test]
    fn table_gui_merge_insert_delete_split_and_roundtrip() {
        use eframe::egui::{self, Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("merged.docx");
        let mut doc = crate::document::Document::new(14, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(Target::Paragraph(0), "Bảng kiểm thử".into());
        c.insert_table(2, 3);
        c.edit_text(Target::Cell(1, 0), "Đầu".into());
        c.edit_text(Target::Cell(1, 1), "Cuối".into());
        c.active = Target::Cell(1, 1);
        c.apply_format(Format {
            bold: true,
            ..Default::default()
        });
        c.active = Target::Cell(1, 0);
        c.ribbon = 1;
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("strong".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024., 768.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.8, true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        let click_id = |doc: &mut crate::document::Document, key: Id| {
            render(doc, RawInput::default());
            render(doc, RawInput::default());
            let pos = ctx.data(|d| d.get_temp::<Rect>(key)).unwrap().center();
            render(
                doc,
                RawInput {
                    events: vec![Event::PointerMoved(pos)],
                    ..Default::default()
                },
            );
            for pressed in [true, false] {
                render(
                    doc,
                    RawInput {
                        events: vec![Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                );
            }
        };
        let click = |doc: &mut crate::document::Document, label: &str| {
            click_id(doc, Id::new(("table-action", 14u64, label)))
        };
        click_id(
            &mut doc,
            Id::new(("compose-rect", 14u64, Target::Cell(1, 0))),
        );
        click(&mut doc, "Gộp ô bên phải");
        {
            let crate::document::Content::Composer(c) = &doc.content else {
                panic!()
            };
            let Block::Table(t) = &c.state.blocks[1] else {
                panic!()
            };
            assert_eq!(t.spans, vec![(0, 0, 1, 2)]);
        }
        click(&mut doc, "Xóa hàng");
        {
            let crate::document::Content::Composer(c) = &doc.content else {
                panic!()
            };
            assert!(c.table_message.contains("còn nội dung"));
        }
        click(&mut doc, "Cột phải");
        // The inserted column is empty; remove it through the UI.
        click(&mut doc, "Xóa cột");
        click_id(
            &mut doc,
            Id::new(("compose-rect", 14u64, Target::Cell(1, 0))),
        );
        click(&mut doc, "Hàng dưới");
        {
            let crate::document::Content::Composer(c) = &mut doc.content else {
                panic!()
            };
            let Block::Table(t) = &c.state.blocks[1] else {
                panic!()
            };
            assert_eq!((t.rows, t.cols), (3, 3));
        }
        click_id(
            &mut doc,
            Id::new(("compose-rect", 14u64, Target::Cell(1, 1))),
        );
        {
            let crate::document::Content::Composer(c) = &doc.content else {
                panic!()
            };
            assert_eq!(c.active, Target::Cell(1, 1));
        }
        click(&mut doc, "Tách ô");
        {
            let crate::document::Content::Composer(c) = &mut doc.content else {
                panic!()
            };
            let Block::Table(t) = &c.state.blocks[1] else {
                panic!()
            };
            assert!(t.spans.is_empty());
            assert!(c.undo());
        }
        doc.save(&path).unwrap();
        {
            let crate::document::Content::Composer(c) = &mut doc.content else {
                panic!()
            };
            let state = c.state.clone();
            assert!(c.redo());
            assert!(c.undo());
            assert_eq!(c.state, state);
        }
        let mut z = ZipArchive::new(File::open(&path).unwrap()).unwrap();
        let xml = ooxml::read(&mut z, "word/document.xml").unwrap();
        assert_eq!(xml.matches("<w:tr>").count(), 3);
        assert_eq!(xml.matches("<w:tc>").count(), 8);
        assert_eq!(xml.matches("w:gridSpan w:val=\"2\"").count(), 1);
        assert!(xml.contains("Đầu") && xml.contains("Cuối") && xml.contains("<w:b/>"));
        drop(z);
        let crate::document::Content::Word(w) =
            crate::document::Document::open(15, &path).unwrap().content
        else {
            panic!()
        };
        assert!(w.body_text().contains("Đầu") && w.body_text().contains("Cuối"));
        if let Some(dest) = std::env::var_os("DT_TABLE_SMOKE_OUTPUT") {
            std::fs::copy(&path, dest).unwrap();
        }
    }
    #[test]
    fn preview_plan_keeps_every_block_and_authoritative_manual_breaks() {
        let mut s = State::default();
        s.blocks = vec![
            Block::Paragraph(Para::default()),
            Block::Paragraph(Para::default()),
            Block::PageBreak,
            Block::PageBreak,
            Block::Paragraph(Para::default()),
        ];
        let pages = s.preview_pages(&[60., 60., 0., 0., 200.], 100.);
        assert_eq!(pages.len(), 4);
        assert_eq!(pages[0].blocks, vec![0]);
        assert_eq!(pages[1].blocks, vec![1]);
        assert!(pages[2].blocks.is_empty());
        assert_eq!(pages[2].manual_start, Some(2));
        assert_eq!(pages[3].manual_start, Some(3));
        assert_eq!(pages[3].blocks, vec![4]);
    }
    #[test]
    fn repeated_section_insert_keeps_stable_props_and_blocks_destructive_delete() {
        let mut c = Composer::default();
        c.edit_text(Target::Paragraph(0), "A".into());
        c.select_header();
        c.edit_text(c.active, "A header".into());
        c.active = Target::Paragraph(0);
        c.set_page_start(9);
        assert!(c.insert_section_break());
        c.edit_text(c.active, "C".into());
        c.select_header();
        c.edit_text(c.active, "C header".into());
        c.active = Target::Paragraph(0);
        assert!(c.insert_section_break());
        assert_eq!(c.state.section_order(), vec![2, 1, 0]);
        assert_eq!(c.state.section(2).header.as_ref().unwrap().text, "A header");
        assert_eq!(c.state.section(1).header.as_ref().unwrap().text, "A header");
        assert_eq!(c.state.last.header.as_ref().unwrap().text, "C header");
        assert_eq!(c.state.section(2).page_start, 9);
        assert!(!c.state.section(1).restart_numbering);
        c.active = Target::SectionHf(1, HfKind::Header);
        c.edit_text(c.active, "B header".into());
        assert!(c.insert_para());
        assert_eq!(c.active_section(), 1);
        c.edit_text(c.active, "B".into());
        let plan = c.state.preview_pages(&[], 1000.);
        assert_eq!(
            plan.iter().map(|p| p.number).collect::<Vec<_>>(),
            vec![9, 10, 11]
        );
        assert_eq!(c.state.section(2).header.as_ref().unwrap().text, "A header");
        assert_eq!(c.state.section(1).header.as_ref().unwrap().text, "B header");
        c.active = Target::SectionBreak(1);
        let before = c.state.clone();
        assert!(!c.delete_block());
        assert_eq!(c.state, before);
        let last = c.state.blocks.len() - 1;
        c.active = Target::Paragraph(last);
        assert!(c.delete_block());
        assert!(matches!(c.state.blocks.last(), Some(Block::Paragraph(_))));
    }
    #[test]
    fn visual_line_pages_cover_exact_ranges_and_keep_real_breaks() {
        let mut c = Composer::default();
        c.edit_text(c.active, "abcdefghij".into());
        c.set_page_start(7);
        c.insert_page_break();
        c.edit_text(c.active, "next".into());
        c.insert_section_break();
        c.edit_text(c.active, "last".into());
        let lines = vec![
            (1..=5)
                .map(|i| PreviewLine {
                    end: i * 2,
                    height: 10.,
                    newline: false,
                })
                .collect(),
            vec![],
            vec![],
            vec![],
            vec![],
        ];
        let pages = c
            .state
            .preview_pages_with_lines(&[50., 0., 12., 0., 12.], &lines, |_| 47.);
        assert_eq!(
            pages.iter().map(|p| p.number).collect::<Vec<_>>(),
            vec![7, 8, 9, 10, 11]
        );
        let ranges: Vec<_> = pages
            .iter()
            .filter_map(|p| p.fragments.get(&0).cloned())
            .collect();
        assert_eq!(ranges, vec![0..4, 4..8, 8..10]);
        assert_eq!(pages[3].manual_start, Some(1));
        assert_eq!(pages[4].section_start, Some(3));
        assert_eq!(c.state.blocks.len(), 5);
        // Invalid coverage never clips content.
        let wrong = vec![vec![
            PreviewLine {
                end: 1,
                height: 40.,
                newline: false,
            },
            PreviewLine {
                end: 2,
                height: 40.,
                newline: false,
            },
        ]];
        let plan = c
            .state
            .preview_pages_with_lines(&[50., 0., 12., 0., 12.], &wrong, |_| 47.);
        assert_eq!(plan[0].blocks, vec![0]);
        assert!(plan[0].fragments.is_empty());
        let mut hard = Composer::default();
        hard.edit_text(hard.active, "a\nb\nc\n".into());
        let rows = vec![vec![
            PreviewLine {
                end: 2,
                height: 10.,
                newline: true,
            },
            PreviewLine {
                end: 4,
                height: 10.,
                newline: true,
            },
            PreviewLine {
                end: 6,
                height: 10.,
                newline: true,
            },
            PreviewLine {
                end: 6,
                height: 10.,
                newline: false,
            },
        ]];
        let hard_pages = hard.state.preview_pages_with_lines(&[40.], &rows, |_| 47.);
        let p = hard.state.para(hard.active).unwrap();
        let joined = hard_pages
            .iter()
            .map(|page| p.fragment(page.fragments[&0].clone()).unwrap().text)
            .collect::<String>();
        assert_eq!(joined, p.text);
        assert_eq!(hard_pages.len(), 3);
    }
    #[test]
    fn fragment_edit_checks_original_and_keeps_neighboring_styles_and_unicode() {
        let mut c = Composer::default();
        let original = "Đầu a\u{0301} giữa giữa cuối";
        c.edit_text(c.active, original.into());
        let p = c.state.para_mut(c.active).unwrap();
        p.apply_partial(
            0..3,
            Format::default(),
            Format {
                bold: true,
                ..Default::default()
            },
            false,
        );
        let len = original.chars().count();
        p.apply_partial(
            len - 4..len,
            Format::default(),
            Format {
                italic: true,
                ..Default::default()
            },
            false,
        );
        let original = c.state.clone();
        let range = 4..len - 5;
        let expected = c
            .state
            .para(c.active)
            .unwrap()
            .fragment(range.clone())
            .unwrap()
            .text;
        assert!(!c.edit_fragment(0, range.clone(), "stale", "wrong".into(), None, None));
        assert_eq!(c.state, original);
        assert!(c.edit_fragment(
            0,
            range.clone(),
            &expected,
            "Việt Nam 🇻🇳".into(),
            None,
            None
        ));
        let p = c.state.para(c.active).unwrap();
        assert_eq!(p.text, "Đầu Việt Nam 🇻🇳 cuối");
        assert!(p.style_at(0).bold);
        assert!(p.style_at(p.text.chars().count() - 1).italic);
        assert_eq!(
            c.fragment_focus,
            Some((0, 4 + "Việt Nam 🇻🇳".chars().count()))
        );
        assert!(c.undo());
        assert_eq!(c.state, original);
        assert!(c.redo());
        assert_eq!(c.state.para(c.active).unwrap().text, "Đầu Việt Nam 🇻🇳 cuối");
    }
    #[test]
    fn body_split_join_and_grapheme_delete_preserve_style_and_structure() {
        let mut c = Composer::default();
        c.edit_text(c.active, "ABáCD".into());
        let p = c.state.para_mut(c.active).unwrap();
        p.format.align = Align::Center;
        p.format.spacing = 360;
        p.apply_partial(
            0..2,
            Format::default(),
            Format {
                bold: true,
                ..Default::default()
            },
            false,
        );
        p.apply_partial(
            4..6,
            Format::default(),
            Format {
                italic: true,
                ..Default::default()
            },
            false,
        );
        let initial = c.state.clone();
        assert!(c.split_body(0, 3..3, "\n").is_err());
        assert_eq!(c.state, initial);
        c.split_body(0, 2..4, "Một\r\nHai\rBa").unwrap();
        let texts: Vec<_> = c
            .state
            .blocks
            .iter()
            .filter_map(|b| {
                if let Block::Paragraph(p) = b {
                    Some(p.text.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(texts, ["ABMột", "Hai", "BaCD"]);
        assert!(c.state.para(Target::Paragraph(0)).unwrap().style_at(0).bold);
        assert!(
            c.state
                .para(Target::Paragraph(2))
                .unwrap()
                .style_at(3)
                .italic
        );
        assert_eq!(c.fragment_focus, Some((2, 2)));
        c.join_body(1).unwrap();
        c.join_body(0).unwrap();
        assert_eq!(c.state.para(c.active).unwrap().text, "ABMộtHaiBaCD");
        assert!(c.state.para(c.active).unwrap().style_at(10).italic);
        assert_eq!(c.state.para(c.active).unwrap().format.align, Align::Center);
        assert_eq!(c.state.para(c.active).unwrap().format.spacing, 360);
        for _ in 0..3 {
            assert!(c.undo());
        }
        assert_eq!(c.state, initial);
        c.body_boundary_delete(0, 4, true).unwrap();
        assert_eq!(c.state.para(c.active).unwrap().text, "ABCD");
        assert!(c.state.para(c.active).unwrap().style_at(2).italic);
        assert_eq!(c.fragment_focus, Some((0, 2)));
        assert!(c.undo());
        assert_eq!(c.state, initial);
        c.body_boundary_delete(0, 2, false).unwrap();
        assert_eq!(c.state.para(c.active).unwrap().text, "ABCD");
        assert!(c.undo());
        assert_eq!(c.state, initial);
        c.insert_table(1, 1);
        let with_table = c.state.clone();
        assert!(c.join_body(0).is_err());
        assert_eq!(c.state, with_table);
    }
    #[test]
    fn body_enter_paste_soft_break_join_gui_roundtrip() {
        use eframe::egui::{
            self, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let split = dir.path().join("split.docx");
        let joined = dir.path().join("joined.docx");
        let mut doc = crate::document::Document::new(124, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(c.active, "ABCDEFGHIJKL".into());
        for (range, f) in [
            (
                0..4,
                Format {
                    bold: true,
                    ..Default::default()
                },
            ),
            (
                4..8,
                Format {
                    italic: true,
                    ..Default::default()
                },
            ),
            (
                8..12,
                Format {
                    underline: true,
                    ..Default::default()
                },
            ),
        ] {
            c.selection = Some(range);
            c.apply_ribbon(Format::default(), f, false);
        }
        c.selection = None;
        c.select_header();
        c.edit_text(c.active, "Đầu trang nguyên".into());
        c.active = Target::Paragraph(0);
        c.insert_table(1, 1);
        c.edit_text(Target::Cell(1, 0), "Bảng nguyên".into());
        c.active = Target::Paragraph(0);
        let initial = c.state.clone();
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("strong".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |doc: &mut crate::document::Document, events, modifiers| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200., 1500.),
                )),
                events,
                modifiers,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.70, true).unwrap()
            });
            assert!(!out.shapes.is_empty());
        };
        let focus = |doc: &mut crate::document::Document, block, range: Range<usize>| {
            render(doc, vec![], Modifiers::NONE);
            let widget = Id::new(("compose_text", 124u64, Target::Paragraph(block)));
            let mut state = TextEdit::load_state(&ctx, widget).unwrap();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(range.start),
                CCursor::new(range.end),
            )));
            state.store(&ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
            render(doc, vec![], Modifiers::NONE);
        };
        let key = |doc: &mut crate::document::Document, key, modifiers| {
            render(
                doc,
                vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                modifiers,
            );
            render(doc, vec![], Modifiers::NONE);
        };
        focus(&mut doc, 0, 6..6);
        key(&mut doc, Key::Enter, Modifiers::NONE);
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(
            c.state.para(Target::Paragraph(0)).unwrap().text,
            "ABCDEF",
            "{}",
            c.body_notice
        );
        assert_eq!(c.state.para(Target::Paragraph(1)).unwrap().text, "GHIJKL");
        assert_eq!(c.active, Target::Paragraph(1));
        assert!(ctx.memory(|m| m.has_focus(Id::new((
            "compose_text",
            124u64,
            Target::Paragraph(1)
        )))));
        render(
            &mut doc,
            vec![Event::Paste("Tiếng Việt\r\nMới".into())],
            Modifiers::NONE,
        );
        render(&mut doc, vec![], Modifiers::NONE);
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(
            c.state.para(Target::Paragraph(1)).unwrap().text,
            "Tiếng Việt",
            "{}",
            c.body_notice
        );
        assert_eq!(
            c.state.para(Target::Paragraph(2)).unwrap().text,
            "MớiGHIJKL"
        );
        key(&mut doc, Key::Enter, Modifiers::SHIFT);
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(
            c.state.para(Target::Paragraph(2)).unwrap().text,
            "Mới\nGHIJKL",
            "{}",
            c.body_notice
        );
        assert_eq!(c.state.blocks.len(), 4);
        let split_state = c.state.clone();
        doc.save(&split).unwrap();
        focus(&mut doc, 2, 0..0);
        key(&mut doc, Key::Backspace, Modifiers::NONE);
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(
            c.state.para(Target::Paragraph(1)).unwrap().text,
            "Tiếng ViệtMới\nGHIJKL"
        );
        focus(&mut doc, 0, 6..6);
        key(&mut doc, Key::Delete, Modifiers::NONE);
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(
            c.state.para(Target::Paragraph(0)).unwrap().text,
            "ABCDEFTiếng ViệtMới\nGHIJKL",
            "{}",
            c.body_notice
        );
        assert_eq!(
            c.state.para(Target::Cell(1, 0)).unwrap().text,
            "Bảng nguyên"
        );
        let joined_state = c.state.clone();
        doc.save(&joined).unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        for _ in 0..2 {
            assert!(c.undo());
        }
        assert_eq!(c.state, split_state);
        for _ in 0..3 {
            assert!(c.undo());
        }
        assert_eq!(c.state, initial);
        for _ in 0..5 {
            assert!(c.redo());
        }
        assert_eq!(c.state, joined_state);
        for (file, n) in [(&split, 3usize), (&joined, 1)] {
            let xml = ooxml::read(
                &mut ZipArchive::new(File::open(file).unwrap()).unwrap(),
                "word/document.xml",
            )
            .unwrap();
            assert_eq!(xml.matches("<w:p>").count(), n + 1); // one table paragraph
            assert_eq!(xml.matches("<w:br/>").count(), 1);
            assert!(!xml.contains("w:type=\"page\""));
        }
        let crate::document::Content::Word(w) = crate::document::Document::open(125, &joined)
            .unwrap()
            .content
        else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEFTiếng ViệtMới\nGHIJKL"
        );
        assert!(w.parts[0].paragraphs[0].editable()); // simple standalone soft breaks stay editable
        let raw = std::fs::read(&joined).unwrap();
        let mut reopened = crate::document::Document::open(126, &joined).unwrap();
        let copy = dir.path().join("copy.docx");
        reopened.save(&copy).unwrap();
        assert_eq!(std::fs::read(copy).unwrap(), raw);
        if let Some(dest) = std::env::var_os("DT_BODY_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&split, dest.join("split.docx")).unwrap();
            std::fs::copy(&joined, dest.join("joined.docx")).unwrap();
        }
    }
    #[test]
    fn wrapped_docx_gui_edits_second_page_and_saves_one_paragraph() {
        use eframe::egui::{self, Event, Id, Key, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wrapped.docx");
        let mut doc = crate::document::Document::new(31, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.set_layout(Paper::A5, true, 1440);
        c.select_header();
        c.edit_text(c.active, "Bài kiểm thử".into());
        c.toggle_page_number();
        c.set_page_start(3);
        c.active = Target::Paragraph(0);
        let original = (1..=90)
            .map(|n| format!("{n:03} Vật lí thực nghiệm a\u{0301} · chuyển động và lực. "))
            .collect::<String>();
        c.edit_text(c.active, original.clone());
        c.selection = Some(0..3);
        c.apply_ribbon(
            Format::default(),
            Format {
                bold: true,
                ..Default::default()
            },
            false,
        );
        let len = original.chars().count();
        c.selection = Some(len - 5..len);
        c.apply_ribbon(
            Format::default(),
            Format {
                italic: true,
                ..Default::default()
            },
            false,
        );
        c.selection = None;
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "text".into(),
            egui::FontData::from_static(include_bytes!("../assets/OpenSans-Regular.ttf")).into(),
        );
        fonts.font_data.insert(
            "bold".into(),
            egui::FontData::from_static(include_bytes!("../assets/OpenSans-Semibold.ttf")).into(),
        );
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "text".into());
        let mut bold = fonts.families[&egui::FontFamily::Proportional].clone();
        bold.insert(0, "bold".into());
        fonts
            .families
            .insert(egui::FontFamily::Name("strong".into()), bold);
        ctx.set_fonts(fonts);
        ctx.style_mut(|s| {
            s.spacing.button_padding = egui::vec2(11., 6.);
            s.spacing.interact_size.y = 28.;
        });

        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 1300.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.45, true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        render(&mut doc, RawInput::default());
        render(&mut doc, RawInput::default());
        let plan = ctx
            .data(|d| d.get_temp::<Vec<PreviewPage>>(Id::new(("composer-plan", 31u64))))
            .unwrap();
        assert!(plan.len() >= 3, "{} pages", plan.len());
        for page in 0..2 {
            let extra = ctx
                .data(|d| d.get_temp::<f32>(Id::new(("page-overflow", 31u64, page))))
                .unwrap();
            assert!(extra <= 1., "visual page {page} overflow {extra}");
        }

        let ranges: Vec<_> = plan.iter().map(|p| p.fragments[&0].clone()).collect();
        assert_eq!(ranges[0].start, 0);
        assert_eq!(ranges.last().unwrap().end, len);
        assert!(ranges.windows(2).all(|w| w[0].end == w[1].start));
        use unicode_segmentation::UnicodeSegmentation;
        let boundaries: std::collections::HashSet<_> = original
            .graphemes(true)
            .scan(0usize, |n, g| {
                *n += g.chars().count();
                Some(*n)
            })
            .collect();
        assert!(ranges.iter().all(|r| boundaries.contains(&r.end)));

        assert_eq!(plan[1].number, 4);
        let old_state = match &doc.content {
            crate::document::Content::Composer(c) => c.state.clone(),
            _ => panic!(),
        };
        let range = ranges[1].clone();
        let rect = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("fragment-rect", 31u64, 0usize, range.start))))
            .unwrap();
        let pos = rect.center();
        render(
            &mut doc,
            RawInput {
                events: vec![Event::PointerMoved(pos)],
                ..Default::default()
            },
        );
        for pressed in [true, false] {
            render(
                &mut doc,
                RawInput {
                    events: vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                    ..Default::default()
                },
            );
        }
        let new = "Nội dung trang hai đã sửa · ";
        render(
            &mut doc,
            RawInput {
                events: vec![
                    Event::Key {
                        key: Key::A,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    },
                    Event::Text(new.into()),
                ],
                ..Default::default()
            },
        );
        let expected = format!(
            "{}{new}{}",
            original.chars().take(range.start).collect::<String>(),
            original.chars().skip(range.end).collect::<String>()
        );
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.state.para(Target::Paragraph(0)).unwrap().text, expected);
        assert_eq!(c.state.blocks.len(), 1);
        assert!(c.state.para(c.active).unwrap().style_at(0).bold);
        assert!(
            c.state
                .para(c.active)
                .unwrap()
                .style_at(expected.chars().count() - 1)
                .italic
        );
        let first_edit = c.state.clone();
        // Continue typing without another click after the page ranges reflow.
        render(&mut doc, RawInput::default());
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text("!".into())],
                ..Default::default()
            },
        );
        let caret = range.start + new.chars().count();
        let expected = format!(
            "{}!{}",
            expected.chars().take(caret).collect::<String>(),
            expected.chars().skip(caret).collect::<String>()
        );
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.state.para(Target::Paragraph(0)).unwrap().text, expected);
        let edited = c.state.clone();
        doc.save(&path).unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo());
        assert_eq!(c.state, first_edit);
        assert!(c.undo());
        assert_eq!(c.state, old_state);
        assert!(c.redo());
        assert!(c.redo());
        assert_eq!(c.state, edited);
        let xml = ooxml::read(
            &mut ZipArchive::new(File::open(&path).unwrap()).unwrap(),
            "word/document.xml",
        )
        .unwrap();
        assert_eq!(xml.matches("<w:p>").count(), 1);
        assert!(!xml.contains("w:type=\"page\""));
        let crate::document::Content::Word(w) =
            crate::document::Document::open(32, &path).unwrap().content
        else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs.len(), 1);
        if let Some(dest) = std::env::var_os("DT_WRAPPED_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&path, dest.join("wrapped.docx")).unwrap();
            std::fs::write(dest.join("expected.txt"), &expected).unwrap();
        }
        // Body editing across the page seam is not a physical paragraph join.
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo() && c.undo());
        assert_eq!(c.state, old_state);
        render(&mut doc, RawInput::default());
        render(&mut doc, RawInput::default());
        let plan = ctx
            .data(|d| d.get_temp::<Vec<PreviewPage>>(Id::new(("composer-plan", 31u64))))
            .unwrap();
        let seam = plan[1].fragments[&0].start;
        let focus = |doc: &mut crate::document::Document, start, caret| {
            render(doc, RawInput::default());
            let widget = Id::new(("compose_fragment", 31u64, 0usize, start));
            let mut state = egui::TextEdit::load_state(&ctx, widget).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(caret),
                )));
            state.store(&ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
            render(doc, RawInput::default());
        };
        let key = |doc: &mut crate::document::Document, key| {
            render(
                doc,
                RawInput {
                    events: vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    }],
                    ..Default::default()
                },
            );
            render(doc, RawInput::default());
        };
        let before = boundaries
            .iter()
            .copied()
            .filter(|&i| i < seam)
            .max()
            .unwrap_or(0);
        let after = boundaries
            .iter()
            .copied()
            .filter(|&i| i > seam)
            .min()
            .unwrap();
        focus(&mut doc, seam, 0);
        key(&mut doc, Key::Backspace);
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.state.blocks.len(), 1);
        assert_eq!(
            c.state.para(Target::Paragraph(0)).unwrap().text,
            original
                .chars()
                .take(before)
                .chain(original.chars().skip(seam))
                .collect::<String>(),
            "{}",
            c.body_notice
        );
        assert!(c.undo());
        assert_eq!(c.state, old_state);
        render(&mut doc, RawInput::default());
        focus(&mut doc, 0, seam);
        key(&mut doc, Key::Delete);
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.state.blocks.len(), 1);
        assert_eq!(
            c.state.para(Target::Paragraph(0)).unwrap().text,
            original
                .chars()
                .take(seam)
                .chain(original.chars().skip(after))
                .collect::<String>()
        );
        assert!(c.undo());
        assert_eq!(c.state, old_state);
        render(&mut doc, RawInput::default());
        focus(&mut doc, seam, 0);
        key(&mut doc, Key::Enter);
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.state.blocks.len(), 2, "{}", c.body_notice);
        assert_eq!(
            c.state.para(Target::Paragraph(0)).unwrap().text,
            original.chars().take(seam).collect::<String>()
        );
        assert_eq!(
            c.state.para(Target::Paragraph(1)).unwrap().text,
            original.chars().skip(seam).collect::<String>()
        );
        assert!(c.state.para(Target::Paragraph(0)).unwrap().style_at(0).bold);
        assert!(
            c.state
                .para(Target::Paragraph(1))
                .unwrap()
                .style_at(len - seam - 1)
                .italic
        );
        assert_eq!(c.active, Target::Paragraph(1));
        if let Some(dest) = std::env::var_os("DT_WRAPPED_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            doc.save(&dest.join("wrapped_split.docx")).unwrap();
        }
    }
    #[test]
    fn linked_headers_gui_preserves_text_styles_and_page_fields() {
        use eframe::egui::{self, Event, Id, Key, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let linked = dir.path().join("linked.docx");
        let separate = dir.path().join("unlinked.docx");
        let mut doc = crate::document::Document::new(25, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.set_layout(Paper::A5, true, 720);
        c.select_header();
        c.edit_text(c.active, "Đầu chung".into());
        c.select_footer();
        c.edit_text(c.active, "Chân chung".into());
        c.toggle_page_number();
        c.select_first_header();
        c.edit_text(c.active, "Đầu đầu chung".into());
        c.select_first_footer();
        c.edit_text(c.active, "Chân đầu chung".into());
        c.state.para_mut(c.active).unwrap().format.bold = true;
        c.toggle_first_page_number();
        c.set_page_start(4);
        assert!(!c.toggle_hf_link(HfKind::Header));
        c.active = Target::Paragraph(0);
        c.edit_text(c.active, "Nội dung 1".into());
        c.insert_section_break();
        c.edit_text(c.active, "Nội dung 2".into());
        c.ribbon = 1;
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("strong".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 1000.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.35, true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        let click = |doc: &mut crate::document::Document, key: Id| {
            render(doc, RawInput::default());
            render(doc, RawInput::default());
            let pos = ctx.data(|d| d.get_temp::<Rect>(key)).unwrap().center();
            render(
                doc,
                RawInput {
                    events: vec![Event::PointerMoved(pos)],
                    ..Default::default()
                },
            );
            for pressed in [true, false] {
                render(
                    doc,
                    RawInput {
                        events: vec![Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                );
            }
        };
        for k in HfKind::ALL {
            click(&mut doc, Id::new(("hf-link", 25u64, k)));
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(HfKind::ALL.iter().all(|&k| c.state.last.linked(k)));
        assert!(c.effective_number(HfKind::Footer) && c.effective_number(HfKind::FirstFooter));
        assert!(!c.toggle_first_page_number());
        assert!(!c.toggle_page_number());
        click(&mut doc, Id::new(("hf-action", 25u64, "header")));
        click(
            &mut doc,
            Id::new(("compose-rect", 25u64, Target::FirstHeader)),
        );
        render(
            &mut doc,
            RawInput {
                events: vec![
                    Event::Key {
                        key: Key::A,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    },
                    Event::Text("Đầu đầu đã sửa".into()),
                ],
                ..Default::default()
            },
        );
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.active, Target::FirstHeader);
        assert_eq!(
            c.state
                .para(Target::SectionHf(1, HfKind::FirstHeader))
                .unwrap()
                .text,
            "Đầu đầu đã sửa"
        );
        let plan = c.state.preview_pages(&[10.; 3], 1000.);
        assert_eq!(
            plan.iter().map(|p| p.number).collect::<Vec<_>>(),
            vec![4, 5]
        );
        assert!(plan.iter().all(|p| c.state.show_number(p)));
        let all_linked = c.state.clone();
        doc.save(&linked).unwrap();
        click(&mut doc, Id::new(("hf-link", 25u64, HfKind::FirstFooter)));
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(!c.state.last.linked(HfKind::FirstFooter));
        assert!(c.state.last.first_page_number);
        assert!(c.state.last.first_footer.as_ref().unwrap().format.bold);
        assert_eq!(
            c.state.last.first_footer.as_ref().unwrap().text,
            "Chân đầu chung"
        );
        assert!(c.undo());
        assert_eq!(c.state, all_linked);
        assert!(c.redo());
        c.active = Target::FirstFooter;
        c.edit_text(c.active, "Chân đầu riêng".into());
        assert!(c.toggle_first_page_number());
        assert!(!c.state.can_link(0, HfKind::FirstFooter));
        c.toggle_hf_link(HfKind::FirstFooter);
        assert_eq!(
            c.state.last.first_footer.as_ref().unwrap().text,
            "Chân đầu riêng"
        );
        assert_eq!(
            c.state.section(1).first_footer.as_ref().unwrap().text,
            "Chân đầu chung"
        );
        doc.save(&separate).unwrap();
        for (path, refs, parts) in [(&linked, 0, 5), (&separate, 1, 6)] {
            let crate::document::Content::Word(w) =
                crate::document::Document::open(26, path).unwrap().content
            else {
                panic!()
            };
            assert_eq!(w.parts.len(), parts);
            assert_eq!(w.parts[0].sections[0].references.len(), 4);
            assert_eq!(w.parts[0].sections[1].references.len(), refs);
        }
        if let Some(dest) = std::env::var_os("DT_LINKED_HF_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&linked, dest.join("linked.docx")).unwrap();
            std::fs::copy(&separate, dest.join("unlinked.docx")).unwrap();
        }
    }
    #[test]
    fn rejects_invalid_link_state_instead_of_silently_discarding_local_content() {
        let mut props = SectionProps::default();
        props.linked[HfKind::Header.index()] = true;
        let write = |p: &SectionProps, ordinal| {
            section_xml(
                p,
                ordinal,
                true,
                &mut String::new(),
                &mut String::new(),
                &mut HashMap::new(),
            )
        };
        assert!(write(&props, 0).is_err());
        assert!(write(&props, 1).is_ok());
        props.header = Some(Para {
            text: "Nội dung không được bỏ".into(),
            ..Default::default()
        });
        assert!(write(&props, 1).is_err());
        props.header = None;
        props.linked[HfKind::Footer.index()] = true;
        props.page_number = true;
        assert!(write(&props, 1).is_err());
    }
    #[test]
    fn linked_header_chain_resolves_order_and_preserves_independent_variants() {
        let mut c = Composer::default();
        c.select_header();
        c.edit_text(c.active, "Nguồn".into());
        c.active = Target::Paragraph(0);
        c.insert_section_break();
        assert!(c.toggle_hf_link(HfKind::Header));
        // Insert between existing sections; the cloned link must still resolve
        // to the preceding source, despite non-monotonic section IDs.
        c.active = Target::Paragraph(2);
        c.insert_section_break();
        assert_eq!(c.state.section_order(), vec![1, 2, 0]);
        assert_eq!(c.state.hf_source(0, HfKind::Header), 1);
        assert_eq!(c.state.hf_source(2, HfKind::Header), 1);
        c.select_header();
        c.edit_text(c.active, "Sửa chung".into());
        assert_eq!(
            c.state
                .para(Target::SectionHf(1, HfKind::Header))
                .unwrap()
                .text,
            "Sửa chung"
        );
        c.active = Target::SectionHf(2, HfKind::Header);
        assert!(c.toggle_hf_link(HfKind::Header));
        c.edit_text(c.active, "Nguồn mới".into());
        assert_eq!(c.state.para(Target::Header).unwrap().text, "Nguồn mới");
        assert_eq!(
            c.state
                .para(Target::SectionHf(1, HfKind::Header))
                .unwrap()
                .text,
            "Sửa chung"
        );
        // Absent first-page variant can inherit a blank without enabling
        // different-first-page on the source; hidden variant persists later.
        assert!(c.toggle_hf_link(HfKind::FirstFooter));
        assert!(!c.state.section(1).different_first);
        c.select_first_footer();
        c.edit_text(c.active, "Chân trang đầu ẩn nguồn".into());
        assert!(!c.state.section(1).different_first);
        assert_eq!(
            c.state.section(1).first_footer.as_ref().unwrap().text,
            "Chân trang đầu ẩn nguồn"
        );
        assert!(!c.toggle_first_page_number());
        assert!(c.toggle_hf_link(HfKind::FirstFooter));
        assert!(c.toggle_first_page_number());
        assert!(!c.state.can_link(2, HfKind::FirstFooter));
    }
    #[test]
    fn section_break_gui_independent_headers_layout_and_numbering() {
        use eframe::egui::{self, Event, Id, Key, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let restart = dir.path().join("sections.docx");
        let continued = dir.path().join("sections-continued.docx");
        let mut doc = crate::document::Document::new(20, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.set_layout(Paper::A5, true, 1440);
        c.select_header();
        c.edit_text(Target::Header, "Đầu P1".into());
        c.select_footer();
        c.edit_text(Target::Footer, "Chân P1".into());
        c.toggle_page_number();
        c.set_page_start(5);
        c.active = Target::Paragraph(0);
        c.edit_text(c.active, "Nội dung phần 1".into());
        c.ribbon = 1;
        let original = c.state.clone();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 1000.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.35, true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        let click = |doc: &mut crate::document::Document, key: Id| {
            render(doc, RawInput::default());
            render(doc, RawInput::default());
            let pos = ctx.data(|d| d.get_temp::<Rect>(key)).unwrap().center();
            render(
                doc,
                RawInput {
                    events: vec![Event::PointerMoved(pos)],
                    ..Default::default()
                },
            );
            for pressed in [true, false] {
                render(
                    doc,
                    RawInput {
                        events: vec![Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                );
            }
        };
        let button = |doc: &mut crate::document::Document, k: &str| {
            click(doc, Id::new(("hf-action", 20u64, k)))
        };
        click(&mut doc, Id::new(("section-insert", 20u64)));
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.state.section_order(), vec![1, 0]);
        assert_eq!(c.active, Target::Paragraph(2));
        assert_eq!(c.state.section(1).header.as_ref().unwrap().text, "Đầu P1");
        assert!(!c.state.last.restart_numbering);
        assert!(c.undo());
        assert_eq!(c.state, original);
        assert!(c.redo());
        c.active = Target::Paragraph(2);
        c.edit_text(c.active, "Nội dung phần 2".into());
        c.set_layout(Paper::A4, false, 720);
        button(&mut doc, "regular-header");
        click(&mut doc, Id::new(("compose-rect", 20u64, Target::Header)));
        render(
            &mut doc,
            RawInput {
                events: vec![
                    Event::Key {
                        key: Key::A,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    },
                    Event::Text("Đầu P2".into()),
                ],
                ..Default::default()
            },
        );
        button(&mut doc, "regular-footer");
        click(&mut doc, Id::new(("compose-rect", 20u64, Target::Footer)));
        render(
            &mut doc,
            RawInput {
                events: vec![
                    Event::Key {
                        key: Key::A,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::COMMAND,
                    },
                    Event::Text("Chân P2".into()),
                ],
                ..Default::default()
            },
        );
        button(&mut doc, "plus");
        button(&mut doc, "plus");
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.state.last.header.as_ref().unwrap().text, "Đầu P2");
        assert_eq!(c.state.last.footer.as_ref().unwrap().text, "Chân P2");
        assert_eq!(c.state.last.page_start, 7);
        let plan = c.state.preview_pages(&c.preview_heights, 1000.);
        assert_eq!(
            plan.iter()
                .map(|p| (p.section, p.number))
                .collect::<Vec<_>>(),
            vec![(1, 5), (0, 7)]
        );
        assert_eq!(c.state.section(1).paper, Paper::A5);
        assert_eq!(c.state.last.paper, Paper::A4);
        let first = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("page-rect", 20u64, 0usize))))
            .unwrap();
        let second = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("page-rect", 20u64, 1usize))))
            .unwrap();
        assert!(first.width() > first.height());
        assert!(second.height() > second.width());
        click(&mut doc, Id::new(("section-select", 20u64, 0usize)));
        button(&mut doc, "regular-header");
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.active, Target::SectionHf(1, HfKind::Header));
        assert_eq!(c.state.para(c.active).unwrap().text, "Đầu P1");
        // Existing first-page controls also operate on the selected section.
        button(&mut doc, "first");
        button(&mut doc, "header");
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.active, Target::SectionHf(1, HfKind::FirstHeader));
        c.edit_text(c.active, "Đầu riêng P1".into());
        c.select_first_footer();
        c.edit_text(c.active, "Chân riêng P1".into());
        c.toggle_first_page_number();
        let saved = c.state.clone();
        c.active = Target::SectionBreak(1);
        assert!(!c.delete_block());
        assert_eq!(c.state, saved);
        doc.save(&restart).unwrap();
        click(&mut doc, Id::new(("section-select", 20u64, 1usize)));
        button(&mut doc, "continue");
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert!(!c.state.last.restart_numbering);
        assert_eq!(
            c.state.preview_pages(&c.preview_heights, 1000.)[1].number,
            6
        );
        doc.save(&continued).unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo());
        assert_eq!(c.state, saved);
        assert!(c.redo());
        for (p, restarts) in [(&restart, true), (&continued, false)] {
            let crate::document::Content::Word(w) =
                crate::document::Document::open(21, p).unwrap().content
            else {
                panic!()
            };
            assert_eq!(w.parts.len(), 9);
            let ss = &w.parts[0].sections;
            assert_eq!(ss.len(), 2);
            assert_eq!(ss[0].page_start, Some(5));
            assert_eq!(ss[1].page_start, restarts.then_some(7));
            assert!(ss[0].first_page && !ss[1].first_page);
            assert_eq!(ss[0].size, Some(Paper::A5.size()).map(|(w, h)| (h, w)));
            assert_eq!(ss[1].size, Some(Paper::A4.size()));
            assert_eq!(ss[1].margins, [Some(720); 4]);
            assert_eq!(ss[0].break_type.as_deref(), Some("nextPage"));
            assert!(ss[0].end_paragraph.is_some());
            assert!(ss[1].end_paragraph.is_none());
            assert_eq!(ss[0].references.len(), 4);
            assert_eq!(ss[1].references.len(), 4);
            for (kind, _, rid) in ss.iter().flat_map(|s| &s.references) {
                assert!(w.section_part(kind, rid).is_some());
            }
        }
        if let Some(dest) = std::env::var_os("DT_SECTIONS_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&restart, dest.join("sections.docx")).unwrap();
            std::fs::copy(&continued, dest.join("sections-continued.docx")).unwrap();
        }
    }
    #[test]
    fn different_first_page_gui_save_reopen_and_restore_hidden_parts() {
        use eframe::egui::{self, Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("first-page.docx");
        let hidden = dir.path().join("first-disabled.docx");
        let unnumbered = dir.path().join("first-unnumbered.docx");
        let mut doc = crate::document::Document::new(18, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.change(|s| {
            s.paper = Paper::A5;
            s.landscape = true;
        });
        c.select_header();
        c.edit_text(Target::Header, "Đầu thường".into());
        c.select_footer();
        c.edit_text(Target::Footer, "Chân thường".into());
        c.toggle_page_number();
        c.active = Target::Paragraph(0);
        c.edit_text(c.active, "Trang đầu".into());
        c.insert_page_break();
        c.edit_text(c.active, "Trang tiếp".into());
        c.ribbon = 1;
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024., 768.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.35, true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        let click = |doc: &mut crate::document::Document, key: Id| {
            render(doc, RawInput::default());
            render(doc, RawInput::default());
            let pos = ctx.data(|d| d.get_temp::<Rect>(key)).unwrap().center();
            render(
                doc,
                RawInput {
                    events: vec![Event::PointerMoved(pos)],
                    ..Default::default()
                },
            );
            for pressed in [true, false] {
                render(
                    doc,
                    RawInput {
                        events: vec![Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        }],
                        ..Default::default()
                    },
                );
            }
        };
        let button = |doc: &mut crate::document::Document, action: &str| {
            click(doc, Id::new(("hf-action", 18u64, action)))
        };
        button(&mut doc, "first");
        button(&mut doc, "header");
        click(
            &mut doc,
            Id::new(("compose-rect", 18u64, Target::FirstHeader)),
        );
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text("Đầu trang riêng".into())],
                ..Default::default()
            },
        );
        button(&mut doc, "footer");
        click(
            &mut doc,
            Id::new(("compose-rect", 18u64, Target::FirstFooter)),
        );
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text("Chân trang riêng".into())],
                ..Default::default()
            },
        );
        button(&mut doc, "plus");
        button(&mut doc, "plus");
        {
            let crate::document::Content::Composer(c) = &doc.content else {
                panic!()
            };
            assert_eq!(c.state.page_start, 3);
            assert_eq!(c.state.header_for_page(0), Target::FirstHeader);
            assert_eq!(c.state.header_for_page(1), Target::Header);
            assert_eq!(c.state.footer_for_page(0), Target::FirstFooter);
            assert_eq!(c.state.footer_for_page(1), Target::Footer);
            assert_eq!(
                c.state.first_header.as_ref().unwrap().text,
                "Đầu trang riêng"
            );
            assert_eq!(
                c.state.first_footer.as_ref().unwrap().text,
                "Chân trang riêng"
            );
            assert_eq!(c.state.header.as_ref().unwrap().text, "Đầu thường");
            assert_eq!(c.state.footer.as_ref().unwrap().text, "Chân thường");
            assert_eq!(c.state.page_number_for(0), None);
            assert_eq!(c.state.page_number_for(1), Some(4));
            assert_eq!(c.state.page_number_for(2), Some(5));
        }
        doc.save(&unnumbered).unwrap();
        button(&mut doc, "number");
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.state.page_number_for(0), Some(3));
        let enabled = c.state.clone();
        doc.save(&path).unwrap();
        button(&mut doc, "first");
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert!(!c.state.different_first);
        assert_eq!(c.state.page_number_for(0), Some(3));
        assert_eq!(
            c.state.first_header.as_ref().unwrap().text,
            "Đầu trang riêng"
        );
        doc.save(&hidden).unwrap();
        button(&mut doc, "first");
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert_eq!(c.state, enabled);
        assert!(c.undo());
        assert!(!c.state.different_first);
        assert!(c.redo());
        assert_eq!(c.state, enabled);
        for (p, first, first_number) in [
            (&path, true, true),
            (&hidden, false, true),
            (&unnumbered, true, false),
        ] {
            let mut z = ZipArchive::new(File::open(p).unwrap()).unwrap();
            let xml = ooxml::read(&mut z, "word/document.xml").unwrap();
            assert_eq!(xml.contains("<w:titlePg/>"), first);
            assert!(xml.contains(r#"<w:pgNumType w:start="3"/>"#));
            assert!(xml.contains(r#"w:type="first" r:id="rIdFirstHeader""#));
            assert!(xml.contains(r#"w:type="first" r:id="rIdFirstFooter""#));
            assert!(
                ooxml::read(&mut z, "word/header1.xml")
                    .unwrap()
                    .contains("Đầu thường")
            );
            assert!(
                ooxml::read(&mut z, "word/header2.xml")
                    .unwrap()
                    .contains("Đầu trang riêng")
            );
            assert!(
                ooxml::read(&mut z, "word/footer2.xml")
                    .unwrap()
                    .contains("Chân trang riêng")
            );
            let first_footer = ooxml::read(&mut z, "word/footer2.xml").unwrap();
            assert_eq!(first_footer.contains("<w:fldSimple"), first_number);
            assert_eq!(first_footer.contains(r#"<w:t>3</w:t>"#), first_number);
            drop(z);
            let crate::document::Content::Word(mut w) =
                crate::document::Document::open(19, p).unwrap().content
            else {
                panic!()
            };
            assert_eq!(w.parts.len(), 5);
            let sec = &w.parts[0].sections[0];
            assert_eq!(sec.first_page, first);
            assert_eq!(sec.page_start, Some(3));
            assert_eq!(sec.references.len(), 4);
            for (kind, _, rid) in &sec.references {
                assert!(w.section_part(kind, rid).is_some());
            }
            if p == &path {
                let original = std::fs::read(p).unwrap();
                let part = w.section_part("headerReference", "rIdFirstHeader").unwrap();
                assert!(
                    w.edit_run(part, 0, 0, "Đầu trang riêng sửa".into())
                        .unwrap()
                );
                let copy = dir.path().join("copy-edited.docx");
                let mut file = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .create_new(true)
                    .open(&copy)
                    .unwrap();
                w.save(&mut file).unwrap();
                let mut before = ZipArchive::new(Cursor::new(&original)).unwrap();
                let mut after = ZipArchive::new(File::open(&copy).unwrap()).unwrap();
                let names: Vec<_> = before
                    .file_names()
                    .map(|n| n.unwrap().into_owned())
                    .collect();
                assert_eq!(before.len(), after.len());
                for name in names {
                    let mut b = vec![];
                    let mut a = vec![];
                    before.by_name(&name).unwrap().read_to_end(&mut b).unwrap();
                    after.by_name(&name).unwrap().read_to_end(&mut a).unwrap();
                    if name == "word/header2.xml" {
                        assert_eq!(
                            String::from_utf8(a).unwrap(),
                            String::from_utf8(b)
                                .unwrap()
                                .replace("Đầu trang riêng", "Đầu trang riêng sửa")
                        );
                    } else {
                        assert_eq!(a, b, "{name}");
                    }
                }
                assert_eq!(std::fs::read(p).unwrap(), original);
            }
        }
        if let Some(dest) = std::env::var_os("DT_FIRST_PAGE_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&path, dest.join("first-page.docx")).unwrap();
            std::fs::copy(&hidden, dest.join("first-disabled.docx")).unwrap();
            std::fs::copy(&unnumbered, dest.join("first-unnumbered.docx")).unwrap();
        }
    }
    #[test]
    fn page_break_gui_two_pages_shared_header_footer_and_save() {
        use eframe::egui::{self, Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pages.docx");
        let edited = dir.path().join("pages-edit.docx");
        let mut doc = crate::document::Document::new(13, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.change(|s| {
            s.paper = Paper::A5;
            s.landscape = true;
            s.margin = 1440;
        });
        c.select_header();
        c.edit_text(Target::Header, "Đầu trang chung".into());
        c.select_footer();
        c.edit_text(Target::Footer, "Chân trang chung".into());
        c.toggle_page_number();
        c.active = Target::Paragraph(0);
        c.edit_text(c.active, "Trang một".into());
        c.ribbon = 1;
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024., 768.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 0.55, true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        render(&mut doc, RawInput::default());
        render(&mut doc, RawInput::default());
        let button = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("break-insert", 13u64))))
            .unwrap()
            .center();
        render(
            &mut doc,
            RawInput {
                events: vec![Event::PointerMoved(button)],
                ..Default::default()
            },
        );
        for pressed in [true, false] {
            render(
                &mut doc,
                RawInput {
                    events: vec![Event::PointerButton {
                        pos: button,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                    ..Default::default()
                },
            );
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(matches!(c.state.blocks[1], Block::PageBreak));
        assert_eq!(c.active, Target::Paragraph(2));
        let field = Id::new(("compose_text", 13u64, Target::Paragraph(2)));
        ctx.memory_mut(|m| m.request_focus(field));
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text("Trang hai".into())],
                ..Default::default()
            },
        );
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(
            c.state.para(Target::Paragraph(2)).unwrap().text,
            "Trang hai"
        );
        assert_eq!(c.state.preview_pages(&c.preview_heights, 250.).len(), 2);
        let rect0 = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("page-rect", 13u64, 0usize))))
            .unwrap();
        let rect1 = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("page-rect", 13u64, 1usize))))
            .unwrap();
        let (tw, th) = c.state.width_height();
        let scale = 0.55 / 15.;
        assert!(
            (rect0.width() - tw as f32 * scale).abs() < 12.,
            "page width: {rect0:?}"
        );
        assert!(
            (rect0.height() - th as f32 * scale).abs() < 15.,
            "page height: {rect0:?}"
        );
        assert!(rect1.top() > rect0.bottom());
        assert!(doc.dirty);
        doc.save(&path).unwrap();
        if let Some(dest) = std::env::var_os("DT_PAGES_SMOKE_OUTPUT") {
            std::fs::copy(&path, dest).unwrap();
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo()); // page two text
        assert!(c.undo()); // page break and added paragraph, one transaction
        assert_eq!(c.state.blocks.len(), 1);
        assert!(c.redo());
        assert!(matches!(c.state.blocks[1], Block::PageBreak));
        assert!(c.redo());
        assert_eq!(
            c.state.para(Target::Paragraph(2)).unwrap().text,
            "Trang hai"
        );
        c.active = Target::PageBreak(1);
        assert!(c.delete_block());
        assert!(!c.state.blocks.iter().any(|b| matches!(b, Block::PageBreak)));
        assert!(c.undo());
        let mut opened = crate::document::Document::open(14, &path).unwrap();
        let crate::document::Content::Word(w) = &mut opened.content else {
            panic!()
        };
        assert!(w.parts[0].paragraphs[1].has_page_break && !w.parts[0].paragraphs[1].editable());
        w.edit_run(0, 2, 0, "Trang hai mới".into()).unwrap();
        opened.dirty = true;
        opened.save(&edited).unwrap();
        let xml = |file: &std::path::Path| {
            let mut z = ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
            ooxml::read(&mut z, "word/document.xml").unwrap()
        };
        assert_eq!(
            xml(&edited),
            xml(&path).replacen("Trang hai", "Trang hai mới", 1)
        );
    }
    #[test]
    fn picture_gui_request_embed_save_and_preserve() {
        use eframe::egui::{self, Event, Id, Modifiers, PointerButton, RawInput, Rect};
        use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("synthetic.png");
        let jpg = dir.path().join("synthetic.jpg");
        let image = DynamicImage::ImageRgba8(RgbaImage::from_fn(160, 80, |x, y| {
            if x < 80 {
                Rgba([16, 90, 210, 255])
            } else {
                Rgba([210, 90, (y * 3) as u8, 255])
            }
        }));
        image.save_with_format(&png, ImageFormat::Png).unwrap();
        DynamicImage::ImageRgb8(image.to_rgb8())
            .save_with_format(&jpg, ImageFormat::Jpeg)
            .unwrap();
        let original_png = std::fs::read(&png).unwrap();
        let original_jpg = std::fs::read(&jpg).unwrap();
        let path = dir.path().join("picture.docx");
        let mut doc = crate::document::Document::new(11, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(Target::Paragraph(0), "Ảnh thử".into());
        c.ribbon = 1;
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024., 768.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        render(&mut doc, RawInput::default());
        render(&mut doc, RawInput::default());
        let button = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("pic-insert", 11u64))))
            .unwrap()
            .center();
        render(
            &mut doc,
            RawInput {
                events: vec![Event::PointerMoved(button)],
                ..Default::default()
            },
        );
        for pressed in [true, false] {
            render(
                &mut doc,
                RawInput {
                    events: vec![Event::PointerButton {
                        pos: button,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                    ..Default::default()
                },
            );
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(std::mem::take(&mut c.request_picture));
        // Simulate the path returned by the file panel; the OS panel itself
        // is opened separately in packaged macOS smoke.
        doc.insert_picture(&png).unwrap();
        doc.insert_picture(&jpg).unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.picture_width(1, 2880)); // 2 inches, ratio 2:1
        assert!(c.picture_width(2, 1440));
        render(&mut doc, RawInput::default());
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.picture_textures.len(), 2);
        if let Some(folder) = std::env::var_os("DT_PICTURE_SMOKE_DIR") {
            let folder = std::path::PathBuf::from(folder);
            std::fs::copy(&png, folder.join("synthetic.png")).unwrap();
            std::fs::copy(&jpg, folder.join("synthetic.jpg")).unwrap();
        }
        std::fs::remove_file(&png).unwrap();
        std::fs::remove_file(&jpg).unwrap();
        doc.save(&path).unwrap();
        if let Some(folder) = std::env::var_os("DT_PICTURE_SMOKE_DIR") {
            std::fs::copy(&path, std::path::PathBuf::from(folder).join("picture.docx")).unwrap();
        }
        let mut z = ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut b = vec![];
        z.by_name("word/media/dtimage2.png")
            .unwrap()
            .read_to_end(&mut b)
            .unwrap();
        assert_eq!(b, original_png);
        b.clear();
        z.by_name("word/media/dtimage3.jpg")
            .unwrap()
            .read_to_end(&mut b)
            .unwrap();
        assert_eq!(b, original_jpg);
        let xml = ooxml::read(&mut z, "word/document.xml").unwrap();
        assert!(xml.contains(r#"cx="1828800" cy="914400""#));
        assert!(xml.contains(r#"cx="914400" cy="457200""#));
        drop(z);
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo());
        assert!(c.redo());
        let mut opened = crate::document::Document::open(12, &path).unwrap();
        let crate::document::Content::Word(w) = &mut opened.content else {
            panic!()
        };
        assert!(w.parts[0].paragraphs[1].has_picture && !w.parts[0].paragraphs[1].editable());
        assert!(w.parts[0].paragraphs[2].has_picture && !w.parts[0].paragraphs[2].editable());
        w.edit_run(0, 0, 0, "Ảnh mới".into()).unwrap();
        opened.dirty = true;
        let edited = dir.path().join("edited.docx");
        opened.save(&edited).unwrap();
        let mut a = ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut b = ZipArchive::new(std::fs::File::open(&edited).unwrap()).unwrap();
        assert_eq!(a.len(), b.len());
        for i in 0..a.len() {
            let mut x = a.by_index(i).unwrap();
            let mut y = b.by_index(i).unwrap();
            assert_eq!(x.name().unwrap(), y.name().unwrap());
            let mut p = vec![];
            let mut q = vec![];
            x.read_to_end(&mut p).unwrap();
            y.read_to_end(&mut q).unwrap();
            if x.name().unwrap().as_ref() == "word/document.xml" {
                assert_eq!(
                    q,
                    String::from_utf8(p)
                        .unwrap()
                        .replacen("Ảnh thử", "Ảnh mới", 1)
                        .into_bytes()
                );
            } else {
                assert_eq!(p, q);
            }
        }
    }
    #[test]
    fn equation_gui_insert_edit_save_and_preserve() {
        use eframe::egui::{
            self, Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("equation.docx");
        let copy = dir.path().join("equation-copy.docx");
        let edited = dir.path().join("equation-edited.docx");
        let mut doc = crate::document::Document::new(9, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(Target::Paragraph(0), "Công thức thử".into());
        c.ribbon = 1;
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024., 768.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        render(&mut doc, RawInput::default());
        render(&mut doc, RawInput::default());
        let button = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("eq-insert", 9u64))))
            .unwrap()
            .center();
        render(
            &mut doc,
            RawInput {
                events: vec![Event::PointerMoved(button)],
                ..Default::default()
            },
        );
        render(
            &mut doc,
            RawInput {
                events: vec![
                    Event::PointerMoved(button),
                    Event::PointerButton {
                        pos: button,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
        );
        render(
            &mut doc,
            RawInput {
                events: vec![Event::PointerButton {
                    pos: button,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            },
        );
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert!(matches!(c.state.blocks.get(1), Some(Block::Equation(_))));
        let field = Id::new(("equation-source", 9u64, 1usize));
        ctx.memory_mut(|m| m.request_focus(field));
        let mut edit = TextEdit::load_state(&ctx, field).unwrap();
        edit.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new(r"\frac{a}{b}".chars().count()),
        )));
        edit.store(&ctx, field);
        let source = r"v_{0}^{2}=\frac{2s}{\sqrt{t^{2}}}+\Delta E";
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text(source.into())],
                ..Default::default()
            },
        );
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.state.blocks[1], Block::Equation(source.into()));
        assert!(doc.dirty);
        doc.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        if let Some(dest) = std::env::var_os("DT_EQUATION_SMOKE_OUTPUT") {
            std::fs::copy(&path, dest).unwrap();
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo());
        assert_eq!(c.state.blocks[1], Block::Equation(r"\frac{a}{b}".into()));
        assert!(c.redo());
        assert_eq!(c.state.blocks[1], Block::Equation(source.into()));
        assert!(c.edit_equation(1, r"\frac{".into()));
        doc.dirty = true;
        assert!(doc.save(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert!(doc.dirty);
        let mut opened = crate::document::Document::open(10, &path).unwrap();
        let crate::document::Content::Word(w) = &mut opened.content else {
            panic!()
        };
        assert!(w.parts[0].paragraphs[1].has_equation);
        assert!(!w.parts[0].paragraphs[1].editable());
        assert!(
            w.parts[0].paragraphs[1]
                .equation_tokens
                .iter()
                .any(|s| s.contains("Δ"))
        );
        opened.save(&copy).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), bytes);
        let crate::document::Content::Word(w) = &mut opened.content else {
            panic!()
        };
        assert!(w.edit_run(0, 0, 0, "Công thức mới".into()).unwrap());
        opened.dirty = true;
        opened.save(&edited).unwrap();
        let xml = |file: &std::path::Path| {
            let mut z = ZipArchive::new(std::fs::File::open(file).unwrap()).unwrap();
            ooxml::read(&mut z, "word/document.xml").unwrap()
        };
        let original = xml(&path);
        let changed = xml(&edited);
        assert_eq!(
            changed,
            original.replacen("Công thức thử", "Công thức mới", 1)
        );
    }
    #[test]
    fn rich_selection_keyboard_save_and_roundtrip() {
        use eframe::egui::{
            self, Event, Id, Key, Modifiers, RawInput, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rich.docx");
        let mut doc = crate::document::Document::new(7, "docx").unwrap();
        let target = Target::Paragraph(0);
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.edit_text(target, "Đầu chữ Ω cuối".into()));
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("strong".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let field = Id::new(("compose_text", 7u64, target));
        let render = |doc: &mut crate::document::Document, input: RawInput| {
            let out = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!out.shapes.is_empty());
        };
        render(&mut doc, RawInput::default());
        ctx.memory_mut(|m| m.request_focus(field));
        let mut edit = TextEdit::load_state(&ctx, field).unwrap();
        edit.cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(4), CCursor::new(9))));
        edit.store(&ctx, field);
        render(&mut doc, RawInput::default());
        let crate::document::Content::Composer(c) = &doc.content else {
            panic!()
        };
        assert_eq!(c.selection, Some(4..9));
        let modifiers = Modifiers {
            command: true,
            ctrl: true,
            ..Default::default()
        };
        for key in [Key::B, Key::I, Key::U] {
            render(
                &mut doc,
                RawInput {
                    modifiers,
                    events: vec![Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
            );
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        let before = c.format();
        let mut f = before;
        f.font = 1;
        f.size = 18;
        f.color = 2;
        assert!(c.apply_ribbon(before, f, false));
        let p = c.state.para(target).unwrap();
        let chunks = p.styled_text();
        assert_eq!(
            chunks.iter().map(|(s, _)| *s).collect::<Vec<_>>(),
            vec!["Đầu ", "chữ Ω", " cuối"]
        );
        assert!(!chunks[0].1.bold && !chunks[2].1.bold);
        assert!(chunks[1].1.bold && chunks[1].1.italic && chunks[1].1.underline);
        assert_eq!(chunks[1].1.font, 1);
        assert_eq!(chunks[1].1.size, 18);
        assert_eq!(chunks[1].1.color, 2);
        assert!(doc.dirty);
        doc.save(&path).unwrap();
        if let Some(dest) = std::env::var_os("DT_RICH_SMOKE_OUTPUT") {
            std::fs::copy(&path, dest).unwrap();
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo());
        assert_eq!(c.state.para(target).unwrap().styled_text()[1].1.font, 0);
        assert!(c.redo());
        assert_eq!(c.state.para(target).unwrap().styled_text()[1].1.font, 1);
        let crate::document::Content::Word(w) =
            crate::document::Document::open(8, &path).unwrap().content
        else {
            panic!()
        };
        assert_eq!(w.body_text(), "Đầu chữ Ω cuối");
        assert_eq!(w.parts[0].paragraphs[0].runs.len(), 3);
    }
    #[test]
    fn rich_edits_preserve_unselected_runs_and_unicode_positions() {
        let mut c = Composer::default();
        let t = Target::Paragraph(0);
        c.edit_text(t, "aaaa😀ắ".into());
        c.selection = Some(1..3);
        let before = c.format();
        let mut after = before;
        after.bold = true;
        assert!(c.apply_ribbon(before, after, false));
        c.selection = Some(2..2);
        assert!(c.edit_text_at(t, "aaa😀ắ".into(), Some(1))); // backspace the selected-style a
        let p = c.state.para(t).unwrap();
        assert_eq!(
            p.styled_text()
                .iter()
                .map(|(s, f)| (*s, f.bold))
                .collect::<Vec<_>>(),
            vec![("a", false), ("a", true), ("a😀ắ", false)]
        );
        c.selection = Some(1..2);
        assert!(c.edit_text_at(t, "aViệta😀ắ".into(), Some(5)));
        let p = c.state.para(t).unwrap();
        assert_eq!(
            p.styled_text()
                .iter()
                .map(|(s, f)| (*s, f.bold))
                .collect::<Vec<_>>(),
            vec![("a", false), ("Việt", true), ("a😀ắ", false)]
        );
        c.selection = Some(1..5);
        let before = c.format();
        let mut after = before;
        after.italic = true;
        assert!(c.apply_ribbon(before, after, false));
        assert!(c.state.para(t).unwrap().styled_text()[1].1.bold);
        assert!(c.state.para(t).unwrap().styled_text()[1].1.italic);
        assert!(c.undo());
        assert!(!c.state.para(t).unwrap().styled_text()[1].1.italic);
    }
    #[test]
    fn composer_stores_format_table_layout_header_footer_and_undo() {
        let mut c = Composer::default();
        assert!(c.edit_text(Target::Paragraph(0), "Tiêu đề & <2027>".into()));
        let f = Format {
            font: 1,
            size: 18,
            bold: true,
            italic: true,
            underline: true,
            align: Align::Center,
            spacing: 360,
            color: 2,
        };
        assert!(c.apply_format(f));
        assert!(c.insert_table(2, 3));
        let cell = c.active;
        assert!(c.edit_text(cell, "Ô bảng".into()));
        assert!(c.select_header());
        assert!(c.edit_text(Target::Header, "Đầu trang".into()));
        assert!(c.select_footer());
        assert!(c.edit_text(Target::Footer, "Chân trang".into()));
        assert!(c.toggle_page_number());
        assert!(c.change(|s| {
            s.landscape = true;
            s.margin = 720;
        }));
        let mut output = tempfile::tempfile().unwrap();
        c.save(&mut output).unwrap();
        let mut z = ZipArchive::new(output.try_clone().unwrap()).unwrap();
        let xml = ooxml::read(&mut z, "word/document.xml").unwrap();
        for token in [
            "Tiêu đề &amp; &lt;2027&gt;",
            "<w:b/>",
            "<w:i/>",
            "w:val=\"single\"",
            "w:ascii=\"Arial\"",
            "w:val=\"36\"",
            "w:val=\"center\"",
            "w:line=\"360\"",
            "<w:tbl>",
            "Ô bảng",
            "w:orient=\"landscape\"",
            "w:top=\"720\"",
            "w:headerReference",
            "w:footerReference",
        ] {
            assert!(xml.contains(token), "{token}");
        }
        assert_eq!(xml.matches("<w:tc>").count(), 6);
        assert!(
            ooxml::read(&mut z, "word/header1.xml")
                .unwrap()
                .contains("Đầu trang")
        );
        let fxml = ooxml::read(&mut z, "word/footer1.xml").unwrap();
        assert!(fxml.contains("Chân trang") && fxml.contains(" PAGE "));
        drop(z);
        output.rewind().unwrap();
        let mut bytes = vec![];
        output.read_to_end(&mut bytes).unwrap();
        let opened = crate::word::WordDoc::open(bytes).unwrap();
        assert_eq!(opened.parts.len(), 3);
        assert!(opened.body_text().contains("Ô bảng"));
        assert!(c.undo());
        assert!(!c.state.landscape);
        assert!(c.redo());
        assert!(c.state.landscape);
    }
    #[test]
    fn new_doc_entry_point_saves_and_keeps_undo_after_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("new.docx");
        let mut doc = crate::document::Document::new(1, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(Target::Paragraph(0), "Tiêu đề thử".into());
        c.apply_format(Format {
            font: 1,
            size: 18,
            bold: true,
            italic: true,
            underline: true,
            align: Align::Center,
            spacing: 360,
            color: 2,
        });
        c.insert_table(2, 3);
        c.edit_text(c.active, "Ô bảng".into());
        c.select_header();
        c.edit_text(Target::Header, "Đầu trang".into());
        c.select_footer();
        c.edit_text(Target::Footer, "Chân trang".into());
        c.toggle_page_number();
        c.change(|s| {
            s.landscape = true;
            s.margin = 720;
        });
        doc.dirty = true;
        doc.save(&path).unwrap();
        assert!(!doc.dirty);
        if let Some(dest) = std::env::var_os("DT_COMPOSER_SMOKE_OUTPUT") {
            std::fs::copy(&path, dest).unwrap();
        }
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        assert!(c.undo());
        assert!(!c.state.landscape);
        assert!(c.redo());
        assert!(c.state.landscape);
        let crate::document::Content::Word(w) =
            crate::document::Document::open(2, &path).unwrap().content
        else {
            panic!()
        };
        assert_eq!(w.parts.len(), 3);
        assert!(w.body_text().contains("Tiêu đề thử"));
        let ctx = eframe::egui::Context::default();
        let mut fonts = eframe::egui::FontDefinitions::default();
        fonts.families.insert(
            eframe::egui::FontFamily::Name("strong".into()),
            fonts.families[&eframe::egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        for i in 0..3 {
            let crate::document::Content::Composer(c) = &mut doc.content else {
                panic!()
            };
            c.ribbon = i;
            let view = ctx.run(eframe::egui::RawInput::default(), |ctx| {
                crate::view::document(ctx, &mut doc, 1., true).unwrap()
            });
            assert!(!view.shapes.is_empty());
        }
    }
    #[test]
    fn rejected_invalid_content_and_bounded_tables() {
        let mut c = Composer::default();
        assert!(!c.insert_table(0, 2));
        assert!(!c.insert_table(21, 2));
        assert!(c.edit_text(Target::Paragraph(0), "a\0b".into()));
        let mut f = tempfile::tempfile().unwrap();
        assert!(c.save(&mut f).is_err());
    }
}
