//! Structured authoring for *new* DOCX documents. Imported files remain in the
//! conservative WordDoc editor; they never pass through this serializer.
use crate::ooxml;
use quick_xml::escape::escape;
use std::{collections::HashMap, fs::File, io::Cursor};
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Para {
    pub text: String,
    pub format: Format,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<Para>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Paragraph(Para),
    Table(Table),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Paragraph(usize),
    Cell(usize, usize),
    Header,
    Footer,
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
pub struct State {
    pub blocks: Vec<Block>,
    pub header: Option<Para>,
    pub footer: Option<Para>,
    pub page_number: bool,
    pub paper: Paper,
    pub landscape: bool,
    pub margin: u32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            blocks: vec![Block::Paragraph(Para::default())],
            header: None,
            footer: None,
            page_number: false,
            paper: Paper::A4,
            landscape: false,
            margin: 1440,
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
            Target::Header => self.header.as_ref(),
            Target::Footer => self.footer.as_ref(),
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
            Target::Header => self.header.as_mut(),
            Target::Footer => self.footer.as_mut(),
        }
    }
    pub fn targets(&self) -> Vec<Target> {
        let mut out = vec![];
        if self.header.is_some() {
            out.push(Target::Header);
        }
        for (i, b) in self.blocks.iter().enumerate() {
            match b {
                Block::Paragraph(_) => out.push(Target::Paragraph(i)),
                Block::Table(t) => out.extend((0..t.cells.len()).map(|j| Target::Cell(i, j))),
            }
        }
        if self.footer.is_some() {
            out.push(Target::Footer);
        }
        out
    }
    fn mem(&self) -> usize {
        self.blocks.len() * 64
            + self
                .targets()
                .into_iter()
                .filter_map(|t| self.para(t))
                .map(|p| p.text.len() + 96)
                .sum::<usize>()
    }
    fn width_height(&self) -> (u32, u32) {
        let (w, h) = self.paper.size();
        if self.landscape { (h, w) } else { (w, h) }
    }
}
pub struct Composer {
    pub state: State,
    pub active: Target,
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
        if self.state.para(self.active).is_none() {
            self.active = self
                .state
                .targets()
                .into_iter()
                .next()
                .unwrap_or(Target::Paragraph(0));
        }
    }
    fn push(stack: &mut Vec<State>, s: State) {
        stack.push(s);
        while stack.len() > 32 || stack.iter().map(State::mem).sum::<usize>() > 16 * 1024 * 1024 {
            stack.remove(0);
        }
    }
    pub fn change(&mut self, action: impl FnOnce(&mut State)) -> bool {
        let old = self.state.clone();
        action(&mut self.state);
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
        Self::push(&mut self.redo, std::mem::replace(&mut self.state, prev));
        self.normalize();
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        Self::push(&mut self.undo, std::mem::replace(&mut self.state, next));
        self.normalize();
        true
    }
    pub fn format(&self) -> Format {
        self.state
            .para(self.active)
            .map_or(Format::default(), |p| p.format)
    }
    pub fn apply_format(&mut self, f: Format) -> bool {
        let target = self.active;
        self.change(|s| {
            if let Some(p) = s.para_mut(target) {
                p.format = f;
            }
        })
    }
    pub fn edit_text(&mut self, target: Target, text: String) -> bool {
        // Bound the editor before storing arbitrary paste content and snapshots.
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
        self.change(|s| {
            if let Some(p) = s.para_mut(target) {
                p.text = text;
            }
        })
    }
    fn insert_index(&self) -> usize {
        match self.active {
            Target::Paragraph(i) | Target::Cell(i, _) => i + 1,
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
                }),
            )
        });
        self.active = Target::Paragraph(i);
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
                            format: f
                        };
                        rows * cols
                    ],
                }),
            )
        });
        self.active = Target::Cell(i, 0);
        changed
    }
    pub fn delete_block(&mut self) -> bool {
        let i = match self.active {
            Target::Paragraph(i) | Target::Cell(i, _) => i,
            _ => return false,
        };
        let changed = self.change(|s| {
            if i < s.blocks.len() {
                s.blocks.remove(i);
            }
            if s.blocks.is_empty() {
                s.blocks.push(Block::Paragraph(Para::default()));
            }
        });
        self.normalize();
        changed
    }
    pub fn select_header(&mut self) -> bool {
        let changed = self.change(|s| {
            s.header.get_or_insert_with(Para::default);
        });
        self.active = Target::Header;
        changed
    }
    pub fn select_footer(&mut self) -> bool {
        let changed = self.change(|s| {
            s.footer.get_or_insert_with(Para::default);
        });
        self.active = Target::Footer;
        changed
    }
    pub fn toggle_page_number(&mut self) -> bool {
        self.change(|s| {
            s.page_number = !s.page_number;
            if s.page_number {
                s.footer.get_or_insert_with(Para::default);
            }
        })
    }
    pub fn body_text(&self) -> String {
        self.state
            .blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(p) => p.text.clone(),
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
        if s.mem() > MAX_BYTES || s.blocks.is_empty() || s.blocks.len() > MAX_BLOCKS {
            return Err("Tài liệu mới vượt giới hạn Alpha".into());
        }
        let mut body = String::new();
        let (w, h) = s.width_height();
        let width = w.saturating_sub(s.margin * 2);
        for block in &s.blocks {
            match block {
                Block::Paragraph(p) => body.push_str(&paragraphs(p)?),
                Block::Table(t) => body.push_str(&table(t, width)?),
            }
        }
        let mut section = String::from("<w:sectPr>");
        let mut rels = String::new();
        let mut types = String::new();
        let mut changes = HashMap::new();
        for (kind, para, extra) in [
            ("header", s.header.as_ref(), false),
            ("footer", s.footer.as_ref(), s.page_number),
        ] {
            if para.is_none() && !extra {
                continue;
            }
            let id = if kind == "header" {
                "rIdHeader"
            } else {
                "rIdFooter"
            };
            let root = if kind == "header" { "hdr" } else { "ftr" };
            let mut content = match para {
                Some(p) => paragraphs(p)?,
                None => "<w:p/>".into(),
            };
            if extra {
                content.push_str(r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><w:fldSimple w:instr=" PAGE "><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>"#);
            }
            section.push_str(&format!(
                r#"<w:{kind}Reference w:type="default" r:id="{id}"/>"#
            ));
            rels.push_str(&format!(r#"<Relationship Id="{id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}" Target="{kind}1.xml"/>"#));
            types.push_str(&format!(r#"<Override PartName="/word/{kind}1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml"/>"#));
            changes.insert(format!("word/{kind}1.xml"),format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{root} xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{content}</w:{root}>"#));
        }
        let orientation = if s.landscape { "landscape" } else { "portrait" };
        let m = s.margin;
        section.push_str(&format!(r#"<w:pgSz w:w="{w}" w:h="{h}" w:orient="{orientation}"/><w:pgMar w:top="{m}" w:right="{m}" w:bottom="{m}" w:left="{m}" w:header="360" w:footer="360" w:gutter="0"/></w:sectPr>"#));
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
        ooxml::write(bytes, changes, out)
    }
}
fn xml_char(c: char) -> bool {
    matches!(c as u32,0x9|0xA|0xD|0x20..=0xD7FF|0xE000..=0xFFFD|0x10000..=0x10FFFF)
}
fn paragraphs(p: &Para) -> Result<String> {
    if !p.text.chars().all(xml_char) {
        return Err("Văn bản chứa ký tự XML không hợp lệ".into());
    }
    let f = p.format;
    let font = FONTS.get(f.font).ok_or("Phông chữ không hợp lệ")?;
    let color = COLORS.get(f.color).ok_or("Màu không hợp lệ")?.1;
    let size = f.size.clamp(8, 72) * 2;
    let align = f.align.xml();
    let spacing = f.spacing.clamp(240, 480);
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
    let normalized = p.text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::new();
    for line in normalized.split('\n') {
        out.push_str(&format!(r#"<w:p><w:pPr><w:spacing w:line="{spacing}" w:lineRule="auto"/><w:jc w:val="{align}"/></w:pPr><w:r><w:rPr>{fmt}</w:rPr>"#));
        for (i, segment) in line.split('\t').enumerate() {
            if i > 0 {
                out.push_str("<w:tab/>");
            }
            out.push_str(&format!(
                r#"<w:t xml:space="preserve">{}</w:t>"#,
                escape(segment)
            ));
        }
        out.push_str("</w:r></w:p>");
    }
    Ok(out)
}
fn table(t: &Table, width: u32) -> Result<String> {
    if t.rows == 0 || t.cols == 0 || t.rows > 20 || t.cols > 12 || t.cells.len() != t.rows * t.cols
    {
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
    for row in t.cells.chunks(t.cols) {
        out.push_str("<w:tr>");
        for p in row {
            out.push_str(&format!(
                r#"<w:tc><w:tcPr><w:tcW w:w="{cell}" w:type="dxa"/></w:tcPr>"#
            ));
            out.push_str(&paragraphs(p)?);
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
