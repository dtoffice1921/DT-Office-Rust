//! Loss-averse editing of imported DOCX files. Never reconstruct an existing
//! Word document: edit individual text nodes, leave complex paragraphs locked,
//! and preserve all other XML and package members verbatim.
use crate::ooxml;
#[path = "word_hf.rs"]
mod hf;
pub use hf::{SectionHfKind, SectionHfVariant};
#[path = "word_styles.rs"]
mod styles;
use quick_xml::{
    NsReader,
    escape::{escape, unescape},
    events::{BytesStart, Event},
    name::ResolveResult,
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{Cursor, Read, Seek, Write},
    ops::Range,
};
pub use styles::{EffectiveParagraph, EffectiveRun, StyleSheet};
#[path = "word_images.rs"]
mod images;
pub use images::PictureSlot;
#[path = "word_math.rs"]
mod math;
pub use math::EquationSlot;
use zip::{ZipArchive, ZipWriter};

type Result<T> = std::result::Result<T, String>;
const MAIN: &str = "word/document.xml";
const REL: &str = "word/_rels/document.xml.rels";
const LIMIT: usize = 32 * 1024 * 1024;
const PARAGRAPH_LIMIT: usize = 1024 * 1024;
const SPLIT_PART_LIMIT: usize = 2 * 1024 * 1024;
const SNAPSHOT_LIMIT: usize = 16 * 1024 * 1024;
const W_NS: &[u8] = b"http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const MC_NS: &[u8] = b"http://schemas.openxmlformats.org/markup-compatibility/2006";
const W_STRICT: &[u8] = b"http://purl.oclc.org/ooxml/wordprocessingml/main";
fn err(e: impl ToString) -> String {
    e.to_string()
}

fn is_word(ns: &ResolveResult<'_>) -> bool {
    matches!(ns, ResolveResult::Bound(n) if n.as_ref() == W_NS || n.as_ref() == W_STRICT)
}
fn local_attr(e: &BytesStart<'_>, name: &[u8]) -> Result<Option<String>> {
    for a in e.attributes() {
        let a = a.map_err(err)?;
        if a.key.local_name().as_ref() == name {
            return Ok(Some(
                unescape(std::str::from_utf8(a.value.as_ref()).map_err(err)?)
                    .map_err(err)?
                    .into_owned(),
            ));
        }
    }
    Ok(None)
}
fn xml<R: Read + Seek>(zip: &mut ZipArchive<R>, name: &str) -> Result<String> {
    let mut s = String::new();
    zip.by_name(name)
        .map_err(err)?
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut s)
        .map_err(err)?;
    if s.len() > LIMIT {
        return Err("Phần XML Word vượt 32 MiB".into());
    }
    // The lossless byte-span editor writes UTF-8. Never introduce UTF-8
    // text into a package part whose XML declaration specifies another encoding.
    let mut reader = quick_xml::Reader::from_str(&s);
    if let Event::Decl(decl) = reader.read_event().map_err(err)? {
        if let Some(encoding) = decl.encoding() {
            if !encoding
                .map_err(err)?
                .as_ref()
                .eq_ignore_ascii_case(b"utf-8")
            {
                return Err("Chưa hỗ trợ mã hóa XML Word khác UTF-8".into());
            }
        }
    }
    Ok(s)
}
fn member_target(target: &str) -> Option<String> {
    // Reject external, escaped, ambiguous and traversing targets. Unknown
    // relationship forms remain in the original package, not edited.
    if target.contains(['%', '\\', ':', '?', '#']) {
        return None;
    }
    let path = if let Some(abs) = target.strip_prefix('/') {
        abs.to_owned()
    } else {
        format!("word/{target}")
    };
    if !path.starts_with("word/")
        || path
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return None;
    }
    Some(path)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Body,
    Header,
    Footer,
    Settings,
}
impl Kind {
    fn root(self) -> &'static str {
        match self {
            Self::Body => "document",
            Self::Header => "hdr",
            Self::Footer => "ftr",
            Self::Settings => "settings",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Body => "Nội dung",
            Self::Header => "Đầu trang",
            Self::Footer => "Chân trang",
            Self::Settings => "Cài đặt",
        }
    }
}
fn relationships(s: &str) -> Result<Vec<(Kind, String, String)>> {
    let mut r = NsReader::from_str(s);
    let mut parts = vec![];
    loop {
        let (ns, event) = r.read_resolved_event().map_err(err)?;
        match event {
            Event::Start(e) | Event::Empty(e)
                if e.local_name().as_ref() == b"Relationship"
                    && matches!(ns, ResolveResult::Bound(n) if n.as_ref()==b"http://schemas.openxmlformats.org/package/2006/relationships") =>
            {
                if local_attr(&e, b"TargetMode")?.as_deref() == Some("External") {
                    continue;
                }
                let typ = local_attr(&e, b"Type")?.unwrap_or_default();
                let kind = match typ.rsplit('/').next() {
                    Some("header") => Kind::Header,
                    Some("footer") => Kind::Footer,
                    Some("settings") => Kind::Settings,
                    _ => continue,
                };
                if let Some(path) = local_attr(&e, b"Target")?.and_then(|t| member_target(&t)) {
                    if path != MAIN {
                        parts.push((kind, path, local_attr(&e, b"Id")?.unwrap_or_default()));
                    }
                }
            }
            Event::DocType(_) => return Err("Không hỗ trợ DTD trong DOCX".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(parts)
}
fn settings_protected(s: &str) -> Result<bool> {
    let mut r = NsReader::from_str(s);
    loop {
        let (ns, event) = r.read_resolved_event().map_err(err)?;
        match event {
            Event::Start(e) | Event::Empty(e)
                if is_word(&ns) && e.local_name().as_ref() == b"documentProtection" =>
            {
                return Ok(true);
            }
            Event::DocType(_) => return Err("Không hỗ trợ DTD trong DOCX".into()),
            Event::Eof => return Ok(false),
            _ => {}
        }
    }
}

// Only direct, recognized rPr properties for display; inherited Word styles
// and unsupported properties remain untouched in the source bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub half_points: Option<u16>,
    pub color: Option<[u8; 3]>,
    // Some only when all four script faces are explicitly the same known font.
    pub font: Option<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleKind {
    Bold,
    Italic,
    Underline,
    Size,
    Color,
    Font,
}
impl StyleKind {
    fn index(self) -> usize {
        match self {
            Self::Bold => 0,
            Self::Italic => 1,
            Self::Underline => 2,
            Self::Size => 3,
            Self::Color => 4,
            Self::Font => 5,
        }
    }
    fn rank(self) -> usize {
        match self {
            Self::Bold => rpr_rank("b"),
            Self::Italic => rpr_rank("i"),
            Self::Underline => rpr_rank("u"),
            Self::Size => rpr_rank("sz"),
            Self::Color => rpr_rank("color"),
            Self::Font => rpr_rank("rFonts"),
        }
    }
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "b" => Self::Bold,
            "i" => Self::Italic,
            "u" => Self::Underline,
            "sz" => Self::Size,
            "color" => Self::Color,
            "rFonts" => Self::Font,
            _ => return None,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleEdit {
    Bold(bool),
    Italic(bool),
    Underline(bool),
    Size(u16),
    Color([u8; 3]),
    Font(usize),
}
impl StyleEdit {
    pub fn kind(self) -> StyleKind {
        match self {
            Self::Bold(_) => StyleKind::Bold,
            Self::Italic(_) => StyleKind::Italic,
            Self::Underline(_) => StyleKind::Underline,
            Self::Size(_) => StyleKind::Size,
            Self::Color(_) => StyleKind::Color,
            Self::Font(_) => StyleKind::Font,
        }
    }
    fn apply(self, style: &mut DirectStyle) {
        match self {
            Self::Bold(v) => style.bold = v,
            Self::Italic(v) => style.italic = v,
            Self::Underline(v) => style.underline = v,
            Self::Size(v) => style.half_points = Some(v),
            Self::Color(v) => style.color = Some(v),
            Self::Font(v) => style.font = Some(v),
        }
    }
    fn matches(self, style: DirectStyle) -> bool {
        let mut after = style;
        self.apply(&mut after);
        after == style
    }
    fn xml(self, ns: &str) -> String {
        let (name, value) = match self {
            Self::Bold(v) => ("b", if v { "1" } else { "0" }.into()),
            Self::Italic(v) => ("i", if v { "1" } else { "0" }.into()),
            Self::Underline(v) => ("u", if v { "single" } else { "none" }.into()),
            Self::Size(v) => ("sz", v.to_string()),
            Self::Color([r, g, b]) => ("color", format!("{r:02X}{g:02X}{b:02X}")),
            Self::Font(v) => {
                let face = crate::composer::FONTS[v];
                return format!(
                    r#"<dtw:rFonts xmlns:dtw="{ns}" dtw:ascii="{face}" dtw:hAnsi="{face}" dtw:eastAsia="{face}" dtw:cs="{face}"/>"#
                );
            }
        };
        // The local prefix is bound to the actual run namespace. No reliance
        // on arbitrary document prefixes or default attribute namespaces.
        format!(r#"<dtw:{name} xmlns:dtw="{ns}" dtw:val="{value}"/>"#)
    }
}
// Insert new direct properties before their customary OOXML successors,
// preserving the existing order and bytes of every unrelated property.
fn rpr_rank(name: &str) -> usize {
    [
        "rStyle",
        "rFonts",
        "b",
        "bCs",
        "i",
        "iCs",
        "caps",
        "smallCaps",
        "strike",
        "dstrike",
        "outline",
        "shadow",
        "emboss",
        "imprint",
        "noProof",
        "snapToGrid",
        "vanish",
        "webHidden",
        "color",
        "spacing",
        "w",
        "kern",
        "position",
        "sz",
        "szCs",
        "highlight",
        "u",
        "effect",
        "bdr",
        "shd",
        "fitText",
        "vertAlign",
        "rtl",
        "cs",
        "em",
        "lang",
        "eastAsianLayout",
        "specVanish",
        "oMath",
        "rPrChange",
    ]
    .iter()
    .position(|&v| v == name)
    .unwrap_or(usize::MAX)
}
type StyleOverrides = [Option<StyleEdit>; 6];
#[derive(Debug)]
struct RprAnchor {
    opening: Range<usize>,
    name: String,
    empty: bool,
}
#[derive(Debug)]
struct StyleAnchor {
    ns: &'static str,
    run_end: usize,
    run_range: Range<usize>,
    split_safe: bool,
    first_text: usize,
    rpr: Option<RprAnchor>,
    rpr_children: Vec<(usize, usize)>,
    rpr_close: Option<usize>,
    properties: [Option<Range<usize>>; 6],
    blocked: [bool; 6],
    valid: bool,
}
impl StyleAnchor {
    fn patches(
        &self,
        source: &str,
        overrides: &StyleOverrides,
    ) -> Result<Vec<(Range<usize>, String)>> {
        if !self.valid {
            return Err("Cấu trúc run không hỗ trợ định dạng an toàn".into());
        }
        let mut patches = vec![];
        let mut missing = vec![];
        for (i, v) in overrides.iter().enumerate() {
            if let Some(edit) = v {
                if self.blocked[i] || edit.kind().index() != i {
                    return Err("Thuộc tính định dạng phức tạp; giữ nguyên".into());
                }
                let xml = edit.xml(self.ns);
                if let Some(range) = &self.properties[i] {
                    patches.push((range.clone(), xml));
                } else {
                    missing.push((edit.kind().rank(), xml));
                }
            }
        }
        if !missing.is_empty() {
            missing.sort_by_key(|(rank, _)| *rank);
            let insert = missing
                .iter()
                .map(|(_, xml)| xml.as_str())
                .collect::<String>();
            if let Some(rpr) = &self.rpr {
                if rpr.empty {
                    let tag = source
                        .get(rpr.opening.clone())
                        .ok_or("Thẻ rPr không hợp lệ")?;
                    let start = tag.strip_suffix("/>").ok_or("Thẻ rPr rỗng không hợp lệ")?;
                    patches.push((
                        rpr.opening.clone(),
                        format!("{start}>{insert}</{}>", rpr.name),
                    ));
                } else {
                    let close = self.rpr_close.ok_or("Thẻ rPr chưa đóng")?;
                    let mut inserts = std::collections::BTreeMap::<usize, String>::new();
                    for (rank, xml) in missing {
                        let pos = self
                            .rpr_children
                            .iter()
                            .find(|(r, _)| *r > rank)
                            .map_or(close, |(_, pos)| *pos);
                        inserts.entry(pos).or_default().push_str(&xml);
                    }
                    patches.extend(inserts.into_iter().map(|(pos, value)| (pos..pos, value)));
                }
            } else {
                patches.push((
                    self.run_end..self.run_end,
                    format!(r#"<dtw:rPr xmlns:dtw="{}">{insert}</dtw:rPr>"#, self.ns),
                ));
            }
        }
        Ok(patches)
    }
}
#[derive(Debug)]
pub struct Run {
    preview_hint: Option<styles::RunHint>,
    tag: Range<usize>,
    span: Range<usize>,
    original: String,
    pub text: String,
    pub soft_break: bool,
    page_field: Option<usize>,
    pub style: DirectStyle,
    original_style: DirectStyle,
    overrides: StyleOverrides,
    style_anchor: Option<StyleAnchor>,
    space: Option<String>,
}
// Direct spacing metadata, including the untouched paragraph spacing flags.
// Raw decoded attribute values also catch unexpected changes to other slots.
// Missing lineRule means auto in Word; explicit edits write both attributes.
const SPACING_ATTRS: [&str; 8] = [
    "line",
    "lineRule",
    "before",
    "after",
    "beforeLines",
    "afterLines",
    "beforeAutospacing",
    "afterAutospacing",
];
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParagraphSpacing {
    values: [Option<String>; 8],
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpacingEdit {
    Line(u16),
    Before(u16), // twips (20 per point)
    After(u16),
}
impl SpacingEdit {
    fn fields(self) -> Vec<(usize, String)> {
        match self {
            Self::Line(n) => vec![(0, n.to_string()), (1, "auto".into())],
            Self::Before(n) => vec![(2, n.to_string())],
            Self::After(n) => vec![(3, n.to_string())],
        }
    }
    fn supported(self) -> bool {
        match self {
            Self::Line(n) => [240, 276, 360, 480].contains(&n),
            Self::Before(n) | Self::After(n) => n <= 1440,
        }
    }
}
impl ParagraphSpacing {
    fn allows(&self, edit: SpacingEdit) -> bool {
        // A line-based or automatic gap overrides a point-based gap. Do not
        // silently delete those settings when asked to change an ordinary gap.
        let explicit_gap = |lines: usize, automatic: usize| {
            self.values[lines].is_none()
                && self.values[automatic]
                    .as_deref()
                    .is_none_or(|v| matches!(v, "0" | "false" | "off"))
        };
        match edit {
            SpacingEdit::Line(_) => self.values[1]
                .as_deref()
                .is_none_or(|v| matches!(v, "auto" | "exact" | "atLeast")),
            SpacingEdit::Before(_) => explicit_gap(4usize, 6usize),
            SpacingEdit::After(_) => explicit_gap(5usize, 7usize),
        }
    }
    pub fn auto_line(&self) -> Option<u16> {
        if self.values[1].as_deref().is_none_or(|v| v == "auto") {
            self.values[0].as_deref()?.parse().ok()
        } else {
            None
        }
    }
    pub fn before(&self) -> Option<u16> {
        self.allows(SpacingEdit::Before(0))
            .then(|| self.values[2].as_deref()?.parse().ok())
            .flatten()
    }
    pub fn after(&self) -> Option<u16> {
        self.allows(SpacingEdit::After(0))
            .then(|| self.values[3].as_deref()?.parse().ok())
            .flatten()
    }
    pub fn preview_height(&self, natural: f32, zoom: f32) -> Option<f32> {
        let line = self.values[0].as_deref()?.parse::<u32>().ok()?;
        if line == 0 {
            return None;
        }
        // Bound the preview and never clip tall glyphs. Word applies exact
        // spacing, grid, and inherited fonts differently; this is approximate.
        let height = match self.values[1].as_deref() {
            None | Some("auto") => natural * (line as f32 / 240.).clamp(1., 4.),
            Some("exact" | "atLeast") => (line as f32 * zoom / 15.).clamp(natural, natural * 4.),
            _ => return None,
        };
        Some(height)
    }
}
#[derive(Debug)]
struct SpacingAnchor {
    range: Range<usize>,
    values: [Option<Range<usize>>; 8],
    // A fresh local prefix for attributes that did not exist on the leaf.
    prefix: String,
}
impl SpacingAnchor {
    fn patch(&self, source: &str, ns: &str, edit: SpacingEdit) -> Result<(Range<usize>, String)> {
        let mut tag = source
            .get(self.range.clone())
            .ok_or("Thẻ spacing không hợp lệ")?
            .to_owned();
        let mut changes = vec![];
        let mut added = String::new();
        for (i, value) in edit.fields() {
            if let Some(r) = &self.values[i] {
                changes.push((r.clone(), value));
            } else {
                added.push_str(&format!(
                    r#" {}:{}="{}""#,
                    self.prefix, SPACING_ATTRS[i], value
                ));
            }
        }
        // Only the value contents change, even if the source uses a different
        // prefix, single quotes, whitespace, or an entity spelling.
        changes.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
        for (r, v) in changes {
            if tag.get(r.clone()).is_none() {
                return Err("Vùng thuộc tính spacing không hợp lệ".into());
            }
            tag.replace_range(r, &v);
        }
        if !added.is_empty() {
            let body = tag.strip_suffix("/>").ok_or("Thẻ spacing không rỗng")?;
            tag = format!(r#"{body} xmlns:{}="{ns}"{added}/>"#, self.prefix);
        }
        Ok((self.range.clone(), tag))
    }
}
// Track direct paragraph properties; the rest of pPr is never rebuilt.
#[derive(Debug)]
struct AlignAnchor {
    ns: &'static str,
    p_end: usize,
    ppr: Option<RprAnchor>,
    before_successor: Option<usize>,
    before_spacing_successor: Option<usize>,
    close: Option<usize>,
    jc: Option<Range<usize>>,
    spacing: Option<Box<SpacingAnchor>>,
    spacing_seen: bool,
    spacing_blocked: bool,
    blocked: bool,
    seen_run: bool,
}
impl AlignAnchor {
    fn insert(
        &self,
        source: &str,
        xml: &str,
        before: Option<usize>,
    ) -> Result<(Range<usize>, String)> {
        if self.blocked {
            return Err("Thuộc tính đoạn phức tạp; giữ nguyên".into());
        }
        if let Some(ppr) = &self.ppr {
            if ppr.empty {
                let tag = source
                    .get(ppr.opening.clone())
                    .and_then(|t| t.strip_suffix("/>"))
                    .ok_or("Thẻ pPr không hợp lệ")?;
                return Ok((ppr.opening.clone(), format!("{tag}>{xml}</{}>", ppr.name)));
            }
            let pos = before.or(self.close).ok_or("Thẻ pPr chưa đóng")?;
            return Ok((pos..pos, xml.into()));
        }
        let ns = self.ns;
        Ok((
            self.p_end..self.p_end,
            format!(r#"<dtw:pPr xmlns:dtw="{ns}">{xml}</dtw:pPr>"#),
        ))
    }
    fn patch(&self, source: &str, align: crate::composer::Align) -> Result<(Range<usize>, String)> {
        use crate::composer::Align;
        if self.blocked {
            return Err("Thuộc tính đoạn phức tạp; giữ nguyên".into());
        }
        let val = match align {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Justify => "both",
        };
        let ns = self.ns;
        let jc = format!(r#"<dtw:jc xmlns:dtw="{ns}" dtw:val="{val}"/>"#);
        if let Some(range) = &self.jc {
            return Ok((range.clone(), jc));
        }
        self.insert(source, &jc, self.before_successor)
    }
    fn patch_spacing(&self, source: &str, edit: SpacingEdit) -> Result<(Range<usize>, String)> {
        if self.blocked || self.spacing_blocked {
            return Err("Thuộc tính giãn đoạn phức tạp; giữ nguyên".into());
        }
        if let Some(anchor) = &self.spacing {
            return anchor.patch(source, self.ns, edit);
        }
        if self.spacing_seen {
            return Err("Không thể định vị thẻ spacing".into());
        }
        let attrs = edit
            .fields()
            .iter()
            .map(|(i, v)| format!(r#" dtw:{}="{v}""#, SPACING_ATTRS[*i]))
            .collect::<String>();
        let ns = self.ns;
        let xml = format!(r#"<dtw:spacing xmlns:dtw="{ns}"{attrs}/>"#);
        self.insert(source, &xml, self.before_spacing_successor)
    }
}
fn ppr_rank(name: &str) -> Option<usize> {
    [
        "pStyle",
        "keepNext",
        "keepLines",
        "pageBreakBefore",
        "framePr",
        "widowControl",
        "numPr",
        "suppressLineNumbers",
        "pBdr",
        "shd",
        "tabs",
        "suppressAutoHyphens",
        "kinsoku",
        "wordWrap",
        "overflowPunct",
        "topLinePunct",
        "autoSpaceDE",
        "autoSpaceDN",
        "bidi",
        "adjustRightInd",
        "snapToGrid",
        "spacing",
        "ind",
        "contextualSpacing",
        "mirrorIndents",
        "suppressOverlap",
        "jc",
        "textDirection",
        "textAlignment",
        "textboxTightWrap",
        "outlineLvl",
        "divId",
        "cnfStyle",
        "rPr",
        "sectPr",
        "pPrChange",
    ]
    .iter()
    .position(|&n| n == name)
}
// Physical anchors support safe structural paragraph edits.
// Original paragraph IDs are never duplicated; the first retains its exact tag.
#[derive(Debug)]
struct ParagraphSplitAnchor {
    range: Range<usize>,
    opening_end: usize,
    close: usize,
    ppr_end: Option<usize>,
    new_opening: String,
    has_identity: bool,
    safe: bool,
}
fn clone_ppr_leaf(name: &str, attr: &[u8]) -> bool {
    match name {
        "spacing" => SPACING_ATTRS.iter().any(|s| s.as_bytes() == attr),
        "ind" => matches!(
            attr,
            b"left"
                | b"right"
                | b"start"
                | b"end"
                | b"leftChars"
                | b"rightChars"
                | b"startChars"
                | b"endChars"
                | b"hanging"
                | b"hangingChars"
                | b"firstLine"
                | b"firstLineChars"
        ),
        "pStyle"
        | "keepNext"
        | "keepLines"
        | "widowControl"
        | "contextualSpacing"
        | "jc"
        | "outlineLvl"
        | "suppressLineNumbers"
        | "suppressAutoHyphens"
        | "snapToGrid"
        | "mirrorIndents"
        | "adjustRightInd"
        | "ilvl"
        | "numId" => attr == b"val",
        _ => false,
    }
}
fn clone_ppr_leaf_name(name: &str) -> bool {
    matches!(
        name,
        "spacing"
            | "ind"
            | "pStyle"
            | "keepNext"
            | "keepLines"
            | "widowControl"
            | "contextualSpacing"
            | "jc"
            | "outlineLvl"
            | "suppressLineNumbers"
            | "suppressAutoHyphens"
            | "snapToGrid"
            | "mirrorIndents"
            | "adjustRightInd"
    )
}
fn cloned_run_xml(source: &str, run: &Run, text: &str) -> Result<String> {
    let anchor = run
        .style_anchor
        .as_ref()
        .filter(|a| a.split_safe)
        .ok_or("Run phức tạp; giữ nguyên")?;
    if !(anchor.run_range.start <= run.tag.start
        && run.tag.end <= run.span.start
        && run.span.end <= anchor.run_range.end)
    {
        return Err("Vùng XML run không hợp lệ".into());
    }
    if !text.chars().all(xml_char) {
        return Err("Ký tự không hỗ trợ".into());
    }
    if run.soft_break {
        return Ok(format!(
            r#"{}<dtwbr:t xmlns:dtwbr="{}" xml:space="preserve">{}</dtwbr:t>{}"#,
            &source[anchor.run_range.start..run.tag.start],
            anchor.ns,
            escape(text),
            &source[run.tag.end..anchor.run_range.end]
        ));
    }
    let mut tag = source
        .get(run.tag.clone())
        .ok_or("Thẻ chữ không hợp lệ")?
        .to_owned();
    if (text.starts_with(' ') || text.ends_with(' ')) && run.space.as_deref() != Some("preserve") {
        if run.space.is_some() {
            return Err("Không tách tại khoảng trắng xml:space=default".into());
        }
        tag = tag
            .strip_suffix('>')
            .ok_or("Thẻ chữ không hợp lệ")?
            .to_owned()
            + " xml:space=\"preserve\">";
    }
    Ok(format!(
        "{}{}{}{}{}",
        &source[anchor.run_range.start..run.tag.start],
        tag,
        &source[run.tag.end..run.span.start],
        escape(text),
        &source[run.span.end..anchor.run_range.end]
    ))
}
// Clone the verified physical run envelope and its rPr. Replace only the
// text element with a line-break leaf; never copy a foreign namespace prefix.
fn cloned_break_xml(source: &str, run: &Run) -> Result<String> {
    let a = run
        .style_anchor
        .as_ref()
        .filter(|a| a.split_safe)
        .ok_or("Run phức tạp; giữ nguyên")?;
    if run.soft_break {
        return Ok(source[a.run_range.clone()].to_owned());
    }
    let close = source
        .get(run.span.end..a.run_range.end)
        .ok_or("Thiếu thẻ đóng chữ")?;
    let end = close.find('>').ok_or("Thiếu thẻ đóng chữ")? + run.span.end + 1;
    if !close.starts_with("</") || run.tag.start < a.run_range.start || end > a.run_range.end {
        return Err("Vùng chữ không hợp lệ".into());
    }
    Ok(format!(
        r#"{}<dtwbr:br xmlns:dtwbr="{}"/>{}"#,
        &source[a.run_range.start..run.tag.start],
        a.ns,
        &source[end..a.run_range.end]
    ))
}
#[derive(Default)]
struct ParagraphPieces {
    xml: String,
    runs: Vec<(String, DirectStyle)>,
}
impl ParagraphPieces {
    fn push(&mut self, xml: &str, text: String, style: DirectStyle) {
        self.xml.push_str(xml);
        self.runs.push((text, style));
    }
}
#[derive(Debug)]
pub struct Paragraph {
    pub picture_slots: Vec<PictureSlot>,
    pub picture_other: bool,
    preview_hint: Option<styles::ParaHint>,
    pub location: String,
    // Text inside drawings/text boxes or an AlternateContent branch is
    // preserved and previewed separately; it is not ordinary body flow.
    pub embedded: bool,
    // Direct ordinary paragraph context, independent of whether a run exists.
    blank_context: bool,
    merge_continuation: bool,
    pub alignment: Option<crate::composer::Align>,
    pub spacing: Option<Box<ParagraphSpacing>>,
    pub contextual_spacing: bool,
    align_anchor: AlignAnchor,
    split_anchor: ParagraphSplitAnchor,
    pub protected: bool,
    pub runs: Vec<Run>,
    pub equation_slots: Vec<EquationSlot>,
    pub equation_other: bool,
    pub equation_tokens: Vec<String>,
    pub has_equation: bool,
    pub has_picture: bool,
    pub has_page_break: bool,
    pub page_break_before: bool,
}
impl Paragraph {
    pub fn plain(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
    pub fn preview_page_runs(&self, number: u32) -> Vec<String> {
        let mut last = None;
        self.runs
            .iter()
            .map(|r| {
                if let Some(field) = r.page_field {
                    let text = if last != Some(field) {
                        number.to_string()
                    } else {
                        String::new()
                    };
                    last = Some(field);
                    text
                } else {
                    last = None;
                    r.text.clone()
                }
            })
            .collect()
    }
    #[cfg(test)]
    pub fn preview_page_text(&self, number: u32) -> String {
        self.preview_page_runs(number).concat()
    }
    pub fn editable(&self) -> bool {
        !self.protected && !self.merge_continuation && !self.runs.is_empty()
    }
    pub fn continuous_editable(&self) -> bool {
        self.editable() && self.runs.iter().map(|r| r.text.len()).sum::<usize>() <= PARAGRAPH_LIMIT
    }
    // Compute one contiguous user edit, then apply it only to the intersected
    // original text nodes. No run, formatting XML or paragraph is rebuilt.
    pub fn proposed_texts(
        &self,
        new: &str,
        selection: Option<Range<usize>>,
        caret: Option<usize>,
    ) -> Result<Vec<String>> {
        if !self.continuous_editable() || new.len() > PARAGRAPH_LIMIT {
            return Err("Đoạn không thể chỉnh liên tục hoặc quá lớn".into());
        }
        if !new.chars().all(|c| xml_char(c) || c == '\n') {
            return Err(
                "Không chèn xuống dòng, tab hoặc ký tự điều khiển vào đoạn Word nhập".into(),
            );
        }
        let old = self.plain();
        if old == new {
            return Ok(self.runs.iter().map(|r| r.text.clone()).collect());
        }
        let a: Vec<char> = old.chars().collect();
        let b: Vec<char> = new.chars().collect();
        let selection = selection.map(|r| {
            if r.is_empty() && b.len() < a.len() {
                let removed = a.len() - b.len();
                if caret.is_some() && caret == r.start.checked_sub(removed) {
                    return r.start.saturating_sub(removed)..r.start;
                }
                if caret == Some(r.start) {
                    return r.start..r.start.saturating_add(removed);
                }
            }
            r
        });
        let exact = selection.filter(|r| {
            r.start <= r.end
                && r.end <= a.len()
                && b.len() >= r.start + a.len() - r.end
                && a[..r.start] == b[..r.start]
                && a[r.end..] == b[b.len() - (a.len() - r.end)..]
        });
        let has_break = self.runs.iter().any(|r| r.soft_break);
        if has_break && exact.is_none() {
            return Err("Không xác định chính xác vùng sửa quanh ngắt dòng mềm".into());
        }
        let (start, end, insert_end) = if let Some(r) = exact {
            (r.start, r.end, b.len() - (a.len() - r.end))
        } else {
            let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
            let suffix = a[prefix..]
                .iter()
                .rev()
                .zip(b[prefix..].iter().rev())
                .take_while(|(x, y)| x == y)
                .count();
            (prefix, a.len() - suffix, b.len() - suffix)
        };
        let insert: String = b[start..insert_end].iter().collect();
        if !insert.chars().all(xml_char) || a[start..end].contains(&'\n') {
            return Err("Chỉ sửa chữ trong cùng dòng; dùng phím ngắt/xóa dòng mềm".into());
        }

        let mut offsets = Vec::with_capacity(self.runs.len());
        let mut offset = 0;
        for run in &self.runs {
            let next = offset + run.text.chars().count();
            offsets.push(offset..next);
            offset = next;
        }
        // A replacement inherits the first selected character's run; an
        // insertion at a seam uses the preceding character's run (or the
        // first available text node at the beginning/empty paragraph).
        let anchor = if start < end {
            start
        } else {
            start.saturating_sub(1)
        };
        let owner = if has_break {
            // Insertion at the start of a line must use a writable node on
            // that line, not the preceding immutable break. Empty w:t nodes
            // remain valid insertion points (including before/after a break).
            let first = self
                .runs
                .iter()
                .zip(&offsets)
                .enumerate()
                .filter(|(_, (run, r))| run.soft_break && r.end <= start)
                .map(|(i, _)| i + 1)
                .last()
                .unwrap_or(0);
            let last = self
                .runs
                .iter()
                .zip(&offsets)
                .enumerate()
                .find(|(_, (run, r))| run.soft_break && r.start >= end)
                .map(|(i, _)| i)
                .unwrap_or(self.runs.len());
            let candidates = first..last;
            candidates
                .clone()
                .find(|&i| !self.runs[i].soft_break && offsets[i].contains(&anchor))
                .or_else(|| {
                    candidates
                        .clone()
                        .rev()
                        .find(|&i| !self.runs[i].soft_break && offsets[i].end <= start)
                })
                .or_else(|| {
                    candidates
                        .clone()
                        .find(|&i| !self.runs[i].soft_break && offsets[i].start == start)
                })
                .ok_or("Dòng chưa có mảnh chữ chỉnh sửa được")?
        } else {
            offsets
                .iter()
                .position(|r| r.contains(&anchor))
                .unwrap_or(0)
        };
        let mut result = Vec::with_capacity(self.runs.len());
        for (i, (run, r)) in self.runs.iter().zip(offsets).enumerate() {
            let overlap = r.start < end && start < r.end;
            if !overlap && (i != owner || insert.is_empty()) {
                result.push(run.text.clone());
                continue;
            }
            let lo = start.saturating_sub(r.start).min(r.len());
            let hi = end.saturating_sub(r.start).min(r.len()).max(lo);
            let mut value: String = run.text.chars().take(lo).collect();
            if i == owner {
                value.push_str(&insert);
            }
            value.extend(run.text.chars().skip(hi));
            result.push(value);
        }
        if result.concat() != new {
            return Err("Không thể xác định chính xác vùng sửa; giữ nguyên đoạn".into());
        }
        Ok(result)
    }
}
pub struct Part {
    pub title: String,
    name: String,
    kind: Kind,
    original: String,
    baseline_modified: bool,
    pub paragraphs: Vec<Paragraph>,
    pub tables: Vec<TableLayout>,
    pub sections: Vec<SectionLayout>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TableLayout {
    pub parent: Option<(usize, usize, usize)>,
    pub widths: Vec<u32>,
    pub rows: Vec<RowLayout>,
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowLayout {
    pub before: usize,
    pub after: usize,
    pub cells: Vec<CellLayout>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellLayout {
    pub span: usize,
    pub vertical: Option<String>,
    pub paragraphs: Vec<usize>,
}
impl Default for CellLayout {
    fn default() -> Self {
        Self {
            span: 1,
            vertical: None,
            paragraphs: vec![],
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SectionLayout {
    pub end_paragraph: Option<usize>,
    pub size: Option<(u32, u32)>,
    pub margins: [Option<i32>; 4],
    pub orientation: Option<String>,
    pub break_type: Option<String>,
    pub first_page: bool,
    pub page_start: Option<u32>,
    pub references: Vec<(String, String, String)>,
}
#[derive(Debug, Clone, Copy)]
pub enum SectionEdit {
    Paper {
        width: u32,
        height: u32,
        landscape: bool,
    },
    Margins([i32; 4]), // top, right, bottom, left, in twips
    PageStart(Option<u32>),
    TitlePage(bool),
}

// Locate only section properties belonging to direct body paragraphs or the
// final body element. Cross-check all anchors, not just the selected ordinal.
fn section_nodes<'a, 'i>(
    doc: &'a roxmltree::Document<'i>,
    part: &Part,
) -> Result<Vec<roxmltree::Node<'a, 'i>>> {
    let root = doc.root_element();
    let ns = root.tag_name().namespace().ok_or("Thiếu namespace Word")?;
    if ![
        std::str::from_utf8(W_NS).unwrap(),
        std::str::from_utf8(W_STRICT).unwrap(),
    ]
    .contains(&ns)
        || !root.has_tag_name((ns, "document"))
    {
        return Err("Không xác định thân bài Word".into());
    }
    let body = root
        .children()
        .filter(|n| n.has_tag_name((ns, "body")))
        .collect::<Vec<_>>();
    if body.len() != 1 {
        return Err("Thân bài không duy nhất".into());
    }
    let mut nodes = Vec::new();
    for node in body[0].children().filter(|n| n.is_element()) {
        if node.has_tag_name((ns, "sectPr")) {
            if node.next_siblings().skip(1).any(|n| n.is_element()) {
                return Err("Section cuối không ở cuối thân bài".into());
            }
            nodes.push((node, None));
        } else if node.has_tag_name((ns, "p")) {
            let ppr = node
                .children()
                .filter(|n| n.has_tag_name((ns, "pPr")))
                .collect::<Vec<_>>();
            if ppr.len() > 1 {
                return Err("Thuộc tính đoạn không duy nhất".into());
            }
            if let Some(ppr) = ppr.first() {
                let props = ppr
                    .children()
                    .filter(|n| n.has_tag_name((ns, "sectPr")))
                    .collect::<Vec<_>>();
                if props.len() > 1 {
                    return Err("Mốc section trùng".into());
                }
                for sec in props {
                    nodes.push((sec, Some(node.range())));
                }
            }
        }
    }
    if nodes.len() != part.sections.len()
        || nodes.is_empty()
        || nodes.last().is_none_or(|(_, p)| p.is_some())
    {
        return Err("Không xác định đầy đủ các phần Word".into());
    }
    for ((_, range), layout) in nodes.iter().zip(&part.sections) {
        if *range
            != layout
                .end_paragraph
                .and_then(|p| part.paragraphs.get(p).map(|p| p.split_anchor.range.clone()))
        {
            return Err("Mốc section không khớp".into());
        }
    }
    Ok(nodes.into_iter().map(|(n, _)| n).collect())
}

// These are the ordered children of CT_SectPr; unknown extensions/revisions
// remain untouched, but we will not edit an ambiguous section.
const SECTION_ORDER: &[&str] = &[
    "headerReference",
    "footerReference",
    "footnotePr",
    "endnotePr",
    "type",
    "pgSz",
    "pgMar",
    "paperSrc",
    "pgBorders",
    "lnNumType",
    "pgNumType",
    "cols",
    "formProt",
    "vAlign",
    "noEndnote",
    "titlePg",
    "textDirection",
    "bidi",
    "rtlGutter",
    "docGrid",
    "printerSettings",
    "sectPrChange",
];
fn validate_section_children(sec: roxmltree::Node<'_, '_>, ns: &str) -> Result<()> {
    let mut previous = 0;
    let mut seen = HashSet::new();
    let mut body_props = false;
    for child in sec.children().filter(|n| n.is_element()) {
        let name = child.tag_name().name();
        let Some(order) = SECTION_ORDER.iter().position(|n| *n == name) else {
            return Err("Section có thuộc tính mở rộng; giữ nguyên".into());
        };
        let reference = matches!(name, "headerReference" | "footerReference");
        if child.tag_name().namespace() != Some(ns)
            || name == "sectPrChange"
            || (reference && body_props)
            || (!reference && (!seen.insert(name) || order < previous))
        {
            return Err("Section có cấu trúc không rõ hoặc đang theo dõi sửa đổi".into());
        }
        if !reference {
            previous = order;
            body_props = true;
        }
    }
    Ok(())
}
fn section_leaf<'a, 'i>(
    sec: roxmltree::Node<'a, 'i>,
    ns: &str,
    name: &str,
) -> Result<Option<roxmltree::Node<'a, 'i>>> {
    let mut iter = sec.children().filter(|n| n.has_tag_name((ns, name)));
    let node = iter.next();
    if iter.next().is_some()
        || node.is_some_and(|n| {
            n.children()
                .any(|c| c.is_element() || c.is_text() && !c.text().unwrap_or("").trim().is_empty())
        })
    {
        return Err("Thuộc tính section không đơn giản".into());
    }
    Ok(node)
}
fn section_prefix(node: roxmltree::Node<'_, '_>) -> Result<String> {
    (0..100)
        .map(|i| format!("dtsec{i}"))
        .find(|p| node.lookup_namespace_uri(Some(p)).is_none())
        .ok_or_else(|| "Không có prefix XML an toàn".into())
}
// Patch only the exact attributes: never serialize sibling properties, and
// preserve unknown but legal attributes (e.g. numbering format and chapter).
fn section_attrs(
    source: &str,
    node: roxmltree::Node<'_, '_>,
    ns: &str,
    fields: &[(&str, Option<String>)],
) -> Result<(Range<usize>, String)> {
    let mut patches = Vec::new();
    let mut added = String::new();
    let prefix = section_prefix(node)?;
    for (name, value) in fields {
        if node
            .attributes()
            .any(|a| a.name() == *name && a.namespace() != Some(ns))
        {
            return Err("Namespace thuộc tính section không rõ".into());
        }
        match (node.attribute_node((ns, *name)), value) {
            (Some(a), Some(v)) => patches.push((a.range_value(), v.clone())),
            (Some(a), None) => patches.push((a.range(), String::new())),
            (None, Some(v)) => added.push_str(&format!(r#" {prefix}:{name}="{v}""#)),
            (None, None) => {}
        }
    }
    if !added.is_empty() {
        let raw = &source[node.range()];
        let (_, end, empty) = xml_opening(raw)?;
        let at = node.range().start + end - if empty { 2 } else { 1 };
        patches.push((at..at, format!(r#" xmlns:{prefix}="{ns}"{added}"#)));
    }
    Ok((
        node.range(),
        patch_xml_fragment(source, node.range(), patches)?,
    ))
}
fn section_insert(
    source: &str,
    sec: roxmltree::Node<'_, '_>,
    ns: &str,
    local: &str,
    attrs: &[(&str, String)],
) -> Result<(Range<usize>, String)> {
    let prefix = section_prefix(sec)?;
    let attrs = attrs
        .iter()
        .map(|(n, v)| format!(r#" {prefix}:{n}="{v}""#))
        .collect::<String>();
    let xml = format!(r#"<{prefix}:{local} xmlns:{prefix}="{ns}"{attrs}/>"#);
    let index = SECTION_ORDER.iter().position(|n| *n == local).unwrap();
    if let Some(next) = sec.children().filter(|n| n.is_element()).find(|n| {
        SECTION_ORDER
            .iter()
            .position(|x| *x == n.tag_name().name())
            .is_some_and(|i| i > index)
    }) {
        return Ok((next.range().start..next.range().start, xml));
    }
    Ok((sec.range(), append_inside(&source[sec.range()], &xml)?))
}
fn section_geometry_ok(s: &SectionLayout, gutter: u32) -> bool {
    let Some((w, h)) = s.size else { return false };
    let [Some(t), Some(r), Some(b), Some(l)] = s.margins else {
        return false;
    };
    (2000..=31680).contains(&w)
        && (2000..=31680).contains(&h)
        && [t, r, b, l].iter().all(|n| (0..=31680).contains(n))
        && ((r + l) as u32).saturating_add(gutter).saturating_add(600) <= w
        && ((t + b) as u32).saturating_add(gutter).saturating_add(600) <= h
}

fn positive(e: &BytesStart<'_>, name: &[u8], max: u32) -> Result<Option<u32>> {
    Ok(local_attr(e, name)?
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|v| *v > 0 && *v <= max))
}

struct TextSpan {
    para: usize,
    tag: Range<usize>,
    start: usize,
    space: Option<String>,
    style: DirectStyle,
    page_field: Option<usize>,
}
#[derive(Default)]
struct Table {
    number: usize,
    row: usize,
    cell: usize,
}

fn embedded_context(path: &[String]) -> bool {
    path.iter().any(|key| {
        matches!(
            key.as_str(),
            "drawing"
                | "pict"
                | "object"
                | "txbxContent"
                | "@mc:Choice"
                | "@mc:Fallback"
                | "@mc:AlternateContent"
        )
    })
}
fn embedded_location(path: &[String]) -> String {
    let mut label = if path.iter().any(|key| key == "txbxContent") {
        "Hộp văn bản · nội dung đối tượng".to_owned()
    } else {
        "Nội dung đối tượng/thay thế".to_owned()
    };
    if let Some(branch) = path
        .iter()
        .rev()
        .find(|key| matches!(key.as_str(), "@mc:Choice" | "@mc:Fallback"))
    {
        label.push_str(if branch == "@mc:Choice" {
            " · Choice"
        } else {
            " · Fallback (dự phòng)"
        });
    }
    label
}
fn parse_part(name: String, kind: Kind, source: String) -> Result<Part> {
    let mut r = NsReader::from_str(&source);
    let mut path: Vec<String> = vec![];
    let mut stack: Vec<usize> = vec![];
    let mut paragraphs: Vec<Paragraph> = vec![];
    let mut tables: Vec<Table> = vec![];
    let mut table_no = 0;
    let mut layouts: Vec<TableLayout> = vec![];
    let mut sections: Vec<SectionLayout> = vec![];
    let mut section_depth: Option<usize> = None;
    let mut structural_nodes = 0usize;
    let mut active_text: Option<TextSpan> = None;
    let mut run_style = DirectStyle::default();
    let mut style_anchor: Option<StyleAnchor> = None;
    let mut math_text: Option<(usize, usize, usize)> = None;
    let mut field_depth = 0usize;
    let mut simple_page_fields = Vec::<(usize, usize)>::new();
    let mut field_serial = 0usize;
    let mut ambiguous_field = false;
    let mut root_seen = false;
    let mut body_seen = false;
    loop {
        let start = r.buffer_position() as usize;
        let (ns, event) = r.read_resolved_event().map_err(err)?;
        if matches!(&ns, ResolveResult::Unknown(_)) {
            return Err("Tiền tố XML Word chưa khai báo".into());
        }
        let word = is_word(&ns);
        let word_ns = match &ns {
            ResolveResult::Bound(n) if n.as_ref() == W_STRICT => {
                Some(std::str::from_utf8(W_STRICT).unwrap())
            }
            ResolveResult::Bound(n) if n.as_ref() == W_NS => {
                Some(std::str::from_utf8(W_NS).unwrap())
            }
            _ => None,
        };
        let mc = matches!(&ns,ResolveResult::Bound(n) if n.as_ref()==MC_NS);
        let math = matches!(ns,ResolveResult::Bound(n) if n.as_ref()==b"http://schemas.openxmlformats.org/officeDocument/2006/math"||n.as_ref()==b"http://purl.oclc.org/ooxml/officeDocument/math");
        let empty = matches!(&event, Event::Empty(_));
        let end = r.buffer_position() as usize;
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let key = if word {
                    local.clone()
                } else if mc {
                    format!("@mc:{local}")
                } else {
                    format!("!{local}")
                };
                let embedded = embedded_context(&path);
                // Validate attributes even inside objects we do not interpret.
                for a in e.attributes() {
                    let a = a.map_err(err)?;
                    let (ans, _) = r.resolve_attribute(a.key);
                    if matches!(ans, ResolveResult::Unknown(_)) {
                        return Err("Tiền tố thuộc tính XML Word chưa khai báo".into());
                    }
                    let value = a.decode_and_unescape_value(r.decoder()).map_err(err)?;
                    if !value
                        .chars()
                        .all(|c| xml_char(c) || matches!(c, '\n' | '\r' | '\t'))
                    {
                        return Err("Ký tự thuộc tính XML Word không hợp lệ".into());
                    }
                }
                if key == "fldSimple"
                    && !empty
                    && local_attr(&e, b"instr")?
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("PAGE"))
                {
                    field_serial += 1;
                    simple_page_fields.push((path.len(), field_serial));
                }
                let preview_soft_break = word
                    && local == "br"
                    && empty
                    && path.last().is_some_and(|s| s == "r")
                    && path.iter().rev().nth(1).is_some_and(|s| s == "p")
                    && matches!(
                        local_attr(&e, b"type")?.as_deref(),
                        None | Some("textWrapping")
                    );
                let mut seen_type = false;
                let safe_soft_break = preview_soft_break
                    && active_text.is_none()
                    && e.attributes().all(|a| {
                        a.is_ok_and(|a| {
                            let k = a.key.as_ref();
                            if k == b"xmlns" || k.starts_with(b"xmlns:") {
                                return true;
                            }
                            let (ans, local) = r.resolve_attribute(a.key);
                            if is_word(&ans)
                                && local.as_ref() == b"type"
                                && !seen_type
                                && a.value.as_ref() == b"textWrapping"
                            {
                                seen_type = true;
                                true
                            } else {
                                false
                            }
                        })
                    });
                if key == "r" && path.last().is_some_and(|v| v == "p") {
                    run_style = DirectStyle::default();
                    style_anchor = if !empty {
                        stack.last().map(|&p| StyleAnchor {
                            ns: word_ns.expect("Word run namespace"),
                            run_end: end,
                            run_range: start..end,
                            split_safe: e.attributes().all(|a| {
                                a.is_ok_and(|a| {
                                    let key = a.key.as_ref();
                                    if key == b"xmlns" || key.starts_with(b"xmlns:") {
                                        return true;
                                    }
                                    let (ans, local) = r.resolve_attribute(a.key);
                                    is_word(&ans)
                                        && matches!(
                                            local.as_ref(),
                                            b"rsidR" | b"rsidRPr" | b"rsidDel"
                                        )
                                })
                            }),
                            first_text: paragraphs[p].runs.len(),
                            rpr: None,
                            rpr_children: vec![],
                            rpr_close: None,
                            properties: std::array::from_fn(|_| None),
                            blocked: [false; 6],
                            valid: true,
                        })
                    } else {
                        None
                    };
                }
                if key == "rPr"
                    && path.len() >= 2
                    && path[path.len() - 1] == "r"
                    && path[path.len() - 2] == "p"
                {
                    if let Some(anchor) = style_anchor.as_mut() {
                        if !e.attributes().all(|a| {
                            a.is_ok_and(|a| {
                                a.key.as_ref() == b"xmlns" || a.key.as_ref().starts_with(b"xmlns:")
                            })
                        }) {
                            anchor.split_safe = false;
                        }
                        if anchor.rpr.is_some()
                            || word_ns != Some(anchor.ns)
                            || stack
                                .last()
                                .is_some_and(|&p| paragraphs[p].runs.len() != anchor.first_text)
                        {
                            anchor.valid = false;
                        } else {
                            anchor.rpr = Some(RprAnchor {
                                opening: start..end,
                                name: String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                                empty,
                            });
                        }
                    }
                }
                if path.len() >= 3
                    && path[path.len() - 1] == "rPr"
                    && path[path.len() - 2] == "r"
                    && path[path.len() - 3] == "p"
                {
                    if let Some(anchor) = style_anchor.as_mut() {
                        // Cloning only known simple leaves with ordinary
                        // formatting attributes, never histories or IDs.
                        let attrs = e.attributes().all(|a| {
                            a.is_ok_and(|a| {
                                let key = a.key.as_ref();
                                if key == b"xmlns" || key.starts_with(b"xmlns:") {
                                    return true;
                                }
                                let (ans, local) = r.resolve_attribute(a.key);
                                is_word(&ans)
                                    && matches!(
                                        local.as_ref(),
                                        b"val"
                                            | b"ascii"
                                            | b"hAnsi"
                                            | b"eastAsia"
                                            | b"cs"
                                            | b"asciiTheme"
                                            | b"hAnsiTheme"
                                            | b"eastAsiaTheme"
                                            | b"cstheme"
                                            | b"hint"
                                    )
                            })
                        });
                        if !empty
                            || word_ns != Some(anchor.ns)
                            || rpr_rank(&local) == usize::MAX
                            || matches!(local.as_str(), "rPrChange" | "oMath")
                            || !attrs
                        {
                            anchor.split_safe = false;
                        }
                        if anchor.rpr_children.len() < 256 {
                            anchor
                                .rpr_children
                                .push((if word { rpr_rank(&local) } else { usize::MAX }, start));
                        } else {
                            anchor.valid = false;
                        }
                    }
                }
                if word
                    && path.len() >= 3
                    && path[path.len() - 1] == "rPr"
                    && path[path.len() - 2] == "r"
                    && path[path.len() - 3] == "p"
                {
                    if let (Some(anchor), Some(kind)) =
                        (style_anchor.as_mut(), StyleKind::from_name(&local))
                    {
                        let i = kind.index();
                        // Only replace an empty, unambiguous property with no
                        // additional attributes. All other rPr bytes remain.
                        let mut font_attrs = std::collections::HashSet::new();
                        let simple_attrs = e.attributes().all(|a| {
                            a.is_ok_and(|a| {
                                let key=a.key.as_ref();
                                // Namespace declarations on this empty leaf
                                // have no scope outside it and may be replaced.
                                if key==b"xmlns"||key.starts_with(b"xmlns:"){return true;}
                                let (ans, local) = r.resolve_attribute(a.key);
                                if !matches!(&ans,ResolveResult::Bound(n) if n.as_ref()==anchor.ns.as_bytes()) {return false;}
                                if kind == StyleKind::Font {
                                    // User explicitly chooses all script faces, so theme selectors
                                    // may be replaced. Hint and unknown attrs are not discarded.
                                    matches!(local.as_ref(), b"ascii"|b"hAnsi"|b"eastAsia"|b"cs"|b"asciiTheme"|b"hAnsiTheme"|b"eastAsiaTheme"|b"cstheme")
                                        && font_attrs.insert(local.as_ref().to_vec())
                                } else { local.as_ref() == b"val" }
                            })
                        });
                        if !empty
                            || !simple_attrs
                            || anchor.properties[i].is_some()
                            || word_ns != Some(anchor.ns)
                        {
                            anchor.blocked[i] = true;
                        } else {
                            anchor.properties[i] = Some(start..end);
                        }
                    }
                    let enabled = |value: Option<String>| {
                        !value
                            .as_deref()
                            .is_some_and(|v| matches!(v, "0" | "false" | "off" | "none"))
                    };
                    match local.as_str() {
                        "b" => run_style.bold = enabled(local_attr(&e, b"val")?),
                        "i" => run_style.italic = enabled(local_attr(&e, b"val")?),
                        "u" => run_style.underline = enabled(local_attr(&e, b"val")?),
                        "sz" => {
                            run_style.half_points = local_attr(&e, b"val")?
                                .and_then(|v| v.parse::<u16>().ok())
                                .filter(|v| (8..=288).contains(v))
                        }
                        "rFonts" => {
                            // Do not treat partial script assignments or theme-driven fonts
                            // as an explicit all-script match in the no-op/history checks.
                            let mut faces = [None; 4];
                            let mut explicit = true;
                            for attr in e.attributes() {
                                let a = attr.map_err(|e| e.to_string())?;
                                if a.key.as_ref() == b"xmlns"
                                    || a.key.as_ref().starts_with(b"xmlns:")
                                {
                                    continue;
                                }
                                let (ans, key) = r.resolve_attribute(a.key);
                                if !matches!(&ans, ResolveResult::Bound(n) if Some(n.as_ref()) == word_ns.map(str::as_bytes))
                                {
                                    explicit = false;
                                    continue;
                                }
                                let idx = match key.as_ref() {
                                    b"ascii" => 0,
                                    b"hAnsi" => 1,
                                    b"eastAsia" => 2,
                                    b"cs" => 3,
                                    _ => {
                                        explicit = false;
                                        continue;
                                    }
                                };
                                let val =
                                    unescape(std::str::from_utf8(a.value.as_ref()).map_err(err)?)
                                        .map_err(err)?;
                                let face = crate::composer::FONTS
                                    .iter()
                                    .position(|name| *name == val.as_ref());
                                if faces[idx].is_some() || face.is_none() {
                                    explicit = false;
                                }
                                faces[idx] = face;
                            }
                            run_style.font = if explicit && faces.iter().all(|f| *f == faces[0]) {
                                faces[0]
                            } else {
                                None
                            };
                        }
                        "color" => {
                            run_style.color = local_attr(&e, b"val")?
                                .filter(|v| v.len() == 6)
                                .and_then(|v| u32::from_str_radix(&v, 16).ok())
                                .map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
                        }
                        _ => {}
                    }
                }
                if path.is_empty() {
                    if root_seen || !word || local != kind.root() {
                        return Err(format!("Phần Word không hợp lệ: {name}"));
                    }
                    root_seen = true;
                }
                if path.len() >= 256 {
                    return Err("Cấu trúc DOCX lồng quá sâu".into());
                }
                if let Some(&p) = stack.last() {
                    let parent = path.last().map(String::as_str);
                    let grandparent = path.iter().rev().nth(1).map(String::as_str);
                    if (parent == Some("p") && !matches!(key.as_str(), "pPr" | "r"))
                        || (parent == Some("r")
                            && grandparent == Some("p")
                            && !matches!(key.as_str(), "rPr" | "t")
                            && !safe_soft_break)
                    {
                        paragraphs[p].protected = true;
                    }
                }
                if let Some(&p) = stack.last() {
                    let parent = path.last().map(String::as_str);
                    let grand = path.iter().rev().nth(1).map(String::as_str);
                    let para = &mut paragraphs[p];
                    let anchor = &mut para.align_anchor;
                    if parent == Some("p") && key == "pPr" {
                        if empty {
                            para.split_anchor.ppr_end = Some(end);
                        }
                        if !e.attributes().all(|a| {
                            a.is_ok_and(|a| {
                                a.key.as_ref() == b"xmlns" || a.key.as_ref().starts_with(b"xmlns:")
                            })
                        }) {
                            para.split_anchor.safe = false;
                        }
                    }
                    if parent == Some("pPr") && grand == Some("p") {
                        let container = matches!(key.as_str(), "rPr" | "numPr");
                        if word_ns!=Some(anchor.ns)||(!container&&(!empty||!clone_ppr_leaf_name(&key)))||
                            !e.attributes().all(|a|a.is_ok_and(|a|{
                                let k=a.key.as_ref();if k==b"xmlns"||k.starts_with(b"xmlns:"){return true;}
                                let (ans,local)=r.resolve_attribute(a.key);
                                !container&&matches!(&ans,ResolveResult::Bound(n) if n.as_ref()==anchor.ns.as_bytes())&&clone_ppr_leaf(&key,local.as_ref())
                            })){
                            para.split_anchor.safe=false;
                        }
                    }
                    if path.len() >= 3
                        && matches!(parent, Some("rPr" | "numPr"))
                        && grand == Some("pPr")
                        && path[path.len() - 3] == "p"
                    {
                        let rp = parent == Some("rPr");
                        let leaf = if rp {
                            rpr_rank(&local) != usize::MAX
                                && !matches!(local.as_str(), "rPrChange" | "oMath")
                        } else {
                            matches!(key.as_str(), "ilvl" | "numId")
                        };
                        if !empty||word_ns!=Some(anchor.ns)||!leaf||!e.attributes().all(|a|a.is_ok_and(|a|{
                            let k=a.key.as_ref();if k==b"xmlns"||k.starts_with(b"xmlns:"){return true;}
                            let (ans,local)=r.resolve_attribute(a.key);
                            matches!(&ans,ResolveResult::Bound(n) if n.as_ref()==anchor.ns.as_bytes())&&
                                (if rp {matches!(local.as_ref(),b"val"|b"ascii"|b"hAnsi"|b"eastAsia"|b"cs"|b"asciiTheme"|b"hAnsiTheme"|b"eastAsiaTheme"|b"cstheme"|b"hint")}else{local.as_ref()==b"val"})
                        })){para.split_anchor.safe=false;}
                    }
                    if parent == Some("p") {
                        if key == "r" {
                            anchor.seen_run = true;
                        }
                        if key == "pPr" {
                            if anchor.ppr.is_some() || anchor.seen_run || word_ns != Some(anchor.ns)
                            {
                                anchor.blocked = true;
                            } else {
                                anchor.ppr = Some(RprAnchor {
                                    opening: start..end,
                                    name: String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                                    empty,
                                });
                            }
                        }
                    }
                    if parent == Some("pPr") && grand == Some("p") {
                        let rank = ppr_rank(&local);
                        if word_ns != Some(anchor.ns)
                            || rank.is_none()
                            || matches!(key.as_str(), "bidi" | "textDirection")
                        {
                            anchor.blocked = true;
                        }
                        if rank.is_some_and(|r| r > ppr_rank("jc").unwrap()) {
                            anchor.before_successor.get_or_insert(start);
                        }
                        if rank.is_some_and(|r| r > ppr_rank("spacing").unwrap()) {
                            anchor.before_spacing_successor.get_or_insert(start);
                        }
                        if key == "contextualSpacing" {
                            para.contextual_spacing = true;
                        }
                        if key == "pageBreakBefore" {
                            para.page_break_before = !matches!(
                                local_attr(&e, b"val")?.as_deref(),
                                Some("0" | "false" | "off")
                            );
                        }
                        if key == "spacing" {
                            let mut valid =
                                empty && !anchor.spacing_seen && word_ns == Some(anchor.ns);
                            anchor.spacing_seen = true;
                            let mut spacing = ParagraphSpacing::default();
                            let mut ranges: [Option<Range<usize>>; 8] =
                                std::array::from_fn(|_| None);
                            let mut used = HashSet::new();
                            // The event is backed by the original XML slice. Use
                            // validated physical attribute value spans, not
                            // substring replacement which could hit other attrs.
                            let raw: &[u8] = e.as_ref();
                            if source.as_bytes().get(start + 1..start + 1 + raw.len()) != Some(raw)
                            {
                                valid = false;
                            }
                            for attr in e.attributes() {
                                let attr = attr.map_err(err)?;
                                let key = attr.key.as_ref();
                                if let Some(pos) = key.iter().position(|&b| b == b':') {
                                    let used_prefix = if &key[..pos] == b"xmlns" {
                                        &key[pos + 1..]
                                    } else {
                                        &key[..pos]
                                    };
                                    used.insert(used_prefix.to_vec());
                                }
                                if key == b"xmlns" || key.starts_with(b"xmlns:") {
                                    continue;
                                }
                                let (ans, local) = r.resolve_attribute(attr.key);
                                let idx = SPACING_ATTRS
                                    .iter()
                                    .position(|n| n.as_bytes() == local.as_ref());
                                let Some(i)=idx.filter(|_|matches!(&ans,ResolveResult::Bound(n) if n.as_ref()==anchor.ns.as_bytes())) else {valid=false;continue;};
                                if spacing.values[i].is_some() {
                                    valid = false;
                                    continue;
                                }
                                let value = unescape(
                                    std::str::from_utf8(attr.value.as_ref()).map_err(err)?,
                                )
                                .map_err(err)?
                                .into_owned();
                                // Keep known values even for read-only models.
                                spacing.values[i] = Some(value);
                                if let Some(pos) = (attr.value.as_ref().as_ptr() as usize)
                                    .checked_sub(raw.as_ptr() as usize)
                                {
                                    if raw.get(pos..pos.saturating_add(attr.value.len()))
                                        == Some(attr.value.as_ref())
                                    {
                                        ranges[i] = Some(1 + pos..1 + pos + attr.value.len());
                                    } else {
                                        valid = false;
                                    }
                                } else {
                                    valid = false;
                                }
                            }
                            if let Some(pos) = e.name().as_ref().iter().position(|&b| b == b':') {
                                used.insert(e.name().as_ref()[..pos].to_vec());
                            }
                            let prefix = (0..=used.len())
                                .map(|i| format!("dtwsp{i}"))
                                .find(|v| !used.contains(v.as_bytes()))
                                .expect("finite prefix set");
                            if !valid {
                                anchor.spacing_blocked = true;
                            } else {
                                anchor.spacing = Some(Box::new(SpacingAnchor {
                                    range: start..end,
                                    values: ranges,
                                    prefix,
                                }));
                            }
                            para.spacing = Some(Box::new(spacing));
                        }
                        if key == "jc" {
                            let mut value = None;
                            let mut valid =
                                empty && anchor.jc.is_none() && word_ns == Some(anchor.ns);
                            for attr in e.attributes() {
                                let attr = attr.map_err(err)?;
                                let k = attr.key.as_ref();
                                if k == b"xmlns" || k.starts_with(b"xmlns:") {
                                    continue;
                                }
                                let (ans, local) = r.resolve_attribute(attr.key);
                                if local.as_ref() != b"val"
                                    || !matches!(&ans,ResolveResult::Bound(n) if n.as_ref()==anchor.ns.as_bytes())
                                    || value.is_some()
                                {
                                    valid = false;
                                    continue;
                                }
                                value = Some(
                                    unescape(
                                        std::str::from_utf8(attr.value.as_ref()).map_err(err)?,
                                    )
                                    .map_err(err)?
                                    .into_owned(),
                                );
                            }
                            use crate::composer::Align;
                            para.alignment = match value.as_deref() {
                                Some("left") => Some(Align::Left),
                                Some("center") => Some(Align::Center),
                                Some("right") => Some(Align::Right),
                                Some("both") => Some(Align::Justify),
                                _ => None,
                            };
                            if !valid || value.is_none() {
                                anchor.blocked = true;
                            } else {
                                anchor.jc = Some(start..end);
                            }
                        }
                    }
                }
                if preview_soft_break {
                    if let Some(&p) = stack.last() {
                        // A simple break is an immutable synthetic character
                        // for text edits. Structural edits use its physical XML.
                        // Unknown attributes or markup still lock the paragraph.
                        if !safe_soft_break {
                            paragraphs[p].protected = true;
                            if let Some(anchor) = style_anchor.as_mut() {
                                anchor.valid = false;
                                anchor.split_safe = false;
                            }
                        }
                        paragraphs[p].runs.push(Run {
                            preview_hint: None,
                            tag: start..end,
                            span: end..end,
                            original: "\n".into(),
                            text: "\n".into(),
                            soft_break: true,
                            page_field: None,
                            style: run_style,
                            original_style: run_style,
                            overrides: [None; 6],
                            style_anchor: None,
                            space: None,
                        });
                    }
                }
                if word && local == "br" && local_attr(&e, b"type")?.as_deref() == Some("page") {
                    if let Some(&p) = stack.last() {
                        paragraphs[p].has_page_break = true;
                        paragraphs[p].protected = true;
                    }
                }
                if word && matches!(local.as_str(), "drawing" | "pict") {
                    if let Some(&p) = stack.last() {
                        paragraphs[p].has_picture = true;
                        paragraphs[p].protected = true;
                    }
                }
                if math {
                    if let Some(&p) = stack.last() {
                        if local == "oMath" || local == "oMathPara" {
                            paragraphs[p].has_equation = true;
                            paragraphs[p].protected = true;
                        }
                        if local == "t"
                            && !empty
                            && math_text.is_none()
                            && paragraphs[p].has_equation
                        {
                            math_text = Some((p, end, path.len()));
                        }
                    }
                }
                if key == "body" && path.len() == 1 && path[0] == "document" {
                    body_seen = true;
                }
                if matches!(
                    key.as_str(),
                    "ins"
                        | "del"
                        | "moveFrom"
                        | "moveTo"
                        | "sdt"
                        | "customXml"
                        | "pPrChange"
                        | "rPrChange"
                        | "sectPrChange"
                ) {
                    if let Some(&p) = stack.last() {
                        paragraphs[p].protected = true;
                    }
                }
                if matches!(key.as_str(), "tbl" | "tr" | "tc" | "sectPr") {
                    structural_nodes += 1;
                    if structural_nodes > 200_000 {
                        return Err("Cấu trúc bảng/section Word vượt giới hạn 200.000 nút".into());
                    }
                }
                // Read-only structural index: not used for serializing the ZIP.
                // Ignore properties in revision history or ambiguous containers.
                let parent = path.last().map(String::as_str);
                let grand = path.iter().rev().nth(1).map(String::as_str);
                let direct_section = key == "sectPr"
                    && !embedded
                    && (parent == Some("body")
                        || (parent == Some("pPr")
                            && grand == Some("p")
                            && stack
                                .last()
                                .is_some_and(|&p| paragraphs[p].location.is_empty())));
                if direct_section && section_depth.is_none() {
                    sections.push(SectionLayout {
                        end_paragraph: stack.last().copied(),
                        ..Default::default()
                    });
                    if !empty {
                        section_depth = Some(path.len());
                    }
                } else if parent == Some("sectPr")
                    && section_depth == Some(path.len().saturating_sub(1))
                {
                    if let Some(section) = sections.last_mut() {
                        match key.as_str() {
                            "pgSz" => {
                                section.size = positive(&e, b"w", 1_000_000)?
                                    .zip(positive(&e, b"h", 1_000_000)?);
                                section.orientation = local_attr(&e, b"orient")?;
                            }
                            "pgMar" => {
                                for (i, k) in [b"top".as_slice(), b"right", b"bottom", b"left"]
                                    .into_iter()
                                    .enumerate()
                                {
                                    section.margins[i] =
                                        local_attr(&e, k)?.and_then(|v| v.parse().ok());
                                }
                            }
                            "type" => section.break_type = local_attr(&e, b"val")?,
                            "pgNumType" => {
                                section.page_start =
                                    local_attr(&e, b"start")?.and_then(|v| v.parse().ok());
                            }
                            "titlePg" => {
                                section.first_page = !matches!(
                                    local_attr(&e, b"val")?.as_deref(),
                                    Some("0" | "false" | "off")
                                )
                            }
                            "headerReference" | "footerReference" => {
                                if let Some(rid) = local_attr(&e, b"id")? {
                                    section.references.push((
                                        key.clone(),
                                        local_attr(&e, b"type")?
                                            .unwrap_or_else(|| "default".into()),
                                        rid,
                                    ));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                if let Some(t) = tables.last().filter(|_| !embedded) {
                    let layout = &mut layouts[t.number - 1];
                    match key.as_str() {
                        "gridCol" if parent == Some("tblGrid") && grand == Some("tbl") => {
                            if layout.widths.len() < 512 {
                                layout
                                    .widths
                                    .push(positive(&e, b"w", 1_000_000)?.unwrap_or(1440));
                            }
                        }
                        "gridBefore" | "gridAfter"
                            if parent == Some("trPr") && grand == Some("tr") =>
                        {
                            if let Some(row) = layout.rows.last_mut() {
                                let n = positive(&e, b"val", 512)?.unwrap_or(0) as usize;
                                if key == "gridBefore" {
                                    row.before = n;
                                } else {
                                    row.after = n;
                                }
                            }
                        }
                        "gridSpan" | "vMerge" if parent == Some("tcPr") && grand == Some("tc") => {
                            if let Some(cell) =
                                layout.rows.last_mut().and_then(|row| row.cells.last_mut())
                            {
                                if key == "gridSpan" {
                                    cell.span = positive(&e, b"val", 512)?.unwrap_or(1) as usize;
                                } else {
                                    cell.vertical = Some(
                                        local_attr(&e, b"val")?
                                            .unwrap_or_else(|| "continue".into()),
                                    );
                                }
                            }
                        }
                        _ => {}
                    }
                }
                match key.as_str() {
                    "tbl" if !empty && !embedded => {
                        let parent = tables.last().and_then(|t| {
                            (t.row > 0 && t.cell > 0).then(|| (t.number - 1, t.row - 1, t.cell - 1))
                        });
                        table_no += 1;
                        layouts.push(TableLayout {
                            parent,
                            ..Default::default()
                        });
                        tables.push(Table {
                            number: table_no,
                            ..Default::default()
                        });
                    }
                    "tr" if !embedded => {
                        if let Some(t) = tables.last_mut() {
                            t.row += 1;
                            t.cell = 0;
                            layouts[t.number - 1].rows.push(RowLayout::default());
                        }
                    }
                    "tc" if !embedded => {
                        if let Some(t) = tables.last_mut() {
                            t.cell += 1;
                            if let Some(row) = layouts[t.number - 1].rows.last_mut() {
                                row.cells.push(CellLayout::default());
                            }
                        }
                    }
                    "p" => {
                        if let Some(&outer) = stack.last() {
                            paragraphs[outer].protected = true;
                        }
                        if paragraphs.len() >= 100_000 {
                            return Err("Quá nhiều đoạn Word".into());
                        }
                        let safe_ancestors = path.iter().all(|s| {
                            matches!(
                                s.as_str(),
                                "document" | "body" | "hdr" | "ftr" | "tbl" | "tr" | "tc"
                            )
                        });
                        let location = if embedded {
                            embedded_location(&path)
                        } else if let Some(t) = tables.last() {
                            format!(
                                "Bảng {} · hàng {} · ô {} · cấp {}",
                                t.number,
                                t.row,
                                t.cell,
                                tables.len()
                            )
                        } else {
                            String::new()
                        };
                        let i = paragraphs.len();
                        if let Some(t) = tables.last().filter(|_| !embedded) {
                            if let Some(cell) = layouts[t.number - 1]
                                .rows
                                .last_mut()
                                .and_then(|row| row.cells.last_mut())
                            {
                                cell.paragraphs.push(i);
                            }
                        }
                        let mut split_safe = safe_ancestors
                            && !empty
                            && matches!(
                                path.last().map(String::as_str),
                                Some("body" | "hdr" | "ftr" | "tc")
                            );
                        let mut new_opening =
                            format!("<{}", std::str::from_utf8(e.name().as_ref()).map_err(err)?);
                        let mut attrs = HashSet::new();
                        let mut has_identity = false;
                        for attr in e.attributes() {
                            let attr = attr.map_err(err)?;
                            let key = attr.key.as_ref();
                            let (ans, local) = r.resolve_attribute(attr.key);
                            let ns_decl = key == b"xmlns" || key.starts_with(b"xmlns:");
                            let word_attr = matches!(&ans,ResolveResult::Bound(n) if Some(n.as_ref())==word_ns.map(str::as_bytes));
                            let w14 = matches!(&ans,ResolveResult::Bound(n) if n.as_ref()==b"http://schemas.microsoft.com/office/word/2010/wordml");
                            if w14 && matches!(local.as_ref(), b"paraId" | b"textId") {
                                has_identity = true;
                                // These are per-paragraph identifiers. Keep the source
                                // tag verbatim on the first paragraph and omit on new.
                                if attr.value.len() != 8
                                    || !attr.value.iter().all(u8::is_ascii_hexdigit)
                                    || !attrs.insert((1, local.as_ref().to_vec()))
                                {
                                    split_safe = false;
                                }
                                continue;
                            }
                            if !ns_decl
                                && !(word_attr
                                    && matches!(
                                        local.as_ref(),
                                        b"rsidR"
                                            | b"rsidRPr"
                                            | b"rsidRDefault"
                                            | b"rsidP"
                                            | b"rsidDel"
                                    )
                                    && attrs.insert((0, local.as_ref().to_vec())))
                            {
                                split_safe = false;
                                continue;
                            }
                            let k = std::str::from_utf8(key).map_err(err)?;
                            let v = std::str::from_utf8(attr.value.as_ref())
                                .map_err(err)?
                                .replace('"', "&quot;");
                            new_opening.push_str(&format!(r#" {k}="{v}""#));
                        }
                        new_opening.push('>');
                        let merge_continuation = !embedded
                            && tables.iter().any(|t| {
                                layouts
                                    .get(t.number - 1)
                                    .and_then(|l| t.row.checked_sub(1).and_then(|r| l.rows.get(r)))
                                    .and_then(|r| {
                                        t.cell.checked_sub(1).and_then(|c| r.cells.get(c))
                                    })
                                    .and_then(|c| c.vertical.as_deref())
                                    .is_some_and(|v| v != "restart")
                            });
                        paragraphs.push(Paragraph {
                            picture_slots: vec![],
                            picture_other: false,
                            preview_hint: None,
                            location,
                            embedded,
                            merge_continuation,
                            blank_context: !merge_continuation
                                && !embedded
                                && safe_ancestors
                                && field_depth == 0
                                && simple_page_fields.is_empty()
                                && matches!(
                                    path.last().map(String::as_str),
                                    Some("body" | "hdr" | "ftr" | "tc")
                                ),
                            alignment: None,
                            spacing: None,
                            contextual_spacing: false,
                            align_anchor: AlignAnchor {
                                ns: word_ns.expect("Word paragraph namespace"),
                                p_end: end,
                                ppr: None,
                                before_successor: None,
                                before_spacing_successor: None,
                                close: None,
                                jc: None,
                                spacing: None,
                                spacing_seen: false,
                                spacing_blocked: false,
                                blocked: empty,
                                seen_run: false,
                            },
                            split_anchor: ParagraphSplitAnchor {
                                range: start..end,
                                opening_end: end,
                                close: end,
                                ppr_end: None,
                                new_opening,
                                has_identity,
                                safe: split_safe,
                            },
                            protected: embedded || !safe_ancestors || field_depth > 0 || empty,
                            runs: vec![],
                            equation_slots: vec![],
                            equation_other: false,
                            equation_tokens: vec![],
                            has_equation: false,
                            has_picture: false,
                            has_page_break: false,
                            page_break_before: false,
                        });
                        if !empty {
                            stack.push(i);
                        }
                    }
                    "fldChar" => {
                        if let Some(&p) = stack.last() {
                            paragraphs[p].protected = true;
                        }
                        match local_attr(&e, b"fldCharType")?.as_deref() {
                            Some("begin") => field_depth += 1,
                            Some("separate") if field_depth > 0 => {}
                            Some("end") if field_depth > 0 => field_depth -= 1,
                            _ => ambiguous_field = true,
                        }
                    }
                    "instrText" | "fldSimple" => {
                        if let Some(&p) = stack.last() {
                            paragraphs[p].protected = true;
                        }
                    }
                    "t" => {
                        if let Some(&p) = stack.last() {
                            let direct = path.last().is_some_and(|s| s == "r")
                                && path.iter().rev().nth(1).is_some_and(|s| s == "p");
                            if direct {
                                if let Some(anchor) = style_anchor.as_mut() {
                                    if !e.attributes().all(|a| {
                                        a.is_ok_and(|a| {
                                            matches!(a.key.as_ref(), b"xml:space" | b"xmlns")
                                                || a.key.as_ref().starts_with(b"xmlns:")
                                        })
                                    }) {
                                        anchor.split_safe = false;
                                    }
                                }
                            }
                            if !direct || empty || active_text.is_some() {
                                paragraphs[p].protected = true;
                            }
                            if !empty && active_text.is_none() {
                                let space = e
                                    .try_get_attribute("xml:space")
                                    .map_err(err)?
                                    .map(|a| {
                                        unescape(
                                            std::str::from_utf8(a.value.as_ref()).map_err(err)?,
                                        )
                                        .map(|s| s.into_owned())
                                        .map_err(err)
                                    })
                                    .transpose()?;
                                active_text = Some(TextSpan {
                                    para: p,
                                    tag: start..end,
                                    start: end,
                                    space,
                                    style: run_style,
                                    page_field: simple_page_fields.last().map(|(_, id)| *id),
                                });
                            }
                        }
                    }
                    _ => {}
                }
                if !empty {
                    path.push(key);
                }
            }
            Event::End(_) => {
                let key = path.pop().ok_or("Cấu trúc XML Word không hợp lệ")?;
                if key == "fldSimple"
                    && simple_page_fields
                        .last()
                        .is_some_and(|(depth, _)| *depth == path.len())
                {
                    simple_page_fields.pop();
                }
                if math && key == "!t" && math_text.is_some_and(|(_, _, d)| d == path.len()) {
                    let (p, from, _) = math_text.take().unwrap();
                    let raw = &source[from..start];
                    if !raw.contains('<')
                        && raw.len() <= 4096
                        && paragraphs[p].equation_tokens.len() < 128
                    {
                        if let Ok(content) = unescape(raw) {
                            paragraphs[p].equation_tokens.push(content.into_owned());
                        }
                    }
                }
                if key == "sectPr" && section_depth == Some(path.len()) {
                    section_depth = None;
                }
                match key.as_str() {
                    "t" => {
                        if let Some(t) = active_text.take() {
                            let span = t.start..start;
                            let raw = &source[span.clone()];
                            let p = &mut paragraphs[t.para];
                            if raw.contains('<') {
                                p.protected = true;
                            } else {
                                let decoded = unescape(raw).map_err(err)?.into_owned();
                                if decoded.contains(['\n', '\r', '\t'])
                                    || t.space
                                        .as_deref()
                                        .is_some_and(|s| !matches!(s, "default" | "preserve"))
                                {
                                    p.protected = true;
                                }
                                p.runs.push(Run {
                                    preview_hint: None,
                                    tag: t.tag,
                                    span,
                                    original: decoded.clone(),
                                    text: decoded,
                                    soft_break: false,
                                    page_field: t.page_field,
                                    style: t.style,
                                    original_style: t.style,
                                    overrides: [None; 6],
                                    style_anchor: None,
                                    space: t.space,
                                });
                                if p.runs.len() > 128 {
                                    p.protected = true;
                                }
                            }
                        }
                    }
                    "pPr" if path.last().is_some_and(|v| v == "p") => {
                        if let Some(&p) = stack.last() {
                            paragraphs[p].align_anchor.close = Some(start);
                            paragraphs[p].split_anchor.ppr_end = Some(end);
                        }
                    }
                    "rPr"
                        if path.len() >= 2
                            && path[path.len() - 1] == "r"
                            && path[path.len() - 2] == "p" =>
                    {
                        if let Some(anchor) = style_anchor.as_mut() {
                            anchor.rpr_close = Some(start);
                        }
                    }
                    "r" if path.last().is_some_and(|v| v == "p") => {
                        if let (Some(&p), Some(mut anchor)) = (stack.last(), style_anchor.take()) {
                            anchor.run_range.end = end;
                            // Multiple w:t nodes in one physical run share rPr;
                            // do not change only one node's apparent format.
                            if anchor.valid && paragraphs[p].runs.len() == anchor.first_text + 1 {
                                let index = anchor.first_text;
                                paragraphs[p].runs[index].style_anchor = Some(anchor);
                            }
                        }
                    }
                    "p" => {
                        let p = stack.pop().ok_or("Đoạn Word không hợp lệ")?;
                        paragraphs[p].split_anchor.close = start;
                        paragraphs[p].split_anchor.range.end = end;
                    }
                    "tbl" if !embedded_context(&path) => {
                        tables.pop().ok_or("Bảng Word không hợp lệ")?;
                    }
                    _ => {}
                }
            }
            Event::GeneralRef(_) if unescape(&source[start..end]).is_err() => {
                return Err("Tham chiếu thực thể XML Word không hợp lệ".into());
            }
            Event::Text(_) | Event::GeneralRef(_)
                if active_text.is_none() && !source[start..end].trim().is_empty() =>
            {
                if let Some(anchor) = style_anchor.as_mut() {
                    anchor.split_safe = false;
                }
                if let Some(&p) = stack.last() {
                    paragraphs[p].split_anchor.safe = false;
                }
            }
            Event::Comment(_) | Event::PI(_) | Event::CData(_) => {
                if let Some(anchor) = style_anchor.as_mut() {
                    anchor.split_safe = false;
                }
                if let Some(&p) = stack.last() {
                    paragraphs[p].split_anchor.safe = false;
                }
            }
            Event::DocType(_) => return Err("Không hỗ trợ DTD trong DOCX".into()),
            Event::Eof => break,
            _ => {}
        }
    }
    if !root_seen
        || (kind == Kind::Body && !body_seen)
        || !path.is_empty()
        || !stack.is_empty()
        || active_text.is_some()
    {
        return Err("XML Word bị thiếu hoặc chưa đóng".into());
    }
    if field_depth != 0 || ambiguous_field {
        // A malformed field could extend across arbitrary paragraphs. Be safe.
        for p in &mut paragraphs {
            p.protected = true;
            p.blank_context = false;
        }
    }
    styles::attach_hints(&source, &mut paragraphs);
    Ok(Part {
        title: kind.title().into(),
        name,
        kind,
        original: source,
        baseline_modified: false,
        paragraphs,
        tables: layouts,
        sections,
    })
}
fn xml_char(c: char) -> bool {
    matches!(c as u32, 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}
fn same_paragraph_structure(a: &Paragraph, b: &Paragraph) -> bool {
    a.location == b.location && same_paragraph_metadata(a, b)
}
fn same_paragraph_metadata(a: &Paragraph, b: &Paragraph) -> bool {
    a.blank_context == b.blank_context
        && a.merge_continuation == b.merge_continuation
        && same_paragraph_metadata_except_merge(a, b)
}
fn same_paragraph_metadata_except_merge(a: &Paragraph, b: &Paragraph) -> bool {
    a.embedded == b.embedded
        && a.alignment == b.alignment
        && a.spacing == b.spacing
        && a.contextual_spacing == b.contextual_spacing
        && a.protected == b.protected
        && a.equation_tokens == b.equation_tokens
        && a.has_equation == b.has_equation
        && a.has_picture == b.has_picture
        && a.has_page_break == b.has_page_break
        && a.page_break_before == b.page_break_before
}
fn same_runs(a: &Paragraph, b: &Paragraph) -> bool {
    a.runs.len() == b.runs.len()
        && a.runs.iter().zip(&b.runs).all(|(a, b)| {
            a.text == b.text
                && a.style == b.style
                && a.soft_break == b.soft_break
                && a.page_field == b.page_field
        })
}
fn same_part_content(a: &Part, b: &Part) -> bool {
    a.tables == b.tables
        && a.sections == b.sections
        && a.paragraphs.len() == b.paragraphs.len()
        && a.paragraphs
            .iter()
            .zip(&b.paragraphs)
            .all(|(a, b)| same_paragraph_structure(a, b) && same_runs(a, b))
}
// Locate a direct ordinary table using the original model's physical paragraph
// anchors. Never identify a table solely by its ordinal in a second XML parser:
// embedded AlternateContent may contain additional tables.
fn ordinary_table<'a, 'i>(
    doc: &'a roxmltree::Document<'i>,
    part: &Part,
    table: usize,
) -> Result<roxmltree::Node<'a, 'i>> {
    simple_table(doc, part, table, false)
}
fn simple_table<'a, 'i>(
    doc: &'a roxmltree::Document<'i>,
    part: &Part,
    table: usize,
    horizontal: bool,
) -> Result<roxmltree::Node<'a, 'i>> {
    structured_table(doc, part, table, horizontal, false)
}
fn structured_table<'a, 'i>(
    doc: &'a roxmltree::Document<'i>,
    part: &Part,
    table: usize,
    horizontal: bool,
    vertical: bool,
) -> Result<roxmltree::Node<'a, 'i>> {
    let layout = part.tables.get(table).ok_or("Không có bảng")?;
    let cols = layout.widths.len();
    if part.kind != Kind::Body
        || layout.parent.is_some()
        || !(1..=64).contains(&cols)
        || !(1..=256).contains(&layout.rows.len())
        || part
            .tables
            .iter()
            .any(|t| t.parent.is_some_and(|(p, _, _)| p == table))
    {
        return Err("Chỉ đổi cấu trúc bảng thân bài đơn giản, không bảng lồng".into());
    }
    let index = *layout
        .rows
        .first()
        .and_then(|r| r.cells.first())
        .and_then(|c| c.paragraphs.first())
        .ok_or("Bảng thiếu đoạn")?;
    let anchor = part.paragraphs[index].split_anchor.range.clone();
    let p = doc
        .descendants()
        .find(|n| n.is_element() && n.range() == anchor)
        .ok_or("Không xác định XML của bảng")?;
    let tbl = p
        .ancestors()
        .find(|n| n.has_tag_name("tbl"))
        .ok_or("Không xác định bảng")?;
    let ns = tbl.tag_name().namespace().ok_or("Thiếu namespace Word")?;
    if ![
        std::str::from_utf8(W_NS).unwrap(),
        std::str::from_utf8(W_STRICT).unwrap(),
    ]
    .contains(&ns)
        || !tbl.parent().is_some_and(|n| n.has_tag_name((ns, "body")))
    {
        return Err("Chỉ hỗ trợ bảng trực tiếp trong thân bài".into());
    }
    let direct = |node: roxmltree::Node<'a, 'i>, name: &str| {
        node.children()
            .filter(|n| n.has_tag_name((ns, name)))
            .collect::<Vec<_>>()
    };
    if direct(tbl, "tblPr").len() > 1
        || direct(tbl, "tblGrid").len() != 1
        || tbl.children().filter(|n| n.is_element()).any(|n| {
            n.tag_name().namespace() != Some(ns)
                || !matches!(n.tag_name().name(), "tblPr" | "tblGrid" | "tr")
        })
    {
        return Err("Bảng có cấu trúc bao ngoài không hỗ trợ".into());
    }
    // Revisions and nonordinary grid/row controls are kept untouched.
    if (horizontal || vertical)
        && tbl.descendants().any(|n| {
            n.is_element()
                && ((horizontal && n.tag_name().name() == "gridSpan")
                    || (vertical && n.tag_name().name() == "vMerge"))
                && !(n.tag_name().namespace() == Some(ns)
                    && n.parent().is_some_and(|p| {
                        p.has_tag_name((ns, "tcPr"))
                            && p.parent().is_some_and(|c| c.has_tag_name((ns, "tc")))
                    }))
        })
    {
        return Err("gridSpan/vMerge ngoài thuộc tính ô được hỗ trợ".into());
    }
    if tbl.descendants().any(|n| {
        n.is_element()
            && ((!horizontal && n.tag_name().name() == "gridSpan")
                || (!vertical && n.tag_name().name() == "vMerge")
                || matches!(
                    n.tag_name().name(),
                    "tblPrChange"
                        | "tblGridChange"
                        | "trPrChange"
                        | "tcPrChange"
                        | "cellIns"
                        | "cellDel"
                        | "cellMerge"
                        | "ins"
                        | "del"
                        | "moveFrom"
                        | "moveTo"
                        | "hMerge"
                        | "gridBefore"
                        | "gridAfter"
                ))
    }) {
        return Err("Bảng gộp, lệch lưới hoặc theo dõi thay đổi: giữ nguyên".into());
    }
    let rows = direct(tbl, "tr");
    if rows.len() != layout.rows.len() {
        return Err("Số hàng XML không khớp".into());
    }
    for (r, row) in rows.iter().zip(&layout.rows) {
        if row.before != 0
            || row.after != 0
            || row.cells.iter().map(|c| c.span).sum::<usize>() != cols
            || (!horizontal && row.cells.len() != cols)
            || direct(*r, "trPr").len() > 1
            || r.children().filter(|n| n.is_element()).any(|n| {
                n.tag_name().namespace() != Some(ns)
                    || !matches!(n.tag_name().name(), "trPr" | "tc")
            })
        {
            return Err("Chỉ hỗ trợ lưới chữ nhật thông thường".into());
        }
        let cells = direct(*r, "tc");
        if cells.len() != row.cells.len() {
            return Err("Số ô XML không khớp".into());
        }
        for (c, cell) in cells.iter().zip(&row.cells) {
            if (cell.span != 1 && !horizontal)
                || cell.span == 0
                || cell.span > cols
                || (cell.vertical.is_some() && !vertical)
                || direct(*c, "tcPr").len() > 1
                || c.children().filter(|n| n.is_element()).any(|n| {
                    n.tag_name().namespace() != Some(ns)
                        || !matches!(n.tag_name().name(), "tcPr" | "p")
                })
            {
                return Err("Ô phức tạp không hỗ trợ sửa cấu trúc".into());
            }
            let ps = direct(*c, "p");
            if ps.is_empty() || ps.len() != cell.paragraphs.len() {
                return Err("Số đoạn ô không khớp".into());
            }
            for (n, &i) in ps.iter().zip(&cell.paragraphs) {
                let p = &part.paragraphs[i];
                if n.range() != p.split_anchor.range
                    || !(p.continuous_editable()
                        || (p.blank_context
                            && p.runs.is_empty()
                            && (!p.protected
                                || p.split_anchor.opening_end == p.split_anchor.range.end)
                            && blank_shape(*n, ns))
                        || (vertical
                            && cell.vertical.as_deref() == Some("continue")
                            && p.merge_continuation
                            && (!p.protected
                                || (p.runs.is_empty()
                                    && p.split_anchor.opening_end == p.split_anchor.range.end))
                            && table_template_safe(*n, ns, false)
                            && (if p.runs.is_empty() {
                                blank_shape(*n, ns)
                            } else {
                                p.runs.iter().map(|r| r.text.len()).sum::<usize>()
                                    <= PARAGRAPH_LIMIT
                            })))
                    || p.embedded
                    || p.has_picture
                    || p.has_equation
                    || p.has_page_break
                    || p.page_break_before
                    || p.runs
                        .iter()
                        .any(|r| r.soft_break || r.page_field.is_some())
                {
                    return Err("Ô có đối tượng, ngắt hoặc đoạn khóa: giữ nguyên".into());
                }
            }
        }
    }
    Ok(tbl)
}
fn unique_child<'a, 'i>(
    node: roxmltree::Node<'a, 'i>,
    ns: &str,
    name: &str,
) -> Result<roxmltree::Node<'a, 'i>> {
    let mut found = node.children().filter(|n| n.has_tag_name((ns, name)));
    let first = found.next().ok_or("Thiếu thuộc tính lưới cố định")?;
    if found.next().is_some() {
        return Err("Thuộc tính lưới trùng".into());
    }
    Ok(first)
}
fn row_indices(row: &RowLayout) -> Result<Range<usize>> {
    let ids = row
        .cells
        .iter()
        .flat_map(|c| c.paragraphs.iter().copied())
        .collect::<Vec<_>>();
    let first = *ids.first().ok_or("Hàng trống cấu trúc")?;
    if ids.iter().copied().ne(first..first + ids.len()) {
        return Err("Đoạn hàng không liên tiếp".into());
    }
    Ok(first..first + ids.len())
}
fn row_identity(a: roxmltree::Attribute<'_, '_>) -> bool {
    a.namespace() == Some("http://schemas.microsoft.com/office/word/2010/wordml")
        && matches!(a.name(), "paraId" | "textId")
        && a.value().len() == 8
        && a.value().bytes().all(|c| c.is_ascii_hexdigit())
}
fn row_template_safe(row: roxmltree::Node<'_, '_>, ns: &str) -> bool {
    table_template_safe(row, ns, false)
}
fn table_template_safe(row: roxmltree::Node<'_, '_>, ns: &str, horizontal: bool) -> bool {
    table_template_safe_merges(row, ns, horizontal, false)
}
fn table_template_safe_merges(
    row: roxmltree::Node<'_, '_>,
    ns: &str,
    horizontal: bool,
    vertical: bool,
) -> bool {
    row.descendants().all(|n| {
        if n.is_text() {
            return n.parent().is_some_and(|p| p.has_tag_name((ns, "t")))
                || n.text().unwrap_or("").trim().is_empty();
        }
        if !n.is_element() {
            return false;
        }
        n.tag_name().namespace() == Some(ns)
            && ((horizontal
                && n.has_tag_name((ns, "gridSpan"))
                && n.parent().is_some_and(|p| p.has_tag_name((ns, "tcPr"))))
                || (vertical
                    && n.has_tag_name((ns, "vMerge"))
                    && n.parent().is_some_and(|p| p.has_tag_name((ns, "tcPr"))))
                || matches!(
                    n.tag_name().name(),
                    "tr" | "trPr"
                        | "cantSplit"
                        | "trHeight"
                        | "jc"
                        | "tc"
                        | "tcPr"
                        | "tcW"
                        | "shd"
                        | "tcBorders"
                        | "top"
                        | "left"
                        | "bottom"
                        | "right"
                        | "start"
                        | "end"
                        | "insideH"
                        | "insideV"
                        | "tcMar"
                        | "vAlign"
                        | "noWrap"
                        | "p"
                        | "pPr"
                        | "pStyle"
                        | "spacing"
                        | "ind"
                        | "keepNext"
                        | "keepLines"
                        | "widowControl"
                        | "contextualSpacing"
                        | "r"
                        | "rPr"
                        | "rStyle"
                        | "rFonts"
                        | "b"
                        | "bCs"
                        | "i"
                        | "iCs"
                        | "u"
                        | "color"
                        | "sz"
                        | "szCs"
                        | "strike"
                        | "dstrike"
                        | "vertAlign"
                        | "highlight"
                        | "lang"
                        | "t"
                ))
            && n.attributes().all(|a| {
                if row_identity(a) {
                    return n.has_tag_name((ns, "p"));
                }
                if a.namespace() == Some("http://www.w3.org/XML/1998/namespace") {
                    return n.has_tag_name((ns, "t")) && a.name() == "space";
                }
                a.namespace() == Some(ns)
                    && matches!(
                        a.name(),
                        "w" | "type"
                            | "val"
                            | "hRule"
                            | "sz"
                            | "color"
                            | "space"
                            | "shadow"
                            | "frame"
                            | "fill"
                            | "themeFill"
                            | "themeFillTint"
                            | "themeFillShade"
                            | "themeColor"
                            | "themeTint"
                            | "themeShade"
                            | "top"
                            | "bottom"
                            | "before"
                            | "after"
                            | "line"
                            | "lineRule"
                            | "left"
                            | "right"
                            | "start"
                            | "end"
                            | "firstLine"
                            | "hanging"
                            | "ascii"
                            | "hAnsi"
                            | "eastAsia"
                            | "cs"
                            | "asciiTheme"
                            | "hAnsiTheme"
                            | "eastAsiaTheme"
                            | "cstheme"
                            | "bidi"
                            | "hint"
                            | "rsidR"
                            | "rsidRPr"
                            | "rsidRDefault"
                            | "rsidP"
                            | "rsidTr"
                    )
            })
    })
}
// Apply sorted, non-overlapping byte patches to one bounded XML fragment.
// Insertion at an adjacent span boundary is allowed; no parsing/serialization
// of unmodified XML is involved.
fn patch_xml_fragment(
    source: &str,
    span: Range<usize>,
    mut patches: Vec<(Range<usize>, String)>,
) -> Result<String> {
    patches.sort_by_key(|(r, _)| (r.start, r.end));
    let mut output = String::new();
    let mut at = span.start;
    for (r, text) in patches {
        if r.start < at || r.start > r.end || r.end > span.end {
            return Err("Vùng XML chồng lấp hoặc ngoài giới hạn".into());
        }
        output.push_str(
            source
                .get(at..r.start)
                .ok_or("Ranh giới XML không hợp lệ")?,
        );
        output.push_str(&text);
        at = r.end;
        if output.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word sau đổi quá lớn".into());
        }
    }
    output.push_str(
        source
            .get(at..span.end)
            .ok_or("Ranh giới XML không hợp lệ")?,
    );
    if output.len() > SPLIT_PART_LIMIT {
        return Err("Phần Word sau đổi quá lớn".into());
    }
    Ok(output)
}
fn fixed_width_span(
    source: &str,
    node: roxmltree::Node<'_, '_>,
    ns: &str,
    width: u32,
) -> Result<Range<usize>> {
    let a = node.attribute_node((ns, "w")).ok_or("Thiếu độ rộng XML")?;
    let span = a.range_value();
    let raw = source
        .get(span.clone())
        .ok_or("Vùng độ rộng không hợp lệ")?;
    if raw.parse::<u32>().ok() != Some(width) || raw != a.value() {
        return Err("Độ rộng ô và lưới không khớp".into());
    }
    Ok(span)
}
// Verify the physical grid and each horizontal span before the new merge/split
// operation. Existing ordinary row/column tools keep their stricter validator.
fn horizontal_grid(
    base: &Part,
    tbl: roxmltree::Node<'_, '_>,
    layout: &TableLayout,
    ns: &str,
) -> Result<()> {
    table_grid(base, tbl, layout, ns, false)
}
fn table_grid(
    base: &Part,
    tbl: roxmltree::Node<'_, '_>,
    layout: &TableLayout,
    ns: &str,
    vertical: bool,
) -> Result<()> {
    let cols = layout.widths.len();
    let pr = unique_child(tbl, ns, "tblPr")?;
    if unique_child(pr, ns, "tblLayout")?.attribute((ns, "type")) != Some("fixed") {
        return Err("Chỉ gộp/tách bảng có lưới cố định".into());
    }
    let grid = unique_child(tbl, ns, "tblGrid")?;
    let xs = grid
        .children()
        .filter(|n| n.has_tag_name((ns, "gridCol")))
        .collect::<Vec<_>>();
    if xs.len() != cols || grid.children().filter(|n| n.is_element()).count() != cols {
        return Err("Lưới không khớp".into());
    }
    for (n, width) in xs.into_iter().zip(&layout.widths) {
        if !(240..=14400).contains(width) {
            return Err("Độ rộng lưới ngoài giới hạn".into());
        }
        fixed_width_span(&base.original, n, ns, *width)?;
    }
    let mut previous = HashSet::new();
    for (row, model) in tbl
        .children()
        .filter(|n| n.has_tag_name((ns, "tr")))
        .zip(&layout.rows)
    {
        let mut col = 0;
        let mut active = HashSet::new();
        for (cell, c) in row
            .children()
            .filter(|n| n.has_tag_name((ns, "tc")))
            .zip(&model.cells)
        {
            let end = col + c.span;
            let width: u32 = layout
                .widths
                .get(col..end)
                .ok_or("Ô vượt lưới")?
                .iter()
                .sum();
            if !(240..=14400).contains(&width) {
                return Err("Độ rộng ô ngoài giới hạn".into());
            }
            let cp = unique_child(cell, ns, "tcPr")?;
            let cw = unique_child(cp, ns, "tcW")?;
            if cw.attribute((ns, "type")) != Some("dxa") {
                return Err("Ô chưa có độ rộng dxa".into());
            }
            fixed_width_span(&base.original, cw, ns, width)?;
            let spans = cp
                .children()
                .filter(|n| n.has_tag_name((ns, "gridSpan")))
                .collect::<Vec<_>>();
            if c.span == 1 {
                if !spans.is_empty() {
                    return Err("gridSpan dư hoặc không hợp lệ".into());
                }
            } else if spans.len() != 1
                || spans[0].attributes().count() != 1
                || spans[0]
                    .attribute((ns, "val"))
                    .and_then(|v| v.parse::<usize>().ok())
                    != Some(c.span)
                || spans[0]
                    .children()
                    .any(|n| !n.is_text() || !n.text().unwrap_or("").trim().is_empty())
            {
                return Err("gridSpan không khớp lưới".into());
            }
            let vm = cp
                .children()
                .filter(|n| n.has_tag_name((ns, "vMerge")))
                .collect::<Vec<_>>();
            if vm.len() > 1 {
                return Err("vMerge trùng".into());
            }
            let mode = if let Some(vm) = vm.first() {
                if !vertical
                    || vm
                        .attributes()
                        .any(|a| a.namespace() != Some(ns) || a.name() != "val")
                    || vm
                        .children()
                        .any(|n| !n.is_text() || !n.text().unwrap_or("").trim().is_empty())
                {
                    return Err("vMerge phức tạp hoặc không được phép".into());
                }
                let val = vm.attribute((ns, "val")).unwrap_or("continue");
                if !matches!(val, "restart" | "continue") {
                    return Err("vMerge không hợp lệ".into());
                }
                Some(val)
            } else {
                None
            };
            if c.vertical.as_deref() != mode {
                return Err("vMerge không khớp mô hình".into());
            }
            if let Some(mode) = mode {
                if mode == "continue" && !previous.contains(&(col, c.span)) {
                    return Err("Ô gộp dọc không có đầu cùng lưới".into());
                }
                active.insert((col, c.span));
            }
            col = end;
        }
        if col != cols {
            return Err("Hàng lệch lưới".into());
        }
        previous = active;
    }
    Ok(())
}
// Modify only tcW and gridSpan. Other raw properties remain untouched.
// A normalized width/span is also used to ensure both merge cells have
// identical remaining properties, so shading/borders are not silently lost.
fn horizontal_cell_props(
    source: &str,
    cell: roxmltree::Node<'_, '_>,
    ns: &str,
    old_width: u32,
    new_width: u32,
    new_span: usize,
) -> Result<String> {
    merged_cell_props(source, cell, ns, old_width, new_width, new_span, None)
}
fn merged_cell_props(
    source: &str,
    cell: roxmltree::Node<'_, '_>,
    ns: &str,
    old_width: u32,
    new_width: u32,
    new_span: usize,
    new_vertical: Option<&str>,
) -> Result<String> {
    let pr = unique_child(cell, ns, "tcPr")?;
    let w = unique_child(pr, ns, "tcW")?;
    let width = fixed_width_span(source, w, ns, old_width)?;
    let mut patches = vec![(width, new_width.to_string())];
    let span = pr.children().find(|n| n.has_tag_name((ns, "gridSpan")));
    if let Some(span) = span {
        if new_span == 1 {
            patches.push((span.range(), String::new()));
        } else {
            let a = span.attribute_node((ns, "val")).ok_or("Thiếu gridSpan")?;
            if source.get(a.range_value()) != Some(a.value()) {
                return Err("gridSpan không có giá trị XML trực tiếp".into());
            }
            patches.push((a.range_value(), new_span.to_string()));
        }
    } else if new_span > 1 {
        // Determine the tag and attribute names from the existing width,
        // with the namespace binding verified in tcPr (not a local tcW binding).
        let (pr_name, _, _) = xml_opening(&source[pr.range()])?;
        let name = word_child_name(&pr_name, "gridSpan");
        let a = w.attribute_node((ns, "w")).ok_or("Thiếu độ rộng")?;
        let raw = &source[a.range()];
        let attr = raw.split('=').next().unwrap_or("").trim();
        let (prefix, local) = attr
            .rsplit_once(':')
            .ok_or("Thiếu tiền tố thuộc tính Word")?;
        if local != "w" || pr.lookup_namespace_uri(Some(prefix)) != Some(ns) {
            return Err("Namespace thuộc tính Word không an toàn".into());
        }
        let end = w.range().end;
        patches.push((end..end, format!("<{name} {prefix}:val=\"{new_span}\"/>")));
    }
    if let Some(vm) = pr.children().find(|n| n.has_tag_name((ns, "vMerge"))) {
        patches.push((vm.range(), String::new()));
    }
    if let Some(mode) = new_vertical {
        let (pr_name, _, _) = xml_opening(&source[pr.range()])?;
        let name = word_child_name(&pr_name, "vMerge");
        let a = w.attribute_node((ns, "w")).ok_or("Thiếu độ rộng")?;
        let attr = source[a.range()].split('=').next().unwrap_or("").trim();
        let (prefix, local) = attr
            .rsplit_once(':')
            .ok_or("Thiếu tiền tố thuộc tính Word")?;
        if local != "w" || pr.lookup_namespace_uri(Some(prefix)) != Some(ns) {
            return Err("Namespace thuộc tính Word không an toàn".into());
        }
        let pos = if new_span > 1 {
            span.map_or(w.range().end, |x| x.range().end)
        } else {
            w.range().end
        };
        patches.push((pos..pos, format!("<{name} {prefix}:val=\"{mode}\"/>")));
    }
    patch_xml_fragment(source, pr.range(), patches)
}
fn horizontal_cell_bounds(
    source: &str,
    cell: roxmltree::Node<'_, '_>,
    ns: &str,
) -> Result<(usize, usize)> {
    merge_cell_bounds(source, cell, ns, false)
}
fn merge_cell_bounds(
    source: &str,
    cell: roxmltree::Node<'_, '_>,
    ns: &str,
    vertical: bool,
) -> Result<(usize, usize)> {
    if cell.attributes().count() != 0 || !table_template_safe_merges(cell, ns, true, vertical) {
        return Err("Ô có thuộc tính/đối tượng phức tạp; giữ nguyên".into());
    }
    let raw = &source[cell.range()];
    let (_, open, empty) = xml_opening(raw)?;
    let close = raw.rfind("</").ok_or("Thiếu thẻ đóng ô")?;
    if empty
        || close < open
        || !cell
            .children()
            .find(|n| n.is_element())
            .is_some_and(|n| n.has_tag_name((ns, "tcPr")))
    {
        return Err("Cấu trúc ô không hỗ trợ".into());
    }
    Ok((cell.range().start + open, cell.range().start + close))
}
fn grid_cell_range(row: &RowLayout, col: usize, width: usize) -> Result<Range<usize>> {
    let end = col.checked_add(width).ok_or("Vùng cột quá lớn")?;
    let mut at = 0;
    let mut first = None;
    for (i, c) in row.cells.iter().enumerate() {
        if at == col {
            first = Some(i);
        }
        at += c.span;
        if at == end {
            return first
                .map(|f| f..i + 1)
                .ok_or("Vùng cắt ngang ô đã gộp".into());
        }
        if at > end {
            break;
        }
    }
    Err("Vùng không trùng ranh giới ô".into())
}
fn grid_cell_at(row: &RowLayout, col: usize) -> Option<usize> {
    let mut at = 0;
    for (i, c) in row.cells.iter().enumerate() {
        if at == col {
            return Some(i);
        }
        at += c.span;
    }
    None
}
fn same_namespace_scope(a: roxmltree::Node<'_, '_>, b: roxmltree::Node<'_, '_>) -> bool {
    a.namespaces().count() == b.namespaces().count()
        && a.namespaces()
            .all(|n| b.lookup_namespace_uri(n.name()) == Some(n.uri()))
}
fn blank_paragraph_clone(
    base: &Part,
    cell: roxmltree::Node<'_, '_>,
    idx: usize,
    ns: &str,
) -> Result<String> {
    let first = cell
        .children()
        .find(|n| n.has_tag_name((ns, "p")))
        .ok_or("Ô thiếu đoạn")?;
    let before = &base.paragraphs[idx];
    if first.range() != before.split_anchor.range {
        return Err("Đoạn mẫu không khớp".into());
    }
    let mut patches = before
        .runs
        .iter()
        .map(|r| (r.span.clone(), String::new()))
        .collect::<Vec<_>>();
    patches.extend(
        first
            .attributes()
            .filter(|a| row_identity(*a))
            .map(|a| (a.range(), String::new())),
    );
    patch_xml_fragment(&base.original, first.range(), patches)
}
fn cell_indices(cell: &CellLayout) -> Result<Range<usize>> {
    let first = *cell.paragraphs.first().ok_or("Ô thiếu đoạn")?;
    if cell
        .paragraphs
        .iter()
        .copied()
        .ne(first..first + cell.paragraphs.len())
    {
        return Err("Đoạn trong ô không liên tiếp".into());
    }
    Ok(first..first + cell.paragraphs.len())
}
fn blank_cell_xml(
    base: &Part,
    node: roxmltree::Node<'_, '_>,
    ns: &str,
    ids: Range<usize>,
    width: Range<usize>,
    new_width: u32,
) -> Result<String> {
    if !row_template_safe(node, ns) {
        return Err("Ô mẫu có thuộc tính/định danh phức tạp; giữ nguyên".into());
    }
    let mut patches = vec![(width, new_width.to_string())];
    patches.extend(ids.flat_map(|i| {
        base.paragraphs[i]
            .runs
            .iter()
            .map(|r| (r.span.clone(), String::new()))
    }));
    patches.extend(
        node.descendants()
            .filter(|n| n.has_tag_name((ns, "p")))
            .flat_map(|n| n.attributes())
            .filter(|a| row_identity(*a))
            .map(|a| (a.range(), String::new())),
    );
    patch_xml_fragment(&base.original, node.range(), patches)
}
fn cell_is_deletable(
    base: &Part,
    node: roxmltree::Node<'_, '_>,
    ns: &str,
    ids: Range<usize>,
    allow_content: bool,
) -> bool {
    row_template_safe(node, ns)
        && !node
            .descendants()
            .filter(|n| n.is_element())
            .flat_map(|n| n.attributes())
            .any(row_identity)
        && (allow_content
            || ids
                .into_iter()
                .all(|i| base.paragraphs[i].plain().is_empty()))
}
fn blank_shape(node: roxmltree::Node<'_, '_>, ns: &str) -> bool {
    if !node.has_tag_name((ns, "p")) || !row_template_safe(node, ns) {
        return false;
    }
    let mut props = 0;
    let mut runs = 0;
    for child in node.children().filter(|n| n.is_element()) {
        if child.has_tag_name((ns, "pPr")) {
            props += 1;
        } else if child.has_tag_name((ns, "r")) {
            runs += 1;
            if child
                .children()
                .filter(|n| n.is_element())
                .any(|n| !n.has_tag_name((ns, "rPr")))
                || child
                    .children()
                    .filter(|n| n.has_tag_name((ns, "rPr")))
                    .count()
                    > 1
            {
                return false;
            }
        } else {
            return false;
        }
    }
    props <= 1 && runs <= 1
}
fn xml_opening(raw: &str) -> Result<(String, usize, bool)> {
    let mut reader = quick_xml::Reader::from_str(raw);
    let event = reader.read_event().map_err(err)?;
    let (e, empty) = match event {
        Event::Start(e) => (e, false),
        Event::Empty(e) => (e, true),
        _ => return Err("Không xác định thẻ XML mở".into()),
    };
    let name = std::str::from_utf8(e.name().as_ref())
        .map_err(err)?
        .to_owned();
    Ok((name, reader.buffer_position() as usize, empty))
}
fn word_child_name(parent: &str, local: &str) -> String {
    match parent.rsplit_once(':') {
        Some((prefix, _)) => format!("{prefix}:{local}"),
        None => local.into(),
    }
}
// Add XML inside an existing element, keeping its opening attributes exactly;
// a self-closing element is expanded without rebuilding its tag.
fn append_inside(raw: &str, child: &str) -> Result<String> {
    let (name, end, empty) = xml_opening(raw)?;
    if empty {
        if end != raw.len() || !raw.ends_with("/>") {
            return Err("Thẻ XML trống không hợp lệ".into());
        }
        return Ok(format!("{}>{child}</{name}>", &raw[..raw.len() - 2]));
    }
    let close = raw.rfind("</").ok_or("Thiếu thẻ XML đóng")?;
    if close < end {
        return Err("Ranh giới XML không hợp lệ".into());
    }
    Ok(format!("{}{child}{}", &raw[..close], &raw[close..]))
}
impl Part {
    fn patched(&self, locked: bool) -> Result<Option<String>> {
        let mut patches: Vec<(Range<usize>, String)> = vec![];
        for p in &self.paragraphs {
            for r in &p.runs {
                if r.text == r.original && r.overrides.iter().all(Option::is_none) {
                    continue;
                }
                if locked || !p.editable() || r.soft_break {
                    return Err("Đoạn phức tạp hoặc được bảo vệ không thể thay đổi".into());
                }
                if r.overrides.iter().any(Option::is_some) {
                    let anchor = r
                        .style_anchor
                        .as_ref()
                        .ok_or("Run định dạng không có vùng XML an toàn")?;
                    patches.extend(anchor.patches(&self.original, &r.overrides)?);
                }
                if r.text == r.original {
                    continue;
                }
                if !r.text.chars().all(xml_char) {
                    return Err(
                        "Không chèn xuống dòng, tab hoặc ký tự điều khiển vào đoạn Word nhập"
                            .into(),
                    );
                }
                if r.text.len() > LIMIT {
                    return Err("Nội dung chỉnh sửa quá lớn".into());
                }
                let preserve = r.text.starts_with(' ') || r.text.ends_with(' ');
                if preserve && r.space.as_deref() != Some("preserve") {
                    if r.space.is_some() {
                        return Err(
                            "Đoạn này có xml:space=default; không thêm khoảng trắng ở đầu/cuối"
                                .into(),
                        );
                    }
                    let tag = &self.original[r.tag.clone()];
                    let mut new_tag = tag
                        .strip_suffix('>')
                        .ok_or("Thẻ chữ Word không hợp lệ")?
                        .to_owned();
                    new_tag.push_str(" xml:space=\"preserve\">");
                    patches.push((r.tag.clone(), new_tag));
                }
                patches.push((r.span.clone(), escape(&r.text).into_owned()));
            }
        }
        if patches.is_empty() {
            return if self.baseline_modified {
                if locked {
                    Err("Tài liệu được bảo vệ".into())
                } else {
                    Ok(Some(self.original.clone()))
                }
            } else {
                Ok(None)
            };
        }
        patches.sort_by_key(|(span, _)| (span.start, span.end));
        let mut out = String::new();
        let mut pos = 0;
        for (span, value) in patches {
            if span.start < pos || span.end > self.original.len() || span.start > span.end {
                return Err("Vùng chữ Word chồng lấp".into());
            }
            out.push_str(&self.original[pos..span.start]);
            out.push_str(&value);
            pos = span.end;
            if out.len() > LIMIT {
                return Err("Phần Word vượt 32 MiB sau sửa".into());
            }
        }
        out.push_str(&self.original[pos..]);
        if out.len() > LIMIT {
            return Err("Phần Word vượt 32 MiB sau sửa".into());
        }
        Ok(Some(out))
    }
}

#[derive(Clone)]
struct TextChange {
    part: usize,
    paragraph: usize,
    run: usize,
    before: String,
    after: String,
    styles: Option<(StyleOverrides, StyleOverrides)>,
}
impl TextChange {
    fn size(&self) -> usize {
        self.before.len() + self.after.len() + 48
    }
}
struct PackageState {
    bytes: Vec<u8>,
    images: images::ImageStore,
    parts: Vec<Part>,
    section_parts: HashMap<String, usize>,
}
impl PackageState {
    fn size(&self) -> usize {
        self.bytes
            .len()
            .saturating_add(self.parts.iter().map(Part::snapshot_size).sum::<usize>())
            .saturating_add(self.images.mem())
    }
}
enum History {
    Package(Box<PackageState>),
    Runs(Vec<TextChange>),
    Part { index: usize, other: Box<Part> },
}
impl History {
    fn size(&self) -> usize {
        match self {
            Self::Package(state) => state.size(),
            Self::Runs(changes) => changes.iter().map(TextChange::size).sum(),
            Self::Part { other, .. } => other.snapshot_size(),
        }
    }
}
impl Part {
    fn snapshot_size(&self) -> usize {
        self.original
            .len()
            .saturating_add(
                self.paragraphs
                    .iter()
                    .map(|p| {
                        p.location.len()
                            + 608
                            + p.split_anchor.new_opening.len()
                            + p.spacing.as_ref().map_or(0, |s| {
                                256 + s.values.iter().flatten().map(|v| v.len()).sum::<usize>()
                            })
                            + p.align_anchor
                                .spacing
                                .as_ref()
                                .map_or(0, |s| 256 + s.prefix.len())
                            + p.align_anchor.ppr.as_ref().map_or(0, |a| a.name.len())
                            + p.runs
                                .iter()
                                .map(|r| {
                                    r.text.len()
                                        + r.original.len()
                                        + 672
                                        + r.style_anchor
                                            .as_ref()
                                            .map_or(0, |a| a.rpr_children.len() * 16)
                                })
                                .sum::<usize>()
                    })
                    .sum::<usize>(),
            )
            .saturating_add(self.original.len())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyRange {
    pub start: (usize, usize),
    pub end: (usize, usize),
}
#[derive(Clone, Copy)]
pub enum BodyFormat {
    Character(StyleEdit),
    Align(crate::composer::Align),
    Spacing(SpacingEdit),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableDeleteTarget {
    Row(usize),
    Column(usize),
}
struct TableDeletePlan {
    part: usize,
    table: usize,
    target: TableDeleteTarget,
    source: String,
    next: Part,
    nonempty: usize,
    preview: Vec<String>,
}
pub struct WordDoc {
    bytes: Vec<u8>,
    images: images::ImageStore,
    pub styles: StyleSheet,
    pub parts: Vec<Part>,
    pub locked_reason: Option<String>,
    pub part_index: usize,
    pub page: usize,
    pub table_view: Option<usize>,
    pub table_page: usize,
    pub show_sections: bool,
    pub show_runs: bool,
    pub show_paper: bool,
    pub paper_group: usize,
    pub reveal_search: bool,
    pub format_target: Option<(usize, usize, Range<usize>, bool)>,
    pub range_anchor: Option<(usize, usize)>,
    pub body_range: Option<BodyRange>,
    pub pending_join: Option<(usize, usize, usize, bool)>,
    pub pending_split: Option<(usize, usize, Range<usize>, bool, String, bool)>,
    pub pending_break_delete: Option<(usize, usize, usize, bool)>,
    pub pending_empty: Option<(usize, usize, bool)>,
    table_delete: Option<TableDeletePlan>,
    pub reveal_split_focus: Option<(usize, usize, bool)>,
    pub reset_focus: bool,
    section_parts: HashMap<String, usize>,
    pub query: String,
    pub replacement: String,
    pub search_hit: Option<(usize, usize)>,
    pub tool_notice: String,
    undo: Vec<History>,
    redo: Vec<History>,
}
impl WordDoc {
    pub fn open(bytes: Vec<u8>) -> Result<Self> {
        ooxml::check(&bytes)?;
        let mut z = ZipArchive::new(Cursor::new(&bytes)).map_err(err)?;
        // Do not rewrite packages where two archive members use one name.
        if z.has_duplicate_names() {
            return Err("DOCX chứa tên phần ZIP trùng nhau".into());
        }
        let mut names = HashSet::new();
        let mut folded = HashSet::new();
        for i in 0..z.len() {
            let entry = z.by_index_raw(i).map_err(err)?;
            let name = entry.name().map_err(err)?.into_owned();
            if !folded.insert(name.to_ascii_lowercase()) || !names.insert(name) {
                return Err("DOCX chứa tên phần ZIP trùng nhau".into());
            }
        }
        let signed = names
            .iter()
            .any(|s| s.to_ascii_lowercase().starts_with("_xmlsignatures/"))
            || (names.contains("_rels/.rels")
                && xml(&mut z, "_rels/.rels")?.contains("/digital-signature/origin"));
        let rel_xml = if names.contains(REL) {
            Some(xml(&mut z, REL)?)
        } else {
            None
        };
        let links = if let Some(rel) = rel_xml.as_ref() {
            relationships(rel)?
        } else {
            vec![]
        };
        let mut styles = StyleSheet::read(&mut z, &names, rel_xml.as_deref());
        let mut locked_reason = if signed {
            Some("Tài liệu có chữ ký số; chỉ cho phép lưu bản sao nguyên vẹn.".into())
        } else {
            None
        };
        let mut parts = vec![];
        let mut combined = 0usize;
        let mut section_parts = HashMap::new();
        let mut ambiguous = HashSet::new();
        let mut part_names = HashMap::new();
        for (kind, name, rid) in
            std::iter::once((Kind::Body, MAIN.into(), String::new())).chain(links)
        {
            if let Some(&index) = part_names.get(&name) {
                if !rid.is_empty()
                    && section_parts
                        .insert(rid.clone(), index)
                        .is_some_and(|old| old != index)
                {
                    ambiguous.insert(rid);
                }
                continue;
            }
            if parts.len() >= 256 {
                return Err("DOCX có quá nhiều phần đầu/chân trang".into());
            }
            let s = xml(&mut z, &name)?;
            if kind == Kind::Settings {
                if settings_protected(&s)? {
                    locked_reason = Some(
                        "Tài liệu có bảo vệ chỉnh sửa; chỉ cho phép lưu bản sao nguyên vẹn.".into(),
                    );
                }
                continue;
            }
            combined += s.len();
            if combined > LIMIT * 2 {
                return Err("Tổng XML Word quá lớn".into());
            }
            let mut part = parse_part(name.clone(), kind, s)?;
            if kind != Kind::Body {
                part.title = format!(
                    "{} · {}",
                    part.title,
                    name.strip_prefix("word/").unwrap_or(&name)
                );
            }
            let index = parts.len();
            part_names.insert(name, index);
            if !rid.is_empty()
                && section_parts
                    .insert(rid.clone(), index)
                    .is_some_and(|old| old != index)
            {
                ambiguous.insert(rid);
            }
            parts.push(part);
        }
        for id in ambiguous {
            section_parts.remove(&id);
        }
        // Some producers use the conventional settings part without a relationship.
        if names.contains("word/settings.xml")
            && settings_protected(&xml(&mut z, "word/settings.xml")?)?
        {
            locked_reason =
                Some("Tài liệu có bảo vệ chỉnh sửa; chỉ cho phép lưu bản sao nguyên vẹn.".into());
        }
        styles.note_hints(&parts);
        let images = images::ImageStore::load(&mut z, &parts, &names);
        drop(z);
        Ok(Self {
            bytes,
            images,
            styles,
            parts,
            locked_reason,
            part_index: 0,
            page: 0,
            table_view: None,
            table_page: 0,
            show_sections: false,
            show_runs: false,
            show_paper: false,
            paper_group: 0,
            reveal_search: false,
            format_target: None,
            range_anchor: None,
            body_range: None,
            pending_join: None,
            pending_split: None,
            pending_break_delete: None,
            pending_empty: None,
            table_delete: None,
            reveal_split_focus: None,
            reset_focus: false,
            section_parts,
            query: String::new(),
            replacement: String::new(),
            search_hit: None,
            tool_notice: String::new(),
            undo: vec![],
            redo: vec![],
        })
    }
    pub fn section_part(&self, kind: &str, rid: &str) -> Option<usize> {
        self.section_parts.get(rid).copied().filter(|i| {
            matches!(
                (kind, self.parts[*i].kind),
                ("headerReference", Kind::Header) | ("footerReference", Kind::Footer)
            )
        })
    }
    fn prepare_change(
        &self,
        part: usize,
        paragraph: usize,
        run: usize,
        after: String,
    ) -> Result<Option<TextChange>> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let p = self
            .parts
            .get(part)
            .and_then(|p| p.paragraphs.get(paragraph))
            .ok_or("Không còn đoạn")?;
        if !p.editable() {
            return Err("Đoạn chỉ đọc".into());
        }
        let r = p.runs.get(run).ok_or("Không còn mảnh chữ")?;
        if after == r.text {
            return Ok(None);
        }
        if r.soft_break {
            return Err("Ngắt dòng mềm không phải mảnh chữ".into());
        }

        if !after.chars().all(xml_char) || after.len() > LIMIT {
            return Err("Ký tự hoặc kích thước văn bản không hợp lệ".into());
        }
        if r.space.as_deref() == Some("default") && (after.starts_with(' ') || after.ends_with(' '))
        {
            return Err("Không thể thêm khoảng trắng đầu/cuối vào mảnh chữ này".into());
        }
        Ok(Some(TextChange {
            part,
            paragraph,
            run,
            before: r.text.clone(),
            after,
            styles: None,
        }))
    }
    fn apply_changes(&mut self, changes: &[TextChange], forward: bool) {
        for c in changes {
            let run = &mut self.parts[c.part].paragraphs[c.paragraph].runs[c.run];
            run.text = if forward {
                c.after.clone()
            } else {
                c.before.clone()
            };
            if let Some((before, after)) = c.styles {
                run.overrides = if forward { after } else { before };
                run.style = run.original_style;
                for edit in run.overrides.iter().flatten() {
                    edit.apply(&mut run.style);
                }
            }
        }
    }
    fn push_history(stack: &mut Vec<History>, change: History) {
        stack.push(change);
        while stack.len() > 64 || stack.iter().map(History::size).sum::<usize>() > 32 * 1024 * 1024
        {
            stack.remove(0);
        }
    }
    fn apply_history(&mut self, change: &mut History, forward: bool) {
        match change {
            History::Package(state) => {
                self.images.clear_textures();
                state.images.clear_textures();
                std::mem::swap(&mut self.images, &mut state.images);
                std::mem::swap(&mut self.bytes, &mut state.bytes);
                std::mem::swap(&mut self.parts, &mut state.parts);
                std::mem::swap(&mut self.section_parts, &mut state.section_parts);
                self.reset_after_package();
            }
            History::Runs(changes) => self.apply_changes(changes, forward),
            History::Part { index, other } => {
                if self.parts[*index].paragraphs.len() != other.paragraphs.len()
                    || self.parts[*index]
                        .paragraphs
                        .iter()
                        .zip(&other.paragraphs)
                        .any(|(a, b)| {
                            a.editable() != b.editable()
                                || a.runs.iter().filter(|r| r.soft_break).count()
                                    != b.runs.iter().filter(|r| r.soft_break).count()
                        })
                {
                    self.reset_focus = true;
                    self.search_hit = None;
                    self.pending_join = None;
                    self.pending_split = None;
                    self.pending_break_delete = None;
                    self.pending_empty = None;
                    self.reveal_split_focus = None;
                }
                std::mem::swap(&mut self.parts[*index], other.as_mut())
            }
        }
    }
    pub fn edit_run(
        &mut self,
        part: usize,
        paragraph: usize,
        run: usize,
        text: String,
    ) -> Result<bool> {
        let Some(change) = self.prepare_change(part, paragraph, run, text)? else {
            return Ok(false);
        };
        self.apply_changes(std::slice::from_ref(&change), true);
        Self::push_history(&mut self.undo, History::Runs(vec![change]));
        self.redo.clear();
        self.table_delete = None;
        Ok(true)
    }
    pub fn edit_paragraph(
        &mut self,
        part: usize,
        paragraph: usize,
        text: String,
        selection: Option<Range<usize>>,
        caret: Option<usize>,
    ) -> Result<bool> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let p = self
            .parts
            .get(part)
            .and_then(|p| p.paragraphs.get(paragraph))
            .ok_or("Không còn đoạn")?;
        let values = p.proposed_texts(&text, selection, caret)?;
        let mut changes = vec![];
        for (i, value) in values.into_iter().enumerate() {
            if let Some(c) = self.prepare_change(part, paragraph, i, value)? {
                changes.push(c);
            }
        }
        if changes.is_empty() {
            return Ok(false);
        }
        // All nodes were validated before any mutation or undo history.
        self.apply_changes(&changes, true);
        Self::push_history(&mut self.undo, History::Runs(changes));
        self.redo.clear();
        self.table_delete = None;
        Ok(true)
    }
    pub fn style_runs(
        &self,
        part: usize,
        paragraph: usize,
        range: Range<usize>,
        kind: StyleKind,
    ) -> Result<Vec<usize>> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let p = self
            .parts
            .get(part)
            .and_then(|p| p.paragraphs.get(paragraph))
            .ok_or("Không còn đoạn")?;
        if !p.continuous_editable() || range.is_empty() {
            return Err("Chọn chữ trong đoạn có thể sửa".into());
        }
        let mut offset = 0;
        let mut selected = vec![];
        let mut partial = false;
        for (i, run) in p.runs.iter().enumerate() {
            let end = offset + run.text.chars().count();
            if offset < end && offset < range.end && range.start < end {
                if run.soft_break {
                    return Err("Chọn chữ không bao gồm ngắt dòng mềm".into());
                }
                if range.start > offset || range.end < end {
                    partial = true;
                    if run.style_anchor.as_ref().is_none_or(|a| !a.split_safe) {
                        return Err("Mảnh chữ có cấu trúc phức tạp; chỉ định dạng trọn mảnh".into());
                    }
                    // Check both new segment seams for xml:space constraints.
                    let lo = range.start.saturating_sub(offset).min(end - offset);
                    let hi = range.end.saturating_sub(offset).min(end - offset);
                    let chars: Vec<char> = run.text.chars().collect();
                    if run.space.as_deref() != Some("preserve") {
                        if run.text.starts_with(' ') || run.text.ends_with(' ') {
                            return Err(
                                "Không tách mảnh có khoảng trắng biên không được bảo toàn".into()
                            );
                        }
                        if run.space.as_deref() == Some("default")
                            && [&chars[..lo], &chars[lo..hi], &chars[hi..]]
                                .iter()
                                .any(|seg| seg.first() == Some(&' ') || seg.last() == Some(&' '))
                        {
                            return Err("Không tách tại khoảng trắng xml:space=default".into());
                        }
                    }
                }
                if run
                    .style_anchor
                    .as_ref()
                    .is_none_or(|a| a.blocked[kind.index()])
                {
                    return Err("Run/thuộc tính phức tạp; không thay đổi dữ liệu".into());
                }
                selected.push(i);
            }
            offset = end;
        }
        if selected.is_empty() || range.end > offset {
            return Err("Vùng chọn không hợp lệ".into());
        }
        if partial {
            let part = &self.parts[part];
            if part.original.len() > SPLIT_PART_LIMIT
                || part.snapshot_size() > SNAPSHOT_LIMIT
                || p.runs.len() > 124
            {
                return Err("Phần Word quá lớn hoặc nhiều run; không thể tách an toàn".into());
            }
            use unicode_segmentation::UnicodeSegmentation;
            let mut pos = 0;
            let mut start_ok = range.start == 0;
            let mut end_ok = range.end == 0;
            for g in p.plain().graphemes(true) {
                pos += g.chars().count();
                start_ok |= pos == range.start;
                end_ok |= pos == range.end;
            }
            if !start_ok || !end_ok {
                return Err("Vùng chọn cắt giữa cụm ký tự Unicode".into());
            }
        }
        Ok(selected)
    }
    fn table_base(&self, part: usize) -> Result<Part> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let old = self.parts.get(part).ok_or("Không còn phần Word")?;
        if old.snapshot_size() > SNAPSHOT_LIMIT || old.original.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let source = old.patched(false)?.unwrap_or_else(|| old.original.clone());
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let base = parse_part(old.name.clone(), old.kind, source)?;
        if !same_part_content(old, &base) {
            return Err("Bản kiểm chứng XML không khớp".into());
        }
        Ok(base)
    }
    fn reset_after_package(&mut self) {
        self.part_index = 0;
        self.page = 0;
        self.table_view = None;
        self.table_page = 0;
        self.show_sections = true;
        self.show_paper = false;
        self.paper_group = 0;
        self.show_runs = false;
        self.reveal_search = false;
        self.reset_focus = true;
        self.format_target = None;
        self.clear_body_range();
        self.search_hit = None;
        self.pending_join = None;
        self.pending_split = None;
        self.pending_break_delete = None;
        self.pending_empty = None;
        self.reveal_split_focus = None;
        self.table_delete = None;
    }
    fn install_verified_part(&mut self, part: usize, mut next: Part) -> Result<bool> {
        if next.original.len() > SPLIT_PART_LIMIT || next.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word sau đổi quá lớn".into());
        }
        next.title = self.parts[part].title.clone();
        next.baseline_modified = true;
        let other = Box::new(std::mem::replace(&mut self.parts[part], next));
        Self::push_history(&mut self.undo, History::Part { index: part, other });
        self.redo.clear();
        self.table_delete = None;
        self.reset_focus = true;
        self.format_target = None;
        self.clear_body_range();
        self.search_hit = None;
        self.pending_join = None;
        self.pending_split = None;
        self.pending_break_delete = None;
        self.pending_empty = None;
        self.reveal_split_focus = None;
        Ok(true)
    }
    /// Change one existing section, without rewriting its header/footer
    /// relationships, break type, text, tables, or other package parts.
    pub fn edit_section(&mut self, section: usize, edit: SectionEdit) -> Result<bool> {
        let base = self.table_base(0)?;
        let doc = roxmltree::Document::parse(&base.original).map_err(err)?;
        let nodes = section_nodes(&doc, &base)?;
        let sec = *nodes.get(section).ok_or("Không có section")?;
        let ns = sec.tag_name().namespace().unwrap();
        validate_section_children(sec, ns)?;
        let mut expected = base.sections.clone();
        let target = &mut expected[section];
        let (patch, needs_geometry) = match edit {
            SectionEdit::Paper {
                width,
                height,
                landscape,
            } => {
                let pg = section_leaf(sec, ns, "pgSz")?.ok_or("Section chưa có khổ giấy cụ thể")?;
                if pg.attribute((ns, "code")).is_some()
                    || target.size.is_none()
                    || (landscape && width < height)
                    || (!landscape && width > height)
                {
                    return Err("Khổ giấy hoặc mã máy in không hỗ trợ".into());
                }
                // Require explicit numeric sizes and genuine Word attributes.
                for key in ["w", "h"] {
                    if pg
                        .attribute((ns, key))
                        .and_then(|v| v.parse::<u32>().ok())
                        .is_none()
                    {
                        return Err("Khổ giấy gốc không rõ".into());
                    }
                }
                target.size = Some((width, height));
                target.orientation = Some(if landscape { "landscape" } else { "portrait" }.into());
                (
                    section_attrs(
                        &base.original,
                        pg,
                        ns,
                        &[
                            ("w", Some(width.to_string())),
                            ("h", Some(height.to_string())),
                            ("orient", target.orientation.clone()),
                        ],
                    )?,
                    true,
                )
            }
            SectionEdit::Margins(margins) => {
                let pg = section_leaf(sec, ns, "pgMar")?.ok_or("Section chưa có lề cụ thể")?;
                for key in ["top", "right", "bottom", "left"] {
                    if pg
                        .attribute((ns, key))
                        .and_then(|v| v.parse::<i32>().ok())
                        .is_none()
                    {
                        return Err("Lề gốc không rõ".into());
                    }
                }
                target.margins = margins.map(Some);
                (
                    section_attrs(
                        &base.original,
                        pg,
                        ns,
                        &[
                            ("top", Some(margins[0].to_string())),
                            ("right", Some(margins[1].to_string())),
                            ("bottom", Some(margins[2].to_string())),
                            ("left", Some(margins[3].to_string())),
                        ],
                    )?,
                    true,
                )
            }
            SectionEdit::TitlePage(first) => {
                let leaf = section_leaf(sec, ns, "titlePg")?;
                if target.first_page == first {
                    return Ok(false);
                }
                target.first_page = first;
                if let Some(leaf) = leaf {
                    if leaf
                        .attribute((ns, "val"))
                        .is_some_and(|v| !matches!(v, "0" | "1" | "true" | "false" | "on" | "off"))
                    {
                        return Err("Thuộc tính trang đầu không rõ".into());
                    }
                    (
                        section_attrs(
                            &base.original,
                            leaf,
                            ns,
                            &[("val", Some(if first { "1" } else { "0" }.into()))],
                        )?,
                        false,
                    )
                } else {
                    (
                        section_insert(&base.original, sec, ns, "titlePg", &[("val", "1".into())])?,
                        false,
                    )
                }
            }
            SectionEdit::PageStart(start) => {
                if start.is_some_and(|n| n == 0 || n > 99999) {
                    return Err("Số trang bắt đầu phải từ 1 đến 99999".into());
                }
                let pg = section_leaf(sec, ns, "pgNumType")?;
                if let Some(pg) = pg {
                    if pg
                        .attribute((ns, "start"))
                        .is_some_and(|v| v.parse::<u32>().is_err())
                    {
                        return Err("Số trang gốc không rõ".into());
                    }
                    target.page_start = start;
                    (
                        section_attrs(
                            &base.original,
                            pg,
                            ns,
                            &[("start", start.map(|n| n.to_string()))],
                        )?,
                        false,
                    )
                } else if let Some(n) = start {
                    target.page_start = start;
                    (
                        section_insert(
                            &base.original,
                            sec,
                            ns,
                            "pgNumType",
                            &[("start", n.to_string())],
                        )?,
                        false,
                    )
                } else {
                    return Ok(false);
                }
            }
        };
        if needs_geometry {
            let mar = section_leaf(sec, ns, "pgMar")?.ok_or("Thiếu lề")?;
            let gutter = mar
                .attribute((ns, "gutter"))
                .map(|v| v.parse::<u32>().map_err(err))
                .transpose()?
                .unwrap_or(0);
            if !section_geometry_ok(target, gutter) {
                return Err("Khổ giấy/lề không còn vùng soạn thảo hợp lệ".into());
            }
        }
        if expected == base.sections {
            return Ok(false);
        }
        let source = patch_xml_fragment(&base.original, 0..base.original.len(), vec![patch])?;
        let next = parse_part(base.name.clone(), base.kind, source)?;
        // Only requested section metadata may differ; verify every run and
        // paragraph, including embedded objects and the section-end paragraph.
        if next.sections != expected
            || next.tables != base.tables
            || next.paragraphs.len() != base.paragraphs.len()
            || !base
                .paragraphs
                .iter()
                .zip(&next.paragraphs)
                .all(|(a, b)| same_paragraph_structure(a, b) && same_runs(a, b))
        {
            return Err("Kiểm chứng section không khớp; không sửa".into());
        }
        let reparsed = roxmltree::Document::parse(&next.original).map_err(err)?;
        section_nodes(&reparsed, &next)?;
        self.paper_group = 0;
        self.install_verified_part(0, next)
    }
    // Insert a blank structural clone of an ordinary template row; delete only
    // a completely blank, ordinary row. Raw bytes outside the row never change.
    pub fn edit_table_row(
        &mut self,
        part: usize,
        table: usize,
        row: usize,
        insert_after: Option<bool>,
    ) -> Result<bool> {
        let next = self.build_table_row(part, table, row, insert_after, false)?;
        self.install_verified_part(part, next)
    }
    fn build_table_row(
        &self,
        part: usize,
        table: usize,
        row: usize,
        insert_after: Option<bool>,
        allow_content: bool,
    ) -> Result<Part> {
        let base = self.table_base(part)?;
        let layout = base.tables.get(table).ok_or("Không có bảng")?;
        if row >= layout.rows.len()
            || insert_after.is_none() && layout.rows.len() == 1
            || insert_after.is_some() && layout.rows.len() >= 256
        {
            return Err("Số hàng ngoài giới hạn".into());
        }
        let doc = roxmltree::Document::parse(&base.original).map_err(err)?;
        let tbl = ordinary_table(&doc, &base, table)?;
        let ns = tbl.tag_name().namespace().unwrap();
        let xml_row = tbl
            .children()
            .filter(|n| n.has_tag_name((ns, "tr")))
            .nth(row)
            .ok_or("Không có hàng XML")?;
        if !row_template_safe(xml_row, ns) {
            return Err("Hàng có thuộc tính/định danh phức tạp; giữ nguyên".into());
        }
        let raw = xml_row.range();
        let ids = row_indices(&layout.rows[row])?;
        let count = ids.len();
        let (at, inserted, mut output) = if let Some(after) = insert_after {
            let mut clone = base.original[raw.clone()].to_owned();
            let mut spans = ids
                .clone()
                .flat_map(|i| base.paragraphs[i].runs.iter().map(|r| r.span.clone()))
                .collect::<Vec<_>>();
            // Remove only the copied paragraph IDs, never those in the source.
            spans.extend(
                xml_row
                    .descendants()
                    .filter(|n| n.has_tag_name((ns, "p")))
                    .flat_map(|n| n.attributes())
                    .filter(|a| row_identity(*a))
                    .map(|a| a.range()),
            );
            spans.sort_by_key(|r| r.start);
            for span in spans.into_iter().rev() {
                if span.start < raw.start || span.end > raw.end {
                    return Err("Đoạn chữ ngoài hàng XML".into());
                }
                clone.replace_range(span.start - raw.start..span.end - raw.start, "");
            }
            let pos = if after { raw.end } else { raw.start };
            let mut output = base.original.clone();
            output.insert_str(pos, &clone);
            (if after { ids.end } else { ids.start }, true, output)
        } else {
            if xml_row
                .descendants()
                .filter(|n| n.is_element())
                .flat_map(|n| n.attributes())
                .any(row_identity)
            {
                return Err("Hàng có định danh đoạn gốc; chưa xóa để tránh mất liên kết".into());
            }
            if !allow_content && ids.clone().any(|i| !base.paragraphs[i].plain().is_empty()) {
                return Err("Chỉ xóa hàng hoàn toàn trống; chưa xóa hàng có nội dung".into());
            }
            let mut output = base.original.clone();
            output.replace_range(raw, "");
            (ids.start, false, output)
        };
        if output.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word sau đổi quá lớn".into());
        }
        let next = parse_part(base.name.clone(), base.kind, std::mem::take(&mut output))?;
        let map = |i: usize| -> Option<usize> {
            if inserted {
                Some(if i >= at { i + count } else { i })
            } else if (at..at + count).contains(&i) {
                None
            } else {
                Some(if i >= at + count { i - count } else { i })
            }
        };
        let mut expected = base.tables.clone();
        if !inserted {
            expected[table].rows.remove(row);
        }
        for t in &mut expected {
            for r in &mut t.rows {
                for c in &mut r.cells {
                    for i in &mut c.paragraphs {
                        *i = map(*i).ok_or("Chỉ số đoạn bị mất")?;
                    }
                }
            }
        }
        if let Some(after) = insert_after {
            let mut new = layout.rows[row].clone();
            for c in &mut new.cells {
                for i in &mut c.paragraphs {
                    *i = at + *i - ids.start;
                }
            }
            expected[table].rows.insert(row + usize::from(after), new);
        }
        let mut sections = base.sections.clone();
        for sec in &mut sections {
            if let Some(i) = sec.end_paragraph {
                sec.end_paragraph = Some(map(i).ok_or("Không được xóa ngắt phần")?);
            }
        }
        let total = if inserted {
            base.paragraphs.len() + count
        } else {
            base.paragraphs.len() - count
        };
        if expected != next.tables || sections != next.sections || next.paragraphs.len() != total {
            return Err("Cấu trúc sau đổi hàng không khớp".into());
        }
        for (i, a) in base.paragraphs.iter().enumerate() {
            if let Some(j) = map(i) {
                let b = &next.paragraphs[j];
                if !same_paragraph_metadata(a, b) || !same_runs(a, b) {
                    return Err("Nội dung ngoài hàng bị đổi".into());
                }
            }
        }
        if inserted {
            for (i, j) in ids.zip(at..at + count) {
                let a = &base.paragraphs[i];
                let b = &next.paragraphs[j];
                if !(b.continuous_editable()
                    || (a.runs.is_empty() && b.runs.is_empty() && b.blank_context))
                    || !same_paragraph_metadata(a, b)
                    || b.runs.len() != a.runs.len()
                    || b.runs.iter().zip(&a.runs).any(|(b, a)| {
                        !b.text.is_empty()
                            || b.style != a.style
                            || b.soft_break
                            || b.page_field.is_some()
                    })
                {
                    return Err("Hàng mới không trống hoặc không giữ định dạng mẫu".into());
                }
            }
        }
        Ok(next)
    }
    // Move a boundary between two fixed-width columns. Keep total table width,
    // patch only numeric w:w attributes on grid and all matched cells.
    pub fn resize_table_column(
        &mut self,
        part: usize,
        table: usize,
        col: usize,
        delta: i32,
    ) -> Result<bool> {
        let base = self.table_base(part)?;
        let layout = base.tables.get(table).ok_or("Không có bảng")?;
        let cols = layout.widths.len();
        if col >= cols || cols < 2 || delta == 0 || delta.unsigned_abs() > 2880 {
            return Err("Cột hoặc mức đổi không hợp lệ".into());
        }
        let neighbor = if col + 1 < cols { col + 1 } else { col - 1 };
        let mut widths = layout.widths.clone();
        let a = i64::from(widths[col]) + i64::from(delta);
        let b = i64::from(widths[neighbor]) - i64::from(delta);
        if !(240..=14400).contains(&a) || !(240..=14400).contains(&b) {
            return Err("Giữ cột ít nhất 0,42 cm và không vượt khổ hỗ trợ".into());
        }
        widths[col] = a as u32;
        widths[neighbor] = b as u32;
        let doc = roxmltree::Document::parse(&base.original).map_err(err)?;
        let tbl = ordinary_table(&doc, &base, table)?;
        let ns = tbl.tag_name().namespace().unwrap();
        let pr = unique_child(tbl, ns, "tblPr")?;
        if unique_child(pr, ns, "tblLayout")?.attribute((ns, "type")) != Some("fixed") {
            return Err("Chỉ đổi độ rộng bảng có lưới cố định".into());
        }
        let grid = unique_child(tbl, ns, "tblGrid")?;
        let xs = grid
            .children()
            .filter(|n| n.has_tag_name((ns, "gridCol")))
            .collect::<Vec<_>>();
        if xs.len() != cols || grid.children().filter(|n| n.is_element()).count() != cols {
            return Err("Lưới không khớp".into());
        }
        let mut patches = Vec::new();
        let mut add = |n: roxmltree::Node<'_, '_>, c: usize| -> Result<()> {
            let attr = n.attribute_node((ns, "w")).ok_or("Thiếu độ rộng XML")?;
            let span = attr.range_value();
            let raw = base
                .original
                .get(span.clone())
                .ok_or("Vùng độ rộng XML không hợp lệ")?;
            if raw.parse::<u32>().ok() != Some(layout.widths[c]) || raw != attr.value() {
                return Err("Độ rộng ô và lưới không khớp".into());
            }
            if widths[c] != layout.widths[c] {
                patches.push((span, widths[c].to_string()));
            }
            Ok(())
        };
        for (c, n) in xs.into_iter().enumerate() {
            add(n, c)?;
        }
        for row in tbl.children().filter(|n| n.has_tag_name((ns, "tr"))) {
            for (c, cell) in row
                .children()
                .filter(|n| n.has_tag_name((ns, "tc")))
                .enumerate()
            {
                let w = unique_child(unique_child(cell, ns, "tcPr")?, ns, "tcW")?;
                if w.attribute((ns, "type")) != Some("dxa") {
                    return Err("Ô không có độ rộng dxa cố định".into());
                }
                add(w, c)?;
            }
        }
        patches.sort_by_key(|(r, _)| r.start);
        let mut output = base.original.clone();
        for (r, value) in patches.into_iter().rev() {
            output.replace_range(r, &value);
        }
        let next = parse_part(base.name.clone(), base.kind, output)?;
        let mut expected = base.tables.clone();
        expected[table].widths = widths;
        if next.tables != expected
            || base.sections != next.sections
            || base.paragraphs.len() != next.paragraphs.len()
            || base
                .paragraphs
                .iter()
                .zip(&next.paragraphs)
                .any(|(a, b)| !same_paragraph_structure(a, b) || !same_runs(a, b))
        {
            return Err("Cấu trúc ngoài độ rộng cột bị đổi".into());
        }
        self.install_verified_part(part, next)
    }
    // Insert a blank column by splitting the selected fixed column's
    // width, or delete an entirely blank column and transfer its width to
    // its neighbor. Every row must match the original physical grid.
    pub fn edit_table_column(
        &mut self,
        part: usize,
        table: usize,
        col: usize,
        insert_after: Option<bool>,
    ) -> Result<bool> {
        let next = self.build_table_column(part, table, col, insert_after, false)?;
        self.install_verified_part(part, next)
    }
    fn build_table_column(
        &self,
        part: usize,
        table: usize,
        col: usize,
        insert_after: Option<bool>,
        allow_content: bool,
    ) -> Result<Part> {
        let base = self.table_base(part)?;
        let layout = base.tables.get(table).ok_or("Không có bảng")?;
        let cols = layout.widths.len();
        if col >= cols
            || insert_after.is_none() && cols <= 1
            || insert_after.is_some() && cols >= 64
        {
            return Err("Số cột ngoài giới hạn".into());
        }
        let inserting = insert_after.is_some();
        let neighbor = if col + 1 < cols {
            col + 1
        } else {
            col.saturating_sub(1)
        };
        let mut widths = layout.widths.clone();
        let (kept, added) = if inserting {
            let added = widths[col] / 2;
            let kept = widths[col] - added;
            if !(240..=14400).contains(&kept) || !(240..=14400).contains(&added) {
                return Err("Cột quá hẹp hoặc quá rộng để chia an toàn".into());
            }
            widths[col] = kept;
            widths.insert(col + usize::from(insert_after.unwrap()), added);
            (kept, added)
        } else {
            let width = widths[neighbor]
                .checked_add(widths[col])
                .ok_or("Độ rộng cột vượt giới hạn")?;
            if !(240..=14400).contains(&width) {
                return Err("Cột kế bên quá rộng sau khi gộp độ rộng".into());
            }
            widths[neighbor] = width;
            widths.remove(col);
            (width, 0)
        };
        let doc = roxmltree::Document::parse(&base.original).map_err(err)?;
        let tbl = ordinary_table(&doc, &base, table)?;
        let ns = tbl.tag_name().namespace().unwrap();
        let pr = unique_child(tbl, ns, "tblPr")?;
        if unique_child(pr, ns, "tblLayout")?.attribute((ns, "type")) != Some("fixed") {
            return Err("Chỉ thêm/xóa cột bảng lưới cố định".into());
        }
        let grid = unique_child(tbl, ns, "tblGrid")?;
        let nodes = grid
            .children()
            .filter(|n| n.has_tag_name((ns, "gridCol")))
            .collect::<Vec<_>>();
        if nodes.len() != cols || grid.children().filter(|n| n.is_element()).count() != cols {
            return Err("Lưới không khớp".into());
        }
        let mut patches = Vec::new();
        let spans = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| fixed_width_span(&base.original, *n, ns, layout.widths[i]))
            .collect::<Result<Vec<_>>>()?;
        if inserting {
            let template = nodes[col];
            if template.attributes().count() != 1
                || template
                    .children()
                    .any(|n| !n.is_text() || !n.text().unwrap_or("").trim().is_empty())
            {
                return Err("Cột lưới có metadata chưa hỗ trợ".into());
            }
            let clone = patch_xml_fragment(
                &base.original,
                template.range(),
                vec![(spans[col].clone(), added.to_string())],
            )?;
            let pos = if insert_after == Some(true) {
                template.range().end
            } else {
                template.range().start
            };
            patches.push((pos..pos, clone));
            patches.push((spans[col].clone(), kept.to_string()));
        } else {
            let template = nodes[col];
            if template.attributes().count() != 1
                || template
                    .children()
                    .any(|n| !n.is_text() || !n.text().unwrap_or("").trim().is_empty())
            {
                return Err("Cột lưới có metadata chưa hỗ trợ".into());
            }
            patches.push((template.range(), String::new()));
            patches.push((spans[neighbor].clone(), kept.to_string()));
        }
        let mut targets = Vec::new();
        for (ri, row) in tbl
            .children()
            .filter(|n| n.has_tag_name((ns, "tr")))
            .enumerate()
        {
            let cells = row
                .children()
                .filter(|n| n.has_tag_name((ns, "tc")))
                .collect::<Vec<_>>();
            let mut ws = Vec::new();
            for (c, cell) in cells.iter().enumerate() {
                let w = unique_child(unique_child(*cell, ns, "tcPr")?, ns, "tcW")?;
                if w.attribute((ns, "type")) != Some("dxa") {
                    return Err("Ô không có độ rộng dxa cố định".into());
                }
                ws.push(fixed_width_span(&base.original, w, ns, layout.widths[c])?);
            }
            let ids = cell_indices(&layout.rows[ri].cells[col])?;
            let node = cells[col];
            if inserting {
                let copy = blank_cell_xml(&base, node, ns, ids.clone(), ws[col].clone(), added)?;
                let pos = if insert_after == Some(true) {
                    node.range().end
                } else {
                    node.range().start
                };
                patches.push((pos..pos, copy));
                patches.push((ws[col].clone(), kept.to_string()));
            } else {
                if !cell_is_deletable(&base, node, ns, ids.clone(), allow_content) {
                    return Err(
                        "Không xóa ô có định danh/cấu trúc phức tạp hoặc nội dung chưa xác nhận"
                            .into(),
                    );
                }
                patches.push((node.range(), String::new()));
                patches.push((ws[neighbor].clone(), kept.to_string()));
            }
            targets.push(ids);
        }
        let output = patch_xml_fragment(&base.original, 0..base.original.len(), patches)?;
        let next = parse_part(base.name.clone(), base.kind, output)?;
        // Every original paragraph receives an explicit new index, except
        // the deleted cells. Each copied cell's paragraphs get their own map.
        let mut original = vec![None; base.paragraphs.len()];
        let mut copied = Vec::new();
        let mut i = 0;
        let mut j = 0;
        for ids in &targets {
            if ids.start < i || ids.end > original.len() {
                return Err("Ranh giới cột XML không liên tiếp".into());
            }
            while i < ids.start {
                original[i] = Some(j);
                i += 1;
                j += 1;
            }
            let mut new = Vec::new();
            if insert_after == Some(false) {
                new.extend(j..j + ids.len());
                j += ids.len();
            }
            while i < ids.end {
                if inserting {
                    original[i] = Some(j);
                    j += 1;
                }
                i += 1;
            }
            if insert_after == Some(true) {
                new.extend(j..j + ids.len());
                j += ids.len();
            }
            copied.push(new);
        }
        while i < original.len() {
            original[i] = Some(j);
            i += 1;
            j += 1;
        }
        if next.paragraphs.len() != j {
            return Err("Số đoạn sau đổi cột không khớp".into());
        }
        let mut expected = base.tables.clone();
        expected[table].widths = widths;
        if !inserting {
            for r in &mut expected[table].rows {
                r.cells.remove(col);
            }
        }
        for t in &mut expected {
            for r in &mut t.rows {
                for c in &mut r.cells {
                    for i in &mut c.paragraphs {
                        *i = original[*i].ok_or("Chỉ số đoạn bị mất")?;
                    }
                }
            }
        }
        if let Some(after) = insert_after {
            for (ri, row) in expected[table].rows.iter_mut().enumerate() {
                let mut cell = layout.rows[ri].cells[col].clone();
                cell.paragraphs = copied[ri].clone();
                row.cells.insert(col + usize::from(after), cell);
            }
        }
        let mut sections = base.sections.clone();
        for sec in &mut sections {
            if let Some(i) = sec.end_paragraph {
                sec.end_paragraph = Some(original[i].ok_or("Không được xóa ngắt phần")?);
            }
        }
        if expected != next.tables || sections != next.sections {
            return Err("Cấu trúc sau đổi cột không khớp".into());
        }
        for (i, a) in base.paragraphs.iter().enumerate() {
            if let Some(j) = original[i] {
                let b = &next.paragraphs[j];
                if !same_paragraph_metadata(a, b) || !same_runs(a, b) {
                    return Err("Nội dung ngoài cột bị đổi".into());
                }
            }
        }
        if inserting {
            for (ids, new) in targets.into_iter().zip(copied) {
                if ids.len() != new.len() {
                    return Err("Số đoạn ô mới không khớp".into());
                }
                for (i, j) in ids.zip(new) {
                    let a = &base.paragraphs[i];
                    let b = &next.paragraphs[j];
                    if !(b.continuous_editable()
                        || (a.runs.is_empty() && b.runs.is_empty() && b.blank_context))
                        || !same_paragraph_metadata(a, b)
                        || b.runs.len() != a.runs.len()
                        || b.runs.iter().zip(&a.runs).any(|(b, a)| {
                            !b.text.is_empty()
                                || b.style != a.style
                                || b.soft_break
                                || b.page_field.is_some()
                        })
                    {
                        return Err("Ô mới không trống hoặc không giữ định dạng mẫu".into());
                    }
                }
            }
        }
        Ok(next)
    }
    // Merge with the next physical cell or split the selected horizontal span
    // along its original grid columns. Move original paragraphs byte-for-byte,
    // keep all content in the first cell on split, and clone only one blank
    // styled paragraph per new cell. No vertical/nested or irregular grids.
    pub fn edit_table_horizontal(
        &mut self,
        part: usize,
        table: usize,
        row: usize,
        col: usize,
        merge: bool,
    ) -> Result<bool> {
        let base = self.table_base(part)?;
        let layout = base.tables.get(table).ok_or("Không có bảng")?;
        let model = layout.rows.get(row).ok_or("Không có hàng")?;
        // The selected logical grid column must be the beginning of a cell.
        let mut start = 0;
        let mut chosen = None;
        for (i, c) in model.cells.iter().enumerate() {
            if start == col {
                chosen = Some(i);
                break;
            }
            start += c.span;
        }
        let ci = chosen.ok_or("Chọn cột đầu của ô cần gộp/tách")?;
        let cell = &model.cells[ci];
        let ids = cell_indices(cell)?;
        let doc = roxmltree::Document::parse(&base.original).map_err(err)?;
        let tbl = simple_table(&doc, &base, table, true)?;
        let ns = tbl.tag_name().namespace().unwrap();
        horizontal_grid(&base, tbl, layout, ns)?;
        let xr = tbl
            .children()
            .filter(|n| n.has_tag_name((ns, "tr")))
            .nth(row)
            .ok_or("Không có hàng XML")?;
        let cells = xr
            .children()
            .filter(|n| n.has_tag_name((ns, "tc")))
            .collect::<Vec<_>>();
        let node = cells[ci];
        let source = &base.original;
        let (opening, closing) = horizontal_cell_bounds(source, node, ns)?;
        let prop = unique_child(node, ns, "tcPr")?;
        let width: u32 = layout.widths[col..col + cell.span].iter().sum();
        let mut expected = base.tables.clone();
        let mut sections = base.sections.clone();
        let mut insert_at = ids.end;
        let mut added = 0;
        let mut blank = String::new();
        let output = if merge {
            let right = model.cells.get(ci + 1).ok_or("Không còn ô bên phải")?;
            let rids = cell_indices(right)?;
            if ids.end != rids.start {
                return Err("Đoạn hai ô không liên tiếp".into());
            }
            let rn = cells[ci + 1];
            let (ropen, rclose) = horizontal_cell_bounds(source, rn, ns)?;
            let rprop = unique_child(rn, ns, "tcPr")?;
            let rw: u32 = layout.widths[col + cell.span..col + cell.span + right.span]
                .iter()
                .sum();
            let whole = width + rw;
            if !(240..=14400).contains(&whole) {
                return Err("Ô gộp quá rộng".into());
            }
            // Identical outer tags ensure the moved paragraphs retain the
            // original namespace scope; compare raw cell properties ignoring
            // the width/span only. Refuse unlike borders, shading or margins.
            if source[node.range().start..opening] != source[rn.range().start..ropen]
                || source[closing..node.range().end] != source[rclose..rn.range().end]
                || horizontal_cell_props(source, node, ns, width, 0, 1)?
                    != horizontal_cell_props(source, rn, ns, rw, 0, 1)?
            {
                return Err(
                    "Hai ô khác thuộc tính/namespace; không gộp để tránh mất định dạng".into(),
                );
            }
            let new_prop =
                horizontal_cell_props(source, node, ns, width, whole, cell.span + right.span)?;
            let moved = source[rprop.range().end..rclose].to_owned();
            let c = &mut expected[table].rows[row].cells;
            let removed = c.remove(ci + 1);
            c[ci].span += removed.span;
            c[ci].paragraphs.extend(removed.paragraphs);
            patch_xml_fragment(
                source,
                0..source.len(),
                vec![
                    (prop.range(), new_prop),
                    (closing..closing, moved),
                    (rn.range(), String::new()),
                ],
            )?
        } else {
            if cell.span < 2 {
                return Err("Ô chưa gộp ngang".into());
            }
            added = cell.span - 1;
            insert_at = ids.end;
            // New cells have precisely one blank paragraph with the same style
            // as the first existing paragraph. Never clone paragraph IDs.
            let first = node
                .children()
                .find(|n| n.has_tag_name((ns, "p")))
                .ok_or("Ô thiếu đoạn")?;
            let before = &base.paragraphs[ids.start];
            let mut patches = before
                .runs
                .iter()
                .map(|r| (r.span.clone(), String::new()))
                .collect::<Vec<_>>();
            patches.extend(
                first
                    .attributes()
                    .filter(|a| row_identity(*a))
                    .map(|a| (a.range(), String::new())),
            );
            blank = patch_xml_fragment(source, first.range(), patches)?;
            let first_prop = horizontal_cell_props(source, node, ns, width, layout.widths[col], 1)?;
            let mut new_cells = String::new();
            for offset in 1..cell.span {
                let cp =
                    horizontal_cell_props(source, node, ns, width, layout.widths[col + offset], 1)?;
                new_cells.push_str(&source[node.range().start..opening]);
                new_cells.push_str(&cp);
                new_cells.push_str(&blank);
                new_cells.push_str(&source[closing..node.range().end]);
            }
            let map = |i: usize| if i >= insert_at { i + added } else { i };
            for t in &mut expected {
                for r in &mut t.rows {
                    for c in &mut r.cells {
                        for i in &mut c.paragraphs {
                            *i = map(*i);
                        }
                    }
                }
            }
            for sec in &mut sections {
                if let Some(i) = sec.end_paragraph {
                    sec.end_paragraph = Some(map(i));
                }
            }
            let c = &mut expected[table].rows[row].cells;
            c[ci].span = 1;
            for k in 0..added {
                c.insert(
                    ci + 1 + k,
                    CellLayout {
                        span: 1,
                        vertical: None,
                        paragraphs: vec![insert_at + k],
                    },
                );
            }
            let end = node.range().end;
            patch_xml_fragment(
                source,
                0..source.len(),
                vec![(prop.range(), first_prop), (end..end, new_cells)],
            )?
        };
        let next = parse_part(base.name.clone(), base.kind, output)?;
        if next.tables != expected
            || next.sections != sections
            || next.paragraphs.len() != base.paragraphs.len() + added
        {
            return Err("Cấu trúc sau gộp/tách không khớp".into());
        }
        // Raw XML comparison of each original paragraph, independent of its
        // physical cell index. No original paragraph/run/ID may be discarded.
        for (i, a) in base.paragraphs.iter().enumerate() {
            let j = if i >= insert_at { i + added } else { i };
            let b = &next.paragraphs[j];
            if source[a.split_anchor.range.clone()] != next.original[b.split_anchor.range.clone()]
                || !same_paragraph_metadata(a, b)
                || !same_runs(a, b)
            {
                return Err("Đoạn gốc sau gộp/tách bị đổi".into());
            }
        }
        for j in insert_at..insert_at + added {
            let a = &base.paragraphs[ids.start];
            let b = &next.paragraphs[j];
            if next.original[b.split_anchor.range.clone()] != blank
                || !b.plain().is_empty()
                || !same_paragraph_metadata(a, b)
                || b.runs.len() != a.runs.len()
                || b.runs
                    .iter()
                    .zip(&a.runs)
                    .any(|(b, a)| b.style != a.style || b.soft_break || b.page_field.is_some())
            {
                return Err("Ô tách không giữ định dạng mẫu hoặc không trống".into());
            }
        }
        // Revalidate geometry of generated table with same strict validator.
        let check = roxmltree::Document::parse(&next.original).map_err(err)?;
        let tbl = simple_table(&check, &next, table, true)?;
        horizontal_grid(
            &next,
            tbl,
            &next.tables[table],
            tbl.tag_name().namespace().unwrap(),
        )?;
        self.install_verified_part(part, next)
    }
    // Merge a complete aligned rectangle (at least two rows), or split an
    // entire vertical/rectangular group at its restart cell. The origin ledger
    // explicitly accounts for every original paragraph and blank clone.
    pub fn edit_table_rectangle(
        &mut self,
        part: usize,
        table: usize,
        row: usize,
        col: usize,
        extent: Option<(usize, usize)>,
    ) -> Result<bool> {
        let base = self.table_base(part)?;
        let layout = base.tables.get(table).ok_or("Không có bảng")?;
        let top_row = layout.rows.get(row).ok_or("Không có hàng")?;
        let top_ci = grid_cell_at(top_row, col).ok_or("Chọn cột đầu của ô")?;
        let top_cell = &top_row.cells[top_ci];
        let (height, width) = if let Some((h, w)) = extent {
            if h < 2
                || w == 0
                || h.checked_mul(w).is_none_or(|n| n > 256)
                || row.checked_add(h).is_none_or(|n| n > layout.rows.len())
                || col.checked_add(w).is_none_or(|n| n > layout.widths.len())
            {
                return Err("Vùng gộp phải đủ ô, ít nhất hai hàng, tối đa 256 ô lưới".into());
            }
            (h, w)
        } else {
            if top_cell.vertical.as_deref() != Some("restart") {
                return Err("Chọn ô đầu của vùng gộp dọc".into());
            }
            let w = top_cell.span;
            let mut h: usize = 1;
            for r in &layout.rows[row + 1..] {
                let Some(i) = grid_cell_at(r, col) else {
                    break;
                };
                let c = &r.cells[i];
                if c.vertical.as_deref() != Some("continue") || c.span != w {
                    break;
                }
                h += 1;
            }
            if h < 2 || h.checked_mul(w).is_none_or(|n| n > 256) {
                return Err("Vùng gộp dọc không hợp lệ hoặc quá lớn".into());
            }
            (h, w)
        };
        let doc = roxmltree::Document::parse(&base.original).map_err(err)?;
        let tbl = structured_table(&doc, &base, table, true, true)?;
        let ns = tbl.tag_name().namespace().unwrap();
        table_grid(&base, tbl, layout, ns, true)?;
        let source = &base.original;
        let rows = tbl
            .children()
            .filter(|n| n.has_tag_name((ns, "tr")))
            .collect::<Vec<_>>();
        let ranges = (row..row + height)
            .map(|r| grid_cell_range(&layout.rows[r], col, width))
            .collect::<Result<Vec<_>>>()?;
        let xml_cells = rows[row..row + height]
            .iter()
            .map(|r| {
                r.children()
                    .filter(|n| n.has_tag_name((ns, "tc")))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        let top = xml_cells[0][ranges[0].start];
        let (top_open, top_close) = merge_cell_bounds(source, top, ns, true)?;
        let top_width: u32 = layout.widths[col..col + top_cell.span].iter().sum();
        let normalized = merged_cell_props(source, top, ns, top_width, 0, 1, None)?;
        let total_width: u32 = layout.widths[col..col + width].iter().sum();
        if !(240..=14400).contains(&total_width) {
            return Err("Ô gộp quá rộng".into());
        }
        let merging = extent.is_some();
        let mut all_ids = Vec::new();
        let mut all_contents = String::new();
        let mut row_paragraph_ranges = Vec::new();
        let mut split_continuations = HashSet::new();
        // First verify every selected cell and collect the original paragraphs.
        // A merge may include already aligned horizontal cells; no vertical
        // group may be cut or absorbed by a different merge.
        for (offset, range) in ranges.iter().enumerate() {
            let model = &layout.rows[row + offset];
            let mut logical = col;
            let mut ids = Vec::new();
            if !merging && range.len() != 1 {
                return Err("Vùng gộp dọc lệch lưới".into());
            }
            for ci in range.clone() {
                let c = &model.cells[ci];
                let node = xml_cells[offset][ci];
                let (open, close) = merge_cell_bounds(source, node, ns, true)?;
                let w: u32 = layout.widths[logical..logical + c.span].iter().sum();
                if merging {
                    if c.vertical.is_some() {
                        return Err("Không gộp chồng lên vùng đã gộp dọc".into());
                    }
                    if !same_namespace_scope(top, node)
                        || source[top.range().start..top_open] != source[node.range().start..open]
                        || source[top_close..top.range().end] != source[close..node.range().end]
                        || merged_cell_props(source, node, ns, w, 0, 1, None)? != normalized
                    {
                        return Err(
                            "Các ô khác định dạng/namespace; không gộp để tránh mất thuộc tính"
                                .into(),
                        );
                    }
                    let prop = unique_child(node, ns, "tcPr")?;
                    all_contents.push_str(&source[prop.range().end..close]);
                } else {
                    if c.span != width
                        || c.vertical.as_deref()
                            != Some(if offset == 0 { "restart" } else { "continue" })
                    {
                        return Err("Vùng gộp dọc không trọn vẹn".into());
                    }
                    if offset > 0 {
                        split_continuations.extend(c.paragraphs.iter().copied());
                    }
                }
                let range = cell_indices(c)?;
                ids.extend(range);
                logical += c.span;
            }
            let first = *ids.first().ok_or("Vùng ô thiếu đoạn")?;
            if ids.iter().copied().ne(first..first + ids.len()) {
                return Err("Đoạn các ô không liên tiếp".into());
            }
            row_paragraph_ranges.push(first..first + ids.len());
            all_ids.extend(ids);
        }
        let mut expected = base.tables.clone();
        let mut sections = base.sections.clone();
        // Label original paragraphs by their source index, new blanks by
        // original count + clone index. Remap all using one bijective ledger.
        let count = base.paragraphs.len();
        let mut blanks: Vec<(usize, String, bool)> = Vec::new();
        let mut replacements: Vec<(Range<usize>, Vec<usize>)> = Vec::new();
        let mut patches = Vec::new();
        for (offset, range) in ranges.iter().enumerate() {
            let r = row + offset;
            let node = xml_cells[offset][range.start];
            let last = xml_cells[offset][range.end - 1];
            let (open, close) = merge_cell_bounds(source, node, ns, true)?;
            let cp = unique_child(node, ns, "tcPr")?;
            let old_span = layout.rows[r].cells[range.start].span;
            let old_width: u32 = layout.widths[col..col + old_span].iter().sum();
            let origin = row_paragraph_ranges[offset].clone();
            let mut new_cells = String::new();
            let mut new_model = Vec::new();
            let labels = if merging {
                let mode = if offset == 0 { "restart" } else { "continue" };
                let props =
                    merged_cell_props(source, node, ns, old_width, total_width, width, Some(mode))?;
                let labels = if offset == 0 {
                    all_ids.clone()
                } else {
                    let blank = blank_paragraph_clone(&base, node, origin.start, ns)?;
                    let label = count + blanks.len();
                    blanks.push((origin.start, blank.clone(), true));
                    vec![label]
                };
                new_cells.push_str(&source[node.range().start..open]);
                new_cells.push_str(&source[open..cp.range().start]);
                new_cells.push_str(&props);
                if offset == 0 {
                    new_cells.push_str(&all_contents);
                } else {
                    new_cells.push_str(&blanks.last().unwrap().1);
                }
                new_cells.push_str(&source[close..node.range().end]);
                new_model.push(CellLayout {
                    span: width,
                    vertical: Some(mode.into()),
                    paragraphs: labels.clone(),
                });
                labels
            } else {
                let props =
                    merged_cell_props(source, node, ns, old_width, layout.widths[col], 1, None)?;
                let preserved = origin.clone().collect::<Vec<_>>();
                let mut labels = preserved.clone();
                new_cells.push_str(&source[node.range().start..cp.range().start]);
                new_cells.push_str(&props);
                new_cells.push_str(&source[cp.range().end..node.range().end]);
                new_model.push(CellLayout {
                    span: 1,
                    vertical: None,
                    paragraphs: preserved,
                });
                for k in 1..width {
                    let p = merged_cell_props(
                        source,
                        node,
                        ns,
                        old_width,
                        layout.widths[col + k],
                        1,
                        None,
                    )?;
                    let blank = blank_paragraph_clone(&base, node, origin.start, ns)?;
                    let label = count + blanks.len();
                    new_cells.push_str(&source[node.range().start..open]);
                    new_cells.push_str(&p);
                    new_cells.push_str(&blank);
                    new_cells.push_str(&source[close..node.range().end]);
                    blanks.push((origin.start, blank, false));
                    labels.push(label);
                    new_model.push(CellLayout {
                        span: 1,
                        vertical: None,
                        paragraphs: vec![label],
                    });
                }
                labels
            };
            expected[table].rows[r]
                .cells
                .splice(range.clone(), new_model);
            replacements.push((origin, labels));
            patches.push((node.range().start..last.range().end, new_cells));
        }
        let mut sequence = Vec::new();
        let mut cursor = 0;
        for (range, labels) in replacements {
            if range.start < cursor || range.end > count {
                return Err("Vùng đoạn chồng lấp".into());
            }
            sequence.extend(cursor..range.start);
            sequence.extend(labels);
            cursor = range.end;
        }
        sequence.extend(cursor..count);
        if sequence.len() != count + blanks.len() {
            return Err("Số đoạn sau gộp/tách không khớp".into());
        }
        let mut mapping = vec![None; sequence.len()];
        for (i, label) in sequence.iter().copied().enumerate() {
            if mapping
                .get_mut(label)
                .ok_or("Chỉ số đoạn sai")?
                .replace(i)
                .is_some()
            {
                return Err("Đoạn bị nhân đôi".into());
            }
        }
        let map = |i: usize| {
            mapping
                .get(i)
                .copied()
                .flatten()
                .ok_or("Đoạn không còn trong ánh xạ")
        };
        for t in &mut expected {
            for r in &mut t.rows {
                for c in &mut r.cells {
                    for i in &mut c.paragraphs {
                        *i = map(*i)?;
                    }
                }
            }
        }
        for sec in &mut sections {
            if let Some(i) = sec.end_paragraph {
                sec.end_paragraph = Some(map(i)?);
            }
        }
        let output = patch_xml_fragment(source, 0..source.len(), patches)?;
        let next = parse_part(base.name.clone(), base.kind, output)?;
        if next.tables != expected
            || next.sections != sections
            || next.paragraphs.len() != sequence.len()
        {
            return Err("Cấu trúc sau gộp/tách vùng không khớp".into());
        }
        for (i, a) in base.paragraphs.iter().enumerate() {
            let b = &next.paragraphs[map(i)?];
            let same = if split_continuations.contains(&i) {
                a.merge_continuation
                    && !b.merge_continuation
                    && b.blank_context
                    && same_paragraph_metadata_except_merge(a, b)
            } else {
                same_paragraph_metadata(a, b)
            };
            if !same
                || !same_runs(a, b)
                || source[a.split_anchor.range.clone()]
                    != next.original[b.split_anchor.range.clone()]
            {
                return Err("Đoạn gốc sau gộp/tách vùng bị đổi".into());
            }
        }
        for (i, (template, xml, continuation)) in blanks.iter().enumerate() {
            let a = &base.paragraphs[*template];
            let b = &next.paragraphs[map(count + i)?];
            if b.merge_continuation != *continuation
                || b.blank_context == *continuation
                || !same_paragraph_metadata_except_merge(a, b)
                || !b.plain().is_empty()
                || b.runs.len() != a.runs.len()
                || b.runs
                    .iter()
                    .zip(&a.runs)
                    .any(|(b, a)| b.style != a.style || b.soft_break || b.page_field.is_some())
                || next.original[b.split_anchor.range.clone()] != *xml
            {
                return Err("Đoạn trống mới không khớp định dạng mẫu".into());
            }
        }
        let check = roxmltree::Document::parse(&next.original).map_err(err)?;
        let tbl = structured_table(&check, &next, table, true, true)?;
        table_grid(
            &next,
            tbl,
            &next.tables[table],
            tbl.tag_name().namespace().unwrap(),
            true,
        )?;
        self.install_verified_part(part, next)
    }
    // Precompute the same strictly checked XML patch that blank deletion uses,
    // but do not install it. Only a confirmation on this exact source may
    // install the verified result; changing any part/history cancels the plan.
    pub fn prepare_table_delete(
        &mut self,
        part: usize,
        table: usize,
        target: TableDeleteTarget,
    ) -> Result<()> {
        self.table_delete = None;
        let base = self.table_base(part)?;
        let layout = base.tables.get(table).ok_or("Không có bảng")?;
        let cells: Vec<&CellLayout> = match target {
            TableDeleteTarget::Row(row) => layout
                .rows
                .get(row)
                .ok_or("Không có hàng")?
                .cells
                .iter()
                .collect(),
            TableDeleteTarget::Column(col) => layout
                .rows
                .iter()
                .map(|r| r.cells.get(col).ok_or_else(|| "Không có cột".to_owned()))
                .collect::<Result<_>>()?,
        };
        let mut nonempty = 0;
        let mut preview = vec![];
        for cell in cells {
            let paragraphs = cell
                .paragraphs
                .iter()
                .map(|i| base.paragraphs[*i].plain())
                .collect::<Vec<_>>();
            if paragraphs.iter().all(String::is_empty) {
                continue;
            }
            let mut text = paragraphs.join("\n");
            // Count whitespace-only content as data, but make it visible.
            nonempty += 1;
            if preview.len() < 4 {
                if text.trim().is_empty() {
                    text = "[khoảng trắng]".into();
                }
                let excerpt: String = text
                    .chars()
                    .take(60)
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                preview.push(if text.chars().count() > 60 {
                    format!("{excerpt}…")
                } else {
                    excerpt
                });
            }
        }
        let next = match target {
            TableDeleteTarget::Row(row) => self.build_table_row(part, table, row, None, true)?,
            TableDeleteTarget::Column(col) => {
                self.build_table_column(part, table, col, None, true)?
            }
        };
        if next.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word sau đổi quá lớn".into());
        }
        self.table_delete = Some(TableDeletePlan {
            part,
            table,
            target,
            source: base.original,
            next,
            nonempty,
            preview,
        });
        Ok(())
    }
    pub fn table_delete_summary(
        &self,
    ) -> Option<(usize, usize, TableDeleteTarget, usize, &[String])> {
        self.table_delete
            .as_ref()
            .map(|p| (p.part, p.table, p.target, p.nonempty, p.preview.as_slice()))
    }
    pub fn cancel_table_delete(&mut self) {
        self.table_delete = None;
    }
    pub fn confirm_table_delete(
        &mut self,
        part: usize,
        table: usize,
        target: TableDeleteTarget,
    ) -> Result<bool> {
        let plan = self
            .table_delete
            .take()
            .ok_or("Xác nhận đã hết hiệu lực; chọn lại hàng/cột")?;
        if (plan.part, plan.table, plan.target) != (part, table, target)
            || self.table_base(part)?.original != plan.source
        {
            return Err("Tài liệu hoặc vùng chọn đã đổi; chọn lại hàng/cột".into());
        }
        self.install_verified_part(part, plan.next)
    }
    // Cheap candidate test for the explicit UI action. Exact XML is checked
    // again on invocation, including fields, merge continuation and props.
    pub fn can_prepare_empty(&self, part: usize, idx: usize) -> bool {
        if self.locked_reason.is_some() {
            return false;
        }
        let Some(p) = self.parts.get(part).and_then(|x| x.paragraphs.get(idx)) else {
            return false;
        };
        p.blank_context
            && p.runs.is_empty()
            && !p.embedded
            && !p.has_picture
            && !p.has_equation
            && !p.has_page_break
            && !p.page_break_before
            && (!p.protected || p.split_anchor.opening_end == p.split_anchor.range.end)
            && !self.parts[part]
                .sections
                .iter()
                .any(|s| s.end_paragraph == Some(idx))
    }
    pub fn prepare_empty_paragraph(&mut self, part: usize, idx: usize) -> Result<bool> {
        if !self.can_prepare_empty(part, idx) {
            return Err("Đoạn trống được bảo vệ hoặc có cấu trúc không hỗ trợ".into());
        }
        let base = self.table_base(part)?;
        let p = &base.paragraphs[idx];
        let doc = roxmltree::Document::parse(&base.original).map_err(err)?;
        let node = doc
            .descendants()
            .find(|n| n.is_element() && n.range() == p.split_anchor.range)
            .ok_or("Không tìm được đoạn XML trống")?;
        let ns = node.tag_name().namespace().ok_or("Thiếu namespace Word")?;
        if !blank_shape(node, ns) {
            return Err("Đoạn chứa thuộc tính hoặc cấu trúc phức tạp; giữ nguyên".into());
        }
        // Do not write content into the hidden continuation of a merged cell.
        if let Some(cell) = node.ancestors().find(|n| n.has_tag_name((ns, "tc"))) {
            if cell
                .children()
                .filter(|n| n.has_tag_name((ns, "tcPr")))
                .any(|pr| {
                    pr.children().any(|n| {
                        n.has_tag_name((ns, "hMerge"))
                            || n.has_tag_name((ns, "vMerge"))
                                && n.attribute((ns, "val")) != Some("restart")
                    })
                })
            {
                return Err("Ô tiếp nối gộp không thể nhập chữ riêng".into());
            }
        }
        let children = node
            .children()
            .filter(|n| n.is_element())
            .collect::<Vec<_>>();
        if children
            .iter()
            .any(|n| !n.has_tag_name((ns, "pPr")) && !n.has_tag_name((ns, "r")))
        {
            return Err("Đoạn không thực sự trống".into());
        }
        let props = children
            .iter()
            .copied()
            .filter(|n| n.has_tag_name((ns, "pPr")))
            .collect::<Vec<_>>();
        let runs = children
            .iter()
            .copied()
            .filter(|n| n.has_tag_name((ns, "r")))
            .collect::<Vec<_>>();
        if props.len() > 1 || runs.len() > 1 {
            return Err("Đoạn có nhiều thuộc tính/run trống chưa hỗ trợ".into());
        }
        let span;
        let value;
        if let Some(run) = runs.first() {
            if run
                .children()
                .filter(|n| n.is_element())
                .any(|n| !n.has_tag_name((ns, "rPr")))
                || run
                    .children()
                    .filter(|n| n.has_tag_name((ns, "rPr")))
                    .count()
                    > 1
            {
                return Err("Run chưa đủ điều kiện khởi tạo".into());
            }
            span = run.range();
            let raw = &base.original[span.clone()];
            let (name, _, _) = xml_opening(raw)?;
            let tag = word_child_name(&name, "t");
            value = append_inside(raw, &format!(r#"<{tag} xml:space="preserve"></{tag}>"#))?;
        } else {
            span = node.range();
            let raw = &base.original[span.clone()];
            let (name, _, _) = xml_opening(raw)?;
            let r = word_child_name(&name, "r");
            let t = word_child_name(&name, "t");
            // Paragraph mark character formatting is the natural default
            // for typing. Copy only ordinary rPr, retaining the source mark.
            let mut mark = "";
            if let Some(pr) = props.first() {
                let marks = pr
                    .children()
                    .filter(|n| n.has_tag_name((ns, "rPr")))
                    .collect::<Vec<_>>();
                if marks.len() > 1 {
                    return Err("Thuộc tính dấu đoạn không rõ".into());
                }
                if let Some(m) = marks.first() {
                    // Copying a subtree must not silently change its prefix scope.
                    if pr.namespaces().any(|binding| {
                        node.lookup_namespace_uri(binding.name()) != Some(binding.uri())
                    }) {
                        return Err(
                            "Namespace định dạng dấu đoạn không thể sao chép an toàn".into()
                        );
                    }
                    mark = &base.original[m.range()];
                }
            }
            value = append_inside(
                raw,
                &format!(r#"<{r}>{mark}<{t} xml:space="preserve"></{t}></{r}>"#),
            )?;
        }
        let output =
            patch_xml_fragment(&base.original, 0..base.original.len(), vec![(span, value)])?;
        let next = parse_part(base.name.clone(), base.kind, output)?;
        if base.tables != next.tables
            || base.sections != next.sections
            || base.paragraphs.len() != next.paragraphs.len()
        {
            return Err("Cấu trúc sau tạo đoạn trống không khớp".into());
        }
        for (i, (a, b)) in base.paragraphs.iter().zip(&next.paragraphs).enumerate() {
            if i != idx {
                if !same_paragraph_structure(a, b) || !same_runs(a, b) {
                    return Err("Đoạn khác bị thay đổi".into());
                }
            } else if a.location != b.location
                || a.alignment != b.alignment
                || a.spacing != b.spacing
                || a.contextual_spacing != b.contextual_spacing
                || b.embedded
                || !b.blank_context
                || !b.continuous_editable()
                || b.runs.len() != 1
                || !b.plain().is_empty()
                || b.has_equation
                || b.has_picture
                || b.has_page_break
                || b.page_break_before
                || b.runs[0].soft_break
                || b.runs[0].page_field.is_some()
            {
                return Err("Không tạo được đúng một mảnh chữ trống có thể sửa".into());
            }
        }
        self.install_verified_part(part, next)
    }
    pub fn clear_body_range(&mut self) {
        self.range_anchor = None;
        self.body_range = None;
    }
    // Only contiguous, editable direct body siblings. Gaps containing any
    // XML (including section/table boundaries or an unrepresented object)
    // are deliberately not selectable. Character positions are Unicode.
    pub fn body_ranges(&self, range: BodyRange) -> Result<Vec<(usize, Range<usize>)>> {
        let part = self.parts.first().ok_or("Không có thân bài")?;
        let (first, lo) = range.start;
        let (last, hi) = range.end;
        if self.locked_reason.is_some()
            || part.kind != Kind::Body
            || first >= last
            || last >= part.paragraphs.len()
            || last - first >= 32
            || part.original.len() > SPLIT_PART_LIMIT
            || part.snapshot_size() > SNAPSHOT_LIMIT
        {
            return Err("Chỉ chọn tối đa 32 đoạn thân bài liên tiếp trong phần có thể sửa".into());
        }
        let mut ranges = Vec::new();
        for i in first..=last {
            let p = &part.paragraphs[i];
            if !p.location.is_empty()
                || p.embedded
                || !p.continuous_editable()
                || p.has_picture
                || p.has_equation
                || p.has_page_break
                || p.page_break_before
                || p.runs
                    .iter()
                    .any(|r| r.page_field.is_some() || r.soft_break)
                || part.sections.iter().any(|sec| sec.end_paragraph == Some(i))
                || !p.split_anchor.safe
            {
                return Err("Vùng chọn đi qua bảng, ngắt phần hoặc cấu trúc cần giữ nguyên".into());
            }
            if i > first {
                let prev = &part.paragraphs[i - 1].split_anchor.range;
                let gap = part
                    .original
                    .get(prev.end..p.split_anchor.range.start)
                    .ok_or("Ranh giới XML không hợp lệ")?;
                if !gap.chars().all(char::is_whitespace) {
                    return Err("Vùng chọn không gồm các đoạn XML liền nhau".into());
                }
            }
            let plain = p.plain();
            let len = plain.chars().count();
            let from = if i == first { lo } else { 0 };
            let to = if i == last { hi } else { len };
            if from > to || to > len || (i == first || i == last) && from == to {
                return Err("Chọn ít nhất một ký tự ở cả hai đầu vùng".into());
            }
            use unicode_segmentation::UnicodeSegmentation;
            let mut n = 0;
            let mut start_ok = from == 0;
            let mut end_ok = to == 0;
            for g in plain.graphemes(true) {
                n += g.chars().count();
                start_ok |= from == n;
                end_ok |= to == n;
            }
            if !start_ok || !end_ok {
                return Err("Vùng chọn cắt giữa cụm ký tự Unicode".into());
            }
            ranges.push((i, from..to));
        }
        Ok(ranges)
    }
    pub fn body_range_text(&self, range: BodyRange) -> Result<String> {
        Ok(self
            .body_ranges(range)?
            .into_iter()
            .map(|(i, r)| {
                self.parts[0].paragraphs[i]
                    .plain()
                    .chars()
                    .skip(r.start)
                    .take(r.len())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n"))
    }
    pub fn format_body_range(&mut self, range: BodyRange, edit: BodyFormat) -> Result<bool> {
        let ranges = self.body_ranges(range)?;
        // Preflight every paragraph before constructing a temporary part.
        for (i, r) in &ranges {
            match edit {
                BodyFormat::Character(e) if !r.is_empty() => {
                    self.style_runs(0, *i, r.clone(), e.kind())?;
                }
                BodyFormat::Character(_) => {}
                BodyFormat::Align(_) => self.can_align(0, *i)?,
                BodyFormat::Spacing(e) => self.can_space(0, *i, e)?,
            }
        }
        let old = &self.parts[0];
        let source = old.patched(false)?.unwrap_or_else(|| old.original.clone());
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let mut scratch = parse_part(old.name.clone(), old.kind, source)?;
        if !same_part_content(old, &scratch) {
            return Err("Bản kiểm chứng không khớp".into());
        }
        scratch.title = old.title.clone();
        scratch.baseline_modified = true;
        let old = std::mem::replace(&mut self.parts[0], scratch);
        let undo = std::mem::take(&mut self.undo);
        let redo = std::mem::take(&mut self.redo);
        // Reuse the single-paragraph lossless validation path in isolation.
        // No intermediate state is visible, even when a later edit fails.
        let result = (|| -> Result<bool> {
            let mut changed = false;
            for (i, r) in ranges {
                changed |= match edit {
                    BodyFormat::Character(e) if !r.is_empty() => self.format_range(0, i, r, e)?,
                    BodyFormat::Character(_) => false,
                    BodyFormat::Align(e) => self.align_paragraph(0, i, e)?,
                    BodyFormat::Spacing(e) => self.space_paragraph(0, i, e)?,
                };
                self.undo.clear();
            }
            if changed {
                let next = &self.parts[0];
                let checked = parse_part(
                    next.name.clone(),
                    next.kind,
                    next.patched(false)?.ok_or("Thiếu XML sau định dạng")?,
                )?;
                if !same_part_content(next, &checked)
                    || next.snapshot_size() > SNAPSHOT_LIMIT
                    || old.tables != next.tables
                    || old.sections != next.sections
                    || old.paragraphs.len() != next.paragraphs.len()
                    || old
                        .paragraphs
                        .iter()
                        .zip(&next.paragraphs)
                        .enumerate()
                        .any(|(i, (a, b))| {
                            a.plain() != b.plain()
                                || ((i < range.start.0 || i > range.end.0)
                                    && (!same_paragraph_structure(a, b) || !same_runs(a, b)))
                        })
                {
                    return Err("Nội dung sau định dạng nhiều đoạn không khớp".into());
                }
            }
            Ok(changed)
        })();
        self.undo = undo;
        self.redo = redo;
        if matches!(result, Ok(true)) {
            Self::push_history(
                &mut self.undo,
                History::Part {
                    index: 0,
                    other: Box::new(old),
                },
            );
            self.redo.clear();
            self.table_delete = None;
        } else {
            self.parts[0] = old;
        }
        result
    }
    pub fn format_range(
        &mut self,
        part: usize,
        paragraph: usize,
        range: Range<usize>,
        edit: StyleEdit,
    ) -> Result<bool> {
        if matches!(edit,StyleEdit::Size(n) if !(16..=144).contains(&n)) {
            return Err("Cỡ chữ ngoài khoảng 8–72 pt".into());
        }
        if matches!(edit, StyleEdit::Font(n) if n >= crate::composer::FONTS.len()) {
            return Err("Phông chữ không hợp lệ".into());
        }
        let selected = self.style_runs(part, paragraph, range.clone(), edit.kind())?;
        let p = &self.parts[part].paragraphs[paragraph];
        let mut offset = 0;
        let partial = p.runs.iter().any(|r| {
            let end = offset + r.text.chars().count();
            let hit = offset < end
                && offset < range.end
                && range.start < end
                && (range.start > offset || range.end < end);
            offset = end;
            hit
        });
        if partial {
            return self.format_partial(part, paragraph, range, edit, &selected);
        }
        let p = &self.parts[part].paragraphs[paragraph];
        let mut changes = vec![];
        for i in selected {
            let run = &p.runs[i];
            let anchor = run.style_anchor.as_ref().unwrap();
            let mut after = run.overrides;
            let k = edit.kind().index();
            // Restoring a property that was explicit in the original retains
            // its exact source XML. Absent properties require explicit off.
            after[k] = if anchor.properties[k].is_some() && edit.matches(run.original_style) {
                None
            } else {
                Some(edit)
            };
            if after != run.overrides {
                anchor.patches(&self.parts[part].original, &after)?;
                changes.push(TextChange {
                    part,
                    paragraph,
                    run: i,
                    before: run.text.clone(),
                    after: run.text.clone(),
                    styles: Some((run.overrides, after)),
                });
            }
        }
        if changes.is_empty() {
            return Ok(false);
        }
        self.apply_changes(&changes, true);
        Self::push_history(&mut self.undo, History::Runs(changes));
        self.redo.clear();
        self.table_delete = None;
        Ok(true)
    }
    fn format_partial(
        &mut self,
        part: usize,
        paragraph: usize,
        range: Range<usize>,
        edit: StyleEdit,
        selected: &[usize],
    ) -> Result<bool> {
        let old = &self.parts[part];
        let p = &old.paragraphs[paragraph];
        let k = edit.kind().index();
        // An already explicit identical value need not split a run.
        if selected.iter().all(|&i| {
            let r = &p.runs[i];
            edit.matches(r.style)
                && (r.overrides[k].is_some()
                    || r.style_anchor
                        .as_ref()
                        .is_some_and(|a| a.properties[k].is_some()))
        }) {
            return Ok(false);
        }
        let source = old.patched(false)?.unwrap_or_else(|| old.original.clone());
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn để tách mảnh an toàn".into());
        }
        let base = parse_part(old.name.clone(), old.kind, source)?;
        if !same_part_content(old, &base) {
            return Err("Dữ liệu trước tách không khớp".into());
        }
        let p = &base.paragraphs[paragraph];
        let mut patches = vec![];
        let mut expected = vec![];
        let mut offset = 0;
        for run in &p.runs {
            let len = run.text.chars().count();
            let end = offset + len;
            let intersects = offset < end && offset < range.end && range.start < end;
            if intersects && (range.start > offset || range.end < end) {
                let a = run
                    .style_anchor
                    .as_ref()
                    .filter(|a| a.split_safe)
                    .ok_or("Không thể tách mảnh XML phức tạp")?;
                if !(a.run_range.start <= run.tag.start
                    && run.tag.end <= run.span.start
                    && run.span.end <= a.run_range.end)
                {
                    return Err("Vùng XML run không hợp lệ".into());
                }
                let lo = range.start.saturating_sub(offset).min(len);
                let hi = range.end.saturating_sub(offset).min(len);
                let chars: Vec<char> = run.text.chars().collect();
                let mut replacement = String::new();
                for segment in [&chars[..lo], &chars[lo..hi], &chars[hi..]] {
                    if segment.is_empty() {
                        continue;
                    }
                    let text: String = segment.iter().collect();
                    let mut tag = base.original[run.tag.clone()].to_owned();
                    if (text.starts_with(' ') || text.ends_with(' '))
                        && run.space.as_deref() != Some("preserve")
                    {
                        if run.space.is_some() {
                            return Err("Không tách mảnh xml:space=default ở khoảng trắng".into());
                        }
                        tag = tag
                            .strip_suffix('>')
                            .ok_or("Thẻ chữ không hợp lệ")?
                            .to_owned()
                            + " xml:space=\"preserve\">";
                    }
                    replacement.push_str(&base.original[a.run_range.start..run.tag.start]);
                    replacement.push_str(&tag);
                    replacement.push_str(&base.original[run.tag.end..run.span.start]);
                    replacement.push_str(&escape(&text));
                    replacement.push_str(&base.original[run.span.end..a.run_range.end]);
                    expected.push((text, run.style));
                }
                patches.push((a.run_range.clone(), replacement));
            } else {
                expected.push((run.text.clone(), run.style));
            }
            offset = end;
        }
        if patches.is_empty() {
            return Err("Không tìm thấy ranh giới tách".into());
        }
        patches.sort_by_key(|(r, _)| r.start);
        let mut xml = String::new();
        let mut pos = 0;
        for (r, value) in patches {
            if r.start < pos || r.end > base.original.len() {
                return Err("Vùng tách Word chồng lấp".into());
            }
            xml.push_str(&base.original[pos..r.start]);
            xml.push_str(&value);
            pos = r.end;
        }
        xml.push_str(&base.original[pos..]);
        if xml.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word sau tách quá lớn".into());
        }
        let mut next = parse_part(old.name.clone(), old.kind, xml)?;
        if base.tables != next.tables
            || base.sections != next.sections
            || base.paragraphs.len() != next.paragraphs.len()
        {
            return Err("Cấu trúc Word sau tách khác bản gốc".into());
        }
        for (i, (a, b)) in base.paragraphs.iter().zip(&next.paragraphs).enumerate() {
            if !same_paragraph_structure(a, b) {
                return Err("Cấu trúc đoạn sau tách không khớp".into());
            }
            if i == paragraph {
                if a.plain() != b.plain()
                    || b.runs.len() != expected.len()
                    || !b
                        .runs
                        .iter()
                        .zip(&expected)
                        .all(|(r, (t, s))| &r.text == t && r.style == *s)
                {
                    return Err("Nội dung/định dạng ngoài vùng tách không khớp".into());
                }
            } else if !same_runs(a, b) {
                return Err("Đoạn khác bị thay đổi".into());
            }
        }
        next.title = old.title.clone();
        next.baseline_modified = true;
        let mut offset = 0;
        let mut changed = false;
        for run in &mut next.paragraphs[paragraph].runs {
            let end = offset + run.text.chars().count();
            if offset < end && offset < range.end && range.start < end {
                if range.start > offset || range.end < end {
                    return Err("Ranh giới vùng định dạng không chính xác".into());
                }
                let anchor = run
                    .style_anchor
                    .as_ref()
                    .ok_or("Run sau tách không thể định dạng")?;
                if anchor.blocked[k] {
                    return Err("Thuộc tính không thể định dạng".into());
                }
                if !anchor.properties[k].is_some() || !edit.matches(run.original_style) {
                    run.overrides[k] = Some(edit);
                    edit.apply(&mut run.style);
                    changed = true;
                }
            }
            offset = end;
        }
        if !changed {
            return Ok(false);
        }
        let checked = parse_part(
            next.name.clone(),
            next.kind,
            next.patched(false)?.ok_or("Thiếu XML sau định dạng")?,
        )?;
        if !same_part_content(&next, &checked) {
            return Err("Định dạng sau tách không khớp".into());
        }
        if next.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word sau sửa quá lớn để hoàn tác".into());
        }
        let other = Box::new(std::mem::replace(&mut self.parts[part], next));
        Self::push_history(&mut self.undo, History::Part { index: part, other });
        self.redo.clear();
        self.table_delete = None;
        Ok(true)
    }
    // Enter / multiline plain text inserts actual sibling paragraphs. All
    // original runs outside the selected range are retained byte-for-byte.
    pub fn split_paragraph(
        &mut self,
        part: usize,
        paragraph: usize,
        range: Range<usize>,
        insert: &str,
    ) -> Result<usize> {
        self.insert_paragraph_break(part, paragraph, range, insert, false)
    }
    pub fn insert_soft_break(
        &mut self,
        part: usize,
        paragraph: usize,
        range: Range<usize>,
    ) -> Result<usize> {
        self.insert_paragraph_break(part, paragraph, range, "\n", true)
    }
    fn insert_paragraph_break(
        &mut self,
        part: usize,
        paragraph: usize,
        range: Range<usize>,
        insert: &str,
        soft: bool,
    ) -> Result<usize> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let old = self.parts.get(part).ok_or("Không còn phần Word")?;
        if old.original.len() > SPLIT_PART_LIMIT
            || old.snapshot_size() > SNAPSHOT_LIMIT
            || insert.len() > PARAGRAPH_LIMIT
        {
            return Err("Phần Word quá lớn để tách đoạn".into());
        }
        let normalized = insert.replace("\r\n", "\n").replace('\r', "\n");
        let lines: Vec<_> = normalized.split('\n').collect();
        if !(2..=64).contains(&lines.len()) || lines.iter().any(|s| !s.chars().all(xml_char)) {
            return Err(
                "Chỉ hỗ trợ tối đa 64 đoạn văn bản thường; không chèn tab/ký tự điều khiển".into(),
            );
        }
        let source = old.patched(false)?.unwrap_or_else(|| old.original.clone());
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let base = parse_part(old.name.clone(), old.kind, source)?;
        if !same_part_content(old, &base) {
            return Err("Nội dung trước tách đoạn không khớp".into());
        }
        let p = base.paragraphs.get(paragraph).ok_or("Không còn đoạn")?;
        let a = &p.split_anchor;
        if !p.continuous_editable()
            || !a.safe
            || p.align_anchor.blocked
            || p.align_anchor.spacing_blocked
            || p.runs.len() > 127
        {
            return Err("Đoạn có cấu trúc hoặc thuộc tính phức tạp; chưa thể tách an toàn".into());
        }
        if base
            .sections
            .iter()
            .any(|s| s.end_paragraph == Some(paragraph))
        {
            return Err("Không tách đoạn kết thúc section".into());
        }
        let plain = p.plain();
        if range.start > range.end || range.end > plain.chars().count() {
            return Err("Vùng chọn không hợp lệ".into());
        }
        use unicode_segmentation::UnicodeSegmentation;
        let mut offset = 0;
        let mut lo = range.start == 0;
        let mut hi = range.end == 0;
        for g in plain.graphemes(true) {
            offset += g.chars().count();
            lo |= range.start == offset;
            hi |= range.end == offset;
        }
        if !lo || !hi {
            return Err("Không tách giữa cụm ký tự Unicode".into());
        }
        let prolog_end = a.ppr_end.unwrap_or(a.opening_end);
        if !(a.range.start < a.opening_end
            && a.opening_end <= prolog_end
            && prolog_end <= a.close
            && a.close < a.range.end)
        {
            return Err("Vùng XML đoạn không hợp lệ".into());
        }
        if let Some(pr) = &p.align_anchor.ppr {
            if pr.opening.start < a.opening_end
                || pr.opening.end > prolog_end
                || !base.original[a.opening_end..pr.opening.start]
                    .trim()
                    .is_empty()
            {
                return Err("Cấu trúc trước pPr không hỗ trợ".into());
            }
        }
        let prolog = &base.original[a.opening_end..prolog_end];
        let mut prefix = ParagraphPieces::default();
        let mut suffix = ParagraphPieces::default();
        let mut offset = 0usize;
        let mut pos = prolog_end;
        let mut template = &p.runs[0];
        let mut found = false;
        for run in &p.runs {
            let anchor = run
                .style_anchor
                .as_ref()
                .filter(|a| a.split_safe && a.ns == p.align_anchor.ns)
                .ok_or("Run có cấu trúc phức tạp; giữ nguyên")?;
            if anchor.run_range.start < pos
                || anchor.run_range.end > a.close
                || !base.original[pos..anchor.run_range.start].trim().is_empty()
            {
                return Err("Không thể xác định tất cả run gốc".into());
            }
            if run.space.as_deref() != Some("preserve")
                && (run.text.starts_with(' ') || run.text.ends_with(' '))
            {
                return Err("Không tách đoạn có khoảng trắng biên không được bảo toàn".into());
            }
            let chars = run.text.chars().collect::<Vec<_>>();
            let end = offset + chars.len();
            if !found
                && (if range.is_empty() {
                    range.start <= end
                } else {
                    range.start < end
                })
            {
                template = run;
                found = true;
            }
            let gap = &base.original[pos..anchor.run_range.start];
            if end <= range.start {
                prefix.xml.push_str(gap);
                prefix.push(
                    &base.original[anchor.run_range.clone()],
                    run.text.clone(),
                    run.style,
                );
            } else if offset >= range.end {
                suffix.xml.push_str(gap);
                suffix.push(
                    &base.original[anchor.run_range.clone()],
                    run.text.clone(),
                    run.style,
                );
            } else {
                let l = range.start.saturating_sub(offset).min(chars.len());
                let r = range.end.saturating_sub(offset).min(chars.len());
                if l > 0 {
                    let t = chars[..l].iter().collect::<String>();
                    prefix.xml.push_str(gap);
                    prefix.push(&cloned_run_xml(&base.original, run, &t)?, t, run.style);
                } else {
                    suffix.xml.push_str(gap);
                }
                if r < chars.len() {
                    let t = chars[r..].iter().collect::<String>();
                    suffix.push(&cloned_run_xml(&base.original, run, &t)?, t, run.style);
                }
            }
            pos = anchor.run_range.end;
            offset = end;
        }
        let tail = &base.original[pos..a.close];
        if !tail.trim().is_empty() {
            return Err("Đoạn còn cấu trúc chưa hỗ trợ".into());
        }
        let template_size = template.style_anchor.as_ref().unwrap().run_range.len();
        let bound = base
            .original
            .len()
            .saturating_add(
                lines
                    .len()
                    .saturating_mul(prolog.len() + a.new_opening.len() + template_size + 128),
            )
            .saturating_add(normalized.len().saturating_mul(6));
        if bound > SPLIT_PART_LIMIT {
            return Err("Kết quả tách đoạn quá lớn".into());
        }
        let mut pieces: Vec<ParagraphPieces> = (0..lines.len())
            .map(|_| ParagraphPieces::default())
            .collect();
        pieces[0] = prefix;
        for (i, line) in lines.iter().enumerate() {
            if !line.is_empty() {
                pieces[i].push(
                    &cloned_run_xml(&base.original, template, line)?,
                    line.to_string(),
                    template.style,
                );
            }
        }
        let last = pieces.last_mut().unwrap();
        last.xml.push_str(&suffix.xml);
        last.runs.extend(suffix.runs);
        last.xml.push_str(tail);
        if soft {
            // Keep writable text nodes on both sides, including a new empty
            // start/end line. Existing untouched physical runs remain exact.
            let mut after = pieces.pop().ok_or("Thiếu mảnh sau ngắt dòng")?;
            let before = pieces.first_mut().ok_or("Thiếu mảnh trước ngắt dòng")?;
            if before.runs.last().is_none_or(|(t, _)| t == "\n") {
                before.push(
                    &cloned_run_xml(&base.original, template, "")?,
                    String::new(),
                    template.style,
                );
            }
            if after.runs.first().is_none_or(|(t, _)| t == "\n") {
                after
                    .xml
                    .insert_str(0, &cloned_run_xml(&base.original, template, "")?);
                after.runs.insert(0, (String::new(), template.style));
            }
            before.push(
                &cloned_break_xml(&base.original, template)?,
                "\n".into(),
                template.style,
            );
            before.xml.push_str(&after.xml);
            before.runs.append(&mut after.runs);
        }
        let mut replacement = String::new();
        for (i, piece) in pieces.iter_mut().enumerate() {
            if piece.runs.is_empty() {
                piece.push(
                    &cloned_run_xml(&base.original, template, "")?,
                    String::new(),
                    template.style,
                );
            }
            let opener = if i == 0 {
                &base.original[a.range.start..a.opening_end]
            } else {
                &a.new_opening
            };
            replacement.push_str(opener);
            replacement.push_str(prolog);
            replacement.push_str(&piece.xml);
            replacement.push_str(&base.original[a.close..a.range.end]);
        }
        let chars = plain.chars().collect::<Vec<_>>();
        let expected = chars[..range.start].iter().collect::<String>()
            + &normalized
            + &chars[range.end..].iter().collect::<String>();
        let actual = pieces
            .iter()
            .map(|p| p.runs.iter().map(|(t, _)| t.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        if actual != expected {
            return Err("Nội dung thay thế không khớp vùng chọn".into());
        }
        let mut xml = base.original.clone();
        xml.replace_range(a.range.clone(), &replacement);
        if xml.len() > SPLIT_PART_LIMIT {
            return Err("Kết quả tách đoạn quá lớn".into());
        }
        let mut next = parse_part(old.name.clone(), old.kind, xml)?;
        let extra = if soft { 0 } else { lines.len() - 1 };
        let mut tables = base.tables.clone();
        let mut occurrences = 0;
        for t in &mut tables {
            for row in &mut t.rows {
                for c in &mut row.cells {
                    let mut new = vec![];
                    for &i in &c.paragraphs {
                        if i == paragraph {
                            occurrences += 1;
                            new.extend(i..=i + extra);
                        } else {
                            new.push(if i > paragraph { i + extra } else { i });
                        }
                    }
                    c.paragraphs = new;
                }
            }
        }
        let mut sections = base.sections.clone();
        for sec in &mut sections {
            if let Some(i) = sec.end_paragraph.as_mut() {
                if *i > paragraph {
                    *i += extra;
                }
            }
        }
        if occurrences != usize::from(!p.location.is_empty())
            || next.tables != tables
            || next.sections != sections
            || next.paragraphs.len() != base.paragraphs.len() + extra
        {
            return Err("Cấu trúc bảng/section sau tách không khớp".into());
        }
        for (i, before) in base.paragraphs.iter().enumerate() {
            if i == paragraph {
                for (j, piece) in pieces.iter().enumerate() {
                    let after = &next.paragraphs[i + j];
                    if !same_paragraph_structure(before, after)
                        || !after.editable()
                        || after.runs.len() != piece.runs.len()
                        || !after.runs.iter().zip(&piece.runs).all(|(r, (t, s))| {
                            r.text == *t && r.style == *s && r.soft_break == (t == "\n")
                        })
                    {
                        return Err("Nội dung/định dạng đoạn tách không khớp".into());
                    }
                }
            } else {
                let after = &next.paragraphs[if i > paragraph { i + extra } else { i }];
                if !same_paragraph_structure(before, after) || !same_runs(before, after) {
                    return Err("Đoạn khác bị thay đổi".into());
                }
            }
        }
        if next.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word sau tách quá lớn để hoàn tác".into());
        }
        next.title = old.title.clone();
        next.baseline_modified = true;
        let other = Box::new(std::mem::replace(&mut self.parts[part], next));
        Self::push_history(&mut self.undo, History::Part { index: part, other });
        self.redo.clear();
        self.table_delete = None;
        self.format_target = None;
        self.search_hit = None;
        Ok(extra)
    }
    // Remove precisely one direct text-wrapping break selected by caret.
    // Mixed w:t/w:br runs keep their original envelope and all other leaves.
    pub fn remove_soft_break(
        &mut self,
        part: usize,
        paragraph: usize,
        position: usize,
    ) -> Result<usize> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let old = self.parts.get(part).ok_or("Không còn phần Word")?;
        if old.original.len() > SPLIT_PART_LIMIT || old.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let source = old.patched(false)?.unwrap_or_else(|| old.original.clone());
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let base = parse_part(old.name.clone(), old.kind, source)?;
        if !same_part_content(old, &base) {
            return Err("Dữ liệu trước xóa không khớp".into());
        }
        let p = base.paragraphs.get(paragraph).ok_or("Không còn đoạn")?;
        if !p.continuous_editable() {
            return Err("Đoạn chỉ đọc".into());
        }
        let mut offset = 0;
        let index = p
            .runs
            .iter()
            .position(|r| {
                let found = r.soft_break && offset == position;
                offset += r.text.chars().count();
                found
            })
            .ok_or("Không có ngắt dòng mềm tại vị trí chọn")?;
        let run = &p.runs[index];
        let mut xml = base.original.clone();
        let mut expected = p
            .runs
            .iter()
            .map(|r| (r.text.clone(), r.style, r.soft_break))
            .collect::<Vec<_>>();
        // A standalone simple run may be removed entirely. If it is the
        // only node, transform it into an empty writable w:t instead.
        if let Some(anchor) = run.style_anchor.as_ref().filter(|a| a.split_safe) {
            let replacement = if p.runs.len() == 1 {
                cloned_run_xml(&base.original, run, "")?
            } else {
                String::new()
            };
            xml.replace_range(anchor.run_range.clone(), &replacement);
            if p.runs.len() == 1 {
                expected[index] = (String::new(), run.style, false);
            } else {
                expected.remove(index);
            }
        } else {
            // Inline break leaf was validated by parser; keep the entire
            // physical run and every other child. Unknown attributes lock
            // paragraph, so no unsafe break reaches here.
            xml.replace_range(run.tag.clone(), "");
            expected.remove(index);
            if expected.is_empty() {
                return Err("Không còn mảnh chữ an toàn".into());
            }
        }
        use unicode_segmentation::UnicodeSegmentation;
        let joined = expected
            .iter()
            .map(|(t, _, _)| t.as_str())
            .collect::<String>();
        if position != 0
            && !joined
                .graphemes(true)
                .scan(0usize, |n, g| {
                    *n += g.chars().count();
                    Some(*n)
                })
                .any(|n| n == position)
        {
            return Err("Không xóa qua ranh giới cụm Unicode".into());
        }
        let mut next = parse_part(old.name.clone(), old.kind, xml)?;
        if next.tables != base.tables
            || next.sections != base.sections
            || next.paragraphs.len() != base.paragraphs.len()
        {
            return Err("Cấu trúc Word thay đổi".into());
        }
        for (i, (a, b)) in base.paragraphs.iter().zip(&next.paragraphs).enumerate() {
            if !same_paragraph_structure(a, b)
                || if i == paragraph {
                    !b.editable()
                        || b.runs.len() != expected.len()
                        || !b.runs.iter().zip(&expected).all(|(r, (t, s, br))| {
                            r.text == *t && r.style == *s && r.soft_break == *br
                        })
                } else {
                    !same_runs(a, b)
                }
            {
                return Err("Nội dung sau xóa ngắt dòng không khớp".into());
            }
        }
        if next.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word quá lớn để hoàn tác".into());
        }
        next.title = old.title.clone();
        next.baseline_modified = true;
        let other = Box::new(std::mem::replace(&mut self.parts[part], next));
        Self::push_history(&mut self.undo, History::Part { index: part, other });
        self.redo.clear();
        self.table_delete = None;
        self.format_target = None;
        self.search_hit = None;
        Ok(position)
    }
    // Delete one real paragraph separator without rewriting either set of runs.
    // Reject incompatible paragraph properties, identity-bearing second tags,
    // different scopes and non-whitespace XML between the siblings.
    pub fn join_paragraphs(&mut self, part: usize, first: usize) -> Result<usize> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let old = self.parts.get(part).ok_or("Không còn phần Word")?;
        if old.original.len() > SPLIT_PART_LIMIT || old.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word quá lớn để ghép đoạn".into());
        }
        let source = old.patched(false)?.unwrap_or_else(|| old.original.clone());
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let base = parse_part(old.name.clone(), old.kind, source)?;
        if !same_part_content(old, &base) {
            return Err("Nội dung trước ghép đoạn không khớp".into());
        }
        let second = first.checked_add(1).ok_or("Không có đoạn kế tiếp")?;
        let a = base.paragraphs.get(first).ok_or("Không còn đoạn")?;
        let b = base.paragraphs.get(second).ok_or("Không có đoạn kế tiếp")?;
        let x = &a.split_anchor;
        let y = &b.split_anchor;
        if !same_paragraph_structure(a, b)
            || x.new_opening != y.new_opening
            || y.has_identity
            || a.align_anchor.ns != b.align_anchor.ns
            || base
                .sections
                .iter()
                .any(|s| matches!(s.end_paragraph, Some(i) if i == first || i == second))
        {
            return Err(
                "Hai đoạn khác thuộc tính, định danh, ô bảng hoặc section; giữ nguyên".into(),
            );
        }
        let xml = &base.original;
        let validate = |p: &Paragraph| -> Result<usize> {
            let q = &p.split_anchor;
            let start = q.ppr_end.unwrap_or(q.opening_end);
            if !p.continuous_editable()
                || !q.safe
                || p.align_anchor.blocked
                || p.align_anchor.spacing_blocked
                || !(q.range.start < q.opening_end
                    && q.opening_end <= start
                    && start <= q.close
                    && q.close < q.range.end)
            {
                return Err("Đoạn phức tạp; chưa thể ghép an toàn".into());
            }
            if let Some(pr) = &p.align_anchor.ppr {
                if pr.opening.start < q.opening_end
                    || pr.opening.end > start
                    || !xml[q.opening_end..pr.opening.start].trim().is_empty()
                {
                    return Err("Cấu trúc pPr không hỗ trợ".into());
                }
            }
            let mut pos = start;
            for r in &p.runs {
                let s = r
                    .style_anchor
                    .as_ref()
                    .filter(|s| s.split_safe && s.ns == p.align_anchor.ns)
                    .ok_or("Run phức tạp; giữ nguyên")?;
                if s.run_range.start < pos
                    || s.run_range.end > q.close
                    || !xml[pos..s.run_range.start].trim().is_empty()
                    || (r.space.as_deref() != Some("preserve")
                        && (r.text.starts_with(' ') || r.text.ends_with(' ')))
                {
                    return Err("Cấu trúc run hoặc khoảng trắng không hỗ trợ".into());
                }
                pos = s.run_range.end;
            }
            if !xml[pos..q.close].trim().is_empty() {
                return Err("Đoạn còn cấu trúc chưa hỗ trợ".into());
            }
            Ok(start)
        };
        let start_a = validate(a)?;
        let start_b = validate(b)?;
        if x.range.end > y.range.start
            || !xml[x.range.end..y.range.start].trim().is_empty()
            || xml[x.opening_end..start_a] != xml[y.opening_end..start_b]
        {
            return Err("Đoạn không liền nhau hoặc khác thuộc tính đoạn; giữ nguyên".into());
        }
        let left = a.plain();
        let right = b.plain();
        let caret = left.chars().count();
        let joined = left.clone() + &right;
        if joined.len() > PARAGRAPH_LIMIT || a.runs.len() + b.runs.len() > 127 {
            return Err("Đoạn ghép quá lớn".into());
        }
        use unicode_segmentation::UnicodeSegmentation;
        if caret != 0
            && caret != joined.chars().count()
            && !joined.grapheme_indices(true).any(|(i, _)| i == left.len())
        {
            return Err("Không ghép qua ranh giới cụm ký tự Unicode".into());
        }
        let mut source = xml.clone();
        // Keep first opening, pPr and all run bytes. Retain the original
        // inter-paragraph whitespace outside the new closing tag.
        source.replace_range(
            x.close..y.range.end,
            &(xml[start_b..y.close].to_owned()
                + &xml[x.close..x.range.end]
                + &xml[x.range.end..y.range.start]),
        );
        let mut next = parse_part(old.name.clone(), old.kind, source)?;
        let mut tables = base.tables.clone();
        let mut count_a = 0;
        let mut count_b = 0;
        for t in &mut tables {
            for row in &mut t.rows {
                for cell in &mut row.cells {
                    let has_a = cell.paragraphs.contains(&first);
                    let has_b = cell.paragraphs.contains(&second);
                    if has_a != has_b {
                        return Err("Không ghép qua ranh giới ô bảng".into());
                    }
                    count_a += usize::from(has_a);
                    count_b += usize::from(has_b);
                    cell.paragraphs.retain(|i| *i != second);
                    for i in &mut cell.paragraphs {
                        if *i > second {
                            *i -= 1;
                        }
                    }
                }
            }
        }
        let mut sections = base.sections.clone();
        for sec in &mut sections {
            if let Some(i) = &mut sec.end_paragraph {
                if *i > second {
                    *i -= 1;
                }
            }
        }
        if count_a != usize::from(!a.location.is_empty())
            || count_a != count_b
            || next.tables != tables
            || next.sections != sections
            || next.paragraphs.len() + 1 != base.paragraphs.len()
        {
            return Err("Cấu trúc bảng/section sau ghép không khớp".into());
        }
        for (i, after) in next.paragraphs.iter().enumerate() {
            if i == first {
                if !same_paragraph_structure(a, after)
                    || !after.editable()
                    || after.runs.len() != a.runs.len() + b.runs.len()
                    || !after
                        .runs
                        .iter()
                        .zip(a.runs.iter().chain(&b.runs))
                        .all(|(r, old)| r.text == old.text && r.style == old.style)
                    || after.plain() != joined
                {
                    return Err("Nội dung/định dạng đoạn ghép không khớp".into());
                }
            } else {
                let before = &base.paragraphs[if i > first { i + 1 } else { i }];
                if !same_paragraph_structure(before, after) || !same_runs(before, after) {
                    return Err("Đoạn khác bị thay đổi".into());
                }
            }
        }
        if next.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word sau ghép quá lớn để hoàn tác".into());
        }
        next.title = old.title.clone();
        next.baseline_modified = true;
        let other = Box::new(std::mem::replace(&mut self.parts[part], next));
        Self::push_history(&mut self.undo, History::Part { index: part, other });
        self.redo.clear();
        self.table_delete = None;
        self.format_target = None;
        self.search_hit = None;
        Ok(caret)
    }
    pub fn can_align(&self, part: usize, paragraph: usize) -> Result<()> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let part = self.parts.get(part).ok_or("Không còn phần Word")?;
        let p = part.paragraphs.get(paragraph).ok_or("Không còn đoạn")?;
        if !p.continuous_editable()
            || p.align_anchor.blocked
            || part.original.len() > SPLIT_PART_LIMIT
        {
            return Err("Đoạn phức tạp hoặc phần quá lớn; không đổi căn đoạn".into());
        }
        Ok(())
    }
    pub fn align_paragraph(
        &mut self,
        part: usize,
        paragraph: usize,
        align: crate::composer::Align,
    ) -> Result<bool> {
        self.can_align(part, paragraph)?;
        if self.parts[part].paragraphs[paragraph].alignment == Some(align) {
            return Ok(false);
        }
        self.patch_paragraph(
            part,
            paragraph,
            |p, source| p.align_anchor.patch(source, align),
            |p| p.alignment = Some(align),
        )
    }
    pub fn can_space(&self, part: usize, paragraph: usize, edit: SpacingEdit) -> Result<()> {
        self.can_align(part, paragraph)?;
        let p = &self.parts[part].paragraphs[paragraph];
        if !edit.supported()
            || p.align_anchor.spacing_blocked
            || p.spacing.as_ref().is_some_and(|s| !s.allows(edit))
        {
            return Err(
                "Giãn đoạn không hỗ trợ hoặc phụ thuộc khoảng cách tự động; giữ nguyên".into(),
            );
        }
        Ok(())
    }
    pub fn space_paragraph(
        &mut self,
        part: usize,
        paragraph: usize,
        edit: SpacingEdit,
    ) -> Result<bool> {
        self.can_space(part, paragraph, edit)?;
        let fields = edit.fields();
        if self.parts[part].paragraphs[paragraph]
            .spacing
            .as_ref()
            .is_some_and(|s| fields.iter().all(|(i, v)| s.values[*i].as_ref() == Some(v)))
        {
            return Ok(false);
        }
        self.patch_paragraph(
            part,
            paragraph,
            |p, source| p.align_anchor.patch_spacing(source, edit),
            |p| {
                let s = p.spacing.get_or_insert_with(Default::default);
                for (i, value) in fields {
                    s.values[i] = Some(value);
                }
            },
        )
    }
    fn patch_paragraph(
        &mut self,
        part: usize,
        paragraph: usize,
        patch: impl FnOnce(&Paragraph, &str) -> Result<(Range<usize>, String)>,
        expected: impl FnOnce(&mut Paragraph),
    ) -> Result<bool> {
        let old = &self.parts[part];
        if old.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Phần Word quá lớn để hoàn tác".into());
        }
        let source = old.patched(false)?.unwrap_or_else(|| old.original.clone());
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word quá lớn".into());
        }
        let mut base = parse_part(old.name.clone(), old.kind, source)?;
        if !same_part_content(old, &base) {
            return Err("Nội dung trước định dạng đoạn không khớp".into());
        }
        let (range, value) = patch(&base.paragraphs[paragraph], &base.original)?;
        let mut source = base.original.clone();
        if source.get(range.clone()).is_none() {
            return Err("Vùng XML đoạn không hợp lệ".into());
        }
        source.replace_range(range, &value);
        if source.len() > SPLIT_PART_LIMIT {
            return Err("Phần Word sau sửa quá lớn".into());
        }
        let mut next = parse_part(old.name.clone(), old.kind, source)?;
        expected(&mut base.paragraphs[paragraph]);
        if !same_part_content(&base, &next) || next.snapshot_size() > SNAPSHOT_LIMIT {
            return Err("Nội dung sau định dạng đoạn không khớp".into());
        }
        next.title = old.title.clone();
        next.baseline_modified = true;
        let other = Box::new(std::mem::replace(&mut self.parts[part], next));
        Self::push_history(&mut self.undo, History::Part { index: part, other });
        self.redo.clear();
        self.table_delete = None;
        Ok(true)
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        self.table_delete = None;
        let Some(mut edits) = self.undo.pop() else {
            return false;
        };
        self.apply_history(&mut edits, false);
        self.format_target = None;
        self.clear_body_range();
        Self::push_history(&mut self.redo, edits);
        true
    }
    pub fn redo(&mut self) -> bool {
        self.table_delete = None;
        let Some(mut edits) = self.redo.pop() else {
            return false;
        };
        self.apply_history(&mut edits, true);
        self.format_target = None;
        self.clear_body_range();
        Self::push_history(&mut self.undo, edits);
        true
    }
    pub fn find_next(&mut self) -> bool {
        if self.query.is_empty() {
            self.search_hit = None;
            return false;
        }
        let found = self
            .parts
            .iter()
            .enumerate()
            .flat_map(|(i, p)| {
                p.paragraphs
                    .iter()
                    .enumerate()
                    .filter_map(move |(j, p)| Some((i, j, p)))
            })
            .filter(|(_, _, p)| p.plain().contains(&self.query))
            .map(|(i, j, _)| (i, j))
            .collect::<Vec<_>>();
        let Some(hit) = found
            .iter()
            .copied()
            .find(|h| self.search_hit.is_none_or(|last| *h > last))
            .or_else(|| found.first().copied())
        else {
            self.search_hit = None;
            return false;
        };
        self.search_hit = Some(hit);
        self.reveal_search = true;
        if hit.0 != 0 || self.parts[hit.0].paragraphs[hit.1].embedded {
            self.show_paper = false;
        }
        self.part_index = hit.0;
        self.page = hit.1 / 30;
        self.table_view = None;
        true
    }
    // Literal replacement within each independent editable run only. Never
    // crosses a formatting, cell, paragraph, or protected structure boundary.
    pub fn replace_safe(&mut self) -> Result<usize> {
        if self.query.is_empty() {
            return Ok(0);
        }
        let mut changes = vec![];
        let mut count = 0usize;
        let mut bytes = 0usize;
        for (i, part) in self.parts.iter().enumerate() {
            for (j, p) in part.paragraphs.iter().enumerate() {
                if !p.editable() {
                    continue;
                }
                for (k, r) in p.runs.iter().enumerate() {
                    if r.soft_break {
                        continue;
                    }
                    let n = r.text.matches(&self.query).count();
                    if n == 0 {
                        continue;
                    }
                    let predicted = r
                        .text
                        .len()
                        .saturating_sub(n.saturating_mul(self.query.len()))
                        .saturating_add(n.saturating_mul(self.replacement.len()));
                    if predicted > LIMIT {
                        return Err("Kết quả thay thế quá lớn".into());
                    }
                    if let Some(change) = self.prepare_change(
                        i,
                        j,
                        k,
                        r.text.replace(&self.query, &self.replacement),
                    )? {
                        bytes += change.size();
                        if bytes > 16 * 1024 * 1024 {
                            return Err("Quá nhiều thay đổi, hãy chia nhỏ thao tác".into());
                        }
                        changes.push(change);
                        count += n;
                    }
                }
            }
        }
        if !changes.is_empty() {
            self.apply_changes(&changes, true);
            Self::push_history(&mut self.undo, History::Runs(changes));
            self.redo.clear();
            self.table_delete = None;
        }
        Ok(count)
    }
    // Called only on the reopened, verified current DOCX snapshot for PDF.
    pub fn print_story_xml(&self, part: usize) -> Result<&str> {
        self.parts
            .get(part)
            .map(|p| p.original.as_str())
            .ok_or("Thiếu phần Word".into())
    }
    pub fn print_aux_xml(&self, leaf: &str, fallback: &str) -> Result<Option<String>> {
        let mut zip = ZipArchive::new(Cursor::new(&self.bytes)).map_err(err)?;
        let names = zip
            .file_names()
            .map(|n| n.map(|s| s.into_owned()))
            .collect::<std::result::Result<HashSet<_>, _>>()
            .map_err(err)?;
        let relationship = if names.contains(REL) {
            Some(xml(&mut zip, REL)?)
        } else {
            None
        };
        styles::relationship_part(relationship.as_deref(), leaf, &names, fallback)?
            .map(|p| xml(&mut zip, &p))
            .transpose()
    }
    pub fn has_complex_embedded_content(&self) -> bool {
        self.parts.iter().any(|part| {
            part.paragraphs
                .iter()
                .any(|p| p.embedded || p.has_picture || p.has_equation)
        })
    }
    pub fn body_text(&self) -> String {
        self.parts[0]
            .paragraphs
            .iter()
            .filter(|p| !p.embedded)
            .map(Paragraph::plain)
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn save(&self, out: &mut File) -> Result<()> {
        let mut changes = HashMap::new();
        let mut combined = 0usize;
        for part in &self.parts {
            if let Some(patched) = part.patched(self.locked_reason.is_some())? {
                // Reparse each changed XML part before writing. The editor
                // never serializes a parsed document tree.
                let checked = parse_part(part.name.clone(), part.kind, patched.clone())?;
                if checked.tables != part.tables || checked.sections != part.sections {
                    return Err("Cấu trúc bảng hoặc phần Word thay đổi không mong muốn".into());
                }
                if checked.paragraphs.len() != part.paragraphs.len() {
                    return Err("Số đoạn Word thay đổi không mong muốn".into());
                }
                for (after, before) in checked.paragraphs.iter().zip(&part.paragraphs) {
                    if after.embedded != before.embedded
                        || after.location != before.location
                        || after.alignment != before.alignment
                        || after.spacing != before.spacing
                        || after.contextual_spacing != before.contextual_spacing
                        || after.has_page_break != before.has_page_break
                        || after.page_break_before != before.page_break_before
                        || after.has_picture != before.has_picture
                        || after.has_equation != before.has_equation
                        || after.equation_tokens != before.equation_tokens
                        || after.runs.len() != before.runs.len()
                        || after.runs.iter().zip(&before.runs).any(|(a, b)| {
                            a.text != b.text
                                || a.style != b.style
                                || a.soft_break != b.soft_break
                                || a.page_field != b.page_field
                        })
                    {
                        return Err("Nội dung Word sau ghi không khớp".into());
                    }
                }
                combined += patched.len();
                changes.insert(part.name.clone(), patched);
            } else {
                combined += part.original.len();
            }
            if combined > LIMIT * 2 {
                return Err("Tổng XML Word sau sửa vượt 64 MiB".into());
            }
        }
        if changes.is_empty() {
            out.write_all(&self.bytes).map_err(err)?;
            return Ok(());
        }
        let mut source = ZipArchive::new(Cursor::new(&self.bytes)).map_err(err)?;
        let mut writer = ZipWriter::new(&mut *out);
        writer
            .set_raw_comment(source.comment().into())
            .map_err(err)?;
        for i in 0..source.len() {
            let f = source.by_index(i).map_err(err)?;
            let name = f.name().map_err(err)?.into_owned();
            if let Some(s) = changes.get(&name) {
                let mut options = f.options().into_full_options();
                if !f.comment().is_empty() {
                    options = options.with_file_comment(f.comment());
                }
                writer.start_file(&name, options).map_err(err)?;
                writer.write_all(s.as_bytes()).map_err(err)?;
            } else {
                writer.raw_copy_file(f).map_err(err)?;
            }
        }
        writer.finish().map_err(err)?;
        // Verify the resulting ZIP before the caller renames the temporary
        // file. Every unchanged member is compared byte for byte.
        if out.metadata().map_err(err)?.len() > 64 * 1024 * 1024 {
            return Err("Tệp DOCX sau sửa vượt giới hạn 64 MiB".into());
        }
        out.rewind().map_err(err)?;
        let mut saved = ZipArchive::new(&mut *out).map_err(err)?;
        if saved
            .decompressed_size()
            .is_none_or(|n| n > 256 * 1024 * 1024)
        {
            return Err("DOCX sau sửa vượt giới hạn giải nén".into());
        }
        if saved.comment() != source.comment() {
            return Err("Ghi chú ZIP bị thay đổi".into());
        }
        if saved.len() != source.len() {
            return Err("Số phần ZIP Word thay đổi".into());
        }
        let mut left = vec![0u8; 65536];
        let mut right = vec![0u8; 65536];
        for i in 0..source.len() {
            let mut a = source.by_index(i).map_err(err)?;
            let mut b = saved.by_index(i).map_err(err)?;
            let an = a.name().map_err(err)?.into_owned();
            if b.name().map_err(err)?.as_ref() != an {
                return Err("Thứ tự/tên phần ZIP Word thay đổi".into());
            }
            if let Some(expected) = changes.get(&an) {
                let mut actual = Vec::new();
                b.take(LIMIT as u64 + 1)
                    .read_to_end(&mut actual)
                    .map_err(err)?;
                if actual != expected.as_bytes() {
                    return Err(format!("Phần Word ghi sai: {an}"));
                }
            } else {
                if a.size() != b.size() {
                    return Err(format!("Phần Word bị thay đổi kích thước: {an}"));
                }
                let mut remaining = a.size();
                while remaining > 0 {
                    let n = remaining.min(left.len() as u64) as usize;
                    a.read_exact(&mut left[..n]).map_err(err)?;
                    b.read_exact(&mut right[..n]).map_err(err)?;
                    if left[..n] != right[..n] {
                        return Err(format!("Phần Word bị thay đổi: {an}"));
                    }
                    remaining -= n as u64;
                }
                if a.read(&mut left[..1]).map_err(err)? != 0
                    || b.read(&mut right[..1]).map_err(err)? != 0
                {
                    return Err("Phần ZIP Word dài hơn dự kiến".into());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    const DOC: &str = r#"<q:document xmlns:q="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><q:body>
<q:p><q:r><q:rPr><q:b/></q:rPr><q:t>Tiêu đề</q:t></q:r><q:r><q:rPr><q:i/></q:rPr><q:t xml:space="preserve"> Việt Nam</q:t></q:r></q:p>
<q:tbl><q:tblPr><q:tblW q:w="6000" q:type="dxa"/></q:tblPr><q:tblGrid><q:gridCol q:w="3000"/><q:gridCol q:w="3000"/></q:tblGrid>
<q:tr><q:tc><q:tcPr><q:gridSpan q:val="2"/><q:vMerge q:val="restart"/></q:tcPr><q:p><q:r><q:t>Ô gộp</q:t></q:r></q:p>
<q:tbl><q:tr><q:tc><q:p><q:r><q:t>Ô lồng</q:t></q:r></q:p></q:tc></q:tr></q:tbl><q:p/></q:tc></q:tr></q:tbl>
<q:p><q:r><q:t>Hình ảnh</q:t><q:drawing><q:object/></q:drawing></q:r><m:oMath><m:r><m:t>x²</m:t></m:r></m:oMath></q:p>
<q:p><q:r><q:fldChar q:fldCharType="begin"/></q:r><q:r><q:instrText> PAGE </q:instrText></q:r></q:p>
<q:p><q:r><q:t>Không sửa trường</q:t></q:r></q:p>
<q:p><q:r><q:fldChar q:fldCharType="end"/></q:r></q:p>
<q:sdt><q:sdtContent><q:p><q:r><q:t>Biểu mẫu</q:t></q:r></q:p></q:sdtContent></q:sdt>
<q:p><q:r><q:tab/><q:t>Có tab</q:t></q:r></q:p>
<q:p><q:r><q:t xml:space="default">Căn mặc định</q:t></q:r></q:p>
<q:p><q:pPr><q:sectPr><q:headerReference q:type="default" r:id="rH"/><q:footerReference q:type="default" r:id="rF"/><q:pgSz q:w="11906" q:h="16838"/></q:sectPr></q:pPr><q:r><q:t>Cuối phần</q:t></q:r></q:p>
<q:sectPr><q:headerReference q:type="default" r:id="rH"/><q:footerReference q:type="default" r:id="rF"/><q:pgMar q:top="1440" q:bottom="1440"/></q:sectPr></q:body></q:document>"#;
    const REL_XML: &str = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rH" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="headerCustom.xml"/><Relationship Id="rF" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="/word/footer2.xml"/><Relationship Id="rFake" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="https://example.invalid/" TargetMode="External"/></Relationships>"#;
    const HEADER: &str = r#"<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Đầu trang</w:t></w:r></w:p></w:hdr>"#;
    const FOOTER: &str = r#"<w:ftr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Chân trang</w:t></w:r></w:p><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:ftr>"#;
    fn fixture(body: &str, extra: Option<(&str, &str)>) -> Vec<u8> {
        let mut z = ZipWriter::new(Cursor::new(Vec::new()));
        z.set_comment("Mẫu ZIP tiếng Việt").unwrap();
        for (name, data) in [
            (MAIN, body),
            (REL, REL_XML),
            ("word/headerCustom.xml", HEADER),
            ("word/footer2.xml", FOOTER),
            ("word/media/image1.bin", "\u{00ff}image bytes"),
            ("word/styles.xml", "<styles/>"),
            ("word/numbering.xml", "<numbering/>"),
            ("[Content_Types].xml", "<Types/>"),
            ("customXml/item1.xml", "<item>giữ nguyên</item>"),
        ]
        .into_iter()
        .chain(extra)
        {
            z.start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
            z.write_all(data.as_bytes()).unwrap();
        }
        z.finish().unwrap().into_inner()
    }
    fn save(w: &WordDoc) -> Result<Vec<u8>> {
        let mut f = tempfile::tempfile().unwrap();
        w.save(&mut f)?;
        f.rewind().unwrap();
        let mut bytes = vec![];
        f.read_to_end(&mut bytes).unwrap();
        Ok(bytes)
    }
    fn member(bytes: &[u8], name: &str) -> String {
        xml(&mut ZipArchive::new(Cursor::new(bytes)).unwrap(), name).unwrap()
    }
    fn find_mut<'a>(part: &'a mut Part, text: &str) -> &'a mut Paragraph {
        part.paragraphs
            .iter_mut()
            .find(|p| p.plain() == text)
            .unwrap()
    }
    #[test]
    fn empty_paragraph_prepare_styles_header_and_exact_history() {
        let bytes = include_bytes!("../tests/data/empty-paragraphs.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert_eq!(save(&w).unwrap(), bytes);
        for idx in [1, 2, 3] {
            assert!(w.can_prepare_empty(0, idx), "idx={idx}");
        }
        assert!(w.prepare_empty_paragraph(0, 1).unwrap());
        let first = save(&w).unwrap();
        assert!(member(&first, MAIN).contains("w14:paraId=\"12345678\""));
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), first);
        assert!(w.prepare_empty_paragraph(0, 2).unwrap());
        let p = &w.parts[0].paragraphs[2];
        assert_eq!(p.alignment, Some(crate::composer::Align::Center));
        assert!(p.runs[0].style.bold);
        assert_eq!(p.runs[0].style.color, Some([16, 48, 80]));
        assert!(w.prepare_empty_paragraph(0, 3).unwrap());
        let p = &w.parts[0].paragraphs[3];
        assert!(p.runs[0].style.italic);
        assert_eq!(p.runs[0].style.half_points, Some(28));
        let h = w.parts.iter().position(|p| p.kind == Kind::Header).unwrap();
        assert!(w.prepare_empty_paragraph(h, 0).unwrap());
        assert!(w.edit_run(h, 0, 0, "ĐẦU TRANG MỚI".into()).unwrap());
        let saved = save(&w).unwrap();
        let again = WordDoc::open(saved).unwrap();
        assert_eq!(again.parts[h].paragraphs[0].plain(), "ĐẦU TRANG MỚI");
        assert_eq!(
            again.parts[h].paragraphs[0].alignment,
            Some(crate::composer::Align::Center)
        );
        assert!(w.undo());
        assert!(w.undo());
        assert!(w.undo());
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn empty_paragraphs_in_table_structure_and_merged_continuation() {
        let bytes = include_bytes!("../tests/data/empty-paragraphs.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let original = w.parts[0].tables[0].rows[0].cells[0].paragraphs[0];
        assert!(w.can_prepare_empty(0, original));
        assert!(w.edit_table_row(0, 0, 0, Some(true)).unwrap());
        let inserted = w.parts[0].tables[0].rows[1].cells[0].paragraphs[0];
        assert!(w.can_prepare_empty(0, inserted));
        assert!(w.prepare_empty_paragraph(0, inserted).unwrap());
        assert!(w.edit_run(0, inserted, 0, "Ô mới".into()).unwrap());
        assert!(w.edit_table_row(0, 0, 1, None).is_err());
        assert!(w.undo());
        assert!(w.undo());
        assert!(w.edit_table_row(0, 0, 1, None).unwrap());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&bytes, MAIN));
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.edit_table_column(0, 0, 0, Some(true)).unwrap());
        let new = w.parts[0].tables[0].rows[0].cells[1].paragraphs[0];
        assert!(w.can_prepare_empty(0, new));
        let after = save(&w).unwrap();
        assert_eq!(
            member(&after, MAIN)
                .matches("w14:paraId=\"ABCDEF12\"")
                .count(),
            1
        );
        assert!(w.edit_table_column(0, 0, 1, None).unwrap());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), after);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        let merged = w.parts[0].tables[1].rows[1].cells[0].paragraphs[0];
        assert!(!w.can_prepare_empty(0, merged));
        assert!(w.prepare_empty_paragraph(0, merged).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn empty_paragraph_refuses_field_section_protected_and_namespace() {
        let source = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:q="urn:unknown"><w:body><w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r></w:p><w:p/><w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p><w:p><w:pPr><w:sectPr/></w:pPr></w:p><w:sdt><w:sdtContent><w:p/></w:sdtContent></w:sdt><w:p q:identity="protected"/><w:p><w:pPr xmlns:v="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><v:rPr><v:b/></v:rPr></w:pPr></w:p><w:sectPr/></w:body></w:document>"#;
        let bytes = fixture(source, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        for idx in [1, 3, 4, 5, 6] {
            assert!(w.prepare_empty_paragraph(0, idx).is_err(), "idx={idx}");
        }
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
        let bad = source.replace(
            r#"<w:fldChar w:fldCharType="end"/>"#,
            r#"<w:fldChar w:fldCharType="begin"/>"#,
        );
        let bytes = fixture(&bad, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(!w.can_prepare_empty(0, 1));
        assert!(w.prepare_empty_paragraph(0, 1).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
        // Namespace prefixes are chosen from the actual original element.
        let source = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><p/><sectPr/></body></document>"#;
        let bytes = fixture(source, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.prepare_empty_paragraph(0, 0).unwrap());
        assert!(w.edit_run(0, 0, 0, "Tiếng Việt".into()).unwrap());
        assert!(
            member(&save(&w).unwrap(), MAIN)
                .contains("<p><r><t xml:space=\"preserve\">Tiếng Việt</t></r></p>")
        );
    }
    #[test]
    fn empty_paragraph_gui_body_and_cell_save() {
        use eframe::egui;
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("empty.docx");
        let output = td.path().join("empty-edited.docx");
        let bytes = include_bytes!("../tests/data/empty-paragraphs.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(322, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, id: Id| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx.data(|d| d.get_temp::<Rect>(id)).unwrap().center();
            render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            render(doc, vec![]);
        };
        click(
            &mut doc,
            Id::new(("word-empty-button", 322u64, 0usize, 1usize, false)),
        );
        assert!(ctx.memory(|m| m.has_focus(Id::new((
            "word-paragraph",
            322u64,
            0usize,
            1usize,
            false
        )))));
        render(&mut doc, vec![Event::Text("Dòng mới".into())]);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[1].plain(),
            "Dòng mới",
            "{}",
            w.tool_notice
        );
        w.table_view = Some(0);
        let idx = w.parts[0].tables[0].rows[0].cells[0].paragraphs[0];
        click(
            &mut doc,
            Id::new(("word-empty-button", 322u64, 0usize, idx, true)),
        );
        assert!(ctx.memory(|m| m.has_focus(Id::new((
            "word-paragraph",
            322u64,
            0usize,
            idx,
            true
        )))));
        render(&mut doc, vec![Event::Text("Ô mới".into())]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[idx].plain(),
            "Ô mới",
            "{}",
            w.tool_notice
        );
        doc.save(&output).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let after = std::fs::read(&output).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        for _ in 0..4 {
            assert!(w.undo());
        }
        assert_eq!(save(w).unwrap(), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(save(w).unwrap(), after);
        if let Ok(dir) = std::env::var("DT_WORD_EMPTY_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("empty-edited.docx"), after).unwrap();
        }
    }
    #[test]
    fn ordinary_column_insert_delete_widths_and_history() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_column(0, 0, 0, None).is_err());
        assert!(w.edit_table_column(0, 1, 0, Some(true)).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
        assert!(w.edit_table_column(0, 0, 0, Some(true)).unwrap());
        assert_eq!(w.parts[0].tables[0].widths, vec![1296, 1296, 3168]);
        let new = w.parts[0].tables[0].rows[0].cells[1].paragraphs[0];
        assert!(w.parts[0].paragraphs[new].plain().is_empty());
        assert!(w.parts[0].paragraphs[new].runs[0].style.bold);
        let new2 = w.parts[0].tables[0].rows[1].cells[1].paragraphs[0];
        assert!(!w.parts[0].paragraphs[new2].runs[0].style.bold);
        let inserted = save(&w).unwrap();
        assert!(w.edit_run(0, new, 0, "Thời gian".into()).unwrap());
        let typed = save(&w).unwrap();
        assert!(w.edit_table_column(0, 0, 1, None).is_err());
        assert_eq!(save(&w).unwrap(), typed);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), inserted);
        assert!(w.edit_table_column(0, 0, 1, None).unwrap());
        assert_eq!(w.parts[0].tables[0].widths, vec![1296, 4464]);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), inserted);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), inserted);
        let reopen = WordDoc::open(inserted).unwrap();
        assert_eq!(reopen.parts[0].tables[0].widths, vec![1296, 1296, 3168]);
        assert!(reopen.body_text().contains("ĐOẠN SAU BẢNG PHẢI GIỮ NGUYÊN"));
    }
    #[test]
    fn ordinary_column_left_last_and_prior_edits() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_run(0, 0, 0, "BẢNG ĐÃ SỬA".into()).unwrap());
        let prior = save(&w).unwrap();
        for (col, after, remove) in [(0, false, 0), (1, true, 2)] {
            assert!(w.edit_table_column(0, 0, col, Some(after)).unwrap());
            let inserted = save(&w).unwrap();
            assert!(w.edit_table_column(0, 0, remove, None).unwrap());
            let recovered = save(&w).unwrap();
            assert_eq!(member(&recovered, MAIN), member(&prior, MAIN));
            assert!(w.undo());
            assert_eq!(save(&w).unwrap(), inserted);
            assert!(w.undo());
            assert_eq!(save(&w).unwrap(), prior);
            assert!(w.can_redo());
            assert!(w.edit_table_column(0, 0, 99, Some(true)).is_err());
            assert_eq!(save(&w).unwrap(), prior);
            assert!(w.can_redo());
        }
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn ordinary_column_variable_paragraphs_ids_and_atomic_refusal() {
        let source = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body><w:p><w:r><w:t>Trước</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="2000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p w14:paraId="12345678"><w:r><w:t>A</w:t></w:r></w:p><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>D</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>E</w:t></w:r></w:p><w:p><w:r><w:t>F</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p><w:r><w:t>Sau</w:t></w:r></w:p><w:sectPr/></w:body></w:document>"#;
        let bytes = fixture(source, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_column(0, 0, 0, Some(false)).unwrap());
        let saved = save(&w).unwrap();
        assert_eq!(
            member(&saved, MAIN)
                .matches("w14:paraId=\"12345678\"")
                .count(),
            1
        );
        let rows = &w.parts[0].tables[0].rows;
        assert_eq!(rows[0].cells[0].paragraphs, vec![1, 2]);
        assert_eq!(rows[0].cells[1].paragraphs, vec![3, 4]);
        assert_eq!(rows[1].cells[0].paragraphs, vec![6]);
        assert_eq!(rows[1].cells[1].paragraphs, vec![7]);
        assert_eq!(w.parts[0].paragraphs.last().unwrap().plain(), "Sau");
        assert!(w.edit_table_column(0, 0, 0, None).unwrap());
        assert_eq!(member(&save(&w).unwrap(), MAIN), source);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), saved);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        // Second row mismatch must fail before any previously staged patch leaks.
        let bad = source.replacen(
            r#"<w:tcW w:w="2000" w:type="dxa"/>"#,
            r#"<w:tcW w:w="2100" w:type="dxa"/>"#,
            1,
        );
        let bytes = fixture(&bad, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_column(0, 0, 0, Some(true)).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
    }
    #[test]
    fn rectangle_merge_split_vertical_preserves_text_and_order() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 1))).unwrap());
        let merged = save(&w).unwrap();
        let t = &w.parts[0].tables[0];
        assert_eq!(t.rows[0].cells[0].vertical.as_deref(), Some("restart"));
        assert_eq!(t.rows[1].cells[0].vertical.as_deref(), Some("continue"));
        let text = |c: &CellLayout| {
            c.paragraphs
                .iter()
                .map(|i| w.parts[0].paragraphs[*i].plain())
                .collect::<Vec<_>>()
        };
        assert_eq!(text(&t.rows[0].cells[0]), ["Đại lượng", "Quãng đường"]);
        assert_eq!(text(&t.rows[0].cells[1]), ["Đơn vị"]);
        assert_eq!(text(&t.rows[1].cells[1]), ["m"]);
        let blank = t.rows[1].cells[0].paragraphs[0];
        assert!(w.parts[0].paragraphs[blank].plain().is_empty());
        assert!(!w.parts[0].paragraphs[blank].editable());
        assert!(w.edit_run(0, blank, 0, "Không nhập".into()).is_err());
        assert!(w.prepare_empty_paragraph(0, blank).is_err());
        assert!(w.edit_table_rectangle(0, 0, 1, 0, None).is_err());
        assert!(w.edit_table_horizontal(0, 0, 0, 0, true).is_err());
        assert!(w.edit_table_row(0, 0, 0, Some(true)).is_err());
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 2))).is_err());
        assert_eq!(save(&w).unwrap(), merged);
        assert!(w.edit_table_rectangle(0, 0, 0, 0, None).unwrap());
        let split = save(&w).unwrap();
        assert!(
            w.parts[0].tables[0]
                .rows
                .iter()
                .flat_map(|r| &r.cells)
                .all(|c| c.vertical.is_none())
        );
        assert!(w.parts[0].paragraphs[blank].editable());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), merged);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), split);
        let mut reopened = WordDoc::open(merged).unwrap();
        assert!(reopened.edit_table_rectangle(0, 0, 0, 0, None).unwrap());
        assert_eq!(
            member(&save(&reopened).unwrap(), MAIN),
            member(&split, MAIN)
        );
    }
    #[test]
    fn rectangle_merge_split_all_cells_ids_and_prior_edit() {
        let source = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut xml = member(&source, MAIN);
        for (needle, id) in [("Đại lượng", "ABCDEF12"), ("Quãng đường", "87654321")] {
            let at = xml.find(needle).unwrap();
            let p = xml[..at].rfind("<w:p>").unwrap();
            xml.replace_range(p..p + 5, &format!("<w:p w14:paraId=\"{id}\">"));
        }
        let bytes = fixture(&xml, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        w.edit_run(0, 0, 0, "Tiêu đề mới".into()).unwrap();
        let prior = save(&w).unwrap();
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 2))).unwrap());
        let merged = save(&w).unwrap();
        let t = &w.parts[0].tables[0];
        assert_eq!(t.rows[0].cells.len(), 1);
        assert_eq!(t.rows[1].cells.len(), 1);
        assert_eq!(t.rows[0].cells[0].span, 2);
        assert_eq!(t.rows[1].cells[0].span, 2);
        assert_eq!(
            t.rows[0].cells[0]
                .paragraphs
                .iter()
                .map(|i| w.parts[0].paragraphs[*i].plain())
                .collect::<Vec<_>>(),
            ["Đại lượng", "Đơn vị", "Quãng đường", "m"]
        );
        assert!(w.edit_table_rectangle(0, 0, 0, 0, None).unwrap());
        let split = save(&w).unwrap();
        let t = &w.parts[0].tables[0];
        assert!(t.rows.iter().all(|r| r.cells.len() == 2));
        for c in [
            &t.rows[0].cells[1],
            &t.rows[1].cells[0],
            &t.rows[1].cells[1],
        ] {
            assert!(
                c.paragraphs
                    .iter()
                    .all(|i| w.parts[0].paragraphs[*i].plain().is_empty())
            );
        }
        for id in ["ABCDEF12", "87654321"] {
            assert_eq!(member(&split, MAIN).matches(id).count(), 1);
        }
        assert_eq!(w.parts[0].paragraphs[0].plain(), "Tiêu đề mới");
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), merged);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), prior);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn rectangle_merge_split_existing_continuation_and_refusals() {
        let source = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let xml = member(&source, MAIN);
        let tcw = "<w:tcW w:type=\"dxa\" w:w=\"2592\"/>";
        let at = xml.find(tcw).unwrap() + tcw.len();
        let second = xml[at..].find(tcw).unwrap() + at + tcw.len();
        let mut existing = xml.clone();
        existing.insert_str(second, "<w:vMerge/>");
        existing.insert_str(at, "<w:vMerge w:val=\"restart\"/>");
        let bytes = fixture(&existing, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let hidden = w.parts[0].tables[0].rows[1].cells[0].paragraphs[0];
        assert_eq!(w.parts[0].paragraphs[hidden].plain(), "Quãng đường");
        assert!(!w.parts[0].paragraphs[hidden].editable());
        assert!(
            w.edit_run(0, hidden, 0, "Không sửa ô tiếp nối".into())
                .is_err()
        );
        assert!(w.edit_table_rectangle(0, 0, 0, 0, None).unwrap());
        assert_eq!(member(&save(&w).unwrap(), MAIN), xml);
        assert!(w.parts[0].paragraphs[hidden].editable());
        assert_eq!(w.parts[0].paragraphs[hidden].plain(), "Quãng đường");
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        let orphan = existing.replacen("<w:vMerge w:val=\"restart\"/>", "<w:vMerge/>", 1);
        let b = fixture(&orphan, None);
        let mut w = WordDoc::open(b.clone()).unwrap();
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 1))).is_err());
        assert_eq!(save(&w).unwrap(), b);
        for bad in [
            xml.replacen("E9F0F7", "FFFFFF", 1),
            xml.replacen(
                "w:type=\"dxa\" w:w=\"2592\"",
                "w:type=\"dxa\" w:w=\"2500\"",
                1,
            ),
            xml.replacen("w:type=\"fixed\"", "w:type=\"autofit\"", 1),
            xml.replacen(
                "Đại lượng</w:t></w:r>",
                "Đại lượng</w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>",
                1,
            ),
        ] {
            assert_ne!(bad, xml);
            let b = fixture(&bad, None);
            let mut w = WordDoc::open(b.clone()).unwrap();
            assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 2))).is_err());
            assert_eq!(save(&w).unwrap(), b);
            assert!(!w.can_undo());
        }
        let mut w = WordDoc::open(source.clone()).unwrap();
        assert!(w.edit_table_rectangle(0, 1, 0, 0, Some((2, 2))).is_err());
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((1, 2))).is_err());
        assert!(w.edit_table_rectangle(0, 0, 0, 1, Some((2, 2))).is_err());
        assert_eq!(save(&w).unwrap(), source);
    }
    #[test]
    fn rectangle_merge_split_aligned_horizontal_and_strict_namespace() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_horizontal(0, 0, 0, 0, true).unwrap());
        let horizontal = save(&w).unwrap();
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 1))).is_err());
        assert_eq!(save(&w).unwrap(), horizontal);
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 2))).unwrap());
        assert!(w.edit_table_rectangle(0, 0, 0, 0, None).unwrap());
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), horizontal);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        let strict = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><tbl><tblPr><tblLayout q:type="fixed"/></tblPr><tblGrid><gridCol q:w="1440"/></tblGrid><tr><tc><tcPr><tcW q:type="dxa" q:w="1440"/></tcPr><p><r><t>A</t></r></p></tc></tr><tr><tc><tcPr><tcW q:type="dxa" q:w="1440"/></tcPr><p/></tc></tr></tbl><sectPr/></body></document>"#;
        let bytes = fixture(strict, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_rectangle(0, 0, 0, 0, Some((2, 1))).unwrap());
        let xml = member(&save(&w).unwrap(), MAIN);
        assert!(xml.contains("<vMerge q:val=\"restart\"/>"));
        assert!(xml.contains("<vMerge q:val=\"continue\"/>"));
        assert!(w.edit_table_rectangle(0, 0, 0, 0, None).unwrap());
        let blank = w.parts[0].tables[0].rows[1].cells[0].paragraphs[0];
        assert!(w.can_prepare_empty(0, blank));
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn section_geometry_numbering_preserves_exam_package_and_history() {
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert_eq!(w.parts[0].sections.len(), 2);
        let initial = w.parts[0].sections.clone();
        let body = member(&bytes, MAIN);
        assert!(
            w.edit_section(
                1,
                SectionEdit::Paper {
                    width: 16838,
                    height: 11906,
                    landscape: true
                }
            )
            .unwrap()
        );
        assert!(
            w.edit_section(1, SectionEdit::Margins([1000, 1200, 1000, 1200]))
                .unwrap()
        );
        assert!(w.edit_section(1, SectionEdit::PageStart(Some(7))).unwrap());
        let edited = save(&w).unwrap();
        let next = WordDoc::open(edited.clone()).unwrap();
        assert_eq!(next.parts[0].sections[0], initial[0]);
        let s = &next.parts[0].sections[1];
        assert_eq!(s.size, Some((16838, 11906)));
        assert_eq!(s.margins, [Some(1000), Some(1200), Some(1000), Some(1200)]);
        assert_eq!(s.page_start, Some(7));
        assert_eq!(s.references, initial[1].references);
        assert_eq!(s.break_type, initial[1].break_type);
        assert!(s.first_page);
        let plan = crate::word_layout::pages(&next).unwrap();
        let page = plan.iter().find(|p| p.section == 1).unwrap();
        assert_eq!(
            (page.geometry.width, page.geometry.height, page.number),
            (16838, 11906, 7)
        );
        assert!(page.first && page.header.is_some() && page.footer.is_some());
        let source = roxmltree::Document::parse(&body).unwrap();
        let updated = member(&edited, MAIN);
        let result = roxmltree::Document::parse(&updated).unwrap();
        let oldbase = &WordDoc::open(bytes.clone()).unwrap().parts[0];
        let a = section_nodes(&source, oldbase).unwrap()[1].range();
        let b = section_nodes(&result, &next.parts[0]).unwrap()[1].range();
        assert_eq!(&body[..a.start], &updated[..b.start]);
        assert_eq!(&body[a.end..], &updated[b.end..]);
        assert!(w.edit_section(1, SectionEdit::PageStart(None)).unwrap());
        let continuous = save(&w).unwrap();
        let reopened = WordDoc::open(continuous.clone()).unwrap();
        assert_eq!(reopened.parts[0].sections[1].page_start, None);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), edited);
        assert!(w.undo());
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(save(&w).unwrap(), continuous);
    }
    #[test]
    fn section_edit_preserves_prior_edits_and_number_format_strict_namespace() {
        let strict = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><p><pPr><sectPr><type q:val="nextPage"/><pgSz q:w="11906" q:h="16838"/><pgMar q:top="1440" q:right="1440" q:bottom="1440" q:left="1440" q:header="720" q:footer="720" q:gutter="0"/><cols q:space="720"/></sectPr></pPr><r><t>Trang A</t></r></p><p><r><t>Trang B</t></r></p><sectPr><pgSz q:w="11906" q:h="16838"/><pgMar q:top="1440" q:right="1440" q:bottom="1440" q:left="1440"/><pgNumType q:fmt="upperRoman" q:start='3'/><titlePg/></sectPr></body></document>"#;
        let bytes = fixture(strict, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(
            w.edit_paragraph(0, 1, "Trang B đã sửa".into(), None, None)
                .unwrap()
        );
        let dirty = save(&w).unwrap();
        assert!(w.edit_section(0, SectionEdit::PageStart(Some(5))).unwrap());
        let first = save(&w).unwrap();
        let xml = member(&first, MAIN);
        assert!(xml.contains(r#"dtsec0:start="5"/><cols"#));
        assert_eq!(
            w.parts[0].sections[0].break_type.as_deref(),
            Some("nextPage")
        );
        assert!(w.edit_section(1, SectionEdit::PageStart(None)).unwrap());
        let second = save(&w).unwrap();
        let xml = member(&second, MAIN);
        assert!(xml.contains(r#"<pgNumType q:fmt="upperRoman" />"#));
        assert!(
            w.edit_section(
                1,
                SectionEdit::Paper {
                    width: 15840,
                    height: 12240,
                    landscape: true
                }
            )
            .unwrap()
        );
        assert_eq!(
            w.parts[0].sections[1].orientation.as_deref(),
            Some("landscape")
        );
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), second);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), first);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), dirty);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn section_edit_refuses_ambiguous_or_invalid_properties() {
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        for edit in [
            SectionEdit::Paper {
                width: 1000,
                height: 1000,
                landscape: false,
            },
            SectionEdit::Margins([10000, 10000, 10000, 10000]),
            SectionEdit::PageStart(Some(0)),
        ] {
            assert!(w.edit_section(1, edit).is_err());
            assert_eq!(save(&w).unwrap(), bytes);
        }
        assert!(w.edit_section(3, SectionEdit::PageStart(Some(1))).is_err());
        assert!(!w.can_undo());
        for props in [
            r#"<w:pgNumType w:start="2"/><w:pgNumType w:start="3"/>"#,
            r#"<w:sectPrChange w:id="1"><w:sectPr/></w:sectPrChange>"#,
            r#"<w:pgNumType w:start="broken"/>"#,
            r#"<w:pgNumType xmlns:x="urn:other" x:start="3"/>"#,
        ] {
            let xml = format!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>A</w:t></w:r></w:p><w:sectPr>{props}</w:sectPr></w:body></w:document>"#
            );
            let bytes = fixture(&xml, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(
                w.edit_section(0, SectionEdit::PageStart(Some(4))).is_err(),
                "{props}"
            );
            assert_eq!(save(&w).unwrap(), bytes);
        }
    }
    #[test]
    fn section_geometry_gui_save() {
        use eframe::egui;
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("exam.docx");
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(381, &source).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.show_sections = true;
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(Id::new(("word-section-edit-selection", 381u64)), 1usize));
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, label: &str| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx
                .data(|d| d.get_temp::<Rect>(Id::new(("word-section-action", 381u64, label))))
                .unwrap()
                .center();
            render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            render(doc, vec![]);
        };
        click(&mut doc, "landscape");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].sections[1].size,
            Some((16838, 11906)),
            "{}",
            w.tool_notice
        );
        let sec = w.parts[0].sections[1].clone();
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new(("word-section-edit-draft", 381u64, 1usize)),
                (sec, [1.7638889f32, 2.1166666, 1.7638889, 2.1166666], 7u32),
            )
        });
        click(&mut doc, "margins");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].sections[1].margins,
            [Some(1000), Some(1200), Some(1000), Some(1200)],
            "{}",
            w.tool_notice
        );
        let sec = w.parts[0].sections[1].clone();
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new(("word-section-edit-draft", 381u64, 1usize)),
                (sec, [1.7638889f32, 2.1166666, 1.7638889, 2.1166666], 7u32),
            )
        });
        click(&mut doc, "start");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].sections[1].page_start,
            Some(7),
            "{}",
            w.tool_notice
        );
        let path = td.path().join("section-edited.docx");
        doc.save(&path).unwrap();
        let edited = std::fs::read(&path).unwrap();
        click(&mut doc, "continue");
        let path = td.path().join("section-continued.docx");
        doc.save(&path).unwrap();
        let continued = std::fs::read(&path).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].sections[1].page_start, None);
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), edited);
        for _ in 0..3 {
            assert!(w.undo());
        }
        assert_eq!(save(w).unwrap(), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(save(w).unwrap(), continued);
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        if let Ok(dir) = std::env::var("DT_WORD_SECTION_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("section-edited.docx"),
                edited,
            )
            .unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("section-continued.docx"),
                continued,
            )
            .unwrap();
        }
    }
    #[test]
    fn rectangle_merge_split_gui_save() {
        use eframe::egui;
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("table.docx");
        let bytes = include_bytes!("../tests/data/ordinary-table.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(371, &source).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.table_view = Some(0);
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, label: &str| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx
                .data(|d| {
                    d.get_temp::<Rect>(Id::new(("word-table-rectangle-action", 371u64, label)))
                })
                .unwrap()
                .center();
            render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            render(doc, vec![]);
        };
        click(&mut doc, "merge");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].rows[0].cells[0].vertical.as_deref(),
            Some("restart"),
            "{}",
            w.tool_notice
        );
        assert!(doc.dirty);
        let vertical = td.path().join("vertical-merged.docx");
        doc.save(&vertical).unwrap();
        let vertical_bytes = std::fs::read(&vertical).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new(("word-table-rectangle", 371u64, 0usize, 0usize)),
                (2usize, 2usize),
            )
        });
        click(&mut doc, "merge");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].rows[0].cells[0].span, 2,
            "{}",
            w.tool_notice
        );
        let merged = td.path().join("rectangle-merged.docx");
        doc.save(&merged).unwrap();
        let merged_bytes = std::fs::read(&merged).unwrap();
        click(&mut doc, "split");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].rows[1].cells.len(),
            2,
            "{}",
            w.tool_notice
        );
        let split = td.path().join("rectangle-split.docx");
        doc.save(&split).unwrap();
        let split_bytes = std::fs::read(&split).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), merged_bytes);
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), split_bytes);
        let idx = w.parts[0].tables[0].rows[1].cells[1].paragraphs[0];
        render(&mut doc, vec![]);
        let widget = Id::new(("word-paragraph", 371u64, 0usize, idx, true));
        let mut state = egui::TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(0),
            )));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text("Thời gian".into())]);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[idx].plain(),
            "Thời gian",
            "{}",
            w.tool_notice
        );
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), split_bytes);
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        if let Ok(dir) = std::env::var("DT_WORD_RECTANGLE_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            for (name, data) in [
                ("vertical-merged.docx", vertical_bytes),
                ("rectangle-merged.docx", merged_bytes),
                ("rectangle-split.docx", split_bytes),
            ] {
                std::fs::write(std::path::Path::new(&dir).join(name), data).unwrap();
            }
        }
    }
    #[test]
    fn ordinary_horizontal_merge_split_preserves_all_paragraphs() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let original_count = w.parts[0].paragraphs.len();
        assert!(w.edit_table_horizontal(0, 0, 0, 0, true).unwrap());
        let merged = save(&w).unwrap();
        let c = &w.parts[0].tables[0].rows[0].cells;
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].span, 2);
        assert_eq!(
            c[0].paragraphs
                .iter()
                .map(|i| w.parts[0].paragraphs[*i].plain())
                .collect::<Vec<_>>(),
            ["Đại lượng", "Đơn vị"]
        );
        assert_eq!(w.parts[0].paragraphs.len(), original_count);
        assert_eq!(w.parts[0].tables[0].widths, [2592, 3168]);
        assert!(w.edit_table_horizontal(0, 0, 0, 1, false).is_err()); // interior
        assert!(w.edit_table_row(0, 0, 0, Some(true)).is_err()); // legacy guard intact
        assert!(w.edit_table_column(0, 0, 0, Some(true)).is_err());
        assert_eq!(save(&w).unwrap(), merged);
        assert!(w.edit_table_horizontal(0, 0, 0, 0, false).unwrap());
        let split = save(&w).unwrap();
        let c = &w.parts[0].tables[0].rows[0].cells;
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].span, 1);
        assert_eq!(
            c[0].paragraphs
                .iter()
                .map(|i| w.parts[0].paragraphs[*i].plain())
                .collect::<Vec<_>>(),
            ["Đại lượng", "Đơn vị"]
        );
        let blank = &w.parts[0].paragraphs[c[1].paragraphs[0]];
        assert!(blank.plain().is_empty());
        assert!(blank.runs[0].style.bold);
        assert_eq!(w.parts[0].paragraphs.len(), original_count + 1);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), merged);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), merged);
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), split);
        let reopened = WordDoc::open(split).unwrap();
        assert_eq!(reopened.parts[0].tables[0].rows[0].cells.len(), 2);
        let mut reopened_merge = WordDoc::open(merged).unwrap();
        assert!(
            reopened_merge
                .edit_table_horizontal(0, 0, 0, 0, false)
                .unwrap()
        );
        assert_eq!(
            member(&save(&reopened_merge).unwrap(), MAIN),
            member(&save(&reopened).unwrap(), MAIN)
        );
    }
    #[test]
    fn horizontal_merge_split_multiple_columns_ids_and_prior_edit() {
        let source = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut xml = member(&source, MAIN);
        for (needle, id) in [("Đại lượng", "ABCDEF12"), ("Đơn vị", "87654321")] {
            let at = xml.find(needle).unwrap();
            let p = xml[..at].rfind("<w:p>").unwrap();
            xml.replace_range(p..p + 5, &format!("<w:p w14:paraId=\"{id}\">"));
        }
        let bytes = fixture(&xml, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        w.edit_run(0, 0, 0, "Tiêu đề riêng".into()).unwrap();
        let prior = save(&w).unwrap();
        assert!(w.edit_table_column(0, 0, 0, Some(true)).unwrap());
        let inserted = save(&w).unwrap();
        assert!(w.edit_table_horizontal(0, 0, 0, 0, true).unwrap());
        assert!(w.edit_table_horizontal(0, 0, 0, 0, true).unwrap());
        let merged = save(&w).unwrap();
        assert_eq!(w.parts[0].tables[0].rows[0].cells[0].span, 3);
        assert!(w.edit_table_horizontal(0, 0, 0, 0, false).unwrap());
        let split = save(&w).unwrap();
        let cells = &w.parts[0].tables[0].rows[0].cells;
        assert_eq!(cells.len(), 3);
        assert!(cells[1..].iter().all(|c| c.paragraphs.len() == 1
            && w.parts[0].paragraphs[c.paragraphs[0]].plain().is_empty()));
        for key in ["ABCDEF12", "87654321"] {
            assert_eq!(member(&split, MAIN).matches(key).count(), 1);
        }
        assert_eq!(w.parts[0].paragraphs[0].plain(), "Tiêu đề riêng");
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), merged);
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), inserted);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), prior);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn horizontal_merge_split_refuses_unlike_properties_unsafe_grids() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let xml = member(&bytes, MAIN);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_horizontal(0, 1, 0, 0, false).is_err()); // nested
        assert!(w.edit_table_horizontal(0, 0, 0, 1, true).is_err()); // last
        assert!(w.edit_table_horizontal(0, 0, 0, 0, false).is_err()); // not merged
        assert_eq!(save(&w).unwrap(), bytes);
        for broken in [
            xml.replacen("E9F0F7", "FFFFFF", 1),
            xml.replacen(
                "w:type=\"dxa\" w:w=\"2592\"",
                "w:type=\"dxa\" w:w=\"2500\"",
                1,
            ),
            xml.replacen("w:type=\"fixed\"", "w:type=\"autofit\"", 1),
            xml.replacen(
                "<w:shd w:fill=\"E9F0F7\"/>",
                "<w:shd w:fill=\"E9F0F7\"/><w:vMerge w:val=\"restart\"/>",
                1,
            ),
            xml.replacen(
                "Đại lượng</w:t></w:r>",
                "Đại lượng</w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>",
                1,
            ),
        ] {
            assert_ne!(broken, xml);
            let bytes = fixture(&broken, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(w.edit_table_horizontal(0, 0, 0, 0, true).is_err());
            assert_eq!(save(&w).unwrap(), bytes);
            assert!(!w.can_undo());
        }
    }
    #[test]
    fn horizontal_merge_split_prefixed_and_strict_default_namespace() {
        let source = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let xml = member(&source, MAIN);
        let alias = xml
            .replace("xmlns:w=", "xmlns:q=")
            .replace("<w:", "<q:")
            .replace("</w:", "</q:")
            .replace(" w:", " q:");
        let bytes = fixture(&alias, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_horizontal(0, 0, 0, 0, true).unwrap());
        assert!(member(&save(&w).unwrap(), MAIN).contains("<q:gridSpan q:val=\"2\"/>"));
        assert!(w.edit_table_horizontal(0, 0, 0, 0, false).unwrap());
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        let strict = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><tbl><tblPr><tblLayout q:type="fixed"/></tblPr><tblGrid><gridCol q:w="1440"/><gridCol q:w="1440"/></tblGrid><tr><tc><tcPr><tcW q:type="dxa" q:w="1440"/></tcPr><p><r><t>A</t></r></p></tc><tc><tcPr><tcW q:type="dxa" q:w="1440"/></tcPr><p><r><t>B</t></r></p></tc></tr></tbl><sectPr/></body></document>"#;
        let bytes = fixture(strict, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_horizontal(0, 0, 0, 0, true).unwrap());
        assert!(member(&save(&w).unwrap(), MAIN).contains("<gridSpan q:val=\"2\"/>"));
        assert!(w.edit_table_horizontal(0, 0, 0, 0, false).unwrap());
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn horizontal_merge_split_gui_save() {
        use eframe::egui;
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("table.docx");
        let bytes = include_bytes!("../tests/data/ordinary-table.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(361, &source).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.table_view = Some(0);
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, label: &str| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx
                .data(|d| d.get_temp::<Rect>(Id::new(("word-table-horizontal", 361u64, label))))
                .unwrap()
                .center();
            render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            render(doc, vec![]);
        };
        click(&mut doc, "Gộp với ô phải");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].rows[0].cells.len(),
            1,
            "{}",
            w.tool_notice
        );
        assert!(doc.dirty);
        let merged = td.path().join("horizontal-merged.docx");
        doc.save(&merged).unwrap();
        let merged_bytes = std::fs::read(&merged).unwrap();
        click(&mut doc, "Tách ô theo lưới");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].rows[0].cells.len(),
            2,
            "{}",
            w.tool_notice
        );
        assert!(doc.dirty);
        let split = td.path().join("horizontal-split.docx");
        doc.save(&split).unwrap();
        let split_bytes = std::fs::read(&split).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), merged_bytes);
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), merged_bytes);
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), split_bytes);
        let idx = w.parts[0].tables[0].rows[0].cells[1].paragraphs[0];
        render(&mut doc, vec![]);
        let widget = Id::new(("word-paragraph", 361u64, 0usize, idx, true));
        let mut state = egui::TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(0),
            )));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text("Thời gian".into())]);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[idx].plain(),
            "Thời gian",
            "{}",
            w.tool_notice
        );
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), split_bytes);
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        if let Ok(dir) = std::env::var("DT_WORD_HORIZONTAL_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("horizontal-merged.docx"),
                merged_bytes,
            )
            .unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("horizontal-split.docx"),
                split_bytes,
            )
            .unwrap();
        }
    }
    #[test]
    fn confirmed_table_deletion_is_atomic_and_target_bound() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let row = TableDeleteTarget::Row(0);
        let col = TableDeleteTarget::Column(0);
        assert!(w.edit_table_row(0, 0, 0, None).is_err());
        assert!(w.edit_table_column(0, 0, 0, None).is_err());
        w.prepare_table_delete(0, 0, row).unwrap();
        let (_, _, _, count, preview) = w.table_delete_summary().unwrap();
        assert_eq!(count, 2);
        assert_eq!(preview, ["Đại lượng", "Đơn vị"]);
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
        assert!(w.confirm_table_delete(0, 0, col).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
        w.prepare_table_delete(0, 0, row).unwrap();
        w.cancel_table_delete();
        assert!(w.confirm_table_delete(0, 0, row).is_err());
        w.prepare_table_delete(0, 0, col).unwrap();
        let idx = w.parts[0].tables[0].rows[0].cells[0].paragraphs[0];
        w.edit_run(0, idx, 0, "Thay đổi".into()).unwrap();
        assert!(w.confirm_table_delete(0, 0, col).is_err());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        w.prepare_table_delete(0, 0, col).unwrap();
        assert!(w.redo());
        assert!(w.undo());
        assert!(w.confirm_table_delete(0, 0, col).is_err());
        // Confirmed deletion is one history step and retains independent dirt.
        w.edit_run(0, 0, 0, "Tiêu đề mới".into()).unwrap();
        let before = save(&w).unwrap();
        w.prepare_table_delete(0, 0, col).unwrap();
        assert_eq!(
            w.table_delete_summary().unwrap().4,
            ["Đại lượng", "Quãng đường"]
        );
        assert!(w.confirm_table_delete(0, 0, col).unwrap());
        let after = save(&w).unwrap();
        assert_eq!(w.parts[0].tables[0].widths, vec![5760]);
        assert_eq!(w.parts[0].paragraphs[0].plain(), "Tiêu đề mới");
        assert!(w.confirm_table_delete(0, 0, col).is_err());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), before);
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), after);
        assert!(w.prepare_table_delete(0, 0, col).is_err()); // last column
        assert!(w.prepare_table_delete(0, 1, row).is_err()); // merged/nested
    }
    #[test]
    fn confirmed_table_deletion_refuses_ids_fields_and_width_mismatch() {
        let src = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let xml = member(&src, MAIN);
        let target = TableDeleteTarget::Row(0);
        // Fixture root declares w14; attach an ID to the selected paragraph.
        let id = xml.clone();
        let start = id.find("Đại lượng").unwrap();
        let p = id[..start].rfind("<w:p>").unwrap();
        let id = format!("{}<w:p w14:paraId=\"ABCDEF12\">{}", &id[..p], &id[p + 5..]);
        let field = xml.replacen(
            "Đại lượng</w:t></w:r>",
            "Đại lượng</w:t></w:r><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>",
            1,
        );
        for broken in [id, field] {
            let bytes = fixture(&broken, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(w.prepare_table_delete(0, 0, target).is_err());
            assert!(
                w.prepare_table_delete(0, 0, TableDeleteTarget::Column(0))
                    .is_err()
            );
            assert_eq!(save(&w).unwrap(), bytes);
            assert!(!w.can_undo());
        }
        let bad = xml.replacen(
            "w:type=\"dxa\" w:w=\"2592\"",
            "w:type=\"dxa\" w:w=\"2550\"",
            1,
        );
        assert_ne!(bad, xml);
        let bytes = fixture(&bad, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(
            w.prepare_table_delete(0, 0, TableDeleteTarget::Column(0))
                .is_err()
        );
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn confirmed_table_deletion_gui_save() {
        use eframe::egui;
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("table.docx");
        let bytes = include_bytes!("../tests/data/ordinary-table.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(351, &source).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.table_view = Some(0);
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, id: Id| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx.data(|d| d.get_temp::<Rect>(id)).unwrap().center();
            render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            render(doc, vec![]);
        };
        let row_id = Id::new(("word-table-delete-request", 351u64, "row"));
        let col_id = Id::new(("word-table-delete-request", 351u64, "column"));
        let cancel = Id::new(("word-table-delete-cancel", 351u64));
        let yes = Id::new(("word-table-delete-confirm", 351u64));
        click(&mut doc, row_id);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.table_delete_summary().unwrap().3, 2);
        assert_eq!(save(w).unwrap(), bytes);
        assert!(!doc.dirty);
        click(&mut doc, cancel);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert!(w.table_delete_summary().is_none());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(!doc.dirty);
        click(&mut doc, row_id);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.table_view = None;
        render(&mut doc, vec![]);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.table_delete_summary().is_none());
        w.table_view = Some(0);
        click(&mut doc, row_id);
        click(&mut doc, yes);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].tables[0].rows.len(), 1, "{}", w.tool_notice);
        assert!(doc.dirty);
        let row_path = td.path().join("row-deleted.docx");
        doc.save(&row_path).unwrap();
        let row_after = std::fs::read(&row_path).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), row_after);
        assert!(w.undo());
        click(&mut doc, col_id);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.table_delete_summary().unwrap().4,
            ["Đại lượng", "Quãng đường"]
        );
        click(&mut doc, yes);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].tables[0].widths, vec![5760], "{}", w.tool_notice);
        let col_path = td.path().join("column-deleted.docx");
        doc.save(&col_path).unwrap();
        let col_after = std::fs::read(&col_path).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), col_after);
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        if let Ok(dir) = std::env::var("DT_WORD_DELETE_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("row-deleted.docx"),
                row_after,
            )
            .unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("column-deleted.docx"),
                col_after,
            )
            .unwrap();
        }
    }
    #[test]
    fn ordinary_column_gui_insert_delete_type_save() {
        use eframe::egui;
        use egui::text::{CCursor, CCursorRange};
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("table.docx");
        let output = td.path().join("column-edited.docx");
        let bytes = include_bytes!("../tests/data/ordinary-table.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(321, &source).unwrap();
        if let crate::document::Content::Word(w) = &mut doc.content {
            w.table_view = Some(0);
        } else {
            panic!()
        }
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, id: Id| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx.data(|d| d.get_temp::<Rect>(id)).unwrap().center();
            render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            render(doc, vec![]);
        };
        click(
            &mut doc,
            Id::new(("word-table-column-action", 321u64, "Chèn phải")),
        );
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].widths,
            vec![1296, 1296, 3168],
            "{}",
            w.tool_notice
        );
        click(
            &mut doc,
            Id::new(("word-table-column-action", 321u64, "Xóa cột trống")),
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].widths,
            vec![1296, 4464],
            "{}",
            w.tool_notice
        );
        assert!(w.undo());
        let idx = w.parts[0].tables[0].rows[0].cells[1].paragraphs[0];
        render(&mut doc, vec![]);
        let widget = Id::new(("word-paragraph", 321u64, 0usize, idx, true));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text("Thời gian".into())]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[idx].plain(),
            "Thời gian",
            "{}",
            w.tool_notice
        );
        doc.save(&output).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let after = std::fs::read(&output).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), after);
        if let Ok(dir) = std::env::var("DT_WORD_COLUMN_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("column-edited.docx"), after).unwrap();
        }
    }
    #[test]
    fn ordinary_table_row_insert_resize_delete_and_history() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let untouched = w.parts[0].tables[1].clone();
        let width = w.parts[0].tables[0].widths.clone();
        assert_eq!(width, vec![2592, 3168]);
        assert!(w.edit_table_row(0, 0, 0, None).is_err()); // no silent deletion of text
        assert!(w.edit_table_row(0, 1, 0, Some(true)).is_err()); // merged/nested
        assert!(w.resize_table_column(0, 1, 0, 280).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
        assert!(w.edit_table_row(0, 0, 0, Some(true)).unwrap());
        assert_eq!(w.parts[0].tables[0].rows.len(), 3);
        let new = w.parts[0].tables[0].rows[1].cells[0].paragraphs[0];
        assert!(w.parts[0].paragraphs[new].plain().is_empty());
        assert!(w.parts[0].paragraphs[new].runs[0].style.bold);
        let inserted = save(&w).unwrap();
        assert!(w.resize_table_column(0, 0, 0, 280).unwrap());
        assert_eq!(w.parts[0].tables[0].widths, vec![2872, 2888]);
        let resized = save(&w).unwrap();
        assert!(w.edit_run(0, new, 0, "Dữ liệu mới".into()).unwrap());
        assert!(w.edit_table_row(0, 0, 1, None).is_err());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), resized);
        assert!(w.edit_table_row(0, 0, 1, None).unwrap());
        assert_eq!(w.parts[0].tables[0].rows.len(), 2);
        assert_eq!(w.parts[0].tables[1].rows.len(), untouched.rows.len());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), resized);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), inserted);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), resized);
        let reopened = WordDoc::open(resized).unwrap();
        assert_eq!(reopened.parts[0].tables[0].widths, vec![2872, 2888]);
        assert!(
            reopened
                .body_text()
                .contains("ĐOẠN SAU BẢNG PHẢI GIỮ NGUYÊN")
        );
    }
    #[test]
    fn ordinary_table_retains_unsaved_body_and_rejects_inconsistent_grid_atomically() {
        let bytes = include_bytes!("../tests/data/ordinary-table.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_run(0, 0, 0, "BẢNG ĐÃ SỬA".into()).unwrap());
        let prior = save(&w).unwrap();
        assert!(w.edit_table_row(0, 0, 1, Some(false)).unwrap());
        let after = save(&w).unwrap();
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), prior);
        assert!(w.can_redo());
        assert!(w.resize_table_column(0, 0, 0, -2800).is_err());
        assert!(w.can_redo());
        assert_eq!(save(&w).unwrap(), prior);
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), after);
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        let source = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:tbl><w:tblPr><w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid><w:gridCol w:w="1400"/><w:gridCol w:w="1500"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="1400" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>A</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="1900" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>B</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr/></w:body></w:document>"#;
        let bytes = fixture(source, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.resize_table_column(0, 0, 0, 280).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
    }
    #[test]
    fn ordinary_table_row_insert_refuses_complex_and_does_not_duplicate_ids() {
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_row(0, 0, 0, Some(false)).is_err());
        assert!(w.resize_table_column(0, 0, 0, 280).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
        let source = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:body><w:tbl><w:tblGrid><w:gridCol w:w="1400"/></w:tblGrid><w:tr><w:tc><w:p w14:paraId="12345678"><w:r><w:t>Không nhân đôi ID</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr/></w:body></w:document>"#;
        let bytes = fixture(source, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.edit_table_row(0, 0, 0, Some(true)).unwrap());
        let inserted = save(&w).unwrap();
        let xml = member(&inserted, MAIN);
        assert_eq!(xml.matches("w14:paraId=\"12345678\"").count(), 1);
        assert!(w.parts[0].paragraphs[1].plain().is_empty());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn ordinary_table_gui_insert_resize_type_save() {
        use eframe::egui;
        use egui::text::{CCursor, CCursorRange};
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("table.docx");
        let output = td.path().join("table-edited.docx");
        let bytes = include_bytes!("../tests/data/ordinary-table.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(320, &source).unwrap();
        if let crate::document::Content::Word(w) = &mut doc.content {
            w.table_view = Some(0);
        } else {
            panic!()
        }
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, id: Id| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx.data(|d| d.get_temp::<Rect>(id)).unwrap().center();
            render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            render(doc, vec![]);
        };
        click(
            &mut doc,
            Id::new(("word-table-row-action", 320u64, "Chèn dưới")),
        );
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].tables[0].rows.len(), 3, "{}", w.tool_notice);
        click(
            &mut doc,
            Id::new(("word-table-row-action", 320u64, "Xóa hàng trống")),
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].tables[0].rows.len(), 2, "{}", w.tool_notice);
        assert!(w.undo()); // restore inserted row, then continue the real toolbar workflow.
        click(
            &mut doc,
            Id::new(("word-table-width-action", 320u64, "+ 0,5 cm")),
        );
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].tables[0].widths,
            vec![2872, 2888],
            "{}",
            w.tool_notice
        );
        let idx = w.parts[0].tables[0].rows[1].cells[0].paragraphs[0];
        let widget = Id::new(("word-paragraph", 320u64, 0usize, idx, true));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(0))));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text("Thời gian".into())]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[idx].plain(),
            "Thời gian",
            "{}",
            w.tool_notice
        );
        doc.save(&output).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let after = std::fs::read(&output).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), after);
        if let Ok(dir) = std::env::var("DT_WORD_TABLE_STRUCTURE_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("table-edited.docx"), after).unwrap();
        }
    }
    #[test]
    fn multiple_body_paragraphs_atomic_style_copy_undo_and_refusal() {
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let range = BodyRange {
            start: (1, 4),
            end: (3, 8),
        };
        let selected = w.body_range_text(range).unwrap();
        assert_eq!(
            selected,
            "liệu kiểm thử giả lập, không phải đề thi thật.\nBài 1. Một vật dịch chuyển đều trên mặt phẳng.\nMục tiêu"
        );
        assert!(
            w.format_body_range(range, BodyFormat::Character(StyleEdit::Underline(true)))
                .unwrap()
        );
        let after = save(&w).unwrap();
        let check = WordDoc::open(after.clone()).unwrap();
        for (i, p) in check.parts[0].paragraphs.iter().enumerate().take(4) {
            let flags = p
                .runs
                .iter()
                .flat_map(|r| std::iter::repeat_n(r.style.underline, r.text.chars().count()))
                .collect::<Vec<_>>();
            for (j, flag) in flags.into_iter().enumerate() {
                assert_eq!(
                    flag,
                    (i == 1 && j >= 4) || i == 2 || (i == 3 && j < 8),
                    "{i}:{j}"
                );
            }
        }
        assert_eq!(check.body_text(), w.body_text());
        assert_eq!(check.parts[0].tables, w.parts[0].tables);
        assert_eq!(check.parts[0].sections, w.parts[0].sections);
        assert!(
            w.format_body_range(
                BodyRange {
                    start: (3, 1),
                    end: (5, 1)
                },
                BodyFormat::Character(StyleEdit::Bold(true))
            )
            .is_err()
        );
        assert!(
            w.format_body_range(range, BodyFormat::Character(StyleEdit::Size(0)))
                .is_err()
        );
        assert_eq!(save(&w).unwrap(), after);
        assert!(w.undo());
        assert!(!w.can_undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), after);
        assert!(
            w.format_body_range(range, BodyFormat::Align(crate::composer::Align::Center))
                .unwrap()
        );
        assert!(
            w.parts[0].paragraphs[1..=3]
                .iter()
                .all(|p| p.alignment == Some(crate::composer::Align::Center))
        );
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), after);
        assert!(
            w.format_body_range(range, BodyFormat::Spacing(SpacingEdit::Line(360)))
                .unwrap()
        );
        assert!(
            w.parts[0].paragraphs[1..=3].iter().all(|p| p
                .spacing
                .as_ref()
                .and_then(|s| s.auto_line())
                == Some(360))
        );
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), after);
    }
    #[test]
    fn multiple_body_paragraphs_preserve_prior_unsaved_edits_and_redo() {
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let title = w.parts[0].paragraphs[0].plain();
        assert!(w.edit_run(0, 0, 0, format!("{title} (sửa)")).unwrap());
        let prior = save(&w).unwrap();
        let range = BodyRange {
            start: (1, 4),
            end: (3, 8),
        };
        assert!(
            w.format_body_range(range, BodyFormat::Character(StyleEdit::Color([192, 0, 0])))
                .unwrap()
        );
        let formatted = save(&w).unwrap();
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), prior);
        assert!(w.can_redo());
        assert!(
            w.format_body_range(range, BodyFormat::Character(StyleEdit::Font(usize::MAX)))
                .is_err()
        );
        assert_eq!(save(&w).unwrap(), prior);
        assert!(w.can_redo());
        assert!(w.redo());
        assert_eq!(save(&w).unwrap(), formatted);
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn multiple_body_paragraphs_gui_click_selection_save() {
        use eframe::egui;
        use egui::text::{CCursor, CCursorRange};
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit};
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("exam.docx");
        let output = temp.path().join("exam-multi.docx");
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(319, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            )
        };
        let focus = |doc: &mut crate::document::Document, idx: usize, caret: usize| {
            let _ = render(doc, vec![]);
            let widget = Id::new(("word-paragraph", 319u64, 0usize, idx, false));
            let mut state = TextEdit::load_state(&ctx, widget).unwrap();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            state.store(&ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
            let _ = render(doc, vec![]);
        };
        let click = |doc: &mut crate::document::Document, key: Id| {
            let _ = render(doc, vec![]);
            let _ = render(doc, vec![]);
            let pos = ctx.data(|d| d.get_temp::<Rect>(key)).unwrap().center();
            let _ = render(doc, vec![Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                let _ = render(
                    doc,
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    }],
                );
            }
            let _ = render(doc, vec![]);
        };
        focus(&mut doc, 1, 4);
        click(&mut doc, Id::new(("word-multi-anchor", 319u64)));
        focus(&mut doc, 3, 8);
        click(&mut doc, Id::new(("word-multi-end", 319u64)));
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.body_range,
            Some(BodyRange {
                start: (1, 4),
                end: (3, 8)
            }),
            "{}",
            w.tool_notice
        );
        let copy = render(&mut doc, vec![Event::Copy]);
        assert!(copy.platform_output.commands.iter().any(|cmd|matches!(cmd,egui::OutputCommand::CopyText(s) if s.starts_with("liệu kiểm thử")&&s.ends_with("Mục tiêu"))));
        let _ = render(&mut doc, vec![Event::Text("KHÔNG ĐƯỢC CHÈN".into())]);
        assert!(!doc.dirty);
        click(&mut doc, Id::new(("word-multi-style", 319u64, "U")));
        assert!(doc.dirty);
        doc.save(&output).unwrap();
        let after = std::fs::read(&output).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(save(w).unwrap(), after);
        if let Ok(dir) = std::env::var("DT_WORD_MULTI_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("exam-multi.docx"), after).unwrap();
        }
    }
    #[test]
    fn partial_format_splits_only_selected_characters_and_retains_whitespace() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(!w.format_range(0, 0, 1..3, StyleEdit::Bold(true)).unwrap());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(
            w.format_range(0, 0, 2..5, StyleEdit::Underline(true))
                .unwrap()
        );
        let runs = &w.parts[0].paragraphs[0].runs;
        assert_eq!(
            runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
            vec!["Ti", "êu ", "đề", " Việt Nam"]
        );
        assert!(runs[..3].iter().all(|r| r.style.bold));
        assert!(!runs[0].style.underline && runs[1].style.underline && !runs[2].style.underline);
        assert_eq!(runs[1].space.as_deref(), Some("preserve"));
        let saved = save(&w).unwrap();
        let expected=DOC.replace("<q:r><q:rPr><q:b/></q:rPr><q:t>Tiêu đề</q:t></q:r>",&format!("<q:r><q:rPr><q:b/></q:rPr><q:t>Ti</q:t></q:r><q:r><q:rPr><q:b/>{}</q:rPr><q:t xml:space=\"preserve\">êu </q:t></q:r><q:r><q:rPr><q:b/></q:rPr><q:t>đề</q:t></q:r>",StyleEdit::Underline(true).xml(std::str::from_utf8(W_NS).unwrap())));
        assert_eq!(member(&saved, MAIN), expected);
        assert_eq!(
            WordDoc::open(saved.clone()).unwrap().parts[0].paragraphs[0].plain(),
            "Tiêu đề Việt Nam"
        );
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
    }
    #[test]
    fn partial_format_snapshot_history_survives_prior_and_later_text_style_edits() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        w.edit_run(0, 0, 0, "Tiêu đề mới".into()).unwrap();
        let n = "Tiêu đề mới".chars().count();
        w.format_range(0, 0, 0..n, StyleEdit::Color([0, 0, 192]))
            .unwrap();
        let before = save(&w).unwrap();
        assert!(
            w.format_range(0, 0, n - 2..n + 3, StyleEdit::Underline(true))
                .unwrap()
        );
        let r = &w.parts[0].paragraphs[0].runs;
        assert_eq!(r.len(), 4);
        assert!(r[1].style.underline && r[2].style.underline);
        assert!(!r[0].style.underline && !r[3].style.underline);
        assert_eq!(r[0].style.color, Some([0, 0, 192]));
        assert_eq!(r[1].style.color, Some([0, 0, 192]));
        assert!(r[2].style.italic && r[3].style.italic);
        let partial = save(&w).unwrap();
        let mut chars = w.parts[0].paragraphs[0].plain().chars().collect::<Vec<_>>();
        chars.insert(n - 1, '!');
        assert!(
            w.edit_paragraph(0, 0, chars.iter().collect(), Some(n - 1..n - 1), Some(n))
                .unwrap()
        );
        let final_bytes = save(&w).unwrap();
        assert_eq!(
            WordDoc::open(final_bytes.clone()).unwrap().parts[0].paragraphs[0].plain(),
            chars.iter().collect::<String>()
        );
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&partial, MAIN));
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&before, MAIN));
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&final_bytes, MAIN));
        let a = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        for name in a
            .file_names()
            .map(|n| n.unwrap().into_owned())
            .filter(|n| n != MAIN)
        {
            assert_eq!(member(&bytes, &name), member(&final_bytes, &name), "{name}");
        }
    }
    #[test]
    fn partial_format_preserves_unicode_grapheme_and_strict_namespace() {
        let doc = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><p><r><rPr/><t>áb 🇻🇳 c</t></r></p><sectPr/></body></document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.format_range(0, 0, 0..2, StyleEdit::Bold(true)).unwrap());
        let saved = save(&w).unwrap();
        let r = &w.parts[0].paragraphs[0].runs;
        assert_eq!(r[0].text, "á");
        assert!(r[0].style.bold);
        assert_eq!(r[1].text, "b 🇻🇳 c");
        assert!(!r[1].style.bold);
        let expected = doc.replace(
            "<r><rPr/><t>áb 🇻🇳 c</t></r>",
            &format!(
                "<r><rPr>{}</rPr><t>á</t></r><r><rPr/><t>b 🇻🇳 c</t></r>",
                StyleEdit::Bold(true).xml(std::str::from_utf8(W_STRICT).unwrap())
            ),
        );
        assert_eq!(member(&saved, MAIN), expected);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn partial_format_blocks_grapheme_seam_history_and_unsafe_space() {
        for (doc, range) in [
            (DOC.replace("Tiêu đề", "a\u{0301}bc"), 1..2),
            (
                DOC.replace(
                    "<q:b/>",
                    "<q:b/><q:rPrChange><q:rPr><q:i/></q:rPr></q:rPrChange>",
                ),
                1..3,
            ),
            (
                DOC.replace(
                    "<q:t>Tiêu đề</q:t>",
                    r#"<q:t xml:space="default">AB CD</q:t>"#,
                ),
                1..3,
            ),
        ] {
            let bytes = fixture(&doc, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(
                w.format_range(0, 0, range, StyleEdit::Underline(true))
                    .is_err()
            );
            assert!(!w.can_undo());
            assert_eq!(save(&w).unwrap(), bytes);
        }
    }
    #[test]
    fn font_explicit_theme_replacement_partial_and_undo() {
        let orig = r#"<q:rFonts q:ascii="Calibri" q:hAnsiTheme="minorHAnsi" q:eastAsiaTheme="minorEastAsia" q:cstheme="minorBidi"/>"#;
        let doc = DOC.replace("<q:b/>", &format!("{orig}<q:b/>"));
        let bytes = fixture(&doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert_eq!(w.parts[0].paragraphs[0].runs[0].style.font, None);
        let edit = StyleEdit::Font(1);
        assert!(w.format_range(0, 0, 2..5, edit).unwrap());
        let r = &w.parts[0].paragraphs[0].runs;
        assert_eq!(
            r.iter().map(|r| r.style.font).collect::<Vec<_>>(),
            vec![None, Some(1), None, None]
        );
        let expected=doc.replace(&format!("<q:r><q:rPr>{orig}<q:b/></q:rPr><q:t>Tiêu đề</q:t></q:r>"),
            &format!("<q:r><q:rPr>{orig}<q:b/></q:rPr><q:t>Ti</q:t></q:r><q:r><q:rPr>{}<q:b/></q:rPr><q:t xml:space=\"preserve\">êu </q:t></q:r><q:r><q:rPr>{orig}<q:b/></q:rPr><q:t>đề</q:t></q:r>",edit.xml(std::str::from_utf8(W_NS).unwrap())));
        let saved = save(&w).unwrap();
        assert_eq!(member(&saved, MAIN), expected);
        assert!(!w.format_range(0, 0, 2..5, edit).unwrap());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
    }
    #[test]
    fn font_strict_explicit_noop_insert_and_restore() {
        let doc = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><p><r><rPr><rFonts q:ascii="Arial" q:hAnsi="Arial" q:eastAsia="Arial" q:cs="Arial"/><b/></rPr><t>ABC</t></r><r><rPr/><t>DEF</t></r></p><sectPr/></body></document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert_eq!(w.parts[0].paragraphs[0].runs[0].style.font, Some(1));
        assert!(!w.format_range(0, 0, 1..2, StyleEdit::Font(1)).unwrap());
        assert!(!w.can_undo());
        assert!(w.format_range(0, 0, 0..6, StyleEdit::Font(3)).unwrap());
        let saved = save(&w).unwrap();
        let font = StyleEdit::Font(3).xml(std::str::from_utf8(W_STRICT).unwrap());
        assert_eq!(
            member(&saved, MAIN),
            doc.replace(
                r#"<rFonts q:ascii="Arial" q:hAnsi="Arial" q:eastAsia="Arial" q:cs="Arial"/>"#,
                &font
            )
            .replace("<rPr/>", &format!("<rPr>{font}</rPr>"))
        );
        assert_eq!(
            WordDoc::open(saved).unwrap().parts[0].paragraphs[0].runs[1]
                .style
                .font,
            Some(3)
        );
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn font_refuses_hint_unknown_attrs_malformed_and_bad_index() {
        for font in [
            r#"<q:rFonts q:ascii="Arial" q:hint="eastAsia"/>"#,
            r#"<q:rFonts q:ascii="Arial" q:unknown="x"/>"#,
            r#"<q:rFonts ascii="Arial"/>"#,
            r#"<q:rFonts q:ascii="Arial"></q:rFonts>"#,
            r#"<q:rFonts q:ascii="Arial"/><q:rFonts q:ascii="Calibri"/>"#,
            r#"<q:rFonts xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main" q:ascii="Arial" x:ascii="Calibri"/>"#,
        ] {
            let doc = DOC.replace("<q:b/>", &format!("{font}<q:b/>"));
            let bytes = fixture(&doc, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(
                w.format_range(0, 0, 0..7, StyleEdit::Font(1)).is_err(),
                "{font}"
            );
            assert!(!w.can_undo());
            assert_eq!(save(&w).unwrap(), bytes);
        }
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.format_range(0, 0, 0..7, StyleEdit::Font(999)).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn align_inserts_preserves_paragraph_properties_and_section() {
        use crate::composer::Align;
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let p = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "Cuối phần")
            .unwrap();
        assert!(w.align_paragraph(0, p, Align::Center).unwrap());
        let jc = format!(
            r#"<dtw:jc xmlns:dtw="{}" dtw:val="center"/>"#,
            std::str::from_utf8(W_NS).unwrap()
        );
        let expected = DOC.replace("<q:pPr><q:sectPr>", &format!("<q:pPr>{jc}<q:sectPr>"));
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
        assert_eq!(w.parts[0].paragraphs[p].alignment, Some(Align::Center));
        assert!(!w.align_paragraph(0, p, Align::Center).unwrap());
        assert!(w.align_paragraph(0, 0, Align::Right).unwrap());
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
    }
    #[test]
    fn align_empty_existing_strict_preserve_and_history() {
        use crate::composer::Align;
        let doc = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><p><pPr><spacing q:before="120" q:line="320"/><jc q:val="left"/><rPr><b/></rPr></pPr><r><t>ABC</t></r></p><p><pPr/><r><t>DEF</t></r></p><sectPr/></body></document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        w.edit_run(0, 0, 0, "ABCD".into()).unwrap();
        w.format_range(0, 0, 1..3, StyleEdit::Font(1)).unwrap();
        let before = save(&w).unwrap();
        assert!(w.align_paragraph(0, 0, Align::Justify).unwrap());
        assert!(w.align_paragraph(0, 1, Align::Right).unwrap());
        let saved = save(&w).unwrap();
        let ns = std::str::from_utf8(W_STRICT).unwrap();
        assert_eq!(
            member(&saved, MAIN),
            member(&before, MAIN)
                .replace(
                    r#"<jc q:val="left"/>"#,
                    &format!(r#"<dtw:jc xmlns:dtw="{ns}" dtw:val="both"/>"#)
                )
                .replace(
                    "<pPr/>",
                    &format!(r#"<pPr><dtw:jc xmlns:dtw="{ns}" dtw:val="right"/></pPr>"#)
                )
        );
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&before, MAIN));
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&saved, MAIN));
    }
    #[test]
    fn align_refuses_ambiguous_and_protected_paragraphs() {
        use crate::composer::Align;
        for prop in [
            r#"<q:jc q:val="left" q:extra="x"/>"#,
            r#"<q:jc q:val="left"/><q:jc q:val="right"/>"#,
            r#"<q:jc q:val="left"></q:jc>"#,
            r#"<q:bidi/>"#,
            r#"<q:unknown/>"#,
            r#"<q:pPrChange><q:pPr><q:jc q:val="left"/></q:pPr></q:pPrChange>"#,
        ] {
            let doc = DOC.replacen("<q:p><q:r>", &format!("<q:p><q:pPr>{prop}</q:pPr><q:r>"), 1);
            let bytes = fixture(&doc, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(w.align_paragraph(0, 0, Align::Center).is_err(), "{prop}");
            assert!(!w.can_undo());
            assert_eq!(save(&w).unwrap(), bytes);
        }
    }
    #[test]
    fn spacing_replaces_only_chosen_values_and_preserves_flags() {
        let orig = r#"<q:spacing q:before='120' q:after = "240" q:beforeAutospacing='false' q:afterLines="20" q:line = '360' q:lineRule='exact'/>"#;
        let doc = DOC.replacen(
            "<q:p><q:r>",
            &format!(
                "<q:p><q:pPr>{orig}<q:ind q:left=\"720\"/><q:jc q:val=\"left\"/></q:pPr><q:r>"
            ),
            1,
        );
        let bytes = fixture(&doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let spacing = w.parts[0].paragraphs[0].spacing.as_ref().unwrap();
        assert_eq!(spacing.before(), Some(120));
        assert_eq!(spacing.after(), None);
        assert_eq!(spacing.auto_line(), None);
        assert!(w.space_paragraph(0, 0, SpacingEdit::Line(480)).unwrap());
        let first = doc.replace(
            "q:line = '360' q:lineRule='exact'",
            "q:line = '480' q:lineRule='auto'",
        );
        assert_eq!(member(&save(&w).unwrap(), MAIN), first);
        assert!(w.space_paragraph(0, 0, SpacingEdit::Before(180)).unwrap());
        let second = first.replace("q:before='120'", "q:before='180'");
        let out = save(&w).unwrap();
        assert_eq!(member(&out, MAIN), second);
        assert!(!w.space_paragraph(0, 0, SpacingEdit::Before(180)).unwrap());
        assert!(w.space_paragraph(0, 0, SpacingEdit::After(0)).is_err());
        assert_eq!(member(&save(&w).unwrap(), MAIN), second);
        let re = WordDoc::open(out).unwrap();
        let sp = re.parts[0].paragraphs[0].spacing.as_ref().unwrap();
        assert_eq!(sp.auto_line(), Some(480));
        assert_eq!(sp.before(), Some(180));
        assert_eq!(sp.after(), None);
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), first);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), second);
    }
    #[test]
    fn spacing_adds_attributes_to_strict_leaf_and_inserts_in_canonical_order() {
        let doc = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><p><pPr><spacing xmlns:dtwsp0="urn:unrelated" q:before='120'  /></pPr><r><t>ABC</t></r></p><p><pPr><ind q:left="720"/><sectPr/></pPr><r><t>DEF</t></r></p><p><pPr/><r><t>GHI</t></r></p><p><r><t>JKL</t></r></p><sectPr/></body></document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.space_paragraph(0, 0, SpacingEdit::Line(276)).unwrap());
        assert!(w.space_paragraph(0, 1, SpacingEdit::Before(120)).unwrap());
        assert!(w.space_paragraph(0, 2, SpacingEdit::After(240)).unwrap());
        assert!(w.space_paragraph(0, 3, SpacingEdit::Line(360)).unwrap());
        let ns = std::str::from_utf8(W_STRICT).unwrap();
        let expected=doc.replace(r#"<spacing xmlns:dtwsp0="urn:unrelated" q:before='120'  />"#,&format!(r#"<spacing xmlns:dtwsp0="urn:unrelated" q:before='120'   xmlns:dtwsp1="{ns}" dtwsp1:line="276" dtwsp1:lineRule="auto"/>"#))
            .replace("<pPr><ind",&format!(r#"<pPr><dtw:spacing xmlns:dtw="{ns}" dtw:before="120"/><ind"#))
            .replace("<pPr/>",&format!(r#"<pPr><dtw:spacing xmlns:dtw="{ns}" dtw:after="240"/></pPr>"#))
            .replace("<p><r><t>JKL",&format!(r#"<p><dtw:pPr xmlns:dtw="{ns}"><dtw:spacing xmlns:dtw="{ns}" dtw:line="360" dtw:lineRule="auto"/></dtw:pPr><r><t>JKL"#));
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
        for _ in 0..4 {
            assert!(w.undo());
        }
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn spacing_guards_ambiguous_leaves_and_preserves_auto_gaps() {
        for prop in [
            r#"<q:spacing q:before="120" q:unknown="x"/>"#,
            r#"<q:spacing q:line="240"/><q:spacing q:line="360"/>"#,
            r#"<q:spacing line="240"/>"#,
            r#"<q:spacing q:line="240"><q:foo/></q:spacing>"#,
            r#"<q:spacing xmlns:x="http://schemas.openxmlformats.org/wordprocessingml/2006/main" q:line="240" x:line="360"/>"#,
        ] {
            let doc = DOC.replacen("<q:p><q:r>", &format!("<q:p><q:pPr>{prop}</q:pPr><q:r>"), 1);
            let bytes = fixture(&doc, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(
                w.space_paragraph(0, 0, SpacingEdit::Line(480)).is_err(),
                "{prop}"
            );
            assert!(
                w.space_paragraph(0, 0, SpacingEdit::Before(120)).is_err(),
                "{prop}"
            );
            assert_eq!(save(&w).unwrap(), bytes);
            assert!(!w.can_undo());
        }
        let prop = r#"<q:spacing q:before="120" q:beforeAutospacing="1" q:afterLines="100" q:line="240" q:lineRule="auto"/>"#;
        let doc = DOC.replacen("<q:p><q:r>", &format!("<q:p><q:pPr>{prop}</q:pPr><q:r>"), 1);
        let bytes = fixture(&doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.space_paragraph(0, 0, SpacingEdit::Before(0)).is_err());
        assert!(w.space_paragraph(0, 0, SpacingEdit::After(240)).is_err());
        assert!(w.space_paragraph(0, 0, SpacingEdit::Line(999)).is_err());
        assert!(w.space_paragraph(0, 0, SpacingEdit::Line(360)).unwrap());
        assert_eq!(
            member(&save(&w).unwrap(), MAIN),
            doc.replace("q:line=\"240\"", "q:line=\"360\"")
        );
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn spacing_history_across_text_font_align_and_header_edit() {
        use crate::composer::Align;
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        w.edit_run(0, 0, 0, "Tiêu đề mới".into()).unwrap();
        w.format_range(0, 0, 2..5, StyleEdit::Font(1)).unwrap();
        w.align_paragraph(0, 0, Align::Right).unwrap();
        let before = save(&w).unwrap();
        w.space_paragraph(0, 0, SpacingEdit::Line(360)).unwrap();
        let h = w
            .parts
            .iter()
            .position(|p| {
                p.paragraphs
                    .first()
                    .is_some_and(|p| p.plain() == "Đầu trang")
            })
            .unwrap();
        w.space_paragraph(h, 0, SpacingEdit::Before(120)).unwrap();
        let final_bytes = save(&w).unwrap();
        assert_ne!(member(&final_bytes, MAIN), member(&before, MAIN));
        assert_eq!(
            WordDoc::open(final_bytes.clone()).unwrap().parts[h].paragraphs[0]
                .spacing
                .as_ref()
                .unwrap()
                .before(),
            Some(120)
        );
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&before, MAIN));
        for _ in 0..3 {
            assert!(w.undo());
        }
        assert_eq!(save(&w).unwrap(), bytes);
        for _ in 0..5 {
            assert!(w.redo());
        }
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&final_bytes, MAIN));
    }
    #[test]
    fn imported_spacing_gui_changes_line_and_gaps_and_reopens() {
        use crate::composer::Target;
        use eframe::egui::{self, Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.docx");
        let copy = dir.path().join("spaced.docx");
        let paragraph = "Vật lí thực nghiệm: đo lực, đo thời gian và phân tích số liệu. "
            .repeat(9)
            .trim_end()
            .to_owned();
        let mut doc = crate::document::Document::new(71, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(c.active, paragraph.clone());
        c.select_header();
        c.edit_text(c.active, "Đầu trang nguyên".into());
        c.active = Target::Paragraph(0);
        c.insert_table(2, 2);
        c.edit_text(Target::Cell(1, 0), "Bảng nguyên".into());
        doc.save(&source).unwrap();
        let bytes = std::fs::read(&source).unwrap();
        let mut doc = crate::document::Document::open(72, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 950.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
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
        let rect_key = Id::new(("word-paragraph-rect", 72u64, 0usize, 0usize, false));
        let next_key = Id::new(("word-paragraph-rect", 72u64, 0usize, 1usize, false));
        click(&mut doc, rect_key);
        let before = ctx.data(|d| d.get_temp::<Rect>(rect_key)).unwrap();
        click(&mut doc, Id::new(("word-spacing-menu", 72u64, 0i32)));
        click(
            &mut doc,
            Id::new(("word-spacing-choice", 72u64, 0i32, 480u16)),
        );
        render(&mut doc, RawInput::default());
        let doubled = ctx.data(|d| d.get_temp::<Rect>(rect_key)).unwrap();
        assert!(
            doubled.height() > before.height() * 1.4,
            "{before:?} -> {doubled:?}"
        );
        let next_before = ctx.data(|d| d.get_temp::<Rect>(next_key)).unwrap();
        // With inherited paragraph styles the original gaps need not be zero.
        // Check the actual displayed delta against the resolved previous gaps,
        // while still requiring the precise direct properties in the saved XML.
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        let spacing = w
            .styles
            .paragraph(&w.parts[0].paragraphs[0])
            .spacing
            .unwrap_or_default();
        let previous_before = spacing.before().unwrap_or(0) as f32;
        let previous_after = spacing.after().unwrap_or(0) as f32;
        click(&mut doc, Id::new(("word-spacing-menu", 72u64, 1i32)));
        click(
            &mut doc,
            Id::new(("word-spacing-choice", 72u64, 1i32, 120u16)),
        );
        render(&mut doc, RawInput::default());
        let first_gap = ctx.data(|d| d.get_temp::<Rect>(rect_key)).unwrap();
        let expected_before = (120. - previous_before) / 15.;
        assert!(
            (first_gap.top() - doubled.top() - expected_before).abs() < 3.,
            "{} vs {}",
            first_gap.top() - doubled.top(),
            expected_before
        );
        click(&mut doc, Id::new(("word-spacing-menu", 72u64, 2i32)));
        click(
            &mut doc,
            Id::new(("word-spacing-choice", 72u64, 2i32, 240u16)),
        );
        render(&mut doc, RawInput::default());
        let next_after = ctx.data(|d| d.get_temp::<Rect>(next_key)).unwrap();
        let expected_delta = (360. - previous_before - previous_after) / 15.;
        assert!(
            (next_after.top() - next_before.top() - expected_delta).abs() < 3.,
            "{} vs {}",
            next_after.top() - next_before.top(),
            expected_delta
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        let sp = w.parts[0].paragraphs[0].spacing.as_ref().unwrap();
        assert_eq!(sp.auto_line(), Some(480));
        assert_eq!(sp.before(), Some(120));
        assert_eq!(sp.after(), Some(240));
        assert_eq!(w.parts[0].paragraphs[0].plain(), paragraph);
        assert!(doc.dirty);
        doc.save(&copy).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        for _ in 0..3 {
            assert!(w.undo());
        }
        assert_eq!(save(w).unwrap(), bytes);
        for _ in 0..3 {
            assert!(w.redo());
        }
        let crate::document::Content::Word(re) =
            crate::document::Document::open(73, &copy).unwrap().content
        else {
            panic!()
        };
        let sp = re.parts[0].paragraphs[0].spacing.as_ref().unwrap();
        assert_eq!(
            (sp.auto_line(), sp.before(), sp.after()),
            (Some(480), Some(120), Some(240))
        );
        if let Some(dest) = std::env::var_os("DT_SPACING_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&source, dest.join("source.docx")).unwrap();
            std::fs::copy(&copy, dest.join("spaced.docx")).unwrap();
        }
    }
    #[test]
    fn split_mid_run_preserves_exact_bytes_and_indices() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let tables = w.parts[0].tables.clone();
        let sections = w.parts[0].sections.clone();
        assert_eq!(w.split_paragraph(0, 0, 3..3, "\n").unwrap(), 1);
        let p = &w.parts[0].paragraphs;
        assert_eq!(p[0].plain(), "Tiê");
        assert_eq!(p[1].plain(), "u đề Việt Nam");
        assert!(p[0].runs[0].style.bold && p[1].runs[0].style.bold && p[1].runs[1].style.italic);
        let expected = DOC.replace(
            "<q:t>Tiêu đề</q:t></q:r>",
            "<q:t>Tiê</q:t></q:r></q:p><q:p><q:r><q:rPr><q:b/></q:rPr><q:t>u đề</q:t></q:r>",
        );
        let out = save(&w).unwrap();
        assert_eq!(member(&out, MAIN), expected);
        assert_eq!(
            w.parts[0].tables[0].rows[0].cells[0]
                .paragraphs
                .iter()
                .map(|i| i - 1)
                .collect::<Vec<_>>(),
            tables[0].rows[0].cells[0].paragraphs
        );
        assert_eq!(
            w.parts[0].sections[0].end_paragraph,
            sections[0].end_paragraph.map(|i| i + 1)
        );
        assert_eq!(member(&out, "word/headerCustom.xml"), HEADER);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
    }
    #[test]
    fn split_strict_namespace_does_not_duplicate_ids_and_keeps_ppr() {
        let doc = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:z="http://schemas.microsoft.com/office/word/2010/wordml"><body><p z:paraId="12345678" z:textId="abcdef12" q:rsidR="00000001"><pPr><spacing q:line="360" q:lineRule="auto"/><jc q:val="center"/><rPr><b/></rPr></pPr><r><t>AáB</t></r></p><sectPr/></body></document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.split_paragraph(0, 0, 2..2, "\n").is_err()); // inside decomposed accent
        assert_eq!(save(&w).unwrap(), bytes);
        assert_eq!(w.split_paragraph(0, 0, 3..3, "\n").unwrap(), 1);
        let expected=doc.replace("<t>AáB</t></r></p>","<t>Aá</t></r></p><p q:rsidR=\"00000001\"><pPr><spacing q:line=\"360\" q:lineRule=\"auto\"/><jc q:val=\"center\"/><rPr><b/></rPr></pPr><r><t>B</t></r></p>");
        let saved = save(&w).unwrap();
        assert_eq!(member(&saved, MAIN), expected);
        assert_eq!(
            w.parts[0].paragraphs[1].alignment,
            Some(crate::composer::Align::Center)
        );
        assert_eq!(
            w.parts[0].paragraphs[1]
                .spacing
                .as_ref()
                .unwrap()
                .auto_line(),
            Some(360)
        );
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn paste_multiline_selection_and_empty_enter_keep_history() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let old = w.parts[0].paragraphs[0].plain();
        let chars = old.chars().collect::<Vec<_>>();
        let expected_first = chars[..2].iter().collect::<String>() + "Một";
        let expected_last = "Ba".to_owned() + &chars[10..].iter().collect::<String>();
        w.align_paragraph(0, 0, crate::composer::Align::Right)
            .unwrap();
        let before = save(&w).unwrap();
        assert_eq!(w.split_paragraph(0, 0, 2..10, "Một\r\nHai\rBa").unwrap(), 2);
        let p = &w.parts[0].paragraphs;
        assert_eq!(p[0].plain(), expected_first);
        assert_eq!(p[1].plain(), "Hai");
        assert_eq!(p[2].plain(), expected_last);
        assert!(
            p[1].runs[0].style.bold
                && p[2].runs[0].style.bold
                && p[2].runs.last().unwrap().style.italic
        );
        let paste = save(&w).unwrap();
        let end = w.parts[0].paragraphs[2].plain().chars().count();
        assert_eq!(w.split_paragraph(0, 2, end..end, "\n").unwrap(), 1);
        assert!(w.parts[0].paragraphs[3].editable());
        assert_eq!(w.parts[0].paragraphs[3].plain(), "");
        assert!(
            w.edit_paragraph(0, 3, "Mới".into(), Some(0..0), Some(3))
                .unwrap()
        );
        assert_eq!(w.parts[0].paragraphs[3].plain(), "Mới");
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&paste, MAIN));
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&before, MAIN));
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(w.parts[0].paragraphs[3].plain(), "Mới");
    }
    #[test]
    fn split_table_cell_and_header_preserves_other_structures() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let cell = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "Ô gộp")
            .unwrap();
        let original_table = w.parts[0].tables.clone();
        assert_eq!(w.split_paragraph(0, cell, 1..1, "\n").unwrap(), 1);
        assert_eq!(w.parts[0].paragraphs[cell].plain(), "Ô");
        assert_eq!(w.parts[0].paragraphs[cell + 1].plain(), " gộp");
        let new = &w.parts[0].tables[0].rows[0].cells[0];
        assert_eq!(new.span, original_table[0].rows[0].cells[0].span);
        assert_eq!(new.vertical, original_table[0].rows[0].cells[0].vertical);
        assert_eq!(new.paragraphs[..2], [cell, cell + 1]);
        assert_eq!(w.parts[0].tables[1].parent, original_table[1].parent);
        let h = w
            .parts
            .iter()
            .position(|p| {
                p.paragraphs
                    .first()
                    .is_some_and(|p| p.plain() == "Đầu trang")
            })
            .unwrap();
        assert_eq!(w.split_paragraph(h, 0, 0..0, "\n").unwrap(), 1);
        assert_eq!(w.parts[h].paragraphs[0].plain(), "");
        assert_eq!(w.parts[h].paragraphs[1].plain(), "Đầu trang");
        let out = save(&w).unwrap();
        assert_eq!(member(&out, "word/footer2.xml"), FOOTER);
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn split_rejects_unsafe_ids_sections_comments_and_spacing() {
        for doc in [
            DOC.replacen("<q:p>", "<q:p q:unknown=\"id\">", 1),
            DOC.replacen("<q:p>", "<q:p><!--keep--> ", 1),
            DOC.replacen("<q:p>", "<q:p><q:pPr><q:pageBreakBefore/></q:pPr>", 1),
            DOC.replacen("<q:p>", "<q:p><q:pPr><q:unknown/></q:pPr>", 1),
            DOC.replacen("<q:p>", "<q:p><q:pPr><q:spacing q:foo=\"1\"/></q:pPr>", 1),
            DOC.replace("Tiêu đề", "Tiêu đề "),
            DOC.replace(
                "<q:t>Tiêu đề</q:t>",
                "<q:t xml:space=\"default\">AB CD</q:t>",
            ),
        ] {
            let bytes = fixture(&doc, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            let caret = if doc.contains("AB CD") { 3 } else { 2 };
            assert!(
                w.split_paragraph(0, 0, caret..caret, "\n").is_err(),
                "{doc}"
            );
            assert!(!w.can_undo());
            assert_eq!(save(&w).unwrap(), bytes);
        }
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let section = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "Cuối phần")
            .unwrap();
        assert!(w.split_paragraph(0, section, 0..0, "\n").is_err());
        assert!(w.split_paragraph(0, 0, 0..0, "a\t\nb").is_err());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn imported_media_snapshot_survives_move_replacement_and_deletion() {
        use crate::composer::Target;
        use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.docx");
        let moved = dir.path().join("moved.docx");
        let copy = dir.path().join("copy.docx");
        let copy2 = dir.path().join("copy2.docx");
        let pic = dir.path().join("synthetic.png");
        // Incompressible synthetic pixels exercise a media-heavy file
        // without using any real/private document.
        let mut rng = 123456789u32;
        DynamicImage::ImageRgba8(RgbaImage::from_fn(640, 640, |_, _| {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            Rgba(rng.to_le_bytes())
        }))
        .save_with_format(&pic, ImageFormat::Png)
        .unwrap();
        let mut doc = crate::document::Document::new(120, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(Target::Paragraph(0), "Văn bản gốc".into());
        c.select_header();
        c.edit_text(c.active, "Đầu trang".into());
        c.active = Target::Paragraph(0);
        doc.insert_picture(&pic).unwrap();
        doc.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() > 1024 * 1024);
        let mut opened = crate::document::Document::open(121, &path).unwrap();
        std::fs::rename(&path, &moved).unwrap();
        std::fs::write(&path, b"Unrelated replacement").unwrap();
        let crate::document::Content::Word(w) = &mut opened.content else {
            panic!()
        };
        assert!(w.edit_run(0, 0, 0, "Nội dung mới".into()).unwrap());
        opened.save(&copy).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"Unrelated replacement");
        assert_eq!(std::fs::read(&moved).unwrap(), bytes);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(&moved).unwrap();
        std::fs::remove_file(&pic).unwrap();
        let crate::document::Content::Word(w) = &mut opened.content else {
            panic!()
        };
        assert!(w.edit_run(0, 0, 0, "Lần lưu tiếp".into()).unwrap());
        opened.save(&copy2).unwrap();
        for (file, expected) in [(&copy, "Nội dung mới"), (&copy2, "Lần lưu tiếp")] {
            let saved = std::fs::read(file).unwrap();
            let mut original = ZipArchive::new(Cursor::new(&bytes)).unwrap();
            let mut output = ZipArchive::new(Cursor::new(&saved)).unwrap();
            assert_eq!(original.len(), output.len());
            for i in 0..original.len() {
                let mut a = original.by_index(i).unwrap();
                let mut b = output.by_index(i).unwrap();
                let name = a.name().unwrap().into_owned();
                assert_eq!(name, b.name().unwrap());
                let mut x = vec![];
                let mut y = vec![];
                a.read_to_end(&mut x).unwrap();
                b.read_to_end(&mut y).unwrap();
                if name == MAIN {
                    assert_eq!(
                        String::from_utf8(y).unwrap(),
                        String::from_utf8(x)
                            .unwrap()
                            .replace("Văn bản gốc", expected)
                    );
                } else {
                    assert_eq!(x, y, "{name}");
                }
            }
            let crate::document::Content::Word(w) =
                crate::document::Document::open(122, file).unwrap().content
            else {
                panic!()
            };
            assert_eq!(w.parts[0].paragraphs[0].plain(), expected);
        }
    }
    #[test]
    fn join_split_at_run_boundary_exact_xml_and_history() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let caret = "Tiêu đề".chars().count();
        w.split_paragraph(0, 0, caret..caret, "\n").unwrap();
        let split = save(&w).unwrap();
        assert_eq!(w.join_paragraphs(0, 0).unwrap(), caret);
        let joined = save(&w).unwrap();
        assert_eq!(member(&joined, MAIN), DOC);
        assert_eq!(member(&joined, "word/headerCustom.xml"), HEADER);
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&split, MAIN));
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo() && w.redo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), DOC);
    }
    #[test]
    fn join_preserves_first_identity_and_interparagraph_whitespace() {
        let doc = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:q="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:z="http://schemas.microsoft.com/office/word/2010/wordml"><body><p z:paraId="12345678" q:rsidR="00000001"><pPr><spacing q:line="360" q:lineRule="auto"/></pPr><r><t>A</t></r></p>
  <p q:rsidR="00000001"><pPr><spacing q:line="360" q:lineRule="auto"/></pPr><r><rPr><b/></rPr><t>B</t></r></p><sectPr/></body></document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let expected = doc
            .replace(
                r#"</p>
  <p q:rsidR="00000001"><pPr><spacing q:line="360" q:lineRule="auto"/></pPr>"#,
                "",
            )
            .replace("</p><sectPr/>", "</p>\n  <sectPr/>");
        assert_eq!(w.join_paragraphs(0, 0).unwrap(), 1);
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
        assert!(w.parts[0].paragraphs[0].runs[1].style.bold);
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn join_cell_header_and_empty_paragraphs_preserves_structure() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let cell = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "Ô gộp")
            .unwrap();
        let tables = w.parts[0].tables.clone();
        w.split_paragraph(0, cell, 1..1, "\n").unwrap();
        assert_eq!(w.join_paragraphs(0, cell).unwrap(), 1);
        assert_eq!(w.parts[0].paragraphs[cell].plain(), "Ô gộp");
        assert_eq!(w.parts[0].tables, tables);
        let h = w
            .parts
            .iter()
            .position(|p| {
                p.paragraphs
                    .first()
                    .is_some_and(|p| p.plain() == "Đầu trang")
            })
            .unwrap();
        w.split_paragraph(h, 0, 0..0, "\n").unwrap();
        assert_eq!(w.join_paragraphs(h, 0).unwrap(), 0);
        assert_eq!(w.parts[h].paragraphs[0].plain(), "Đầu trang");
        assert_eq!(member(&save(&w).unwrap(), "word/footer2.xml"), FOOTER);
        for _ in 0..4 {
            assert!(w.undo());
        }
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn join_rejects_different_props_identity_protection_and_non_siblings() {
        let head = r#"<q:document xmlns:q="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:z="http://schemas.microsoft.com/office/word/2010/wordml"><q:body>"#;
        let tail = "<q:sectPr/></q:body></q:document>";
        for second in [
            r#"<q:p><q:pPr><q:jc q:val="right"/></q:pPr><q:r><q:t>B</q:t></q:r></q:p>"#,
            r#"<q:p z:paraId="12345678"><q:r><q:t>B</q:t></q:r></q:p>"#,
            r#"<q:p><q:bookmarkStart q:id="0" q:name="keep"/><q:r><q:t>B</q:t></q:r><q:bookmarkEnd q:id="0"/></q:p>"#,
            r#"<q:p><q:pPr><q:sectPr/></q:pPr><q:r><q:t>B</q:t></q:r></q:p>"#,
            r#"<!--keep--><q:p><q:r><q:t>B</q:t></q:r></q:p>"#,
            r#"<q:p><q:r><q:t>́B</q:t></q:r></q:p>"#,
        ] {
            let doc = format!("{head}<q:p><q:r><q:t>A</q:t></q:r></q:p>{second}{tail}");
            let bytes = fixture(&doc, None);
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(w.join_paragraphs(0, 0).is_err(), "{doc}");
            assert!(!w.can_undo());
            assert_eq!(save(&w).unwrap(), bytes);
        }
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let cell = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "Ô gộp")
            .unwrap();
        assert!(w.join_paragraphs(0, cell - 1).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn soft_break_insert_edit_remove_and_undo_preserve_styles() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let tables = w.parts[0].tables.clone();
        let sections = w.parts[0].sections.clone();
        assert_eq!(w.insert_soft_break(0, 0, 3..3).unwrap(), 0);
        let p = &w.parts[0].paragraphs[0];
        assert_eq!(p.plain(), "Tiê\nu đề Việt Nam");
        assert!(p.editable() && p.runs[1].soft_break && p.runs[1].style.bold);
        let split = save(&w).unwrap();
        assert_eq!(w.parts[0].tables, tables);
        assert_eq!(w.parts[0].sections, sections);
        assert!(
            w.edit_paragraph(0, 0, "Tiê\n!u đề Việt Nam".into(), Some(4..4), Some(5))
                .unwrap()
        );
        assert!(w.parts[0].paragraphs[0].runs[2].text.starts_with('!'));
        let edited = save(&w).unwrap();
        assert_eq!(member(&edited, "word/headerCustom.xml"), HEADER);
        assert_eq!(w.remove_soft_break(0, 0, 3).unwrap(), 3);
        assert_eq!(w.parts[0].paragraphs[0].plain(), "Tiê!u đề Việt Nam");
        let joined = save(&w).unwrap();
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&edited, MAIN));
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&split, MAIN));
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        for _ in 0..3 {
            assert!(w.redo());
        }
        assert_eq!(member(&save(&w).unwrap(), MAIN), member(&joined, MAIN));
    }
    #[test]
    fn inline_soft_break_edits_preserve_leaf_and_shared_rpr() {
        let doc = r#"<q:document xmlns:q="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><q:body><q:p><q:r><q:rPr><q:b/></q:rPr><q:t>AB</q:t><q:br q:type="textWrapping"/><q:t>CD</q:t></q:r></q:p><q:sectPr/></q:body></q:document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.parts[0].paragraphs[0].editable());
        assert_eq!(w.parts[0].paragraphs[0].plain(), "AB\nCD");
        assert!(
            w.edit_paragraph(0, 0, "AB!\nCD".into(), Some(2..2), Some(3))
                .unwrap()
        );
        assert!(
            w.edit_paragraph(0, 0, "AB!\n?CD".into(), Some(4..4), Some(5))
                .unwrap()
        );
        let before = save(&w).unwrap();
        let expected = doc
            .replace(">AB</q:t>", ">AB!</q:t>")
            .replace(">CD</q:t>", ">?CD</q:t>");
        assert_eq!(member(&before, MAIN), expected);
        assert!(
            w.edit_paragraph(0, 0, "ABCD".into(), Some(2..5), Some(2))
                .is_err()
        );
        assert!(w.edit_run(0, 0, 1, "oops".into()).is_err());
        assert!(
            w.format_range(0, 0, 2..4, StyleEdit::Underline(true))
                .is_err()
        );
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
        assert_eq!(w.remove_soft_break(0, 0, 3).unwrap(), 3);
        assert_eq!(
            member(&save(&w).unwrap(), MAIN),
            expected.replace(r#"<q:br q:type="textWrapping"/>"#, "")
        );
        assert!(w.undo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
        assert!(w.undo() && w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        for attr in [
            r#"q:clear="all""#,
            r#"q:unknown="thing""#,
            r#"q:type="page""#,
        ] {
            let source = doc.replace(r#"q:type="textWrapping""#, attr);
            let raw = fixture(&source, None);
            let mut x = WordDoc::open(raw.clone()).unwrap();
            assert!(!x.parts[0].paragraphs[0].editable());
            assert!(x.remove_soft_break(0, 0, 2).is_err());
            assert_eq!(save(&x).unwrap(), raw);
        }
    }
    #[test]
    fn terminal_and_consecutive_soft_breaks_have_writable_empty_lines() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let end = w.parts[0].paragraphs[0].plain().chars().count();
        w.insert_soft_break(0, 0, end..end).unwrap();
        w.insert_soft_break(0, 0, end + 1..end + 1).unwrap();
        let original = w.parts[0].paragraphs[0].plain();
        assert!(original.ends_with("\n\n"));
        let inserted = original.clone() + "X";
        assert!(
            w.edit_paragraph(0, 0, inserted, Some(end + 2..end + 2), Some(end + 3))
                .unwrap()
        );
        let expected = original[..original.len() - 1].to_owned() + "Y\nX";
        assert!(
            w.edit_paragraph(
                0,
                0,
                expected.clone(),
                Some(end + 1..end + 1),
                Some(end + 2)
            )
            .unwrap()
        );
        assert_eq!(w.parts[0].paragraphs[0].plain(), expected);
        // True Enter and join around existing standalone breaks.
        w.split_paragraph(0, 0, end + 2..end + 2, "\n").unwrap();
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            expected.chars().take(end + 2).collect::<String>()
        );
        w.join_paragraphs(0, 0).unwrap();
        assert_eq!(w.parts[0].paragraphs[0].plain(), expected);
        for _ in 0..6 {
            assert!(w.undo());
        }
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn imported_soft_break_gui_insert_type_delete_save_and_reopen() {
        use crate::composer::{Format, Target};
        use eframe::egui::{
            self, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.docx");
        let split = dir.path().join("soft.docx");
        let joined = dir.path().join("joined.docx");
        let mut doc = crate::document::Document::new(131, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(c.active, "ABCDEFGHIJKL".into());
        for (range, format) in [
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
            c.apply_ribbon(Format::default(), format, false);
        }
        c.selection = None;
        c.select_header();
        c.edit_text(c.active, "Đầu trang nguyên".into());
        c.active = Target::Paragraph(0);
        c.insert_table(1, 1);
        c.edit_text(Target::Cell(1, 0), "Bảng nguyên".into());
        doc.save(&source).unwrap();
        let bytes = std::fs::read(&source).unwrap();
        let mut doc = crate::document::Document::open(132, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events, modifiers| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 900.),
                )),
                events,
                modifiers,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!out.shapes.is_empty());
        };
        let widget = Id::new(("word-paragraph", 132u64, 0usize, 0usize, false));
        let focus = |doc: &mut crate::document::Document, caret| {
            render(doc, vec![], Modifiers::NONE);
            let mut state = TextEdit::load_state(&ctx, widget).unwrap();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            state.store(&ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
            render(doc, vec![], Modifiers::NONE);
        };
        let press = |doc: &mut crate::document::Document, key, modifiers| {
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
        focus(&mut doc, 6);
        press(&mut doc, Key::Enter, Modifiers::SHIFT);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEF\nGHIJKL",
            "{}",
            w.tool_notice
        );
        assert!(w.parts[0].paragraphs[0].editable());
        assert_eq!(
            TextEdit::load_state(&ctx, widget)
                .unwrap()
                .cursor
                .char_range()
                .unwrap()
                .primary
                .index,
            7
        );
        render(&mut doc, vec![Event::Text("!".into())], Modifiers::NONE);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEF\n!GHIJKL",
            "{}",
            w.tool_notice
        );
        doc.save(&split).unwrap();
        focus(&mut doc, 7);
        press(&mut doc, Key::Backspace, Modifiers::NONE);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEF!GHIJKL",
            "{}",
            w.tool_notice
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        focus(&mut doc, 6);
        press(&mut doc, Key::Delete, Modifiers::NONE);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEF!GHIJKL",
            "{}",
            w.tool_notice
        );
        doc.save(&joined).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo() && w.undo() && w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo() && w.redo() && w.redo());
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(w) = crate::document::Document::open(133, &split)
            .unwrap()
            .content
        else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[0].plain(), "ABCDEF\n!GHIJKL");
        assert!(w.parts[0].paragraphs[0].editable());
        if let Some(dest) = std::env::var_os("DT_SOFT_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            for (p, n) in [
                (&source, "source.docx"),
                (&split, "soft.docx"),
                (&joined, "joined.docx"),
            ] {
                std::fs::copy(p, dest.join(n)).unwrap();
            }
        }
    }
    #[test]
    fn imported_enter_and_multiline_paste_gui_save_reopen() {
        use crate::composer::{Format, Target};
        use eframe::egui::{
            self, Event, Id, Key, Modifiers, PointerButton, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.docx");
        let split = dir.path().join("split.docx");
        let pasted = dir.path().join("pasted.docx");
        let mut doc = crate::document::Document::new(81, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(c.active, "ABCDEFGHIJKL".into());
        for (range, format) in [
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
            c.apply_ribbon(Format::default(), format, false);
        }
        c.selection = None;
        c.select_header();
        c.edit_text(c.active, "Đầu trang nguyên".into());
        c.active = Target::Paragraph(0);
        c.insert_table(2, 2);
        c.edit_text(Target::Cell(1, 0), "Bảng nguyên".into());
        doc.save(&source).unwrap();
        let bytes = std::fs::read(&source).unwrap();
        let mut doc = crate::document::Document::open(82, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 850.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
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
        let widget = Id::new(("word-paragraph", 82u64, 0usize, 0usize, false));
        click(
            &mut doc,
            Id::new(("word-paragraph-rect", 82u64, 0usize, 0usize, false)),
        );
        ctx.memory_mut(|m| m.request_focus(widget));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(6))));
        state.store(&ctx, widget);
        render(&mut doc, RawInput::default());
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            },
        );
        render(&mut doc, RawInput::default());
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEF",
            "{}",
            w.tool_notice
        );
        assert_eq!(w.parts[0].paragraphs[1].plain(), "GHIJKL");
        let widget2 = Id::new(("word-paragraph", 82u64, 0usize, 1usize, false));
        assert!(ctx.memory(|m| m.has_focus(widget2)));
        assert!(doc.dirty);
        doc.save(&split).unwrap();
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Paste("Tiếng Việt\nMới".into())],
                ..Default::default()
            },
        );
        render(&mut doc, RawInput::default());
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[1].plain(),
            "Tiếng Việt",
            "{}",
            w.tool_notice
        );
        assert_eq!(w.parts[0].paragraphs[2].plain(), "MớiGHIJKL");
        assert_eq!(w.parts[0].paragraphs[3].plain(), "Bảng nguyên");
        assert!(ctx.memory(|m| m.has_focus(Id::new((
            "word-paragraph",
            82u64,
            0usize,
            2usize,
            false
        )))));
        doc.save(&pasted).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text("!".into())],
                ..Default::default()
            },
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[2].plain(), "Mới!GHIJKL");
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(
            member(&save(w).unwrap(), MAIN),
            member(&std::fs::read(&split).unwrap(), MAIN)
        );
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(
            member(&save(w).unwrap(), MAIN),
            member(&std::fs::read(&pasted).unwrap(), MAIN)
        );
        let crate::document::Content::Word(re) = crate::document::Document::open(83, &pasted)
            .unwrap()
            .content
        else {
            panic!()
        };
        assert_eq!(re.parts[0].paragraphs[2].plain(), "MớiGHIJKL");
        // Undo/redo reset structural focus. Exercise both boundary keys with
        // real GUI events, then verify the saved document and caret.
        render(&mut doc, RawInput::default());
        let focus = |doc: &mut crate::document::Document, idx: usize, caret: usize| {
            let widget = Id::new(("word-paragraph", 82u64, 0usize, idx, false));
            let mut state = TextEdit::load_state(&ctx, widget).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            state.store(&ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
            render(doc, RawInput::default());
        };
        let press = |doc: &mut crate::document::Document, key| {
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
        focus(&mut doc, 2, 0);
        press(&mut doc, Key::Backspace);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[1].plain(),
            "Tiếng ViệtMớiGHIJKL",
            "{}",
            w.tool_notice
        );
        assert!(ctx.memory(|m| m.has_focus(widget2)));
        assert_eq!(
            TextEdit::load_state(&ctx, widget2)
                .unwrap()
                .cursor
                .char_range()
                .unwrap()
                .primary
                .index,
            "Tiếng Việt".chars().count()
        );
        focus(&mut doc, 0, 6);
        press(&mut doc, Key::Delete);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEFTiếng ViệtMớiGHIJKL",
            "{}",
            w.tool_notice
        );
        assert_eq!(w.parts[0].paragraphs[1].plain(), "Bảng nguyên");
        assert!(ctx.memory(|m| m.has_focus(widget)));
        assert_eq!(
            TextEdit::load_state(&ctx, widget)
                .unwrap()
                .cursor
                .char_range()
                .unwrap()
                .primary
                .index,
            6
        );
        let joined = dir.path().join("joined.docx");
        doc.save(&joined).unwrap();
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text("!".into())],
                ..Default::default()
            },
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            "ABCDEF!Tiếng ViệtMớiGHIJKL"
        );
        assert!(w.undo() && w.undo() && w.undo());
        assert_eq!(
            member(&save(w).unwrap(), MAIN),
            member(&std::fs::read(&pasted).unwrap(), MAIN)
        );
        assert!(w.redo() && w.redo());
        assert_eq!(
            member(&save(w).unwrap(), MAIN),
            member(&std::fs::read(&joined).unwrap(), MAIN)
        );
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(re) = crate::document::Document::open(84, &joined)
            .unwrap()
            .content
        else {
            panic!()
        };
        assert_eq!(
            re.parts[0].paragraphs[0].plain(),
            "ABCDEFTiếng ViệtMớiGHIJKL"
        );
        if let Some(dest) = std::env::var_os("DT_SPLIT_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&source, dest.join("source.docx")).unwrap();
            std::fs::copy(&split, dest.join("split.docx")).unwrap();
            std::fs::copy(&pasted, dest.join("pasted.docx")).unwrap();
            std::fs::copy(&joined, dest.join("joined.docx")).unwrap();
        }
    }
    #[test]
    fn imported_split_focus_crosses_group_and_grid_without_stale_indices() {
        use crate::composer::Target;
        use eframe::egui::{
            self, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("many.docx");
        let mut doc = crate::document::Document::new(91, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        for i in 0..30 {
            if i > 0 {
                assert!(c.insert_para());
            }
            assert!(c.edit_text(c.active, format!("Đoạn {}", i + 1)));
        }
        c.insert_table(1, 2);
        c.edit_text(Target::Cell(30, 0), "ABCD".into());
        c.edit_text(Target::Cell(30, 1), "Nguyên".into());
        doc.save(&source).unwrap();
        let mut doc = crate::document::Document::open(92, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1100., 2200.),
                )),
                events,
                ..Default::default()
            };
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        let focus = |doc: &mut crate::document::Document, idx, grid, caret| {
            render(doc, vec![]);
            let widget = Id::new(("word-paragraph", 92u64, 0usize, idx, grid));
            let mut state = TextEdit::load_state(&ctx, widget).unwrap();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(caret))));
            state.store(&ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
            render(doc, vec![]);
        };
        let enter = |doc: &mut crate::document::Document, modifiers| {
            render(
                doc,
                vec![Event::Key {
                    key: Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
            );
            render(doc, vec![]);
        };
        focus(&mut doc, 29usize, false, "Đoạn 30".chars().count());
        enter(&mut doc, Modifiers::SHIFT);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs.len(), 32);
        assert_eq!(w.parts[0].paragraphs[29].plain(), "Đoạn 30\n");
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        render(&mut doc, vec![]);
        focus(&mut doc, 29usize, false, "Đoạn 30".chars().count());
        enter(&mut doc, Modifiers::NONE);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.page, 1);
        assert_eq!(w.parts[0].paragraphs[30].plain(), "");
        render(&mut doc, vec![Event::Text("Mới".into())]);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[30].plain(), "Mới");
        w.table_view = Some(0);
        w.format_target = None;
        focus(&mut doc, 31usize, true, 2);
        enter(&mut doc, Modifiers::NONE);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[31].plain(), "AB");
        assert_eq!(w.parts[0].paragraphs[32].plain(), "CD");
        assert_eq!(w.parts[0].paragraphs[33].plain(), "Nguyên");
        assert_eq!(
            w.parts[0].tables[0].rows[0].cells[0].paragraphs,
            vec![31, 32]
        );
        assert_eq!(w.parts[0].tables[0].rows[0].cells[1].paragraphs, vec![33]);
        assert!(ctx.memory(|m| m.has_focus(Id::new((
            "word-paragraph",
            92u64,
            0usize,
            32usize,
            true
        )))));
        let backspace = |doc: &mut crate::document::Document| {
            render(
                doc,
                vec![Event::Key {
                    key: Key::Backspace,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
            render(doc, vec![]);
        };
        backspace(&mut doc);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[31].plain(),
            "ABCD",
            "{}",
            w.tool_notice
        );
        assert_eq!(w.parts[0].tables[0].rows[0].cells[0].paragraphs, vec![31]);
        assert_eq!(w.parts[0].tables[0].rows[0].cells[1].paragraphs, vec![32]);
        // Normal deletion inside a paragraph must not join adjacent cells.
        focus(&mut doc, 31usize, true, 2);
        backspace(&mut doc);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[31].plain(), "ACD");
        assert!(w.undo());
        // Cross-cell separator is not a paragraph break; reject it.
        render(&mut doc, vec![]);
        focus(&mut doc, 32usize, true, 0);
        backspace(&mut doc);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[31].plain(), "ABCD");
        assert_eq!(w.parts[0].paragraphs[32].plain(), "Nguyên");
        assert!(!w.tool_notice.is_empty());
        w.table_view = None;
        w.page = 1;
        focus(&mut doc, 30usize, false, 0);
        backspace(&mut doc);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.page, 0);
        assert_eq!(
            w.parts[0].paragraphs[29].plain(),
            "Đoạn 30Mới",
            "{}",
            w.tool_notice
        );
        assert_eq!(w.parts[0].paragraphs[30].plain(), "ABCD");
    }
    #[test]
    fn imported_partial_format_gui_cross_runs_save_and_reopen() {
        imported_format_selection_gui(false);
    }
    #[test]
    fn imported_font_gui_cross_runs_save_and_reopen() {
        imported_format_selection_gui(true);
    }
    fn imported_format_selection_gui(font: bool) {
        use crate::composer::{Format, Target};
        use eframe::egui::{
            self, Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.docx");
        let copy = dir
            .path()
            .join(if font { "font.docx" } else { "partial.docx" });
        let mut doc = crate::document::Document::new(61, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(c.active, "ABCDEFGHIJKL".into());
        for (range, format) in [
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
            c.apply_ribbon(Format::default(), format, false);
        }
        c.selection = None;
        c.select_header();
        c.edit_text(c.active, "Đầu trang nguyên".into());
        c.active = Target::Paragraph(0);
        c.insert_table(2, 2);
        c.edit_text(Target::Cell(1, 0), "Bảng nguyên".into());
        doc.save(&source).unwrap();
        let bytes = std::fs::read(&source).unwrap();
        let mut doc = crate::document::Document::open(62, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 850.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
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
        click(
            &mut doc,
            Id::new(("word-paragraph-rect", 62u64, 0usize, 0usize, false)),
        );
        let widget = Id::new(("word-paragraph", 62u64, 0usize, 0usize, false));
        ctx.memory_mut(|m| m.request_focus(widget));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(2), CCursor::new(6))));
        state.store(&ctx, widget);
        render(&mut doc, RawInput::default());
        if font {
            click(&mut doc, Id::new(("word-font-menu", 62u64)));
            click(&mut doc, Id::new(("word-font-choice", 62u64, 1usize)));
        } else {
            click(&mut doc, Id::new(("word-format", 62u64, "U")));
        }
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        let r = &w.parts[0].paragraphs[0].runs;
        assert_eq!(
            r.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
            vec!["AB", "CD", "EF", "GH", "IJKL"]
        );
        assert_eq!(
            r.iter().map(|r| r.style.underline).collect::<Vec<_>>(),
            if font {
                vec![false, false, false, false, true]
            } else {
                vec![false, true, true, false, true]
            }
        );
        assert_eq!(
            r.iter().map(|r| r.style.font).collect::<Vec<_>>(),
            if font {
                vec![Some(0), Some(1), Some(1), Some(0), Some(0)]
            } else {
                vec![Some(0); 5]
            }
        );
        assert!(r[0].style.bold && r[1].style.bold && r[2].style.italic && r[3].style.italic);
        assert!(doc.dirty);
        doc.save(&copy).unwrap();
        let aligned = dir.path().join("aligned.docx");
        if font {
            // Click back into the paragraph with a collapsed cursor, then
            // change the paragraph alignment via the real toolbar.
            click(
                &mut doc,
                Id::new(("word-paragraph-rect", 62u64, 0usize, 0usize, false)),
            );
            ctx.memory_mut(|m| m.request_focus(widget));
            let mut state = TextEdit::load_state(&ctx, widget).unwrap();
            state
                .cursor
                .set_char_range(Some(CCursorRange::two(CCursor::new(3), CCursor::new(3))));
            state.store(&ctx, widget);
            render(&mut doc, RawInput::default());
            click(&mut doc, Id::new(("word-align", 62u64, "Giữa")));
            let crate::document::Content::Word(w) = &doc.content else {
                panic!()
            };
            assert_eq!(
                w.parts[0].paragraphs[0].alignment,
                Some(crate::composer::Align::Center)
            );
            assert!(doc.dirty);
            doc.save(&aligned).unwrap();
        }
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        if font {
            assert!(w.undo());
            assert_eq!(
                member(&save(w).unwrap(), MAIN),
                member(&std::fs::read(&copy).unwrap(), MAIN)
            );
        }
        assert!(w.undo());
        assert_eq!(save(w).unwrap(), bytes);
        assert!(w.redo());
        if font {
            assert!(w.redo());
        }
        let crate::document::Content::Word(w) =
            crate::document::Document::open(63, &copy).unwrap().content
        else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[0].plain(), "ABCDEFGHIJKL");
        assert_eq!(w.parts[0].paragraphs[0].runs.len(), 5);
        if font {
            assert_eq!(w.parts[0].paragraphs[0].runs[1].style.font, Some(1));
        }
        if let Some(dest) = std::env::var_os(if font {
            "DT_FONT_SMOKE_DIR"
        } else {
            "DT_PARTIAL_FORMAT_SMOKE_DIR"
        }) {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&source, dest.join("source.docx")).unwrap();
            std::fs::copy(
                &copy,
                dest.join(if font { "font.docx" } else { "partial.docx" }),
            )
            .unwrap();
            if font {
                std::fs::copy(&aligned, dest.join("aligned.docx")).unwrap();
            }
        }
    }
    #[test]
    fn direct_format_whole_runs_preserves_other_xml_and_undo_with_text() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let first = "Tiêu đề".chars().count();
        let len = w.parts[0].paragraphs[0].plain().chars().count();
        assert!(
            !w.format_range(0, 0, 0..first, StyleEdit::Bold(true))
                .unwrap()
        );
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(
            w.format_range(0, 0, 0..len, StyleEdit::Underline(true))
                .unwrap()
        );
        assert!(
            w.format_range(0, 0, 0..first, StyleEdit::Bold(false))
                .unwrap()
        );
        assert!(
            w.format_range(0, 0, first..len, StyleEdit::Size(36))
                .unwrap()
        );
        assert!(
            w.format_range(0, 0, first..len, StyleEdit::Color([0x12, 0x34, 0x56]))
                .unwrap()
        );
        assert!(w.edit_run(0, 0, 0, "Tiêu đề mới".into()).unwrap());
        let saved = save(&w).unwrap();
        let actual = member(&saved, MAIN);
        let expected = DOC
            .replace(
                "<q:rPr><q:b/></q:rPr>",
                &format!(
                    "<q:rPr>{}{}</q:rPr>",
                    StyleEdit::Bold(false).xml(std::str::from_utf8(W_NS).unwrap()),
                    StyleEdit::Underline(true).xml(std::str::from_utf8(W_NS).unwrap())
                ),
            )
            .replace(
                "<q:rPr><q:i/></q:rPr>",
                &format!(
                    "<q:rPr><q:i/>{}{}{}</q:rPr>",
                    StyleEdit::Color([0x12, 0x34, 0x56]).xml(std::str::from_utf8(W_NS).unwrap()),
                    StyleEdit::Size(36).xml(std::str::from_utf8(W_NS).unwrap()),
                    StyleEdit::Underline(true).xml(std::str::from_utf8(W_NS).unwrap())
                ),
            )
            .replace("<q:t>Tiêu đề</q:t>", "<q:t>Tiêu đề mới</q:t>");
        assert_eq!(actual, expected);
        let mut reopened = WordDoc::open(saved.clone()).unwrap();
        let runs = &reopened.parts[0].paragraphs[0].runs;
        assert!(!runs[0].style.bold && runs[0].style.underline);
        assert!(runs[1].style.italic && runs[1].style.underline);
        assert_eq!(runs[1].style.half_points, Some(36));
        assert_eq!(runs[1].style.color, Some([0x12, 0x34, 0x56]));
        // A property generated with a local namespace can be formatted again.
        assert!(
            reopened
                .format_range(
                    0,
                    0,
                    0.."Tiêu đề mới".chars().count(),
                    StyleEdit::Bold(true)
                )
                .unwrap()
        );
        assert!(
            WordDoc::open(save(&reopened).unwrap()).unwrap().parts[0].paragraphs[0].runs[0]
                .style
                .bold
        );
        let archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        for name in archive
            .file_names()
            .map(|n| n.unwrap().into_owned())
            .filter(|n| n != MAIN)
        {
            assert_eq!(member(&bytes, &name), member(&saved, &name));
        }
        for _ in 0..5 {
            assert!(w.undo());
        }
        assert_eq!(save(&w).unwrap(), bytes);
        for _ in 0..5 {
            assert!(w.redo());
        }
        assert_eq!(member(&save(&w).unwrap(), MAIN), actual);
    }
    #[test]
    fn style_format_absent_and_empty_rpr_strict_and_default_namespaces() {
        let doc = r#"<document xmlns="http://purl.oclc.org/ooxml/wordprocessingml/main"><body><p><r><t>Alpha</t></r><r><rPr/><t>Beta</t></r></p><sectPr/></body></document>"#;
        let bytes = fixture(doc, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.format_range(0, 0, 0..9, StyleEdit::Bold(true)).unwrap());
        assert!(w.edit_run(0, 0, 0, " Alpha ".into()).unwrap());
        let saved = save(&w).unwrap();
        let b = StyleEdit::Bold(true).xml(std::str::from_utf8(W_STRICT).unwrap());
        let expected=doc.replace("<r><t>Alpha</t>",&format!(r#"<r><dtw:rPr xmlns:dtw="{}">{b}</dtw:rPr><t xml:space="preserve"> Alpha </t>"#,std::str::from_utf8(W_STRICT).unwrap())).replace("<rPr/>",&format!("<rPr>{b}</rPr>"));
        assert_eq!(member(&saved, MAIN), expected);
        let reopened = WordDoc::open(saved).unwrap();
        assert!(
            reopened.parts[0].paragraphs[0]
                .runs
                .iter()
                .all(|r| r.style.bold)
        );
        assert_eq!(reopened.parts[0].paragraphs[0].plain(), " Alpha Beta");
    }
    #[test]
    fn style_rejects_partial_multi_text_and_unknown_property_without_mutation() {
        let body = DOC.replace(
            "<q:b/>",
            r#"<q:b/><q:color q:val="FF0000" q:themeColor="accent1"/>"#,
        );
        let bytes = fixture(&body, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.format_range(0, 0, 1..3, StyleEdit::Bold(false)).is_err());
        assert!(
            w.format_range(
                0,
                0,
                0.."Tiêu đề".chars().count(),
                StyleEdit::Color([0, 0, 0])
            )
            .is_err()
        );
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
        let multi = body.replace("<q:t>Tiêu đề</q:t>", "<q:t>Tiêu </q:t><q:t>đề</q:t>");
        let bytes = fixture(&multi, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(
            w.format_range(0, 0, 0.."Tiêu ".chars().count(), StyleEdit::Italic(true))
                .is_err()
        );
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(!w.can_undo());
        let lock = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.has_equation)
            .unwrap();
        assert!(
            w.format_range(0, lock, 0..2, StyleEdit::Bold(true))
                .is_err()
        );
    }
    #[test]
    fn imported_format_gui_select_runs_click_ribbon_save_and_reopen() {
        use crate::composer::{Format, Target};
        use eframe::egui::{
            self, Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.docx");
        let copy = dir.path().join("formatted.docx");
        let mut doc = crate::document::Document::new(51, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(c.active, "ABCDEFGHIJKL".into());
        for (range, format) in [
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
            c.apply_ribbon(Format::default(), format, false);
        }
        c.selection = None;
        c.select_header();
        c.edit_text(c.active, "Đầu trang nguyên".into());
        c.active = Target::Paragraph(0);
        c.insert_table(2, 2);
        c.edit_text(Target::Cell(1, 0), "Bảng nguyên".into());
        doc.save(&source).unwrap();
        let bytes = std::fs::read(&source).unwrap();
        let mut doc = crate::document::Document::open(52, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 850.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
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
        let select = |doc: &mut crate::document::Document, start, end| {
            click(
                doc,
                Id::new(("word-paragraph-rect", 52u64, 0usize, 0usize, false)),
            );
            let widget = Id::new(("word-paragraph", 52u64, 0usize, 0usize, false));
            ctx.memory_mut(|m| m.request_focus(widget));
            let mut state = TextEdit::load_state(&ctx, widget).unwrap();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(start),
                CCursor::new(end),
            )));
            state.store(&ctx, widget);
            render(doc, RawInput::default());
        };
        select(&mut doc, 1, 3);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert!(w.style_runs(0, 0, 1..3, StyleKind::Bold).is_ok());
        click(&mut doc, Id::new(("word-format-expand", 52u64)));
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.format_target, Some((0, 0, 0..4, false)));
        assert!(!doc.dirty);
        select(&mut doc, 0, 8);
        click(&mut doc, Id::new(("word-format", 52u64, "B")));
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(
            w.parts[0].paragraphs[0].runs[0].style.bold
                && w.parts[0].paragraphs[0].runs[1].style.bold
        );
        select(&mut doc, 8, 12);
        click(&mut doc, Id::new(("word-format", 52u64, "U")));
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(!w.parts[0].paragraphs[0].runs[2].style.underline);
        assert!(w.format_range(0, 0, 8..12, StyleEdit::Size(36)).unwrap());
        assert!(
            w.format_range(0, 0, 8..12, StyleEdit::Color([192, 0, 0]))
                .unwrap()
        );
        doc.save(&copy).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        for _ in 0..4 {
            assert!(w.undo());
        }
        assert_eq!(save(w).unwrap(), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        let crate::document::Content::Word(w) =
            crate::document::Document::open(53, &copy).unwrap().content
        else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[0].plain(), "ABCDEFGHIJKL");
        let r = &w.parts[0].paragraphs[0].runs;
        assert!(r[0].style.bold && r[1].style.bold && r[1].style.italic);
        assert!(!r[2].style.underline);
        assert_eq!(r[2].style.half_points, Some(36));
        assert_eq!(r[2].style.color, Some([192, 0, 0]));
        if let Some(dest) = std::env::var_os("DT_FORMAT_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&source, dest.join("source.docx")).unwrap();
            std::fs::copy(&copy, dest.join("formatted.docx")).unwrap();
        }
    }
    #[test]
    fn continuous_paragraph_edit_maps_selection_to_original_runs_and_history() {
        let body = DOC.replace("Tiêu đề", "aaaa").replace(" Việt Nam", "aaaa");
        let bytes = fixture(&body, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.parts[0].paragraphs[0].runs[0].style.bold);
        assert!(w.parts[0].paragraphs[0].runs[1].style.italic);
        assert!(
            !w.edit_paragraph(0, 0, "aaaaaaaa".into(), None, None)
                .unwrap()
        );
        assert_eq!(save(&w).unwrap(), bytes);
        // Backspace on the first character of run 2, not an arbitrary
        // matching 'a' in run 1 or at the end of the paragraph.
        assert!(
            w.edit_paragraph(0, 0, "aaaaaaa".into(), Some(5..5), Some(4))
                .unwrap()
        );
        assert_eq!(
            w.parts[0].paragraphs[0]
                .runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>(),
            vec!["aaaa", "aaa"]
        );
        assert!(w.undo());
        assert!(
            w.edit_paragraph(0, 0, "aaViệt 🇻🇳aa".into(), Some(2..6), Some(9))
                .unwrap()
        );
        assert_eq!(w.parts[0].paragraphs[0].runs[0].text, "aaViệt 🇻🇳");
        assert_eq!(w.parts[0].paragraphs[0].runs[1].text, "aa");
        let edited = save(&w).unwrap();
        let expected = body
            .replace("<q:t>aaaa</q:t>", "<q:t>aaViệt 🇻🇳</q:t>")
            .replace("xml:space=\"preserve\">aaaa", "xml:space=\"preserve\">aa");
        assert_eq!(member(&edited, MAIN), expected);
        let reopened = WordDoc::open(edited.clone()).unwrap();
        assert_eq!(reopened.parts[0].paragraphs[0].plain(), "aaViệt 🇻🇳aa");
        assert!(reopened.parts[0].paragraphs[0].runs[0].style.bold);
        assert!(reopened.parts[0].paragraphs[0].runs[1].style.italic);
        let a = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        for name in a
            .file_names()
            .map(|n| n.unwrap().into_owned())
            .filter(|n| n != MAIN)
        {
            assert_eq!(member(&bytes, &name), member(&edited, &name), "{name}");
        }
        assert!(w.undo());
        assert_eq!(save(&w).unwrap(), bytes);
        assert!(w.redo());
        assert_eq!(member(&save(&w).unwrap(), MAIN), expected);
        // Removing all content retains each original run and rPr.
        let len = w.parts[0].paragraphs[0].plain().chars().count();
        assert!(
            w.edit_paragraph(0, 0, "".into(), Some(0..len), Some(0))
                .unwrap()
        );
        let blank = WordDoc::open(save(&w).unwrap()).unwrap();
        assert_eq!(blank.parts[0].paragraphs[0].runs.len(), 2);
        assert_eq!(blank.parts[0].paragraphs[0].plain(), "");
        assert!(blank.parts[0].paragraphs[0].runs[0].style.bold);
    }
    #[test]
    fn direct_run_style_preview_ignores_nested_history_and_explicit_off() {
        let source=DOC.replace("<q:b/>",r#"<q:b q:val="0"/><q:i/><q:u q:val="none"/><q:sz q:val="36"/><q:color q:val="1234AB"/><q:rPrChange><q:rPr><q:b/><q:sz q:val="60"/></q:rPr></q:rPrChange>"#);
        let w = WordDoc::open(fixture(&source, None)).unwrap();
        let style = w.parts[0].paragraphs[0].runs[0].style;
        assert!(!style.bold && style.italic && !style.underline);
        assert_eq!(style.half_points, Some(36));
        assert_eq!(style.color, Some([0x12, 0x34, 0xab]));
        assert_eq!(member(&save(&w).unwrap(), MAIN), source);
    }
    #[test]
    fn continuous_edit_rejects_atomic_space_and_protected_structures() {
        let body = DOC.replace("Tiêu đề", "AB").replace(
            "xml:space=\"preserve\"> Việt Nam",
            "xml:space=\"default\">XY Z",
        );
        let bytes = fixture(&body, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(
            w.edit_paragraph(0, 0, "A! Z".into(), Some(1..4), Some(2))
                .is_err()
        );
        assert!(!w.can_undo());
        assert_eq!(save(&w).unwrap(), bytes);
        for value in ["A\nB", "A\tB", "A\u{0000}B"] {
            assert!(w.edit_paragraph(0, 0, value.into(), None, None).is_err());
        }
        let locked = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.has_equation)
            .unwrap();
        assert!(
            w.edit_paragraph(0, locked, "không được đè".into(), None, None)
                .is_err()
        );
        assert_eq!(save(&w).unwrap(), bytes);
        w.locked_reason = Some("protected".into());
        assert!(w.edit_paragraph(0, 0, "new".into(), None, None).is_err());
        assert_eq!(save(&w).unwrap(), bytes);
    }
    #[test]
    fn imported_continuous_gui_cross_run_save_copy_and_reopen() {
        use crate::composer::{Format, Target};
        use eframe::egui::{
            self, Event, Id, Modifiers, PointerButton, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.docx");
        let copy = dir.path().join("edited.docx");
        let mut doc = crate::document::Document::new(42, "docx").unwrap();
        let crate::document::Content::Composer(c) = &mut doc.content else {
            panic!()
        };
        c.edit_text(c.active, "ABCDEFGHIJKL".into());
        for (range, format) in [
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
            c.apply_ribbon(Format::default(), format, false);
        }
        c.selection = None;
        c.select_header();
        c.edit_text(c.active, "Đầu trang gốc".into());
        c.select_footer();
        c.edit_text(c.active, "Chân trang gốc".into());
        c.toggle_page_number();
        c.active = Target::Paragraph(0);
        c.insert_table(2, 2);
        c.edit_text(Target::Cell(1, 0), "Nội dung ô".into());
        doc.save(&source).unwrap();
        let bytes = std::fs::read(&source).unwrap();
        let mut doc = crate::document::Document::open(43, &source).unwrap();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, mut input: RawInput| {
            input.screen_rect = Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100., 850.),
            ));
            let result = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!result.shapes.is_empty());
        };
        render(&mut doc, RawInput::default());
        render(&mut doc, RawInput::default());
        let pos = ctx
            .data(|d| {
                d.get_temp::<Rect>(Id::new((
                    "word-paragraph-rect",
                    43u64,
                    0usize,
                    0usize,
                    false,
                )))
            })
            .unwrap()
            .center();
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
        let widget = Id::new(("word-paragraph", 43u64, 0usize, 0usize, false));
        assert!(ctx.memory(|m| m.has_focus(widget)));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(2), CCursor::new(6))));
        state.store(&ctx, widget);
        render(
            &mut doc,
            RawInput {
                events: vec![Event::Text("Tiếng Việt 🇻🇳".into())],
                ..Default::default()
            },
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[0].plain(), "ABTiếng Việt 🇻🇳GHIJKL");
        assert_eq!(
            w.parts[0].paragraphs[0]
                .runs
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>(),
            vec!["ABTiếng Việt 🇻🇳", "GH", "IJKL"]
        );
        assert!(doc.dirty);
        doc.save(&copy).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(w.parts[0].paragraphs[0].plain(), "ABCDEFGHIJKL");
        assert!(w.redo());
        assert_eq!(w.parts[0].paragraphs[0].plain(), "ABTiếng Việt 🇻🇳GHIJKL");
        let crate::document::Content::Word(w) =
            crate::document::Document::open(44, &copy).unwrap().content
        else {
            panic!()
        };
        assert_eq!(w.parts[0].paragraphs[0].plain(), "ABTiếng Việt 🇻🇳GHIJKL");
        assert!(w.parts[0].paragraphs[0].runs[0].style.bold);
        assert!(w.parts[0].paragraphs[0].runs[1].style.italic);
        assert!(w.parts[0].paragraphs[0].runs[2].style.underline);
        if let Some(dest) = std::env::var_os("DT_IMPORTED_SMOKE_DIR") {
            let dest = std::path::PathBuf::from(dest);
            std::fs::copy(&source, dest.join("source.docx")).unwrap();
            std::fs::copy(&copy, dest.join("edited.docx")).unwrap();
        }
    }
    #[test]
    fn table_and_section_index_survives_edit_save_reopen() {
        let mut w = WordDoc::open(fixture(DOC, None)).unwrap();
        let p = &w.parts[0];
        assert_eq!(p.tables.len(), 2);
        let outer = &p.tables[0];
        assert_eq!(outer.widths, vec![3000, 3000]);
        let cell = &outer.rows[0].cells[0];
        assert_eq!(cell.span, 2);
        assert_eq!(cell.vertical.as_deref(), Some("restart"));
        assert_eq!(p.tables[1].parent, Some((0, 0, 0)));
        let idx = p.tables[1].rows[0].cells[0].paragraphs[0];
        assert_eq!(p.paragraphs[idx].plain(), "Ô lồng");
        assert_eq!(p.sections.len(), 2);
        assert_eq!(p.sections[0].size, Some((11906, 16838)));
        assert_eq!(p.sections[0].references[0].2, "rH");
        assert_eq!(w.section_part("headerReference", "rH"), Some(1));
        assert_eq!(w.section_part("footerReference", "rF"), Some(2));
        assert_eq!(w.section_part("footerReference", "rH"), None);
        assert_eq!(p.sections[1].margins, [Some(1440), None, Some(1440), None]);
        w.edit_run(0, idx, 0, "Sửa ô lồng".into()).unwrap();
        let reopened = WordDoc::open(save(&w).unwrap()).unwrap();
        assert_eq!(reopened.parts[0].tables, w.parts[0].tables);
        assert_eq!(reopened.parts[0].sections, w.parts[0].sections);
        assert_eq!(reopened.parts[0].paragraphs[idx].plain(), "Sửa ô lồng");
        assert!(w.undo());
        assert_eq!(w.parts[0].paragraphs[idx].plain(), "Ô lồng");
    }
    #[test]
    fn imported_grid_view_entry_and_copy_save() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.docx");
        let dest = dir.path().join("copy.docx");
        let bytes = fixture(DOC, None);
        std::fs::write(&source, &bytes).unwrap();
        let mut document = crate::document::Document::open(5, &source).unwrap();
        let crate::document::Content::Word(w) = &mut document.content else {
            panic!()
        };
        w.table_view = Some(0);
        w.show_sections = true;
        let idx = w.parts[0].tables[0].rows[0].cells[0].paragraphs[0];
        let ctx = eframe::egui::Context::default();
        for table in [0, 1] {
            let crate::document::Content::Word(w) = &mut document.content else {
                panic!()
            };
            w.table_view = Some(table);
            let view = ctx.run(eframe::egui::RawInput::default(), |ctx| {
                crate::view::document(ctx, &mut document, 1., true).unwrap()
            });
            assert!(!view.shapes.is_empty());
        }
        let crate::document::Content::Word(w) = &mut document.content else {
            panic!()
        };
        w.table_view = Some(0);
        let _ = ctx.run(eframe::egui::RawInput::default(), |ctx| {
            crate::view::document(ctx, &mut document, 1., true).unwrap()
        });
        use eframe::egui::{
            Event, Id, RawInput, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let field = ctx
            .data(|data| data.get_temp::<Id>(Id::new(("grid-test", 5u64, 0usize, idx, 0usize))))
            .unwrap();
        ctx.memory_mut(|mem| mem.request_focus(field));
        let mut state = TextEdit::load_state(&ctx, field).unwrap();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(0),
            CCursor::new("Ô gộp".chars().count()),
        )));
        state.store(&ctx, field);
        let _ = ctx.run(
            RawInput {
                events: vec![Event::Text("Ô gộp sửa".into())],
                ..Default::default()
            },
            |ctx| crate::view::document(ctx, &mut document, 1., true).unwrap(),
        );
        assert!(
            document.dirty,
            "editing through the grid field must set the dirty flag"
        );
        document.save(&dest).unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), bytes);
        let crate::document::Content::Word(reopened) =
            crate::document::Document::open(6, &dest).unwrap().content
        else {
            panic!()
        };
        assert_eq!(reopened.parts[0].paragraphs[idx].plain(), "Ô gộp sửa");
        assert_eq!(reopened.parts[0].tables[0].rows[0].cells[0].span, 2);
        assert_eq!(reopened.parts[0].tables[1].parent, Some((0, 0, 0)));
    }
    #[test]
    fn untouched_docx_is_exact_zip_copy() {
        let bytes = fixture(DOC, None);
        let w = WordDoc::open(bytes.clone()).unwrap();
        assert_eq!(save(&w).unwrap(), bytes);
        assert_eq!(w.parts.len(), 3);
        assert_eq!(w.parts[1].title, "Đầu trang · headerCustom.xml");
    }
    #[test]
    fn changes_only_target_text_nodes_and_preserves_tables_sections_headers_footers() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let p = find_mut(&mut w.parts[0], "Tiêu đề Việt Nam");
        assert_eq!(p.runs.len(), 2);
        p.runs[0].text = "Tiêu đề mới & <2027>".into();
        let p = find_mut(&mut w.parts[0], "Ô gộp");
        assert!(p.location.contains("Bảng 1 · hàng 1 · ô 1"));
        p.runs[0].text = " Ô gộp mới ".into();
        let p = find_mut(&mut w.parts[0], "Ô lồng");
        assert!(p.location.contains("cấp 2"));
        p.runs[0].text = "Ô lồng mới".into();
        find_mut(&mut w.parts[0], "Cuối phần").runs[0].text = "Cuối phần mới".into();
        w.parts[1].paragraphs[0].runs[0].text = "Header mới".into();
        w.parts[2].paragraphs[0].runs[0].text = "Footer mới".into();
        let out = save(&w).unwrap();
        let expected = DOC
            .replace("Tiêu đề</q:t>", "Tiêu đề mới &amp; &lt;2027&gt;</q:t>")
            .replace(
                "<q:t>Ô gộp</q:t>",
                "<q:t xml:space=\"preserve\"> Ô gộp mới </q:t>",
            )
            .replace("Ô lồng</q:t>", "Ô lồng mới</q:t>")
            .replace("Cuối phần</q:t>", "Cuối phần mới</q:t>");
        assert_eq!(member(&out, MAIN), expected);
        assert_eq!(
            member(&out, "word/headerCustom.xml"),
            HEADER.replace("Đầu trang", "Header mới")
        );
        assert_eq!(
            member(&out, "word/footer2.xml"),
            FOOTER.replace("Chân trang", "Footer mới")
        );
        for n in [
            REL,
            "word/media/image1.bin",
            "word/styles.xml",
            "word/numbering.xml",
            "[Content_Types].xml",
            "customXml/item1.xml",
        ] {
            assert_eq!(member(&out, n), member(&bytes, n));
        }
        let reopened = WordDoc::open(out).unwrap();
        assert!(
            reopened
                .body_text()
                .contains("Tiêu đề mới & <2027> Việt Nam")
        );
        assert_eq!(reopened.parts[2].paragraphs[1].plain(), "1");
        assert!(reopened.parts[2].paragraphs[1].protected);
    }
    #[test]
    fn complex_paragraphs_and_multiline_fields_are_locked_not_deleted() {
        let mut w = WordDoc::open(fixture(DOC, None)).unwrap();
        for text in ["Hình ảnh", "Không sửa trường", "Biểu mẫu", "Có tab"] {
            let p = find_mut(&mut w.parts[0], text);
            assert!(!p.editable(), "{text}");
        }
        assert!(
            w.parts[0]
                .paragraphs
                .iter()
                .any(|p| p.runs.is_empty() && p.protected)
        );
        let p = find_mut(&mut w.parts[0], "Không sửa trường");
        p.runs[0].text = "Sửa trái phép".into();
        assert!(save(&w).is_err());
    }
    #[test]
    fn protected_and_signed_documents_are_copy_only() {
        for extra in [
            (
                "word/settings.xml",
                r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:documentProtection w:enforcement="1"/></w:settings>"#,
            ),
            ("_xmlsignatures/sig1.xml", "<Signature/>"),
        ] {
            let bytes = fixture(DOC, Some(extra));
            let mut w = WordDoc::open(bytes.clone()).unwrap();
            assert!(w.locked_reason.is_some());
            assert_eq!(save(&w).unwrap(), bytes);
            w.parts[0].paragraphs[0].runs[0].text = "Không được sửa".into();
            assert!(save(&w).is_err());
        }
    }
    #[test]
    fn disallows_newlines_invalid_xml_and_default_space_changes() {
        for bad in ["dòng\nkhác", "tab\t", "\u{0}", "\u{fffe}", " x "] {
            let mut w = WordDoc::open(fixture(DOC, None)).unwrap();
            let p = find_mut(&mut w.parts[0], "Căn mặc định");
            p.runs[0].text = bad.into();
            assert!(save(&w).is_err(), "{bad:?}");
        }
    }
    #[test]
    fn rejects_malformed_xml_and_dtd() {
        assert!(WordDoc::open(fixture(&DOC.replace("</q:document>", ""), None)).is_err());
        assert!(WordDoc::open(fixture(&format!("<!DOCTYPE q:document>{DOC}"), None)).is_err());
        assert!(
            WordDoc::open(fixture(
                &format!(r#"<?xml version="1.0" encoding="windows-1252"?>{DOC}"#),
                None
            ))
            .is_err()
        );
    }
    #[test]
    fn rejects_duplicate_archive_names() {
        let bytes = fixture(DOC, Some(("word/DOCUMENT.XML", "duplicate")));
        assert!(WordDoc::open(bytes).is_err());
        // Create two different names, then modify only the second filename
        // in local+central ZIP headers. Payload CRCs remain valid.
        let mut bytes = fixture(DOC, Some(("word/headerCustoo.xml", "duplicate")));
        let old = b"word/headerCustoo.xml";
        let new = b"word/headerCustom.xml";
        for i in 0..bytes.len() - old.len() {
            if &bytes[i..i + old.len()] == old {
                bytes[i..i + old.len()].copy_from_slice(new);
            }
        }
        assert!(WordDoc::open(bytes).is_err());
    }
    #[test]
    fn nested_textbox_and_tracked_text_are_locked() {
        let inner = r#"<q:p><q:r><q:t>Trước</q:t><q:drawing><q:txbxContent><q:p><q:r><q:t>Hộp chữ</q:t></q:r></q:p></q:txbxContent></q:drawing><q:t>Sau</q:t></q:r></q:p><q:p><q:ins><q:r><q:t>Chữ theo dõi</q:t></q:r></q:ins></q:p><q:p><q:r><q:t>Đoạn tự do</q:t></q:r></q:p>"#;
        let body = DOC.replace("<q:body>", &format!("<q:body>{inner}"));
        let mut w = WordDoc::open(fixture(&body, None)).unwrap();
        for text in ["TrướcSau", "Hộp chữ", "Chữ theo dõi"] {
            assert!(!find_mut(&mut w.parts[0], text).editable());
        }
        find_mut(&mut w.parts[0], "Đoạn tự do").runs[0].text = "Đoạn tự do đổi".into();
        let output = save(&w).unwrap();
        assert_eq!(
            member(&output, MAIN),
            body.replace("Đoạn tự do", "Đoạn tự do đổi")
        );
    }
    const EXAM: &[u8] = include_bytes!("../tests/data/exam-synthetic.docx");
    const EXAM_BAD: &[u8] = include_bytes!("../tests/data/exam-synthetic-malformed.docx");
    const EXAM_BODY: &str = "DÒNG THÂN BÀI SAU HỘP: CHỈNH SỬA AN TOÀN";
    const EXAM_BODY_NEW: &str = "DÒNG THÂN BÀI SAU HỘP: ĐÃ CHỈNH SỬA";
    const EXAM_HEADER: &str = "PHẦN B – ĐẦU TRANG ĐẦU RIÊNG";
    const EXAM_HEADER_NEW: &str = "PHẦN B – ĐẦU TRANG ĐẦU ĐÃ SỬA";
    fn exam_targets(w: &WordDoc) -> (usize, usize, usize) {
        let body = &w.parts[0];
        assert_eq!(
            body.tables.len(),
            1,
            "object tables must not enter body grid"
        );
        assert_eq!(body.tables[0].rows.len(), 3);
        assert_eq!(body.tables[0].rows[0].cells[0].span, 3);
        let embedded = body
            .paragraphs
            .iter()
            .enumerate()
            .filter(|(_, p)| p.embedded)
            .collect::<Vec<_>>();
        assert_eq!(embedded.len(), 6);
        assert!(
            embedded
                .iter()
                .all(|(_, p)| !p.editable() && p.location.contains("Hộp văn bản"))
        );
        assert_eq!(
            embedded
                .iter()
                .filter(|(_, p)| p.location.contains("Choice"))
                .count(),
            3
        );
        assert_eq!(
            embedded
                .iter()
                .filter(|(_, p)| p.location.contains("Fallback"))
                .count(),
            3
        );
        let grid = body.tables[0]
            .rows
            .iter()
            .flat_map(|r| r.cells.iter())
            .flat_map(|c| c.paragraphs.iter())
            .copied()
            .collect::<Vec<_>>();
        assert!(grid.iter().all(|&i| !body.paragraphs[i].embedded));
        let cell = body
            .paragraphs
            .iter()
            .position(|p| p.plain() == "DÒNG Ô BẢNG SAU HỘP")
            .unwrap();
        assert!(grid.contains(&cell) && body.paragraphs[cell].editable());
        assert_eq!(body.sections.len(), 2);
        assert!(body.sections[1].first_page);
        assert_eq!(body.sections[1].page_start, Some(1));
        assert!(
            body.paragraphs
                .iter()
                .any(|p| p.has_equation && p.equation_tokens.iter().any(|t| t == "v="))
        );
        assert!(!w.body_text().contains("GHI CHÚ HỘP VĂN BẢN"));
        assert!(!w.body_text().contains("BẢNG BÊN TRONG HỘP"));
        let i = body
            .paragraphs
            .iter()
            .position(|p| p.plain() == EXAM_BODY || p.plain() == EXAM_BODY_NEW)
            .unwrap();
        assert!(body.paragraphs[i].editable() && body.paragraphs[i].location.is_empty());
        let rid = &body.sections[1]
            .references
            .iter()
            .find(|(k, v, _)| k == "headerReference" && v == "first")
            .unwrap()
            .2;
        let hp = w.section_part("headerReference", rid).unwrap();
        let hi = w.parts[hp]
            .paragraphs
            .iter()
            .position(|p| p.plain() == EXAM_HEADER || p.plain() == EXAM_HEADER_NEW)
            .unwrap();
        assert!(w.parts[hp].paragraphs[hi].editable());
        (i, hp, hi)
    }
    #[test]
    fn complex_exam_fixture_edit_header_body_and_undo_preserves_exact_package() {
        use crate::document::{Content, Document as OfficeDocument};
        use eframe::egui::{
            self, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("exam.docx");
        fs::write(&source, EXAM).unwrap();
        let mut doc = OfficeDocument::open(170, &source).unwrap();
        let (body, hp, hi) = match &doc.content {
            Content::Word(w) => exam_targets(w),
            _ => panic!(),
        };
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.families.insert(
            egui::FontFamily::Name("strong".into()),
            fonts.families[&egui::FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |doc: &mut OfficeDocument, events| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200., 1000.),
                )),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!out.shapes.is_empty());
        };
        for (part, idx, old, new) in [
            (0, body, EXAM_BODY, EXAM_BODY_NEW),
            (hp, hi, EXAM_HEADER, EXAM_HEADER_NEW),
        ] {
            let Content::Word(w) = &mut doc.content else {
                panic!()
            };
            w.part_index = part;
            w.page = idx / 30;
            w.table_view = None;
            render(&mut doc, vec![]);
            let widget = Id::new(("word-paragraph", 170u64, part, idx, false));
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
            assert_eq!(w.parts[part].paragraphs[idx].plain(), new);
            assert!(ctx.memory(|m| m.has_focus(widget)));
        }
        assert!(doc.dirty);
        let output = dir.path().join("exam-edited.docx");
        doc.save(&output).unwrap();
        assert!(!doc.dirty);
        assert_eq!(fs::read(&source).unwrap(), EXAM);
        let edited = fs::read(&output).unwrap();
        let Content::Word(w) = &doc.content else {
            panic!()
        };
        let header = w.parts[hp].name.clone();
        let mut a = ZipArchive::new(Cursor::new(EXAM)).unwrap();
        let mut b = ZipArchive::new(Cursor::new(&edited)).unwrap();
        assert_eq!(a.len(), b.len());
        assert_eq!(a.comment(), b.comment());
        for k in 0..a.len() {
            let mut left = a.by_index(k).unwrap();
            let mut right = b.by_index(k).unwrap();
            let name = left.name().unwrap().into_owned();
            assert_eq!(name, right.name().unwrap());
            let mut l = vec![];
            let mut r = vec![];
            left.read_to_end(&mut l).unwrap();
            right.read_to_end(&mut r).unwrap();
            if name == MAIN {
                assert_eq!(
                    r,
                    String::from_utf8(l)
                        .unwrap()
                        .replace(EXAM_BODY, EXAM_BODY_NEW)
                        .as_bytes()
                );
            } else if name == header {
                assert_eq!(
                    r,
                    String::from_utf8(l)
                        .unwrap()
                        .replace(EXAM_HEADER, EXAM_HEADER_NEW)
                        .as_bytes()
                );
            } else {
                assert_eq!(l, r, "{name}");
            }
        }
        let mut reopened = OfficeDocument::open(171, &output).unwrap();
        let Content::Word(w) = &reopened.content else {
            panic!()
        };
        let (i, h, j) = exam_targets(w);
        assert_eq!(w.parts[0].paragraphs[i].plain(), EXAM_BODY_NEW);
        assert_eq!(w.parts[h].paragraphs[j].plain(), EXAM_HEADER_NEW);
        let pdf = dir.path().join("incomplete.pdf");
        assert!(reopened.export_pdf(&pdf).is_err());
        assert!(!pdf.exists());
        // Use the same Cmd/Ctrl-Z entrypoint as the editor, including after Save.
        let key = |m| Event::Key {
            key: Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: m,
        };
        render(&mut doc, vec![key(Modifiers::COMMAND)]);
        render(&mut doc, vec![key(Modifiers::COMMAND)]);
        let und = dir.path().join("exam-undo.docx");
        doc.save(&und).unwrap();
        assert_eq!(fs::read(&und).unwrap(), EXAM);
        render(&mut doc, vec![key(Modifiers::COMMAND | Modifiers::SHIFT)]);
        render(&mut doc, vec![key(Modifiers::COMMAND | Modifiers::SHIFT)]);
        let red = dir.path().join("exam-redo.docx");
        doc.save(&red).unwrap();
        assert_eq!(fs::read(red).unwrap(), edited);
        if let Some(out) = std::env::var_os("DT_EXAM_SMOKE_DIR") {
            let out = std::path::PathBuf::from(out);
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join("exam-source.docx"), EXAM).unwrap();
            fs::write(out.join("exam-malformed.docx"), EXAM_BAD).unwrap();
            fs::copy(&output, out.join("exam-edited.docx")).unwrap();
            fs::copy(&und, out.join("exam-undo.docx")).unwrap();
        }
    }
    #[test]
    fn malformed_exam_textbox_rejected_before_any_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("malformed.docx");
        std::fs::write(&path, EXAM_BAD).unwrap();
        assert!(WordDoc::open(EXAM_BAD.to_vec()).is_err());
        assert!(crate::document::Document::open(172, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), EXAM_BAD);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    #[test]
    fn repeatedly_save_reopen_and_revert_without_losing_other_parts() {
        let bytes = fixture(DOC, None);
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        w.parts[1].paragraphs[0].runs[0].text = "Đầu trang khác".into();
        let first = save(&w).unwrap();
        w.parts[1].paragraphs[0].runs[0].text = "Đầu trang".into();
        assert_eq!(save(&w).unwrap(), bytes);
        let mut reopened = WordDoc::open(first.clone()).unwrap();
        reopened.parts[2].paragraphs[0].runs[0].text = "Chân trang khác".into();
        let second = save(&reopened).unwrap();
        assert_eq!(
            member(&second, "word/headerCustom.xml"),
            member(&first, "word/headerCustom.xml")
        );
        assert_eq!(member(&second, MAIN), DOC);
        assert_eq!(
            member(&second, "word/footer2.xml"),
            FOOTER.replace("Chân trang", "Chân trang khác")
        );
        let a = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let b = ZipArchive::new(Cursor::new(&second)).unwrap();
        assert_eq!(a.comment(), b.comment());
    }
    #[test]
    fn egui_word_view_shows_all_document_parts() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sample.docx");
        std::fs::write(&p, fixture(DOC, None)).unwrap();
        let mut doc = crate::document::Document::open(1, &p).unwrap();
        let ctx = eframe::egui::Context::default();
        for i in 0..3 {
            let crate::document::Content::Word(w) = &mut doc.content else {
                panic!()
            };
            w.part_index = i;
            let output = ctx.run(eframe::egui::RawInput::default(), |ctx| {
                crate::view::document(ctx, &mut doc, 1.0, true).unwrap();
            });
            assert!(!output.shapes.is_empty());
        }
        assert!(!doc.dirty);
    }
    #[test]
    fn safe_editor_replace_and_undo_across_save() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("original.docx");
        let copy = dir.path().join("copy.docx");
        let bytes = fixture(DOC, None);
        std::fs::write(&original, &bytes).unwrap();
        let mut doc = crate::document::Document::open(1, &original).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.query = "Đầu trang".into();
        assert!(w.find_next());
        assert_eq!(w.part_index, 1);
        w.replacement = "Đầu trang mới".into();
        assert_eq!(w.replace_safe().unwrap(), 1);
        assert!(w.can_undo());
        assert_eq!(w.parts[1].paragraphs[0].plain(), "Đầu trang mới");
        w.query = "Không sửa trường".into();
        w.replacement = "Không được sửa".into();
        assert_eq!(w.replace_safe().unwrap(), 0);
        w.query = "Tiêu đề Việt Nam".into();
        w.replacement = "Không được gộp run".into();
        assert_eq!(w.replace_safe().unwrap(), 0);
        doc.dirty = true;
        doc.save(&copy).unwrap();
        assert_eq!(std::fs::read(&original).unwrap(), bytes);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(w.parts[1].paragraphs[0].plain(), "Đầu trang");
        assert!(w.redo());
        assert_eq!(w.parts[1].paragraphs[0].plain(), "Đầu trang mới");
        assert!(w.edit_run(0, 0, 0, "Tiêu đề khác".into()).unwrap());
        assert!(w.undo());
        assert_eq!(w.parts[0].paragraphs[0].plain(), "Tiêu đề Việt Nam");
    }
    #[test]
    fn optional_independent_fixture() {
        let Some(source) = std::env::var_os("DT_WORD_SMOKE_INPUT") else {
            return;
        };
        let source = std::path::PathBuf::from(source);
        let out = std::path::PathBuf::from(std::env::var_os("DT_WORD_SMOKE_OUTPUT").unwrap());
        let original = std::fs::read(&source).unwrap();
        let mut doc = crate::document::Document::open(1, &source).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        let mut changed = 0;
        for part in &mut w.parts {
            for p in &mut part.paragraphs {
                if p.editable() {
                    for run in &mut p.runs {
                        if !run.text.is_empty()
                            && !(run.space.as_deref() == Some("default")
                                && run.text.starts_with(' '))
                        {
                            run.text.push_str(" [DT]");
                            changed += 1;
                        }
                    }
                }
            }
        }
        assert!(changed >= 3);
        doc.dirty = true;
        doc.save(&out).unwrap();
        assert!(!doc.dirty && doc.copy_only);
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert!(doc.save(&out).is_err());
        let reopened = crate::document::Document::open(2, &out).unwrap();
        let crate::document::Content::Word(w) = reopened.content else {
            panic!()
        };
        assert!(w.body_text().contains("[DT]"));
        eprintln!(
            "DOCX smoke: {changed} nodes edited across {} parts",
            w.parts.len()
        );
    }
}
