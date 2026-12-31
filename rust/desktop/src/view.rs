use crate::{
    BLUE, GREEN,
    document::{Content, Document, Grid},
    font,
};
use eframe::egui;
use eframe::egui::*;
use ironcalc::base::expressions::utils::number_to_column;
pub fn grid_tools(ui: &mut Ui, g: &mut Grid, dirty: &mut bool, ext: &str) -> Result<(), String> {
    let undo = ui
        .add_enabled(g.model.can_undo(), Button::new("Hoàn tác"))
        .clicked();
    let redo = ui
        .add_enabled(g.model.can_redo(), Button::new("Làm lại"))
        .clicked();
    let add = ext != "csv" && ui.button("+ Trang tính").clicked();
    if add || undo || redo {
        g.commit()?;
        if add {
            g.model.new_sheet()?
        } else if undo {
            g.model.undo()?
        } else {
            g.model.redo()?
        }
        g.model.flush_send_queue();
        g.select(g.model.get_selected_sheet(), 1, 1)?;
        *dirty = true
    }
    Ok(())
}
fn grid(ui: &mut Ui, g: &mut Grid, dirty: &mut bool) -> Result<(), String> {
    let mut edit = None;
    let formula_id = ui.id().with("value");
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{}{}",
                number_to_column(g.col).unwrap_or_default(),
                g.row
            ))
            .font(font(15.)),
        );
        ui.separator();
        ui.weak("ƒx");
        let r = ui.add(
            TextEdit::singleline(&mut g.input)
                .id(formula_id)
                .hint_text("Nhập dữ liệu hoặc công thức rồi nhấn Enter")
                .desired_width(f32::INFINITY),
        );
        if r.changed() {
            g.pending = true;
            *dirty = true
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            edit = Some((g.sheet, (g.row + 1).min(1048576), g.col))
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (i, s) in g.model.get_worksheets_properties().into_iter().enumerate() {
            if s.state == "visible" && ui.selectable_label(i as u32 == g.sheet, &s.name).clicked() {
                edit = Some((i as u32, 1, 1))
            }
        }
    });
    let line = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let text = ui.visuals().text_color();
    let bg = ui.visuals().extreme_bg_color;
    let sel = if ui.visuals().dark_mode {
        Color32::from_rgb(13, 81, 72)
    } else {
        Color32::from_rgb(213, 244, 232)
    };
    let width = 139.;
    let height = 31.;
    let addr = |r: i32, c: i32| {
        pos2(
            if c == 0 {
                0.
            } else {
                54. + (c - 1) as f32 * width
            },
            r as f32 * height,
        )
    };
    let mut clicked = false;
    ScrollArea::both()
        .id_salt(("grid", g.sheet))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, visible| {
            ui.set_min_size(vec2(54. + width * 16384., height * 1048577.));
            let origin = ui.min_rect().min;
            let painter = ui.painter();
            let mut draw = |r: i32, c: i32, mut a: Pos2| {
                if c == 0 {
                    a.x = visible.left()
                }
                if r == 0 {
                    a.y = visible.top()
                }
                let rect = Rect::from_min_size(
                    origin + a.to_vec2(),
                    vec2(if c == 0 { 54. } else { width }, height),
                );
                let selected = r == g.row && c == g.col;
                let head = r == 0 || c == 0;
                let s = if c == 0 && r == 0 {
                    String::new()
                } else if c == 0 {
                    r.to_string()
                } else if r == 0 {
                    number_to_column(c).unwrap_or_default()
                } else {
                    g.model
                        .get_formatted_cell_value(g.sheet, r, c)
                        .unwrap_or_default()
                };
                let id = ui.id().with(("cell", r, c));
                let fill = if selected || head && (r == g.row || c == g.col) {
                    sel
                } else if head {
                    bg
                } else {
                    ui.visuals().panel_fill
                };
                painter.rect_filled(rect, 0, fill);
                painter.rect_stroke(
                    rect,
                    0,
                    if selected {
                        Stroke::new(2.0_f32, GREEN)
                    } else {
                        Stroke::new(0.6_f32, line)
                    },
                    StrokeKind::Inside,
                );
                let (point, align) = if head {
                    (rect.center(), Align2::CENTER_CENTER)
                } else if s.parse::<f64>().is_ok() {
                    (rect.right_center() - vec2(7., 0.), Align2::RIGHT_CENTER)
                } else {
                    (rect.left_center() + vec2(7., 0.), Align2::LEFT_CENTER)
                };
                painter
                    .with_clip_rect(rect.shrink(2.).intersect(painter.clip_rect()))
                    .text(point, align, s, FontId::proportional(14.), text);
                if !head {
                    let area = rect.intersect(Rect::from_min_max(
                        origin + visible.min.to_vec2() + vec2(54., height),
                        origin + visible.max.to_vec2(),
                    ));
                    if area.is_positive() && ui.interact(area, id, Sense::click()).clicked() {
                        edit = Some((g.sheet, r, c));
                        clicked = true
                    }
                }
            };
            let start_r = ((visible.top() / height) as i32).max(1);
            let end_r = ((visible.bottom() / height) as i32 + 1).min(1048576);
            let start_c = ((visible.left() / width) as i32).max(1);
            let end_c = ((visible.right() / width) as i32 + 2).min(16384);
            for r in start_r..=end_r {
                for c in start_c..=end_c {
                    draw(r, c, addr(r, c))
                }
            }
            for c in start_c..=end_c {
                draw(0, c, addr(0, c))
            }
            for r in start_r..=end_r {
                draw(r, 0, addr(r, 0))
            }
            draw(0, 0, addr(0, 0));
        });
    if let Some((s, r, c)) = edit {
        g.select(s, r, c)?;
        if clicked {
            let id = formula_id;
            ui.memory_mut(|m| m.request_focus(id));
            if let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(g.input.chars().count()),
                    )));
                state.store(ui.ctx(), id);
            }
        }
    }
    Ok(())
}
pub fn document(ctx: &Context, d: &mut Document, zoom: f32, sidebar: bool) -> Result<(), String> {
    let id = d.id;
    if let Content::Pdf(pdf) = &mut d.content {
        pdf.show(ctx, id, zoom);
        return Ok(());
    }
    if let Content::Word(word) = &mut d.content {
        word_view(ctx, word, id, zoom, &mut d.dirty);
        return Ok(());
    }
    let Content::Text {
        pages,
        index,
        source,
    } = &mut d.content
    else {
        let Content::Grid(g) = &mut d.content else {
            unreachable!()
        };
        return CentralPanel::default()
            .show(ctx, |ui| {
                ui.push_id(id, |ui| grid(ui, g, &mut d.dirty)).inner
            })
            .inner;
    };
    let slides = d.ext == "pptx";
    let mut jump = None;
    if sidebar {
        SidePanel::left("outline")
            .resizable(true)
            .default_width(200.)
            .width_range(145.0..=330.)
            .show(ctx, |ui| {
                ui.add_space(16.);
                ui.label(
                    RichText::new(if slides {
                        "Trang chiếu"
                    } else {
                        "Mục lục"
                    })
                    .font(font(16.)),
                );
                ui.separator();
                if slides && source.is_none() && ui.button("+ Thêm slide").clicked() {
                    pages.push(String::new());
                    *index = pages.len() - 1;
                    d.dirty = true
                }
                ScrollArea::vertical().show(ui, |ui| {
                    if slides {
                        for (i, s) in pages.iter().enumerate() {
                            let title = s
                                .lines()
                                .next()
                                .unwrap_or("Trang trống")
                                .chars()
                                .take(30)
                                .collect::<String>();
                            if ui
                                .selectable_label(i == *index, format!("{:02}   {}", i + 1, title))
                                .clicked()
                            {
                                *index = i
                            }
                        }
                    } else {
                        let mut offset = 0;
                        for (n, line) in pages[0].split('\n').enumerate() {
                            if !line.trim().is_empty()
                                && (n == 0 || line.starts_with('#') || line.chars().count() <= 55)
                            {
                                if ui
                                    .add(
                                        Button::new(line.trim().trim_start_matches('#').trim())
                                            .frame(false)
                                            .wrap(),
                                    )
                                    .clicked()
                                {
                                    jump = Some(offset)
                                }
                            }
                            offset += line.chars().count() + 1;
                            if n >= 999 {
                                break;
                            }
                        }
                        ui.add_space(20.);
                        ui.weak(format!("{} từ", pages[0].split_whitespace().count()));
                    }
                });
            });
    }
    let bg = if ctx.style().visuals.dark_mode {
        Color32::from_rgb(15, 22, 34)
    } else {
        Color32::from_rgb(235, 240, 248)
    };
    CentralPanel::default()
        .frame(Frame::new().fill(bg).inner_margin(12))
        .show(ctx, |ui| {
            if source.is_some() {
                ui.weak("Chế độ văn bản   ·   Giữ nguyên số đoạn khi sửa tài liệu đã nhập.");
            }
            let width = (ui.available_width() - 28.).min(if slides { 1000. } else { 790. } * zoom);
            ScrollArea::vertical().id_salt((id, *index)).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(12.);
                    let margin = (width * 0.085) as i8;
                    Frame::new()
                        .fill(Color32::WHITE)
                        .inner_margin(margin)
                        .shadow(epaint::Shadow {
                            offset: [0, 3],
                            blur: 12,
                            spread: 0,
                            color: Color32::from_black_alpha(15),
                        })
                        .show(ui, |ui| {
                            ui.set_width(width - 2. * margin as f32);
                            ui.set_min_height(width * if slides { 0.40 } else { 1.24 });
                            let edit_id = Id::new(("editor", id, *index));
                            ui.visuals_mut().selection.stroke.color = BLUE;
                            ui.visuals_mut().text_cursor.stroke.color = BLUE;
                            let rich = matches!(d.ext.as_str(), "pptx" | "docx" | "md");
                            let mut layout = |ui: &Ui, text: &str, wrap: f32| {
                                let mut job = egui::text::LayoutJob::default();
                                job.wrap.max_width = wrap;
                                let first = text.find('\n').unwrap_or(text.len());
                                if rich && first > 0 && first < 180 {
                                    let size = if slides { 35. } else { 29. };
                                    job.append(
                                        &text[..first],
                                        0.,
                                        TextFormat {
                                            font_id: font(size * zoom),
                                            color: Color32::from_rgb(18, 56, 78),
                                            line_height: Some(size * 1.55 * zoom),
                                            ..Default::default()
                                        },
                                    );
                                }
                                let start = if job.text.is_empty() { 0 } else { first };
                                let size = if slides { 23. } else { 17. };
                                job.append(
                                    &text[start..],
                                    0.,
                                    TextFormat {
                                        font_id: FontId::proportional(size * zoom),
                                        color: Color32::from_rgb(33, 55, 78),
                                        line_height: Some(1.65 * size * zoom),
                                        ..Default::default()
                                    },
                                );
                                ui.fonts(|f| f.layout_job(job))
                            };
                            let edit = TextEdit::multiline(&mut pages[*index])
                                .id(edit_id)
                                .layouter(&mut layout)
                                .frame(false)
                                .desired_width(f32::INFINITY)
                                .desired_rows(if slides { 7 } else { 24 })
                                .text_color(Color32::from_rgb(26, 48, 72))
                                .font(FontId::proportional(zoom * if slides { 25. } else { 18. }))
                                .hint_text(if slides {
                                    "Tiêu đề và nội dung trang chiếu…"
                                } else {
                                    "Bắt đầu viết…"
                                });
                            let mut out = edit.show(ui);
                            if out.response.changed() {
                                d.dirty = true
                            }
                            if let Some(position) = jump {
                                out.response.request_focus();
                                out.state.cursor.set_char_range(Some(
                                    egui::text::CCursorRange::one(egui::text::CCursor::new(
                                        position,
                                    )),
                                ));
                                out.state.store(ctx, edit_id);
                                let caret = out.galley.pos_from_cursor(
                                    &out.galley.from_ccursor(egui::text::CCursor::new(position)),
                                );
                                ui.scroll_to_rect(
                                    caret.translate(out.galley_pos.to_vec2()),
                                    Some(Align::Center),
                                );
                            }
                        });
                });
            });
        });
    Ok(())
}

