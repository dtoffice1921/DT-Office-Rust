#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod composer;
mod doc_clipboard;
mod document;
mod equation;
mod ooxml;
mod pdf;
mod pdf_export;
mod picker;
mod picture;
mod view;
mod word;
mod word_fonts;
mod word_layout;
mod word_pdf;
mod xlsx_preserve;
use document::{Content, Document};
use eframe::egui::{self, *};
use picker::{Pick, Picker};
use std::path::PathBuf;
const BLUE: Color32 = Color32::from_rgb(47, 96, 220);
const GREEN: Color32 = Color32::from_rgb(14, 134, 106);
const ORANGE: Color32 = Color32::from_rgb(209, 86, 42);
fn color(ext: &str) -> Color32 {
    match ext {
        "xlsx" | "csv" => GREEN,
        "pptx" | "pdf" => ORANGE,
        _ => BLUE,
    }
}
fn label(ext: &str) -> &'static str {
    match ext {
        "xlsx" | "csv" => "Sheets",
        "pptx" => "Slides",
        "pdf" => "PDF",
        "md" => "Markdown",
        "html" => "HTML",
        "txt" => "Văn bản",
        _ => "Docs",
    }
}
fn button(ui: &mut Ui, title: &str, fill: Color32) -> bool {
    ui.add(
        Button::new(RichText::new(title).color(Color32::WHITE))
            .fill(fill)
            .corner_radius(7)
            .min_size(vec2(74., 30.)),
    )
    .clicked()
}
fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}
struct Office {
    docs: Vec<Document>,
    current: Option<usize>,
    serial: u64,
    night: bool,
    zoom: f32,
    picker: Option<Picker>,
    startup_dialog: Option<bool>,
    startup_image: bool,
    exporting_pdf: bool,
    directory: PathBuf,
    close: Option<usize>,
    quitting: bool,
    notice: String,
    art: Option<TextureHandle>,
    recent: Vec<PathBuf>,
    side: bool,
    focus: bool,
    whole_selected: Option<u64>,
    whole_clipboard: doc_clipboard::WholeClipboard,
    clip_notice: String,
}
impl Office {
    fn init(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let mut fonts = FontDefinitions::default();
        fonts.font_data.insert(
            "text".into(),
            FontData::from_static(include_bytes!("../assets/OpenSans-Regular.ttf")).into(),
        );
        fonts.font_data.insert(
            "bold".into(),
            FontData::from_static(include_bytes!("../assets/OpenSans-Semibold.ttf")).into(),
        );
        fonts
            .families
            .get_mut(&FontFamily::Proportional)
            .unwrap()
            .insert(0, "text".into());
        let mut bold = fonts.families[&FontFamily::Proportional].clone();
        bold.insert(0, "bold".into());
        fonts
            .families
            .insert(FontFamily::Name("strong".into()), bold);
        crate::word_fonts::remember_definitions(ctx, &fonts);
        ctx.set_fonts(fonts);
        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(11., 6.);
            s.spacing.interact_size.y = 28.;
            s.text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
            s.text_styles
                .insert(TextStyle::Body, FontId::proportional(14.));
            s.text_styles.insert(TextStyle::Heading, font(23.));
        });
        let mut o = Self {
            docs: vec![],
            current: None,
            serial: 0,
            night: false,
            zoom: 1.,
            picker: None,
            startup_dialog: None,
            startup_image: false,
            exporting_pdf: false,
            directory: std::env::current_dir().unwrap_or_else(|_| ".".into()),
            close: None,
            quitting: false,
            notice: String::new(),
            art: None,
            recent: vec![],
            side: true,
            focus: false,
            whole_selected: None,
            whole_clipboard: doc_clipboard::WholeClipboard::default(),
            clip_notice: String::new(),
        };
        o.theme(ctx);
        let mut next_image = false;
        for path in std::env::args_os().skip(1) {
            if next_image {
                next_image = false;
                if let Some(i) = o.current {
                    if let Err(e) = o.docs[i].insert_picture(&PathBuf::from(path)) {
                        o.notice = e;
                    }
                }
            } else if path == "--image-preview" {
                o.new("docx");
                next_image = true;
            } else if path == "--image-dialog" {
                o.new("docx");
                o.startup_image = true;
            } else if path == "--open-dialog" {
                o.startup_dialog = Some(false);
            } else if path == "--new-docx" {
                o.new("docx");
            } else if path == "--rect-table-docx-preview" {
                o.new("docx");
                o.zoom = 0.8;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        use composer::{TableAction, Target};
                        c.edit_text(Target::Paragraph(0), "Bảng gộp dọc và ngang".into());
                        c.insert_table(3, 3);
                        for (j, text) in ["A1", "B1", "C1", "A2", "B2", "C2", "A3", "B3", "C3"]
                            .into_iter()
                            .enumerate()
                        {
                            c.edit_text(Target::Cell(1, j), text.into());
                        }
                        c.active = Target::Cell(1, 0);
                        let _ = c.table_edit(TableAction::MergeRight);
                        c.active = Target::Cell(1, 3);
                        let _ = c.table_edit(TableAction::MergeRight);
                        c.active = Target::Cell(1, 0);
                        let _ = c.table_edit(TableAction::MergeDown);
                        c.ribbon = 1;
                        d.dirty = true;
                    }
                }
            } else if path == "--table-docx-preview" {
                o.new("docx");
                o.zoom = 0.85;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        use composer::{TableAction, Target};
                        c.edit_text(Target::Paragraph(0), "Ví dụ bảng số liệu".into());
                        c.insert_table(3, 3);
                        for (j, text) in [
                            "Tiêu đề 1",
                            "Tiêu đề 2",
                            "Giá trị",
                            "Mẫu A",
                            "Mẫu B",
                            "25",
                            "Mẫu C",
                            "Mẫu D",
                            "50",
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            c.edit_text(Target::Cell(1, j), text.into());
                        }
                        c.active = Target::Cell(1, 0);
                        let _ = c.table_edit(TableAction::MergeRight);
                        c.ribbon = 1;
                        d.dirty = true;
                    }
                }
            } else if path == "--body-docx-preview" {
                o.new("docx");
                o.zoom = 0.60;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        use composer::{Format, Target};
                        c.set_layout(composer::Paper::A5, false, 720);
                        c.select_header();
                        c.edit_text(c.active, "Bài học Vật lí".into());
                        c.active = Target::Paragraph(0);
                        if c.split_body(0, 0..0, "THÍ NGHIỆM ĐO LỰC\nLần đo thứ nhất\nKết luận")
                            .is_ok()
                        {
                            c.active = Target::Paragraph(0);
                            c.selection = Some(0..16);
                            c.apply_ribbon(
                                Format::default(),
                                Format {
                                    bold: true,
                                    size: 16,
                                    ..Default::default()
                                },
                                false,
                            );
                            c.active = Target::Paragraph(1);
                            c.selection = None;
                            c.edit_text(
                                c.active,
                                "Lần đo thứ nhất\nLần đo thứ hai (ngắt dòng mềm)".into(),
                            );
                            c.active = Target::Paragraph(2);
                            c.insert_table(2, 2);
                            c.edit_text(Target::Cell(3, 0), "Lực (N)".into());
                            c.edit_text(Target::Cell(3, 1), "Thời gian (s)".into());
                            c.active = Target::Paragraph(1);
                            c.fragment_focus = None;
                            c.selection = None;
                            d.dirty = true;
                        }
                    }
                }
            } else if path == "--wrapped-docx-preview" {
                o.new("docx");
                o.zoom = 0.45;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        use composer::Target;
                        c.set_layout(composer::Paper::A5, true, 1440);
                        c.select_header();
                        c.edit_text(c.active, "Bài học Vật lí · phân trang tự động".into());
                        c.toggle_page_number();
                        c.set_page_start(3);
                        c.active = Target::Paragraph(0);
                        c.edit_text(
                            c.active,
                            (1..=60)
                                .map(|n| {
                                    format!("{n:03} Vật lí thực nghiệm · chuyển động và lực. ")
                                })
                                .collect(),
                        );
                        d.dirty = true;
                    }
                }
            } else if path == "--linked-hf-preview" {
                o.new("docx");
                o.zoom = 0.32;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        use composer::{HfKind, Target};
                        c.set_layout(composer::Paper::A5, true, 720);
                        c.select_header();
                        c.edit_text(c.active, "Đầu trang dùng chung".into());
                        c.select_footer();
                        c.edit_text(c.active, "Chân trang dùng chung".into());
                        c.toggle_page_number();
                        c.set_page_start(4);
                        c.active = Target::Paragraph(0);
                        c.edit_text(c.active, "Phần một".into());
                        c.insert_section_break();
                        c.edit_text(c.active, "Phần hai".into());
                        c.toggle_hf_link(HfKind::Header);
                        c.toggle_hf_link(HfKind::Footer);
                        c.ribbon = 1;
                        d.dirty = true;
                    }
                }
            } else if path == "--sections-preview" {
                o.new("docx");
                o.zoom = 0.32;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        use composer::Target;
                        c.set_layout(composer::Paper::A5, true, 1440);
                        c.select_header();
                        c.edit_text(c.active, "Đầu phần 1".into());
                        c.select_footer();
                        c.edit_text(c.active, "Chân phần 1".into());
                        c.toggle_page_number();
                        c.set_page_start(5);
                        c.active = Target::Paragraph(0);
                        c.edit_text(c.active, "Phần một · giấy ngang".into());
                        c.insert_section_break();
                        c.edit_text(c.active, "Phần hai · giấy dọc".into());
                        c.set_layout(composer::Paper::A4, false, 720);
                        c.select_header();
                        c.edit_text(c.active, "Đầu phần 2".into());
                        c.select_footer();
                        c.edit_text(c.active, "Chân phần 2".into());
                        c.set_page_start(10);
                        c.active = Target::Paragraph(2);
                        c.ribbon = 1;
                        d.dirty = true;
                    }
                }
            } else if path == "--first-page-preview" {
                o.new("docx");
                o.zoom = 0.35;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        use composer::Target;
                        c.change(|s| {
                            s.paper = composer::Paper::A5;
                            s.landscape = true;
                        });
                        c.select_header();
                        c.edit_text(Target::Header, "Đầu trang thường".into());
                        c.select_footer();
                        c.edit_text(Target::Footer, "Chân trang thường".into());
                        c.toggle_page_number();
                        c.select_first_header();
                        c.edit_text(Target::FirstHeader, "Đầu trang riêng".into());
                        c.select_first_footer();
                        c.edit_text(Target::FirstFooter, "Chân trang riêng".into());
                        c.toggle_first_page_number();
                        c.set_page_start(3);
                        c.active = Target::Paragraph(0);
                        c.edit_text(c.active, "Trang đầu nội dung".into());
                        c.insert_page_break();
                        c.edit_text(c.active, "Trang sau nội dung".into());
                        c.ribbon = 1;
                        d.dirty = true;
                    }
                }
            } else if path == "--paged-docx-preview" {
                o.new("docx");
                o.zoom = 0.45;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        c.change(|s| {
                            s.paper = composer::Paper::A5;
                            s.landscape = true;
                        });
                        c.select_header();
                        c.edit_text(composer::Target::Header, "Đầu trang dùng chung".into());
                        c.select_footer();
                        c.edit_text(composer::Target::Footer, "Chân trang dùng chung".into());
                        c.toggle_page_number();
                        c.active = composer::Target::Paragraph(0);
                        c.edit_text(c.active, "Trang thứ nhất – nội dung".into());
                        c.insert_page_break();
                        c.edit_text(c.active, "Trang thứ hai – nội dung".into());
                        c.ribbon = 1;
                        d.dirty = true;
                    }
                }
            } else if path == "--equation-docx-preview" {
                o.new("docx");
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        c.edit_text(
                            composer::Target::Paragraph(0),
                            "Ví dụ công thức vật lí:".into(),
                        );
                        c.insert_equation();
                        c.edit_equation(1, r"v_{0}^{2}=\frac{2s}{\sqrt{t^{2}}}".into());
                        c.ribbon = 1;
                        d.dirty = true;
                    }
                }
            } else if path == "--rich-docx-preview" {
                // Synthetic CI smoke: demonstrate mixed formatting in the
                // composer, not an imported DOCX or a user file.
                o.new("docx");
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Composer(c) = &mut d.content {
                        c.edit_text(composer::Target::Paragraph(0), "Đầu chữ Ω cuối".into());
                        c.selection = Some(4..9);
                        let before = c.format();
                        let after = composer::Format {
                            font: 1,
                            size: 18,
                            bold: true,
                            italic: true,
                            underline: true,
                            color: 2,
                            ..before
                        };
                        c.apply_ribbon(before, after, false);
                        c.selection = None;
                        d.dirty = true;
                    }
                }
            } else if path == "--word-duplicate-view" {
                o.duplicate_word();
            } else if path == "--word-paper-exam-view" {
                o.zoom = 0.65;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.show_paper = true;
                        w.query = "DÒNG THÂN BÀI SAU HỘP".into();
                        w.find_next();
                    }
                }
            } else if path == "--word-print-preview" {
                o.preview_word_pdf();
            } else if path == "--word-paper-inline-view" {
                o.zoom = 0.85;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.show_paper = true;
                    }
                }
            } else if path == "--word-paper-style-view" {
                o.zoom = 0.86;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.show_paper = true;
                        w.query = "KẾ THỪA XANH".into();
                        w.find_next();
                    }
                }
            } else if path == "--word-paper-measured-view" {
                o.zoom = 0.8;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.show_paper = true;
                        w.query = "[SỬA]".into();
                        w.find_next();
                    }
                }
            } else if path == "--word-paper-section-view" {
                o.zoom = 0.48;
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.show_paper = true;
                        w.query = "Phần B. Kết luận mô phỏng".into();
                        w.find_next();
                    }
                }
            } else if path == "--word-hf-last-header-view" {
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        if let Some(section) = w.parts[0].sections.len().checked_sub(1) {
                            if let Some((_, p)) = w.section_hf_source(
                                section,
                                word::SectionHfKind::Header,
                                word::SectionHfVariant::Default,
                            ) {
                                w.part_index = p;
                                w.page = 0;
                            }
                        }
                    }
                }
            } else if path == "--word-section-second-view" {
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.show_sections = true;
                        ctx.data_mut(|data| {
                            data.insert_temp(Id::new(("word-section-edit-selection", d.id)), 1usize)
                        });
                    }
                }
            } else if path == "--word-section-view" {
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.show_sections = true;
                    }
                }
            } else if path == "--word-table-view" {
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        if !w.parts[0].tables.is_empty() {
                            w.table_view = Some(0);
                            w.show_sections = true;
                        }
                    }
                }
            } else if path == "--word-table-delete-preview" {
                if let Some(d) = o.current.and_then(|i| o.docs.get_mut(i)) {
                    if let Content::Word(w) = &mut d.content {
                        w.table_view = Some(0);
                        if let Err(e) =
                            w.prepare_table_delete(0, 0, word::TableDeleteTarget::Row(0))
                        {
                            w.tool_notice = e;
                        }
                    }
                }
            } else if path == "--save-dialog" {
                o.new("docx");
                o.startup_dialog = Some(true);
            } else {
                o.open(path.into());
            }
        }
        o
    }
    fn theme(&self, ctx: &Context) {
        let mut v = if self.night {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = if self.night {
            Color32::from_rgb(27, 36, 51)
        } else {
            Color32::WHITE
        };
        v.extreme_bg_color = if self.night {
            Color32::from_rgb(17, 25, 39)
        } else {
            Color32::from_rgb(248, 250, 254)
        };
        v.selection.bg_fill = if self.night {
            Color32::from_rgb(49, 74, 114)
        } else {
            Color32::from_rgb(198, 221, 254)
        };
        v.widgets.inactive.weak_bg_fill = if self.night {
            Color32::from_rgb(44, 56, 78)
        } else {
            Color32::from_rgb(234, 240, 251)
        };
        v.widgets.inactive.fg_stroke.color = if self.night {
            Color32::from_rgb(216, 226, 246)
        } else {
            Color32::from_rgb(36, 55, 81)
        };
        v.widgets.noninteractive.fg_stroke.color = v.widgets.inactive.fg_stroke.color;
        ctx.set_visuals(v)
    }
    fn new(&mut self, ext: &str) {
        self.clear_doc_selection();
        self.serial += 1;
        match Document::new(self.serial, ext) {
            Ok(d) => {
                self.current = Some(self.docs.len());
                self.docs.push(d)
            }
            Err(e) => self.notice = e,
        }
    }
    fn clear_doc_selection(&mut self) {
        self.whole_selected = None;
    }
    fn surrender_editor_focus(ctx: &Context) {
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        ctx.request_repaint();
    }
    fn select_whole_document(&mut self, ctx: &Context) {
        let Some(i) = self.current else {
            return;
        };
        if self.docs[i].ext != "docx" {
            return;
        }
        if let crate::document::Content::Word(word) = &mut self.docs[i].content {
            word.clear_body_range();
        }
        self.whole_selected = Some(self.docs[i].id);
        self.clip_notice =
            "Đã chọn toàn bộ DOCX (kể cả bảng, hình, đầu/chân trang). Cmd/Ctrl+C để sao chép."
                .into();
        Self::surrender_editor_focus(ctx);
    }
    fn copy_whole_document(&mut self, ctx: &Context) {
        let Some(i) = self.current else {
            return;
        };
        if self.docs[i].ext != "docx" {
            return;
        }
        match self.whole_clipboard.copy_document(&self.docs[i]){
            Ok(())=>self.clip_notice="Đã sao chép toàn bộ DOCX. Tạo tài liệu DOCX mới rồi Cmd/Ctrl+V để giữ cấu trúc; ứng dụng khác nhận chữ.".into(),
            Err(e)=>{
                self.whole_clipboard.clear_package();
                // Don't claim to have copied a rich package on failure.
                if let Ok(text)=self.docs[i].docx_plain_fallback(){
                    ctx.copy_text(text);
                    self.clip_notice=format!("Chỉ sao chép phần chữ; chưa giữ cấu trúc qua clipboard: {e}");
                }else{self.clip_notice=e;}
            }
        }
        Self::surrender_editor_focus(ctx);
    }
    fn paste_whole_document(&mut self, ctx: &Context, event: Option<&str>) -> bool {
        let Some(i) = self.current else {
            return false;
        };
        if self.docs[i].ext != "docx" {
            return false;
        }
        let bytes = if let Some(text) = event {
            self.whole_clipboard.package_for_paste(text)
        } else {
            self.whole_clipboard.current_package()
        };
        let Some(bytes) = bytes else {
            if event.is_none() {
                self.clip_notice = "Clipboard không có bản sao DOCX toàn bộ còn hợp lệ.".into();
            }
            return false;
        };
        // Verified whole-document payloads must never fall back to destructive
        // partial paste in a nonblank DOCX.
        match self.docs[i].paste_whole_docx(bytes) {
            Ok(()) => {
                self.whole_selected = None;
                self.clip_notice =
                    "Đã dán toàn bộ DOCX, giữ cấu trúc. Lưu bản sao mới; Cmd/Ctrl+Z hoàn tác."
                        .into();
                Self::surrender_editor_focus(ctx);
            }
            Err(e) => {
                self.clip_notice = e;
            }
        }
        true
    }
    fn undo_or_redo_whole(&mut self, ctx: &Context, redo: bool) -> bool {
        let Some(i) = self.current else {
            return false;
        };
        let done = if redo {
            self.docs[i].redo_whole_paste()
        } else {
            self.docs[i].undo_whole_paste()
        };
        if done {
            self.whole_selected = None;
            self.clip_notice = if redo {
                "Đã làm lại dán toàn bộ DOCX".into()
            } else {
                "Đã hoàn tác dán toàn bộ DOCX; tệp đã lưu không thay đổi".into()
            };
            Self::surrender_editor_focus(ctx);
        }
        done
    }
    // Run before rendering any editor, so a consumed full-document paste
    // cannot also be inserted as plain text by a focused TextEdit.
    fn whole_clipboard_shortcuts(&mut self, ctx: &Context) {
        let Some(i) = self.current else {
            self.whole_selected = None;
            return;
        };
        self.docs[i].invalidate_whole_redo_if_edited();
        let id = self.docs[i].id;
        if self.whole_selected != Some(id) {
            self.whole_selected = None;
        }
        if ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::PointerButton { pressed: true, .. }))
        }) {
            self.whole_selected = None;
        }
        let focus = ctx.memory(|m| m.focused());
        let editor = ctx.data(|d| d.get_temp::<Id>(Id::new(("doc-editor-focus", id))));
        let allowed = self.docs[i].ext == "docx"
            && (focus.is_none() || focus == editor || self.whole_selected == Some(id));
        if allowed && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            self.select_whole_document(ctx);
        }
        if self.whole_selected.is_some()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.whole_selected = None;
            self.clip_notice.clear();
        }
        let copy = ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy)));
        let cut = ctx.input(|i| i.events.iter().any(|e| matches!(e, Event::Cut)));
        if self.whole_selected == Some(id) && copy {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Copy)));
            self.copy_whole_document(ctx);
        } else if copy || cut {
            // Ordinary Copy/Cut replaces or invalidates our package state.
            self.whole_clipboard.clear_package();
        }
        // No copy of potentially huge external clipboard data unless a
        // bounded internal packet exists to match. Ordinary paste stays local.
        let paste = if allowed && self.whole_clipboard.has_package() {
            let oversized = ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e,Event::Paste(s) if s.len()>16*1024*1024))
            });
            if oversized {
                self.whole_clipboard.clear_package();
                vec![]
            } else {
                ctx.input(|i| {
                    i.events
                        .iter()
                        .filter_map(|e| {
                            if let Event::Paste(s) = e {
                                Some(s.clone())
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                })
            }
        } else {
            vec![]
        };
        if allowed && !paste.is_empty() {
            if paste.iter().all(|s| s == &paste[0]) {
                if self.paste_whole_document(ctx, Some(&paste[0])) {
                    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Paste(_))));
                }
            } else if self.whole_clipboard.current_package().is_some() {
                // Mixed paste events in one frame cannot establish which
                // request owns the full package. Do not silently paste text.
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, Event::Paste(_))));
                self.clip_notice = "Nhiều thao tác dán cùng lúc; hãy dán lại từng lần.".into();
            }
        }
        // Ctrl/Cmd-Z reaches cross-model history only when the model's own
        // undo is exhausted (and vice versa); regular paragraph undo is unchanged.
        if allowed
            && self.docs[i].can_redo_whole_paste()
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z))
        {
            self.undo_or_redo_whole(ctx, true);
        } else if allowed
            && self.docs[i].can_undo_whole_paste()
            && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z))
        {
            self.undo_or_redo_whole(ctx, false);
        }
        if self.whole_selected == Some(id) {
            // Whole-file selection is a copy-only operation until structural
            // deletion/replacement can be made lossless.
            let mut blocked = false;
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    let destructive = matches!(
                        e,
                        Event::Text(_) | Event::Paste(_) | Event::Cut | Event::Ime(_)
                    ) || matches!(
                        e,
                        Event::Key {
                            key: Key::Backspace | Key::Delete | Key::Enter,
                            pressed: true,
                            ..
                        }
                    );
                    blocked |= destructive;
                    !destructive
                })
            });
            if blocked {
                self.clip_notice =
                    "Vùng chọn toàn DOCX chỉ dùng để sao chép. Bỏ chọn trước khi sửa/xóa nội dung."
                        .into();
            }
        }
    }
    fn duplicate_word(&mut self) {
        self.clear_doc_selection();
        let Some(i) = self.current else { return };
        self.serial += 1;
        match self.docs[i].duplicate_imported_word(self.serial) {
            Ok(doc) => {
                self.current = Some(self.docs.len());
                self.docs.push(doc);
                self.notice =
                    "Đã nhân bản toàn bộ DOCX sang tab mới; tệp gốc không thay đổi".into();
            }
            Err(e) => self.notice = e,
        }
    }
    fn remember(&mut self, path: PathBuf) {
        if let Some(p) = path.parent() {
            self.directory = p.to_owned()
        }
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(8);
    }
    fn open(&mut self, path: PathBuf) {
        self.clear_doc_selection();
        if let Ok(real) = path.canonicalize() {
            if let Some(n) = self
                .docs
                .iter()
                .position(|d| d.path.as_ref() == Some(&real))
            {
                self.current = Some(n);
                return;
            }
        }
        self.serial += 1;
        match std::panic::catch_unwind(|| Document::open(self.serial, &path)) {
            Ok(Ok(d)) => {
                self.remember(d.path.clone().unwrap());
                self.current = Some(self.docs.len());
                self.docs.push(d);
            }
            Ok(Err(e)) => self.notice = e,
            Err(_) => self.notice = "Không thể phân tích cấu trúc tệp".into(),
        }
    }
    fn browse(&mut self) {
        self.exporting_pdf = false;
        self.picker = Some(Picker::new(false, self.directory.clone(), String::new()))
    }
    fn save(&mut self, as_new: bool) {
        let Some(i) = self.current else { return };
        let doc = &mut self.docs[i];
        if doc.ext == "pdf" {
            self.notice = "Tài liệu PDF ở chế độ chỉ đọc".into();
            return;
        }
        self.exporting_pdf = false;
        if as_new || doc.path.is_none() || doc.copy_only {
            let name = if doc.path.is_some() {
                format!(
                    "{} - bản sao.{}",
                    doc.title.rsplit_once('.').unwrap().0,
                    doc.ext
                )
            } else {
                doc.title.clone()
            };
            self.picker = Some(Picker::new(true, self.directory.clone(), name));
        } else {
            let p = doc.path.clone().unwrap();
            self.save_to(p)
        }
    }
    fn preview_word_pdf(&mut self) {
        let Some(i) = self.current else { return };
        if self.docs[i].ext != "docx" {
            return;
        }
        let title = self.docs[i].title.clone();
        match self.docs[i].pdf_bytes() {
            Ok(bytes) => {
                self.serial += 1;
                match Document::pdf_preview(self.serial, &title, bytes) {
                    Ok(d) => {
                        self.docs.push(d);
                        self.current = Some(self.docs.len() - 1);
                        self.notice="Bản xem trước PDF là snapshot độc lập; dùng Open Sans thay phông Word. Lưu PDF giữ đúng các trang này.".into();
                    }
                    Err(e) => self.notice = e,
                }
            }
            Err(e) => self.notice = e,
        }
    }
    fn export_pdf(&mut self) {
        let Some(i) = self.current else { return };
        let doc = &self.docs[i];
        if let Some(error) = doc.pdf_export_limitation() {
            self.notice = error.into();
            return;
        }
        if doc.ext == "pdf" && doc.path.is_some() {
            return;
        }
        let stem = doc
            .title
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(&doc.title);
        self.exporting_pdf = true;
        self.picker = Some(Picker::new(
            true,
            self.directory.clone(),
            format!("{stem}.pdf"),
        ));
    }
    fn export_pdf_to(&mut self, p: PathBuf) {
        if let Some(i) = self.current {
            match self.docs[i].export_pdf(&p) {
                Ok(()) => self.notice = if self.docs[i].ext=="docx" {"Đã xuất PDF bố cục thử nghiệm (Open Sans thay phông); kiểm tra trước khi in. DOCX không thay đổi."} else {"Đã xuất PDF; tài liệu gốc không thay đổi"}.into(),
                Err(e) => self.notice = e,
            }
        }
    }
    fn save_to(&mut self, p: PathBuf) {
        if let Some(i) = self.current {
            if self
                .docs
                .iter()
                .enumerate()
                .any(|(n, d)| n != i && d.path.as_ref() == Some(&p))
            {
                self.notice = "Tệp đã được mở ở tab khác".into();
                return;
            }
            match self.docs[i].save(&p) {
                Ok(()) => {
                    self.remember(p);
                    self.notice = "Đã lưu tài liệu".into()
                }
                Err(e) => self.notice = e,
            }
        }
    }
    fn request_close(&mut self, n: usize) {
        if self.docs[n].dirty {
            self.close = Some(n);
            return;
        }
        self.docs.remove(n);
        self.current = self.current.and_then(|i| {
            if self.docs.is_empty() {
                None
            } else if i > n {
                Some(i - 1)
            } else {
                Some(i.min(self.docs.len() - 1))
            }
        });
    }
    fn dialogs(&mut self, ctx: &Context) {
        if let Some(p) = &mut self.picker {
            if let Some(event) = p.show(ctx) {
                let save = p.save;
                let image_target = p.image_target;
                let exporting_pdf = std::mem::take(&mut self.exporting_pdf);
                self.picker = None;
                if let Pick::Path(path) = event {
                    if let Some(target) = image_target {
                        if let Some(d) = self.docs.iter_mut().find(|d| d.id == target) {
                            if let Err(e) = d.insert_picture(&path) {
                                self.notice = e;
                            }
                        }
                    } else if save && exporting_pdf {
                        self.export_pdf_to(path)
                    } else if save {
                        self.save_to(path)
                    } else {
                        self.open(path)
                    }
                }
            }
        } else if let Some(n) = self.close {
            let exit = n == usize::MAX;
            let dlg = Modal::new("close".into()).show(ctx, |ui| {
                ui.heading("Có thay đổi chưa lưu");
                ui.label(if exit {
                    "Thoát và bỏ thay đổi ở tất cả tài liệu?".into()
                } else {
                    format!("Bỏ thay đổi trong {}?", self.docs[n].title)
                });
                ui.horizontal(|ui| {
                    if ui.button("Quay lại").clicked() {
                        self.close = None
                    }
                    if button(ui, "Bỏ thay đổi", ORANGE) {
                        self.close = None;
                        if exit {
                            self.quitting = true;
                            ctx.send_viewport_cmd(ViewportCommand::Close)
                        } else {
                            self.docs[n].dirty = false;
                            self.request_close(n)
                        }
                    }
                });
            });
            if dlg.should_close() {
                self.close = None
            }
        } else if !self.notice.is_empty() {
            let dlg = Modal::new("message".into()).show(ctx, |ui| {
                ui.set_max_width(440.);
                ui.label(&self.notice);
                if ui.button("Đóng").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    self.notice.clear()
                }
            });
            if dlg.should_close() {
                self.notice.clear()
            }
        }
    }
    fn home(&mut self, ui: &mut Ui) {
        let width = (ui.available_width() - 64.).clamp(360., 1000.);
        let texture = self.art.get_or_insert_with(|| {
            let img =
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/bay.png")).unwrap();
            ui.ctx().load_texture(
                "Hạ Long",
                ColorImage::from_rgba_unmultiplied(
                    [img.width as usize, img.height as usize],
                    &img.rgba,
                ),
                TextureOptions::LINEAR,
            )
        });
        let image = texture.id();
        ScrollArea::vertical().show(ui, |ui| {
            ui.add_space(30.);
            ui.vertical_centered(|ui| {
                ui.set_max_width(width);
                let (rect, _) = ui.allocate_exact_size(vec2(width, width * 0.225), Sense::hover());
                ui.painter().add(
                    egui::epaint::RectShape::filled(rect, 16, Color32::WHITE)
                        .with_texture(image, Rect::from_min_max(pos2(0., 0.11), pos2(1., 0.94))),
                );
                ui.add_space(20.);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    ui.heading("Tạo tài liệu");
                    ui.add_space(8.);
                    ui.columns(3, |cols| {
                        for (c, ext) in cols.iter_mut().zip(["docx", "xlsx", "pptx"]) {
                            let (rect, r) = c.allocate_exact_size(
                                vec2(c.available_width(), 88.),
                                Sense::click(),
                            );
                            let hue = color(ext);
                            let draw = c.painter();
                            draw.rect_filled(
                                rect,
                                12,
                                if r.hovered() {
                                    c.visuals().widgets.hovered.weak_bg_fill
                                } else {
                                    c.visuals().panel_fill
                                },
                            );
                            let badge =
                                Rect::from_min_size(rect.min + vec2(17., 20.), vec2(40., 48.));
                            draw.rect_filled(badge, 7, hue);
                            draw.text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                &label(ext)[0..1],
                                font(23.),
                                Color32::WHITE,
                            );
                            draw.text(
                                rect.min + vec2(72., 18.),
                                Align2::LEFT_TOP,
                                label(ext),
                                font(18.),
                                c.visuals().text_color(),
                            );
                            draw.text(
                                rect.min + vec2(72., 47.),
                                Align2::LEFT_TOP,
                                format!(".{ext}"),
                                FontId::proportional(14.),
                                c.visuals().weak_text_color(),
                            );
                            if r.clicked() {
                                self.new(ext)
                            }
                        }
                    });
                    ui.add_space(18.);
                    ui.horizontal(|ui| {
                        if button(ui, "Mở từ máy…", BLUE) {
                            self.browse()
                        }
                        for ext in ["txt", "md", "csv", "html"] {
                            if ui.button(format!("+ {}", ext.to_uppercase())).clicked() {
                                self.new(ext)
                            }
                        }
                    });
                    ui.add_space(20.);
                    if self.recent.is_empty() {
                        ui.weak("Kéo tệp vào cửa sổ để mở   ·   Ctrl / ⌘ + O");
                    } else {
                        ui.label(RichText::new("Vừa mở").font(font(17.)));
                        for p in self.recent.clone() {
                            if ui
                                .add(Button::new(p.display().to_string()).frame(false))
                                .clicked()
                            {
                                self.open(p)
                            }
                        }
                    }
                });
            });
        });
    }
    fn chrome(&mut self, ctx: &Context) {
        let tab_color = if self.night {
            Color32::from_rgb(18, 26, 41)
        } else {
            Color32::from_rgb(227, 235, 250)
        };
        TopBottomPanel::top("tabs")
            .frame(
                Frame::new()
                    .fill(tab_color)
                    .inner_margin(Margin::symmetric(12, 7)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            Button::new(RichText::new("DT Office").font(font(19.)).color(
                                if self.night {
                                    Color32::LIGHT_BLUE
                                } else {
                                    BLUE
                                },
                            ))
                            .frame(false),
                        )
                        .on_hover_text("Trang chủ")
                        .clicked()
                    {
                        self.current = None
                    }
                    let mut close = None;
                    ScrollArea::horizontal()
                        .max_width((ui.available_width() - 150.).max(120.))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (n, d) in self.docs.iter().enumerate() {
                                    let active = self.current == Some(n);
                                    Frame::new()
                                        .inner_margin(Margin::symmetric(8, 1))
                                        .fill(if active {
                                            ui.visuals().panel_fill
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .corner_radius(8)
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 10.;
                                                let name = if d.dirty {
                                                    format!("• {}", d.title)
                                                } else {
                                                    d.title.clone()
                                                };
                                                if ui
                                                    .add(
                                                        Button::new(RichText::new(name).size(14.))
                                                            .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    self.current = Some(n)
                                                }
                                                if ui
                                                    .add(Button::new("×").frame(false))
                                                    .on_hover_text("Đóng tab")
                                                    .clicked()
                                                {
                                                    close = Some(n)
                                                }
                                            });
                                        });
                                }
                                ui.menu_button("+  Mới", |ui| {
                                    for ext in document::CREATABLE_FORMATS {
                                        if ui.button(format!("{}   .{}", label(ext), ext)).clicked()
                                        {
                                            self.new(ext);
                                            ui.close_menu()
                                        }
                                    }
                                });
                            })
                        });
                    if let Some(i) = close {
                        self.request_close(i)
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(if self.night { "Sáng" } else { "Tối" }).clicked() {
                            self.night = !self.night;
                            self.theme(ctx)
                        }
                        if ui.button("Mở…").clicked() {
                            self.browse()
                        }
                    });
                });
            });
        if let Some(i) = self.current {
            TopBottomPanel::top("tools")
                .frame(
                    Frame::new()
                        .fill(ctx.style().visuals.panel_fill)
                        .inner_margin(Margin::symmetric(18, 6)),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let ext = self.docs[i].ext.clone();
                        let hue = color(&ext);
                        if ext != "pdf" {
                            if button(
                                ui,
                                if self.docs[i].copy_only { "Lưu bản sao" } else { "Lưu" },
                                hue,
                            ) {
                                self.save(false)
                            }
                            if ui.button("Lưu thành…").clicked() {
                                self.save(true)
                            }
                            if matches!(self.docs[i].content,Content::Word(_)) {
                                let duplicate=ui.button("Nhân bản DOCX")
                                    .on_hover_text("Tạo tab độc lập chứa toàn bộ DOCX và chỉnh sửa hiện tại; giữ cấu trúc và không thay tệp gốc.");
                                #[cfg(test)]
                                ctx.data_mut(|d|d.insert_temp(egui::Id::new("duplicate-word-button"),duplicate.rect));
                                if duplicate.clicked(){self.duplicate_word();}
                            }
                            if ext=="docx"{
                                ui.menu_button("Sao chép",|ui|{
                                    if ui.button("Chọn toàn bộ DOCX (Cmd/Ctrl+A)").clicked(){self.select_whole_document(ctx);ui.close_menu();}
                                    if ui.button("Sao chép toàn bộ DOCX").clicked(){self.select_whole_document(ctx);self.copy_whole_document(ctx);ui.close_menu();}
                                    if ui.button("Dán toàn bộ DOCX vào tài liệu trống").clicked(){self.paste_whole_document(ctx,None);ui.close_menu();}
                                });
                                if self.docs[i].can_undo_whole_paste()&&ui.button("Hoàn tác dán DOCX").clicked(){self.undo_or_redo_whole(ctx,false);}
                                if self.docs[i].can_redo_whole_paste()&&ui.button("Làm lại dán DOCX").clicked(){self.undo_or_redo_whole(ctx,true);}
                            }
                            if ext=="docx" {
                                let preview=ui.button("Xem PDF")
                                    .on_hover_text("Dựng PDF theo khổ giấy, section, chữ và đầu/chân hỗ trợ; Open Sans thay phông, dạng ngoài phạm vi sẽ báo lỗi.");
                                #[cfg(test)]
                                ctx.data_mut(|d|d.insert_temp(egui::Id::new("word-pdf-preview-button"),preview.rect));
                                if preview.clicked(){self.preview_word_pdf();}
                            }
                            if ui.button("Xuất PDF…")
                                .on_hover_text(if ext=="docx"{"PDF bố cục thử nghiệm; dùng Open Sans, kiểm tra bản xem trước trước khi in."}else{"Xuất nội dung dạng chữ/bảng cơ bản; chưa giữ bố cục, hình ảnh và biểu đồ Office"})
                                .clicked() {
                                self.export_pdf()
                            }
                        } else if self.docs[i].path.is_none() {
                            ui.weak("Xem trước PDF · snapshot độc lập (Open Sans)");
                            if ui.button("Lưu PDF này…").clicked(){self.export_pdf();}
                        } else {
                            ui.weak("PDF chỉ đọc");
                        }
                        ui.separator();
                        let doc = &mut self.docs[i];
                        if let Content::Grid(ref mut grid) = doc.content {
                            if let Err(e) = view::grid_tools(ui, grid, &mut doc.dirty, &ext) {
                                self.notice = e
                            }
                        } else {
                            if ext != "pdf" && ext != "docx" {
                                ui.toggle_value(
                                    &mut self.side,
                                    if ext == "pptx" { "Trang chiếu" } else { "Mục lục" },
                                );
                                ui.separator();
                            }
                            if ui.button("−").clicked() {
                                self.zoom = (self.zoom - 0.1).max(0.6)
                            }
                            if ui.button(format!("{:.0}%", self.zoom * 100.)).clicked() {
                                self.zoom = 1.
                            }
                            if ui.button("+").clicked() {
                                self.zoom = (self.zoom + 0.1).min(2.5)
                            }
                            if ext != "pdf" { ui.toggle_value(&mut self.focus, "Tập trung"); }
                        }
                    });
                    if self.whole_selected==Some(self.docs[i].id) {
                        ui.colored_label(BLUE,"Đang chọn toàn bộ DOCX · chỉ sao chép; Esc để bỏ chọn.");
                    }
                    if !self.clip_notice.is_empty(){ui.weak(&self.clip_notice);}
                });
        }
    }
}
impl eframe::App for Office {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.startup_image {
            if ctx.input(|i| i.time) > 1.0 {
                self.startup_image = false;
                if let Some(i) = self.current {
                    self.picker = Some(Picker::image(self.directory.clone(), self.docs[i].id));
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if self.startup_dialog.is_some() {
            if ctx.input(|i| i.time) > 1.0 {
                if self.startup_dialog.take() == Some(true) {
                    self.save(true)
                } else {
                    self.browse()
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if ctx.input(|i| i.viewport().close_requested())
            && !self.quitting
            && self.docs.iter().any(|d| d.dirty)
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.close = Some(usize::MAX);
            self.picker = None;
        }
        if self.picker.is_none() && self.close.is_none() && self.notice.is_empty() {
            for d in ctx.input(|i| i.raw.dropped_files.clone()) {
                if let Some(p) = d.path {
                    self.open(p)
                }
            }
            self.whole_clipboard_shortcuts(ctx);
            let key = |k| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S)) {
                self.save(true)
            } else if key(Key::O) {
                self.browse()
            } else if key(Key::N) {
                self.new("docx")
            } else if key(Key::S) {
                self.save(false)
            } else if key(Key::W) {
                if let Some(i) = self.current {
                    self.request_close(i)
                }
            }
        }
        self.chrome(ctx);
        for (n, doc) in self.docs.iter_mut().enumerate() {
            if self.current != Some(n) {
                match &mut doc.content {
                    Content::Pdf(pdf) => pdf.release_inactive(),
                    Content::Word(word) => word.cancel_table_delete(),
                    _ => {}
                }
            }
        }
        if let Some(i) = self.current {
            self.art = None;
            let d = &mut self.docs[i];
            TopBottomPanel::bottom("status").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(format!(
                        "DT {}   ·   {}",
                        label(&d.ext),
                        if d.dirty {
                            "Chưa lưu"
                        } else if d.copy_only {
                            "Bản gốc được bảo vệ"
                        } else {
                            "Sẵn sàng"
                        }
                    ));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.weak("DT Office   /   Rust 2.0 α44");
                    });
                });
            });
            if let Err(e) = view::document(ctx, d, self.zoom, self.side && !self.focus) {
                self.notice = e
            }
            d.invalidate_whole_redo_if_edited();
            if let Content::Composer(c) = &mut d.content {
                if std::mem::take(&mut c.request_picture) && self.picker.is_none() {
                    self.picker = Some(Picker::image(self.directory.clone(), d.id));
                }
            }
        } else {
            let bg = ctx.style().visuals.extreme_bg_color;
            CentralPanel::default()
                .frame(Frame::new().fill(bg))
                .show(ctx, |ui| self.home(ui));
        }
        self.dialogs(ctx)
    }
}
fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1220., 800.])
            .with_min_inner_size([650., 480.]),
        ..Default::default()
    };
    eframe::run_native(
        "DT Office",
        opts,
        Box::new(|cc| Ok(Box::new(Office::init(cc)))),
    )
}

