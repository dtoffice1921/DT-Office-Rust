//! Read-only PDF rendering. Parsing and rasterisation run off the egui thread;
//! only one bounded page surface is kept; inactive tabs retain PDF bytes.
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
        let mut bbox = [size[0], size[1], 0, 0];
        let mut top_dark = 0;
        for (i, p) in image.pixels.iter().enumerate() {
            if p.r() < 110 && p.g() < 110 && p.b() < 110 {
                let (x, y) = (i % size[0], i / size[0]);
                bbox[0] = bbox[0].min(x);
                bbox[1] = bbox[1].min(y);
                bbox[2] = bbox[2].max(x);
                bbox[3] = bbox[3].max(y);
                if y < size[1] / 3 {
                    top_dark += 1;
                }
            }
        }
        eprintln!(
            "PDF raster: page={} size={:?} pixels={} white={} dark={} top_third_dark={} dark_bbox={:?}",
            index + 1,
            size,
            image.pixels.len(),
            white,
            dark,
            top_dark,
            bbox
        );
    }
    Ok(Raster {
        total: pages.len(),
        image,
    })
}

// A macOS GL runner painted the page background but not the single large
// texture, despite valid CPU pixels and visible geometry. Sparse pages use
// the same actual raster pixels as compact solid-color spans, avoiding the
// page texture altogether; dense pages use bounded power-of-two tiles.
const MAX_SPANS: usize = 32_768;
const TILE_EDGE: usize = 512;
const TILE_CONTENT: usize = TILE_EDGE - 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PixelSpan {
    x: usize,
    y: usize,
    len: usize,
    color: Color32,
}

fn sparse_spans(image: &ColorImage) -> Option<Vec<PixelSpan>> {
    let [w, h] = image.size;
    let mut spans = Vec::new();
    for y in 0..h {
        let row = &image.pixels[y * w..(y + 1) * w];
        let mut x = 0;
        while x < w {
            let color = row[x];
            let start = x;
            x += 1;
            while x < w && row[x] == color {
                x += 1;
            }
            if color != Color32::WHITE {
                if spans.len() == MAX_SPANS {
                    return None;
                }
                spans.push(PixelSpan {
                    x: start,
                    y,
                    len: x - start,
                    color,
                });
            }
        }
    }
    Some(spans)
}

struct PageTile {
    origin: [usize; 2],
    size: [usize; 2],
    texture: TextureHandle,
}

enum PagePixels {
    Sparse(Vec<PixelSpan>),
    Tiles(Vec<PageTile>),
}

struct PageSurface {
    size: [usize; 2],
    pixels: PagePixels,
}

impl PageSurface {
    fn new(ctx: &Context, image: ColorImage) -> Self {
        let size = image.size;
        if let Some(spans) = sparse_spans(&image) {
            if std::env::var_os("DT_PDF_TRACE").is_some() {
                eprintln!("PDF surface: sparse spans={}", spans.len());
            }
            return Self {
                size,
                pixels: PagePixels::Sparse(spans),
            };
        }
        let mut tiles = Vec::new();
        for y in (0..size[1]).step_by(TILE_CONTENT) {
            for x in (0..size[0]).step_by(TILE_CONTENT) {
                let extent = [
                    (size[0] - x).min(TILE_CONTENT),
                    (size[1] - y).min(TILE_CONTENT),
                ];
                if (y..y + extent[1]).all(|row| {
                    image.pixels[row * size[0] + x..row * size[0] + x + extent[0]]
                        .iter()
                        .all(|&p| p == Color32::WHITE)
                }) {
                    continue;
                }
                let tile = tile_image(&image, [x, y], extent);
                let texture = ctx.load_texture("PDF tile", tile, TextureOptions::LINEAR);
                tiles.push(PageTile {
                    origin: [x, y],
                    size: extent,
                    texture,
                });
            }
        }
        if std::env::var_os("DT_PDF_TRACE").is_some() {
            eprintln!("PDF surface: tiles={} edge={TILE_EDGE}", tiles.len());
        }
        Self {
            size,
            pixels: PagePixels::Tiles(tiles),
        }
    }

    fn size_vec2(&self) -> Vec2 {
        vec2(self.size[0] as f32, self.size[1] as f32)
    }

