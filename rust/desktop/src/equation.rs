//! Bounded, deliberately small math-expression grammar. The result is genuine
//! Office Math (OMML), never a rendered image or an embedded LaTeX string.
use eframe::egui::{self, Ui};
use quick_xml::escape::escape;
type Result<T> = std::result::Result<T, String>;
const LIMIT: usize = 4096;
const DEPTH: usize = 32;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Text(String),
    Group(Vec<Node>),
    Fraction(Vec<Node>, Vec<Node>),
    Root(Vec<Node>),
    Script {
        base: Box<Node>,
        sub: Option<Vec<Node>>,
        sup: Option<Vec<Node>>,
    },
}
struct Parser {
    chars: Vec<char>,
    at: usize,
}
impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }
    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += 1;
        Some(c)
    }
    fn group(&mut self, depth: usize) -> Result<Vec<Node>> {
        if self.take() != Some('{') {
            return Err("Cần dấu { mở nhóm công thức".into());
        }
        let value = self.sequence(depth + 1, true)?;
        if value.is_empty() {
            return Err("Nhóm công thức rỗng".into());
        }
        Ok(value)
    }
    fn sequence(&mut self, depth: usize, grouped: bool) -> Result<Vec<Node>> {
        if depth > DEPTH {
            return Err("Công thức lồng quá sâu".into());
        }
        let mut out: Vec<Node> = vec![];
        while let Some(c) = self.peek() {
            match c {
                '}' => {
                    self.take();
                    if grouped {
                        return Ok(out);
                    } else {
                        return Err("Dấu } không có nhóm mở".into());
                    }
                }
                '{' => {
                    out.push(Node::Group(self.group(depth)?));
                }
                '^' | '_' => {
                    self.take();
                    let base = out.pop().ok_or("Chỉ số cần biểu thức đứng trước")?;
                    let value = self.group(depth)?;
                    let (base, mut sub, mut sup) = match base {
                        Node::Script { base, sub, sup } => (base, sub, sup),
                        n => (Box::new(n), None, None),
                    };
                    let slot = if c == '^' { &mut sup } else { &mut sub };
                    if slot.is_some() {
                        return Err("Chỉ số bị lặp; đặt biểu thức vào nhóm { }".into());
                    }
                    *slot = Some(value);
                    out.push(Node::Script { base, sub, sup });
                }
                '\\' => {
                    self.take();
                    let mut command = String::new();
                    while self.peek().is_some_and(|ch| ch.is_ascii_alphabetic()) {
                        command.push(self.take().unwrap());
                    }
                    if command.is_empty() {
                        let escaped = self.take().ok_or("Thiếu ký tự sau dấu gạch chéo")?;
                        if !matches!(escaped, '{' | '}' | '_' | '^' | '\\') {
                            return Err("Ký tự thoát không hỗ trợ".into());
                        }
                        out.push(Node::Text(escaped.to_string()));
                        continue;
                    }
                    let node = match command.as_str() {
                        "frac" => Node::Fraction(self.group(depth)?, self.group(depth)?),
                        "sqrt" => Node::Root(self.group(depth)?),
                        "alpha" => Node::Text("α".into()),
                        "beta" => Node::Text("β".into()),
                        "gamma" => Node::Text("γ".into()),
                        "Delta" => Node::Text("Δ".into()),
                        "delta" => Node::Text("δ".into()),
                        "theta" => Node::Text("θ".into()),
                        "omega" => Node::Text("ω".into()),
                        "mu" => Node::Text("μ".into()),
                        "lambda" => Node::Text("λ".into()),
                        "pi" => Node::Text("π".into()),
                        "rho" => Node::Text("ρ".into()),
                        "sigma" => Node::Text("σ".into()),
                        "times" => Node::Text("×".into()),
                        "cdot" => Node::Text("·".into()),
                        "pm" => Node::Text("±".into()),
                        "le" => Node::Text("≤".into()),
                        "ge" => Node::Text("≥".into()),
                        "neq" => Node::Text("≠".into()),
                        _ => return Err(format!("Lệnh chưa hỗ trợ: \\{command}")),
                    };
                    out.push(node);
                }
                _ => {
                    self.take();
                    out.push(Node::Text(c.to_string()));
                }
            }
        }
        if grouped {
            Err("Thiếu dấu } đóng nhóm".into())
        } else {
            Ok(out)
        }
    }
}
pub fn parse(source: &str) -> Result<Vec<Node>> {
    if source.len() > LIMIT {
        return Err("Công thức vượt 4096 byte".into());
    }
    if source.trim().is_empty() {
        return Err("Công thức đang trống".into());
    }
    if !source
        .chars()
        .all(|c| matches!(c as u32,0x20..=0xD7FF|0xE000..=0xFFFD|0x10000..=0x10FFFF))
    {
        return Err("Công thức chứa ký tự điều khiển".into());
    }
    Parser {
        chars: source.chars().collect(),
        at: 0,
    }
    .sequence(0, false)
}
fn append_run(out: &mut String, text: &str) {
    if !text.is_empty() {
        out.push_str(&format!(
            r#"<m:r><m:t xml:space="preserve">{}</m:t></m:r>"#,
            escape(text)
        ));
    }
}
fn xml_seq(nodes: &[Node], out: &mut String) {
    let mut text = String::new();
    for n in nodes {
        match n {
            Node::Text(s) => text.push_str(s),
            n => {
                append_run(out, &text);
                text.clear();
                xml_node(n, out);
            }
        }
    }
    append_run(out, &text);
}
fn tag_seq(out: &mut String, tag: &str, seq: &[Node]) {
    out.push_str(&format!("<m:{tag}>"));
    xml_seq(seq, out);
    out.push_str(&format!("</m:{tag}>"));
}
fn xml_node(n: &Node, out: &mut String) {
    match n {
        Node::Text(s) => append_run(out, s),
        Node::Group(v) => xml_seq(v, out),
        Node::Fraction(num, den) => {
            out.push_str("<m:f>");
            tag_seq(out, "num", num);
            tag_seq(out, "den", den);
            out.push_str("</m:f>");
        }
        Node::Root(v) => {
            out.push_str(r#"<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/>"#);
            tag_seq(out, "e", v);
            out.push_str("</m:rad>");
        }
        Node::Script { base, sub, sup } => {
            let tag = match (sub, sup) {
                (Some(_), Some(_)) => "sSubSup",
                (Some(_), None) => "sSub",
                _ => "sSup",
            };
            out.push_str(&format!("<m:{tag}><m:e>"));
            xml_node(base, out);
            out.push_str("</m:e>");
            if let Some(s) = sub {
                tag_seq(out, "sub", s);
            }
            if let Some(s) = sup {
                tag_seq(out, "sup", s);
            }
            out.push_str(&format!("</m:{tag}>"));
        }
    }
}
pub fn paragraph(source: &str) -> Result<String> {
    let nodes = parse(source)?;
    let mut out = String::from(
        r#"<w:p><w:pPr><w:jc w:val="center"/></w:pPr><m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math">"#,
    );
    xml_seq(&nodes, &mut out);
    out.push_str("</m:oMath></w:p>");
    Ok(out)
}
fn linear_seq(nodes: &[Node]) -> String {
    nodes
        .iter()
        .map(|n| match n {
            Node::Text(s) => s.clone(),
            Node::Group(v) => linear_seq(v),
            Node::Fraction(a, b) => format!("({})/({})", linear_seq(a), linear_seq(b)),
            Node::Root(v) => format!("√({})", linear_seq(v)),
            Node::Script { base, sub, sup } => {
                let mut t = linear_seq(std::slice::from_ref(base.as_ref()));
                if let Some(v) = sub {
                    t.push_str(&format!("_({})", linear_seq(v)));
                }
                if let Some(v) = sup {
                    t.push_str(&format!("^({})", linear_seq(v)));
                }
                t
            }
        })
        .collect()
}
pub fn linear(source: &str) -> String {
    parse(source)
        .map(|n| linear_seq(&n))
        .unwrap_or_else(|_| source.into())
}
// Measured boxes with a common baseline. Paint numerator/denominator and line
// in the same measured box, rather than laying a full-width UI separator.
enum Mark {
    Text(egui::Vec2, std::sync::Arc<egui::Galley>),
    Line(egui::Vec2, egui::Vec2),
}
struct MathBox {
    w: f32,
    h: f32,
    base: f32,
    marks: Vec<Mark>,
}
impl MathBox {
    fn add(&mut self, child: MathBox, x: f32, y: f32) {
        let delta = egui::vec2(x, y);
        for m in child.marks {
            self.marks.push(match m {
                Mark::Text(p, g) => Mark::Text(p + delta, g),
                Mark::Line(a, b) => Mark::Line(a + delta, b + delta),
            });
        }
    }
}
fn text_box(ui: &Ui, text: String, size: f32) -> MathBox {
    let g = ui.fonts(|f| {
        f.layout_no_wrap(
            text,
            egui::FontId::proportional(size),
            ui.visuals().text_color(),
        )
    });
    let s = g.size();
    MathBox {
        w: s.x,
        h: s.y,
        base: s.y * 0.78,
        marks: vec![Mark::Text(egui::Vec2::ZERO, g)],
    }
}
fn seq_box(ui: &Ui, nodes: &[Node], size: f32) -> MathBox {
    let mut children = vec![];
    let mut text = String::new();
    for n in nodes {
        if let Node::Text(s) = n {
            text.push_str(s);
            continue;
        }
        if !text.is_empty() {
            children.push(text_box(ui, std::mem::take(&mut text), size));
        }
        children.push(node_box(ui, n, size));
    }
    if !text.is_empty() {
        children.push(text_box(ui, text, size));
    }
    let base = children.iter().map(|b| b.base).fold(0., f32::max);
    let below = children.iter().map(|b| b.h - b.base).fold(0., f32::max);
    let mut result = MathBox {
        w: 0.,
        h: base + below,
        base,
        marks: vec![],
    };
    for child in children {
        let x = result.w;
        let y = base - child.base;
        result.w += child.w;
        result.add(child, x, y);
    }
    result
}
fn node_box(ui: &Ui, n: &Node, size: f32) -> MathBox {
    match n {
        Node::Text(s) => text_box(ui, s.clone(), size),
        Node::Group(v) => seq_box(ui, v, size),
        Node::Fraction(a, b) => {
            let num = seq_box(ui, a, size * 0.85);
            let den = seq_box(ui, b, size * 0.85);
            let pad = size * 0.44;
            let gap = size * 0.17;
            let w = num.w.max(den.w) + pad;
            let line = num.h + gap;
            let h = line + gap + den.h;
            let mut out = MathBox {
                w,
                h,
                base: (line + size * 0.25).min(h),
                marks: vec![Mark::Line(egui::vec2(0., line), egui::vec2(w, line))],
            };
            let x = (w - num.w) / 2.;
            out.add(num, x, 0.);
            let x = (w - den.w) / 2.;
            out.add(den, x, line + gap);
            out
        }
        Node::Root(v) => {
            let child = seq_box(ui, v, size);
            // A scalable radical, rather than a fixed glyph that would not
            // span a nested fraction. The bar and check are in the same box.
            let x = (size * 0.65).max(3.);
            let gap = size * 0.17;
            let edge = size * 0.11;
            let y = gap + edge;
            let h = y + child.h.max(size * 0.65);
            let w = x + child.w + edge;
            let base = y + child.base;
            let mut out = MathBox {
                w,
                h,
                base,
                marks: vec![],
            };
            let points = [
                egui::vec2(0., h * 0.72),
                egui::vec2(x * 0.25, h * 0.68),
                egui::vec2(x * 0.48, h - edge),
                egui::vec2(x, edge),
                egui::vec2(w, edge),
            ];
            for pair in points.windows(2) {
                out.marks.push(Mark::Line(pair[0], pair[1]));
            }
            out.add(child, x, y);
            out
        }
        Node::Script { base, sub, sup } => {
            let b = node_box(ui, base, size);
            let a = sup.as_ref().map(|v| seq_box(ui, v, size * 0.67));
            let z = sub.as_ref().map(|v| seq_box(ui, v, size * 0.67));
            let above = a.as_ref().map_or(0., |x| x.h);
            let below = z.as_ref().map_or(0., |x| x.h);
            let b_y = (above - b.base * 0.4).max(0.);
            let base = b_y + b.base;
            let width = b.w
                + a.as_ref()
                    .map_or(0., |x| x.w)
                    .max(z.as_ref().map_or(0., |x| x.w));
            let h = (b_y + b.h).max(base + below);
            let mut out = MathBox {
                w: width,
                h,
                base,
                marks: vec![],
            };
            let x = b.w;
            out.add(b, 0., b_y);
            if let Some(v) = a {
                let y = (base - size * 0.55 - v.h).max(0.);
                out.add(v, x, y);
            }
            if let Some(v) = z {
                out.add(v, x, base);
            }
            out
        }
    }
}
fn paint(ui: &mut Ui, b: MathBox, width: f32) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(b.w.min(width).max(1.), b.h.max(1.)),
        egui::Sense::hover(),
    );
    let color = ui.visuals().text_color();
    let painter = ui.painter().with_clip_rect(rect);
    for m in b.marks {
        match m {
            Mark::Text(p, g) => {
                painter.galley(rect.min + p, g, color);
            }
            Mark::Line(a, b) => {
                painter.line_segment(
                    [rect.min + a, rect.min + b],
                    egui::Stroke::new(1.0_f32, color),
                );
            }
        };
    }
    rect
}
pub fn preview(ui: &mut Ui, nodes: &[Node], size: f32) {
    let b = seq_box(ui, nodes, size.max(4.));
    let _ = paint(ui, b, f32::MAX);
}
fn fitted_box(ui: &Ui, nodes: &[Node], size: f32, width: f32) -> (MathBox, bool) {
    let size = size.max(4.);
    let width = width.max(1.);
    let b = seq_box(ui, nodes, size);
    if b.w <= width {
        return (b, false);
    }
    let fit = (size * width / b.w * 0.96).max(4.);
    (seq_box(ui, nodes, fit), true)
}
/// Measure and paint use exactly the same structural box builder. At a narrow
/// viewport only the preview scales/clips, never the source OMML.
pub fn measure_fitted(ui: &Ui, nodes: &[Node], size: f32, width: f32) -> (egui::Vec2, bool) {
    let (b, reduced) = fitted_box(ui, nodes, size, width);
    (egui::vec2(b.w.min(width), b.h), reduced)
}
pub fn preview_fitted(ui: &mut Ui, nodes: &[Node], size: f32, width: f32) -> (egui::Rect, bool) {
    let (b, reduced) = fitted_box(ui, nodes, size, width);
    (paint(ui, b, width), reduced)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measured_fraction_line_stays_within_formula_box() {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let nodes = parse(r"v_{0}^{2}=\frac{2s}{\sqrt{t^{2}}}").unwrap();
                let b = seq_box(ui, &nodes, 18.);
                assert!(b.w > 0. && b.w < 300. && b.h > 18. && b.h < 150.);
                assert!(b.base > 0. && b.base <= b.h);
                for m in &b.marks {
                    match m {
                        Mark::Line(a, z) => {
                            assert!(a.x >= 0. && z.x <= b.w + 0.1 && a.y >= 0. && z.y <= b.h + 0.1);
                        }
                        Mark::Text(p, g) => {
                            assert!(
                                p.x >= -0.1
                                    && p.y >= -0.1
                                    && p.x + g.size().x <= b.w + 0.1
                                    && p.y + g.size().y <= b.h + 0.1
                            );
                        }
                    }
                }
                preview(ui, &nodes, 18.);
            });
        });
    }
    #[test]
    fn nested_structure_and_escaping() {
        let x = paragraph(r"v_{0}^{2}=\frac{2s}{\sqrt{t^{2}}}<3").unwrap();
        for t in ["<m:sSubSup>", "<m:f>", "<m:rad>", "<m:sSup>", "&lt;3"] {
            assert!(x.contains(t), "{t}");
        }
        assert_eq!(linear(r"\frac{a}{b}"), "(a)/(b)");
    }
    #[test]
    fn rejects_bad_or_oversized_input() {
        for t in [
            "",
            "^{}",
            "x^{",
            "x^2",
            r"\frac{a}{}",
            r"\unknown{x}",
            "x_{1}_{2}",
            "x\0",
            "}",
        ] {
            assert!(parse(t).is_err(), "{t}");
        }
        assert!(parse(&"x".repeat(4097)).is_err());
        assert!(parse(&("{".repeat(40) + "a" + &"}".repeat(40))).is_err());
    }
}