#[cfg(test)]
mod duplicate_docx_tests {
    use super::*;
    #[test]
    fn toolbar_duplicates_entire_edited_docx_into_independent_tab() {
        use std::fs;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("exam.docx");
        let original = include_bytes!("../tests/data/exam-synthetic.docx");
        fs::write(&path, original).unwrap();
        let mut source = Document::open(200, &path).unwrap();
        let Content::Word(w) = &mut source.content else {
            panic!()
        };
        let idx = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain().starts_with("DÒNG THÂN BÀI SAU HỘP"))
            .unwrap();
        w.edit_paragraph(0, idx, "Đã biên tập trước khi nhân bản".into(), None, None)
            .unwrap();
        source.dirty = true;
        let mut app = Office {
            docs: vec![source],
            current: Some(0),
            serial: 200,
            night: false,
            zoom: 1.,
            picker: None,
            startup_dialog: None,
            startup_image: false,
            exporting_pdf: false,
            directory: dir.path().into(),
            close: None,
            quitting: false,
            notice: String::new(),
            art: None,
            recent: vec![],
            side: false,
            focus: false,
            whole_selected: None,
            whole_clipboard: doc_clipboard::WholeClipboard::default(),
            clip_notice: String::new(),
        };
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("strong".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |app: &mut Office, events| {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 850.))),
                events,
                ..Default::default()
            };
            let output = ctx.run(raw, |ctx| app.chrome(ctx));
            assert!(!output.shapes.is_empty());
        };
        render(&mut app, vec![]);
        render(&mut app, vec![]);
        let pos = ctx
            .data(|d| d.get_temp::<Rect>(Id::new("duplicate-word-button")))
            .unwrap()
            .center();
        render(&mut app, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            render(
                &mut app,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        assert_eq!(app.docs.len(), 2);
        assert_eq!(app.current, Some(1));
        assert!(app.docs[0].dirty);
        assert!(app.docs[1].dirty && app.docs[1].copy_only && app.docs[1].path.is_none());
        assert_eq!(fs::read(&path).unwrap(), original);
        let Content::Word(w) = &app.docs[1].content else {
            panic!()
        };
        assert!(w.body_text().contains("Đã biên tập trước khi nhân bản"));
        assert_eq!(w.parts[0].tables.len(), 1);
        assert_eq!(w.parts[0].sections.len(), 2);
        assert!(w.parts[0].paragraphs.iter().any(|p| p.embedded));
        assert!(!w.can_undo());
        let copy = dir.path().join("copied.docx");
        app.docs[1].save(&copy).unwrap();
        let expected = dir.path().join("original-edited.docx");
        app.docs[0].save(&expected).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), fs::read(&expected).unwrap());
        let Content::Word(w) = &mut app.docs[1].content else {
            panic!()
        };
        w.edit_paragraph(0, idx, "Chỉ sửa bản sao".into(), None, None)
            .unwrap();
        let Content::Word(w) = &app.docs[0].content else {
            panic!()
        };
        assert!(
            w.body_text().contains("Đã biên tập trước khi nhân bản")
                && !w.body_text().contains("Chỉ sửa bản sao")
        );
        assert_eq!(fs::read(&path).unwrap(), original);
        let malformed = dir.path().join("malformed.docx");
        fs::write(
            &malformed,
            include_bytes!("../tests/data/exam-synthetic-malformed.docx"),
        )
        .unwrap();
        app.open(malformed.clone());
        assert_eq!(app.docs.len(), 2);
        assert_eq!(app.current, Some(1));
        assert!(!app.notice.is_empty());
        app.export_pdf();
        assert!(app.picker.is_none() && app.notice.contains("không tạo PDF thiếu nội dung"));
        assert_eq!(fs::read(path).unwrap(), original);
    }
}