// Each field maps to one original Word text node, not to a flattened line.
// This avoids moving content across cells, paragraphs or formatting runs.
fn word_view(ctx: &Context, word: &mut crate::word::WordDoc, id: u64, zoom: f32, dirty: &mut bool) {
    const PER_PAGE: usize = 30;
    CentralPanel::default().show(ctx, |ui| {
        ui.heading("Docs · Chỉnh sửa bảo toàn tệp gốc");
        ui.weak("Tách từng đoạn chữ theo định dạng gốc; giữ nguyên bảng, ảnh, công thức, ngắt phần và các thành phần chưa hỗ trợ. Đây chưa phải chế độ bố cục Word.");
        if let Some(reason) = &word.locked_reason {
            ui.colored_label(Color32::from_rgb(190, 110, 30), reason);
        }
        let mut selected=word.part_index;
        ComboBox::from_id_salt(("word-part", id)).selected_text(&word.parts[selected].title).show_ui(ui, |ui| {
            for (i, part) in word.parts.iter().enumerate() {
                ui.selectable_value(&mut selected, i, &part.title);
            }
        });
        if selected != word.part_index {
            word.part_index=selected;
            word.page=0;
        }
        let part=&mut word.parts[word.part_index];
        let count=part.paragraphs.len();
        let total=count.div_ceil(PER_PAGE).max(1);
        word.page=word.page.min(total-1);
        ui.horizontal(|ui| {
            if ui.add_enabled(word.page>0,Button::new("‹ Trước")).clicked(){word.page-=1;}
            ui.label(format!("Nhóm {}/{} · {} đoạn",word.page+1,total,count));
            if ui.add_enabled(word.page+1<total,Button::new("Sau ›")).clicked(){word.page+=1;}
            let locked=part.paragraphs.iter().filter(|p|!p.editable()).count();
            ui.weak(format!("{locked} đoạn giữ nguyên"));
        });
        ui.separator();
        let start=word.page*PER_PAGE;
        let end=(start+PER_PAGE).min(count);
        let locked=word.locked_reason.is_some();
        ScrollArea::vertical().id_salt(("word-rows",id,word.part_index,word.page)).show(ui, |ui|{
            if count==0{ui.weak("Không có đoạn chỉnh sửa; phần gốc vẫn được giữ nguyên.");}
            for (offset,p) in part.paragraphs[start..end].iter_mut().enumerate(){
                let idx=start+offset;
                ui.push_id((id,word.part_index,idx), |ui|{
                    ui.group(|ui|{
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui|{
                            ui.weak(format!("Đoạn {}",idx+1));
                            if !p.location.is_empty(){ui.label(&p.location);}
                        });
                        if locked || !p.editable(){
                            ui.weak("Chỉ đọc · giữ nguyên cấu trúc");
                            let plain=p.plain();
                            if !plain.is_empty(){ui.label(RichText::new(plain).size(15.0*zoom));}
                        }else{
                            if p.runs.len()>1{ui.label(RichText::new(p.plain()).size(15.0*zoom));ui.weak("Các mảnh chữ/định dạng gốc:");}
                            for (n,run) in p.runs.iter_mut().enumerate(){
                                if ui.add(TextEdit::singleline(&mut run.text).id_salt(("word-run",n)).desired_width(f32::INFINITY).font(FontId::proportional(16.0*zoom))).changed(){*dirty=true;}
                            }
                        }
                    });
                });
            }
        });
    });
}
