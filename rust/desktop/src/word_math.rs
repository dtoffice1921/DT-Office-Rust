//! Bounded, read-only import of ordinary structural Office Math.
//! Never generates XML or substitutes flattened text for a supported formula.
use super::*;
use crate::equation::Node;
use roxmltree::Node as Xml;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquationSlot {
    pub before_run: usize,
    pub source_order: usize,
    pub nodes: Option<Vec<Node>>,
    pub align: Option<crate::composer::Align>,
}

const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const MS: &str = "http://purl.oclc.org/ooxml/officeDocument/math";
fn children<'a, 'i>(n: Xml<'a, 'i>) -> impl Iterator<Item = Xml<'a, 'i>> {
    n.children().filter(|c| c.is_element())
}
fn empty(n: Xml<'_, '_>) -> bool {
    children(n).next().is_none() && n.text().is_none_or(|t| t.trim().is_empty())
}
fn math(n: Xml<'_, '_>, ns: &str, tag: &str) -> bool {
    n.has_tag_name((ns, tag))
}

struct Parser<'a> {
    ns: &'a str,
    w: &'a str,
    left: usize,
    text_left: usize,
}
impl Parser<'_> {
    fn seq(&mut self, n: Xml<'_, '_>, depth: usize) -> Option<Vec<Node>> {
        if depth > 24 {
            return None;
        }
        let v: Vec<_> = children(n)
            .map(|c| self.node(c, depth + 1))
            .collect::<Option<_>>()?;
        (!v.is_empty()).then_some(v)
    }
    // Formatting of math runs is approximate. Do not accept field/shape,
    // revision or arbitrary elements disguised as control properties.
    fn word_props(&self, n: Xml<'_, '_>) -> bool {
        math(n, self.w, "rPr")
            && children(n).all(|c| {
                c.tag_name().namespace() == Some(self.w)
                    && matches!(
                        c.tag_name().name(),
                        "rFonts"
                            | "b"
                            | "bCs"
                            | "i"
                            | "iCs"
                            | "sz"
                            | "szCs"
                            | "color"
                            | "lang"
                            | "rtl"
                            | "noProof"
                    )
                    && empty(c)
            })
    }
    fn ctrl(&self, n: Xml<'_, '_>) -> bool {
        math(n, self.ns, "ctrlPr") && children(n).all(|c| self.word_props(c))
    }
    fn props(&self, n: Xml<'_, '_>, key: &str) -> bool {
        children(n).all(|c| {
            self.ctrl(c)
                || match key {
                    "fPr" => {
                        math(c, self.ns, "type")
                            && empty(c)
                            && c.attribute((self.ns, "val")) == Some("bar")
                    }
                    "radPr" => {
                        math(c, self.ns, "degHide")
                            && empty(c)
                            && matches!(
                                c.attribute((self.ns, "val")),
                                None | Some("1" | "true" | "on")
                            )
                    }
                    _ => false,
                }
        })
    }
    fn components<'a, 'i>(
        &self,
        n: Xml<'a, 'i>,
        prop: &str,
        tags: &[&str],
    ) -> Option<Vec<Xml<'a, 'i>>> {
        let mut c = children(n).peekable();
        if c.peek().is_some_and(|n| math(*n, self.ns, prop)) {
            if !self.props(c.next()?, prop) {
                return None;
            }
        }
        let found = tags
            .iter()
            .map(|t| c.next().filter(|n| math(*n, self.ns, t)))
            .collect::<Option<Vec<_>>>()?;
        c.next().is_none().then_some(found)
    }
    fn node(&mut self, n: Xml<'_, '_>, depth: usize) -> Option<Node> {
        if depth > 24 || self.left == 0 || n.tag_name().namespace() != Some(self.ns) {
            return None;
        }
        self.left -= 1;
        Some(match n.tag_name().name() {
            "r" => {
                let mut c = children(n).peekable();
                if c.peek().is_some_and(|n| math(*n, self.ns, "rPr")) {
                    let props = c.next()?;
                    if !children(props).all(|n| {
                        n.tag_name().namespace() == Some(self.ns)
                            && matches!(n.tag_name().name(), "sty" | "scr" | "nor" | "lit")
                            && empty(n)
                    }) {
                        return None;
                    }
                }
                if c.peek().is_some_and(|n| math(*n, self.w, "rPr")) && !self.word_props(c.next()?)
                {
                    return None;
                }
                let t = c.next().filter(|n| math(*n, self.ns, "t"))?;
                if children(t).next().is_some() || c.next().is_some() {
                    return None;
                }
                let text = t.text()?.to_owned();
                if text.is_empty()
                    || text.len() > self.text_left
                    || text.chars().any(char::is_control)
                {
                    return None;
                }
                self.text_left -= text.len();
                Node::Text(text)
            }
            "f" => {
                let c = self.components(n, "fPr", &["num", "den"])?;
                Node::Fraction(self.seq(c[0], depth)?, self.seq(c[1], depth)?)
            }
            "rad" => {
                let c = self.components(n, "radPr", &["deg", "e"])?;
                // Non-square roots remain preserved but aren't yet displayed.
                if !empty(c[0]) {
                    return None;
                }
                Node::Root(self.seq(c[1], depth)?)
            }
            tag @ ("sSub" | "sSup" | "sSubSup") => {
                let tags: &[&str] = match tag {
                    "sSub" => &["e", "sub"],
                    "sSup" => &["e", "sup"],
                    _ => &["e", "sub", "sup"],
                };
                let c = self.components(n, &format!("{tag}Pr"), tags)?;
                let base = Box::new(Node::Group(self.seq(c[0], depth)?));
                let sub = if tag != "sSup" {
                    Some(self.seq(c[1], depth)?)
                } else {
                    None
                };
                let sup = if tag != "sSub" {
                    Some(self.seq(c[if tag == "sSup" { 1 } else { 2 }], depth)?)
                } else {
                    None
                };
                Node::Script { base, sub, sup }
            }
            _ => return None,
        })
    }
}

