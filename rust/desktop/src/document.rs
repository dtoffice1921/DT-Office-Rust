use crate::ooxml::{self, Package};
use crate::{pdf::PdfView, pdf_export, word::WordDoc};
use ironcalc::{
    base::{Model, UserModel},
    export::save_xlsx_to_writer,
    import::load_from_xlsx_bytes,
};
use std::{
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl ToString) -> String {
    e.to_string()
}

pub struct Grid {
    pub model: UserModel<'static>,
    pub sheet: u32,
    pub row: i32,
    pub col: i32,
    pub input: String,
    pub pending: bool,
    source: Option<crate::xlsx_preserve::ImportedWorkbook>,
}
impl Grid {
    pub fn open(data: Option<&[u8]>, csv: bool) -> Result<Self> {
        let mut raw;
        if let Some(bytes) = data {
            if csv {
                raw = Model::new_empty("DT Sheets", "en", "UTC", "en")?;
                let reader = csv::ReaderBuilder::new()
                    .has_headers(false)
                    .flexible(true)
                    .from_reader(bytes);
                for (r, rec) in reader.into_records().enumerate() {
                    for (c, s) in rec.map_err(err)?.iter().enumerate() {
                        if !s.is_empty() {
                            raw.set_user_input(0, r as i32 + 1, c as i32 + 1, s.to_owned())?;
                        }
                    }
                }
            } else {
                ooxml::check(bytes)?;
                let book = load_from_xlsx_bytes(bytes, "DT Sheets", "en", "UTC").map_err(err)?;
                raw = Model::from_workbook(book, "en")?;
            }
        } else {
            raw = Model::new_empty("DT Sheets", "en", "UTC", "en")?
        }
        raw.evaluate();
        let source = if !csv {
            data.map(|bytes| crate::xlsx_preserve::ImportedWorkbook::new(bytes, &raw))
                .transpose()?
        } else {
            None
        };
        let model = UserModel::from_model(raw);
        let sheet = model
            .get_worksheets_properties()
            .iter()
            .position(|v| v.state == "visible")
            .ok_or("Không có trang tính hiển thị")? as u32;
        let input = model.get_cell_content(sheet, 1, 1)?;
        Ok(Self {
            model,
            sheet,
            row: 1,
            col: 1,
            input,
            pending: false,
            source,
        })
    }
    pub fn preserves_import(&self) -> bool {
        self.source.is_some()
    }
    pub fn commit(&mut self) -> Result<()> {
        if self.pending {
            self.model
                .set_user_input(self.sheet, self.row, self.col, &self.input)?;
            self.model.flush_send_queue();
            self.pending = false;
        }
        Ok(())
    }
    pub fn select(&mut self, sheet: u32, row: i32, col: i32) -> Result<()> {
        self.commit()?;
        let input = self.model.get_cell_content(sheet, row, col)?;
        if sheet != self.model.get_selected_sheet() {
            self.model.set_selected_sheet(sheet)?;
        }
        self.model.set_selected_cell(row, col)?;
        self.input = input;
        self.sheet = sheet;
        self.row = row;
        self.col = col;
        Ok(())
    }
    fn write(&mut self, file: &mut fs::File, csv: bool) -> Result<()> {
        self.commit()?;
        if !csv {
            if let Some(source) = &self.source {
                return source.write(self.model.get_model(), file);
            }
            save_xlsx_to_writer(self.model.get_model(), file).map_err(err)?;
            return Ok(());
        }
        let mut writer = csv::Writer::from_writer(file);
        let mut rows = 1;
        let mut cols = 1;
        for cell in self.model.get_model().get_all_cells() {
            if cell.index == 0 {
                rows = rows.max(cell.row);
                cols = cols.max(cell.column)
            }
        }
        if rows as i64 * cols as i64 > 5_000_000 {
            return Err("Vùng xuất CSV quá lớn".into());
        }
        for r in 1..=rows {
            let fields = (1..=cols)
                .map(|c| self.model.get_cell_content(0, r, c))
                .collect::<Result<Vec<_>>>()?;
            writer.write_record(fields).map_err(err)?;
        }
        writer.flush().map_err(err)
    }
}

