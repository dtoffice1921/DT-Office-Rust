//! Read-only Word style cascade. Editing always targets the original direct
//! OOXML properties; inherited display values are never written to the file.
use super::*;
use crate::composer::Align;
const DRAW_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const STRICT_DRAW_NS: &str = "http://purl.oclc.org/ooxml/drawingml/main";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FontChoice {
    name: Option<String>,
    theme: Option<String>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct RunProps {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    size: Option<u16>,
    color: Option<[u8; 3]>,
    font: Option<FontChoice>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct RunHint {
    style: Option<String>,
    direct: RunProps,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ParaHint {
    style: Option<String>,
    contextual: Option<bool>,
}
#[derive(Clone, Debug, Default)]
struct ParaProps {
    alignment: Option<Align>,
    spacing: Option<ParagraphSpacing>,
    contextual: Option<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StyleType {
    Paragraph,
    Character,
}
#[derive(Clone, Debug)]
struct StyleDef {
    kind: StyleType,
    based: Option<String>,
    p: ParaProps,
    r: RunProps,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffectiveRun {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub half_points: Option<u16>,
    pub color: Option<[u8; 3]>,
    pub font: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct EffectiveParagraph {
    pub alignment: Option<Align>,
    pub spacing: Option<ParagraphSpacing>,
    pub contextual: bool,
    base: EffectiveRun,
}
#[derive(Clone, Debug, Default)]
pub struct StyleSheet {
    defaults_p: ParaProps,
    defaults_r: RunProps,
    // Each cache entry is a validated root-to-leaf list; cycles/missing bases
    // do not leak partial values into an unrelated style.
    styles: HashMap<String, StyleDef>,
    chains: HashMap<String, Vec<String>>,
    default_p: Option<String>,
    default_r: Option<String>,
    major: Option<String>,
    minor: Option<String>,
    pub partial: bool,
    pub loaded: bool,
}
fn word_namespace(n: roxmltree::Node<'_, '_>) -> Option<&'static str> {
    match n.tag_name().namespace() {
        Some(v) if v.as_bytes() == W_NS => Some(std::str::from_utf8(W_NS).unwrap()),
        Some(v) if v.as_bytes() == W_STRICT => Some(std::str::from_utf8(W_STRICT).unwrap()),
        _ => None,
    }
}
fn child<'a, 'i>(n: roxmltree::Node<'a, 'i>, ns: &str, k: &str) -> Option<roxmltree::Node<'a, 'i>> {
    let mut it = n.children().filter(|n| n.has_tag_name((ns, k)));
    let x = it.next()?;
    it.next().is_none().then_some(x)
}
fn val(n: roxmltree::Node<'_, '_>, ns: &str) -> Option<String> {
    n.attribute((ns, "val"))
        .filter(|v| v.len() <= 256)
        .map(str::to_owned)
}
fn toggle(n: roxmltree::Node<'_, '_>, ns: &str) -> Option<bool> {
    match n.attribute((ns, "val")) {
        None | Some("1" | "true" | "on") => Some(true),
        Some("0" | "false" | "off") => Some(false),
        _ => None,
    }
}
fn face(s: Option<&str>) -> Option<String> {
    s.filter(|v| !v.is_empty() && v.len() <= 128 && !v.chars().any(char::is_control))
        .map(str::to_owned)
}
fn parse_run(n: roxmltree::Node<'_, '_>, ns: &str) -> RunProps {
    let mut out = RunProps::default();
    if let Some(b) = child(n, ns, "b") {
        out.bold = toggle(b, ns);
    }
    if let Some(i) = child(n, ns, "i") {
        out.italic = toggle(i, ns);
    }
    if let Some(u) = child(n, ns, "u") {
        out.underline = match u.attribute((ns, "val")) {
            Some("none") => Some(false),
            Some(_) => Some(true),
            None => None,
        };
    }
    if let Some(size) = child(n, ns, "sz") {
        out.size = size
            .attribute((ns, "val"))
            .and_then(|v| v.parse::<u16>().ok())
            .filter(|n| (2..=288).contains(n));
    }
    if let Some(color) = child(n, ns, "color") {
        out.color = color.attribute((ns, "val")).and_then(|v| {
            if v == "auto" {
                Some([0, 0, 0])
            } else if v.len() == 6 {
                u32::from_str_radix(v, 16)
                    .ok()
                    .map(|n| [(n >> 16) as u8, (n >> 8) as u8, n as u8])
            } else {
                None
            }
        });
    }
    if let Some(font) = child(n, ns, "rFonts") {
        // Latin/hAnsi first (Vietnamese); script-specific fonts and theme
        // East Asian/complex-script selections remain approximations.
        let name = face(
            font.attribute((ns, "hAnsi"))
                .or_else(|| font.attribute((ns, "ascii"))),
        );
        let theme = face(
            font.attribute((ns, "hAnsiTheme"))
                .or_else(|| font.attribute((ns, "asciiTheme"))),
        );
        if name.is_some() || theme.is_some() {
            out.font = Some(FontChoice { name, theme });
        }
    }
    out
}
fn parse_para(n: roxmltree::Node<'_, '_>, ns: &str) -> ParaProps {
    let alignment = child(n, ns, "jc").and_then(|x| match x.attribute((ns, "val"))? {
        "left" | "start" => Some(Align::Left),
        "center" => Some(Align::Center),
        "right" | "end" => Some(Align::Right),
        "both" => Some(Align::Justify),
        _ => None,
    });
    let spacing = child(n, ns, "spacing").map(|x| ParagraphSpacing {
        values: std::array::from_fn(|i| x.attribute((ns, SPACING_ATTRS[i])).map(str::to_owned)),
    });
    let contextual = child(n, ns, "contextualSpacing").and_then(|x| toggle(x, ns));
    ParaProps {
        alignment,
        spacing,
        contextual,
    }
}
fn merge_spacing(target: &mut Option<ParagraphSpacing>, other: Option<&ParagraphSpacing>) {
    if let Some(o) = other {
        let target = target.get_or_insert_with(ParagraphSpacing::default);
        for (a, b) in target.values.iter_mut().zip(&o.values) {
            if b.is_some() {
                *a = b.clone();
            }
        }
    }
}
fn apply_para(out: &mut EffectiveParagraph, p: &ParaProps) {
    if let Some(a) = p.alignment {
        out.alignment = Some(a);
    }
    merge_spacing(&mut out.spacing, p.spacing.as_ref());
    if let Some(c) = p.contextual {
        out.contextual = c;
    }
}
fn direct_fallback(st: DirectStyle) -> EffectiveRun {
    EffectiveRun {
        bold: st.bold,
        italic: st.italic,
        underline: st.underline,
        half_points: st.half_points,
        color: st.color,
        font: st
            .font
            .and_then(|n| crate::composer::FONTS.get(n).map(|s| s.to_string())),
    }
}
// Attach hints by the original physical paragraph and text boundaries. The
// lossless parser remains authoritative: preview failure never blocks opening.
pub(super) fn attach_hints(source: &str, paragraphs: &mut [Paragraph]) {
    if source.len() > 16 * 1024 * 1024 {
        return;
    }
    let Ok(doc) = roxmltree::Document::parse(source) else {
        return;
    };
    let Some(ns) = word_namespace(doc.root_element()) else {
        return;
    };
    let nodes = doc
        .descendants()
        .filter(|n| {
            n.is_element()
                && n.tag_name().namespace() == Some(ns)
                && matches!(n.tag_name().name(), "p" | "t" | "br")
        })
        .map(|n| (n.range().start, n))
        .collect::<HashMap<_, _>>();
    for p in paragraphs {
        let Some(pn) = nodes
            .get(&p.split_anchor.range.start)
            .copied()
            .filter(|n| n.range() == p.split_anchor.range && n.has_tag_name((ns, "p")))
        else {
            continue;
        };
        super::images::attach(p, pn, ns);
        super::math::attach(p, pn, ns);
        let pp = child(pn, ns, "pPr");
        p.preview_hint = Some(ParaHint {
            style: pp
                .and_then(|n| child(n, ns, "pStyle"))
                .and_then(|n| val(n, ns)),
            contextual: pp
                .and_then(|n| child(n, ns, "contextualSpacing"))
                .and_then(|n| toggle(n, ns)),
        });
        for r in &mut p.runs {
            let Some(t) = nodes
                .get(&r.tag.start)
                .copied()
                .filter(|n| matches!(n.tag_name().name(), "t" | "br"))
            else {
                continue;
            };
            if t.range().end < r.tag.end
                || t.ancestors().find(|n| n.has_tag_name((ns, "p"))) != Some(pn)
            {
                continue;
            }
            let Some(run) = t.parent().filter(|n| n.has_tag_name((ns, "r"))) else {
                continue;
            };
            let rp = child(run, ns, "rPr");
            r.preview_hint = Some(RunHint {
                style: rp
                    .and_then(|n| child(n, ns, "rStyle"))
                    .and_then(|n| val(n, ns)),
                direct: rp.map_or_else(RunProps::default, |n| parse_run(n, ns)),
            });
        }
    }
}
pub(super) fn relationship_part(
    rel: Option<&str>,
    kind: &str,
    names: &HashSet<String>,
    fallback: &str,
) -> Result<Option<String>> {
    let mut found = None;
    let mut seen = false;
    if let Some(rel) = rel {
        let d = roxmltree::Document::parse(rel).map_err(err)?;
        let root = d.root_element();
        if !root.has_tag_name((REL_NS, "Relationships")) {
            return Err("Relationship không rõ".into());
        }
        for n in root
            .children()
            .filter(|n| n.has_tag_name((REL_NS, "Relationship")))
        {
            let Some(ty) = n.attribute("Type") else {
                continue;
            };
            if ty
                != format!(
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}"
                )
                && ty != format!("http://purl.oclc.org/ooxml/officeDocument/relationships/{kind}")
            {
                continue;
            }
            if seen || !matches!(n.attribute("TargetMode"), None | Some("Internal")) {
                return Err("Relationship style/theme không duy nhất".into());
            }
            seen = true;
            let name = n
                .attribute("Target")
                .and_then(member_target)
                .filter(|n| names.contains(n))
                .ok_or("Không có part style/theme")?;
            found = Some(name);
        }
    }
    if seen {
        return Ok(found);
    }
    Ok(names.contains(fallback).then(|| fallback.into()))
}
impl StyleSheet {
    pub(super) fn read<R: Read + Seek>(
        z: &mut ZipArchive<R>,
        names: &HashSet<String>,
        rel: Option<&str>,
    ) -> Self {
        let style = relationship_part(rel, "styles", names, "word/styles.xml");
        let theme = relationship_part(rel, "theme", names, "word/theme/theme1.xml");
        let mut sheet = match style {
            Ok(Some(path)) => match xml(z, &path).and_then(|s| Self::parse(&s)) {
                Ok(s) => s,
                Err(_) => Self {
                    partial: true,
                    ..Default::default()
                },
            },
            Ok(None) => Self::default(),
            Err(_) => Self {
                partial: true,
                ..Default::default()
            },
        };
        if let Ok(Some(path)) = theme {
            if let Ok(s) = xml(z, &path) {
                sheet.read_theme(&s);
            }
        }
        sheet
    }
    pub(super) fn note_hints(&mut self, parts: &[Part]) {
        // Unknown/wrong-kind/invalid references are kept in the source and
        // shown using available defaults. Surface the fallback, never rewrite.
        self.partial |= parts.iter().flat_map(|p| &p.paragraphs).any(|p| {
            let invalid = |id: &str, kind: StyleType| {
                self.styles.get(id).is_none_or(|s| s.kind != kind) || !self.chains.contains_key(id)
            };
            (!p.embedded && self.loaded && p.preview_hint.is_none())
                || p.preview_hint
                    .as_ref()
                    .and_then(|h| h.style.as_deref())
                    .is_some_and(|id| invalid(id, StyleType::Paragraph))
                || p.runs.iter().any(|r| {
                    r.preview_hint
                        .as_ref()
                        .and_then(|h| h.style.as_deref())
                        .is_some_and(|id| invalid(id, StyleType::Character))
                })
        });
    }
    fn parse(source: &str) -> Result<Self> {
        if source.len() > 4 * 1024 * 1024 {
            return Err("Style quá lớn".into());
        }
        let d = roxmltree::Document::parse(source).map_err(err)?;
        let root = d.root_element();
        let ns = word_namespace(root).ok_or("Sai namespace style")?;
        if !root.has_tag_name((ns, "styles")) {
            return Err("Sai root style".into());
        }
        let mut s = Self {
            loaded: true,
            ..Default::default()
        };
        if let Some(dd) = child(root, ns, "docDefaults") {
            if let Some(r) = child(dd, ns, "rPrDefault").and_then(|n| child(n, ns, "rPr")) {
                s.defaults_r = parse_run(r, ns);
            }
            if let Some(p) = child(dd, ns, "pPrDefault").and_then(|n| child(n, ns, "pPr")) {
                s.defaults_p = parse_para(p, ns);
            }
        }
        let mut duplicates = HashSet::new();
        let mut p_defaults = vec![];
        let mut r_defaults = vec![];
        for n in root.children().filter(|n| n.has_tag_name((ns, "style"))) {
            let kind = match n.attribute((ns, "type")) {
                Some("paragraph") => StyleType::Paragraph,
                Some("character") => StyleType::Character,
                _ => continue,
            };
            let Some(id) = face(n.attribute((ns, "styleId"))) else {
                s.partial = true;
                continue;
            };
            if s.styles.len() > 2048 {
                return Err("Quá nhiều style".into());
            }
            let based = child(n, ns, "basedOn").and_then(|n| val(n, ns));
            let p = child(n, ns, "pPr").map_or_else(ParaProps::default, |n| parse_para(n, ns));
            let r = child(n, ns, "rPr").map_or_else(RunProps::default, |n| parse_run(n, ns));
            if s.styles
                .insert(id.clone(), StyleDef { kind, based, p, r })
                .is_some()
            {
                duplicates.insert(id.clone());
                s.partial = true;
            }
            if matches!(n.attribute((ns, "default")), Some("1" | "true" | "on")) {
                match kind {
                    StyleType::Paragraph => p_defaults.push(id),
                    StyleType::Character => r_defaults.push(id),
                }
            }
        }
        for id in duplicates {
            s.styles.remove(&id);
        }
        if p_defaults.len() == 1 {
            s.default_p = p_defaults.pop();
        } else if !p_defaults.is_empty() {
            s.partial = true;
        }
        if r_defaults.len() == 1 {
            s.default_r = r_defaults.pop();
        } else if !r_defaults.is_empty() {
            s.partial = true;
        }
        for (id, def) in &s.styles {
            let mut chain = vec![];
            let mut seen = HashSet::new();
            let mut at = Some(id.as_str());
            let mut valid = true;
            while let Some(i) = at {
                let Some(current) = s.styles.get(i).filter(|x| x.kind == def.kind) else {
                    valid = false;
                    break;
                };
                if chain.len() >= 32 || !seen.insert(i) {
                    valid = false;
                    break;
                }
                chain.push(i.to_owned());
                at = current.based.as_deref();
            }
            if valid {
                chain.reverse();
                s.chains.insert(id.clone(), chain);
            } else {
                s.partial = true;
            }
        }
        Ok(s)
    }
    fn read_theme(&mut self, source: &str) {
        if source.len() > 2 * 1024 * 1024 {
            return;
        }
        let Ok(d) = roxmltree::Document::parse(source) else {
            return;
        };
        let root = d.root_element();
        let Some(ns) = root
            .tag_name()
            .namespace()
            .filter(|ns| *ns == DRAW_NS || *ns == STRICT_DRAW_NS)
        else {
            return;
        };
        let fs = child(root, ns, "themeElements").and_then(|n| child(n, ns, "fontScheme"));
        if let Some(fs) = fs {
            self.major = child(fs, ns, "majorFont")
                .and_then(|n| child(n, ns, "latin"))
                .and_then(|n| face(n.attribute("typeface")));
            self.minor = child(fs, ns, "minorFont")
                .and_then(|n| child(n, ns, "latin"))
                .and_then(|n| face(n.attribute("typeface")));
        }
    }
    fn chain(&self, id: Option<&str>, kind: StyleType) -> impl Iterator<Item = &StyleDef> {
        let default = match kind {
            StyleType::Paragraph => self.default_p.as_deref(),
            StyleType::Character => self.default_r.as_deref(),
        };
        let chain = id
            .filter(|i| self.styles.get(*i).is_some_and(|s| s.kind == kind))
            .and_then(|i| self.chains.get(i))
            .or_else(|| default.and_then(|i| self.chains.get(i)));
        chain
            .into_iter()
            .flatten()
            .filter_map(|i| self.styles.get(i))
    }
    fn apply_run(&self, out: &mut EffectiveRun, props: &RunProps, style_toggle: bool) {
        if let Some(b) = props.bold {
            if style_toggle {
                if b {
                    out.bold = !out.bold;
                }
            } else {
                out.bold = b;
            }
        }
        if let Some(i) = props.italic {
            if style_toggle {
                if i {
                    out.italic = !out.italic;
                }
            } else {
                out.italic = i;
            }
        }
        if let Some(u) = props.underline {
            out.underline = u;
        }
        if let Some(s) = props.size {
            out.half_points = Some(s);
        }
        if let Some(c) = props.color {
            out.color = Some(c);
        }
        if let Some(f) = &props.font {
            let themed = f.theme.as_deref().and_then(|v| match v {
                "majorAscii" | "majorHAnsi" => self.major.as_ref(),
                "minorAscii" | "minorHAnsi" => self.minor.as_ref(),
                _ => None,
            });
            out.font = themed.cloned().or_else(|| f.name.clone());
        }
    }
    pub fn paragraph(&self, p: &Paragraph) -> EffectiveParagraph {
        let mut out = EffectiveParagraph::default();
        if let Some(hint) = &p.preview_hint {
            apply_para(&mut out, &self.defaults_p);
            self.apply_run(&mut out.base, &self.defaults_r, false);
            for style in self.chain(hint.style.as_deref(), StyleType::Paragraph) {
                apply_para(&mut out, &style.p);
                self.apply_run(&mut out.base, &style.r, true);
            }
            if let Some(c) = hint.contextual {
                out.contextual = c;
            }
        } else {
            out.contextual = p.contextual_spacing;
        }
        if p.alignment.is_some() {
            out.alignment = p.alignment;
        }
        merge_spacing(&mut out.spacing, p.spacing.as_deref());
        out
    }
    pub fn paragraph_font_size(&self, p: &EffectiveParagraph) -> Option<u16> {
        p.base.half_points
    }
    pub fn run(&self, p: &EffectiveParagraph, r: &Run) -> EffectiveRun {
        let Some(hint) = &r.preview_hint else {
            return direct_fallback(r.style);
        };
        let mut out = p.base.clone();
        for style in self.chain(hint.style.as_deref(), StyleType::Character) {
            self.apply_run(&mut out, &style.r, true);
        }
        self.apply_run(&mut out, &hint.direct, false);
        // Direct Word edits may still be in memory, not yet in the XML.
        for edit in r.overrides.iter().flatten() {
            match *edit {
                StyleEdit::Bold(v) => out.bold = v,
                StyleEdit::Italic(v) => out.italic = v,
                StyleEdit::Underline(v) => out.underline = v,
                StyleEdit::Size(v) => out.half_points = Some(v),
                StyleEdit::Color(v) => out.color = Some(v),
                StyleEdit::Font(v) => {
                    out.font = crate::composer::FONTS.get(v).map(|n| n.to_string())
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &[u8] = include_bytes!("../tests/data/inherited-style.docx");
    fn save(w: &WordDoc) -> Vec<u8> {
        let mut f = tempfile::tempfile().unwrap();
        w.save(&mut f).unwrap();
        f.rewind().unwrap();
        let mut bytes = vec![];
        f.read_to_end(&mut bytes).unwrap();
        bytes
    }
    #[test]
    fn inherited_paragraph_character_toggle_and_direct_off() {
        let mut w = WordDoc::open(SOURCE.to_vec()).unwrap();
        assert!(w.styles.loaded);
        let p = &w.parts[0].paragraphs[0];
        assert_eq!(p.plain(), "KẾ THỪA XANH. STYLE KÝ TỰ. TRỰC TIẾP TẮT.");
        let para = w.styles.paragraph(p);
        assert_eq!(p.alignment, None);
        assert_eq!(para.alignment, Some(Align::Center));
        let sp = para.spacing.as_ref().unwrap();
        assert_eq!(
            (sp.before(), sp.after(), sp.auto_line()),
            (Some(120), Some(100), Some(276))
        );
        let a = w.styles.run(&para, &p.runs[0]);
        let b = w.styles.run(&para, &p.runs[1]);
        let c = w.styles.run(&para, &p.runs[2]);
        assert_eq!(
            (a.bold, a.italic, a.half_points, a.color, a.font.as_deref()),
            (true, true, Some(36), Some([0, 83, 190]), Some("Arial"))
        );
        assert_eq!(
            (b.bold, b.italic, b.half_points, b.color),
            (false, false, Some(30), Some([192, 0, 0]))
        );
        assert_eq!(
            (c.bold, c.italic, c.underline, c.half_points, c.color),
            (false, false, false, Some(24), Some([0, 0, 0]))
        );
        assert!(
            !p.runs[0].style.bold && p.runs[0].style.half_points.is_none(),
            "do not write inherited values into direct model"
        );
        let header = w.parts.iter().find(|p| p.kind == Kind::Header).unwrap();
        let hp = &header.paragraphs[0];
        let hs = w.styles.paragraph(hp);
        assert_eq!(hs.alignment, Some(Align::Center));
        assert!(w.styles.run(&hs, &hp.runs[0]).bold);
        assert_eq!(save(&w), SOURCE);
        let size = p.runs[0].text.chars().count();
        assert!(
            w.format_range(0, 0, 0..size, StyleEdit::Bold(false))
                .unwrap()
        );
        let p = &w.parts[0].paragraphs[0];
        assert!(!w.styles.run(&w.styles.paragraph(p), &p.runs[0]).bold);
        let changed = save(&w);
        let reopened = WordDoc::open(changed.clone()).unwrap();
        let p = &reopened.parts[0].paragraphs[0];
        assert!(
            !reopened
                .styles
                .run(&reopened.styles.paragraph(p), &p.runs[0])
                .bold
        );
        assert!(w.undo());
        assert_eq!(save(&w), SOURCE);
        assert!(w.redo());
        assert_eq!(save(&w), changed);
    }
    #[test]
    fn style_cycle_and_wrong_kind_fallback_theme_direct_precedence() {
        let ns = std::str::from_utf8(W_STRICT).unwrap();
        let source = format!(
            r#"<styles xmlns="{ns}" xmlns:q="{ns}">
          <docDefaults><rPrDefault><rPr><sz q:val="20"/><rFonts q:asciiTheme="minorHAnsi" q:ascii="fallback"/></rPr></rPrDefault></docDefaults>
          <style q:type="paragraph" q:styleId="Normal" q:default="1"><rPr><b/></rPr></style>
          <style q:type="paragraph" q:styleId="A"><basedOn q:val="B"/><rPr><sz q:val="100"/></rPr></style>
          <style q:type="paragraph" q:styleId="B"><basedOn q:val="A"/></style>
          <style q:type="character" q:styleId="C"><basedOn q:val="Normal"/></style>
          <style q:type="paragraph" q:styleId="D"><basedOn q:val="Normal"/><rPr><b/></rPr></style><style q:type="paragraph" q:styleId="E"><basedOn q:val="Normal"/><rPr><b q:val="0"/></rPr></style>
        </styles>"#
        );
        let mut styles = StyleSheet::parse(&source).unwrap();
        styles.read_theme(r#"<a:theme xmlns:a="http://purl.oclc.org/ooxml/drawingml/main"><a:themeElements><a:fontScheme><a:majorFont><a:latin typeface="Test Major"/></a:majorFont><a:minorFont><a:latin typeface="Test Minor"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>"#);
        assert!(styles.partial);
        assert!(
            !styles.chains.contains_key("A")
                && !styles.chains.contains_key("B")
                && !styles.chains.contains_key("C")
        );
        let body = format!(
            r#"<document xmlns="{ns}" xmlns:q="{ns}"><body><p><pPr><pStyle q:val="A"/></pPr><r><t>A</t></r></p><p><pPr><pStyle q:val="D"/></pPr><r><rPr><rFonts q:ascii="Direct"/></rPr><t>B</t></r></p><p><pPr><pStyle q:val="E"/></pPr><r><t>E</t></r></p><sectPr/></body></document>"#
        );
        let part = parse_part(MAIN.into(), Kind::Body, body).unwrap();
        let a = &part.paragraphs[0];
        let b = &part.paragraphs[1];
        let ra = styles.run(&styles.paragraph(a), &a.runs[0]);
        assert_eq!(
            (ra.bold, ra.half_points, ra.font.as_deref()),
            (true, Some(20), Some("Test Minor"))
        );
        let rb = styles.run(&styles.paragraph(b), &b.runs[0]);
        assert_eq!((rb.bold, rb.font.as_deref()), (false, Some("Direct")));
        let e = &part.paragraphs[2];
        assert!(
            styles.run(&styles.paragraph(e), &e.runs[0]).bold,
            "false in a style is no-op, direct false turns bold off"
        );
    }
}
