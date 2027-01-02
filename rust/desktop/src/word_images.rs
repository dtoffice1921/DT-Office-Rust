//! Read-only rendering of verified inline PNG/JPEG pictures in imported DOCX.
//! The original ZIP remains authoritative; unsupported objects stay protected.
use super::*;
use crate::picture::{MAX_IMAGE_BYTES, Picture};
use eframe::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::{ImageFormat, ImageReader};
use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};
const TYPE_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const MAX_PREVIEWS: usize = 1024;
const MAX_PREVIEW_BYTES: usize = 32 * 1024 * 1024;
const MAX_READ_BYTES: usize = 64 * 1024 * 1024;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlinePicture {
    pub rid: String,
    pub width_twips: u32,
    pub height_twips: u32,
    pub label: String,
}
impl InlinePicture {
    pub fn fitted(&self, available: u32) -> (u32, u32) {
        let w = self.width_twips.min(available.max(1)).max(1);
        (
            w,
            ((u64::from(self.height_twips) * u64::from(w)) / u64::from(self.width_twips.max(1)))
                .max(1) as u32,
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureSlot {
    pub before_run: usize,
    pub source_order: usize,
    pub picture: Option<InlinePicture>,
}
fn one<'a, 'i>(
    n: roxmltree::Node<'a, 'i>,
    ns: &str,
    name: &str,
) -> Option<roxmltree::Node<'a, 'i>> {
    let mut it = n.children().filter(|n| n.has_tag_name((ns, name)));
    let x = it.next()?;
    it.next().is_none().then_some(x)
}
fn all_zero(node: roxmltree::Node<'_, '_>) -> bool {
    node.attributes()
        .all(|a| a.value() == "0" || a.value() == "false" || a.value() == "off")
}
fn parse_inline(drawing: roxmltree::Node<'_, '_>, ns: &str) -> Option<InlinePicture> {
    let strict = ns.as_bytes() == W_STRICT;
    let wp = if strict {
        "http://purl.oclc.org/ooxml/drawingml/wordprocessingDrawing"
    } else {
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
    };
    let a = if strict {
        "http://purl.oclc.org/ooxml/drawingml/main"
    } else {
        "http://schemas.openxmlformats.org/drawingml/2006/main"
    };
    let pic = if strict {
        "http://purl.oclc.org/ooxml/drawingml/picture"
    } else {
        "http://schemas.openxmlformats.org/drawingml/2006/picture"
    };
    let r = if strict {
        "http://purl.oclc.org/ooxml/officeDocument/relationships"
    } else {
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    };
    let inline = one(drawing, wp, "inline")?;
    if drawing.children().filter(|c| c.is_element()).count() != 1 {
        return None;
    }
    // Anchored objects, effects, crop, rotation, tile and alternate markup
    // are deliberately not guessed. Only the ordinary inline rectangle.
    let ext = one(inline, wp, "extent")?;
    let dim = |key| {
        ext.attribute(key)?
            .parse::<u64>()
            .ok()
            .filter(|v| (1..=86_400 * 635).contains(v))
    };
    let (cx, cy) = (dim("cx")?, dim("cy")?);
    if one(inline, wp, "effectExtent").is_some_and(|n| !all_zero(n)) {
        return None;
    }
    if inline
        .children()
        .filter(|c| c.is_element())
        .any(|n| n.tag_name().namespace() != Some(wp) && !n.has_tag_name((a, "graphic")))
    {
        return None;
    }
    let graphic = one(inline, a, "graphic")?;
    let data = one(graphic, a, "graphicData")?;
    if data.attribute("uri") != Some(pic) || data.children().filter(|n| n.is_element()).count() != 1
    {
        return None;
    }
    let p = one(data, pic, "pic")?;
    if p.children().filter(|n| n.is_element()).any(|n| {
        n.tag_name().namespace() != Some(pic)
            || !matches!(n.tag_name().name(), "nvPicPr" | "blipFill" | "spPr")
    }) {
        return None;
    }
    let fill = one(p, pic, "blipFill")?;
    let blip = one(fill, a, "blip")?;
    if blip.attribute((r, "link")).is_some() || blip.children().any(|n| n.is_element()) {
        return None;
    }
    let rid = blip.attribute((r, "embed"))?.to_owned();
    if rid.is_empty() || rid.len() > 256 || rid.chars().any(char::is_control) {
        return None;
    }
    if fill.children().filter(|n| n.is_element()).any(|n| {
        n.tag_name().namespace() != Some(a)
            || !matches!(n.tag_name().name(), "blip" | "srcRect" | "stretch")
    }) {
        return None;
    }
    if one(fill, a, "srcRect").is_some_and(|n| !all_zero(n)) {
        return None;
    }
    let stretch = one(fill, a, "stretch")?;
    if stretch
        .children()
        .filter(|n| n.is_element())
        .any(|n| !n.has_tag_name((a, "fillRect")) || !all_zero(n))
    {
        return None;
    }
    let props = one(p, pic, "spPr")?;
    if props.children().filter(|n| n.is_element()).any(|n| {
        n.tag_name().namespace() != Some(a)
            || !matches!(n.tag_name().name(), "xfrm" | "prstGeom" | "noFill")
    }) {
        return None;
    }
    let xfrm = one(props, a, "xfrm")?;
    if !all_zero(xfrm) {
        return None;
    }
    if one(xfrm, a, "off").is_some_and(|n| !all_zero(n)) {
        return None;
    }
    if let Some(e) = one(xfrm, a, "ext") {
        if e.attribute("cx")?.parse::<u64>().ok() != Some(cx)
            || e.attribute("cy")?.parse::<u64>().ok() != Some(cy)
        {
            return None;
        }
    }
    if one(props, a, "prstGeom")?.attribute("prst") != Some("rect") {
        return None;
    }
    let label = one(inline, wp, "docPr")
        .and_then(|n| n.attribute("descr").or_else(|| n.attribute("name")))
        .unwrap_or("Ảnh inline")
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    Some(InlinePicture {
        rid,
        width_twips: ((cx + 317) / 635).max(1) as u32,
        height_twips: ((cy + 317) / 635).max(1) as u32,
        label,
    })
}
// Called on the same exact roxmltree paragraph anchor already verified for
// style hints. Never display duplicated Choice/Fallback or nested textbox art.
pub(super) fn attach(p: &mut Paragraph, pn: roxmltree::Node<'_, '_>, ns: &str) {
    if p.embedded || !p.has_picture {
        return;
    }
    let mut slots = vec![];
    let mut skipped = false;
    for n in pn.descendants().filter(|n| {
        n.is_element()
            && n.tag_name().namespace() == Some(ns)
            && matches!(n.tag_name().name(), "drawing" | "pict" | "object")
    }) {
        if n.ancestors().skip(1).find(|a| a.has_tag_name((ns, "p"))) != Some(pn) {
            continue;
        }
        if slots.len() >= 128 {
            skipped = true;
            break;
        }
        let direct = n
            .parent()
            .is_some_and(|r| r.has_tag_name((ns, "r")) && r.parent() == Some(pn));
        if !direct {
            skipped = true;
            continue;
        }
        let before_run = p.runs.partition_point(|r| r.tag.start < n.range().start);
        let picture = if n.has_tag_name((ns, "drawing")) {
            parse_inline(n, ns)
        } else {
            None
        };
        slots.push(PictureSlot {
            before_run,
            source_order: n.range().start,
            picture,
        });
    }
    p.picture_slots = slots;
    p.picture_other = skipped || p.picture_slots.is_empty();
}
#[derive(Debug)]
pub struct ImageAsset {
    pub pixels: (u32, u32),
    pub mime: &'static str,
    path: String,
    len: usize,
}
struct TextureEntry {
    handle: TextureHandle,
    bytes: usize,
    pass: u64,
}
#[derive(Default)]
pub struct ImageStore {
    by_ref: HashMap<(String, String), Arc<ImageAsset>>,
    textures: RefCell<HashMap<String, TextureEntry>>,
    failed: RefCell<HashSet<String>>,
    texture_bytes: Cell<usize>,
}
fn types(source: &str) -> Result<(HashMap<String, String>, HashMap<String, String>)> {
    let d = roxmltree::Document::parse(source).map_err(err)?;
    let root = d.root_element();
    if !root.has_tag_name((TYPE_NS, "Types")) {
        return Err("Content types không rõ".into());
    }
    let mut defaults = HashMap::new();
    let mut overrides = HashMap::new();
    for n in root.children().filter(|n| n.is_element()) {
        let value = n
            .attribute("ContentType")
            .ok_or("Thiếu content type")?
            .to_owned();
        if n.has_tag_name((TYPE_NS, "Default")) {
            let ext = n
                .attribute("Extension")
                .ok_or("Thiếu extension")?
                .to_ascii_lowercase();
            if defaults.insert(ext, value).is_some() {
                return Err("Content type trùng".into());
            }
        } else if n.has_tag_name((TYPE_NS, "Override")) {
            let path = n
                .attribute("PartName")
                .and_then(|v| v.strip_prefix('/'))
                .ok_or("Thiếu part name")?
                .to_owned();
            if overrides.insert(path, value).is_some() {
                return Err("Content type trùng".into());
            }
        } else {
            return Err("Content type không rõ".into());
        }
    }
    Ok((defaults, overrides))
}
fn image_relations(source: &str, owner: &str) -> Result<HashMap<String, String>> {
    let d = roxmltree::Document::parse(source).map_err(err)?;
    if !d.root_element().has_tag_name((REL_NS, "Relationships")) {
        return Err("Relationship không rõ".into());
    }
    let mut seen = HashSet::new();
    let mut map = HashMap::new();
    for n in d.root_element().children().filter(|n| n.is_element()) {
        if !n.has_tag_name((REL_NS, "Relationship")) {
            return Err("Relationship không rõ".into());
        }
        let id = n.attribute("Id").ok_or("Thiếu relationship ID")?;
        if id.is_empty() || !seen.insert(id) {
            return Err("Relationship trùng".into());
        }
        if !matches!(
            n.attribute("Type"),
            Some(
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
                    | "http://purl.oclc.org/ooxml/officeDocument/relationships/image"
            )
        ) {
            continue;
        }
        if !matches!(n.attribute("TargetMode"), None | Some("Internal")) {
            continue;
        }
        if let Some(target) = n
            .attribute("Target")
            .and_then(|t| hf::resolved_target(owner, t))
        {
            map.insert(id.to_owned(), target);
        }
    }
    Ok(map)
}
impl ImageStore {
    pub(super) fn load<R: Read + Seek>(
        z: &mut ZipArchive<R>,
        parts: &[Part],
        names: &HashSet<String>,
    ) -> Self {
        let mut out = Self::default();
        if !parts.iter().any(|p| {
            p.paragraphs
                .iter()
                .any(|p| p.picture_slots.iter().any(|s| s.picture.is_some()))
        }) {
            return out;
        }
        let Ok((defaults, overrides)) = xml(z, "[Content_Types].xml").and_then(|s| types(&s))
        else {
            return out;
        };
        let mut cached = HashMap::<String, Option<Arc<ImageAsset>>>::new();
        let mut read = 0usize;
        for part in parts {
            let mut seen = HashSet::new();
            let needed = part
                .paragraphs
                .iter()
                .flat_map(|p| &p.picture_slots)
                .filter_map(|s| s.picture.as_ref().map(|p| p.rid.clone()))
                .filter(|rid| seen.insert(rid.clone()))
                .collect::<Vec<_>>();
            if needed.is_empty() {
                continue;
            }
            let Ok(rel_file) = hf::part_rels(&part.name) else {
                continue;
            };
            if !names.contains(&rel_file) {
                continue;
            }
            let Ok(rels) = xml(z, &rel_file).and_then(|s| image_relations(&s, &part.name)) else {
                continue;
            };
            for rid in needed {
                let Some(path) = rels.get(&rid).filter(|p| names.contains(*p)) else {
                    continue;
                };
                if !cached.contains_key(path) {
                    if cached.len() >= MAX_PREVIEWS || read >= MAX_READ_BYTES {
                        continue;
                    }
                    let asset = (|| {
                        let typ = overrides.get(path).or_else(|| {
                            path.rsplit_once('.')
                                .and_then(|(_, ext)| defaults.get(&ext.to_ascii_lowercase()))
                        })?;
                        if !matches!(typ.as_str(), "image/png" | "image/jpeg") {
                            return None;
                        }
                        let mut f = z.by_name(path).ok()?;
                        let len = usize::try_from(f.size()).ok()?;
                        if len == 0
                            || len > MAX_IMAGE_BYTES
                            || read.saturating_add(len) > MAX_READ_BYTES
                        {
                            return None;
                        }
                        read += len;
                        let mut bytes = Vec::with_capacity(len);
                        f.by_ref()
                            .take(MAX_IMAGE_BYTES as u64 + 1)
                            .read_to_end(&mut bytes)
                            .ok()?;
                        if bytes.len() != len {
                            return None;
                        }
                        // Only inspect headers at open. Raster decoding and
                        // texture allocation are deferred until a view needs it.
                        let format = image::guess_format(&bytes).ok()?;
                        let mime = match format {
                            ImageFormat::Png => "image/png",
                            ImageFormat::Jpeg => "image/jpeg",
                            _ => return None,
                        };
                        if mime != typ {
                            return None;
                        }
                        let pixels = ImageReader::with_format(Cursor::new(&bytes), format)
                            .into_dimensions()
                            .ok()?;
                        let (w, h) = pixels;
                        if w == 0
                            || h == 0
                            || w > 8192
                            || h > 8192
                            || u64::from(w) * u64::from(h) > 20_000_000
                        {
                            return None;
                        }
                        Some(Arc::new(ImageAsset {
                            pixels,
                            mime,
                            path: path.clone(),
                            len,
                        }))
                    })();
                    cached.insert(path.clone(), asset);
                }
                if let Some(Some(asset)) = cached.get(path) {
                    out.by_ref.insert((part.name.clone(), rid), asset.clone());
                }
            }
        }
        out
    }
    pub(super) fn mem(&self) -> usize {
        // Textures are cleared before a package state enters history.
        self.by_ref
            .iter()
            .map(|((p, r), a)| p.len() + r.len() + a.path.len() + 128)
            .sum()
    }
    pub(super) fn clear_textures(&self) {
        self.textures.borrow_mut().clear();
        self.failed.borrow_mut().clear();
        self.texture_bytes.set(0);
    }
    fn asset(&self, part: &str, rid: &str) -> Option<&Arc<ImageAsset>> {
        self.by_ref.get(&(part.to_owned(), rid.to_owned()))
    }
    fn reserve_texture(&self, bytes: usize, pass: u64, budget: usize) -> bool {
        if bytes > budget {
            return false;
        }
        let mut cache = self.textures.borrow_mut();
        while self.texture_bytes.get().saturating_add(bytes) > budget {
            let Some(old) = cache
                .iter()
                .filter(|(_, e)| e.pass < pass)
                .min_by_key(|(_, e)| e.pass)
                .map(|(k, _)| k.clone())
            else {
                return false;
            };
            if let Some(entry) = cache.remove(&old) {
                self.texture_bytes
                    .set(self.texture_bytes.get().saturating_sub(entry.bytes));
            }
        }
        true
    }
    fn texture(
        &self,
        ctx: &Context,
        archive: &[u8],
        part: &str,
        rid: &str,
    ) -> Option<TextureHandle> {
        let a = self.asset(part, rid)?;
        let pass = ctx.cumulative_pass_nr();
        if let Some(t) = self.textures.borrow_mut().get_mut(&a.path) {
            t.pass = pass;
            return Some(t.handle.clone());
        }
        if self.failed.borrow().contains(&a.path) {
            return None;
        }
        let mut deferred = false;
        let result = (|| {
            // Always load from the authorized in-memory package snapshot,
            // never from a path on disk or an external relationship.
            let mut z = ZipArchive::new(Cursor::new(archive)).ok()?;
            let mut f = z.by_name(&a.path).ok()?;
            if usize::try_from(f.size()).ok() != Some(a.len) || a.len > MAX_IMAGE_BYTES {
                return None;
            }
            let mut bytes = Vec::with_capacity(a.len);
            f.by_ref()
                .take(MAX_IMAGE_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            if bytes.len() != a.len {
                return None;
            }
            let pic = Picture::decode(bytes, a.path.clone()).ok()?;
            if pic.pixels != a.pixels || pic.mime() != a.mime {
                return None;
            }
            let size = pic.rgba.len();
            if !self.reserve_texture(size, pass, MAX_PREVIEW_BYTES) {
                deferred = true;
                return None;
            }
            let image = ColorImage::from_rgba_unmultiplied(pic.preview_size, &pic.rgba);
            let t = ctx.load_texture(
                format!("DOCX inline image {}", a.path),
                image,
                TextureOptions::LINEAR,
            );
            self.textures.borrow_mut().insert(
                a.path.clone(),
                TextureEntry {
                    handle: t.clone(),
                    bytes: size,
                    pass,
                },
            );
            self.texture_bytes
                .set(self.texture_bytes.get().saturating_add(size));
            Some(t)
        })();
        if result.is_none() && !deferred {
            self.failed.borrow_mut().insert(a.path.clone());
        }
        result
    }
}
impl WordDoc {
    pub fn imported_image_info(
        &self,
        part: usize,
        rid: &str,
    ) -> Option<((u32, u32), &'static str)> {
        let a = self.images.asset(&self.parts.get(part)?.name, rid)?;
        Some((a.pixels, a.mime))
    }
    pub fn imported_image_texture(
        &self,
        ctx: &Context,
        part: usize,
        rid: &str,
    ) -> Option<TextureHandle> {
        self.images
            .texture(ctx, &self.bytes, &self.parts.get(part)?.name, rid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE: &[u8] = include_bytes!("../tests/data/inline-image.docx");
    fn save(w: &WordDoc) -> Vec<u8> {
        let mut f = tempfile::tempfile().unwrap();
        w.save(&mut f).unwrap();
        f.rewind().unwrap();
        let mut bytes = vec![];
        f.read_to_end(&mut bytes).unwrap();
        bytes
    }
    fn member(bytes: &[u8], path: &str) -> String {
        xml(&mut ZipArchive::new(Cursor::new(bytes)).unwrap(), path).unwrap()
    }
    fn own_parts(w: &WordDoc) -> (usize, usize) {
        (
            w.parts.iter().position(|p| p.kind == Kind::Header).unwrap(),
            w.parts.iter().position(|p| p.kind == Kind::Footer).unwrap(),
        )
    }
    #[test]
    fn texture_budget_evicts_only_previous_pass() {
        let ctx = eframe::egui::Context::default();
        let store = ImageStore::default();
        let pixel = ColorImage::from_rgba_unmultiplied([1, 1], &[255, 255, 255, 255]);
        store.textures.borrow_mut().insert(
            "old".into(),
            TextureEntry {
                handle: ctx.load_texture("old", pixel.clone(), TextureOptions::LINEAR),
                bytes: 16,
                pass: 1,
            },
        );
        store.textures.borrow_mut().insert(
            "current".into(),
            TextureEntry {
                handle: ctx.load_texture("current", pixel, TextureOptions::LINEAR),
                bytes: 16,
                pass: 2,
            },
        );
        store.texture_bytes.set(32);
        assert!(store.reserve_texture(16, 2, 32));
        assert!(
            !store.textures.borrow().contains_key("old")
                && store.textures.borrow().contains_key("current")
        );
        assert!(!store.reserve_texture(32, 2, 32));
        assert!(store.reserve_texture(32, 3, 32));
        assert_eq!(store.texture_bytes.get(), 0);
    }
    #[test]
    fn inline_picture_geometry_order_and_owning_relationships() {
        let w = WordDoc::open(SOURCE.to_vec()).unwrap();
        let body = &w.parts[0];
        let p = body
            .paragraphs
            .iter()
            .find(|p| p.has_picture && p.plain().is_empty())
            .unwrap();
        let im = p.picture_slots[0].picture.as_ref().unwrap();
        assert_eq!((im.width_twips, im.height_twips), (1440, 720));
        assert_eq!(im.fitted(720), (720, 360));
        assert_eq!(p.picture_slots[0].before_run, 0);
        let mixed = body
            .paragraphs
            .iter()
            .find(|p| p.plain().contains("TRƯỚC ẢNH"))
            .unwrap();
        assert_eq!(mixed.picture_slots.len(), 1);
        assert_eq!(mixed.picture_slots[0].before_run, 1);
        assert!(mixed.runs[0].text.contains("TRƯỚC") && mixed.runs[1].text.contains("SAU"));
        assert!(!mixed.editable(), "mixed drawing remains protected");
        let fig = mixed.picture_slots[0].picture.as_ref().unwrap();
        assert_eq!((fig.width_twips, fig.height_twips), (720, 360));
        let (h, f) = own_parts(&w);
        let hp = w.parts[h]
            .paragraphs
            .iter()
            .find(|p| p.has_picture)
            .unwrap()
            .picture_slots[0]
            .picture
            .as_ref()
            .unwrap();
        let fp = w.parts[f]
            .paragraphs
            .iter()
            .find(|p| p.has_picture)
            .unwrap()
            .picture_slots[0]
            .picture
            .as_ref()
            .unwrap();
        assert_eq!(hp.rid, fp.rid, "same rId is local to its owner");
        let body_png = w.images.asset(&body.name, &im.rid).unwrap();
        let body_jpg = w.images.asset(&body.name, &fig.rid).unwrap();
        let header = w.images.asset(&w.parts[h].name, &hp.rid).unwrap();
        let footer = w.images.asset(&w.parts[f].name, &fp.rid).unwrap();
        assert!(Arc::ptr_eq(body_png, header) && Arc::ptr_eq(body_jpg, footer));
        assert_ne!(header.path, footer.path);
        assert!(
            w.images.textures.borrow().is_empty(),
            "no raster decoding at open"
        );
        assert_eq!((body_png.pixels, body_png.mime), ((120, 60), "image/png"));
        assert_eq!((body_jpg.pixels, body_jpg.mime), ((80, 40), "image/jpeg"));
        assert!(body.tables[0].rows[0].cells[1].paragraphs.iter().any(|&i| {
            body.paragraphs[i]
                .picture_slots
                .iter()
                .any(|s| s.picture.is_some())
        }));
        assert_eq!(w.images.by_ref.len(), 4);
        assert_eq!(save(&w), SOURCE);
    }
    #[test]
    fn inline_picture_external_bad_type_and_anchor_fallback_without_write() {
        let source = SOURCE.to_vec();
        let rel = member(&source, "word/_rels/header1.xml.rels");
        let external = rel.replace(
            "Target=\"media/image1.png\"",
            "Target=\"https://example.invalid/no-fetch.png\" TargetMode=\"External\"",
        );
        let missing = rel.replace(
            "Target=\"media/image1.png\"",
            "Target=\"../../missing.png\"",
        );
        for text in [external, missing] {
            let bytes = hf::zip_with_changes(
                &source,
                &HashMap::from([("word/_rels/header1.xml.rels".into(), text)]),
                &[],
            )
            .unwrap();
            let w = WordDoc::open(bytes.clone()).unwrap();
            let (h, f) = own_parts(&w);
            assert!(w.images.asset(&w.parts[h].name, "rId1").is_none());
            assert!(w.images.asset(&w.parts[f].name, "rId1").is_some());
            assert_eq!(save(&w), bytes);
        }
        let types = member(&source, "[Content_Types].xml").replace(
            "ContentType=\"image/png\"",
            "ContentType=\"application/octet-stream\"",
        );
        let bytes = hf::zip_with_changes(
            &source,
            &HashMap::from([("[Content_Types].xml".into(), types)]),
            &[],
        )
        .unwrap();
        let w = WordDoc::open(bytes.clone()).unwrap();
        assert!(w.images.asset(MAIN, "rId11").is_none());
        assert!(w.images.asset(MAIN, "rId12").is_some());
        assert_eq!(save(&w), bytes);
        let body = member(&source, MAIN)
            .replace("<wp:inline", "<wp:anchor")
            .replace("</wp:inline>", "</wp:anchor>");
        let bytes =
            hf::zip_with_changes(&source, &HashMap::from([(MAIN.into(), body)]), &[]).unwrap();
        let w = WordDoc::open(bytes.clone()).unwrap();
        assert!(
            w.parts[0]
                .paragraphs
                .iter()
                .filter(|p| p.has_picture)
                .all(|p| p.picture_slots.iter().all(|s| s.picture.is_none()))
        );
        assert!(w.images.asset(MAIN, "rId11").is_none());
        assert_eq!(save(&w), bytes);
    }
    #[test]
    fn cloned_header_inline_asset_remains_correct_through_undo_redo() {
        use crate::word::{SectionHfKind as K, SectionHfVariant as V};
        let bytes = include_bytes!("../tests/data/hf-linked-picture.docx").to_vec();
        let mut w = WordDoc::open(bytes.clone()).unwrap();
        let (_, h) = w.section_hf_source(1, K::Header, V::Default).unwrap();
        let im = &w.parts[h]
            .paragraphs
            .iter()
            .find(|p| p.has_picture)
            .unwrap()
            .picture_slots[0]
            .picture
            .as_ref()
            .unwrap();
        let original = w
            .images
            .asset(&w.parts[h].name, &im.rid)
            .unwrap()
            .path
            .clone();
        assert!(w.separate_section_hf(1, K::Header, V::Default).unwrap());
        let (_, new) = w.section_hf_source(1, K::Header, V::Default).unwrap();
        assert_ne!(new, h);
        let cloned = w.parts[new]
            .paragraphs
            .iter()
            .find(|p| p.has_picture)
            .unwrap()
            .picture_slots[0]
            .picture
            .as_ref()
            .unwrap();
        assert_eq!(
            w.images
                .asset(&w.parts[new].name, &cloned.rid)
                .unwrap()
                .path,
            original
        );
        let saved = save(&w);
        assert!(w.undo());
        assert_eq!(save(&w), bytes);
        assert_eq!(
            w.images.asset(&w.parts[h].name, "rId1").unwrap().path,
            original
        );
        assert!(w.redo());
        assert_eq!(save(&w), saved);
        assert_eq!(
            w.images.asset(&w.parts[new].name, "rId1").unwrap().path,
            original
        );
    }
    #[test]
    fn inline_picture_gui_page_table_header_footer_and_source_move_safe_save() {
        use eframe::egui;
        use egui::{Event, Id, RawInput, Rect, TextEdit};
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("inline.docx");
        std::fs::write(&source, SOURCE).unwrap();
        let mut doc = crate::document::Document::open(421, &source).unwrap();
        std::fs::rename(&source, td.path().join("renamed.docx")).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.show_paper = true;
        let (h, f) = own_parts(w);
        let idx = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "DÒNG AN TOÀN")
            .unwrap();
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
        render(&mut doc, vec![]);
        render(&mut doc, vec![]);
        for (part, rid) in [(0, "rId11"), (0, "rId12"), (h, "rId1"), (f, "rId1")] {
            let rect = ctx
                .data(|d| d.get_temp::<Rect>(Id::new(("word-inline-preview", part, rid))))
                .expect("picture must render in UI");
            assert!(rect.width() > 20. && rect.height() > 10.);
            assert!((rect.width() / rect.height() - 2.).abs() < 0.1, "{rect:?}");
        }
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.images.textures.borrow().len(),
            2,
            "same media uses one texture per target"
        );
        let widget = Id::new(("word-paragraph", 421u64, 0usize, idx, false));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        let n = w.parts[0].paragraphs[idx].plain().chars().count();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(n),
            )));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text(" ĐÃ SỬA".into())]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[idx].plain(),
            "DÒNG AN TOÀN ĐÃ SỬA",
            "{}",
            w.tool_notice
        );
        let out = td.path().join("inline-edited.docx");
        doc.save(&out).unwrap();
        let edited = std::fs::read(&out).unwrap();
        let reopened = WordDoc::open(edited.clone()).unwrap();
        assert_eq!(reopened.images.by_ref.len(), 4);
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
        if let Ok(dir) = std::env::var("DT_WORD_INLINE_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("inline-edited.docx"),
                edited,
            )
            .unwrap();
        }
    }
}
