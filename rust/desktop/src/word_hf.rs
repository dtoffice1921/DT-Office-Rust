//! Section header/footer operations on an imported OPC package. Removing a
//! reference never removes its part. Creating a new reference is transactional.
use super::*;
use zip::write::SimpleFileOptions;

const TYPES: &str = "[Content_Types].xml";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const TYPE_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const DOC_REL_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const STRICT_REL_NS: &str = "http://purl.oclc.org/ooxml/officeDocument/relationships";
const WORD14: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const WP14: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing";
const DRAW: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionHfKind {
    Header,
    Footer,
}
impl SectionHfKind {
    pub fn reference(self) -> &'static str {
        match self {
            Self::Header => "headerReference",
            Self::Footer => "footerReference",
        }
    }
    fn stem(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Footer => "footer",
        }
    }
    fn kind(self) -> Kind {
        match self {
            Self::Header => Kind::Header,
            Self::Footer => Kind::Footer,
        }
    }
    fn content_type(self) -> String {
        format!(
            "application/vnd.openxmlformats-officedocument.wordprocessingml.{}+xml",
            self.stem()
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionHfVariant {
    Default,
    First,
    Even,
}
impl SectionHfVariant {
    pub fn key(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::First => "first",
            Self::Even => "even",
        }
    }
}
fn rel_namespace(ns: &str) -> &'static str {
    if ns.as_bytes() == W_STRICT {
        STRICT_REL_NS
    } else {
        DOC_REL_NS
    }
}
fn refs<'a, 'i>(sec: roxmltree::Node<'a, 'i>, ns: &str) -> Result<Vec<roxmltree::Node<'a, 'i>>> {
    let mut seen = HashSet::new();
    let mut nodes = vec![];
    for node in sec
        .children()
        .filter(|n| matches!(n.tag_name().name(), "headerReference" | "footerReference"))
    {
        let variant = node
            .attribute((ns, "type"))
            .ok_or("Thiếu loại đầu/chân trang")?;
        let id = node
            .attribute((rel_namespace(ns), "id"))
            .ok_or("Thiếu mã liên kết")?;
        if node.tag_name().namespace() != Some(ns)
            || !matches!(variant, "default" | "first" | "even")
            || id.is_empty()
            || !seen.insert((node.tag_name().name(), variant))
            || node.attributes().count() != 2
            || node
                .children()
                .any(|c| c.is_element() || c.is_text() && !c.text().unwrap_or("").trim().is_empty())
        {
            return Err("Liên kết đầu/chân trang trùng hoặc không rõ".into());
        }
        nodes.push(node);
    }
    Ok(nodes)
}
fn direct<'a, 'i>(
    sec: roxmltree::Node<'a, 'i>,
    ns: &str,
    kind: SectionHfKind,
    variant: SectionHfVariant,
) -> Result<Option<roxmltree::Node<'a, 'i>>> {
    Ok(refs(sec, ns)?.into_iter().find(|n| {
        n.has_tag_name((ns, kind.reference())) && n.attribute((ns, "type")) == Some(variant.key())
    }))
}
fn id_of<'a>(n: roxmltree::Node<'a, '_>, ns: &str) -> &'a str {
    n.attribute((rel_namespace(ns), "id")).unwrap()
}
fn check_anchors(nodes: &[roxmltree::Node<'_, '_>], base: &Part, ns: &str) -> Result<()> {
    for (node, layout) in nodes.iter().zip(&base.sections) {
        validate_section_children(*node, ns)?;
        let refs = refs(*node, ns)?
            .into_iter()
            .map(|n| {
                (
                    n.tag_name().name().to_owned(),
                    n.attribute((ns, "type")).unwrap().to_owned(),
                    id_of(n, ns).to_owned(),
                )
            })
            .collect::<Vec<_>>();
        if refs != layout.references {
            return Err("Mốc liên kết đầu/chân không khớp".into());
        }
    }
    Ok(())
}
fn insert_ref(
    source: &str,
    sec: roxmltree::Node<'_, '_>,
    ns: &str,
    kind: SectionHfKind,
    variant: SectionHfVariant,
    rid: &str,
) -> Result<String> {
    let prefix = section_prefix(sec)?;
    let relprefix = (0..100)
        .map(|i| format!("dtsecr{i}"))
        .find(|p| sec.lookup_namespace_uri(Some(p)).is_none())
        .ok_or("Không có prefix liên kết an toàn")?;
    let text = format!(
        r#"<{prefix}:{} xmlns:{prefix}="{ns}" xmlns:{relprefix}="{}" {prefix}:type="{}" {relprefix}:id="{}"/>"#,
        kind.reference(),
        rel_namespace(ns),
        variant.key(),
        escape(rid)
    );
    let patch = if let Some(first) = sec.children().find(|n| n.is_element()) {
        (first.range().start..first.range().start, text)
    } else {
        (sec.range(), append_inside(&source[sec.range()], &text)?)
    };
    patch_xml_fragment(source, 0..source.len(), vec![patch])
}

