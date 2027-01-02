//! Conservative, vector-text print layout from a verified DOCX snapshot.
//! PDF preview renders these exact bytes. Unsupported visible content fails
//! before any output is written; the editor's approximate view is not a print.
use crate::{
    composer::Align,
    word::{EffectiveRun, Paragraph, WordDoc},
};
use krilla::{
    Document,
    color::rgb,
    geom::{PathBuilder, Point, Transform},
    page::PageSettings,
    paint::{Fill, Stroke},
    text::{Font, TextDirection},
};
use roxmltree::Node as Xml;
use rustybuzz::{Face, UnicodeBuffer, shape};
use std::collections::{HashMap, HashSet};
use unicode_segmentation::UnicodeSegmentation;

type Result<T> = std::result::Result<T, String>;
const REG: &[u8] = include_bytes!("../assets/OpenSans-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../assets/OpenSans-Semibold.ttf");
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const WS: &str = "http://purl.oclc.org/ooxml/wordprocessingml/main";
const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_PAGES: usize = 1000;
fn fail(what: &str) -> String {
    format!(
        "PDF bố cục chưa hỗ trợ {what}; không tạo PDF thiếu nội dung. Hãy giữ DOCX và dùng trình in tương thích."
    )
}
fn ns(n: Xml<'_, '_>) -> Result<&'static str> {
    match n.tag_name().namespace() {
        Some(W) => Ok(W),
        Some(WS) => Ok(WS),
        _ => Err(fail("namespace Word")),
    }
}
fn el<'a, 'i>(n: Xml<'a, 'i>) -> impl Iterator<Item = Xml<'a, 'i>> {
    n.children().filter(|c| c.is_element())
}
fn tag(n: Xml<'_, '_>, w: &str, t: &str) -> bool {
    n.has_tag_name((w, t))
}
fn attr<'a, 'i>(n: Xml<'a, 'i>, w: &str, t: &str) -> Option<&'a str> {
    n.attribute((w, t))
}
fn child<'a, 'i>(n: Xml<'a, 'i>, w: &str, t: &str) -> Result<Option<Xml<'a, 'i>>> {
    let mut v = el(n).filter(|c| tag(*c, w, t));
    let a = v.next();
    if v.next().is_some() {
        Err(fail(t))
    } else {
        Ok(a)
    }
}
fn number(n: Xml<'_, '_>, w: &str, t: &str) -> Result<u32> {
    attr(n, w, t)
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| fail(t))
}
fn val(n: Xml<'_, '_>, w: &str) -> Option<String> {
    attr(n, w, "val").map(str::to_owned)
}
fn off(n: Xml<'_, '_>, w: &str) -> bool {
    matches!(attr(n, w, "val"), Some("0" | "false" | "off"))
}
fn allowed_attrs(n: Xml<'_, '_>, w: &str, keys: &[&str]) -> bool {
    n.attributes()
        .all(|a| a.namespace() == Some(w) && keys.contains(&a.name()))
}
fn leaf(n: Xml<'_, '_>) -> bool {
    el(n).next().is_none() && n.text().is_none_or(|s| s.trim().is_empty())
}
#[derive(Default)]
struct StyleRefs {
    p: HashSet<String>,
    r: HashSet<String>,
}
fn properties(
    n: Xml<'_, '_>,
    w: &str,
    para: bool,
    refs: &mut StyleRefs,
    section_ok: bool,
) -> Result<()> {
    let mut seen = HashSet::new();
    for c in el(n) {
        let k = c.tag_name().name();
        if c.tag_name().namespace() != Some(w) || !seen.insert(k) {
            return Err(fail(k));
        }
        if para && k == "sectPr" && section_ok {
            continue;
        }
        if para && k == "rPr" {
            properties(c, w, false, refs, false)?;
            continue;
        }
        if !leaf(c) {
            return Err(fail(k));
        }
        if para {
            match k {
                "pStyle" => {
                    refs.p.insert(val(c, w).ok_or_else(|| fail(k))?);
                }
                "jc" if matches!(
                    attr(c, w, "val"),
                    Some("left" | "right" | "center" | "both")
                ) => {}
                "spacing"
                    if allowed_attrs(c, w, &["before", "after", "line", "lineRule"])
                        && attr(c, w, "lineRule").is_none_or(|v| v == "auto")
                        && ["before", "after", "line"]
                            .iter()
                            .all(|k| attr(c, w, k).is_none_or(|v| v.parse::<u16>().is_ok())) => {}
                "pageBreakBefore" if section_ok || off(c, w) => {}
                "contextualSpacing" | "keepNext" | "keepLines" | "widowControl" if off(c, w) => {}
                // Word's widow-control default is approximate; explicit keep rules
                // must not be dropped. A true widowControl is a layout-only setting.
                "widowControl" => {}
                _ => return Err(fail(k)),
            }
        } else {
            match k {
                "rStyle" => {
                    refs.r.insert(val(c, w).ok_or_else(|| fail(k))?);
                }
                "rFonts" | "lang" | "noProof" => {}
                "sz" | "szCs"
                    if attr(c, w, "val").is_some_and(|v| {
                        v.parse::<u16>().is_ok_and(|n| (8..=288).contains(&n))
                    }) => {}
                "b" | "bCs" | "i" | "iCs"
                    if attr(c, w, "val").is_none_or(|v| {
                        matches!(v, "0" | "1" | "false" | "true" | "off" | "on")
                    }) => {}
                "color"
                    if allowed_attrs(c, w, &["val"])
                        && attr(c, w, "val").is_some_and(|v| {
                            v == "auto"
                                || (v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                        }) => {}
                "u" if allowed_attrs(c, w, &["val"])
                    && attr(c, w, "val").is_none_or(|v| matches!(v, "single" | "none")) => {}
                "vanish" | "webHidden" | "strike" | "dstrike" | "smallCaps" | "caps"
                    if off(c, w) => {}
                _ => return Err(fail(k)),
            }
        }
    }
    Ok(())
}
fn validate_run(n: Xml<'_, '_>, w: &str, refs: &mut StyleRefs) -> Result<(usize, bool)> {
    let mut text = 0;
    let mut page = false;
    for c in el(n) {
        match (c.tag_name().namespace(), c.tag_name().name()) {
            (Some(v), "rPr") if v == w => properties(c, w, false, refs, false)?,
            (Some(v), "t") if v == w && el(c).next().is_none() => {
                text += usize::from(c.text().is_some_and(|s| !s.is_empty()));
            }
            (Some(v), "br")
                if v == w
                    && leaf(c)
                    && attr(c, w, "type").is_none_or(|t| t == "textWrapping" || t == "page")
                    && attr(c, w, "clear").is_none() =>
            {
                if attr(c, w, "type") == Some("page") {
                    page = true;
                } else {
                    text += 1;
                }
            }
            (Some(v), "lastRenderedPageBreak") if v == w && leaf(c) => {}
            _ => return Err(fail(c.tag_name().name())),
        }
    }
    Ok((text, page))
}
#[derive(Clone, Copy)]
struct Paper {
    w: f32,
    h: f32,
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
    header: f32,
    footer: f32,
}
impl Paper {
    fn width(self) -> f32 {
        self.w - self.left - self.right
    }
    fn height(self) -> f32 {
        self.h - self.top - self.bottom
    }
}
fn section(n: Xml<'_, '_>, w: &str) -> Result<Paper> {
    let size = child(n, w, "pgSz")?.ok_or_else(|| fail("khổ giấy thiếu"))?;
    let mar = child(n, w, "pgMar")?.ok_or_else(|| fail("lề giấy thiếu"))?;
    let cv = |a: u32| a as f32 / 20.;
    let (pw, ph) = (number(size, w, "w")?, number(size, w, "h")?);
    if !(2000..=86400).contains(&pw)
        || !(2000..=86400).contains(&ph)
        || !allowed_attrs(size, w, &["w", "h", "orient"])
        || !allowed_attrs(
            mar,
            w,
            &[
                "top", "right", "bottom", "left", "header", "footer", "gutter",
            ],
        )
        || attr(mar, w, "gutter").is_some_and(|g| g != "0")
    {
        return Err(fail("khổ/lề/gutter"));
    }
    let p = Paper {
        w: cv(pw),
        h: cv(ph),
        top: cv(number(mar, w, "top")?),
        right: cv(number(mar, w, "right")?),
        bottom: cv(number(mar, w, "bottom")?),
        left: cv(number(mar, w, "left")?),
        header: cv(number(mar, w, "header")?),
        footer: cv(number(mar, w, "footer")?),
    };
    if p.width() < 30. || p.height() < 30. {
        return Err(fail("lề vượt khổ giấy"));
    }
    let mut seen = HashSet::new();
    for c in el(n) {
        let k = c.tag_name().name();
        if c.tag_name().namespace() != Some(w) || !leaf(c) {
            return Err(fail(k));
        }
        match k {
            "headerReference" | "footerReference" => {
                let t = attr(c, w, "type").ok_or_else(|| fail(k))?;
                if !matches!(t, "default" | "first") || !seen.insert(format!("{k}:{t}")) {
                    return Err(fail("đầu/chân trang chẵn lẻ hoặc trùng"));
                }
            }
            "pgSz" | "pgMar" | "titlePg" => {}
            "type" if attr(c, w, "val") == Some("nextPage") => {}
            "pgNumType"
                if allowed_attrs(c, w, &["start", "fmt"])
                    && attr(c, w, "fmt").is_none_or(|x| x == "decimal")
                    && attr(c, w, "start").is_none_or(|x| {
                        x.parse::<u32>().is_ok_and(|n| (1..=999999).contains(&n))
                    }) => {}
            "cols"
                if allowed_attrs(c, w, &["num", "space", "equalWidth"])
                    && attr(c, w, "num").is_none_or(|x| x == "1") => {}
            "docGrid" if attr(c, w, "type").is_none_or(|x| x == "default") => {}
            _ => return Err(fail(k)),
        }
    }
    Ok(p)
}
fn preflight(word: &WordDoc) -> Result<Vec<Paper>> {
    if word.locked_reason.is_some() {
        return Err(fail("gói bị khóa"));
    }
    let mut refs = StyleRefs::default();
    let mut papers = vec![];
    let mut text_size = 0usize;
    for (i, part) in word.parts.iter().enumerate() {
        if !part.tables.is_empty() {
            return Err(fail("bảng"));
        }
        let d = roxmltree::Document::parse(word.print_story_xml(i)?).map_err(|e| e.to_string())?;
        let root = d.root_element();
        let w = ns(root)?;
        let story = if i == 0 {
            if !tag(root, w, "document") {
                return Err(fail("thân bài"));
            }
            let b = child(root, w, "body")?.ok_or_else(|| fail("thân bài"))?;
            if el(root).count() != 1 {
                return Err(fail("phần thân bài"));
            }
            b
        } else {
            if !tag(root, w, "hdr") && !tag(root, w, "ftr") {
                return Err(fail("đầu/chân trang"));
            }
            root
        };
        let mut count = 0;
        for p in el(story) {
            if i == 0 && tag(p, w, "sectPr") {
                papers.push(section(p, w)?);
                continue;
            }
            if !tag(p, w, "p") {
                return Err(fail(p.tag_name().name()));
            }
            let model = part
                .paragraphs
                .get(count)
                .ok_or_else(|| fail("ánh xạ đoạn"))?;
            count += 1;
            if model.embedded || model.has_picture || model.has_equation {
                return Err(fail("hình/vẽ, hộp văn bản hoặc Equation"));
            }
            text_size = text_size.saturating_add(model.plain().len());
            if text_size > MAX_TEXT {
                return Err(fail("văn bản vượt giới hạn 2 MiB"));
            }
            let mut text_runs = 0;
            let mut pages = 0;
            for c in el(p) {
                match (c.tag_name().namespace(), c.tag_name().name()) {
                    (Some(v), "pPr") if v == w => {
                        properties(c, w, true, &mut refs, i == 0)?;
                        if let Some(sp) = child(c, w, "sectPr")? {
                            if i != 0 {
                                return Err(fail("section đầu/chân"));
                            }
                            papers.push(section(sp, w)?);
                        }
                    }
                    (Some(v), "r") if v == w => {
                        let (t, b) = validate_run(c, w, &mut refs)?;
                        text_runs += t;
                        pages += usize::from(b);
                    }
                    (Some(v), "fldSimple")
                        if v == w
                            && i != 0
                            && attr(c, w, "instr")
                                .is_some_and(|x| x.trim().eq_ignore_ascii_case("PAGE")) =>
                    {
                        let mut fields = 0;
                        for r in el(c) {
                            if !tag(r, w, "r") {
                                return Err(fail("PAGE"));
                            }
                            let (t, b) = validate_run(r, w, &mut refs)?;
                            if b {
                                return Err(fail("PAGE"));
                            }
                            fields += t;
                        }
                        if fields != 1 {
                            return Err(fail("PAGE thiếu bộ đệm đơn"));
                        }
                        text_runs += fields;
                        if !model
                            .preview_page_runs(314159)
                            .iter()
                            .any(|s| s == "314159")
                        {
                            return Err(fail("ánh xạ PAGE"));
                        }
                    }
                    _ => return Err(fail(c.tag_name().name())),
                }
            }
            if pages > 0 && (pages != 1 || text_runs != 0 || !model.has_page_break || i != 0) {
                return Err(fail("ngắt trang xen chữ"));
            }
            if model.has_page_break && pages != 1 {
                return Err(fail("ngắt trang"));
            }
            if model.runs.iter().filter(|r| !r.text.is_empty()).count() != text_runs {
                return Err(fail("ánh xạ chữ/field"));
            }
        }
        if count != part.paragraphs.len() {
            return Err(fail("số đoạn không khớp"));
        }
    }
    if papers.len() != word.parts[0].sections.len() || papers.is_empty() {
        return Err(fail("số section không khớp"));
    }
    for s in &word.parts[0].sections {
        for (kind, _, id) in &s.references {
            if word.section_part(kind, id).is_none() {
                return Err(fail("đầu/chân trang thiếu"));
            }
        }
    }
    if let Some(settings) = word.print_aux_xml("settings", "word/settings.xml")? {
        let d = roxmltree::Document::parse(&settings).map_err(|e| e.to_string())?;
        let w = ns(d.root_element())?;
        for n in el(d.root_element()) {
            if n.tag_name().namespace() == Some(w)
                && matches!(
                    n.tag_name().name(),
                    "evenAndOddHeaders"
                        | "mirrorMargins"
                        | "gutterAtTop"
                        | "bookFoldPrinting"
                        | "bookFoldRevPrinting"
                        | "printTwoOnOne"
                        | "trackRevisions"
                )
                && !off(n, w)
            {
                return Err(fail(n.tag_name().name()));
            }
        }
    }
    if let Some(source) = word.print_aux_xml("styles", "word/styles.xml")? {
        validate_styles(&source, &mut refs)?;
    } else if !refs.p.is_empty() || !refs.r.is_empty() {
        return Err(fail("style thiếu"));
    }
    Ok(papers)
}
fn validate_styles(source: &str, refs: &mut StyleRefs) -> Result<()> {
    let d = roxmltree::Document::parse(source).map_err(|e| e.to_string())?;
    let root = d.root_element();
    let w = ns(root)?;
    if !tag(root, w, "styles") {
        return Err(fail("style"));
    }
    if let Some(def) = child(root, w, "docDefaults")? {
        for g in el(def) {
            match g.tag_name().name() {
                "rPrDefault" => {
                    if let Some(r) = child(g, w, "rPr")? {
                        properties(r, w, false, refs, false)?;
                    }
                }
                "pPrDefault" => {
                    if let Some(p) = child(g, w, "pPr")? {
                        properties(p, w, true, refs, false)?;
                    }
                }
                _ => return Err(fail("style mặc định")),
            }
        }
    }
    let mut map = HashMap::new();
    let mut defaults = HashSet::new();
    for n in el(root).filter(|n| tag(*n, w, "style")) {
        let Some(id) = attr(n, w, "styleId") else {
            continue;
        };
        if map.insert(id, n).is_some() {
            return Err(fail("style trùng"));
        }
        if matches!(attr(n, w, "default"), Some("1" | "true" | "on")) {
            match attr(n, w, "type") {
                Some("paragraph") => {
                    if !defaults.insert("paragraph") {
                        return Err(fail("style mặc định trùng"));
                    }
                    refs.p.insert(id.into());
                }
                Some("character") => {
                    if !defaults.insert("character") {
                        return Err(fail("style mặc định trùng"));
                    }
                    refs.r.insert(id.into());
                }
                _ => {}
            }
        }
    }
    // Follow the actual used paragraph/character style chains, not every
    // unused built-in style. Unknown/cyclic or unsupported visible effects fail.
    let mut queue = refs
        .p
        .iter()
        .map(|id| (id.clone(), "paragraph"))
        .chain(refs.r.iter().map(|id| (id.clone(), "character")))
        .collect::<Vec<_>>();
    let mut queued = queue.iter().cloned().collect::<HashSet<_>>();
    while let Some((id, kind)) = queue.pop() {
        if queued.len() > 2048 {
            return Err(fail("quá nhiều style"));
        }
        let mut chain = HashSet::new();
        let mut cursor = Some(id);
        while let Some(id) = cursor.take() {
            if chain.len() >= 32 || !chain.insert(id.clone()) {
                return Err(fail("style vòng"));
            }
            let n = *map.get(id.as_str()).ok_or_else(|| fail("style thiếu"))?;
            if attr(n, w, "type") != Some(kind) {
                return Err(fail("kiểu style"));
            }
            if let Some(pp) = child(n, w, "pPr")? {
                properties(pp, w, true, refs, false)?;
            }
            if let Some(rp) = child(n, w, "rPr")? {
                properties(rp, w, false, refs, false)?;
            }
            let base = child(n, w, "basedOn")?;
            cursor = base.and_then(|n| val(n, w));
        }
        for item in refs
            .p
            .iter()
            .map(|id| (id.clone(), "paragraph"))
            .chain(refs.r.iter().map(|id| (id.clone(), "character")))
        {
            if queued.insert(item.clone()) {
                queue.push(item);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Style {
    size: f32,
    bold: bool,
    italic: bool,
    underline: bool,
    color: [u8; 3],
}
impl Style {
    fn new(s: EffectiveRun) -> Result<Self> {
        let size = s.half_points.unwrap_or(24) as f32 / 2.;
        if !(4.0..=144.0).contains(&size) {
            return Err(fail("cỡ chữ"));
        }
        Ok(Self {
            size,
            bold: s.bold,
            italic: s.italic,
            underline: s.underline,
            color: s.color.unwrap_or([0, 0, 0]),
        })
    }
}
struct Fonts {
    regular: Face<'static>,
    bold: Face<'static>,
}
impl Fonts {
    fn new() -> Result<Self> {
        Ok(Self {
            regular: Face::from_slice(REG, 0).ok_or("Phông PDF lỗi")?,
            bold: Face::from_slice(BOLD, 0).ok_or("Phông PDF lỗi")?,
        })
    }
    fn face(&self, s: Style) -> &Face<'static> {
        if s.bold { &self.bold } else { &self.regular }
    }
    fn metrics(&self, s: Style) -> (f32, f32) {
        let f = self.face(s);
        let scale = s.size / f.units_per_em() as f32;
        (f.ascender() as f32 * scale, (-f.descender() as f32) * scale)
    }
    fn advance(&self, text: &str, s: Style) -> Result<f32> {
        if text.chars().any(|c|c.is_control()||matches!(c as u32,0x0590..=0x08ff|0x200e..=0x200f|0x202a..=0x202e|0x2066..=0x2069)){
            return Err(fail("ký tự điều khiển hoặc hướng chữ phức tạp"));
        }
        let f = self.face(s);
        let mut b = UnicodeBuffer::new();
        b.push_str(text);
        b.guess_segment_properties();
        let g = shape(f, &[], b);
        if g.glyph_infos().iter().any(|g| g.glyph_id == 0) {
            return Err(fail("ký tự không có trong phông PDF"));
        }
        let a = g
            .glyph_positions()
            .iter()
            .map(|g| g.x_advance as f32)
            .sum::<f32>()
            * s.size
            / f.units_per_em() as f32;
        if !a.is_finite() || a < 0. {
            return Err(fail("độ rộng chữ"));
        }
        Ok(a)
    }
}
#[derive(Clone)]
struct Token {
    value: String,
    style: Style,
    width: f32,
}
#[derive(Clone)]
struct Line {
    tokens: Vec<Token>,
    width: f32,
    asc: f32,
    desc: f32,
    height: f32,
    justify: bool,
}
impl Line {
    fn new(base: Style, f: &Fonts) -> Self {
        let (asc, desc) = f.metrics(base);
        Self {
            tokens: vec![],
            width: 0.,
            asc,
            desc,
            height: 0.,
            justify: false,
        }
    }
    fn push(&mut self, t: Token, f: &Fonts) {
        let (a, d) = f.metrics(t.style);
        self.asc = self.asc.max(a);
        self.desc = self.desc.max(d);
        self.width += t.width;
        self.tokens.push(t);
    }
    fn needed(&self, t: &Token) -> f32 {
        self.width
            + t.width
            + if t.style.italic {
                t.style.size * 0.25
            } else {
                0.
            }
    }
    fn finish(&mut self, mult: f32, justify: bool) {
        self.height = ((self.asc + self.desc) * mult).max(self.asc + self.desc);
        self.justify = justify;
    }
}
struct ParagraphLayout {
    lines: Vec<Line>,
    before: f32,
    after: f32,
    align: Align,
}
fn layout_para(
    word: &WordDoc,
    p: &Paragraph,
    number: Option<u32>,
    f: &Fonts,
    width: f32,
) -> Result<ParagraphLayout> {
    let st = word.styles.paragraph(p);
    let mut base = Style::new(EffectiveRun {
        half_points: word.styles.paragraph_font_size(&st),
        ..Default::default()
    })?;
    if let Some(r) = p.runs.first() {
        base = Style::new(word.styles.run(&st, r))?;
    }
    let mult = st
        .spacing
        .as_ref()
        .and_then(|s| s.auto_line())
        .map_or(1.0, |v| v as f32 / 240.);
    if !(0.5..=4.).contains(&mult) {
        return Err(fail("giãn dòng"));
    }
    let before = st.spacing.as_ref().and_then(|s| s.before()).unwrap_or(0) as f32 / 20.;
    let after = st.spacing.as_ref().and_then(|s| s.after()).unwrap_or(0) as f32 / 20.;
    let align = st.alignment.unwrap_or(Align::Left);
    let values = number
        .map(|n| p.preview_page_runs(n))
        .unwrap_or_else(|| p.runs.iter().map(|r| r.text.clone()).collect());
    // Reject style boundaries that split a grapheme (e.g. base plus combining
    // accent in separate styles); do not silently drop or relocate accents.
    let all = values.concat();
    let boundaries = all
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain(std::iter::once(all.len()))
        .collect::<HashSet<_>>();
    let mut offset = 0;
    for v in &values {
        offset += v.len();
        if !boundaries.contains(&offset) {
            return Err(fail("cụm Unicode qua ranh giới run"));
        }
    }
    let mut line = Line::new(base, f);
    let mut lines = vec![];
    let flush = |line: &mut Line, lines: &mut Vec<Line>, wrapped: bool| {
        line.finish(mult, wrapped && align == Align::Justify);
        lines.push(std::mem::replace(line, Line::new(base, f)));
    };
    for (r, value) in p.runs.iter().zip(values) {
        let style = Style::new(word.styles.run(&st, r))?;
        for (n, text) in value.split('\n').enumerate() {
            if n > 0 {
                flush(&mut line, &mut lines, false);
            }
            for token in text.split_word_bounds() {
                if token.is_empty() {
                    continue;
                }
                let t = Token {
                    value: token.to_owned(),
                    style,
                    width: f.advance(token, style)?,
                };
                if line.needed(&t) > width && !line.tokens.is_empty() {
                    flush(&mut line, &mut lines, true);
                }
                if line.needed(&t) <= width {
                    line.push(t, f);
                } else {
                    for g in token.graphemes(true) {
                        let t = Token {
                            value: g.to_owned(),
                            style,
                            width: f.advance(g, style)?,
                        };
                        if line.needed(&t) > width && !line.tokens.is_empty() {
                            flush(&mut line, &mut lines, true);
                        }
                        if line.needed(&t) > width {
                            return Err(fail("ký tự rộng hơn vùng in"));
                        }
                        line.push(t, f);
                    }
                }
                if lines.len() > 100_000 {
                    return Err(fail("quá nhiều dòng"));
                }
            }
        }
    }
    flush(&mut line, &mut lines, false);
    Ok(ParagraphLayout {
        lines,
        before,
        after,
        align,
    })
}
struct DrawText {
    x: f32,
    y: f32,
    token: Token,
}
struct Page {
    paper: Paper,
    section: usize,
    number: u32,
    first: bool,
    body_y: f32,
    draw: Vec<DrawText>,
}
impl Page {
    fn new(paper: Paper, section: usize, number: u32, first: bool) -> Self {
        Self {
            paper,
            section,
            number,
            first,
            body_y: paper.top,
            draw: vec![],
        }
    }
    fn line(&mut self, line: &Line, align: Align, y: f32) {
        let width = self.paper.width();
        let right_extra = line
            .tokens
            .last()
            .filter(|t| t.style.italic)
            .map_or(0., |t| t.style.size * 0.25);
        let remaining = (width - line.width - right_extra).max(0.);
        let gaps = if line.justify {
            line.tokens
                .iter()
                .filter(|t| t.value.chars().all(char::is_whitespace))
                .count()
        } else {
            0
        };
        let extra = if gaps > 0 {
            remaining / gaps as f32
        } else {
            0.
        };
        let mut x = self.paper.left
            + match align {
                Align::Center => remaining / 2.,
                Align::Right => remaining,
                _ => 0.,
            };
        let baseline = y + (line.height - line.asc - line.desc) / 2. + line.asc;
        for t in &line.tokens {
            self.draw.push(DrawText {
                x,
                y: baseline,
                token: t.clone(),
            });
            x += t.width
                + if t.value.chars().all(char::is_whitespace) {
                    extra
                } else {
                    0.
                };
        }
    }
}
fn new_page(
    pages: &mut Vec<Page>,
    word: &WordDoc,
    paper: Paper,
    section: usize,
    first: bool,
) -> Result<()> {
    if pages.len() >= MAX_PAGES {
        return Err(fail("quá 1.000 trang"));
    }
    let previous = pages.last().map_or(1, |p| p.number.saturating_add(1));
    let number = if first {
        word.parts[0].sections[section]
            .page_start
            .unwrap_or(previous)
    } else {
        previous
    };
    if number > 999999 {
        return Err(fail("số trang vượt giới hạn"));
    }
    pages.push(Page::new(paper, section, number, first));
    Ok(())
}
fn story(word: &WordDoc, section: usize, first: bool, kind: &str) -> Option<usize> {
    let s = &word.parts[0].sections;
    let variant = if first && s[section].first_page {
        "first"
    } else {
        "default"
    };
    s[..=section]
        .iter()
        .rev()
        .find_map(|s| {
            s.references
                .iter()
                .find(|(k, v, _)| k == kind && v == variant)
        })
        .and_then(|(_, _, rid)| word.section_part(kind, rid))
}
fn hf_page(word: &WordDoc, page: &mut Page, f: &Fonts) -> Result<()> {
    for (kind, header) in [("headerReference", true), ("footerReference", false)] {
        let Some(part) = story(word, page.section, page.first, kind) else {
            continue;
        };
        let para = word.parts[part]
            .paragraphs
            .iter()
            .map(|p| layout_para(word, p, Some(page.number), f, page.paper.width()))
            .collect::<Result<Vec<_>>>()?;
        let height = para
            .iter()
            .map(|p| p.before + p.after + p.lines.iter().map(|l| l.height).sum::<f32>())
            .sum::<f32>();
        let limit = if header {
            page.paper.top - page.paper.header
        } else {
            page.paper.bottom - page.paper.footer
        };
        // An entirely blank story must not reserve space or block a document.
        if para
            .iter()
            .all(|p| p.lines.iter().all(|l| l.tokens.is_empty()))
        {
            continue;
        }
        if height > limit + 0.05 {
            return Err(fail("đầu/chân trang vượt lề in"));
        }
        let mut y = if header {
            page.paper.header
        } else {
            page.paper.h - page.paper.footer - height
        };
        for p in para {
            y += p.before;
            for line in p.lines {
                page.line(&line, p.align, y);
                y += line.height;
            }
            y += p.after;
        }
    }
    Ok(())
}
fn build_pages(word: &WordDoc, papers: &[Paper], f: &Fonts) -> Result<Vec<Page>> {
    let mut pages = vec![];
    let body = &word.parts[0];
    let mut start = 0;
    for (section, paper) in papers.iter().copied().enumerate() {
        let end = body.sections[section]
            .end_paragraph
            .map(|n| n + 1)
            .unwrap_or(body.paragraphs.len());
        if end < start || end > body.paragraphs.len() {
            return Err(fail("ranh giới section"));
        }
        new_page(&mut pages, word, paper, section, true)?;
        for idx in start..end {
            let p = &body.paragraphs[idx];
            if p.page_break_before && pages.last().is_some_and(|p| p.body_y > paper.top + 0.01) {
                new_page(&mut pages, word, paper, section, false)?;
            }
            if p.has_page_break {
                new_page(&mut pages, word, paper, section, false)?;
                continue;
            }
            let para = layout_para(word, p, None, f, paper.width())?;
            for (i, line) in para.lines.iter().enumerate() {
                let before = if i == 0 { para.before } else { 0. };
                let after = if i + 1 == para.lines.len() {
                    para.after
                } else {
                    0.
                };
                let need = before + line.height + after;
                if need > paper.height() + 0.05 {
                    return Err(fail("dòng vượt chiều cao trang"));
                }
                if pages.last().unwrap().body_y + need > paper.h - paper.bottom + 0.05 {
                    new_page(&mut pages, word, paper, section, false)?;
                }
                let page = pages.last_mut().unwrap();
                page.body_y += before;
                page.line(line, para.align, page.body_y);
                page.body_y += line.height + after;
            }
        }
        start = end;
    }
    if start != body.paragraphs.len() {
        return Err(fail("đoạn chưa được in"));
    }
    for page in &mut pages {
        hf_page(word, page, f)?;
    }
    Ok(pages)
}
fn serialize(pages: Vec<Page>) -> Result<Vec<u8>> {
    let fonts = [
        Font::new(REG.to_vec().into(), 0).ok_or("Không thể nhúng phông")?,
        Font::new(BOLD.to_vec().into(), 0).ok_or("Không thể nhúng phông")?,
    ];
    let mut pdf = Document::new();
    for p in pages {
        let mut page = pdf.start_page_with(
            PageSettings::from_wh(p.paper.w, p.paper.h).ok_or_else(|| fail("khổ PDF"))?,
        );
        let mut surface = page.surface();
        for d in p.draw {
            let s = d.token.style;
            let [r, g, b] = s.color;
            surface.set_stroke(None);
            surface.set_fill(Some(Fill {
                paint: rgb::Color::new(r, g, b).into(),
                ..Default::default()
            }));
            if s.italic {
                surface.push_transform(&Transform::from_row(1., 0., -0.22, 1., d.y * 0.22, 0.));
            }
            surface.draw_text(
                Point::from_xy(d.x, d.y),
                fonts[s.bold as usize].clone(),
                s.size,
                &d.token.value,
                false,
                TextDirection::Auto,
            );
            if s.italic {
                surface.pop();
            }
            if s.underline && d.token.width > 0. {
                surface.set_fill(None);
                surface.set_stroke(Some(Stroke {
                    paint: rgb::Color::new(r, g, b).into(),
                    width: (s.size * 0.05).max(0.5),
                    ..Default::default()
                }));
                let mut path = PathBuilder::new();
                let y = d.y + s.size * 0.1;
                path.move_to(d.x, y);
                path.line_to(d.x + d.token.width, y);
                surface.draw_path(&path.finish().ok_or("Lỗi gạch dưới")?);
            }
        }
        surface.finish();
        page.finish();
    }
    pdf.finish().map_err(|e| format!("Không thể dựng PDF: {e}"))
}
pub fn document(word: &WordDoc) -> Result<Vec<u8>> {
    let paper = preflight(word)?;
    let fonts = Fonts::new()?;
    serialize(build_pages(word, &paper, &fonts)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Content, Document as OfficeDoc};
    use std::fs;
    const SOURCE: &[u8] = include_bytes!("../tests/data/word-print.docx");

    #[test]
    fn word_pdf_layout_mixed_sections_styles_headers_and_numbering() {
        let word = WordDoc::open(SOURCE.to_vec()).unwrap();
        let paper = preflight(&word).unwrap();
        assert_eq!(paper.len(), 2);
        assert!(paper[0].w < paper[0].h && paper[1].w > paper[1].h);
        let f = Fonts::new().unwrap();
        let pages = build_pages(&word, &paper, &f).unwrap();
        assert!(pages.len() >= 3);
        let first = pages.first().unwrap();
        let text = |p: &Page| {
            p.draw
                .iter()
                .map(|d| d.token.value.as_str())
                .collect::<String>()
        };
        assert!(text(first).contains("ĐẦU TRANG ĐẦU A") && text(first).contains("TRANG ĐẦU 1"));
        let second = pages.iter().find(|p| p.section == 0 && !p.first).unwrap();
        assert!(text(second).contains("ĐẦU TRANG THƯỜNG A") && text(second).contains("TRANG 2"));
        let landscape = pages.iter().find(|p| p.section == 1).unwrap();
        assert_eq!(landscape.number, 7);
        assert!(text(landscape).contains("ĐẦU TRANG B") && text(landscape).contains("TRANG B 7"));
        let styled = first.draw.iter().find(|d| d.token.value == "Đậm").unwrap();
        assert!(styled.token.style.bold && styled.token.style.italic);
        assert!(
            first
                .draw
                .iter()
                .any(|d| d.token.style.underline && d.token.style.color == [0x9d, 0x14, 0x14])
        );
        for p in &pages {
            assert!(p.body_y <= p.paper.h - p.paper.bottom + 0.1);
            for d in &p.draw {
                assert!(
                    d.x >= p.paper.left - 0.1
                        && d.x + d.token.width <= p.paper.w - p.paper.right + 0.1
                );
                assert!(d.y >= 0. && d.y <= p.paper.h);
            }
        }
        let bytes = serialize(pages).unwrap();
        let pdf = hayro::hayro_syntax::Pdf::new(bytes).unwrap();
        assert!(pdf.pages().len() >= 3);
    }
    #[test]
    fn word_pdf_preview_snapshot_and_atomic_export_keep_docx_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("word.docx");
        fs::write(&source, SOURCE).unwrap();
        let mut doc = OfficeDoc::open(441, &source).unwrap();
        let canonical = source.canonicalize().unwrap();
        let Content::Word(w) = &mut doc.content else {
            panic!()
        };
        let idx = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "DÒNG AN TOÀN")
            .unwrap();
        w.edit_paragraph(0, idx, "DÒNG AN TOÀN ĐÃ SỬA".into(), None, None)
            .unwrap();
        doc.dirty = true;
        fs::rename(&source, dir.path().join("renamed.docx")).unwrap();
        let pdf = doc.pdf_bytes().unwrap();
        let mut preview = OfficeDoc::pdf_preview(442, &doc.title, pdf.clone()).unwrap();
        let Content::Pdf(view) = &preview.content else {
            panic!()
        };
        assert_eq!(view.bytes(), pdf);
        let out = dir.path().join("preview.pdf");
        preview.export_pdf(&out).unwrap();
        assert_eq!(fs::read(&out).unwrap(), pdf);
        assert!(preview.export_pdf(&out).is_err());
        assert!(doc.dirty && doc.path.as_ref() == Some(&canonical));
        let Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(fs::read(dir.path().join("renamed.docx")).unwrap(), SOURCE);
        // Earlier immutable preview still has the edited text despite Undo.
        assert_eq!(fs::read(&out).unwrap(), pdf);
        let Content::Pdf(view) = &preview.content else {
            panic!()
        };
        assert_eq!(view.bytes(), pdf);
        if let Ok(d) = std::env::var("DT_WORD_PRINT_SMOKE_DIR") {
            fs::create_dir_all(&d).unwrap();
            fs::write(std::path::Path::new(&d).join("word-print.pdf"), pdf).unwrap();
            doc.save(&std::path::Path::new(&d).join("word-after-undo.docx"))
                .unwrap();
        }
    }
    #[test]
    fn word_pdf_preflight_refuses_unsupported_story_and_missing_glyph() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("bad.docx");
        for fixture in [
            include_bytes!("../tests/data/exam-synthetic.docx").as_slice(),
            include_bytes!("../tests/data/inline-image.docx").as_slice(),
            include_bytes!("../tests/data/imported-math.docx").as_slice(),
        ] {
            fs::write(&src, fixture).unwrap();
            let mut d = OfficeDoc::open(443, &src).unwrap();
            let out = dir.path().join("bad.pdf");
            assert!(d.pdf_bytes().is_err());
            assert!(d.export_pdf(&out).is_err());
            assert!(!out.exists());
            assert_eq!(fs::read(&src).unwrap(), fixture);
        }
        fs::write(&src, SOURCE).unwrap();
        let mut d = OfficeDoc::open(444, &src).unwrap();
        let Content::Word(w) = &mut d.content else {
            panic!()
        };
        let i = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "DÒNG AN TOÀN")
            .unwrap();
        w.edit_paragraph(0, i, "DÒNG AN TOÀN 🧪".into(), None, None)
            .unwrap();
        assert!(d.pdf_bytes().unwrap_err().contains("phông PDF"));
        assert_eq!(fs::read(&src).unwrap(), SOURCE);
    }
    #[test]
    fn word_pdf_auto_paginate_without_losing_long_paragraph_or_page_fields() {
        let mut word = WordDoc::open(SOURCE.to_vec()).unwrap();
        let idx = word.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain().starts_with("Câu dài"))
            .unwrap();
        let text = (0..140)
            .map(|i| format!("M{i:03} Câu dài có dấu tiếng Việt và ký hiệu Ω. "))
            .collect::<String>();
        word.edit_paragraph(0, idx, text.clone(), None, None)
            .unwrap();
        // Test layout against current model; real export reopens the snapshot.
        let papers = preflight(&WordDoc::open(SOURCE.to_vec()).unwrap()).unwrap();
        let f = Fonts::new().unwrap();
        let pages = build_pages(&word, &papers, &f).unwrap();
        let a = pages.iter().filter(|p| p.section == 0).collect::<Vec<_>>();
        assert!(a.len() >= 4);
        for (i, p) in a.iter().enumerate() {
            assert_eq!(p.number, (i + 1) as u32);
        }
        let whole = a
            .iter()
            .flat_map(|p| &p.draw)
            .map(|d| d.token.value.as_str())
            .collect::<String>();
        for i in 0..140 {
            assert_eq!(whole.matches(&format!("M{i:03}")).count(), 1);
        }
        assert_eq!(pages.last().unwrap().number, 7);
    }
    #[test]
    fn word_pdf_rejects_active_style_numbering_hidden_and_layout_unsupported() {
        for props in [
            "<w:pPr><w:numPr><w:ilvl w:val='0'/></w:numPr></w:pPr>",
            "<w:rPr><w:vanish/></w:rPr>",
            "<w:pPr><w:pageBreakBefore/></w:pPr>",
        ] {
            let xml = format!(
                "<w:styles xmlns:w='{W}'><w:style w:type='paragraph' w:styleId='Normal' w:default='1'>{props}</w:style></w:styles>"
            );
            assert!(
                validate_styles(&xml, &mut StyleRefs::default()).is_err(),
                "{props}"
            );
        }
        let xml = format!(
            "<w:styles xmlns:w='{W}'><w:style w:type='paragraph' w:styleId='Normal' w:default='1'/><w:style w:type='paragraph' w:styleId='Unused'><w:pPr><w:numPr/></w:pPr></w:style></w:styles>"
        );
        assert!(validate_styles(&xml, &mut StyleRefs::default()).is_ok());
    }
}
