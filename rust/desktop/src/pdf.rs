//! Read-only PDF rendering. Parsing and rasterisation run off the egui thread;
//! only a single raster/texture is kept per open PDF.
use eframe::egui::*;
use hayro::{
    PixmapSettings, RenderCache, RenderSettings, hayro_interpret::InterpreterSettings,
    hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE,
};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const MAX_RASTER_EDGE: f32 = 1800.0;
// Serialise heavyweight render jobs across tabs to bound active raster memory.
static RENDER_LOCK: Mutex<()> = Mutex::new(());

struct Raster {
    total: usize,
    image: ColorImage,
}

fn raster(data: Arc<Vec<u8>>, index: usize) -> Result<Raster, String> {
    let pdf = Pdf::new(data).map_err(|e| format!("Không thể mở PDF: {e}"))?;
    let pages = pdf.pages();
    let page = pages.get(index).ok_or("PDF không có trang hợp lệ")?;
    let (width, height) = page.render_dimensions();
    if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
        return Err("Kích thước trang PDF không hợp lệ".into());
    }
    let scale = (MAX_RASTER_EDGE / width.max(height)).min(3.);
    if width * scale < 1. || height * scale < 1. {
        return Err("Tỷ lệ kích thước trang PDF quá lớn".into());
    }
    let pixmap = hayro::render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        },
    );
    // Always composite onto opaque white, including CPU renderer edge tiles.
    // A transparent raster must never become a transparent GPU page.
    let size = [pixmap.width() as usize, pixmap.height() as usize];
    let mut image = ColorImage::from_rgba_premultiplied(size, pixmap.data_as_u8_slice());
    for pixel in &mut image.pixels {
        let a = pixel.a();
        if a != 255 {
            let white = 255 - a;
            *pixel = Color32::from_rgb(
                pixel.r().saturating_add(white),
                pixel.g().saturating_add(white),
                pixel.b().saturating_add(white),
            );
        }
    }
    if std::env::var_os("DT_PDF_TRACE").is_some() {
        let white = image
            .pixels
            .iter()
            .filter(|p| p.r() > 250 && p.g() > 250 && p.b() > 250)
            .count();
        let dark = image
            .pixels
            .iter()
            .filter(|p| p.r() < 110 && p.g() < 110 && p.b() < 110)
            .count();
        eprintln!(
            "PDF raster: page={} size={:?} pixels={} white={} dark={}",
            index + 1,
            size,
            image.pixels.len(),
            white,
            dark
        );
    }
    Ok(Raster {
        total: pages.len(),
        image,
    })
}

pub struct PdfView {
    data: Arc<Vec<u8>>,
    index: usize,
    total: Option<usize>,
    texture: Option<TextureHandle>,
    pending: Option<mpsc::Receiver<Result<Raster, String>>>,
    error: Option<String>,
    // After uploading a new GPU texture, settle layout and presentation across
    // a bounded period even if no mouse or keyboard event wakes the window.
    settle_until: Option<Instant>,
}

