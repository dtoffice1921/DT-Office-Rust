//! Loss-averse editing of imported DOCX files. Never reconstruct an existing
//! Word document: edit individual text nodes, leave complex paragraphs locked,
//! and preserve all other XML and package members verbatim.
use crate::ooxml;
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
use zip::{ZipArchive, ZipWriter};

type Result<T> = std::result::Result<T, String>;
const MAIN: &str = "word/document.xml";
const REL: &str = "word/_rels/document.xml.rels";
const LIMIT: usize = 32 * 1024 * 1024;
const W_NS: &[u8] = b"http://schemas.openxmlformats.org/wordprocessingml/2006/main";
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
fn relationships(s: &str) -> Result<Vec<(Kind, String)>> {
    let mut r = NsReader::from_str(s);
    let mut parts = vec![];
    let mut seen = HashSet::new();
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
                    if path != MAIN && seen.insert(path.clone()) {
                        parts.push((kind, path));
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

#[derive(Debug)]
pub struct Run {
    tag: Range<usize>,
    span: Range<usize>,
    original: String,
    pub text: String,
    space: Option<String>,
}
#[derive(Debug)]
pub struct Paragraph {
    pub location: String,
    pub protected: bool,
    pub runs: Vec<Run>,
}
impl Paragraph {
    pub fn plain(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
    pub fn editable(&self) -> bool {
        !self.protected && !self.runs.is_empty()
    }
}
pub struct Part {
    pub title: String,
    name: String,
    kind: Kind,
    original: String,
    pub paragraphs: Vec<Paragraph>,
}
struct TextSpan {
    para: usize,
    tag: Range<usize>,
    start: usize,
    space: Option<String>,
}
#[derive(Default)]
struct Table {
    number: usize,
    row: usize,
    cell: usize,
}

fn parse_part(name: String, kind: Kind, source: String) -> Result<Part> {
    let mut r = NsReader::from_str(&source);
    let mut path: Vec<String> = vec![];
    let mut stack: Vec<usize> = vec![];
    let mut paragraphs: Vec<Paragraph> = vec![];
    let mut tables: Vec<Table> = vec![];
    let mut table_no = 0;
    let mut active_text: Option<TextSpan> = None;
    let mut field_depth = 0usize;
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
        let empty = matches!(&event, Event::Empty(_));
        let end = r.buffer_position() as usize;
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let local = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let key = if word {
                    local.clone()
                } else {
                    format!("!{local}")
                };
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
                            && !matches!(key.as_str(), "rPr" | "t"))
                    {
                        paragraphs[p].protected = true;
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
                match key.as_str() {
                    "tbl" if !empty => {
                        table_no += 1;
                        tables.push(Table {
                            number: table_no,
                            ..Default::default()
                        });
                    }
                    "tr" => {
                        if let Some(t) = tables.last_mut() {
                            t.row += 1;
                            t.cell = 0;
                        }
                    }
                    "tc" => {
                        if let Some(t) = tables.last_mut() {
                            t.cell += 1;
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
                        let location = if let Some(t) = tables.last() {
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
                        paragraphs.push(Paragraph {
                            location,
                            protected: !safe_ancestors || field_depth > 0 || empty,
                            runs: vec![],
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
                                    tag: t.tag,
                                    span,
                                    original: decoded.clone(),
                                    text: decoded,
                                    space: t.space,
                                });
                                if p.runs.len() > 128 {
                                    p.protected = true;
                                }
                            }
                        }
                    }
                    "p" => {
                        stack.pop().ok_or("Đoạn Word không hợp lệ")?;
                    }
                    "tbl" => {
                        tables.pop().ok_or("Bảng Word không hợp lệ")?;
                    }
                    _ => {}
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
        }
    }
    Ok(Part {
        title: kind.title().into(),
        name,
        kind,
        original: source,
        paragraphs,
    })
}
fn xml_char(c: char) -> bool {
    matches!(c as u32, 0x20..=0xD7FF | 0xE000..=0xFFFD | 0x10000..=0x10FFFF)
}
impl Part {
    fn patched(&self, locked: bool) -> Result<Option<String>> {
        let mut patches: Vec<(Range<usize>, String)> = vec![];
        for p in &self.paragraphs {
            for r in &p.runs {
                if r.text == r.original {
                    continue;
                }
                if locked || !p.editable() {
                    return Err("Đoạn phức tạp hoặc được bảo vệ không thể thay đổi".into());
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
            return Ok(None);
        }
        patches.sort_by_key(|(span, _)| span.start);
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
}
impl TextChange {
    fn size(&self) -> usize {
        self.before.len() + self.after.len() + 48
    }
}
pub struct WordDoc {
    bytes: Vec<u8>,
    pub parts: Vec<Part>,
    pub locked_reason: Option<String>,
    pub part_index: usize,
    pub page: usize,
    pub query: String,
    pub replacement: String,
    pub search_hit: Option<(usize, usize)>,
    pub tool_notice: String,
    undo: Vec<Vec<TextChange>>,
    redo: Vec<Vec<TextChange>>,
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
        let links = if names.contains(REL) {
            relationships(&xml(&mut z, REL)?)?
        } else {
            vec![]
        };
        let mut locked_reason = if signed {
            Some("Tài liệu có chữ ký số; chỉ cho phép lưu bản sao nguyên vẹn.".into())
        } else {
            None
        };
        let mut parts = vec![];
        let mut combined = 0usize;
        for (kind, name) in std::iter::once((Kind::Body, MAIN.into())).chain(links) {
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
            parts.push(part);
        }
        // Some producers use the conventional settings part without a relationship.
        if names.contains("word/settings.xml")
            && settings_protected(&xml(&mut z, "word/settings.xml")?)?
        {
            locked_reason =
                Some("Tài liệu có bảo vệ chỉnh sửa; chỉ cho phép lưu bản sao nguyên vẹn.".into());
        }
        drop(z);
        Ok(Self {
            bytes,
            parts,
            locked_reason,
            part_index: 0,
            page: 0,
            query: String::new(),
            replacement: String::new(),
            search_hit: None,
            tool_notice: String::new(),
            undo: vec![],
            redo: vec![],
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
        }))
    }
    fn apply_changes(&mut self, changes: &[TextChange], forward: bool) {
        for c in changes {
            self.parts[c.part].paragraphs[c.paragraph].runs[c.run].text = if forward {
                c.after.clone()
            } else {
                c.before.clone()
            };
        }
    }
    fn push_history(stack: &mut Vec<Vec<TextChange>>, changes: Vec<TextChange>) {
        stack.push(changes);
        while stack.len() > 64
            || stack.iter().flatten().map(TextChange::size).sum::<usize>() > 32 * 1024 * 1024
        {
            stack.remove(0);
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
        Self::push_history(&mut self.undo, vec![change]);
        self.redo.clear();
        Ok(true)
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn undo(&mut self) -> bool {
        let Some(edits) = self.undo.pop() else {
            return false;
        };
        self.apply_changes(&edits, false);
        Self::push_history(&mut self.redo, edits);
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(edits) = self.redo.pop() else {
            return false;
        };
        self.apply_changes(&edits, true);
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
        self.part_index = hit.0;
        self.page = hit.1 / 30;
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
            Self::push_history(&mut self.undo, changes);
            self.redo.clear();
        }
        Ok(count)
    }
    pub fn body_text(&self) -> String {
        self.parts[0]
            .paragraphs
            .iter()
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
                if checked.paragraphs.len() != part.paragraphs.len() {
                    return Err("Số đoạn Word thay đổi không mong muốn".into());
                }
                for (after, before) in checked.paragraphs.iter().zip(&part.paragraphs) {
                    if after.runs.len() != before.runs.len()
                        || after
                            .runs
                            .iter()
                            .zip(&before.runs)
                            .any(|(a, b)| a.text != b.text)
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