    fn paint(&self, painter: &Painter, page: Rect) -> usize {
        painter.rect_filled(page, 0., Color32::WHITE);
        let scale = page.width() / self.size[0] as f32;
        let clip = page.intersect(painter.clip_rect());
        let rect = |x: usize, y: usize, w: usize, h: usize| {
            Rect::from_min_max(
                pos2(page.min.x + x as f32 * scale, page.min.y + y as f32 * scale),
                pos2(
                    page.min.x + (x + w) as f32 * scale,
                    page.min.y + (y + h) as f32 * scale,
                ),
            )
        };
        match &self.pixels {
            PagePixels::Sparse(spans) => {
                let mut mesh = eframe::egui::epaint::Mesh::default();
                let mut count = 0;
                for span in spans {
                    let r = rect(span.x, span.y, span.len, 1);
                    if r.intersects(clip) {
                        mesh.add_colored_rect(r, span.color);
                        count += 1;
                    }
                }
                if !mesh.indices.is_empty() {
                    painter.add(Shape::mesh(mesh));
                }
                count
            }
            PagePixels::Tiles(tiles) => {
                let mut count = 0;
                for tile in tiles {
                    let r = rect(tile.origin[0], tile.origin[1], tile.size[0], tile.size[1]);
                    if r.intersects(clip) {
                        let uv = Rect::from_min_max(
                            pos2(1. / TILE_EDGE as f32, 1. / TILE_EDGE as f32),
                            pos2(
                                (tile.size[0] + 1) as f32 / TILE_EDGE as f32,
                                (tile.size[1] + 1) as f32 / TILE_EDGE as f32,
                            ),
                        );
                        painter.image(tile.texture.id(), r, uv, Color32::WHITE);
                        count += 1;
                    }
                }
                count
            }
        }
    }
}

// Include one source-pixel gutter around each tile. Replicate page edges,
// not white padding, so linear filtering cannot introduce grid seams.
fn tile_image(image: &ColorImage, origin: [usize; 2], extent: [usize; 2]) -> ColorImage {
    let [w, h] = image.size;
    let mut tile = ColorImage::new([TILE_EDGE, TILE_EDGE], Color32::WHITE);
    for y in 0..extent[1] + 2 {
        let sy = (origin[1] + y).saturating_sub(1).min(h - 1);
        for x in 0..extent[0] + 2 {
            let sx = (origin[0] + x).saturating_sub(1).min(w - 1);
            tile.pixels[y * TILE_EDGE + x] = image.pixels[sy * w + sx];
        }
    }
    tile
}