pub enum Content {
    Text {
        pages: Vec<String>,
        source: Option<Package>,
        index: usize,
    },
    Word(Box<WordDoc>),
    Composer(Box<crate::composer::Composer>),
    Grid(Box<Grid>),
    Pdf(Box<PdfView>),
}
enum WholePasteHistory {
    Applied(Box<crate::composer::Composer>),
    Undone(Box<WordDoc>),
}
pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub ext: String,
    pub title: String,
    pub dirty: bool,
    pub content: Content,
    stamp: Option<SystemTime>,
    pub copy_only: bool,
    whole_paste: Option<WholePasteHistory>,
}
pub const CREATABLE_FORMATS: &[&str] = &["docx", "xlsx", "pptx", "csv", "txt", "md", "html"];
pub const FORMATS: &[&str] = &["docx", "xlsx", "pptx", "csv", "txt", "md", "html", "pdf"];
pub fn extension(path: &Path) -> String {
    path.extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
impl Document {
    pub fn new(id: u64, ext: &str) -> Result<Self> {
        if !CREATABLE_FORMATS.contains(&ext) {
            return Err("Không thể tạo mới định dạng này".into());
        }
        let content = match ext {
            "docx" => Content::Composer(Box::default()),
            "xlsx" | "csv" => Content::Grid(Box::new(Grid::open(None, ext == "csv")?)),
            _ => Content::Text {
                pages: vec![String::new()],
                source: None,
                index: 0,
            },
        };
        Ok(Self {
            id,
            path: None,
            title: format!("Tài liệu {id}.{ext}"),
            ext: ext.into(),
            content,
            dirty: false,
            stamp: None,
            copy_only: false,
            whole_paste: None,
        })
    }
    pub fn open(id: u64, path: &Path) -> Result<Self> {
        let path = path.canonicalize().map_err(err)?;
        let ext = extension(&path);
        if !FORMATS.contains(&ext.as_str()) {
            return Err("Định dạng chưa hỗ trợ".into());
        }
        let file = fs::File::open(&path).map_err(err)?;
        let meta = file.metadata().map_err(err)?;
        let mut bytes = vec![];
        if !meta.is_file() {
            return Err("Chọn một tệp tài liệu".into());
        }
        let limit = if matches!(ext.as_str(), "xlsx" | "docx" | "pptx" | "pdf") {
            64 << 20
        } else {
            8 << 20
        };
        file.take(limit + 1).read_to_end(&mut bytes).map_err(err)?;
        if bytes.len() as u64 > limit {
            return Err("Tệp vượt giới hạn mở của bản thử nghiệm".into());
        }
        let content = match ext.as_str() {
            "pdf" => Content::Pdf(Box::new(PdfView::new(bytes)?)),
            "xlsx" | "csv" => Content::Grid(Box::new(Grid::open(Some(&bytes), ext == "csv")?)),
            "docx" => Content::Word(Box::new(WordDoc::open(bytes)?)),
            "pptx" => {
                let (source, pages) = Package::open_slides(bytes)?;
                Content::Text {
                    pages,
                    index: 0,
                    source: Some(source),
                }
            }
            _ => Content::Text {
                pages: vec![String::from_utf8(bytes).map_err(err)?],
                source: None,
                index: 0,
            },
        };
        let title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Ok(Self {
            id,
            title,
            copy_only: matches!(ext.as_str(), "xlsx" | "pptx" | "docx" | "csv"),
            path: Some(path),
            stamp: meta.modified().ok(),
            ext,
            content,
            dirty: false,
            whole_paste: None,
        })
    }
    // An independent untitled tab containing the entire current DOCX
    // package (including unsaved edits), not a plain-text clipboard copy.
    // This uses the same verified lossless serializer as Save As.
    fn serialize_docx_snapshot(&self) -> Result<Vec<u8>> {
        let mut tmp = tempfile::tempfile().map_err(err)?;
        match &self.content {
            Content::Word(w) => w.save(&mut tmp)?,
            Content::Composer(c) => c.save(&mut tmp)?,
            _ => return Err("Chỉ hỗ trợ sao chép toàn bộ DOCX".into()),
        }
        tmp.rewind().map_err(err)?;
        let mut bytes = vec![];
        tmp.take((64 << 20) + 1)
            .read_to_end(&mut bytes)
            .map_err(err)?;
        if bytes.len() > (64 << 20) {
            return Err("DOCX bản sao vượt 64 MiB".into());
        }
        Ok(bytes)
    }
    pub fn docx_snapshot(&self) -> Result<Vec<u8>> {
        let bytes = self.serialize_docx_snapshot()?;
        // Reopen exact saved package before accepting it as a clipboard snapshot.
        WordDoc::open(bytes.clone())?;
        Ok(bytes)
    }
    pub fn docx_plain_fallback(&self) -> Result<String> {
        let text = match &self.content {
            Content::Word(w) => w.body_text(),
            Content::Composer(c) => c.body_text(),
            _ => return Err("Không phải DOCX".into()),
        };
        // Plain text is only a fallback for other applications; large or
        // object-only packages still use the full verified internal snapshot.
        if text.trim().is_empty() || text.len() > 8 * 1024 * 1024 {
            Ok("DT Office – bản sao DOCX; dán vào tài liệu mới trống trong DT Office để giữ toàn bộ cấu trúc.".into())
        } else {
            Ok(text)
        }
    }
    pub fn duplicate_imported_word(&self, id: u64) -> Result<Self> {
        if !matches!(self.content, Content::Word(_)) {
            return Err("Nhân bản toàn bộ chỉ hỗ trợ DOCX nhập".into());
        }
        let content = Content::Word(Box::new(WordDoc::open(self.serialize_docx_snapshot()?)?));
        let stem = self
            .title
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(&self.title);
        Ok(Self {
            id,
            path: None,
            ext: "docx".into(),
            title: format!("{stem} – Bản sao.docx"),
            dirty: true,
            content,
            stamp: None,
            copy_only: true,
            whole_paste: None,
        })
    }
    fn pristine_composer(&self) -> bool {
        matches!(&self.content,Content::Composer(c) if c.state==crate::composer::State::default()&&!c.can_undo()&&!c.can_redo())
    }
    pub fn can_paste_whole_docx(&self) -> bool {
        self.ext == "docx" && self.path.is_none() && !self.dirty && self.pristine_composer()
    }
    pub fn paste_whole_docx(&mut self, bytes: &[u8]) -> Result<()> {
        if !self.can_paste_whole_docx() {
            return Err("Chỉ dán toàn bộ DOCX vào tài liệu mới hoàn toàn trống; không ghi đè tài liệu đang có.".into());
        }
        if bytes.len() > (64 << 20) {
            return Err("DOCX vượt 64 MiB".into());
        }
        let imported = Box::new(WordDoc::open(bytes.to_vec())?);
        let Content::Composer(blank) =
            std::mem::replace(&mut self.content, Content::Word(imported))
        else {
            unreachable!()
        };
        self.whole_paste = Some(WholePasteHistory::Applied(blank));
        self.dirty = true;
        self.copy_only = true;
        Ok(())
    }
    pub fn can_undo_whole_paste(&self) -> bool {
        matches!(self.whole_paste, Some(WholePasteHistory::Applied(_)))
            && matches!(&self.content,Content::Word(w) if !w.can_undo())
    }
    pub fn can_redo_whole_paste(&self) -> bool {
        matches!(self.whole_paste, Some(WholePasteHistory::Undone(_))) && self.pristine_composer()
    }
    pub fn undo_whole_paste(&mut self) -> bool {
        if !self.can_undo_whole_paste() {
            return false;
        }
        let Some(WholePasteHistory::Applied(blank)) = self.whole_paste.take() else {
            unreachable!()
        };
        let Content::Word(word) = std::mem::replace(&mut self.content, Content::Composer(blank))
        else {
            unreachable!()
        };
        self.whole_paste = Some(WholePasteHistory::Undone(word));
        self.dirty = self.path.is_some();
        self.copy_only = self.path.is_some();
        true
    }
    pub fn redo_whole_paste(&mut self) -> bool {
        if !self.can_redo_whole_paste() {
            return false;
        }
        let Some(WholePasteHistory::Undone(word)) = self.whole_paste.take() else {
            unreachable!()
        };
        let Content::Composer(blank) = std::mem::replace(&mut self.content, Content::Word(word))
        else {
            unreachable!()
        };
        self.whole_paste = Some(WholePasteHistory::Applied(blank));
        self.dirty = true;
        self.copy_only = true;
        true
    }
    pub fn invalidate_whole_redo_if_edited(&mut self) {
        if matches!(self.whole_paste, Some(WholePasteHistory::Undone(_)))
            && !self.pristine_composer()
        {
            self.whole_paste = None;
        }
    }
    pub fn pdf_preview(id: u64, source_title: &str, bytes: Vec<u8>) -> Result<Self> {
        let name = source_title
            .rsplit_once('.')
            .map_or(source_title, |(stem, _)| stem);
        Ok(Self {
            id,
            path: None,
            ext: "pdf".into(),
            title: format!("{name} - xem trước.pdf"),
            dirty: false,
            content: Content::Pdf(Box::new(PdfView::new(bytes)?)),
            stamp: None,
            copy_only: true,
            whole_paste: None,
        })
    }
    pub fn pdf_bytes(&mut self) -> Result<Vec<u8>> {
        if self.ext == "docx" {
            if let Some(error) = self.pdf_export_limitation() {
                return Err(error.into());
            }
            let snapshot = self.serialize_docx_snapshot()?;
            let opened = WordDoc::open(snapshot)?;
            return crate::word_pdf::document(&opened);
        }
        match &mut self.content {
            Content::Text { pages, .. } => pdf_export::text_pdf(pages, self.ext == "pptx"),
            Content::Grid(grid) => pdf_export::grid_pdf(grid),
            Content::Pdf(view) if self.path.is_none() => Ok(view.bytes().to_vec()),
            _ => Err("Tài liệu PDF ở chế độ chỉ đọc".into()),
        }
    }
    pub fn pdf_export_limitation(&self) -> Option<&'static str> {
        matches!(&self.content,Content::Word(w) if w.has_complex_embedded_content())
            .then_some("Chưa thể xuất PDF đầy đủ DOCX có hình/vẽ, hộp văn bản hoặc Equation. Hãy lưu DOCX và dùng trình in tương thích; không tạo PDF thiếu nội dung.")
    }
    pub fn export_pdf(&mut self, path: &Path) -> Result<()> {
        if extension(path) != "pdf" {
            return Err("Tên tệp phải kết thúc bằng .pdf".into());
        }
        if path.try_exists().map_err(err)? {
            return Err("Tệp PDF đã tồn tại. Hãy chọn tên mới.".into());
        }
        if let Some(error) = self.pdf_export_limitation() {
            return Err(error.into());
        }
        let bytes = self.pdf_bytes()?;
        let dir = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        tmp.write_all(&bytes).map_err(err)?;
        tmp.as_file().sync_all().map_err(err)?;
        // Export is independent of Save: do not overwrite any existing file
        // and do not change the source document's identity or dirty state.
        tmp.persist_noclobber(path).map_err(err)?;
        Ok(())
    }
    pub fn insert_picture(&mut self, path: &Path) -> Result<()> {
        let Content::Composer(c) = &mut self.content else {
            return Err("Chèn ảnh chỉ hỗ trợ tài liệu DOCX mới".into());
        };
        let pic = crate::picture::Picture::read(path)?;
        if !c.insert_picture(pic) {
            return Err("Tài liệu vượt giới hạn ảnh hoặc số khối".into());
        }
        self.dirty = true;
        Ok(())
    }
    pub fn save(&mut self, path: &Path) -> Result<()> {
        if matches!(self.content, Content::Pdf(_)) {
            return Err("Tài liệu PDF ở chế độ chỉ đọc".into());
        }
        if extension(path) != self.ext {
            return Err(format!("Tên tệp phải kết thúc bằng .{}", self.ext));
        }
        let exists = path.try_exists().map_err(err)?;
        if exists {
            if self.copy_only || self.path.as_deref() != Some(path) {
                return Err("Tệp đã tồn tại. Hãy chọn tên mới để giữ bản gốc.".into());
            }
            let meta = path.symlink_metadata().map_err(err)?;
            if !meta.is_file() || self.stamp.is_none() || meta.modified().ok() != self.stamp {
                return Err("Tệp đã thay đổi bên ngoài. Hãy lưu thành bản mới.".into());
            }
        }
        let dir = path
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        let file = tmp.as_file_mut();
        match &mut self.content {
            Content::Word(word) => word.save(file)?,
            Content::Composer(doc) => doc.save(file)?,
            Content::Grid(g) => g.write(file, self.ext == "csv")?,
            Content::Pdf(_) => return Err("Tài liệu PDF ở chế độ chỉ đọc".into()),
            Content::Text { pages, source, .. } => {
                if pages.iter().any(|s| {
                    s.chars()
                        .any(|c| c < ' ' && !matches!(c, '\n' | '\r' | '\t'))
                }) {
                    return Err("Có ký tự điều khiển không hợp lệ".into());
                }
                if let Some(p) = source {
                    p.save(pages, file)?
                } else if self.ext == "docx" || self.ext == "pptx" {
                    ooxml::create(pages, self.ext == "pptx", file)?
                } else {
                    file.write_all(pages[0].as_bytes()).map_err(err)?
                }
            }
        }
        file.sync_all().map_err(err)?;
        let saved = if exists {
            tmp.persist(path)
        } else {
            tmp.persist_noclobber(path)
        }
        .map_err(err)?;
        self.stamp = saved.metadata().ok().and_then(|m| m.modified().ok());
        self.path = Some(path.into());
        self.title = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        self.dirty = false;
        // Imported Word always writes a new version; never replace even a previous copy.
        self.copy_only = matches!(self.content, Content::Word(_))
            || matches!(&self.content,Content::Grid(g) if g.preserves_import());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text(doc: &mut Document) -> &mut Vec<String> {
        match &mut doc.content {
            Content::Text { pages, .. } => pages,
            _ => panic!(),
        }
    }
    fn new_text(doc: &mut Document) -> &mut String {
        match &mut doc.content {
            Content::Composer(c) => {
                &mut c
                    .state
                    .para_mut(crate::composer::Target::Paragraph(0))
                    .unwrap()
                    .text
            }
            Content::Text { pages, .. } => &mut pages[0],
            _ => panic!(),
        }
    }
    fn grid(doc: &mut Document) -> &mut Grid {
        match &mut doc.content {
            Content::Grid(g) => g,
            _ => panic!(),
        }
    }
    #[test]
    fn ooxml_round_trips_and_protects_original() {
        for ext in ["docx", "pptx"] {
            let dir = tempfile::tempdir().unwrap();
            let p = dir.path().join(format!("Tài liệu.{ext}"));
            let mut d = Document::new(1, ext).unwrap();
            if let Content::Composer(c) = &mut d.content {
                c.split_body(0, 0..0, "Đà Nẵng & Huế <2026>\n\nĐổi mới")
                    .unwrap();
            } else {
                *new_text(&mut d) = "Đà Nẵng & Huế <2026>\n\nĐổi mới".into();
            }
            if ext == "pptx" {
                text(&mut d).push("Lịch trình\nThứ bảy".into());
            }
            d.save(&p).unwrap();
            let bytes = fs::read(&p).unwrap();
            let mut opened = Document::open(2, &p).unwrap();
            if let Content::Word(word) = &mut opened.content {
                assert_eq!(word.body_text(), "Đà Nẵng & Huế <2026>\n\nĐổi mới");
                word.parts[0].paragraphs[0].runs[0].text = "Thử nghiệm".into();
                word.parts[0].paragraphs[2].runs[0].text = "Nội dung & 'dấu'".into();
                opened.dirty = true;
                assert!(opened.save(&p).is_err());
                let copy = dir.path().join("copy.docx");
                opened.save(&copy).unwrap();
                let saved = fs::read(&copy).unwrap();
                assert!(!opened.dirty);
                let Content::Word(reopened) = Document::open(3, &copy).unwrap().content else {
                    panic!()
                };
                assert_eq!(reopened.body_text(), "Thử nghiệm\n\nNội dung & 'dấu'");
                assert!(opened.copy_only);
                assert!(opened.save(&copy).is_err());
                assert_eq!(fs::read(&copy).unwrap(), saved);
                let Content::Word(word) = &mut opened.content else {
                    panic!()
                };
                word.parts[0].paragraphs[0].runs[0].text = "Không hợp lệ\nđoạn mới".into();
                opened.dirty = true;
                let failed = dir.path().join("failed.docx");
                assert!(opened.save(&failed).is_err());
                assert!(opened.dirty);
                assert!(!failed.exists());
            } else {
                assert_eq!(text(&mut opened), text(&mut d));
                text(&mut opened)[0] = "Thử nghiệm\n\nNội dung & 'dấu'".into();
                assert!(opened.save(&p).is_err());
                let copy = dir.path().join(format!("copy.{ext}"));
                opened.save(&copy).unwrap();
                assert_eq!(
                    text(&mut Document::open(3, &copy).unwrap()),
                    text(&mut opened)
                );
                text(&mut opened)[0].push_str("\nĐoạn mới");
                let before = fs::read(&copy).unwrap();
                assert!(opened.save(&copy).is_err());
                assert_eq!(fs::read(&copy).unwrap(), before);
            }
            assert_eq!(fs::read(&p).unwrap(), bytes);
        }
    }
    #[test]
    fn formulas_recalculate_and_survive_save() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("ngân sách.xlsx");
        let mut d = Document::new(1, "xlsx").unwrap();
        let g = grid(&mut d);
        for (column, s) in [(1, "5"), (2, "8"), (3, "=SUM(A1:B1)")] {
            g.select(0, 1, column).unwrap();
            g.input = s.into();
            g.pending = true;
        }
        d.save(&p).unwrap();
        let mut second = Document::open(2, &p).unwrap();
        let g = grid(&mut second);
        assert_eq!(g.model.get_formatted_cell_value(0, 1, 3).unwrap(), "13");
        g.model.set_user_input(0, 1, 1, "4").unwrap();
        assert_eq!(g.model.get_formatted_cell_value(0, 1, 3).unwrap(), "12");
        g.model.undo().unwrap();
        assert_eq!(g.model.get_formatted_cell_value(0, 1, 3).unwrap(), "13");
    }
    #[test]
    fn csv_unicode_and_escaped_commas() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.csv");
        fs::write(&p, "Tên,Địa điểm\nLan,\"Hạ Long, Việt Nam\"").unwrap();
        let mut d = Document::open(1, &p).unwrap();
        let cp = dir.path().join("copy.csv");
        d.save(&cp).unwrap();
        assert_eq!(
            grid(&mut Document::open(2, &cp).unwrap())
                .model
                .get_cell_content(0, 2, 2)
                .unwrap(),
            "Hạ Long, Việt Nam"
        );
    }
    #[test]
    fn pdf_export_does_not_change_source_or_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("original.docx");
        let output = dir.path().join("export.pdf");
        let mut doc = Document::new(1, "docx").unwrap();
        *new_text(&mut doc) = "Vật lí lớp 12 – Nhiệt độ".into();
        doc.save(&source).unwrap();
        let original = fs::read(&source).unwrap();
        new_text(&mut doc).push_str("\nÔn tập học kỳ");
        doc.dirty = true;
        doc.export_pdf(&output).unwrap();
        assert_eq!(doc.path.as_ref(), Some(&source));
        assert!(doc.dirty);
        assert_eq!(fs::read(&source).unwrap(), original);
        let exported = fs::read(&output).unwrap();
        assert!(doc.export_pdf(&output).is_err());
        assert_eq!(fs::read(&output).unwrap(), exported);
        let mut opened = Document::open(2, &output).unwrap();
        assert!(matches!(opened.content, Content::Pdf(_)));
        assert!(opened.save(&output).is_err());
        assert!(Document::new(3, "pdf").is_err());
    }
    #[test]
    fn pdf_export_samples() {
        let dir = tempfile::tempdir().unwrap();
        let sentence = "Trường học Việt Nam – Vật lí nhiệt";
        for ext in ["docx", "xlsx", "pptx"] {
            let source = dir.path().join(format!("sample.{ext}"));
            let output = dir.path().join(format!("sample-{ext}.pdf"));
            let mut doc = Document::new(1, ext).unwrap();
            if ext == "xlsx" {
                let g = grid(&mut doc);
                g.model.set_user_input(0, 1, 1, sentence.into()).unwrap();
                g.model.set_user_input(0, 2, 1, "5".into()).unwrap();
                g.model.set_user_input(0, 2, 2, "8".into()).unwrap();
                g.model
                    .set_user_input(0, 2, 3, "=SUM(A2:B2)".into())
                    .unwrap();
            } else {
                *new_text(&mut doc) = sentence.into();
                if ext == "pptx" {
                    text(&mut doc).push("Trang chiếu thứ hai".into());
                }
            }
            doc.save(&source).unwrap();
            let mut opened = Document::open(2, &source).unwrap();
            opened.export_pdf(&output).unwrap();
            let bytes = fs::read(&output).unwrap();
            let pdf = hayro::hayro_syntax::Pdf::new(bytes).unwrap();
            assert_eq!(pdf.pages().len(), if ext == "pptx" { 2 } else { 1 });
            // Optional manual smoke output for external PDF inspection.
            if let Some(out) = std::env::var_os("DT_PDF_SMOKE_DIR") {
                let out = PathBuf::from(out);
                fs::create_dir_all(&out).unwrap();
                fs::copy(&output, out.join(format!("sample-{ext}.pdf"))).unwrap();
            }
        }
    }
    #[test]
    fn invalid_archives_and_non_documents_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["bad.pptx", "bad.docx", "bad.xlsx", "bad.mp4"] {
            let p = dir.path().join(name);
            fs::write(&p, "bad").unwrap();
            assert!(Document::open(1, &p).is_err());
        }
    }
}