impl PdfView {
    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        if !bytes[..bytes.len().min(1024)]
            .windows(5)
            .any(|w| w == b"%PDF-")
        {
            return Err("Tệp không có tiêu đề PDF hợp lệ".into());
        }
        Ok(Self {
            data: Arc::new(bytes),
            index: 0,
            total: None,
            texture: None,
            pending: None,
            error: None,
            settle_until: None,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        self.data.as_slice()
    }

    fn request(&mut self, ctx: &Context) {
        if self.pending.is_some() {
            return;
        }
        self.texture = None;
        self.settle_until = None;
        self.error = None;
        let data = Arc::clone(&self.data);
        let index = self.index;
        let (tx, rx) = mpsc::channel();
        let repaint = ctx.clone();
        match std::thread::Builder::new()
            .name("dt-pdf".into())
            .spawn(move || {
                let _guard = RENDER_LOCK.lock().unwrap_or_else(|e| e.into_inner());
                let result = catch_unwind(AssertUnwindSafe(|| raster(data, index)))
                    .unwrap_or_else(|_| Err("Không thể dựng trang PDF này".into()));
                let _ = tx.send(result);
                repaint.request_repaint();
            }) {
            Ok(_) => self.pending = Some(rx),
            Err(e) => self.error = Some(format!("Không thể khởi tạo trình đọc PDF: {e}")),
        }
    }

    fn poll(&mut self, ctx: &Context) {
        let Some(receiver) = &self.pending else {
            return;
        };
        match receiver.try_recv() {
            Ok(result) => {
                self.pending = None;
                match result {
                    Ok(r) => {
                        self.total = Some(r.total);
                        self.texture =
                            Some(ctx.load_texture("PDF page", r.image, TextureOptions::LINEAR));
                        self.settle_until = Some(Instant::now() + Duration::from_millis(360));
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pending = None;
                self.error = Some("Trình đọc PDF đã dừng".into());
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    // Inactive tabs retain the PDF bytes and page number, not the raster.
    pub fn release_inactive(&mut self) {
        self.texture = None;
        self.settle_until = None;
        if let Some(receiver) = &self.pending {
            match receiver.try_recv() {
                Ok(result) => {
                    self.pending = None;
                    match result {
                        Ok(r) => self.total = Some(r.total),
                        Err(e) => self.error = Some(e),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.error = Some("Trình đọc PDF đã dừng".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    pub fn show(&mut self, ctx: &Context, id: u64, zoom: f32) {
        self.poll(ctx);
        if let Some(until) = self.settle_until {
            if Instant::now() < until {
                ctx.request_repaint_after(Duration::from_millis(60));
            } else {
                self.settle_until = None;
            }
        }
        if self.texture.is_none() && self.pending.is_none() && self.error.is_none() {
            self.request(ctx);
        }
        CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                let ready = self.pending.is_none();
                let mut target = self.index;
                if ui
                    .add_enabled(ready && target > 0, Button::new("‹ Trước"))
                    .clicked()
                {
                    target -= 1;
                }
                if let Some(total) = self.total {
                    let mut displayed = target + 1;
                    ui.add_enabled(
                        ready,
                        DragValue::new(&mut displayed)
                            .range(1..=total)
                            .prefix("Trang "),
                    );
                    ui.label(format!("/ {total}"));
                    target = displayed - 1;
                    if ui
                        .add_enabled(ready && target + 1 < total, Button::new("Sau ›"))
                        .clicked()
                    {
                        target += 1;
                    }
                } else {
                    ui.label("Trang …");
                }
                if target != self.index && ready {
                    self.index = target;
                    self.request(ctx);
                }
                ui.weak("Chỉ đọc • dựng ảnh trang");
            });
            ui.separator();
            if let Some(texture) = &self.texture {
                let original = texture.size_vec2();
                // Allocate a finite scroll canvas and paint an exact page rect.
                // Do not let an Image widget/centered auto layout resolve size
                // against the potentially unbounded horizontal scroll content.
                let panel_width = ui.available_width().max(1.);
                ScrollArea::both()
                    .id_salt(("pdf", id, self.index))
                    .auto_shrink([false, false])
                    .show_viewport(ui, |ui, viewport| {
                        let visible_width = if viewport.width().is_finite() && viewport.width() > 0. {
                            viewport.width()
                        } else {
                            panel_width
                        };
                        let page_width = (visible_width - 20.).max(1.).min(original.x) * zoom;
                        let page_size = original * (page_width / original.x);
                        let canvas_width = visible_width.max(page_size.x + 20.);
                        let (canvas, _) = ui.allocate_exact_size(
                            vec2(canvas_width, page_size.y + 16.),
                            Sense::hover(),
                        );
                        let page = Rect::from_min_size(
                            pos2(canvas.min.x + (canvas_width - page_size.x) * 0.5, canvas.min.y + 4.),
                            page_size,
                        );
                        let painter = ui.painter();
                        painter.rect_filled(page, 0., Color32::WHITE);
                        painter.image(texture.id(), page,
                            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
                        if self.settle_until.is_some() && std::env::var_os("DT_PDF_TRACE").is_some() {
                            eprintln!("PDF canvas: page={} texture={:?} page_rect={:?} clip={:?} viewport={:?} visible={:?}",
                                self.index + 1, texture.id(), page, painter.clip_rect(), viewport,
                                page.intersect(painter.clip_rect()));
                        }
                    });
            } else if let Some(message) = &self.error {
                ui.label(RichText::new(message).color(Color32::LIGHT_RED));
                if ui.button("Thử lại").clicked() {
                    self.request(ctx);
                }
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Đang dựng trang PDF…");
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf_export::text_pdf;

    #[test]
    fn renders_each_page_without_storing_all_bitmaps() {
        let bytes = text_pdf(&["Tiếng Việt".into(), "Trang hai".into()], true).unwrap();
        let data = Arc::new(bytes);
        let first = raster(data.clone(), 0).unwrap();
        let second = raster(data.clone(), 1).unwrap();
        assert_eq!(first.total, 2);
        assert_eq!(second.total, 2);
        assert_eq!(first.image.size, second.image.size);
        assert!(
            first
                .image
                .size
                .iter()
                .all(|&n| n <= MAX_RASTER_EDGE as usize)
        );
        assert_ne!(first.image.pixels, second.image.pixels);
        assert!(raster(data, 2).is_err());
    }

    #[test]
    fn actual_egui_pdf_view_receives_worker_result_and_switches_pages() {
        use std::time::{Duration, Instant};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui-test.pdf");
        let data = text_pdf(&["Trang đầu".into(), "Trang thứ hai".into()], true).unwrap();
        std::fs::write(&path, data).unwrap();
        let mut document = crate::document::Document::open(7, &path).unwrap();
        let ctx = Context::default();
        let draw = |document: &mut crate::document::Document| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 768.))),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                crate::view::document(ctx, document, 1., true).unwrap();
            });
        };

        for target in [0, 1] {
            if target != 0 {
                let crate::document::Content::Pdf(view) = &mut document.content else {
                    panic!()
                };
                view.index = target;
                view.request(&ctx);
            }
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                draw(&mut document);
                let crate::document::Content::Pdf(view) = &document.content else {
                    panic!()
                };
                assert!(view.error.is_none(), "{:?}", view.error);
                if view.texture.is_some() {
                    assert_eq!(view.total, Some(2));
                    assert_eq!(view.index, target);
                    break;
                }
                assert!(Instant::now() < deadline, "PDF viewer did not load");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let crate::document::Content::Pdf(view) = &mut document.content else {
            panic!()
        };
        view.release_inactive();
        assert!(view.texture.is_none());
        assert!(view.pending.is_none());
    }

    #[test]
    fn generated_word_pdf_file_paints_visible_page_mesh_after_worker_upload() {
        use std::time::{Duration, Instant};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("word-print.pdf");
        let source = dir.path().join("word-print.docx");
        std::fs::write(&source, include_bytes!("../tests/data/word-print.docx")).unwrap();
        let mut doc = crate::document::Document::open(7, &source).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        let idx = w.parts[0]
            .paragraphs
            .iter()
            .position(|p| p.plain() == "DÒNG AN TOÀN")
            .unwrap();
        w.edit_paragraph(0, idx, "DÒNG AN TOÀN ĐÃ SỬA".into(), None, None)
            .unwrap();
        doc.dirty = true;
        let bytes = doc.pdf_bytes().unwrap();
        let data = Arc::new(bytes.clone());
        for index in [0, 1, 2] {
            let rendered = raster(data.clone(), index).unwrap();
            assert_eq!(rendered.total, 3);
            assert!(rendered.image.pixels.iter().all(|p| p.a() == 255));
            assert!(
                rendered
                    .image
                    .pixels
                    .iter()
                    .filter(|c| c.r() < 160 && c.g() < 160 && c.b() < 160)
                    .count()
                    > 100
            );
        }
        std::fs::write(&path, bytes).unwrap();
        let mut document = crate::document::Document::open(8, &path).unwrap();
        let ctx = Context::default();
        for (target, zoom) in [(0, 1.), (1, 1.5), (2, 1.)] {
            if target != 0 {
                let crate::document::Content::Pdf(view) = &mut document.content else {
                    panic!()
                };
                view.index = target;
                view.request(&ctx);
            }
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut painted = 0;
            while painted < 3 {
                let result = ctx.run(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 674.))),
                        ..Default::default()
                    },
                    |ctx| {
                        TopBottomPanel::top("native_chrome")
                            .exact_height(80.)
                            .show(ctx, |ui| {
                                ui.label("PDF");
                            });
                        TopBottomPanel::bottom("native_status")
                            .exact_height(22.)
                            .show(ctx, |ui| {
                                ui.label("Ready");
                            });
                        crate::view::document(ctx, &mut document, zoom, true).unwrap();
                    },
                );
                let crate::document::Content::Pdf(view) = &document.content else {
                    panic!()
                };
                assert!(view.error.is_none(), "{:?}", view.error);
                if let Some(texture) = &view.texture {
                    let id = texture.id();
                    let meshes = ctx.tessellate(result.shapes, result.pixels_per_point);
                    let visible = meshes.iter().any(|p| {
                        matches!(&p.primitive, eframe::egui::epaint::Primitive::Mesh(m)
                            if m.texture_id == id && m.vertices.len() >= 4
                            && p.clip_rect.is_positive()
                            && m.calc_bounds().intersect(p.clip_rect).width() > 700.
                            && m.calc_bounds().intersect(p.clip_rect).height() > 350.)
                    });
                    if visible {
                        painted += 1;
                    } else {
                        painted = 0;
                    }
                    assert_eq!(view.total, Some(3));
                    assert_eq!(view.index, target);
                }
                assert!(
                    Instant::now() < deadline,
                    "PDF texture was not painted at page {}",
                    target + 1
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    #[test]
    fn rejects_invalid_pdf() {
        assert!(PdfView::new(b"not pdf".to_vec()).is_err());
        assert!(raster(Arc::new(b"%PDF-1.7\ntruncated".to_vec()), 0).is_err());
    }
}
