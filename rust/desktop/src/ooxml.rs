//! Preserve untouched ZIP members, relationships, pictures and formatting.
//! For an existing presentation, only replace changed text inside individual paragraphs.
//! Imported Word files use the safer run-based editor in word.rs.
use quick_xml::{
    Reader,
    escape::{escape, unescape},
    events::Event,
};
use std::{
    collections::HashMap,
    io::{Cursor, Read, Seek, Write},
    ops::Range,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

type Result<T> = std::result::Result<T, String>;
const WORD: &str = "word/document.xml";
const DECK: &str = "ppt/presentation.xml";
const REL: &str = "ppt/_rels/presentation.xml.rels";
const TYPES: &str = "[Content_Types].xml";
const SLIDE: &str = "ppt/slides/slide1.xml";
const SREL: &str = "ppt/slides/_rels/slide1.xml.rels";
const LIMIT: u64 = 32 * 1024 * 1024;
fn err(e: impl ToString) -> String {
    e.to_string()
}
pub(crate) fn read<R: Read + Seek>(z: &mut ZipArchive<R>, name: &str) -> Result<String> {
    let f = z.by_name(name).map_err(err)?;
    let mut xml = String::new();
    f.take(LIMIT + 1).read_to_string(&mut xml).map_err(err)?;
    if xml.len() as u64 > LIMIT {
        return Err("Phần XML quá lớn".into());
    }
    Ok(xml)
}
pub fn check(bytes: &[u8]) -> Result<()> {
    let z = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
    if z.len() > 12000 || z.decompressed_size().is_none_or(|s| s > 256 * 1024 * 1024) {
        return Err("Vượt giới hạn dung lượng sau giải nén (256 MiB)".into());
    }
    Ok(())
}
struct Part {
    name: String,
    xml: String,
    paragraphs: Vec<Vec<Range<usize>>>,
}
pub struct Package {
    bytes: Vec<u8>,
    parts: Vec<Part>,
}

fn spans(xml: &str) -> Result<Vec<Vec<Range<usize>>>> {
    let mut r = Reader::from_str(xml);
    let mut out = vec![];
    let mut p = Vec::new();
    let mut depth = 0;
    let para = b"a:p";
    let text = b"a:t";
    loop {
        match r.read_event().map_err(err)? {
            Event::Start(e) if e.name().as_ref() == para => depth += 1,
            Event::End(e) if e.name().as_ref() == para => {
                depth -= 1;
                if depth == 0 && !p.is_empty() {
                    out.push(std::mem::take(&mut p))
                }
            }
            Event::Start(e) if depth > 0 && e.name().as_ref() == text => {
                let span = r.read_to_end(e.name()).map_err(err)?;
                let span = span.start as usize..span.end as usize;
                if xml[span.clone()].contains('<') {
                    return Err("Kiểu văn bản XML chưa được hỗ trợ".into());
                }
                p.push(span)
            }
            Event::Eof => break,
            _ => (),
        }
    }
    Ok(out)
}
fn decode(xml: &str, runs: &[Range<usize>]) -> Result<String> {
    let mut s = String::new();
    for span in runs {
        s.push_str(&unescape(&xml[span.clone()]).map_err(err)?)
    }
    Ok(s)
}
fn slide_names(pres: &str, rel: &str) -> Result<Vec<String>> {
    let mut links = HashMap::new();
    let mut names = vec![];
    for (xml, tag) in [(rel, "Relationship"), (pres, "sldId")] {
        let mut r = Reader::from_str(xml);
        loop {
            match r.read_event().map_err(err)? {
                Event::Empty(e) | Event::Start(e) if e.local_name().as_ref() == tag.as_bytes() => {
                    let attr = |k: &str| -> Result<String> {
                        Ok(e.try_get_attribute(k)
                            .map_err(err)?
                            .ok_or("Thiếu liên kết slide")?
                            .decode_and_unescape_value(r.decoder())
                            .map_err(err)?
                            .into_owned())
                    };
                    if tag == "Relationship" {
                        let target = attr("Target")?;
                        links.insert(
                            attr("Id")?,
                            if target.starts_with('/') {
                                target[1..].into()
                            } else {
                                format!("ppt/{target}")
                            },
                        );
                    } else {
                        let path = links.get(&attr("r:id")?).ok_or("Thiếu trang chiếu")?;
                        if !path.starts_with("ppt/slides/") || path.contains("..") {
                            return Err("Liên kết slide không hợp lệ".into());
                        }
                        names.push(path.clone())
                    }
                }
                Event::Eof => break,
                _ => (),
            }
        }
    }
    if names.is_empty() || names.len() > 2000 {
        return Err("Số trang chiếu ngoài phạm vi 1–2000".into());
    }
    Ok(names)
}
impl Package {
    pub fn open_slides(bytes: Vec<u8>) -> Result<(Self, Vec<String>)> {
        check(&bytes)?;
        let mut z = ZipArchive::new(Cursor::new(&bytes)).map_err(err)?;
        let names = slide_names(&read(&mut z, DECK)?, &read(&mut z, REL)?)?;
        let mut pages = Vec::new();
        let mut parts = Vec::new();
        let mut total = 0;
        for name in names {
            let xml = read(&mut z, &name)?;
            total += xml.len();
            if total > LIMIT as usize * 2 {
                return Err("Tài liệu quá lớn".into());
            }
            let paragraphs = spans(&xml)?;
            let lines = paragraphs
                .iter()
                .map(|p| decode(&xml, p))
                .collect::<Result<Vec<_>>>()?;
            pages.push(lines.join("\n"));
            parts.push(Part {
                name,
                xml,
                paragraphs,
            })
        }
        drop(z);
        Ok((Self { bytes, parts }, pages))
    }
    pub fn save(&self, pages: &[String], out: &mut std::fs::File) -> Result<()> {
        if pages.len() != self.parts.len() {
            return Err("Số trang đã thay đổi".into());
        }
        let mut changes = HashMap::new();
        for (part, text) in self.parts.iter().zip(pages) {
            let lines: Vec<_> = text.split('\n').collect();
            if part.paragraphs.is_empty() && text.is_empty() {
                continue;
            }
            if lines.len() != part.paragraphs.len() {
                return Err("Khi sửa tệp nhập, hãy giữ nguyên số đoạn để bảo toàn bố cục. Có thể sao chép sang tài liệu mới.".into());
            }
            let mut xml = String::new();
            let mut pos = 0;
            for (runs, line) in part.paragraphs.iter().zip(lines) {
                if decode(&part.xml, runs)? == line {
                    continue;
                }
                let mut rest = line;
                for (index, span) in runs.iter().enumerate() {
                    xml.push_str(&part.xml[pos..span.start]);
                    let len = unescape(&part.xml[span.clone()])
                        .map_err(err)?
                        .chars()
                        .count();
                    let split = if index + 1 == runs.len() {
                        rest.len()
                    } else {
                        rest.char_indices().nth(len).map_or(rest.len(), |(i, _)| i)
                    };
                    xml.push_str(&escape(&rest[..split]));
                    rest = &rest[split..];
                    pos = span.end;
                }
            }
            if pos > 0 {
                xml.push_str(&part.xml[pos..]);
                changes.insert(part.name.clone(), xml);
            }
        }
        write(&self.bytes, changes, out)
    }
}

pub(crate) fn write(
    bytes: &[u8],
    changes: HashMap<String, String>,
    out: &mut std::fs::File,
) -> Result<()> {
    write_with_media(bytes, changes, HashMap::new(), out)
}
pub(crate) fn write_with_media(
    bytes: &[u8],
    mut changes: HashMap<String, String>,
    mut media: HashMap<String, std::sync::Arc<Vec<u8>>>,
    out: &mut std::fs::File,
) -> Result<()> {
    let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
    let mut w = ZipWriter::new(out);
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(err)?;
        let name = f.name().map_err(err)?;
        if !changes.contains_key(name.as_ref()) && !media.contains_key(name.as_ref()) {
            w.raw_copy_file(f).map_err(err)?
        }
    }
    let mut names: Vec<_> = changes.keys().cloned().collect();
    names.sort();
    for name in names {
        w.start_file(&name, SimpleFileOptions::default())
            .map_err(err)?;
        w.write_all(changes.remove(&name).unwrap().as_bytes())
            .map_err(err)?;
    }
    let mut names: Vec<_> = media.keys().cloned().collect();
    names.sort();
    for name in names {
        w.start_file(&name, SimpleFileOptions::default())
            .map_err(err)?;
        w.write_all(&media.remove(&name).unwrap()).map_err(err)?;
    }
    w.finish().map_err(err)?;
    Ok(())
}
pub fn create(pages: &[String], slides: bool, out: &mut std::fs::File) -> Result<()> {
    let mut changes = HashMap::new();
    if !slides {
        let bytes = include_bytes!("../assets/blank.docx");
        let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
        let xml = read(&mut z, WORD)?;
        let mut body = String::new();
        for (n, line) in pages[0].split('\n').enumerate() {
            let fmt = if n == 0 {
                r#"<w:b/><w:color w:val="153653"/><w:sz w:val="40"/>"#
            } else {
                r#"<w:sz w:val="24"/>"#
            };
            body.push_str(&format!(
                r#"<w:p><w:r><w:rPr>{fmt}</w:rPr><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
                escape(line)
            ))
        }
        changes.insert(WORD.into(), xml.replacen("<w:p/>", &body, 1));
        return write(bytes, changes, out);
    }
    let bytes = include_bytes!("../assets/blank.pptx");
    let mut z = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
    let base = read(&mut z, SLIDE)?;
    let srel = read(&mut z, SREL)?;
    let mut ids = String::new();
    let mut links = String::new();
    let mut types = String::new();
    for (index, slide) in pages.iter().enumerate() {
        let n = index + 1;
        let mut body = String::new();
        for (j, line) in slide.split('\n').enumerate() {
            let size = if j == 0 { 3800 } else { 2200 };
            body.push_str(&format!(
                r#"<a:p><a:r><a:rPr lang="vi-VN" sz="{size}"/><a:t>{}</a:t></a:r></a:p>"#,
                escape(line)
            ))
        }
        let shape = format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="DT Office"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="800000" y="900000"/><a:ext cx="10592000" cy="5058000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/>{body}</p:txBody></p:sp></p:spTree>"#
        );
        changes.insert(
            format!("ppt/slides/slide{n}.xml"),
            base.replace("</p:spTree>", &shape),
        );
        if n > 1 {
            changes.insert(format!("ppt/slides/_rels/slide{n}.xml.rels"), srel.clone());
            ids.push_str(&format!(
                r#"<p:sldId id="{}" r:id="rId{}"/>"#,
                255 + n,
                n + 1
            ));
            links.push_str(&format!(r#"<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{n}.xml"/>"#,n+1));
            types.push_str(&format!(r#"<Override PartName="/ppt/slides/slide{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#))
        }
    }
    for (name, end, extra) in [
        (DECK, "</p:sldIdLst>", ids),
        (REL, "</Relationships>", links),
        (TYPES, "</Types>", types),
    ] {
        changes.insert(
            name.into(),
            read(&mut z, name)?.replace(end, &(extra + end)),
        );
    }
    write(bytes, changes, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_presentation_order_and_absolute_targets() {
        let names=slide_names(r#"<p:sldIdLst><p:sldId r:id="second"/><p:sldId r:id="first"/></p:sldIdLst>"#,r#"<Relationships><Relationship Id="first" Target="slides/slide2.xml"/><Relationship Id="second" Target="/ppt/slides/slide7.xml"/></Relationships>"#).unwrap();
        assert_eq!(names, ["ppt/slides/slide7.xml", "ppt/slides/slide2.xml"]);
    }
    #[test]
    fn edit_keeps_formatting_and_unrelated_parts() {
        let template = include_bytes!("../assets/blank.pptx");
        let mut template_zip = ZipArchive::new(Cursor::new(template)).unwrap();
        let xml=read(&mut template_zip,SLIDE).unwrap().replace("</p:spTree>",r#"<a:p><a:r><a:rPr b="1"/><a:t>Việt</a:t></a:r><a:r><a:t> Nam</a:t></a:r></a:p></p:spTree>"#);
        let mut doc = tempfile::tempfile().unwrap();
        write(
            template,
            HashMap::from([
                (SLIDE.into(), xml),
                ("ppt/media/photo.bin".into(), "sample-media".into()),
            ]),
            &mut doc,
        )
        .unwrap();
        use std::io::Seek;
        doc.rewind().unwrap();
        let mut bytes = vec![];
        doc.read_to_end(&mut bytes).unwrap();
        let (pkg, lines) = Package::open_slides(bytes).unwrap();
        assert_eq!(lines, ["Việt Nam"]);
        let mut copy = tempfile::tempfile().unwrap();
        pkg.save(&["Việt Nam & Hà Nội".into()], &mut copy).unwrap();
        let mut zip = ZipArchive::new(copy).unwrap();
        assert_eq!(
            read(&mut zip, "ppt/media/photo.bin").unwrap(),
            "sample-media"
        );
        let xml = read(&mut zip, SLIDE).unwrap();
        assert!(xml.contains("b=\"1\""));
        assert!(xml.contains("&amp; Hà Nội"));
    }
}
