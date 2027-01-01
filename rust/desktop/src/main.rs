#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod composer;
mod document;
mod equation;
mod ooxml;
mod pdf;
mod pdf_export;
mod picker;
mod picture;
mod view;
mod word;
mod word_layout;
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
        self.serial += 1;
        match Document::new(self.serial, ext) {
            Ok(d) => {
                self.current = Some(self.docs.len());
                self.docs.push(d)
            }
            Err(e) => self.notice = e,
        }
    }
    fn duplicate_word(&mut self) {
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
    fn export_pdf(&mut self) {
        let Some(i) = self.current else { return };
        let doc = &self.docs[i];
        if let Some(error) = doc.pdf_export_limitation() {
            self.notice = error.into();
            return;
        }
        if doc.ext == "pdf" {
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
                Ok(()) => self.notice = "Đã xuất PDF nội dung; tài liệu gốc không thay đổi".into(),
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
                            if ui.button("Xuất PDF…")
                                .on_hover_text("Xuất nội dung dạng chữ/bảng cơ bản; chưa giữ bố cục, hình ảnh và biểu đồ Office")
                                .clicked() {
                                self.export_pdf()
                            }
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
            if self.current != Some(n)
                && let Content::Pdf(pdf) = &mut doc.content
            {
                pdf.release_inactive();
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
                        ui.weak("DT Office   /   Rust 2.0 α29");
                    });
                });
            });
            if let Err(e) = view::document(ctx, d, self.zoom, self.side && !self.focus) {
                self.notice = e
            }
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