fn parse(n: Xml<'_, '_>, ns: &str, w: &str) -> Option<Vec<Node>> {
    if n.range().len() > 32 * 1024 {
        return None;
    }
    let mut p = Parser {
        ns,
        w,
        left: 512,
        text_left: 4096,
    };
    p.seq(n, 0)
}

fn display_align(p: Xml<'_, '_>, ns: &str) -> Option<crate::composer::Align> {
    use crate::composer::Align;
    let settings = children(p).find(|c| math(*c, ns, "oMathParaPr"))?;
    let jc = children(settings).find(|c| math(*c, ns, "jc"))?;
    match jc.attribute((ns, "val"))? {
        "left" => Some(Align::Left),
        "right" => Some(Align::Right),
        "center" | "centerGroup" => Some(Align::Center),
        _ => None,
    }
}

pub(super) fn attach(p: &mut Paragraph, pn: Xml<'_, '_>, w: &str) {
    if p.embedded || !p.has_equation {
        return;
    }
    let ns = if w.as_bytes() == W_STRICT { MS } else { M };
    let mut slots = vec![];
    let mut other = false;
    let mut source_bytes = 0usize;
    for n in pn.descendants().filter(|n| math(*n, ns, "oMath")) {
        if n.ancestors().skip(1).find(|a| math(*a, w, "p")) != Some(pn) {
            continue;
        }
        source_bytes = source_bytes.saturating_add(n.range().len());
        if slots.len() >= 64 || source_bytes > 128 * 1024 {
            other = true;
            break;
        }
        let par = n.parent();
        let wrapper = par.filter(|a| math(*a, ns, "oMathPara") && a.parent() == Some(pn));
        if par != Some(pn) && wrapper.is_none() {
            other = true;
            continue;
        }
        let align = wrapper.map(|a| display_align(a, ns).unwrap_or(crate::composer::Align::Center));
        slots.push(EquationSlot {
            before_run: p.runs.partition_point(|r| r.tag.start < n.range().start),
            source_order: n.range().start,
            nodes: parse(n, ns, w),
            align,
        });
    }
    p.equation_other = other || slots.is_empty();
    p.equation_slots = slots;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equation::Node;
    const SOURCE: &[u8] = include_bytes!("../tests/data/imported-math.docx");
    fn save(w: &WordDoc) -> Vec<u8> {
        let mut f = tempfile::tempfile().unwrap();
        w.save(&mut f).unwrap();
        f.rewind().unwrap();
        let mut bytes = vec![];
        f.read_to_end(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn imported_math_structural_slots_and_order() {
        let w = WordDoc::open(SOURCE.to_vec()).unwrap();
        let body = &w.parts[0];
        let formula = body
            .paragraphs
            .iter()
            .find(|p| p.has_equation && p.plain().is_empty())
            .unwrap();
        assert!(formula.protected && !formula.editable());
        let s = &formula.equation_slots[0];
        assert_eq!(s.align, Some(crate::composer::Align::Center));
        let nodes = s.nodes.as_ref().unwrap();
        assert!(matches!(
            &nodes[0],
            Node::Script {
                sub: Some(_),
                sup: Some(_),
                ..
            }
        ));
        assert!(matches!(&nodes[2], Node::Fraction(_,den) if matches!(&den[0],Node::Root(_))));
        let mixed = body
            .paragraphs
            .iter()
            .find(|p| p.plain().contains("TRƯỚC"))
            .unwrap();
        assert_eq!(mixed.equation_slots.len(), 2);
        assert!(mixed.equation_slots[0].source_order < mixed.picture_slots[0].source_order);
        assert!(mixed.picture_slots[0].source_order < mixed.equation_slots[1].source_order);
        assert_eq!(mixed.equation_slots[0].before_run, 1);
        assert_eq!(mixed.equation_slots[1].before_run, 2);
        let matrix = body
            .paragraphs
            .iter()
            .find(|p| p.plain().contains("Ma trận"))
            .unwrap();
        assert!(matrix.equation_slots[0].nodes.is_none() && !matrix.editable());
        assert!(
            body.tables
                .iter()
                .flat_map(|t| &t.rows)
                .flat_map(|r| &r.cells)
                .flat_map(|c| &c.paragraphs)
                .any(|idx| body.paragraphs[*idx]
                    .equation_slots
                    .iter()
                    .any(|s| s.nodes.is_some()))
        );
        assert_eq!(
            w.parts
                .iter()
                .skip(1)
                .filter(|part| part
                    .paragraphs
                    .iter()
                    .any(|p| p.equation_slots.iter().any(|s| s.nodes.is_some())))
                .count(),
            2
        );
        assert_eq!(save(&w), SOURCE);
    }

    #[test]
    fn strict_math_and_unsupported_structures_are_not_guessed() {
        let xml = format!(
            "<m:oMath xmlns:m='{MS}' xmlns:w='{}'><m:f><m:num><m:r><m:rPr><m:sty m:val='p'/></m:rPr><w:rPr><w:rFonts w:ascii='Cambria Math'/></w:rPr><m:t>α</m:t></m:r></m:num><m:den><m:r><m:t>β</m:t></m:r></m:den></m:f></m:oMath>",
            std::str::from_utf8(W_STRICT).unwrap()
        );
        let doc = roxmltree::Document::parse(&xml).unwrap();
        assert!(matches!(
            parse(
                doc.root_element(),
                MS,
                std::str::from_utf8(W_STRICT).unwrap()
            )
            .unwrap()[0],
            Node::Fraction(..)
        ));
        for body in [
            "<m:f><m:fPr><m:type m:val='skw'/></m:fPr><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>",
            "<m:rad><m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad>",
            "<m:r><m:t>1</m:t><m:t>2</m:t></m:r>",
            "<m:nary><m:e><m:r><m:t>x</m:t></m:r></m:e></m:nary>",
            "<m:r><m:t>1\n2</m:t></m:r>",
        ] {
            let xml = format!("<m:oMath xmlns:m='{M}'>{body}</m:oMath>");
            let d = roxmltree::Document::parse(&xml).unwrap();
            assert!(
                parse(d.root_element(), M, std::str::from_utf8(W_NS).unwrap()).is_none(),
                "unsupported: {body}"
            );
        }
        let xml = format!(
            "<m:oMath xmlns:m='{M}'>{}<m:r><m:t>x</m:t></m:r>{}</m:oMath>",
            "<m:sSup><m:e>".repeat(26),
            "</m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup>".repeat(26)
        );
        let d = roxmltree::Document::parse(&xml).unwrap();
        assert!(parse(d.root_element(), M, std::str::from_utf8(W_NS).unwrap()).is_none());
    }

    #[test]
    fn imported_math_gui_draws_structures_and_lossless_adjacent_edit() {
        use eframe::egui;
        use egui::{Event, Id, RawInput, Rect, TextEdit};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("math.docx");
        std::fs::write(&source, SOURCE).unwrap();
        let mut doc = crate::document::Document::open(431, &source).unwrap();
        std::fs::rename(&source, td.path().join("renamed.docx")).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.show_paper = true;
        let idx = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "DÒNG AN TOÀN")
            .unwrap();
        let expected = w
            .parts
            .iter()
            .enumerate()
            .flat_map(|(part, p)| {
                p.paragraphs.iter().flat_map(move |p| {
                    p.equation_slots
                        .iter()
                        .filter_map(move |s| s.nodes.is_some().then_some((part, s.source_order)))
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(expected.len(), 6);
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1400., 1300.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            )
        };
        render(&mut doc, vec![]);
        let output = render(&mut doc, vec![]);
        assert!(output.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::LineSegment{points,..} if (points[0].y-points[1].y).abs()<0.01 && (points[0].x-points[1].x).abs()>4.)));
        for (part, order) in expected {
            let rect = ctx
                .data(|d| d.get_temp::<Rect>(Id::new(("word-equation-preview", part, order))))
                .expect("supported formula must be rendered");
            assert!(rect.width() > 2. && rect.height() > 8., "{rect:?}");
        }
        let widget = Id::new(("word-paragraph", 431u64, 0usize, idx, false));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new("DÒNG AN TOÀN".chars().count()),
            )));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text(" ĐÃ SỬA".into())]);
        let out = td.path().join("math-edited.docx");
        doc.save(&out).unwrap();
        let edited = std::fs::read(&out).unwrap();
        let reopened = WordDoc::open(edited.clone()).unwrap();
        assert_eq!(
            reopened.parts[0].paragraphs[idx].plain(),
            "DÒNG AN TOÀN ĐÃ SỬA"
        );
        assert_eq!(
            reopened.parts[0]
                .paragraphs
                .iter()
                .flat_map(|p| &p.equation_slots)
                .filter(|s| s.nodes.is_some())
                .count(),
            4
        );
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(save(w), SOURCE);
        assert!(w.redo());
        assert_eq!(save(w), edited);
        assert_eq!(
            std::fs::read(td.path().join("renamed.docx")).unwrap(),
            SOURCE
        );
        if let Ok(dir) = std::env::var("DT_WORD_MATH_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("math-edited.docx"), edited).unwrap();
        }
    }
}
