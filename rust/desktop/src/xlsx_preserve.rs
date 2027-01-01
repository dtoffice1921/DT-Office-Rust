//! Guarded, byte-preserving Save As for imported XLSX. IronCalc is used for
//! display/calculation, not as a serializer of the source OOXML package.
use ironcalc::base::{Model, types::Cell};
use quick_xml::{Reader, escape::escape, events::Event};
use roxmltree::{Document, Node};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::File,
    io::{Cursor, Read, Seek, Write},
};
use zip::{ZipArchive, ZipWriter};

type Result<T> = std::result::Result<T, String>;
type Coord = (u32, i32, i32);
const SS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const LIMIT: usize = 1_000_000;
fn err(e: impl ToString) -> String {
    e.to_string()
}
#[derive(Clone, Debug, PartialEq)]
enum Value {
    Empty,
    Number(f64),
    Boolean(bool),
    Text(String),
    Other(String),
}
#[derive(Clone, Debug, PartialEq)]
struct Datum {
    style: i32,
    value: Value,
}
impl Default for Datum {
    fn default() -> Self {
        Self {
            style: 0,
            value: Value::Empty,
        }
    }
}
#[derive(Debug, PartialEq)]
struct Snapshot {
    sheets: Vec<(String, String)>,
    cells: BTreeMap<Coord, Datum>,
}
fn snapshot(model: &Model) -> Result<Snapshot> {
    let mut sheets = vec![];
    let mut cells = BTreeMap::new();
    let mut total = 0usize;
    for (i, s) in model.workbook.worksheets.iter().enumerate() {
        sheets.push((s.name.clone(), format!("{:?}", s.state)));
        for (row, col, c) in s.sheet_data.cells() {
            let value = match c.as_ref() {
                Cell::EmptyCell { .. } => Value::Empty,
                Cell::NumberCell { v, .. } => Value::Number(*v),
                Cell::BooleanCell { v, .. } => Value::Boolean(*v),
                Cell::SharedString { si, .. } => Value::Text(
                    model
                        .workbook
                        .shared_strings
                        .get(*si as usize)
                        .ok_or("Chỉ số chuỗi không hợp lệ")?
                        .clone(),
                ),
                other => Value::Other(format!("{other:?}")),
            };
            let datum = Datum {
                style: c.get_style(),
                value,
            };
            total += 1;
            if total > LIMIT {
                return Err("Sổ tính vượt giới hạn kiểm tra lưu an toàn".into());
            }
            if datum != Datum::default() {
                cells.insert((i as u32, row, col), datum);
            }
        }
    }
    Ok(Snapshot { sheets, cells })
}
pub struct ImportedWorkbook {
    bytes: Vec<u8>,
    base: Snapshot,
}
impl ImportedWorkbook {
    pub fn new(bytes: &[u8], model: &Model) -> Result<Self> {
        let base = snapshot(model)?;
        let z = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
        if z.has_duplicate_names() {
            return Err("Tệp XLSX có tên phần ZIP trùng nhau".into());
        }
        Ok(Self {
            bytes: bytes.to_vec(),
            base,
        })
    }
    pub fn write(&self, model: &Model, out: &mut File) -> Result<()> {
        let current = snapshot(model)?;
        if current.sheets != self.base.sheets {
            return Err(
                "Chưa hỗ trợ thay đổi cấu trúc trang tính của XLSX nhập; giữ nguyên nguồn".into(),
            );
        }
        if current == self.base {
            return out.write_all(&self.bytes).map_err(err);
        }
        let keys: BTreeSet<_> = self
            .base
            .cells
            .keys()
            .chain(current.cells.keys())
            .copied()
            .collect();
        let blank = Datum::default();
        let mut changes = BTreeMap::new();
        for key in keys {
            let a = self.base.cells.get(&key).unwrap_or(&blank);
            let b = current.cells.get(&key).unwrap_or(&blank);
            if a == b {
                continue;
            }
            // Auto-formatting or structural formula changes may require
            // modifying styles/calculation metadata; never silently drop them.
            if a.style != b.style && b.value != Value::Empty
                || matches!(a.value, Value::Other(_))
                || matches!(b.value, Value::Other(_))
            {
                return Err(
                    "Chưa hỗ trợ ghi công thức hoặc thay đổi kiểu ô phức tạp của XLSX nhập".into(),
                );
            }
            changes.insert(key, b.value.clone());
        }
        let mut source = ZipArchive::new(Cursor::new(&self.bytes)).map_err(err)?;
        let parts = worksheet_parts(&mut source, &self.base.sheets)?;
        let names = source
            .file_names()
            .map(|n| n.map(|n| n.into_owned()).map_err(err))
            .collect::<Result<Vec<_>>>()?;
        if names.iter().any(|n| {
            n.starts_with("_xmlsignatures/")
                || n.starts_with("xl/pivotCache/")
                || n.starts_with("xl/externalLinks/")
                || n == "xl/calcChain.xml"
                || n == "xl/connections.xml"
                || n.starts_with("xl/queryTables/")
                || n.starts_with("xl/model/")
        }) {
            return Err("Sổ tính có chữ ký, bảng tổng hợp, liên kết ngoài hoặc chuỗi tính; chưa thể sửa an toàn".into());
        }
        if self
            .base
            .cells
            .values()
            .any(|c| matches!(c.value, Value::Other(_)))
        {
            return Err(
                "Sổ tính có công thức hoặc kiểu ô chưa hỗ trợ; hiện chỉ lưu bản sao nguyên gốc"
                    .into(),
            );
        }
        for name in names
            .iter()
            .filter(|n| n.starts_with("xl/charts/") && n.ends_with(".xml"))
        {
            let xml = crate::ooxml::read(&mut source, name)?;
            let doc = Document::parse(&xml).map_err(err)?;
            for f in doc.descendants().filter(|n| tag(*n, CHART, "f")) {
                let range = f.text().ok_or("Tham chiếu biểu đồ không rõ")?;
                for &(sheet, row, col) in changes.keys() {
                    if chart_ref_contains(range, &self.base.sheets[sheet as usize].0, row, col)
                        .ok_or("Tham chiếu biểu đồ chưa hỗ trợ")?
                    {
                        return Err("Ô là nguồn dữ liệu biểu đồ; chưa thể cập nhật bộ nhớ đệm biểu đồ an toàn".into());
                    }
                }
            }
        }
        for name in names
            .iter()
            .filter(|n| n.starts_with("xl/tables/") && n.ends_with(".xml"))
        {
            let xml = crate::ooxml::read(&mut source, name)?;
            let doc = Document::parse(&xml).map_err(err)?;
            if doc
                .descendants()
                .any(|n| tag(n, SS, "calculatedColumnFormula") || tag(n, SS, "totalsRowFormula"))
            {
                return Err("Bảng có công thức cột hoặc hàng tổng; chưa hỗ trợ lưu an toàn".into());
            }
        }
        let shared_xml = if names.iter().any(|n| n == "xl/sharedStrings.xml") {
            Some(crate::ooxml::read(&mut source, "xl/sharedStrings.xml")?)
        } else {
            None
        };
        let shared = shared_xml
            .as_ref()
            .map(|x| Document::parse(x).map_err(err))
            .transpose()?;
        let mut shared_used = 0usize;
        let mut patches = HashMap::new();
        for (sheet, path) in parts.iter().enumerate() {
            let xml = crate::ooxml::read(&mut source, path)?;
            let doc = Document::parse(&xml).map_err(err)?;
            if doc.descendants().any(|n| tag(n, SS, "f")) {
                return Err(
                    "Sổ tính có công thức; chưa thể cập nhật giá trị tính toán an toàn".into(),
                );
            }
            let edit = changes
                .iter()
                .filter(|((i, _, _), _)| *i == sheet as u32)
                .map(|(&(i, r, c), v)| ((i, r, c), v.clone()))
                .collect::<BTreeMap<_, _>>();
            if !edit.is_empty() {
                let (patched, removed) =
                    patch_sheet(&xml, &doc, &edit, &self.base.cells, shared.as_ref())?;
                shared_used += removed;
                patches.insert(path.clone(), patched);
            }
        }
        if shared_used > 0 {
            let doc = shared.as_ref().ok_or("Thiếu bảng chuỗi gốc")?;
            if let Some(count) = doc.root_element().attribute_node("count") {
                let before = count.value().parse::<usize>().map_err(err)?;
                let after = before
                    .checked_sub(shared_used)
                    .ok_or("Số tham chiếu chuỗi không khớp")?;
                let mut xml = shared_xml.clone().ok_or("Thiếu bảng chuỗi")?;
                xml.replace_range(count.range_value(), &after.to_string());
                Document::parse(&xml).map_err(err)?;
                patches.insert("xl/sharedStrings.xml".into(), xml);
            }
        }
        let mut writer = ZipWriter::new(&mut *out);
        writer
            .set_raw_comment(source.comment().into())
            .map_err(err)?;
        for i in 0..source.len() {
            let f = source.by_index(i).map_err(err)?;
            let name = f.name().map_err(err)?.into_owned();
            if let Some(xml) = patches.get(&name) {
                let mut opts = f.options().into_full_options();
                if !f.comment().is_empty() {
                    opts = opts.with_file_comment(f.comment());
                }
                writer.start_file(&name, opts).map_err(err)?;
                writer.write_all(xml.as_bytes()).map_err(err)?;
            } else {
                writer.raw_copy_file(f).map_err(err)?;
            }
        }
        writer.finish().map_err(err)?;
        if out.metadata().map_err(err)?.len() > 64 * 1024 * 1024 {
            return Err("XLSX lưu vượt giới hạn 64 MiB".into());
        }
        out.rewind().map_err(err)?;
        let mut saved = ZipArchive::new(&mut *out).map_err(err)?;
        if saved.len() != source.len()
            || saved.comment() != source.comment()
            || saved
                .decompressed_size()
                .is_none_or(|s| s > 256 * 1024 * 1024)
        {
            return Err("Cấu trúc ZIP sau lưu không khớp".into());
        }
        let (mut a, mut b) = (vec![0u8; 65536], vec![0u8; 65536]);
        for i in 0..source.len() {
            let mut left = source.by_index(i).map_err(err)?;
            let mut right = saved.by_index(i).map_err(err)?;
            let name = left.name().map_err(err)?.into_owned();
            if right.name().map_err(err)?.as_ref() != name {
                return Err("Tên/thứ tự ZIP thay đổi".into());
            }
            if let Some(xml) = patches.get(&name) {
                let mut actual = vec![];
                right
                    .take(32 * 1024 * 1024 + 1)
                    .read_to_end(&mut actual)
                    .map_err(err)?;
                if actual != xml.as_bytes() {
                    return Err(format!("Ghi sai phần {name}"));
                }
            } else {
                if left.size() != right.size() {
                    return Err(format!("Kích thước thay đổi: {name}"));
                }
                let mut remain = left.size();
                while remain > 0 {
                    let n = remain.min(a.len() as u64) as usize;
                    left.read_exact(&mut a[..n]).map_err(err)?;
                    right.read_exact(&mut b[..n]).map_err(err)?;
                    if a[..n] != b[..n] {
                        return Err(format!("Phần ngoài vùng sửa thay đổi: {name}"));
                    }
                    remain -= n as u64;
                }
                if left.read(&mut a[..1]).map_err(err)? != 0
                    || right.read(&mut b[..1]).map_err(err)? != 0
                {
                    return Err("Kích thước ZIP sai".into());
                }
            }
        }
        drop(saved);
        Ok(())
    }
}
fn tag(n: Node, ns: &str, name: &str) -> bool {
    n.is_element() && n.tag_name().namespace() == Some(ns) && n.tag_name().name() == name
}
fn worksheet_parts(
    z: &mut ZipArchive<Cursor<&Vec<u8>>>,
    sheets: &[(String, String)],
) -> Result<Vec<String>> {
    let workbook = crate::ooxml::read(z, "xl/workbook.xml")?;
    let rels = crate::ooxml::read(z, "xl/_rels/workbook.xml.rels")?;
    let w = Document::parse(&workbook).map_err(err)?;
    let r = Document::parse(&rels).map_err(err)?;
    if !tag(w.root_element(), SS, "workbook") || !tag(r.root_element(), PKG, "Relationships") {
        return Err("Namespace workbook không hỗ trợ".into());
    }
    let mut links = HashMap::new();
    for n in r
        .root_element()
        .children()
        .filter(|n| tag(*n, PKG, "Relationship"))
    {
        let id = n.attribute("Id").ok_or("Thiếu Id liên kết")?;
        if links.insert(id, n).is_some() {
            return Err("Trùng Id liên kết".into());
        }
    }
    let parent = w
        .root_element()
        .children()
        .find(|n| tag(*n, SS, "sheets"))
        .ok_or("Thiếu sheets")?;
    let elements = parent
        .children()
        .filter(|n| n.is_element())
        .collect::<Vec<_>>();
    if elements.len() != sheets.len() {
        return Err("Số trang tính nguồn không khớp".into());
    }
    let mut out = vec![];
    for (i, n) in elements.into_iter().enumerate() {
        if !tag(n, SS, "sheet") || n.attribute("name") != Some(sheets[i].0.as_str()) {
            return Err("Tên trang tính nguồn không khớp".into());
        }
        let id = n.attribute((REL, "id")).ok_or("Thiếu r:id trang tính")?;
        let rel = links.get(id).ok_or("Thiếu liên kết trang tính")?;
        if rel.attribute("Type")
            != Some("http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet")
            || rel.attribute("TargetMode").is_some_and(|v| v != "Internal")
        {
            return Err("Liên kết trang tính không hỗ trợ".into());
        }
        let t = rel
            .attribute("Target")
            .ok_or("Thiếu đường dẫn trang tính")?;
        let name = if let Some(t) = t.strip_prefix('/') {
            t.to_owned()
        } else {
            format!("xl/{t}")
        };
        if !name.starts_with("xl/")
            || !name.ends_with(".xml")
            || name.split('/').any(|v| {
                v.is_empty()
                    || v == "."
                    || v == ".."
                    || !v
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
            })
            || out.contains(&name)
        {
            return Err("Đường dẫn trang tính không an toàn".into());
        }
        out.push(name);
    }
    Ok(out)
}
fn a1(s: &str) -> Option<(i32, i32)> {
    let s = s.replace('$', "");
    let p = s.find(|c: char| !c.is_ascii_uppercase())?;
    if p == 0 {
        return None;
    }
    let col = s[..p].bytes().try_fold(0i32, |n, c| {
        n.checked_mul(26)?.checked_add((c - b'A' + 1) as i32)
    })?;
    let row = s[p..].parse::<i32>().ok()?;
    (row >= 1 && row <= 1048576 && col >= 1 && col <= 16384).then_some((row, col))
}
fn ref_contains(s: &str, row: i32, col: i32) -> Option<bool> {
    let mut iter = s.split(':');
    let (r, c) = a1(iter.next()?)?;
    let (r2, c2) = if let Some(e) = iter.next() {
        a1(e)?
    } else {
        (r, c)
    };
    if iter.next().is_some() || r > r2 || c > c2 {
        return None;
    }
    Some((r..=r2).contains(&row) && (c..=c2).contains(&col))
}
fn chart_ref_contains(s: &str, sheet: &str, row: i32, col: i32) -> Option<bool> {
    let (name, range) = s.rsplit_once('!')?;
    let name = if name.starts_with('\'') && name.ends_with('\'') {
        name[1..name.len() - 1].replace("''", "'")
    } else {
        name.to_owned()
    };
    if name.contains(['[', ']']) {
        return None;
    }
    let inside = ref_contains(range, row, col)?;
    Some(name.eq_ignore_ascii_case(sheet) && inside)
}
fn patch_sheet(
    source: &str,
    doc: &Document,
    edit: &BTreeMap<Coord, Value>,
    baseline: &BTreeMap<Coord, Datum>,
    shared: Option<&Document>,
) -> Result<(String, usize)> {
    let root = doc.root_element();
    if !tag(root, SS, "worksheet") || root.children().any(|n| tag(n, SS, "sheetProtection")) {
        return Err("Trang tính được bảo vệ hoặc namespace không hỗ trợ".into());
    }
    let mut data_nodes = root.children().filter(|n| tag(*n, SS, "sheetData"));
    let data = data_nodes.next().ok_or("Thiếu sheetData")?;
    if data_nodes.next().is_some() {
        return Err("Trùng sheetData".into());
    }
    let mut by_addr = HashMap::new();
    let mut by_row = HashMap::new();
    let mut prev_row = 0;
    for row in data.children().filter(|n| n.is_element()) {
        if !tag(row, SS, "row") {
            return Err("Cấu trúc hàng không hỗ trợ".into());
        }
        let ri = row
            .attribute("r")
            .and_then(|v| v.parse::<i32>().ok())
            .ok_or("Thiếu chỉ số hàng")?;
        if ri <= prev_row || by_row.insert(ri, row).is_some() {
            return Err("Thứ tự hàng không hợp lệ".into());
        }
        prev_row = ri;
        let mut prev_col = 0;
        for c in row.children().filter(|n| n.is_element()) {
            if !tag(c, SS, "c") {
                return Err("Cấu trúc ô không hỗ trợ".into());
            }
            let addr = c
                .attribute("r")
                .and_then(a1)
                .ok_or("Thiếu địa chỉ ô nguồn")?;
            if ri != addr.0 || addr.1 <= prev_col || by_addr.insert(addr, c).is_some() {
                return Err("Địa chỉ ô nguồn không rõ".into());
            }
            prev_col = addr.1;
        }
    }
    let mut patches = vec![];
    let mut shared_used = 0;
    for (&(sheet, r, c), value) in edit {
        for merge in root.descendants().filter(|n| tag(*n, SS, "mergeCell")) {
            let m = merge.attribute("ref").ok_or("Thiếu vùng gộp")?;
            if ref_contains(m, r, c).ok_or("Vùng gộp không hợp lệ")?
                && m.split(':').next().and_then(a1) != Some((r, c))
            {
                return Err("Không sửa ô bị gộp phía dưới/bên phải".into());
            }
        }
        let old = baseline
            .get(&(sheet, r, c))
            .map(|v| &v.value)
            .unwrap_or(&Value::Empty);
        if let Some(cell) = by_addr.get(&(r, c)) {
            if &source_value(*cell, shared)? != old {
                return Err("Giá trị ô nguồn khác mô hình đã mở; giữ nguyên".into());
            }
            if cell.attribute("t") == Some("s") {
                shared_used += 1;
            }
            patches.push((cell.range(), replace_cell(source, *cell, value)?));
        } else {
            if *old != Value::Empty {
                return Err("Mô hình và địa chỉ ô nguồn không khớp".into());
            }
            let dimension = root
                .children()
                .find(|n| tag(*n, SS, "dimension"))
                .and_then(|n| n.attribute("ref"))
                .ok_or("Thiếu vùng kích thước trang tính")?;
            if !ref_contains(dimension, r, c).unwrap_or(false) {
                return Err("Ô mới ngoài vùng dữ liệu gốc; chưa thể mở rộng an toàn".into());
            }
            let row = by_row
                .get(&r)
                .ok_or("Chưa hỗ trợ thêm hàng mới vào XLSX nhập")?;
            if row.attribute("spans").is_some_and(|sp| {
                let (a, b) = sp.split_once(':').unwrap_or(("", ""));
                match (a.parse::<i32>(), b.parse::<i32>()) {
                    (Ok(a), Ok(b)) => !(a..=b).contains(&c),
                    _ => true,
                }
            }) {
                return Err("Ô mới ngoài phạm vi hàng gốc".into());
            }
            let cells = row
                .children()
                .filter(|n| tag(*n, SS, "c"))
                .collect::<Vec<_>>();
            let last = cells.last().ok_or("Hàng gốc chưa có ô")?;
            let near = cells.iter().find(|n| {
                n.attribute("r")
                    .and_then(a1)
                    .is_some_and(|(_, col)| col > c)
            });
            let pos = near.map_or(last.range().end, |n| n.range().start);
            let addr = format!(
                "{}{}",
                ironcalc::base::expressions::utils::number_to_column(c)
                    .ok_or("Cột không hợp lệ")?,
                r
            );
            let skeleton = format!(r#"<c xmlns="{SS}" r="{addr}"/>"#);
            let d = Document::parse(&skeleton).map_err(err)?;
            patches.push((pos..pos, replace_cell(&skeleton, d.root_element(), value)?));
        }
    }
    patches.sort_by_key(|(r, _)| r.start);
    let mut out = source.to_owned();
    for (range, xml) in patches.into_iter().rev() {
        out.replace_range(range, &xml);
    }
    let verified = Document::parse(&out).map_err(err)?;
    for (&(_, r, c), value) in edit {
        let node = verified
            .descendants()
            .find(|n| tag(*n, SS, "c") && n.attribute("r").and_then(a1) == Some((r, c)))
            .ok_or("Thiếu ô sau ghi")?;
        if read_written(node)? != *value {
            return Err("Giá trị ô sau ghi không khớp".into());
        }
    }
    Ok((out, shared_used))
}
fn source_value(cell: Node, shared: Option<&Document>) -> Result<Value> {
    let t = cell.attribute("t").unwrap_or("n");
    if t == "s" {
        let index = cell
            .children()
            .find(|n| tag(*n, SS, "v"))
            .and_then(|n| n.text())
            .ok_or("Thiếu chỉ số chuỗi")?
            .parse::<usize>()
            .map_err(err)?;
        let doc = shared.ok_or("Thiếu bảng chuỗi dùng chung")?;
        if !tag(doc.root_element(), SS, "sst") {
            return Err("Bảng chuỗi không hợp lệ".into());
        }
        let item = doc
            .root_element()
            .children()
            .filter(|n| tag(*n, SS, "si"))
            .nth(index)
            .ok_or("Chỉ số chuỗi không hợp lệ")?;
        let kids = item
            .children()
            .filter(|n| n.is_element())
            .collect::<Vec<_>>();
        if kids.len() != 1 || !tag(kids[0], SS, "t") || kids[0].children().any(|n| !n.is_text()) {
            return Err("Chuỗi nhiều định dạng; chưa thể thay an toàn".into());
        }
        return Ok(Value::Text(kids[0].text().unwrap_or("").into()));
    }
    read_written(cell)
}
fn replace_cell(source: &str, cell: Node, value: &Value) -> Result<String> {
    if cell
        .attributes()
        .any(|a| a.namespace().is_some() || !matches!(a.name(), "r" | "s" | "t"))
    {
        return Err("Ô có thuộc tính cần bảo toàn phức tạp".into());
    }
    let children = cell
        .children()
        .filter(|n| n.is_element())
        .collect::<Vec<_>>();
    if cell.children().any(|n| {
        !n.is_element() && (!n.is_text() || n.text().is_some_and(|t| !t.trim().is_empty()))
    }) || children.len() > 1
    {
        return Err("Ô có cấu trúc phức tạp".into());
    }
    let ty = cell.attribute("t").unwrap_or("n");
    match (ty, children.first().copied()) {
        ("n" | "b" | "s", None) => {}
        ("n" | "b" | "s", Some(v))
            if tag(v, SS, "v")
                && v.attributes().len() == 0
                && v.children().all(|n| n.is_text()) => {}
        ("inlineStr", Some(v)) if tag(v, SS, "is") && v.attributes().len() == 0 => {
            let kids = v.children().filter(|n| n.is_element()).collect::<Vec<_>>();
            if kids.len() != 1
                || !tag(kids[0], SS, "t")
                || kids[0].children().any(|n| !n.is_text())
                || kids[0].attributes().any(|a| {
                    a.namespace() != Some("http://www.w3.org/XML/1998/namespace")
                        || a.name() != "space"
                })
            {
                return Err("Không thay văn bản có nhiều kiểu chữ".into());
            }
        }
        _ => return Err("Kiểu dữ liệu gốc chưa hỗ trợ".into()),
    }
    let raw = &source[cell.range()];
    let mut reader = Reader::from_str(raw);
    let e = reader.read_event().map_err(err)?;
    let (name, empty) = match e {
        Event::Start(e) => (
            String::from_utf8(e.name().as_ref().to_vec()).map_err(err)?,
            false,
        ),
        Event::Empty(e) => (
            String::from_utf8(e.name().as_ref().to_vec()).map_err(err)?,
            true,
        ),
        _ => return Err("Vùng ô không hợp lệ".into()),
    };
    let head_end = reader.buffer_position() as usize;
    let mut head = raw[..head_end].to_owned();
    let prefix = name
        .rsplit_once(':')
        .map(|(p, _)| format!("{p}:"))
        .unwrap_or_default();
    let (t,body)=match value{
        Value::Empty=>("n",String::new()),
        Value::Number(n) if n.is_finite()=>("n",format!("<{prefix}v>{n}</{prefix}v>")),
        Value::Boolean(v)=>("b",format!("<{prefix}v>{}</{prefix}v>",u8::from(*v))),
        Value::Text(v) if v.chars().count()<=32767&&v.chars().all(|c|matches!(c as u32,0x9|0xA|0xD|0x20..=0xD7FF|0xE000..=0xFFFD|0x10000..=0x10FFFF))&&!v.contains("_x")=>("inlineStr",format!("<{prefix}is><{prefix}t xml:space=\"preserve\">{}</{prefix}t></{prefix}is>",escape(v))),
        _=>return Err("Giá trị ô chưa hỗ trợ hoặc vượt giới hạn".into())
    };
    if let Some(attr) = cell.attribute_node("t") {
        let r = attr.range_value();
        let start = cell.range().start;
        if r.start < start || r.end > start + head_end {
            return Err("Thuộc tính kiểu ô không rõ".into());
        }
        head.replace_range(r.start - start..r.end - start, t);
    } else {
        head.insert_str(
            head.len() - if empty { 2 } else { 1 },
            &format!(" t=\"{t}\""),
        );
    }
    let tail = if empty {
        head.truncate(head.len() - 2);
        head.push('>');
        format!("</{name}>")
    } else {
        raw[raw.rfind("</").ok_or("Thiếu thẻ đóng ô")?..].to_owned()
    };
    Ok(head + &body + &tail)
}
fn read_written(n: Node) -> Result<Value> {
    let t = n.attribute("t").unwrap_or("n");
    let v = n
        .children()
        .find(|n| tag(*n, SS, "v"))
        .and_then(|n| n.text());
    match t {
        "n" => match v {
            None => Ok(Value::Empty),
            Some(v) => Ok(Value::Number(v.parse().map_err(err)?)),
        },
        "b" => match v {
            Some("1") => Ok(Value::Boolean(true)),
            Some("0") => Ok(Value::Boolean(false)),
            _ => Err("Boolean sai".into()),
        },
        "inlineStr" => Ok(Value::Text(
            n.descendants()
                .find(|n| tag(*n, SS, "t"))
                .and_then(|n| n.text())
                .unwrap_or("")
                .into(),
        )),
        _ => Err("Kiểu ô sau ghi sai".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Content, Document as OfficeDocument, Grid};
    use std::{fs, path::Path};
    const SAMPLE: &[u8] = include_bytes!("../tests/data/preservation.xlsx");
    fn grid(d: &mut OfficeDocument) -> &mut Grid {
        match &mut d.content {
            Content::Grid(g) => g,
            _ => panic!(),
        }
    }
    fn edit(d: &mut OfficeDocument, row: i32, col: i32, text: &str) {
        let g = grid(d);
        g.select(0, row, col).unwrap();
        g.input = text.into();
        g.pending = true;
        g.commit().unwrap();
    }
    fn member(bytes: &[u8], name: &str) -> Vec<u8> {
        let mut z = ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut data = vec![];
        z.by_name(name).unwrap().read_to_end(&mut data).unwrap();
        data
    }
    #[test]
    fn workbook_save_copy_keeps_chart_image_styles_hidden_and_merge() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.xlsx");
        fs::write(&source, SAMPLE).unwrap();
        let mut doc = OfficeDocument::open(140, &source).unwrap();
        let noop = dir.path().join("noop.xlsx");
        doc.save(&noop).unwrap();
        assert_eq!(fs::read(&noop).unwrap(), SAMPLE);
        assert!(doc.copy_only);
        assert!(doc.save(&noop).is_err());
        let moved = dir.path().join("moved.xlsx");
        fs::rename(&source, &moved).unwrap();
        fs::write(&source, b"replacement").unwrap();
        edit(&mut doc, 1, 1, "8");
        edit(&mut doc, 1, 2, "Mới & <đẹp>");
        edit(&mut doc, 1, 3, "12");
        edit(&mut doc, 2, 1, "FALSE");
        let copy = dir.path().join("edited.xlsx");
        doc.save(&copy).unwrap();
        let bytes = fs::read(&copy).unwrap();
        assert_eq!(fs::read(&source).unwrap(), b"replacement");
        assert_eq!(fs::read(&moved).unwrap(), SAMPLE);
        let mut z = ZipArchive::new(Cursor::new(SAMPLE)).unwrap();
        let mut z2 = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        assert_eq!(z.len(), z2.len());
        for i in 0..z.len() {
            let a = z.by_index(i).unwrap();
            let b = z2.by_index(i).unwrap();
            let name = a.name().unwrap().into_owned();
            assert_eq!(name, b.name().unwrap());
            if name != "xl/worksheets/sheet1.xml" {
                assert_eq!(member(SAMPLE, &name), member(&bytes, &name), "{name}");
            }
        }
        let mut opened = OfficeDocument::open(141, &copy).unwrap();
        let g = grid(&mut opened);
        assert_eq!(g.model.get_cell_content(0, 1, 1).unwrap(), "8");
        assert_eq!(g.model.get_cell_content(0, 1, 2).unwrap(), "Mới & <đẹp>");
        assert_eq!(g.model.get_cell_content(0, 1, 3).unwrap(), "12");
        assert_eq!(g.model.get_cell_content(0, 2, 1).unwrap(), "FALSE");
        assert_eq!(g.model.get_cell_content(1, 1, 1).unwrap(), "Nội dung ẩn");
        // Undo all edits after save restores original bytes, even once
        // the original file has been removed.
        fs::remove_file(&source).unwrap();
        fs::remove_file(&moved).unwrap();
        let g = grid(&mut doc);
        for _ in 0..4 {
            g.model.undo().unwrap();
        }
        let undo = dir.path().join("undo.xlsx");
        doc.save(&undo).unwrap();
        assert_eq!(fs::read(&undo).unwrap(), SAMPLE);
        let g = grid(&mut doc);
        for _ in 0..4 {
            g.model.redo().unwrap();
        }
        let redo = dir.path().join("redo.xlsx");
        doc.save(&redo).unwrap();
        assert_eq!(
            member(&fs::read(&redo).unwrap(), "xl/worksheets/sheet1.xml"),
            member(&bytes, "xl/worksheets/sheet1.xml")
        );
        if let Some(dest) = std::env::var_os("DT_XLSX_SMOKE_DIR") {
            let dest = Path::new(&dest);
            fs::write(dest.join("source.xlsx"), SAMPLE).unwrap();
            fs::copy(&copy, dest.join("edited.xlsx")).unwrap();
            fs::copy(&undo, dest.join("undo.xlsx")).unwrap();
        }
    }
    #[test]
    fn rejects_chart_sources_formulas_merged_followers_and_expansion_without_losing_file() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.xlsx");
        fs::write(&source, SAMPLE).unwrap();
        for (r, c, t) in [
            (2, 8, "99"),
            (4, 2, "gộp"),
            (1, 20, "outside"),
            (100, 1, "new row"),
            (1, 1, "=2+3"),
        ] {
            let mut doc = OfficeDocument::open(142, &source).unwrap();
            if (r, c) == (4, 2) {
                let g = grid(&mut doc);
                g.select(0, r, c).unwrap();
                g.input = t.into();
                g.pending = true;
                assert!(g.commit().is_err());
                g.pending = false;
                let copy = dir.path().join("merged-rejected.xlsx");
                doc.save(&copy).unwrap();
                assert_eq!(fs::read(copy).unwrap(), SAMPLE);
                continue;
            }
            edit(&mut doc, r, c, t);
            let out = dir.path().join("failed.xlsx");
            assert!(doc.save(&out).is_err(), "accepted {r},{c}");
            assert!(!out.exists());
            grid(&mut doc).model.undo().unwrap();
            let copy = dir.path().join(format!("undo-{r}-{c}.xlsx"));
            doc.save(&copy).unwrap();
            assert_eq!(fs::read(&copy).unwrap(), SAMPLE);
        }
        let formula = dir.path().join("formula.xlsx");
        let mut doc = OfficeDocument::new(143, "xlsx").unwrap();
        edit(&mut doc, 1, 1, "5");
        edit(&mut doc, 1, 2, "=A1+1");
        doc.save(&formula).unwrap();
        let raw = fs::read(&formula).unwrap();
        let mut imported = OfficeDocument::open(144, &formula).unwrap();
        let noop = dir.path().join("formula-copy.xlsx");
        imported.save(&noop).unwrap();
        assert_eq!(fs::read(&noop).unwrap(), raw);
        edit(&mut imported, 1, 1, "6");
        assert_eq!(
            grid(&mut imported)
                .model
                .get_formatted_cell_value(0, 1, 2)
                .unwrap(),
            "7"
        );
        let target = dir.path().join("formula-edit.xlsx");
        assert!(imported.save(&target).is_err());
        assert!(!target.exists());
        assert_eq!(fs::read(&formula).unwrap(), raw);
    }
    #[test]
    fn actual_grid_keyboard_edit_and_save_reopens() {
        use eframe::egui::{
            self, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit,
            text::{CCursor, CCursorRange},
        };
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.xlsx");
        fs::write(&source, SAMPLE).unwrap();
        let mut doc = OfficeDocument::open(145, &source).unwrap();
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
                    egui::vec2(1100., 900.),
                )),
                events,
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                crate::view::document(ctx, doc, 1., true).unwrap()
            });
            assert!(!out.shapes.is_empty());
        };
        render(&mut doc, vec![]);
        let field = ctx
            .data(|d| d.get_temp::<Id>(Id::new("grid-formula-test")))
            .unwrap();
        let mut state = TextEdit::load_state(&ctx, field).unwrap();
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(1))));
        state.store(&ctx, field);
        ctx.memory_mut(|m| m.request_focus(field));
        render(&mut doc, vec![]);
        render(&mut doc, vec![Event::Text("42".into())]);
        render(
            &mut doc,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        let copy = dir.path().join("keyboard.xlsx");
        doc.save(&copy).unwrap();
        let mut reopened = OfficeDocument::open(146, &copy).unwrap();
        assert_eq!(
            grid(&mut reopened).model.get_cell_content(0, 1, 1).unwrap(),
            "42"
        );
        assert_eq!(fs::read(&source).unwrap(), SAMPLE);
    }
    #[test]
    fn shared_string_edit_keeps_original_table_and_plain_text() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("shared.xlsx");
        let mut doc = OfficeDocument::new(147, "xlsx").unwrap();
        edit(&mut doc, 1, 1, "Nhãn");
        edit(&mut doc, 1, 2, "Giữ nguyên");
        doc.save(&source).unwrap();
        let bytes = fs::read(&source).unwrap();
        let mut imported = OfficeDocument::open(148, &source).unwrap();
        edit(&mut imported, 1, 1, "Đã sửa");
        let copy = dir.path().join("changed.xlsx");
        imported.save(&copy).unwrap();
        let saved = fs::read(&copy).unwrap();
        let original = String::from_utf8(member(&bytes, "xl/sharedStrings.xml")).unwrap();
        let changed = String::from_utf8(member(&saved, "xl/sharedStrings.xml")).unwrap();
        let a = Document::parse(&original).unwrap();
        let b = Document::parse(&changed).unwrap();
        assert_eq!(
            a.root_element()
                .children()
                .filter(|n| n.is_element())
                .map(|n| n.text())
                .collect::<Vec<_>>(),
            b.root_element()
                .children()
                .filter(|n| n.is_element())
                .map(|n| n.text())
                .collect::<Vec<_>>()
        );
        if let Some(n) = a.root_element().attribute("count") {
            assert_eq!(
                b.root_element()
                    .attribute("count")
                    .unwrap()
                    .parse::<usize>()
                    .unwrap()
                    + 1,
                n.parse::<usize>().unwrap()
            );
        }
        assert!(changed.contains("Giữ nguyên"));
        let mut reopened = OfficeDocument::open(149, &copy).unwrap();
        assert_eq!(
            grid(&mut reopened).model.get_cell_content(0, 1, 1).unwrap(),
            "Đã sửa"
        );
        assert_eq!(
            grid(&mut reopened).model.get_cell_content(0, 1, 2).unwrap(),
            "Giữ nguyên"
        );
    }
    #[test]
    fn source_patch_refuses_rich_text_unknown_attributes_and_bad_coordinates() {
        let s = format!(
            r#"<worksheet xmlns="{SS}"><dimension ref="A1:C2"/><sheetData><row r="1"><c r="A1" t="inlineStr"><is><r><t>A</t></r></is></c><c r="C1" t="n"><v>3</v></c></row></sheetData></worksheet>"#
        );
        let doc = Document::parse(&s).unwrap();
        let baseline = BTreeMap::from([
            (
                (0, 1, 1),
                Datum {
                    style: 0,
                    value: Value::Text("A".into()),
                },
            ),
            (
                (0, 1, 3),
                Datum {
                    style: 0,
                    value: Value::Number(3.),
                },
            ),
        ]);
        assert!(
            patch_sheet(
                &s,
                &doc,
                &BTreeMap::from([((0, 1, 1), Value::Number(2.))]),
                &baseline,
                None
            )
            .is_err()
        );
        let (patched, _) = patch_sheet(
            &s,
            &doc,
            &BTreeMap::from([((0, 1, 2), Value::Text("001".into()))]),
            &baseline,
            None,
        )
        .unwrap();
        assert!(patched.contains(r#"<c xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" r="B1" t="inlineStr"><is><t xml:space="preserve">001</t></is></c>"#));
        assert!(patched.contains("<r><t>A</t></r>"));
    }
}
