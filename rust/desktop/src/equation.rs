//! Bounded, deliberately small math-expression grammar. The result is genuine
//! Office Math (OMML), never a rendered image or an embedded LaTeX string.
use eframe::egui::{self, RichText, Ui};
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
// Approximate structural preview; the Word document retains the actual OMML.
pub fn preview(ui: &mut Ui, nodes: &[Node], size: f32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.;
        let mut text = String::new();
        for node in nodes {
            if let Node::Text(s) = node {
                text.push_str(s);
                continue;
            }
            if !text.is_empty() {
                ui.label(RichText::new(std::mem::take(&mut text)).size(size));
            }
            match node {
                Node::Text(_) => {}
                Node::Group(v) => preview(ui, v, size),
                Node::Fraction(a, b) => {
                    ui.vertical_centered(|ui| {
                        preview(ui, a, size * 0.85);
                        let width = ui.min_rect().width().max(16.);
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(width, 1.), egui::Sense::hover());
                        ui.painter().line_segment(
                            [r.left_center(), r.right_center()],
                            egui::Stroke::new(1.0_f32, ui.visuals().text_color()),
                        );
                        preview(ui, b, size * 0.85);
                    });
                }
                Node::Root(v) => {
                    ui.label(RichText::new("√").size(size * 1.3));
                    preview(ui, v, size);
                }
                Node::Script { base, sub, sup } => {
                    preview(ui, std::slice::from_ref(base.as_ref()), size);
                    ui.vertical(|ui| {
                        if let Some(v) = sup {
                            preview(ui, v, size * 0.68);
                        } else {
                            ui.add_space(size * 0.68);
                        }
                        if let Some(v) = sub {
                            preview(ui, v, size * 0.68);
                        }
                    });
                }
            }
        }
        if !text.is_empty() {
            ui.label(RichText::new(text).size(size));
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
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