fn rel_nodes<'a, 'i>(d: &'a roxmltree::Document<'i>) -> Result<Vec<roxmltree::Node<'a, 'i>>> {
    let root = d.root_element();
    if !root.has_tag_name((REL_NS, "Relationships")) {
        return Err("Tệp relationships không hợp lệ".into());
    }
    let mut ids = HashSet::new();
    let mut nodes = vec![];
    for n in root.children().filter(|n| n.is_element()) {
        if !n.has_tag_name((REL_NS, "Relationship"))
            || n.attribute("Target").is_none()
            || n.attribute("Type").is_none()
            || !n
                .attribute("Id")
                .is_some_and(|id| !id.is_empty() && ids.insert(id))
            || n.children()
                .any(|c| c.is_element() || c.is_text() && !c.text().unwrap_or("").trim().is_empty())
        {
            return Err("Relationship trùng hoặc không rõ".into());
        }
        nodes.push(n);
    }
    Ok(nodes)
}
fn append_root(source: &str, root: roxmltree::Node<'_, '_>, child: &str) -> Result<String> {
    patch_xml_fragment(
        source,
        0..source.len(),
        vec![(root.range(), append_inside(&source[root.range()], child)?)],
    )
}
fn element_name(source: &str, root: roxmltree::Node<'_, '_>, local: &str) -> Result<String> {
    let (name, _, _) = xml_opening(&source[root.range()])?;
    Ok(word_child_name(&name, local))
}
pub(super) fn part_rels(path: &str) -> Result<String> {
    let (dir, name) = path.rsplit_once('/').ok_or("Đường dẫn part không rõ")?;
    Ok(format!("{dir}/_rels/{name}.rels"))
}
pub(super) fn resolved_target(owner: &str, target: &str) -> Option<String> {
    if target.is_empty() || target.starts_with("//") || target.contains(['%', '\\', ':', '?', '#'])
    {
        return None;
    }
    let mut segments = if target.starts_with('/') {
        vec![]
    } else {
        owner.rsplit_once('/')?.0.split('/').collect::<Vec<_>>()
    };
    for seg in target.trim_start_matches('/').split('/') {
        match seg {
            "" => return None,
            "." => {}
            ".." => {
                segments.pop()?;
            }
            _ => segments.push(seg),
        }
    }
    (!segments.is_empty()).then(|| segments.join("/"))
}
fn verify_part_relationships(
    source: &str,
    owner: &str,
    names: &HashSet<String>,
    rel_ns: &str,
) -> Result<HashSet<String>> {
    let parsed = roxmltree::Document::parse(source).map_err(err)?;
    let mut ids = HashSet::new();
    for n in rel_nodes(&parsed)? {
        let typ = n.attribute("Type").unwrap();
        if typ != format!("{rel_ns}/hyperlink") && typ != format!("{rel_ns}/image") {
            return Err("Đầu/chân trang có quan hệ phụ thuộc phức tạp; không sao chép".into());
        }
        let target = n.attribute("Target").unwrap();
        match n.attribute("TargetMode") {
            Some("External") => {} // Preserve existing external link, never fetch.
            None | Some("Internal") => {
                let path = resolved_target(owner, target).ok_or("Đường dẫn quan hệ không rõ")?;
                if path == owner || !names.contains(&path) {
                    return Err("Thiếu đích quan hệ đầu/chân trang".into());
                }
            }
            _ => return Err("Kiểu quan hệ không rõ".into()),
        }
        ids.insert(n.attribute("Id").unwrap().to_owned());
    }
    Ok(ids)
}
fn next_drawing_id<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    names: &HashSet<String>,
) -> Result<u32> {
    let mut maximum = 0;
    let mut total = 0usize;
    for name in names
        .iter()
        .filter(|n| n.starts_with("word/") && n.ends_with(".xml"))
    {
        let source = xml(archive, name)?;
        total = total.saturating_add(source.len());
        if total > LIMIT * 2 {
            return Err("Quá nhiều XML để kiểm định danh hình".into());
        }
        let d = roxmltree::Document::parse(&source).map_err(err)?;
        for n in d
            .descendants()
            .filter(|n| n.has_tag_name((WP, "docPr")) || n.has_tag_name((PIC, "cNvPr")))
        {
            let id = n
                .attribute("id")
                .and_then(|v| v.parse::<u32>().ok())
                .ok_or("Định danh hình không rõ")?;
            maximum = maximum.max(id);
        }
    }
    maximum
        .checked_add(1)
        .ok_or_else(|| "Định danh hình vượt giới hạn".into())
}
// Clone ordinary text/PAGE/table/hyperlink and inline picture markup. Distinct
// drawing ids are allocated only in the clone; optional story-local editing ids
// are removed. Complex identities/objects and non-image dependencies are refused.
fn clone_xml(
    source: &str,
    kind: SectionHfKind,
    ns: &str,
    ids: &HashSet<String>,
    mut next_id: u32,
) -> Result<String> {
    let d = roxmltree::Document::parse(source).map_err(err)?;
    if !d.root_element().has_tag_name((ns, kind.kind().root())) {
        return Err("Sai loại đầu/chân trang".into());
    }
    let rel_ns = rel_namespace(ns);
    let mut patches = vec![];
    for n in d.descendants().filter(|n| n.is_element()) {
        let namespace = n.tag_name().namespace().unwrap_or("");
        let local = n.tag_name().name();
        if ![ns, DRAW, WP, PIC].contains(&namespace)
            || namespace == ns
                && matches!(
                    local,
                    "bookmarkStart"
                        | "bookmarkEnd"
                        | "commentRangeStart"
                        | "commentRangeEnd"
                        | "commentReference"
                        | "ins"
                        | "del"
                        | "moveFrom"
                        | "moveTo"
                        | "sdt"
                        | "customXml"
                        | "object"
                        | "pict"
                        | "altChunk"
                        | "footnoteReference"
                        | "endnoteReference"
                        | "txbxContent"
                        | "permStart"
                        | "permEnd"
                        | "pPrChange"
                        | "rPrChange"
                        | "tblPrChange"
                        | "trPrChange"
                        | "tcPrChange"
                        | "sectPr"
                )
            || namespace == ns
                && (local.ends_with("Change")
                    || local.ends_with("RangeStart")
                    || local.ends_with("RangeEnd"))
            || namespace == ns
                && local == "drawing"
                && !(n.children().filter(|c| c.is_element()).count() == 1
                    && n.children().any(|c| c.has_tag_name((WP, "inline"))))
            || namespace == WP
                && local == "inline"
                && (n
                    .descendants()
                    .filter(|c| c.has_tag_name((PIC, "pic")))
                    .count()
                    != 1
                    || n.children()
                        .filter(|c| c.has_tag_name((WP, "docPr")))
                        .count()
                        != 1)
            || namespace == WP && local == "anchor"
            || namespace == DRAW && local == "graphicData" && n.attribute("uri") != Some(PIC)
        {
            return Err(
                "Đầu/chân có thuộc tính hoặc đối tượng phức tạp; giữ nguyên phần cũ".into(),
            );
        }
        for a in n.attributes() {
            if let Some(ans) = a.namespace() {
                if ![
                    ns,
                    DRAW,
                    WP,
                    PIC,
                    rel_ns,
                    "http://www.w3.org/XML/1998/namespace",
                ]
                .contains(&ans)
                    && !(ans == "http://schemas.openxmlformats.org/markup-compatibility/2006"
                        && a.name() == "Ignorable")
                    && !(ans == WORD14 && matches!(a.name(), "paraId" | "textId"))
                    && !(ans == WP14 && matches!(a.name(), "anchorId" | "editId"))
                {
                    return Err("Đầu/chân có thuộc tính mở rộng không rõ".into());
                }
            }
            if a.namespace() == Some(rel_ns) && !ids.contains(a.value()) {
                return Err("Đầu/chân có mã liên kết không xác định".into());
            }
            if a.namespace() == Some(WORD14) && matches!(a.name(), "paraId" | "textId")
                || a.namespace() == Some(WP14) && matches!(a.name(), "anchorId" | "editId")
            {
                patches.push((a.range(), String::new()));
            }
        }
        if n.has_tag_name((WP, "docPr")) || n.has_tag_name((PIC, "cNvPr")) {
            let a = n
                .attribute_node("id")
                .filter(|a| a.value().parse::<u32>().is_ok())
                .ok_or("Định danh hình không rõ")?;
            patches.push((a.range_value(), next_id.to_string()));
            next_id = next_id
                .checked_add(1)
                .ok_or("Định danh hình vượt giới hạn")?;
        }
    }
    patch_xml_fragment(source, 0..source.len(), patches)
}
pub(super) fn zip_with_changes(
    bytes: &[u8],
    changed: &HashMap<String, String>,
    added: &[(String, String)],
) -> Result<Vec<u8>> {
    let mut before = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .set_raw_comment(before.comment().into())
        .map_err(err)?;
    let mut found = HashSet::new();
    for i in 0..before.len() {
        let f = before.by_index(i).map_err(err)?;
        let name = f.name().map_err(err)?.into_owned();
        if let Some(data) = changed.get(&name) {
            found.insert(name.clone());
            let mut options = f.options().into_full_options();
            if !f.comment().is_empty() {
                options = options.with_file_comment(f.comment());
            }
            writer.start_file(&name, options).map_err(err)?;
            writer.write_all(data.as_bytes()).map_err(err)?;
        } else {
            writer.raw_copy_file(f).map_err(err)?;
        }
    }
    if found.len() != changed.len() {
        return Err("Thiếu part cần chỉnh".into());
    }
    for (name, data) in added {
        writer
            .start_file(
                name,
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated),
            )
            .map_err(err)?;
        writer.write_all(data.as_bytes()).map_err(err)?;
    }
    let result = writer.finish().map_err(err)?.into_inner();
    if result.len() > SNAPSHOT_LIMIT {
        return Err("Gói Word quá lớn để hoàn tác toàn phần".into());
    }
    let mut after = ZipArchive::new(Cursor::new(&result)).map_err(err)?;
    if after.has_duplicate_names()
        || after.len() != before.len() + added.len()
        || after.comment() != before.comment()
        || after
            .decompressed_size()
            .is_none_or(|s| s > 256 * 1024 * 1024)
    {
        return Err("Gói Word sau đổi không hợp lệ".into());
    }
    let mut left = [0u8; 65536];
    let mut right = [0u8; 65536];
    for i in 0..before.len() {
        let mut a = before.by_index(i).map_err(err)?;
        let mut b = after.by_index(i).map_err(err)?;
        let name = a.name().map_err(err)?.into_owned();
        if b.name().map_err(err)?.as_ref() != name {
            return Err("Thứ tự ZIP thay đổi".into());
        }
        if let Some(expected) = changed.get(&name) {
            let mut actual = Vec::new();
            b.take(LIMIT as u64 + 1)
                .read_to_end(&mut actual)
                .map_err(err)?;
            if actual != expected.as_bytes() {
                return Err("Part ghi sai".into());
            }
        } else {
            if a.size() != b.size() {
                return Err("Part không liên quan bị đổi".into());
            }
            let mut n = a.size();
            while n > 0 {
                let k = n.min(left.len() as u64) as usize;
                a.read_exact(&mut left[..k]).map_err(err)?;
                b.read_exact(&mut right[..k]).map_err(err)?;
                if left[..k] != right[..k] {
                    return Err("Part không liên quan bị đổi".into());
                }
                n -= k as u64;
            }
        }
    }
    for (i, (name, data)) in added.iter().enumerate() {
        let f = after.by_index(before.len() + i).map_err(err)?;
        if f.name().map_err(err)?.as_ref() != name {
            return Err("Tên part mới không khớp".into());
        }
        let mut actual = Vec::new();
        f.take(LIMIT as u64 + 1)
            .read_to_end(&mut actual)
            .map_err(err)?;
        if actual != data.as_bytes() {
            return Err("Part mới ghi sai".into());
        }
    }
    Ok(result)
}