#[cfg(test)]
mod whole_clipboard_tests {
    use super::*;
    use std::fs;
    const EXAM: &[u8] = include_bytes!("../tests/data/exam-synthetic.docx");
    #[test]
    fn word_pdf_preview_toolbar_opens_independent_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("word.docx");
        fs::write(&path, include_bytes!("../tests/data/word-print.docx")).unwrap();
        let mut app = mock_app(Document::open(440, &path).unwrap(), dir.path());
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("strong".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        let render = |app: &mut Office, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400., 850.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.chrome(ctx),
            );
        };
        render(&mut app, vec![]);
        let pos = ctx
            .data(|d| d.get_temp::<Rect>(Id::new("word-pdf-preview-button")))
            .unwrap()
            .center();
        render(
            &mut app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        render(
            &mut app,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(app.docs.len(), 2, "{}", app.notice);
        assert_eq!(app.current, Some(1));
        assert!(app.docs[1].path.is_none() && app.docs[1].ext == "pdf");
        let Content::Pdf(pdf) = &app.docs[1].content else {
            panic!()
        };
        let expected = pdf.bytes().to_vec();
        app.export_pdf();
        assert!(app.picker.is_some() && app.exporting_pdf);
        let out = dir.path().join("preview.pdf");
        app.export_pdf_to(out.clone());
        assert_eq!(fs::read(out).unwrap(), expected);
        assert_eq!(
            app.docs[0].path.as_ref(),
            Some(&path.canonicalize().unwrap())
        );
        assert!(!app.docs[0].dirty);
    }
    fn mock_app(doc: Document, dir: &std::path::Path) -> Office {
        Office {
            docs: vec![doc],
            current: Some(0),
            serial: 310,
            night: false,
            zoom: 0.65,
            picker: None,
            startup_dialog: None,
            startup_image: false,
            exporting_pdf: false,
            directory: dir.into(),
            close: None,
            quitting: false,
            notice: String::new(),
            art: None,
            recent: vec![],
            side: false,
            focus: false,
            whole_selected: None,
            whole_clipboard: doc_clipboard::WholeClipboard::mock(),
            clip_notice: String::new(),
        }
    }
    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }
    fn context() -> Context {
        let ctx = Context::default();
        let mut fonts = FontDefinitions::default();
        fonts.families.insert(
            FontFamily::Name("strong".into()),
            fonts.families[&FontFamily::Proportional].clone(),
        );
        ctx.set_fonts(fonts);
        ctx
    }
    fn frame(app: &mut Office, ctx: &Context, events: Vec<Event>) {
        let out = ctx.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 850.))),
                events,
                ..Default::default()
            },
            |ctx| {
                app.whole_clipboard_shortcuts(ctx);
                app.chrome(ctx);
                if let Some(i) = app.current {
                    view::document(ctx, &mut app.docs[i], app.zoom, true).unwrap();
                    app.docs[i].invalidate_whole_redo_if_edited();
                }
            },
        );
        assert!(!out.shapes.is_empty());
    }
    #[test]
    fn whole_doc_keyboard_copy_paste_keeps_unsaved_snapshot_and_undo_after_save() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("exam.docx");
        fs::write(&source, EXAM).unwrap();
        let mut doc = Document::open(310, &source).unwrap();
        let Content::Word(w) = &mut doc.content else {
            panic!()
        };
        let idx = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain().starts_with("DÒNG THÂN BÀI SAU HỘP"))
            .unwrap();
        let hp = w
            .parts
            .iter()
            .position(|part| {
                part.paragraphs
                    .iter()
                    .any(|p| p.plain() == "PHẦN B – ĐẦU TRANG ĐẦU RIÊNG")
            })
            .unwrap();
        w.edit_paragraph(
            0,
            idx,
            "DÒNG THÂN BÀI SAU HỘP: COPY TOÀN BỘ".into(),
            None,
            None,
        )
        .unwrap();
        w.edit_paragraph(hp, 0, "PHẦN B – HEADER COPY TOÀN BỘ".into(), None, None)
            .unwrap();
        doc.dirty = true;
        let expected = doc.docx_snapshot().unwrap();
        let mut app = mock_app(doc, dir.path());
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let widget = Id::new(("word-paragraph", 310u64, 0usize, idx, false));
        ctx.memory_mut(|m| m.request_focus(widget));
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![key(Key::A, Modifiers::COMMAND)]);
        assert_eq!(app.whole_selected, Some(310));
        frame(&mut app, &ctx, vec![Event::Cut]);
        assert_eq!(app.docs[0].docx_snapshot().unwrap(), expected);
        frame(&mut app, &ctx, vec![Event::Copy]);
        let plain = app.whole_clipboard.mock_text();
        assert!(plain.contains("COPY TOÀN BỘ"));
        let Content::Word(w) = &mut app.docs[0].content else {
            panic!()
        };
        w.edit_paragraph(0, idx, "Thay đổi SAU khi sao chép".into(), None, None)
            .unwrap();
        fs::remove_file(&source).unwrap();
        app.new("docx");
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![Event::Paste(plain.clone())]);
        assert_eq!(app.current, Some(1));
        let pasted = &app.docs[1];
        assert!(
            pasted.dirty
                && pasted.copy_only
                && pasted.path.is_none()
                && pasted.can_undo_whole_paste()
        );
        assert_eq!(pasted.docx_snapshot().unwrap(), expected);
        let Content::Word(w) = &pasted.content else {
            panic!()
        };
        assert!(w.body_text().contains("COPY TOÀN BỘ"));
        assert!(!w.body_text().contains("Thay đổi SAU"));
        let saved = dir.path().join("paste.docx");
        app.docs[1].save(&saved).unwrap();
        assert_eq!(fs::read(&saved).unwrap(), expected);
        frame(&mut app, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
        assert!(
            matches!(app.docs[1].content, Content::Composer(_))
                && app.docs[1].can_redo_whole_paste()
                && app.docs[1].copy_only
        );
        assert!(app.docs[1].save(&saved).is_err());
        assert_eq!(fs::read(&saved).unwrap(), expected);
        frame(
            &mut app,
            &ctx,
            vec![key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT)],
        );
        assert_eq!(app.docs[1].docx_snapshot().unwrap(), expected);
        let Content::Word(w) = &mut app.docs[1].content else {
            panic!()
        };
        w.edit_paragraph(0, idx, "Chỉ sửa ở tài liệu đích".into(), None, None)
            .unwrap();
        frame(&mut app, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
        assert_eq!(
            app.docs[1].docx_snapshot().unwrap(),
            expected,
            "first undo uses Word history"
        );
        frame(&mut app, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
        assert!(matches!(app.docs[1].content, Content::Composer(_)));
        frame(
            &mut app,
            &ctx,
            vec![key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT)],
        );
        assert_eq!(app.docs[1].docx_snapshot().unwrap(), expected);
        let Content::Word(w) = &app.docs[0].content else {
            panic!()
        };
        assert!(w.body_text().contains("Thay đổi SAU khi sao chép"));
        assert!(!w.body_text().contains("Chỉ sửa ở tài liệu đích"));
        assert_eq!(fs::read(&saved).unwrap(), expected);
        if let Some(out) = std::env::var_os("DT_DOC_CLIP_SMOKE_DIR") {
            let out = std::path::PathBuf::from(out);
            fs::create_dir_all(&out).unwrap();
            fs::write(out.join("clipboard-source.docx"), EXAM).unwrap();
            fs::write(out.join("clipboard-snapshot.docx"), &expected).unwrap();
            fs::copy(&saved, out.join("clipboard-pasted.docx")).unwrap();
        }
    }
    #[test]
    fn rich_paste_refuses_nonblank_dest_and_external_same_text_pastes_normally() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("exam.docx");
        fs::write(&src, EXAM).unwrap();
        let mut app = mock_app(Document::open(310, &src).unwrap(), dir.path());
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        app.select_whole_document(&ctx);
        frame(&mut app, &ctx, vec![Event::Copy]);
        let plain = app.whole_clipboard.mock_text();
        app.new("docx");
        let id = app.docs[1].id;
        let Content::Composer(c) = &mut app.docs[1].content else {
            panic!()
        };
        c.edit_text(c.active, "Nội dung đích phải giữ".into());
        app.docs[1].dirty = true;
        frame(&mut app, &ctx, vec![]);
        ctx.memory_mut(|m| {
            m.request_focus(Id::new((
                "compose_text",
                id,
                composer::Target::Paragraph(0),
            )))
        });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![Event::Paste(plain.clone())]);
        let Content::Composer(c) = &app.docs[1].content else {
            panic!()
        };
        assert_eq!(c.body_text(), "Nội dung đích phải giữ");
        assert!(app.clip_notice.contains("tài liệu mới hoàn toàn trống"));
        app.new("docx");
        let id = app.docs[2].id;
        app.whole_clipboard.mock_external_copy(plain.clone());
        frame(&mut app, &ctx, vec![]);
        ctx.memory_mut(|m| {
            m.request_focus(Id::new((
                "compose_text",
                id,
                composer::Target::Paragraph(0),
            )))
        });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![Event::Paste(plain)]);
        let Content::Composer(c) = &app.docs[2].content else {
            panic!("stale package applied")
        };
        assert!(
            c.body_text().contains("BÀI THỰC HÀNH VẬT LÍ"),
            "plain fallback not pasted"
        );
        assert_eq!(fs::read(src).unwrap(), EXAM);
    }
    #[test]
    fn composer_snapshot_and_nondefault_blank_layout_are_guarded() {
        let mut src = Document::new(312, "docx").unwrap();
        let Content::Composer(c) = &mut src.content else {
            panic!()
        };
        c.edit_text(c.active, "Văn bản mới có định dạng".into());
        c.select_header();
        c.edit_text(c.active, "Đầu trang mới".into());
        let bytes = src.docx_snapshot().unwrap();
        let mut target = Document::new(313, "docx").unwrap();
        let Content::Composer(c) = &mut target.content else {
            panic!()
        };
        c.set_layout(composer::Paper::A5, true, 720);
        assert!(!target.can_paste_whole_docx());
        assert!(target.paste_whole_docx(&bytes).is_err());
        let mut target = Document::new(314, "docx").unwrap();
        target.paste_whole_docx(&bytes).unwrap();
        assert_eq!(target.docx_snapshot().unwrap(), bytes);
    }
    #[test]
    fn edit_after_undo_clears_whole_paste_redo() {
        let mut d = Document::new(311, "docx").unwrap();
        d.paste_whole_docx(EXAM).unwrap();
        assert!(d.undo_whole_paste());
        assert!(!d.dirty && d.can_paste_whole_docx());
        let Content::Composer(c) = &mut d.content else {
            panic!()
        };
        c.edit_text(c.active, "Nội dung mới".into());
        d.invalidate_whole_redo_if_edited();
        assert!(!d.redo_whole_paste());
        assert!(!d.can_redo_whole_paste());
        assert!(!d.can_paste_whole_docx());
    }
}