pub struct PdfView {
    data: Arc<Vec<u8>>,
    index: usize,
    total: Option<usize>,
    surface: Option<PageSurface>,
    pending: Option<mpsc::Receiver<Result<Raster, String>>>,
    error: Option<String>,
    // After preparing a new page surface, settle layout and presentation across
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
            surface: None,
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
        self.surface = None;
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
                        self.surface = Some(PageSurface::new(ctx, r.image));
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
        self.surface = None;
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
        if self.surface.is_none() && self.pending.is_none() && self.error.is_none() {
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
            if let Some(surface) = &self.surface {
                let original = surface.size_vec2();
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
                        let painted = surface.paint(painter, page);
                        if self.settle_until.is_some() && std::env::var_os("DT_PDF_TRACE").is_some() {
                            eprintln!("PDF canvas: page={} painted={} page_rect={:?} clip={:?} viewport={:?} visible={:?}",
                                self.index + 1, painted, page, painter.clip_rect(), viewport,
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
                if view.surface.is_some() {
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
        assert!(view.surface.is_none());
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
            if index == 0 {
                let top = rendered.image.size[0] * (rendered.image.size[1] / 3);
                assert!(
                    rendered.image.pixels[..top]
                        .iter()
                        .filter(|p| p.r() < 110 && p.g() < 110 && p.b() < 110)
                        .count()
                        > 100
                );
                assert!(
                    sparse_spans(&rendered.image).is_some(),
                    "sparse Word page must avoid large GPU texture"
                );
            }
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
                if let Some(surface) = &view.surface {
                    let meshes = ctx.tessellate(result.shapes, result.pixels_per_point);
                    let content = Rect::from_min_max(pos2(18., 122.), pos2(1000., 640.));
                    let visible = match &surface.pixels {
                        PagePixels::Sparse(spans) => {
                            assert!(!spans.is_empty());
                            meshes.iter().any(|p| {
                                matches!(&p.primitive, eframe::egui::epaint::Primitive::Mesh(m)
                                    if m.vertices.len() > 100
                                    && m.calc_bounds().intersect(p.clip_rect).intersects(content)
                                    && m.vertices.iter().any(|v| v.pos.y > 123. && v.color != Color32::WHITE))
                            })
                        }
                        PagePixels::Tiles(tiles) => {
                            !tiles.is_empty()
                                && meshes.iter().any(|p| {
                                    matches!(&p.primitive, eframe::egui::epaint::Primitive::Mesh(m)
                                    if tiles.iter().any(|t| t.texture.id() == m.texture_id)
                                    && m.calc_bounds().intersect(p.clip_rect).intersects(content))
                                })
                        }
                    };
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
                    "PDF page surface was not painted at page {}",
                    target + 1
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    #[test]
    fn sparse_raster_spans_reconstruct_every_pixel_and_keep_bounded_complexity() {
        let mut image = ColorImage::new([37, 21], Color32::WHITE);
        for y in 2..17 {
            for x in 3..24 {
                image.pixels[y * 37 + x] = Color32::from_rgb((x * 7) as u8, (y * 11) as u8, 90);
            }
        }
        let spans = sparse_spans(&image).unwrap();
        let mut reconstructed = ColorImage::new(image.size, Color32::WHITE);
        for span in spans {
            for x in span.x..span.x + span.len {
                reconstructed.pixels[span.y * image.size[0] + x] = span.color;
            }
        }
        assert_eq!(reconstructed.pixels, image.pixels);
        let dense = ColorImage {
            size: [256, 256],
            pixels: (0..256 * 256)
                .map(|i| {
                    if i % 2 == 0 {
                        Color32::BLACK
                    } else {
                        Color32::RED
                    }
                })
                .collect(),
        };
        assert!(sparse_spans(&dense).is_none());
    }

    #[test]
    fn dense_tiles_preserve_odd_sized_pixels_and_gutters() {
        let size = [1019, 701];
        let image = ColorImage {
            size,
            pixels: (0..size[0] * size[1])
                .map(|i| Color32::from_rgb((i % 251) as u8, (i % 199) as u8, 70))
                .collect(),
        };
        assert!(sparse_spans(&image).is_none());
        let mut restored = ColorImage::new(size, Color32::WHITE);
        for y in (0..size[1]).step_by(TILE_CONTENT) {
            for x in (0..size[0]).step_by(TILE_CONTENT) {
                let extent = [
                    (size[0] - x).min(TILE_CONTENT),
                    (size[1] - y).min(TILE_CONTENT),
                ];
                let tile = tile_image(&image, [x, y], extent);
                assert_eq!(tile.size, [TILE_EDGE, TILE_EDGE]);
                for row in 0..extent[1] + 2 {
                    for col in 0..extent[0] + 2 {
                        let sx = (x + col).saturating_sub(1).min(size[0] - 1);
                        let sy = (y + row).saturating_sub(1).min(size[1] - 1);
                        assert_eq!(
                            tile.pixels[row * TILE_EDGE + col],
                            image.pixels[sy * size[0] + sx]
                        );
                        if row > 0 && row <= extent[1] && col > 0 && col <= extent[0] {
                            restored.pixels[(y + row - 1) * size[0] + x + col - 1] =
                                tile.pixels[row * TILE_EDGE + col];
                        }
                    }
                }
            }
        }
        assert_eq!(restored.pixels, image.pixels);
    }

    #[test]
    fn dense_pdf_file_uploads_bounded_tiles_and_paints_real_image_colors() {
        let bytes = include_bytes!("../tests/data/pdf-dense-tiles.pdf").to_vec();
        let rendered = raster(Arc::new(bytes.clone()), 0).unwrap();
        assert_eq!(rendered.total, 1);
        assert!(sparse_spans(&rendered.image).is_none());
        for primary in 0..3 {
            let n = rendered
                .image
                .pixels
                .iter()
                .filter(|p| {
                    let c = [p.r() as i32, p.g() as i32, p.b() as i32];
                    c[primary] > 130
                        && c[primary] > c[(primary + 1) % 3] + 50
                        && c[primary] > c[(primary + 2) % 3] + 50
                })
                .count();
            assert!(n > 1000, "missing RGB region {}", primary);
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dense.pdf");
        std::fs::write(&path, bytes).unwrap();
        let mut doc = crate::document::Document::open(9, &path).unwrap();
        let ctx = Context::default();
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut frames = 0;
        while frames < 3 {
            let output = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024., 674.))),
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, &mut doc, 1., true).unwrap(),
            );
            let crate::document::Content::Pdf(view) = &doc.content else {
                panic!()
            };
            assert!(view.error.is_none());
            if let Some(surface) = &view.surface {
                let PagePixels::Tiles(tiles) = &surface.pixels else {
                    panic!("dense surface did not tile")
                };
                assert!(!tiles.is_empty() && tiles.len() <= 16);
                assert!(
                    tiles
                        .iter()
                        .all(|t| t.texture.size() == [TILE_EDGE, TILE_EDGE])
                );
                let meshes = ctx.tessellate(output.shapes, output.pixels_per_point);
                let count = tiles.iter().filter(|t| meshes.iter().any(|p| {
                    matches!(&p.primitive, eframe::egui::epaint::Primitive::Mesh(m)
                        if m.texture_id == t.texture.id() && m.calc_bounds().intersect(p.clip_rect).is_positive())
                })).count();
                if count >= 2 {
                    frames += 1;
                } else {
                    frames = 0;
                }
            }
            assert!(Instant::now() < deadline, "dense PDF tile mesh not visible");
            std::thread::sleep(Duration::from_millis(10));
        }
        let crate::document::Content::Pdf(view) = &mut doc.content else {
            panic!()
        };
        view.release_inactive();
        assert!(view.surface.is_none());
    }

    #[test]
    fn rejects_invalid_pdf() {
        assert!(PdfView::new(b"not pdf".to_vec()).is_err());
        assert!(raster(Arc::new(b"%PDF-1.7\ntruncated".to_vec()), 0).is_err());
    }
}