impl WordDoc {
    pub fn section_hf_source(
        &self,
        section: usize,
        kind: SectionHfKind,
        variant: SectionHfVariant,
    ) -> Option<(usize, usize)> {
        self.parts
            .first()?
            .sections
            .get(..=section)?
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, s)| {
                s.references
                    .iter()
                    .find(|(k, v, _)| k == kind.reference() && v == variant.key())
                    .map(|(_, _, rid)| (i, rid))
            })
            .and_then(|(i, rid)| self.section_part(kind.reference(), rid).map(|p| (i, p)))
    }
    /// A link changes the visible story of this and following inherited
    /// sections. The previous independent part and relationship stay in ZIP.
    pub fn link_section_hf(
        &mut self,
        section: usize,
        kind: SectionHfKind,
        variant: SectionHfVariant,
        confirmed: bool,
    ) -> Result<bool> {
        if !confirmed {
            return Err("Cần xác nhận đổi đầu/chân trang đang hiển thị".into());
        }
        let base = self.table_base(0)?;
        let parsed = roxmltree::Document::parse(&base.original).map_err(err)?;
        let nodes = section_nodes(&parsed, &base)?;
        let sec = *nodes.get(section).ok_or("Không có section")?;
        let ns = sec.tag_name().namespace().unwrap();
        check_anchors(&nodes, &base, ns)?;
        let Some(old) = direct(sec, ns, kind, variant)? else {
            return Ok(false);
        };
        let previous = nodes[..section]
            .iter()
            .rev()
            .find_map(|s| direct(*s, ns, kind, variant).transpose())
            .transpose()?
            .ok_or("Phần trước chưa có đầu/chân trang loại này")?;
        let mut archive = ZipArchive::new(Cursor::new(&self.bytes)).map_err(err)?;
        let rel = xml(&mut archive, REL)?;
        let rel_doc = roxmltree::Document::parse(&rel).map_err(err)?;
        let relationships = rel_nodes(&rel_doc)?;
        let rel_type = format!("{}/{}", rel_namespace(ns), kind.stem());
        for node in [old, previous] {
            let rid = id_of(node, ns);
            let index = self
                .section_part(kind.reference(), rid)
                .ok_or("Không xác định part đầu/chân trang")?;
            let r = relationships
                .iter()
                .find(|n| n.attribute("Id") == Some(rid))
                .ok_or("Thiếu relationship")?;
            if r.attribute("Type") != Some(rel_type.as_str())
                || !matches!(r.attribute("TargetMode"), None | Some("Internal"))
                || member_target(r.attribute("Target").unwrap()).as_deref()
                    != Some(self.parts[index].name.as_str())
            {
                return Err("Relationship đầu/chân không khớp".into());
            }
        }
        let mut expected = base.sections.clone();
        expected[section]
            .references
            .retain(|(k, v, _)| k != kind.reference() || v != variant.key());
        let source = patch_xml_fragment(
            &base.original,
            0..base.original.len(),
            vec![(old.range(), String::new())],
        )?;
        let next = parse_part(base.name.clone(), base.kind, source)?;
        if next.sections != expected
            || next.tables != base.tables
            || next.paragraphs.len() != base.paragraphs.len()
            || !base
                .paragraphs
                .iter()
                .zip(&next.paragraphs)
                .all(|(a, b)| same_paragraph_structure(a, b) && same_runs(a, b))
        {
            return Err("Kiểm chứng liên kết không khớp".into());
        }
        self.paper_group = 0;
        self.install_verified_part(0, next)
    }
    /// Create an independent story by cloning the currently inherited part or
    /// by creating a blank part where there was no effective story. Never
    /// replace an existing explicit reference or delete original parts.
    pub fn separate_section_hf(
        &mut self,
        section: usize,
        kind: SectionHfKind,
        variant: SectionHfVariant,
    ) -> Result<bool> {
        if self.locked_reason.is_some() {
            return Err("Tài liệu được bảo vệ".into());
        }
        let old_size = self
            .bytes
            .len()
            .saturating_add(self.parts.iter().map(Part::snapshot_size).sum::<usize>())
            .saturating_add(self.images.mem());
        if old_size > SNAPSHOT_LIMIT {
            return Err("Gói Word quá lớn để hoàn tác toàn phần".into());
        }
        // Snapshot all edits including unsaved header and body text, and leave
        // the current in-memory state untouched until the new ZIP is verified.
        let mut temp = tempfile::tempfile().map_err(err)?;
        self.save(&mut temp)?;
        temp.rewind().map_err(err)?;
        let mut bytes = Vec::new();
        temp.take(SNAPSHOT_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if bytes.len() > SNAPSHOT_LIMIT {
            return Err("Gói Word quá lớn".into());
        }
        let snapshot = WordDoc::open(bytes)?;
        if snapshot.parts.len() != self.parts.len()
            || snapshot
                .parts
                .iter()
                .zip(&self.parts)
                .any(|(a, b)| a.name != b.name || !same_part_content(a, b))
        {
            return Err("Bản khôi phục trước sửa không khớp".into());
        }
        let base = &snapshot.parts[0];
        let parsed = roxmltree::Document::parse(&base.original).map_err(err)?;
        let nodes = section_nodes(&parsed, base)?;
        let sec = *nodes.get(section).ok_or("Không có section")?;
        let ns = sec.tag_name().namespace().unwrap();
        let rel_ns = rel_namespace(ns);
        check_anchors(&nodes, base, ns)?;
        if direct(sec, ns, kind, variant)?.is_some() {
            return Ok(false);
        }
        let inherited = nodes[..section]
            .iter()
            .rev()
            .find_map(|s| direct(*s, ns, kind, variant).transpose())
            .transpose()?;
        let inherited_id = inherited.map(|n| id_of(n, ns));
        let source_part = if let Some(id) = inherited_id {
            let index = snapshot
                .section_part(kind.reference(), id)
                .ok_or("Không xác định phần được liên kết")?;
            Some(&snapshot.parts[index])
        } else {
            None
        };
        let mut archive = ZipArchive::new(Cursor::new(&snapshot.bytes)).map_err(err)?;
        let names = archive
            .file_names()
            .map(|n| n.map(|n| n.into_owned()).map_err(err))
            .collect::<Result<HashSet<_>>>()?;
        let mut reserved = names
            .iter()
            .map(|n| n.to_ascii_lowercase())
            .collect::<HashSet<_>>();
        let mut changed = HashMap::new();
        let mut added = vec![];
        let rel_present = names.contains(REL);
        let rel_xml = if rel_present {
            xml(&mut archive, REL)?
        } else {
            format!(r#"<Relationships xmlns="{REL_NS}"/>"#)
        };
        let relationships_doc = roxmltree::Document::parse(&rel_xml).map_err(err)?;
        let relationships = rel_nodes(&relationships_doc)?;
        for r in &relationships {
            if r.attribute("TargetMode") != Some("External") {
                if let Some(name) = resolved_target(MAIN, r.attribute("Target").unwrap()) {
                    reserved.insert(name.to_ascii_lowercase());
                }
            }
        }
        let rel_type = format!("{rel_ns}/{}", kind.stem());
        if let (Some(id), Some(p)) = (inherited_id, source_part) {
            let r = relationships
                .iter()
                .find(|n| n.attribute("Id") == Some(id))
                .ok_or("Thiếu relationship gốc")?;
            if r.attribute("Type") != Some(rel_type.as_str())
                || r.attribute("TargetMode") == Some("External")
                || member_target(r.attribute("Target").unwrap()).as_deref() != Some(p.name.as_str())
            {
                return Err("Relationship gốc không khớp loại đầu/chân".into());
            }
        }
        let rid = (1..=10000)
            .map(|i| format!("rIdDTSection{i}"))
            .find(|id| {
                !relationships
                    .iter()
                    .any(|r| r.attribute("Id") == Some(id.as_str()))
            })
            .ok_or("Không còn mã relationship")?;
        let type_xml = xml(&mut archive, TYPES)?;
        let type_doc = roxmltree::Document::parse(&type_xml).map_err(err)?;
        let type_root = type_doc.root_element();
        if !type_root.has_tag_name((TYPE_NS, "Types")) {
            return Err("Content types không hợp lệ".into());
        }
        let mut overrides = HashMap::new();
        let mut default_rels = false;
        for n in type_root.children().filter(|n| n.is_element()) {
            if n.has_tag_name((TYPE_NS, "Override")) {
                let name = n
                    .attribute("PartName")
                    .and_then(|s| s.strip_prefix('/'))
                    .ok_or("Thiếu tên content type")?;
                let typ = n.attribute("ContentType").ok_or("Thiếu content type")?;
                if overrides.insert(name, typ).is_some() {
                    return Err("Content type trùng".into());
                }
                reserved.insert(name.to_ascii_lowercase());
            } else if n.has_tag_name((TYPE_NS, "Default")) {
                if n.attribute("Extension") == Some("rels") {
                    if default_rels
                        || n.attribute("ContentType")
                            != Some("application/vnd.openxmlformats-package.relationships+xml")
                    {
                        return Err("Content type relationships không rõ".into());
                    }
                    default_rels = true;
                }
            } else {
                return Err("Content types không rõ".into());
            }
        }
        if !default_rels {
            return Err("Thiếu content type relationships".into());
        }
        let ct = kind.content_type();
        if let Some(p) = source_part {
            if overrides.get(p.name.as_str()).copied() != Some(ct.as_str()) {
                return Err("Content type đầu/chân gốc không rõ".into());
            }
        }
        // Same directory as source: relative relationship targets keep the
        // same meaning. Reserve both names even if a dangling reference exists.
        let dir = source_part
            .and_then(|p| p.name.rsplit_once('/').map(|(d, _)| d))
            .unwrap_or("word");
        if !dir
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.'))
        {
            return Err("Thư mục part không hỗ trợ".into());
        }
        let name = (1..=10000)
            .map(|i| format!("{dir}/{}DTSection{i}.xml", kind.stem()))
            .find(|n| {
                !reserved.contains(&n.to_ascii_lowercase())
                    && part_rels(n).is_ok_and(|r| !reserved.contains(&r.to_ascii_lowercase()))
            })
            .ok_or("Không còn tên part mới")?;
        let data = if let Some(p) = source_part {
            let old_rels = part_rels(&p.name)?;
            let new_rels = part_rels(&name)?;
            let ids = if names.contains(&old_rels) {
                let rels = xml(&mut archive, &old_rels)?;
                let ids = verify_part_relationships(&rels, &p.name, &names, rel_ns)?;
                added.push((new_rels, rels));
                ids
            } else {
                HashSet::new()
            };
            let first_id = if p.original.contains("docPr") || p.original.contains("cNvPr") {
                next_drawing_id(&mut archive, &names)?
            } else {
                1
            };
            clone_xml(&p.original, kind, ns, &ids, first_id)?
        } else {
            format!(
                r#"<w:{} xmlns:w="{ns}"><w:p/></w:{}>"#,
                kind.kind().root(),
                kind.kind().root()
            )
        };
        let relation_name =
            element_name(&rel_xml, relationships_doc.root_element(), "Relationship")?;
        let target = name.strip_prefix("word/").ok_or("Đích part ngoài Word")?;
        let rel_new = append_root(
            &rel_xml,
            relationships_doc.root_element(),
            &format!(
                r#"<{relation_name} Id="{rid}" Type="{rel_type}" Target="{}"/>"#,
                escape(target)
            ),
        )?;
        if rel_present {
            changed.insert(REL.into(), rel_new);
        } else {
            added.push((REL.into(), rel_new));
        }
        let override_name = element_name(&type_xml, type_root, "Override")?;
        let type_new = append_root(
            &type_xml,
            type_root,
            &format!(
                r#"<{override_name} PartName="/{}" ContentType="{ct}"/>"#,
                escape(&name)
            ),
        )?;
        changed.insert(TYPES.into(), type_new);
        changed.insert(
            MAIN.into(),
            insert_ref(&base.original, sec, ns, kind, variant, &rid)?,
        );
        added.push((name.clone(), data.clone()));
        drop(archive);
        let result = zip_with_changes(&snapshot.bytes, &changed, &added)?;
        let next = WordDoc::open(result)?;
        let mut expected = base.sections.clone();
        expected[section].references.insert(
            0,
            (kind.reference().into(), variant.key().into(), rid.clone()),
        );
        let checked = &next.parts[0];
        if next.locked_reason.is_some()
            || checked.sections != expected
            || checked.tables != base.tables
            || checked.paragraphs.len() != base.paragraphs.len()
            || !base
                .paragraphs
                .iter()
                .zip(&checked.paragraphs)
                .all(|(a, b)| same_paragraph_structure(a, b) && same_runs(a, b))
            || next.parts.len() != snapshot.parts.len() + 1
            || snapshot.parts.iter().skip(1).any(|old| {
                !next.parts.iter().any(|p| {
                    p.name == old.name && p.original == old.original && same_part_content(p, old)
                })
            })
        {
            return Err("Kiểm chứng gói sau tạo đầu/chân không khớp".into());
        }
        let index = next
            .section_part(kind.reference(), &rid)
            .ok_or("Không tìm thấy part mới")?;
        if next.parts[index].name != name || next.parts[index].original != data {
            return Err("Part mới không khớp".into());
        }
        let new_size = next
            .bytes
            .len()
            .saturating_add(next.parts.iter().map(Part::snapshot_size).sum::<usize>())
            .saturating_add(next.images.mem());
        if new_size > SNAPSHOT_LIMIT {
            return Err("Gói Word sau đổi quá lớn để hoàn tác".into());
        }
        self.images.clear_textures();
        let other = PackageState {
            images: std::mem::replace(&mut self.images, next.images),
            bytes: std::mem::replace(&mut self.bytes, next.bytes),
            parts: std::mem::replace(&mut self.parts, next.parts),
            section_parts: std::mem::replace(&mut self.section_parts, next.section_parts),
        };
        Self::push_history(&mut self.undo, History::Package(Box::new(other)));
        self.redo.clear();
        self.reset_after_package();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SectionHfKind::{Footer, Header};
    use SectionHfVariant::{Default, First};
    fn save(w: &WordDoc) -> Vec<u8> {
        let mut f = tempfile::tempfile().unwrap();
        w.save(&mut f).unwrap();
        f.rewind().unwrap();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        bytes
    }
    fn member(bytes: &[u8], path: &str) -> String {
        xml(&mut ZipArchive::new(Cursor::new(bytes)).unwrap(), path).unwrap()
    }
    fn same_members(before: &[u8], after: &[u8], changed: &[&str]) {
        let mut a = ZipArchive::new(Cursor::new(before)).unwrap();
        let mut b = ZipArchive::new(Cursor::new(after)).unwrap();
        assert_eq!(a.comment(), b.comment());
        for i in 0..a.len() {
            let mut x = a.by_index(i).unwrap();
            let name = x.name().unwrap().into_owned();
            if changed.contains(&name.as_str()) {
                continue;
            }
            let mut y = b.by_name(&name).unwrap();
            let mut left = Vec::new();
            let mut right = Vec::new();
            x.read_to_end(&mut left).unwrap();
            y.read_to_end(&mut right).unwrap();
            assert_eq!(left, right, "{name}");
        }
    }
    #[test]
    fn section_hf_link_confirm_toggle_first_preserves_old_part() {
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let (_, old) = w.section_hf_source(1, Header, Default).unwrap();
        let (_, prev) = w.section_hf_source(0, Header, Default).unwrap();
        let old_name = w.parts[old].name.clone();
        assert!(w.link_section_hf(1, Header, First, true).is_err());
        assert!(w.link_section_hf(1, Header, Default, false).is_err());
        assert_eq!(save(&w), bytes);
        assert!(w.link_section_hf(1, Header, Default, true).unwrap());
        let linked = save(&w);
        assert_eq!(w.section_hf_source(1, Header, Default), Some((0, prev)));
        assert_eq!(member(&linked, &old_name), member(&bytes, &old_name));
        same_members(&bytes, &linked, &[MAIN]);
        assert!(w.edit_section(1, SectionEdit::TitlePage(false)).unwrap());
        let ordinary = save(&w);
        assert!(
            WordDoc::open(ordinary.clone())
                .unwrap()
                .section_hf_source(1, Header, First)
                .is_some()
        );
        assert!(!w.parts[0].sections[1].first_page);
        assert!(w.undo());
        assert_eq!(save(&w), linked);
        assert!(w.undo());
        assert_eq!(save(&w), bytes);
        assert!(w.redo());
        assert!(w.redo());
        assert_eq!(save(&w), ordinary);
    }
    #[test]
    fn section_hf_separate_image_and_hyperlink_keeps_dependencies_and_history() {
        let bytes = include_bytes!("../tests/data/hf-linked-picture.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let (i, p) = w.section_hf_source(1, Header, Default).unwrap();
        assert_eq!(i, 0);
        assert!(
            w.edit_paragraph(p, 0, "Đầu trang chung đã sửa".into(), None, None)
                .unwrap()
        );
        let dirty = save(&w);
        assert!(w.separate_section_hf(1, Header, Default).unwrap());
        let detached = save(&w);
        let (_, new) = w.section_hf_source(1, Header, Default).unwrap();
        assert_ne!(p, new);
        assert_eq!(w.parts[new].paragraphs[0].plain(), "Đầu trang chung đã sửa");
        assert_eq!(w.section_hf_source(0, Header, Default), Some((0, p)));
        let name = w.parts[new].name.clone();
        let old_name = w.parts[p].name.clone();
        assert_eq!(
            member(&detached, &part_rels(&name).unwrap()),
            member(&dirty, &part_rels(&old_name).unwrap())
        );
        let fresh = member(&detached, &name);
        assert!(fresh.contains(r#"<wp:docPr id="2""#));
        assert!(fresh.contains(r#"<pic:cNvPr id="3""#));
        same_members(&dirty, &detached, &[MAIN, REL, TYPES]);
        assert!(
            w.edit_paragraph(new, 0, "Đầu trang riêng B".into(), None, None)
                .unwrap()
        );
        let edited = save(&w);
        let reopened = WordDoc::open(edited.clone()).unwrap();
        let (_, a) = reopened.section_hf_source(0, Header, Default).unwrap();
        let (_, b) = reopened.section_hf_source(1, Header, Default).unwrap();
        assert_eq!(
            reopened.parts[a].paragraphs[0].plain(),
            "Đầu trang chung đã sửa"
        );
        assert_eq!(reopened.parts[b].paragraphs[0].plain(), "Đầu trang riêng B");
        assert!(w.undo());
        assert_eq!(save(&w), detached);
        assert!(w.undo());
        assert_eq!(save(&w), dirty);
        assert!(w.undo());
        assert_eq!(save(&w), bytes);
        for _ in 0..3 {
            assert!(w.redo());
        }
        assert_eq!(save(&w), edited);
        if let Ok(dir) = std::env::var("DT_WORD_HF_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            let dir = std::path::Path::new(&dir);
            for (n, b) in [
                ("hf-dirty.docx", dirty),
                ("hf-detached.docx", detached),
                ("hf-edited.docx", edited),
            ] {
                std::fs::write(dir.join(n), b).unwrap();
            }
        }
    }
    #[test]
    fn section_hf_create_blank_first_footer_and_edit_then_undo() {
        let bytes = include_bytes!("../tests/data/hf-linked-picture.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.section_hf_source(1, Footer, First).is_none());
        assert!(w.separate_section_hf(1, Footer, First).unwrap());
        let created = save(&w);
        let (_, p) = w.section_hf_source(1, Footer, First).unwrap();
        assert_eq!(w.parts[p].paragraphs.len(), 1);
        assert!(w.can_prepare_empty(p, 0));
        assert!(w.prepare_empty_paragraph(p, 0).unwrap());
        assert!(
            w.edit_paragraph(p, 0, "Chân trang đầu riêng".into(), None, None)
                .unwrap()
        );
        let changed = save(&w);
        assert!(w.edit_section(1, SectionEdit::TitlePage(true)).unwrap());
        let title = save(&w);
        let plan = crate::word_layout::pages(&w).unwrap();
        assert_eq!(
            plan.iter().find(|p| p.section == 1).unwrap().footer,
            Some(p)
        );
        assert!(w.undo());
        assert_eq!(save(&w), changed);
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(&w), created);
        assert!(w.undo());
        assert_eq!(save(&w), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(save(&w), title);
        same_members(&bytes, &title, &[MAIN, REL, TYPES]);
    }
    #[test]
    fn section_hf_refuses_complex_clone_and_ambiguous_targets() {
        let bytes = include_bytes!("../tests/data/hf-linked-picture.docx").to_vec();
        let old = member(&bytes, "word/header1.xml");
        for xml in [
            old.replace("<wp:inline", "<wp:anchor")
                .replace("</wp:inline>", "</wp:anchor>"),
            old.replace(
                "<w:p><w:pPr>",
                r#"<w:p><w:bookmarkStart w:id="1" w:name="x"/><w:pPr>"#,
            ),
            old.replace("r:embed=\"rId1\"", "r:embed=\"missing\""),
        ] {
            let source = zip_with_changes(
                &bytes,
                &HashMap::from([("word/header1.xml".into(), xml)]),
                &[],
            )
            .unwrap();
            let mut w = WordDoc::open(source.clone()).unwrap();
            assert!(w.separate_section_hf(1, Header, Default).is_err());
            assert!(!w.can_undo());
            assert_eq!(save(&w), source);
        }
        let rel = member(&bytes, "word/_rels/header1.xml.rels")
            .replace("media/image1.png", "../../not-present.png");
        let source = zip_with_changes(
            &bytes,
            &HashMap::from([("word/_rels/header1.xml.rels".into(), rel)]),
            &[],
        )
        .unwrap();
        let mut w = WordDoc::open(source.clone()).unwrap();
        assert!(w.separate_section_hf(1, Header, Default).is_err());
        assert_eq!(save(&w), source);
        assert!(
            resolved_target("word/a/header1.xml", "../media/image1.png")
                .is_some_and(|n| n == "word/media/image1.png")
        );
        assert!(resolved_target("word/header1.xml", "../../image.png").is_none());
    }
    #[test]
    fn section_hf_gui_link_separate_and_save() {
        use eframe::egui;
        use egui::{Event, Id, Modifiers, PointerButton, RawInput, Rect};
        let td = tempfile::tempdir().unwrap();
        let path = td.path().join("exam.docx");
        let bytes = include_bytes!("../tests/data/exam-synthetic.docx");
        std::fs::write(&path, bytes).unwrap();
        let mut doc = crate::document::Document::open(391, &path).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.show_sections = true;
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(Id::new(("word-section-edit-selection", 391u64)), 1usize));
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1200., 1000.),
                    )),
                    events,
                    ..std::default::Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        let click = |doc: &mut crate::document::Document, group: &str, label: &str| {
            render(doc, vec![]);
            render(doc, vec![]);
            let pos = ctx
                .data(|d| d.get_temp::<Rect>(Id::new((group, 391u64, label))))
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
        click(&mut doc, "word-hf-action", "confirm");
        click(&mut doc, "word-hf-action", "link");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.section_hf_source(1, Header, Default).unwrap().0,
            0,
            "{}",
            w.tool_notice
        );
        let linked = td.path().join("hf-linked.docx");
        doc.save(&linked).unwrap();
        let linked_bytes = std::fs::read(&linked).unwrap();
        click(&mut doc, "word-hf-action", "separate");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.section_hf_source(1, Header, Default).unwrap().0,
            1,
            "{}",
            w.tool_notice
        );
        let (_, part) = w.section_hf_source(1, Header, Default).unwrap();
        click(&mut doc, "word-hf-action", "edit");
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(w.part_index, part);
        let n = w.parts[part].paragraphs[0].plain().chars().count();
        let widget = Id::new(("word-paragraph", 391u64, part, 0usize, false));
        let mut state = egui::TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(n),
            )));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text(" – RIÊNG B".into())]);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[part].paragraphs[0].plain(),
            "PHỤ LỤC MÔ PHỎNG – PHẦN A – RIÊNG B",
            "{}",
            w.tool_notice
        );
        w.part_index = 0;
        w.show_sections = true;
        click(&mut doc, "word-section-action", "title");
        let separate = td.path().join("hf-exam-separate.docx");
        doc.save(&separate).unwrap();
        let separated_bytes = std::fs::read(&separate).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(!w.parts[0].sections[1].first_page);
        assert!(w.undo());
        assert!(w.undo());
        assert!(w.undo());
        assert_eq!(save(w), linked_bytes);
        assert!(w.undo());
        assert_eq!(save(w), bytes);
        for _ in 0..4 {
            assert!(w.redo());
        }
        assert_eq!(save(w), separated_bytes);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        if let Ok(dir) = std::env::var("DT_WORD_HF_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            let dir = std::path::Path::new(&dir);
            std::fs::write(dir.join("hf-linked.docx"), linked_bytes).unwrap();
            std::fs::write(dir.join("hf-exam-separate.docx"), separated_bytes).unwrap();
        }
    }
}
