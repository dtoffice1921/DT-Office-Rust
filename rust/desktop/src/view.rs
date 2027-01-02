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
    let add = ext != "csv"
        && ui
            .add_enabled(!g.preserves_import(), Button::new("+ Trang tính"))
            .on_disabled_hover_text("XLSX nhập: chưa đổi cấu trúc trang tính để giữ nguyên dữ liệu")
            .clicked();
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
    if g.preserves_import() {
        ui.weak("XLSX nhập · lưu bản sao bảo toàn cấu trúc. Sửa giá trị và công thức thông thường, tính lại trước khi lưu; cấu trúc phức tạp hoặc dữ liệu biểu đồ phụ thuộc vẫn bị chặn.");
    }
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
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new("grid-formula-test"), r.id));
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
        crate::word_fonts::load_pending(ctx);
        word_view(ctx, word, id, zoom, &mut d.dirty);
        return Ok(());
    }
    if let Content::Composer(doc) = &mut d.content {
        composer_view(ctx, doc, id, zoom, &mut d.dirty);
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

// Continuous paragraph text edits map back to independent original text nodes.
// Complex paragraphs remain locked, and original run-level editing is available.
fn word_view(ctx: &Context, word: &mut crate::word::WordDoc, id: u64, zoom: f32, dirty: &mut bool) {
    const PER_PAGE: usize = 30;
    if word
        .table_delete_summary()
        .is_some_and(|(part, table, _, _, _)| {
            part != word.part_index || word.table_view != Some(table) || word.show_paper
        })
        || (word.table_delete_summary().is_some()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)))
    {
        word.cancel_table_delete();
    }
    if word
        .format_target
        .as_ref()
        .is_some_and(|(part, idx, _, grid)| {
            *part != word.part_index
                || (!word.show_paper && *grid != word.table_view.is_some())
                || word.show_runs
                || word.show_sections
                || (!word.show_paper && !*grid && *idx / PER_PAGE != word.page)
        })
    {
        word.format_target = None;
    }
    if word.part_index != 0 || word.table_view.is_some() || word.show_runs || word.show_sections {
        word.clear_body_range();
    }
    if word.body_range.is_some() {
        let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        if escape {
            word.clear_body_range();
        } else {
            let copy = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
            if copy {
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Copy)));
                match word.body_range_text(word.body_range.unwrap()) {
                    Ok(text) => {
                        ctx.copy_text(text);
                        word.tool_notice = "Đã sao chép văn bản thuần của vùng chọn".into();
                    }
                    Err(e) => word.tool_notice = e,
                }
            }
            let mut blocked = false;
            ctx.input_mut(|i| {
                i.events.retain(|e| {
                    let destructive = matches!(
                        e,
                        egui::Event::Text(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Cut
                            | egui::Event::Ime(_)
                    ) || matches!(
                        e,
                        egui::Event::Key {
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
                word.tool_notice = "Bỏ chọn nhiều đoạn trước khi sửa/xóa/dán".into();
            }
        }
    }
    TopBottomPanel::top("word_safe_tools").show(ctx,|ui|{
        ui.horizontal_wrapped(|ui|{
            if ui.add_enabled(word.can_undo(),Button::new("↶ Hoàn tác")).clicked(){*dirty|=word.undo();}
            if ui.add_enabled(word.can_redo(),Button::new("↷ Làm lại")).clicked(){*dirty|=word.redo();}
            let redo=ctx.input_mut(|i|i.consume_key(Modifiers::COMMAND|Modifiers::SHIFT,Key::Z));
            if redo{*dirty|=word.redo();}else if ctx.input_mut(|i|i.consume_key(Modifiers::COMMAND,Key::Z)){*dirty|=word.undo();}
            ui.separator();
            let query=ui.add(TextEdit::singleline(&mut word.query).hint_text("Tìm trong tài liệu").desired_width(150.));
            if query.changed(){word.search_hit=None;word.clear_body_range();}
            if query.has_focus(){word.format_target=None;word.clear_body_range();}
            if ui.button("Tìm tiếp").clicked(){word.format_target=None;word.clear_body_range();word.tool_notice=if word.find_next(){"Đã tìm thấy".into()}else{"Không tìm thấy".into()};}
            if ui.add(TextEdit::singleline(&mut word.replacement).hint_text("Thay bằng").desired_width(130.)).has_focus(){word.format_target=None;word.clear_body_range();}
            if ui.add_enabled(word.locked_reason.is_none()&&!word.query.is_empty(),Button::new("Thay tất cả (an toàn)")).on_hover_text("Chỉ thay trong từng mảnh chữ có thể sửa, không qua cấu trúc/định dạng. Có thể hoàn tác.").clicked(){
                word.format_target=None;word.clear_body_range();
                match word.replace_safe(){Ok(n)=>{*dirty|=n>0;word.tool_notice=format!("Đã thay {n} vị trí trong các mảnh chữ chỉnh sửa được");},Err(e)=>word.tool_notice=e}
            }
        });
        word_multi_tools(ui,word,id,dirty);
        if word.body_range.is_none() {word_format_tools(ui,word,id,dirty);}
        if !word.tool_notice.is_empty(){ui.weak(&word.tool_notice);}
    });
    if std::mem::take(&mut word.reset_focus) {
        ctx.memory_mut(|m| {
            if let Some(focus) = m.focused() {
                m.surrender_focus(focus);
            }
        });
    }
    CentralPanel::default().show(ctx, |ui| {
        ui.heading("Docs · Chỉnh sửa bảo toàn tệp gốc");
        ui.weak("Sửa chữ, Enter/dán nhiều dòng, Shift+Enter ngắt dòng mềm; Backspace đầu đoạn, Delete cuối đoạn ghép hai đoạn đơn giản cùng thuộc tính. Giữ bảng, ảnh, công thức và ngắt phần. Hiển thị style kế thừa và phông trên máy (thay thế nếu thiếu); chưa phải bố cục Word.");
        if word.styles.partial {ui.weak("Có style không xác định hoặc vòng kế thừa; dùng mặc định, không đổi dữ liệu.");}
        if word.styles.loaded {if let Some((found,attempted))=crate::word_fonts::status(ctx){ui.weak(format!("Style kế thừa · phông tìm được trong phiên: {found}/{attempted} biến thể; thay thế khi thiếu."));}}
        if let Some(reason) = &word.locked_reason {ui.colored_label(Color32::from_rgb(190, 110, 30), reason);}
        ui.horizontal_wrapped(|ui|{
            for (i,part) in word.parts.iter().enumerate(){
                if ui.selectable_label(word.part_index==i,&part.title).clicked(){word.range_anchor=None;word.body_range=None;word.part_index=i;word.page=0;word.table_view=None;word.table_page=0;word.show_paper=false;word.format_target=None;}
            }
        });
        let part_index=word.part_index;
        if word.parts[part_index].paragraphs.iter().any(|p|p.embedded) {
            ui.weak("Hộp văn bản và các biến thể Choice/Fallback chỉ đọc, tách khỏi đoạn thân bài và lưới bảng; không phải bố cục Word.");
        }
        let table_count=word.parts[part_index].tables.len();
        ui.horizontal_wrapped(|ui|{
            if ui.selectable_label(word.table_view.is_none()&&!word.show_paper,"Đoạn văn").clicked(){word.table_view=None;word.show_paper=false;word.format_target=None;}
            if part_index==0 {
                let paper=ui.selectable_label(word.show_paper,"Trang giấy (ước lượng)");
                #[cfg(test)]
                ctx.data_mut(|d|d.insert_temp(Id::new(("word-paper-button",id)),paper.rect));
                if paper.clicked(){word.show_paper=true;word.show_sections=false;word.show_runs=false;word.table_view=None;word.paper_group=0;word.format_target=None;}
            }
            if table_count>0 {
                ComboBox::from_id_salt(("word-tables",id,part_index)).selected_text(word.table_view.map(|i|format!("Bảng {}",i+1)).unwrap_or_else(||format!("Bảng ({table_count})"))).show_ui(ui,|ui|{
                    for (i,t) in word.parts[part_index].tables.iter().enumerate().take(1000){
                        let label=if let Some((parent,r,c))=t.parent{format!("Bảng {} · lồng trong bảng {} hàng {} ô {}",i+1,parent+1,r+1,c+1)}else{format!("Bảng {} · {} hàng",i+1,t.rows.len())};
                        if ui.selectable_label(word.table_view==Some(i),label).clicked(){word.range_anchor=None;word.body_range=None;word.table_view=Some(i);word.show_paper=false;word.table_page=0;word.format_target=None;}
                    }
                });
            }
            if !word.parts[part_index].sections.is_empty(){if ui.toggle_value(&mut word.show_sections,"Các phần / khổ giấy").changed(){word.clear_body_range();word.show_paper=false;word.format_target=None;if word.show_sections{word.table_view=None;}}}
            if ui.toggle_value(&mut word.show_runs,"Mảnh chữ gốc").on_hover_text("Sửa riêng từng thẻ chữ khi cần kiểm soát định dạng tại ranh giới.").changed(){word.clear_body_range();word.show_paper=false;word.format_target=None;}

        });
        if word.show_sections {
            if part_index==0 && word.table_view.is_none() && !word.parts[0].sections.is_empty() {
                word_section_tools(ui,word,id,dirty);
                if word.part_index!=part_index{return;}
            }
            let mut jump=None;
            ScrollArea::vertical().id_salt(("section-list",id,part_index)).max_height(160.).show(ui,|ui|{
            for (i,s) in word.parts[part_index].sections.iter().enumerate().take(25) {
                ui.group(|ui|{
                    ui.horizontal_wrapped(|ui|{
                        ui.strong(format!("Phần {}",i+1));
                        if let Some((w,h))=s.size{ui.label(format!("{:.1} × {:.1} cm",w as f32/1440.*2.54,h as f32/1440.*2.54));}
                        if let Some(o)=&s.orientation{ui.label(o);}
                        if let Some(n)=s.end_paragraph{ui.label(format!("Kết thúc đoạn {}",n+1));}
                        if s.first_page{ui.label("Trang đầu khác");}
                        if let Some(n)=s.page_start{ui.label(format!("Số trang bắt đầu: {n}"));}
                        if let Some(t)=&s.break_type{ui.label(format!("Ngắt: {t}"));}
                    });
                    let margins=s.margins.iter().map(|v|v.map(|n|format!("{:.2}",n as f32/1440.*2.54)).unwrap_or_else(||"—".into())).collect::<Vec<_>>().join(" / ");
                    ui.weak(format!("Lề trên/phải/dưới/trái (cm): {margins}"));
                    // Omitted references inherit the nearest explicit part of
                    // the same kind/variant. Never invent a part when none exists.
                    for kind in ["headerReference","footerReference"]{
                        for variant in ["default","first","even"]{
                            if let Some((source,(_,_,rid)))=word.parts[part_index].sections[..=i].iter().enumerate().rev().find_map(|(n,sec)|sec.references.iter().find(|(k,v,_)|k==kind&&v==variant).map(|r|(n,r))){
                                let mut label=format!("{} · {}",if kind=="headerReference"{"Đầu trang"}else{"Chân trang"},variant);
                                if source!=i{label.push_str(&format!(" · liên kết phần {}",source+1));}
                                if let Some(target)=word.section_part(kind,rid){if ui.button(label).clicked(){jump=Some(target);}}
                                else{ui.weak(format!("{label} · không xác định phần"));}
                            }
                        }
                    }
                });
            }
            if word.parts[part_index].sections.len()>25{ui.weak("Chỉ hiển thị 25 phần đầu; tất cả phần vẫn được giữ nguyên.");}
            });
            if let Some(target)=jump{word.cancel_table_delete();word.part_index=target;word.page=0;word.table_view=None;word.show_sections=false;word.format_target=None;return;}
        }
        if word.table_delete_summary().is_some_and(|(part, table, _, _, _)| part != word.part_index || word.table_view != Some(table) || word.show_paper) {
            word.cancel_table_delete();
        }
        if word.show_paper && part_index==0 {
            word_paper_view(ui,word,id,zoom,dirty);
            return;
        }
        if let Some(t)=word.table_view.filter(|t|*t<table_count) {
            word_table_view(ui,word,id,part_index,t,zoom,dirty);
            return;
        }
        let count=word.parts[part_index].paragraphs.len();
        let total=count.div_ceil(PER_PAGE).max(1);
        word.page=word.page.min(total-1);
        ui.horizontal(|ui|{
            if ui.add_enabled(word.page>0,Button::new("‹ Trước")).clicked(){word.page-=1;word.format_target=None;}
            ui.label(format!("Nhóm {}/{} · {} đoạn",word.page+1,total,count));
            if ui.add_enabled(word.page+1<total,Button::new("Sau ›")).clicked(){word.page+=1;word.format_target=None;}
            let locked=word.parts[part_index].paragraphs.iter().filter(|p|!p.editable()).count();
            ui.weak(format!("{locked} đoạn giữ nguyên"));
        });
        ui.separator();
        let start=word.page*PER_PAGE;let end=(start+PER_PAGE).min(count);
        let locked=word.locked_reason.is_some();
        ScrollArea::vertical().id_salt(("word-rows",id,part_index,word.page)).show(ui,|ui|{
            if count==0{ui.weak("Không có đoạn chỉnh sửa; phần gốc vẫn được giữ nguyên.");}
            for idx in start..end{
                let p=&word.parts[part_index].paragraphs[idx];
                let location=p.location.clone();let plain=p.plain();let editable=p.editable();let hits=word.search_hit==Some((part_index,idx));
                let runs=p.runs.len();let has_equation=p.has_equation;let has_picture=p.has_picture;let has_page_break=p.has_page_break;
                ui.push_id((id,part_index,idx),|ui|{
                    ui.group(|ui|{
                        ui.set_width(ui.available_width());ui.horizontal_wrapped(|ui|{
                            if hits{let label=ui.colored_label(BLUE,format!("Tìm thấy · Đoạn {}",idx+1));if std::mem::take(&mut word.reveal_search){label.scroll_to_me(Some(egui::Align::Center));}}else{ui.weak(format!("Đoạn {}",idx+1));}
                            if !location.is_empty(){ui.label(&location);}
                        });
                        if word_empty_button(ui,word,id,part_index,idx,false) {
                            // Explicit action; keep the original empty XML until clicked.
                        } else if locked||!editable||(word.body_range.is_some()&&!word.parts[part_index].paragraphs[idx].continuous_editable()){
                            ui.weak("Chỉ đọc · giữ nguyên cấu trúc");if !plain.is_empty()||has_picture||has_equation{imported_readonly_label(ui,word,part_index,&word.parts[part_index].paragraphs[idx],None,zoom);}
                            if has_page_break{ui.label("Ngắt trang thủ công · giữ nguyên");}

                        }else if !word.show_runs&&word.parts[part_index].paragraphs[idx].continuous_editable(){
                            word_paragraph_editor(ui,word,id,part_index,idx,zoom,false,dirty);
                        }else{
                            if runs>1{ui.label(RichText::new(plain).size(15.*zoom));ui.weak("Các mảnh chữ/định dạng gốc:");}
                            for n in 0..runs{
                                if word.parts[part_index].paragraphs[idx].runs[n].soft_break {ui.weak("↵ Ngắt dòng mềm");continue;}
                                let mut text=word.parts[part_index].paragraphs[idx].runs[n].text.clone();
                                if ui.add(TextEdit::singleline(&mut text).id_salt(("word-run",n)).desired_width(f32::INFINITY).font(FontId::proportional(16.*zoom))).changed(){
                                    match word.edit_run(part_index,idx,n,text){Ok(changed)=>*dirty|=changed,Err(e)=>word.tool_notice=e}
                                }
                            }
                        }
                    });
                });
            }
        });
    });
    if let Some((part, idx, grid)) = word.pending_empty.take() {
        if word.pending_join.is_some()
            || word.pending_split.is_some()
            || word.pending_break_delete.is_some()
        {
            word.tool_notice = "Hoàn thành thao tác đoạn hiện tại trước khi mở đoạn trống".into();
        } else {
            match word.prepare_empty_paragraph(part, idx) {
                Ok(changed) => {
                    *dirty |= changed;
                    word.tool_notice.clear();
                    // No paragraph index changes: focus the exact newly editable node.
                    word.reset_focus = false;
                    word.show_runs = false;
                    let target = Id::new(("word-paragraph", id, part, idx, grid));
                    let mut state = TextEdit::load_state(ctx, target).unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(0),
                        )));
                    state.store(ctx, target);
                    ctx.memory_mut(|m| m.request_focus(target));
                    word.reveal_split_focus = Some((part, idx, grid));
                    word.format_target = Some((part, idx, 0..0, grid));
                }
                Err(e) => word.tool_notice = e,
            }
        }
        ctx.request_repaint();
    }
    // Structural edits are deferred until all editors (including table grid
    // cells) have been rendered, so no iteration uses shifted indices.
    if let Some((part, first, from, grid)) = word.pending_join.take() {
        word.clear_body_range();
        let old_widget = Id::new(("word-paragraph", id, part, from, grid));
        match word.join_paragraphs(part, first) {
            Ok(caret) => {
                *dirty = true;
                word.tool_notice.clear();
                if !grid {
                    word.page = first / PER_PAGE;
                }
                let target = Id::new(("word-paragraph", id, part, first, grid));
                let mut state = TextEdit::load_state(ctx, target).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(caret),
                    )));
                state.store(ctx, target);
                ctx.memory_mut(|m| {
                    m.surrender_focus(old_widget);
                    m.request_focus(target);
                });
                word.reveal_split_focus = Some((part, first, grid));
                word.format_target = Some((part, first, caret..caret, grid));
            }
            Err(e) => word.tool_notice = e,
        }
        ctx.request_repaint();
    }
    if let Some((part, idx, position, grid)) = word.pending_break_delete.take() {
        word.clear_body_range();
        match word.remove_soft_break(part, idx, position) {
            Ok(caret) => {
                *dirty = true;
                word.tool_notice.clear();
                let widget = Id::new(("word-paragraph", id, part, idx, grid));
                let mut state = TextEdit::load_state(ctx, widget).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(caret),
                    )));
                state.store(ctx, widget);
                ctx.memory_mut(|m| m.request_focus(widget));
                word.reveal_split_focus = Some((part, idx, grid));
                word.format_target = Some((part, idx, caret..caret, grid));
            }
            Err(e) => word.tool_notice = e,
        }
        ctx.request_repaint();
    }
    if let Some((part, idx, range, grid, insert, soft)) = word.pending_split.take() {
        word.clear_body_range();
        let caret = insert
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .chars()
            .count();
        let old_widget = Id::new(("word-paragraph", id, part, idx, grid));
        let caret = if soft { range.start + 1 } else { caret };
        let result = if soft {
            word.insert_soft_break(part, idx, range.clone())
        } else {
            word.split_paragraph(part, idx, range.clone(), &insert)
        };
        match result {
            Ok(extra) => {
                *dirty = true;
                word.tool_notice.clear();
                let next = idx + extra;
                if !grid {
                    word.page = next / PER_PAGE;
                }
                let next_widget = Id::new(("word-paragraph", id, part, next, grid));
                let mut state = TextEdit::load_state(ctx, next_widget).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(caret),
                    )));
                state.store(ctx, next_widget);
                ctx.memory_mut(|m| {
                    m.surrender_focus(old_widget);
                    m.request_focus(next_widget);
                });
                word.reveal_split_focus = Some((part, next, grid));
                word.format_target = Some((part, next, caret..caret, grid));
            }
            Err(e) => {
                word.tool_notice = e;
                let mut state = TextEdit::load_state(ctx, old_widget).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(range.start),
                        egui::text::CCursor::new(range.end),
                    )));
                state.store(ctx, old_widget);
            }
        }
        ctx.request_repaint();
    }
}
// Section geometry is an explicit operation, not a change from previewing.
fn word_section_tools(ui: &mut Ui, word: &mut crate::word::WordDoc, id: u64, dirty: &mut bool) {
    use crate::word::{SectionEdit, SectionLayout};
    let ctx = ui.ctx().clone();
    let selection_id = Id::new(("word-section-edit-selection", id));
    let count = word.parts[0].sections.len().min(25);
    let mut selected = ctx
        .data(|d| d.get_temp::<usize>(selection_id))
        .unwrap_or(0)
        .min(count - 1);
    ui.horizontal_wrapped(|ui| {
        ui.label("Chỉnh bố cục phần:");
        ComboBox::from_id_salt(("word-section-edit-select", id))
            .selected_text(format!("Phần {}", selected + 1))
            .show_ui(ui, |ui| {
                for i in 0..count {
                    ui.selectable_value(&mut selected, i, format!("Phần {}", i + 1));
                }
            });
    });
    ctx.data_mut(|d| d.insert_temp(selection_id, selected));
    let section = word.parts[0].sections[selected].clone();
    let draft_id = Id::new(("word-section-edit-draft", id, selected));
    let (old, mut margins, mut start) = ctx
        .data(|d| d.get_temp::<(SectionLayout, [f32; 4], u32)>(draft_id))
        .filter(|(old, _, _)| *old == section)
        .unwrap_or_else(|| {
            (
                section.clone(),
                section
                    .margins
                    .map(|m| m.unwrap_or(1440) as f32 * 2.54 / 1440.),
                section.page_start.unwrap_or(1).clamp(1, 99999),
            )
        });
    let unlocked = word.locked_reason.is_none();
    let mut op = None;
    ui.add_enabled_ui(unlocked, |ui| {
        ui.horizontal_wrapped(|ui| {
            let landscape = section.orientation.as_deref() == Some("landscape")
                || section.size.is_some_and(|(w, h)| w > h);
            for (label, _key, w, h) in [
                ("A3", "a3", 16838, 23811),
                ("A4", "a4", 11906, 16838),
                ("A5", "a5", 8391, 11906),
                ("Letter", "letter", 12240, 15840),
                ("Legal", "legal", 12240, 20160),
            ] {
                let button = ui.add_enabled(section.size.is_some(), Button::new(label));
                #[cfg(test)]
                ctx.data_mut(|d| {
                    d.insert_temp(Id::new(("word-section-action", id, _key)), button.rect)
                });
                if button.clicked() {
                    let (width, height) = if landscape { (h, w) } else { (w, h) };
                    op = Some(SectionEdit::Paper {
                        width,
                        height,
                        landscape,
                    });
                }
            }
            for (label, _key, landscape) in
                [("Dọc", "portrait", false), ("Ngang", "landscape", true)]
            {
                let button = ui.add_enabled(section.size.is_some(), Button::new(label));
                #[cfg(test)]
                ctx.data_mut(|d| {
                    d.insert_temp(Id::new(("word-section-action", id, _key)), button.rect)
                });
                if button.clicked() {
                    if let Some((w, h)) = section.size {
                        let (width, height) = if landscape {
                            (w.max(h), w.min(h))
                        } else {
                            (w.min(h), w.max(h))
                        };
                        op = Some(SectionEdit::Paper {
                            width,
                            height,
                            landscape,
                        });
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Lề (cm)");
            for (n, m) in ["Trên", "Phải", "Dưới", "Trái"]
                .into_iter()
                .zip(&mut margins)
            {
                ui.label(n);
                ui.add(
                    DragValue::new(m)
                        .speed(0.05)
                        .range(0.0..=55.0)
                        .fixed_decimals(2),
                );
            }
            let button = ui.add_enabled(
                section.margins.iter().all(Option::is_some),
                Button::new("Áp dụng lề"),
            );
            #[cfg(test)]
            ctx.data_mut(|d| {
                d.insert_temp(Id::new(("word-section-action", id, "margins")), button.rect)
            });
            if button.clicked() {
                op = Some(SectionEdit::Margins(
                    margins.map(|v| (v * 1440. / 2.54).round() as i32),
                ));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Số trang");
            ui.add(DragValue::new(&mut start).range(1..=99999));
            let button = ui.button("Bắt đầu tại số này");
            #[cfg(test)]
            ctx.data_mut(|d| {
                d.insert_temp(Id::new(("word-section-action", id, "start")), button.rect)
            });
            if button.clicked() {
                op = Some(SectionEdit::PageStart(Some(start)));
            }
            let button = ui.add_enabled(
                section.page_start.is_some(),
                Button::new("Tiếp tục phần trước"),
            );
            #[cfg(test)]
            ctx.data_mut(|d| {
                d.insert_temp(
                    Id::new(("word-section-action", id, "continue")),
                    button.rect,
                )
            });
            if button.clicked() {
                op = Some(SectionEdit::PageStart(None));
            }
            let mut first = section.first_page;
            let title = ui.checkbox(&mut first, "Trang đầu khác");
            #[cfg(test)]
            ctx.data_mut(|d| {
                d.insert_temp(Id::new(("word-section-action", id, "title")), title.rect)
            });
            if title.changed() {
                op = Some(SectionEdit::TitlePage(first));
            }
        });
    });
    ctx.data_mut(|d| d.insert_temp(draft_id, (old, margins, start)));
    if let Some(op) = op {
        match word.edit_section(selected, op) {
            Ok(changed) => {
                *dirty |= changed;
                word.tool_notice = if changed {
                    format!(
                        "Đã chỉnh phần {} · dữ liệu gốc đầu/chân và phần khác giữ nguyên",
                        selected + 1
                    )
                } else {
                    "Không có thay đổi".into()
                };
            }
            Err(e) => word.tool_notice = e,
        }
    }
    word_section_hf_tools(ui, word, id, selected, dirty);
    ui.weak("Chỉ sửa section đã chọn. Không tạo/xóa section. Đầu/chân liên kết còn ảnh hưởng các phần sau dùng chung.");
}

fn word_section_hf_tools(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    id: u64,
    section: usize,
    dirty: &mut bool,
) {
    use crate::word::{SectionHfKind as K, SectionHfVariant as V};
    let ctx = ui.ctx().clone();
    let pick = Id::new(("word-hf-pick", id));
    let (mut kind, mut variant) = ctx
        .data(|d| d.get_temp::<(K, V)>(pick))
        .unwrap_or((K::Header, V::Default));
    let klabel = |k| {
        if k == K::Header {
            "Đầu trang"
        } else {
            "Chân trang"
        }
    };
    let vlabel = |v| match v {
        V::Default => "Thường",
        V::First => "Trang đầu",
        V::Even => "Trang chẵn (nếu bật)",
    };
    ui.horizontal_wrapped(|ui| {
        ComboBox::from_id_salt(("word-hf-kind", id))
            .selected_text(klabel(kind))
            .show_ui(ui, |ui| {
                for k in [K::Header, K::Footer] {
                    ui.selectable_value(&mut kind, k, klabel(k));
                }
            });
        ComboBox::from_id_salt(("word-hf-variant", id))
            .selected_text(vlabel(variant))
            .show_ui(ui, |ui| {
                for v in [V::Default, V::First, V::Even] {
                    ui.selectable_value(&mut variant, v, vlabel(v));
                }
            });
    });
    ctx.data_mut(|d| d.insert_temp(pick, (kind, variant)));
    let source = word.section_hf_source(section, kind, variant);
    let previous = section
        .checked_sub(1)
        .and_then(|i| word.section_hf_source(i, kind, variant));
    let explicit = word.parts[0].sections[section]
        .references
        .iter()
        .any(|(k, v, _)| k == kind.reference() && v == variant.key());
    let unlocked = word.locked_reason.is_none();
    let mut op = None;
    let mut jump = None;
    ui.horizontal_wrapped(|ui| {
        if let Some((i, p)) = source {
            ui.label(if i == section {
                "Riêng phần này".into()
            } else {
                format!("Liên kết phần {}", i + 1)
            });
            let edit = ui.button("Chỉnh nội dung");
            #[cfg(test)]
            ctx.data_mut(|d| d.insert_temp(Id::new(("word-hf-action", id, "edit")), edit.rect));
            if edit.clicked() {
                jump = Some(p);
            }
        } else if explicit {
            ui.weak("Liên kết không xác định");
        } else {
            ui.weak("Chưa có nội dung loại này");
        }
        if !explicit {
            let text = if source.is_some() {
                "Tách riêng (sao chép)"
            } else {
                "Tạo riêng trống"
            };
            let btn = ui.add_enabled(unlocked, Button::new(text));
            #[cfg(test)]
            ctx.data_mut(|d| d.insert_temp(Id::new(("word-hf-action", id, "separate")), btn.rect));
            if btn.clicked() {
                op = Some(false);
            }
        }
    });
    // Confirmation is scoped to the exact current and preceding reference
    // selections; no automatic removal of an independent story.
    if explicit && source.is_some() && previous.is_some() {
        let check_id = Id::new((
            "word-hf-confirm",
            id,
            section,
            kind.reference(),
            variant.key(),
        ));
        let current = (source, previous);
        let mut confirmed = ctx
            .data(|d| {
                d.get_temp::<((Option<(usize, usize)>, Option<(usize, usize)>), bool)>(check_id)
            })
            .filter(|(old, _)| *old == current)
            .is_some_and(|(_, v)| v);
        ui.horizontal_wrapped(|ui| {
            let _checkbox = ui.add_enabled(
                unlocked,
                Checkbox::new(
                    &mut confirmed,
                    "Dùng nội dung phần trước; giữ phần cũ trong tệp",
                ),
            );
            #[cfg(test)]
            ctx.data_mut(|d| {
                d.insert_temp(Id::new(("word-hf-action", id, "confirm")), _checkbox.rect)
            });
            let btn = ui.add_enabled(unlocked && confirmed, Button::new("Liên kết phần trước"));
            #[cfg(test)]
            ctx.data_mut(|d| d.insert_temp(Id::new(("word-hf-action", id, "link")), btn.rect));
            if btn.clicked() {
                op = Some(true);
                confirmed = false;
            }
        });
        ctx.data_mut(|d| d.insert_temp(check_id, (current, confirmed)));
    }
    if variant == V::First && !word.parts[0].sections[section].first_page {
        ui.weak("Bật Trang đầu khác để sử dụng phần này.");
    }
    if variant == V::Even {
        ui.weak("Chưa chỉnh thiết lập chẵn/lẻ toàn tệp; xem trước chẵn/lẻ chưa chính xác.");
    }
    if let Some(link) = op {
        let result = if link {
            word.link_section_hf(section, kind, variant, true)
        } else {
            word.separate_section_hf(section, kind, variant)
        };
        match result {
            Ok(changed) => {
                *dirty |= changed;
                word.tool_notice = if changed {
                    if link {
                        "Đã liên kết; phần cũ vẫn còn trong tệp".into()
                    } else {
                        "Đã tạo đầu/chân trang riêng".into()
                    }
                } else {
                    "Không có thay đổi".into()
                };
            }
            Err(e) => word.tool_notice = e,
        }
    }
    if let Some(p) = jump {
        word.cancel_table_delete();
        word.part_index = p;
        word.page = 0;
        word.table_view = None;
        word.show_sections = false;
        word.format_target = None;
    }
}

// Approximate page surface: uses physical section dimensions, flow order,
// direct paragraph styles and a normalized table grid. No writeback of
// estimated pages; the original XML remains the only save representation.
// Shared direct-run layout used by the measured paper plan and its fragment
// editors. This is a font-metric preview, not a Word style engine.
fn imported_run_job(
    ui: &Ui,
    p: &crate::word::Paragraph,
    styles: &crate::word::StyleSheet,
    values: Option<&[String]>,
    range: Option<std::ops::Range<usize>>,
    highlight: Option<std::ops::Range<usize>>,
    width: f32,
    zoom: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width.max(32.);
    let para = styles.paragraph(p);
    job.justify = para.alignment == Some(crate::composer::Align::Justify);
    let mut offset = 0usize;
    let spacing = para.spacing.as_ref();
    for (i, r) in p.runs.iter().enumerate() {
        let s = values.map_or(r.text.as_str(), |v| v[i].as_str());
        let n = s.chars().count();
        let start = range
            .as_ref()
            .map_or(0, |r| r.start.saturating_sub(offset).min(n));
        let end = range
            .as_ref()
            .map_or(n, |r| r.end.saturating_sub(offset).min(n));
        if start < end {
            let st = styles.run(&para, r);
            let size = st.half_points.map_or(16., |v| v as f32 * 2. / 3.) * zoom;
            let color = st
                .color
                .map_or(Color32::BLACK, |[r, g, b]| Color32::from_rgb(r, g, b));
            let (font_id, italic) = crate::word_fonts::font(ui, &st, size);
            let mut fmt = TextFormat {
                line_height: spacing
                    .and_then(|s| s.preview_height(ui.fonts(|f| f.row_height(&font_id)), zoom)),
                font_id,
                color,
                italics: italic,
                underline: if st.underline {
                    Stroke::new(1_f32, color)
                } else {
                    Stroke::NONE
                },
                ..Default::default()
            };
            let chars = s.chars().collect::<Vec<_>>();
            if let Some(h) = highlight.as_ref() {
                let lo = h.start.saturating_sub(offset).clamp(start, end);
                let hi = h.end.saturating_sub(offset).clamp(start, end);
                if lo < hi {
                    job.append(
                        &chars[start..lo].iter().collect::<String>(),
                        0.,
                        fmt.clone(),
                    );
                    fmt.background = Color32::from_rgb(172, 205, 255);
                    job.append(&chars[lo..hi].iter().collect::<String>(), 0., fmt.clone());
                    fmt.background = Color32::TRANSPARENT;
                    job.append(&chars[hi..end].iter().collect::<String>(), 0., fmt);
                } else {
                    job.append(&chars[start..end].iter().collect::<String>(), 0., fmt);
                }
            } else {
                job.append(&chars[start..end].iter().collect::<String>(), 0., fmt);
            }
        }
        offset += n;
    }
    job
}
fn imported_gap(p: &crate::word::EffectiveParagraph, first: bool) -> u32 {
    if p.contextual {
        return 0;
    }
    p.spacing
        .as_ref()
        .and_then(|s| if first { s.before() } else { s.after() })
        .unwrap_or(0)
        .min(1440) as u32
}
enum ImportedObject<'a> {
    Picture(&'a crate::word::PictureSlot),
    Equation(&'a crate::word::EquationSlot),
}
impl ImportedObject<'_> {
    fn order(&self) -> (usize, usize) {
        match self {
            Self::Picture(s) => (s.before_run, s.source_order),
            Self::Equation(s) => (s.before_run, s.source_order),
        }
    }
}
fn imported_objects(p: &crate::word::Paragraph) -> Vec<ImportedObject<'_>> {
    let mut objects = p
        .picture_slots
        .iter()
        .map(ImportedObject::Picture)
        .chain(p.equation_slots.iter().map(ImportedObject::Equation))
        .collect::<Vec<_>>();
    objects.sort_by_key(ImportedObject::order);
    objects
}
fn imported_math_size(p: &crate::word::Paragraph, styles: &crate::word::StyleSheet) -> f32 {
    let effective = styles.paragraph(p);
    let size = p
        .runs
        .iter()
        .filter_map(|r| styles.run(&effective, r).half_points)
        .max()
        .or_else(|| styles.paragraph_font_size(&effective))
        .unwrap_or(24);
    (size as f32 * 2. / 3.).clamp(6., 96.)
}
fn imported_eq_block_height(
    ui: &Ui,
    p: &crate::word::Paragraph,
    styles: &crate::word::StyleSheet,
    width: u32,
) -> Option<crate::word_layout::MeasuredParagraph> {
    use crate::word_layout::{MeasuredLine, MeasuredParagraph};
    if p.embedded || !p.has_equation || p.has_page_break {
        return None;
    }
    let plain = p.plain();
    if plain.len() > 256 * 1024 {
        return None;
    }
    let width_pt = (width as f32 / 15.).max(32.);
    let size = imported_math_size(p, styles);
    let offsets = std::iter::once(0)
        .chain(p.runs.iter().scan(0usize, |n, r| {
            *n += r.text.chars().count();
            Some(*n)
        }))
        .collect::<Vec<_>>();
    let spacing = ui.spacing().item_spacing.y.max(0.);
    let text_height = |start, end| {
        if start == end {
            return 0.;
        }
        let job = imported_run_job(ui, p, styles, None, Some(start..end), None, width_pt, 1.);
        if job.text.is_empty() {
            return 0.;
        }
        ui.fonts(|f| f.layout_job(job)).size().y + spacing
    };
    let mut height = 0.;
    let mut start = 0;
    for object in imported_objects(p) {
        let end = offsets[object.order().0.min(p.runs.len())];
        height += text_height(start, end);
        start = end;
        height += match object {
            ImportedObject::Picture(s) => s.picture.as_ref().map_or(24., |im| {
                let (w, h) = im.fitted(width);
                h as f32 / 15. + if w < im.width_twips { 24. } else { 0. }
            }),
            ImportedObject::Equation(s) => s.nodes.as_ref().map_or(24., |nodes| {
                let (d, fit) = crate::equation::measure_fitted(ui, nodes, size, width_pt);
                d.y + if fit { 24. } else { 0. }
            }),
        } + spacing;
    }
    height += text_height(start, offsets[p.runs.len()]);
    if p.equation_other || (p.has_equation && p.equation_slots.is_empty()) {
        height += 24. + spacing;
    }
    if p.picture_other || (p.has_picture && p.picture_slots.is_empty()) {
        height += 24. + spacing;
    }
    if !height.is_finite() || height > 1_000_000. {
        return None;
    }
    let para = styles.paragraph(p);
    Some(MeasuredParagraph {
        lines: vec![MeasuredLine {
            end: plain.chars().count(),
            height: (height * 15.).ceil().max(1.) as u32,
        }],
        before: imported_gap(&para, true),
        after: imported_gap(&para, false),
        padding: 90,
    })
}
fn imported_measure(
    ui: &Ui,
    p: &crate::word::Paragraph,
    styles: &crate::word::StyleSheet,
    width: u32,
) -> Option<crate::word_layout::MeasuredParagraph> {
    use crate::word_layout::{MeasuredLine, MeasuredParagraph};
    use unicode_segmentation::UnicodeSegmentation;
    if p.has_equation {
        return imported_eq_block_height(ui, p, styles, width);
    }
    if !p.continuous_editable()
        || p.has_picture
        || p.has_equation
        || p.has_page_break
        || p.runs.iter().any(|r| r.soft_break)
    {
        return None;
    }
    let text = p.plain();
    if text.is_empty() || text.len() > 256 * 1024 || text.contains(['\n', '\r']) {
        return None;
    }
    // Measure in canonical physical units, independent of the UI zoom.
    // TextEdit's 4pt left/right margins match the actual fragment editor.
    let job = imported_run_job(
        ui,
        p,
        styles,
        None,
        None,
        None,
        (width as f32 / 15. - 8.).max(32.),
        1.,
    );
    let galley = ui.fonts(|f| f.layout_job(job));
    if galley.rows.len() > 20000 {
        return None;
    }
    let mut graphemes = text.graphemes(true);
    let mut boundary = 0usize;
    let mut end = 0usize;
    let mut height = 0f32;
    let mut prior = 0f32;
    let mut lines = Vec::new();
    for row in &galley.rows {
        end += row.char_count_including_newline();
        height += (row.max_y() - prior).max(row.rect.height()).max(1.);
        prior = row.max_y();
        while boundary < end {
            boundary += graphemes.next()?.chars().count();
        }
        if boundary == end {
            if lines.last().is_some_and(|l: &MeasuredLine| l.end == end) {
                return None;
            }
            lines.push(MeasuredLine {
                end,
                height: (height * 15.).ceil() as u32,
            });
            height = 0.;
        }
    }
    if end != text.chars().count() || lines.is_empty() {
        return None;
    }
    let para = styles.paragraph(p);
    Some(MeasuredParagraph {
        lines,
        before: imported_gap(&para, true),
        after: imported_gap(&para, false),
        padding: 90,
    })
}
fn char_slice(s: &str, r: std::ops::Range<usize>) -> String {
    s.chars()
        .skip(r.start)
        .take(r.end.saturating_sub(r.start))
        .collect()
}
// Compute one exact replacement inside the visible fragment, even when
// identical text repeats on both sides of a page boundary.
fn fragment_difference(
    old: &str,
    new: &str,
    selected: Option<std::ops::Range<usize>>,
    caret: Option<usize>,
) -> std::ops::Range<usize> {
    let a = old.chars().collect::<Vec<_>>();
    let b = new.chars().collect::<Vec<_>>();
    let selected = selected.map(|r| {
        if r.is_empty() && a.len() > b.len() {
            let n = a.len() - b.len();
            if caret.is_some() && caret == r.start.checked_sub(n) {
                return r.start.saturating_sub(n)..r.start;
            }
            if caret == Some(r.start) {
                return r.start..r.start.saturating_add(n);
            }
        }
        r
    });
    if let Some(r) = selected.filter(|r| {
        r.start <= r.end
            && r.end <= a.len()
            && b.len() >= r.start + a.len() - r.end
            && a[..r.start] == b[..r.start]
            && a[r.end..] == b[b.len() - (a.len() - r.end)..]
    }) {
        return r;
    }
    let prefix = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    prefix..a.len() - suffix
}
struct ImportedFragmentEdit {
    paragraph: usize,
    expected: String,
    text: String,
    range: std::ops::Range<usize>,
    caret: usize,
}
fn word_fragment_editor(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    id: u64,
    idx: usize,
    start: usize,
    end: usize,
    zoom: f32,
    focus: Option<(usize, usize)>,
    pending: &mut Option<ImportedFragmentEdit>,
) {
    let p = &word.parts[0].paragraphs[idx];
    let styles = &word.styles;
    let para = styles.paragraph(p);
    let full = p.plain();
    let len = full.chars().count();
    if start >= end || end > len {
        ui.weak("Bố cục đang cập nhật");
        return;
    }
    let original = char_slice(&full, start..end);
    let left = char_slice(&full, 0..start);
    let right = char_slice(&full, end..len);
    let align = match para.alignment {
        Some(crate::composer::Align::Center) => egui::Align::Center,
        Some(crate::composer::Align::Right) => egui::Align::Max,
        _ => egui::Align::Min,
    };
    let before = if start == 0 {
        imported_gap(&para, true) as f32 * zoom / 15.
    } else {
        0.
    };
    let after = if end == len {
        imported_gap(&para, false) as f32 * zoom / 15.
    } else {
        0.
    };
    ui.add_space(before);
    let width = ui.available_width().max(40.);
    let widget = Id::new(("word-fragment", id, idx, start));
    let highlight = word.body_range.and_then(|r| {
        if (r.start.0..=r.end.0).contains(&idx) {
            Some(
                (if idx == r.start.0 { r.start.1 } else { 0 })..(if idx == r.end.0 {
                    r.end.1
                } else {
                    len
                }),
            )
        } else {
            None
        }
    });
    if word.body_range.is_some() || word.locked_reason.is_some() {
        let mut job = imported_run_job(
            ui,
            p,
            styles,
            None,
            Some(start..end),
            highlight,
            width - 8.,
            zoom,
        );
        job.halign = align;
        ui.label(job);
        ui.add_space(after);
        return;
    }
    let mut reveal = false;
    if let Some((i, caret)) =
        focus.filter(|(i, c)| *i == idx && start <= *c && (*c < end || end == len && *c == end))
    {
        let _ = i;
        let mut state = TextEdit::load_state(ui.ctx(), widget).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(caret - start),
            )));
        state.store(ui.ctx(), widget);
        ui.memory_mut(|m| m.request_focus(widget));
        ui.ctx().data_mut(|d| {
            d.remove::<(usize, usize)>(Id::new(("word-fragment-focus", id)));
        });
        reveal = true;
    }
    let previous = TextEdit::load_state(ui.ctx(), widget).and_then(|s| s.cursor.char_range());
    let selection = if ui.memory(|m| m.has_focus(widget)) {
        previous
            .map(|r| r.primary.index.min(r.secondary.index)..r.primary.index.max(r.secondary.index))
    } else {
        None
    };
    // Backspace/Delete at a page seam remove one full grapheme of the same
    // paragraph, not an artificial page-break character.
    let seam_key = ui.input(|i| {
        let mut keys = i
            .events
            .iter()
            .filter(|e| matches!(e, egui::Event::Key { pressed: true, .. }));
        keys.next().is_some()
            && keys.next().is_none()
            && !i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Text(_)
                        | egui::Event::Paste(_)
                        | egui::Event::Ime(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::Cut
                )
            })
    });
    if let Some(r) = selection.as_ref().filter(|r| r.is_empty() && seam_key) {
        use unicode_segmentation::UnicodeSegmentation;
        let boundary = if r.start == 0
            && start > 0
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace))
        {
            let n = left
                .graphemes(true)
                .next_back()
                .map(|g| g.chars().count())
                .unwrap_or(0);
            Some(start - n..start)
        } else if r.start == end - start
            && end < len
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
        {
            let n = right
                .graphemes(true)
                .next()
                .map(|g| g.chars().count())
                .unwrap_or(0);
            Some(end..end + n)
        } else {
            None
        };
        if let Some(range) = boundary.filter(|r| !r.is_empty()) {
            let text = char_slice(&full, 0..range.start) + &char_slice(&full, range.end..len);
            *pending = Some(ImportedFragmentEdit {
                paragraph: idx,
                expected: full.clone(),
                text,
                caret: range.start,
                range,
            });
        } else {
            let next = if r.start == 0
                && start > 0
                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft))
            {
                Some(
                    start
                        - left
                            .graphemes(true)
                            .next_back()
                            .map(|g| g.chars().count())
                            .unwrap_or(0),
                )
            } else if r.start == end - start
                && end < len
                && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight))
            {
                Some(
                    end + right
                        .graphemes(true)
                        .next()
                        .map(|g| g.chars().count())
                        .unwrap_or(0),
                )
            } else {
                None
            };
            if let Some(next) = next {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(Id::new(("word-fragment-focus", id)), (idx, next)));
                ui.ctx().request_repaint();
            }
        }
    }
    let mut text = original.clone();
    let mut layouter = |ui: &Ui, value: &str, w: f32| {
        let job = if value == original {
            imported_run_job(ui, p, styles, None, Some(start..end), None, w, zoom)
        } else {
            let new_full = format!("{left}{value}{right}");
            let local = fragment_difference(&original, value, selection.clone(), None);
            let range = start + local.start..start + local.end;
            if let Ok(values) = p.proposed_texts(&new_full, Some(range), None) {
                imported_run_job(
                    ui,
                    p,
                    styles,
                    Some(&values),
                    Some(start..start + value.chars().count()),
                    None,
                    w,
                    zoom,
                )
            } else {
                egui::text::LayoutJob::simple(
                    value.into(),
                    FontId::proportional(16. * zoom),
                    Color32::BLACK,
                    w,
                )
            }
        };
        ui.fonts(|f| f.layout_job(job))
    };
    let response = ui
        .scope(|ui| {
            ui.visuals_mut().extreme_bg_color = Color32::WHITE;
            TextEdit::multiline(&mut text)
                .id(widget)
                .desired_rows(1)
                .desired_width(width)
                .margin(Margin::symmetric(
                    (4. * zoom).round() as i8,
                    (2. * zoom).round() as i8,
                ))
                .horizontal_align(align)
                .font(FontId::proportional(16. * zoom))
                .text_color(Color32::BLACK)
                .layouter(&mut layouter)
                .show(ui)
        })
        .inner;
    if reveal {
        response.response.scroll_to_me(Some(egui::Align::Center));
    }
    ui.add_space(after);
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            Id::new(("word-fragment-rect", id, idx, start)),
            response.response.rect,
        )
    });
    if response.response.has_focus() {
        ui.ctx().data_mut(|d| {
            d.insert_temp(Id::new(("doc-editor-focus", id)), response.response.id);
            d.insert_temp(Id::new(("word-fragment-active", id)), idx);
        });
    }
    if response.response.has_focus() || response.response.clicked() {
        word.format_target = response.cursor_range.map(|r| {
            let a = start + r.primary.ccursor.index.min(end - start);
            let b = start + r.secondary.ccursor.index.min(end - start);
            (0, idx, a.min(b)..a.max(b), false)
        });
    }
    if response.response.changed() {
        word.format_target = None;
        if text.contains(['\r', '\n']) || pending.is_some() {
            word.tool_notice =
                "Để ngắt/ghép đoạn hoặc dán nhiều dòng qua trang, mở chế độ Đoạn văn.".into();
            let mut state = response.state;
            state.cursor.set_char_range(previous);
            state.store(ui.ctx(), widget);
            return;
        }
        let caret = response
            .cursor_range
            .map(|r| r.primary.ccursor.index)
            .unwrap_or(text.chars().count())
            .min(text.chars().count());
        let local = fragment_difference(&original, &text, selection, Some(caret));
        *pending = Some(ImportedFragmentEdit {
            paragraph: idx,
            expected: full.clone(),
            text: format!("{left}{text}{right}"),
            range: start + local.start..start + local.end,
            caret: start + caret,
        });
    }
}

fn word_paper_view(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    id: u64,
    zoom: f32,
    dirty: &mut bool,
) {
    use crate::word_layout::{self, Item};
    const GROUP: usize = 8;
    let pages = match word_layout::pages_measured(word, |p, width| {
        imported_measure(ui, p, &word.styles, width)
    }) {
        Ok(p) => p,
        Err(e) => {
            ui.colored_label(Color32::DARK_RED, e);
            if ui.button("Về Đoạn văn").clicked() {
                word.show_paper = false;
            }
            return;
        }
    };
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(Id::new(("word-paper-count", id)), pages.len());
        d.insert_temp(
            Id::new(("word-paper-fragments", id)),
            pages
                .iter()
                .flat_map(|p| p.items.iter())
                .filter_map(|item| {
                    if let Item::Fragment {
                        paragraph,
                        start,
                        end,
                    } = *item
                    {
                        Some((paragraph, start, end))
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>(),
        );
    });
    let reveal = word
        .reveal_split_focus
        .filter(|(part, _, _)| *part == 0)
        .map(|(_, idx, _)| idx)
        .or_else(|| {
            word.reveal_search
                .then_some(word.search_hit)
                .flatten()
                .filter(|(part, _)| *part == 0)
                .map(|(_, idx)| idx)
        });
    let focus = ui
        .ctx()
        .data(|d| d.get_temp::<(usize, usize)>(Id::new(("word-fragment-focus", id))));
    let focus = focus
        .filter(|(i, _)| *i < word.parts[0].paragraphs.len())
        .map(|(i, c)| {
            (
                i,
                c.min(word.parts[0].paragraphs[i].plain().chars().count()),
            )
        });
    let focus_page = focus.and_then(|(idx, caret)| {
        pages.iter().position(|p| {
            p.items.iter().any(|item| match *item {
                Item::Text(i) => i == idx,
                Item::Fragment {
                    paragraph,
                    start,
                    end,
                } => {
                    paragraph == idx
                        && start <= caret
                        && (caret < end
                            || caret == end
                                && end == word.parts[0].paragraphs[idx].plain().chars().count())
                }
                _ => false,
            })
        })
    });
    let search_caret = word.search_hit.filter(|(p, _)| *p == 0).and_then(|(_, i)| {
        let text = word.parts[0].paragraphs.get(i)?.plain();
        let at = text.find(&word.query)?;
        Some((i, text[..at].chars().count()))
    });
    let search_page=reveal.and_then(|idx| {
        if let Some((_,at))=search_caret.filter(|(i,_)|*i==idx) {
            pages.iter().position(|p|p.items.iter().any(|item|matches!(*item,Item::Fragment{paragraph,start,end} if paragraph==idx&&start<=at&&at<end)))
                .or_else(||pages.iter().position(|p|p.contains(word,idx)))
        }else{pages.iter().position(|p|p.contains(word,idx))}
    });
    let target_page = focus_page.or(search_page);
    if let Some(p) = target_page {
        word.paper_group = p / GROUP;
    } else if let Some(idx) = reveal.filter(|_| word.reveal_search) {
        word.show_paper = false;
        word.page = idx / 30;
        ui.ctx().request_repaint();
        return;
    }
    let groups = pages.len().div_ceil(GROUP).max(1);
    word.paper_group = word.paper_group.min(groups - 1);
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(word.paper_group > 0, Button::new("‹ Nhóm trang"))
            .clicked()
        {
            word.paper_group -= 1;
            word.format_target = None;
        }
        ui.label(format!(
            "{} trang đo dòng (xem trước) · nhóm {}/{}",
            pages.len(),
            word.paper_group + 1,
            groups
        ));
        if ui
            .add_enabled(word.paper_group + 1 < groups, Button::new("Nhóm trang ›"))
            .clicked()
        {
            word.paper_group += 1;
            word.format_target = None;
        }
    });
    ui.weak("Đo dòng theo style trực tiếp/kế thừa và phông trên máy; sửa đoạn dài qua trang. Ảnh inline và OMML phân số/căn/mũ/chỉ số hiện theo cấu trúc, xếp khối theo thứ tự; bảng phức tạp, danh sách, shape/công thức khác, chẵn-lẻ và ngắt mềm/phần liên tục chưa sát Word; chưa dùng làm bản in.");
    let scale = zoom.clamp(0.25, 2.5) / 15.;
    let mut jump_hf = None;
    let mut jump_table = None;
    let mut fragment_edit = None;
    let start = word.paper_group * GROUP;
    let end = (start + GROUP).min(pages.len());
    ScrollArea::both().id_salt(("word-paper",id,word.paper_group)).show(ui,|ui|{
        ui.vertical_centered(|ui|{
            for (num,page) in pages.iter().enumerate().take(end).skip(start){
                let g=page.geometry;
                let (pw,ph)=(g.width as f32*scale,g.height as f32*scale);
                let width=g.body_width() as f32*scale;
                ui.horizontal_wrapped(|ui|{
                    ui.strong(format!("Trang {} · Phần {} · số trang {}",num+1,page.section+1,page.number));
                    ui.weak(format!("{:.1} × {:.1} cm",g.width as f32*2.54/1440.,g.height as f32*2.54/1440.));
                    if page.first{ui.weak("Trang đầu phần");}
                    if page.overfull{ui.colored_label(Color32::DARK_RED,"Khối lớn vượt trang ước lượng; hiển thị đầy đủ bên dưới.");}
                    if let Some(h)=page.header{if ui.button("Sửa đầu trang").clicked(){jump_hf=Some(h);}}
                    if let Some(f)=page.footer{if ui.button("Sửa chân trang").clicked(){jump_hf=Some(f);}}
                });
                let frame=Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1_f32,Color32::from_gray(190))).show(ui,|ui|{
                    ui.set_min_width(pw);ui.set_max_width(pw);
                    ui.visuals_mut().override_text_color=Some(Color32::from_rgb(28,38,49));
                    ui.horizontal_top(|ui|{
                        ui.spacing_mut().item_spacing.x=0.;
                        ui.add_space(g.margins[3] as f32*scale);
                        ui.vertical(|ui|{
                            ui.set_min_width(width);ui.set_max_width(width);
                            let top=ui.cursor().min.y;
                            if let Some(h)=page.header{
                                ui.add_space((g.margins[0] as f32*scale*0.22).min(30.));
                                word_paper_hf(ui,word,h,page.number,zoom);
                            }
                            ui.add_space((g.margins[0] as f32*scale-(ui.cursor().min.y-top)).max(0.));
                            let body_top=ui.cursor().min.y;
                            ui.spacing_mut().item_spacing.y=0.;
                            for item in &page.items{
                                match *item{
                                    Item::Text(idx)=>{
                                        let p=&word.parts[0].paragraphs[idx];
                                        let editable=word.locked_reason.is_none()&&p.continuous_editable();
                                        let hit=word.search_hit==Some((0,idx));
                                        if hit{let label=ui.colored_label(BLUE,"Tìm thấy");if std::mem::take(&mut word.reveal_search){label.scroll_to_me(Some(egui::Align::Center));}}
                                        if editable{
                                            if let Some((i,caret))=focus.filter(|(i,_)|*i==idx){
                                                let w=Id::new(("word-paragraph",id,0usize,i,false));let mut state=TextEdit::load_state(ui.ctx(),w).unwrap_or_default();state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(caret))));state.store(ui.ctx(),w);ui.memory_mut(|m|m.request_focus(w));ui.ctx().data_mut(|d|{d.remove::<(usize,usize)>(Id::new(("word-fragment-focus",id)));});
                                            }
                                            word_paragraph_editor(ui,word,id,0,idx,zoom,false,dirty);
                                        }
                                        else if word_empty_button(ui,word,id,0,idx,false) {}
                                        else{
                                            let p=&word.parts[0].paragraphs[idx];
                                            let plain=p.plain();
                                            if !plain.is_empty()||p.has_picture||p.has_equation{imported_readonly_label(ui,word,0,p,None,zoom);}
                                            if p.has_page_break||p.page_break_before{ui.weak("Ngắt trang gốc");}

                                            if p.runs.is_empty()&&!p.has_picture&&!p.has_equation&&!p.has_page_break{ui.add_space(10.*zoom);}
                                        }
                                    }
                                    Item::Fragment{paragraph,start,end}=>{
                                        if word.search_hit==Some((0,paragraph))&&search_caret.is_none_or(|(_,at)|start<=at&&at<end){let label=ui.colored_label(BLUE,"Tìm thấy");if std::mem::take(&mut word.reveal_search){label.scroll_to_me(Some(egui::Align::Center));}}
                                        word_fragment_editor(ui,word,id,paragraph,start,end,zoom,focus,&mut fragment_edit);
                                    }
                                    Item::Row{table,row}=>{
                                        let t=&word.parts[0].tables[table];
                                        let widths=word_layout::column_widths(t,g.body_width());
                                        let r=t.rows[row].clone();
                                        let mut nested=std::collections::HashMap::<usize,Vec<usize>>::new();
                                        for (i,t) in word.parts[0].tables.iter().enumerate(){if let Some((parent,r,c))=t.parent{if parent==table&&r==row{nested.entry(c).or_default().push(i);}}}
                                        if row==0{ui.horizontal_wrapped(|ui|{if ui.button(format!("Bảng {} · mở lưới",table+1)).clicked(){jump_table=Some(table);}});}
                                        ui.horizontal_top(|ui|{
                                            ui.spacing_mut().item_spacing.x=0.;
                                            let mut col=r.before;
                                            if r.before>0{ui.add_space(word_layout::cell_width(&widths,0,r.before) as f32*scale);}
                                            for (ci,cell) in r.cells.iter().enumerate().take(64){
                                                let cw=(word_layout::cell_width(&widths,col,cell.span) as f32*scale-2.).max(30.);
                                                Frame::new().stroke(Stroke::new(0.7_f32,Color32::from_gray(140))).inner_margin(2).show(ui,|ui|{
                                                    ui.vertical(|ui|{
                                                        ui.set_min_width(cw);ui.set_max_width(cw);
                                                        if cell.span>1||cell.vertical.is_some(){ui.weak(format!("Ô gộp {}{}",cell.span,if cell.vertical.is_some(){" · dọc"}else{""}));}
                                                        for &idx in cell.paragraphs.iter().take(24){if word.search_hit==Some((0,idx)){let hit=ui.colored_label(BLUE,"Tìm thấy");if std::mem::take(&mut word.reveal_search){hit.scroll_to_me(Some(egui::Align::Center));}}word_cell_paragraph(ui,word,id,0,idx,zoom,dirty);}
                                                        if cell.paragraphs.len()>24{ui.weak("Mở lưới để xem đủ đoạn.");}
                                                        for &nested in nested.get(&ci).into_iter().flatten(){if ui.button(format!("Bảng lồng {}",nested+1)).clicked(){jump_table=Some(nested);}}
                                                    });
                                                });
                                                col+=cell.span;
                                            }
                                            if r.cells.len()>64{ui.weak("Mở lưới để xem thêm ô.");}
                                        });
                                    }
                                }
                            }
                            let used=ui.cursor().min.y-body_top;
                            if used>g.body_height() as f32*scale+1.{ui.weak("Nội dung hiển thị vượt chiều cao ước lượng; không cắt bỏ.");}
                            ui.add_space((g.body_height() as f32*scale-used).max(0.));
                            let foot_top=ui.cursor().min.y;
                            if let Some(f)=page.footer{word_paper_hf(ui,word,f,page.number,zoom);}
                            ui.add_space((g.margins[2] as f32*scale-(ui.cursor().min.y-foot_top)).max(0.));
                            ui.set_min_height(ph);
                        });
                    });
                });
                if target_page==Some(num)&&std::mem::take(&mut word.reveal_search){frame.response.scroll_to_me(Some(egui::Align::Center));}
                ui.add_space(12.);
            }
        });
    });
    if let Some(edit) = fragment_edit {
        if word.parts[0]
            .paragraphs
            .get(edit.paragraph)
            .is_some_and(|p| p.plain() == edit.expected)
        {
            match word.edit_paragraph(
                0,
                edit.paragraph,
                edit.text,
                Some(edit.range),
                Some(edit.caret),
            ) {
                Ok(changed) => {
                    *dirty |= changed;
                    if changed {
                        word.tool_notice.clear();
                        word.clear_body_range();
                        word.format_target = None;
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                Id::new(("word-fragment-focus", id)),
                                (edit.paragraph, edit.caret),
                            )
                        });
                        ui.ctx().request_repaint();
                    }
                }
                Err(e) => word.tool_notice = e,
            }
        } else {
            word.tool_notice = "Vùng trang đã đổi; chưa áp dụng chỉnh sửa".into();
        }
    }
    if let Some(part) = jump_hf {
        word.part_index = part;
        word.show_paper = false;
        word.page = 0;
        word.table_view = None;
        word.format_target = None;
    } else if let Some(table) = jump_table {
        word.show_paper = false;
        word.table_view = Some(table);
        word.table_page = 0;
        word.format_target = None;
    }
}
fn imported_readonly_label(
    ui: &mut Ui,
    word: &crate::word::WordDoc,
    part: usize,
    p: &crate::word::Paragraph,
    values: Option<&[String]>,
    zoom: f32,
) {
    let para = word.styles.paragraph(p);
    let before = imported_gap(&para, true) as f32 * zoom / 15.;
    let after = imported_gap(&para, false) as f32 * zoom / 15.;
    if before > 0. {
        ui.add_space(before);
    }
    let align = match para.alignment {
        Some(crate::composer::Align::Center) => egui::Align::Center,
        Some(crate::composer::Align::Right) => egui::Align::Max,
        _ => egui::Align::Min,
    };
    let draw = |ui: &mut Ui| {
        let width = ui.available_width().max(32.);
        let label = |ui: &mut Ui, range: std::ops::Range<usize>| {
            if range.is_empty() {
                return;
            }
            let mut job =
                imported_run_job(ui, p, &word.styles, values, Some(range), None, width, zoom);
            job.halign = align;
            if !job.text.is_empty() {
                ui.label(job);
            }
        };
        let offsets = std::iter::once(0)
            .chain(p.runs.iter().enumerate().scan(0usize, |n, (i, r)| {
                *n += values
                    .map_or(r.text.as_str(), |v| v[i].as_str())
                    .chars()
                    .count();
                Some(*n)
            }))
            .collect::<Vec<_>>();
        let mut start = 0usize;
        for object in imported_objects(p) {
            let end = offsets[object.order().0.min(p.runs.len())];
            label(ui, start..end);
            start = end;
            let slot = match object {
                ImportedObject::Picture(s) => s,
                ImportedObject::Equation(s) => {
                    if let Some(nodes) = &s.nodes {
                        let size = imported_math_size(p, &word.styles) * zoom;
                        let eq_align = match s.align {
                            Some(crate::composer::Align::Center) => egui::Align::Center,
                            Some(crate::composer::Align::Right) => egui::Align::Max,
                            Some(crate::composer::Align::Left) => egui::Align::Min,
                            _ => align,
                        };
                        let (dimensions, _) =
                            crate::equation::measure_fitted(ui, nodes, size, width);
                        let (rect, reduced) = ui
                            .allocate_ui_with_layout(
                                vec2(width, dimensions.y.max(1.)),
                                Layout::top_down(eq_align),
                                |ui| crate::equation::preview_fitted(ui, nodes, size, width),
                            )
                            .inner;
                        #[cfg(test)]
                        ui.ctx().data_mut(|d| {
                            d.insert_temp(
                                Id::new(("word-equation-preview", part, s.source_order)),
                                rect,
                            )
                        });
                        let _ = rect;
                        if reduced {
                            ui.weak("Công thức rộng · xem trước thu nhỏ/cắt; OMML gốc giữ nguyên.");
                        }
                    } else {
                        ui.weak("Công thức OMML phức tạp chưa dựng được · giữ nguyên dữ liệu");
                    }
                    continue;
                }
            };
            if let Some(im) = &slot.picture {
                let available = (width * 15. / zoom.max(0.25)).round().clamp(1., 86400.) as u32;
                let (w, h) = im.fitted(available);
                let size = vec2(w as f32 * zoom / 15., h as f32 * zoom / 15.);
                if let Some(texture) = word.imported_image_texture(ui.ctx(), part, &im.rid) {
                    let response = ui
                        .allocate_ui_with_layout(
                            vec2(width, size.y),
                            Layout::top_down(align),
                            |ui| {
                                ui.add(
                                    Image::new((texture.id(), size))
                                        .maintain_aspect_ratio(false)
                                        .fit_to_exact_size(size),
                                )
                            },
                        )
                        .inner
                        .on_hover_text(format!(
                            "{} · {:.2} × {:.2} cm · chỉ đọc{}",
                            im.label,
                            im.width_twips as f32 * 2.54 / 1440.,
                            im.height_twips as f32 * 2.54 / 1440.,
                            word.imported_image_info(part, &im.rid)
                                .map(|((w, h), _)| format!(" · {w}×{h} px"))
                                .unwrap_or_default()
                        ));
                    #[cfg(test)]
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(
                            Id::new(("word-inline-preview", part, im.rid.as_str())),
                            response.rect,
                        )
                    });
                    let _ = response;
                    if w < im.width_twips {
                        ui.weak("Ảnh vượt vùng; xem trước thu nhỏ, kích thước gốc giữ nguyên.");
                    }
                } else {
                    ui.weak("Ảnh inline chưa giải mã được; media gốc giữ nguyên.");
                }
            } else {
                ui.weak("Hình/ảnh phức tạp · giữ nguyên dữ liệu");
            }
        }
        label(ui, start..offsets[p.runs.len()]);
        if p.has_equation && (p.equation_other || p.equation_slots.is_empty()) {
            ui.weak("Công thức OMML chưa hỗ trợ · giữ nguyên dữ liệu");
        }
        if p.has_picture && (p.picture_other || p.picture_slots.is_empty()) {
            ui.weak("Đối tượng/hình ảnh chưa hỗ trợ · giữ nguyên dữ liệu");
        }
    };
    if ui.visuals().dark_mode && !word.show_paper {
        Frame::new().fill(Color32::WHITE).show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(Color32::from_rgb(28, 38, 49));
            draw(ui);
        });
    } else {
        draw(ui);
    }
    if after > 0. {
        ui.add_space(after);
    }
}
fn word_paper_hf(ui: &mut Ui, word: &crate::word::WordDoc, part: usize, number: u32, zoom: f32) {
    for p in word.parts[part]
        .paragraphs
        .iter()
        .filter(|p| !p.embedded)
        .take(20)
    {
        let values = p.preview_page_runs(number);
        if values.iter().any(|v| !v.is_empty()) || p.has_picture || p.has_equation {
            imported_readonly_label(ui, word, part, p, Some(&values), zoom);
        }
    }
    if word.parts[part].paragraphs.len() > 20 {
        ui.weak("Mở phần đầu/chân trang để xem đủ đoạn.");
    }
}
// Display the real logical grid and edit through the same lossless run model.
// Vertical merges are marked, not visually fused across rows; nested tables
// have independently navigable grids. Ordinary table operations patch only the exact XML target.
fn word_table_tools(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    id: u64,
    part: usize,
    table: usize,
    dirty: &mut bool,
) {
    use crate::word::TableDeleteTarget;
    let layout = &word.parts[part].tables[table];
    let rows = layout.rows.len();
    let cols = layout.widths.len();
    if rows == 0 || cols == 0 {
        return;
    }
    let rectangle = part == 0
        && layout.parent.is_none()
        && (1..=64).contains(&cols)
        && (1..=256).contains(&rows)
        && !word.parts[part]
            .tables
            .iter()
            .any(|t| t.parent.is_some_and(|(p, _, _)| p == table))
        && layout.rows.iter().all(|r| {
            r.before == 0
                && r.after == 0
                && r.cells.iter().map(|c| c.span).sum::<usize>() == cols
                && r.cells.iter().all(|c| {
                    c.span > 0
                        && c.vertical
                            .as_deref()
                            .is_none_or(|v| matches!(v, "restart" | "continue"))
                })
        });
    let horizontal = rectangle
        && layout
            .rows
            .iter()
            .all(|r| r.cells.iter().all(|c| c.vertical.is_none()));
    let ordinary = horizontal
        && layout
            .rows
            .iter()
            .all(|r| r.cells.len() == cols && r.cells.iter().all(|c| c.span == 1));
    if !rectangle {
        ui.weak("Không đổi cấu trúc bảng lồng, lệch lưới hoặc phức tạp; chỉ sửa chữ an toàn.");
        return;
    }
    let key = Id::new(("word-table-structure", id, part, table));
    let (mut row, mut col) = ui
        .ctx()
        .data(|d| d.get_temp::<(usize, usize)>(key))
        .unwrap_or((0, 0));
    row = row.min(rows - 1);
    col = col.min(cols - 1);
    #[derive(Clone, Copy)]
    enum TableAction {
        Row(Option<bool>),
        Column(Option<bool>),
        Resize(i32),
        PrepareDelete(TableDeleteTarget),
        ConfirmDelete(TableDeleteTarget),
        Horizontal(bool),
        Rectangle(Option<(usize, usize)>),
    }
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        ui.label("Cấu trúc bảng:");
        ui.label("Hàng");
        let r = ui.add(
            DragValue::new(&mut row)
                .range(0..=rows - 1)
                .custom_formatter(|n, _| format!("{}", n as usize + 1))
                .custom_parser(|s| {
                    s.parse::<usize>()
                        .ok()
                        .and_then(|i| i.checked_sub(1))
                        .map(|n| n as f64)
                }),
        );
        if r.changed() {
            word.table_page = row / 12;
        }
        for (label, operation) in [
            ("Chèn trên", Some(false)),
            ("Chèn dưới", Some(true)),
            ("Xóa hàng trống", None),
        ] {
            let b = ui.add_enabled(ordinary && word.locked_reason.is_none(), Button::new(label));
            #[cfg(test)]
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::new(("word-table-row-action", id, label)), b.rect));
            if b.clicked() {
                action = Some(TableAction::Row(operation));
            }
        }
        let b = ui.add_enabled(
            ordinary && rows > 1 && word.locked_reason.is_none(),
            Button::new("Xóa hàng…"),
        );
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new(("word-table-delete-request", id, "row")), b.rect));
        if b.clicked() {
            action = Some(TableAction::PrepareDelete(TableDeleteTarget::Row(row)));
        }
        ui.separator();
        ui.label("Cột");
        ui.add(
            DragValue::new(&mut col)
                .range(0..=cols - 1)
                .custom_formatter(|n, _| format!("{}", n as usize + 1))
                .custom_parser(|s| {
                    s.parse::<usize>()
                        .ok()
                        .and_then(|i| i.checked_sub(1))
                        .map(|n| n as f64)
                }),
        );
        ui.label(format!(
            "{:.2} cm",
            word.parts[part].tables[table].widths[col] as f32 / 567.
        ));
        for (label, operation) in [
            ("Chèn trái", Some(false)),
            ("Chèn phải", Some(true)),
            ("Xóa cột trống", None),
        ] {
            let b = ui.add_enabled(
                ordinary && word.locked_reason.is_none() && (operation.is_some() || cols > 1),
                Button::new(label),
            );
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(Id::new(("word-table-column-action", id, label)), b.rect)
            });
            if b.clicked() {
                action = Some(TableAction::Column(operation));
            }
        }
        let b = ui.add_enabled(
            ordinary && cols > 1 && word.locked_reason.is_none(),
            Button::new("Xóa cột…"),
        );
        #[cfg(test)]
        ui.ctx().data_mut(|d| {
            d.insert_temp(Id::new(("word-table-delete-request", id, "column")), b.rect)
        });
        if b.clicked() {
            action = Some(TableAction::PrepareDelete(TableDeleteTarget::Column(col)));
        }
        for (label, delta) in [("− 0,5 cm", -280), ("+ 0,5 cm", 280)] {
            let b = ui.add_enabled(
                ordinary && cols > 1 && word.locked_reason.is_none(),
                Button::new(label),
            );
            #[cfg(test)]
            ui.ctx().data_mut(|d| {
                d.insert_temp(Id::new(("word-table-width-action", id, label)), b.rect)
            });
            if b.clicked() {
                action = Some(TableAction::Resize(delta));
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        let mut at = 0;
        let cells = &word.parts[part].tables[table].rows[row].cells;
        let sel = cells.iter().enumerate().find(|(_, c)| {
            let here = at == col;
            at += c.span;
            here
        });
        if let Some((i, c)) = sel {
            ui.label(format!("Ô {} · {} cột", i + 1, c.span));
            for (label, merge, enabled) in [
                ("Gộp với ô phải", true, i + 1 < cells.len()),
                ("Tách ô theo lưới", false, c.span > 1),
            ] {
                let b = ui.add_enabled(
                    horizontal && enabled && word.locked_reason.is_none(),
                    Button::new(label),
                );
                #[cfg(test)]
                ui.ctx().data_mut(|d| {
                    d.insert_temp(Id::new(("word-table-horizontal", id, label)), b.rect)
                });
                if b.clicked() {
                    action = Some(TableAction::Horizontal(merge));
                }
            }
            ui.weak("Gộp giữ mọi đoạn; tách giữ chữ ở ô đầu, các ô mới trống.");
        } else {
            ui.weak("Chọn cột đầu của ô gộp để gộp/tách.");
        }
    });
    let rect_key = Id::new(("word-table-rectangle", id, part, table));
    let (mut high, mut wide) = ui
        .ctx()
        .data(|d| d.get_temp::<(usize, usize)>(rect_key))
        .unwrap_or((2, 1));
    high = high.clamp(1, rows - row);
    wide = wide.clamp(1, cols - col);
    ui.horizontal_wrapped(|ui| {
        let cells = &word.parts[part].tables[table].rows[row].cells;
        let mut at = 0;
        let sel = cells.iter().find(|c| {
            let found = at == col;
            at += c.span;
            found
        });
        let can_merge = sel.is_some_and(|c| c.vertical.is_none())
            && rows - row >= 2
            && word.locked_reason.is_none();
        ui.label("Vùng gộp từ ô đã chọn:");
        ui.add_enabled(
            can_merge,
            DragValue::new(&mut high)
                .range(1..=rows - row)
                .suffix(" hàng"),
        );
        ui.add_enabled(
            can_merge,
            DragValue::new(&mut wide)
                .range(1..=cols - col)
                .suffix(" cột"),
        );
        let b = ui.add_enabled(
            can_merge && high >= 2 && high * wide <= 256,
            Button::new("Gộp vùng dọc/chữ nhật"),
        );
        #[cfg(test)]
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                Id::new(("word-table-rectangle-action", id, "merge")),
                b.rect,
            )
        });
        if b.clicked() {
            action = Some(TableAction::Rectangle(Some((high, wide))));
        }
        let b = ui.add_enabled(
            sel.is_some_and(|c| c.vertical.as_deref() == Some("restart"))
                && word.locked_reason.is_none(),
            Button::new("Tách vùng gộp"),
        );
        #[cfg(test)]
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                Id::new(("word-table-rectangle-action", id, "split")),
                b.rect,
            )
        });
        if b.clicked() {
            action = Some(TableAction::Rectangle(None));
        }
        ui.weak("Giữ mọi đoạn; gộp vào ô đầu, tách theo lưới.");
    });
    ui.ctx().data_mut(|d| d.insert_temp(rect_key, (high, wide)));
    ui.weak("Chèn hàng/cột trống theo mẫu; chèn cột chia đôi bề rộng, xóa cột trống bù cột bên cạnh. Xóa hàng/cột có chữ cần xác nhận; tổng rộng bảng cố định giữ nguyên. Gộp/tách ngang hoặc vùng dọc/chữ nhật bảng cố định tương thích; ô tiếp nối chỉ đọc, bảng lồng/phức tạp được bảo vệ.");
    if let Some((p, t, target, count, preview)) = word.table_delete_summary() {
        let selected = match target {
            TableDeleteTarget::Row(r) => r == row,
            TableDeleteTarget::Column(c) => c == col,
        };
        if p != part || t != table || !selected || action.is_some() {
            word.cancel_table_delete();
        } else {
            let title = match target {
                TableDeleteTarget::Row(r) => format!("Xóa hàng {} của bảng {}?", r + 1, table + 1),
                TableDeleteTarget::Column(c) => {
                    format!("Xóa cột {} của bảng {}?", c + 1, table + 1)
                }
            };
            let mut cancel = false;
            ui.group(|ui| {
                ui.colored_label(Color32::from_rgb(190, 100, 25), title);
                ui.label(format!(
                    "Sẽ xóa {count} ô có nội dung. Có thể hoàn tác; tệp gốc không đổi."
                ));
                for text in preview {
                    ui.label(text);
                }
                if count > preview.len() {
                    ui.weak(format!("Và {} ô khác", count - preview.len()));
                }
                let b = ui.button("Hủy xóa");
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|d| d.insert_temp(Id::new(("word-table-delete-cancel", id)), b.rect));
                if b.clicked() {
                    cancel = true;
                }
                let b = ui.button("Xác nhận xóa");
                #[cfg(test)]
                ui.ctx().data_mut(|d| {
                    d.insert_temp(Id::new(("word-table-delete-confirm", id)), b.rect)
                });
                if b.clicked() {
                    action = Some(TableAction::ConfirmDelete(target));
                }
            });
            if cancel {
                word.cancel_table_delete();
                action = None;
            }
        }
    }
    if let Some(action) = action {
        let result = match action {
            TableAction::Row(op) => word.edit_table_row(part, table, row, op),
            TableAction::Column(op) => word.edit_table_column(part, table, col, op),
            TableAction::Resize(delta) => word.resize_table_column(part, table, col, delta),
            TableAction::PrepareDelete(target) => word
                .prepare_table_delete(part, table, target)
                .map(|_| false),
            TableAction::ConfirmDelete(target) => word.confirm_table_delete(part, table, target),
            TableAction::Horizontal(merge) => {
                word.edit_table_horizontal(part, table, row, col, merge)
            }
            TableAction::Rectangle(extent) => {
                word.edit_table_rectangle(part, table, row, col, extent)
            }
        };
        match result {
            Ok(changed) => {
                *dirty |= changed;
                word.tool_notice.clear();
                match action {
                    TableAction::Row(op) => {
                        if op == Some(true) {
                            row += 1;
                        }
                        row = row.min(word.parts[part].tables[table].rows.len() - 1);
                        word.table_page = row / 12;
                    }
                    TableAction::Column(op) => {
                        if op == Some(true) {
                            col += 1;
                        }
                        col = col.min(word.parts[part].tables[table].widths.len() - 1);
                    }
                    TableAction::ConfirmDelete(TableDeleteTarget::Row(_)) => {
                        row = row.min(word.parts[part].tables[table].rows.len() - 1);
                        word.table_page = row / 12;
                    }
                    TableAction::ConfirmDelete(TableDeleteTarget::Column(_)) => {
                        col = col.min(word.parts[part].tables[table].widths.len() - 1);
                    }
                    TableAction::Resize(_)
                    | TableAction::PrepareDelete(_)
                    | TableAction::Horizontal(_)
                    | TableAction::Rectangle(_) => {}
                }
                ui.ctx().memory_mut(|m| {
                    if let Some(f) = m.focused() {
                        m.surrender_focus(f);
                    }
                });
            }
            Err(e) => word.tool_notice = e,
        }
    }
    ui.ctx().data_mut(|d| d.insert_temp(key, (row, col)));
}
fn word_table_view(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    id: u64,
    part: usize,
    table: usize,
    zoom: f32,
    dirty: &mut bool,
) {
    const ROWS: usize = 12;
    word_table_tools(ui, word, id, part, table, dirty);
    let rows = word.parts[part].tables[table].rows.len();
    let pages = rows.div_ceil(ROWS).max(1);
    word.table_page = word.table_page.min(pages - 1);
    ui.horizontal_wrapped(|ui| {
        ui.strong(format!("Bảng {} · {} hàng", table + 1, rows));
        if let Some((p, r, c)) = word.parts[part].tables[table].parent {
            if ui
                .button(format!("Về bảng {} · hàng {} · ô {}", p + 1, r + 1, c + 1))
                .clicked()
            {
                word.cancel_table_delete();
                word.table_view = Some(p);
                word.table_page = r / ROWS;
                word.format_target = None;
            }
        }
        if ui
            .add_enabled(word.table_page > 0, Button::new("‹ Trước"))
            .clicked()
        {
            word.table_page -= 1;
            word.format_target = None;
        }
        ui.label(format!("{}/{}", word.table_page + 1, pages));
        if ui
            .add_enabled(word.table_page + 1 < pages, Button::new("Sau ›"))
            .clicked()
        {
            word.table_page += 1;
            word.format_target = None;
        }
    });
    ui.weak("Lưới ô gốc, sửa đoạn liên tục hoặc mảnh chữ. Gộp dọc được đánh dấu; bảng lồng mở riêng. Đổi cấu trúc bảng thường/gộp ngang/dọc an toàn qua công cụ trên.");
    let start = word.table_page * ROWS;
    let end = (start + ROWS).min(rows);
    let widths = word.parts[part].tables[table].widths.clone();
    let visible = word.parts[part].tables[table].rows[start..end].to_vec();
    // Normalize widths in points; cap narrow/wide inputs for readability and use
    // horizontal scrolling rather than squeezing a complex table into its window.
    let width_at =
        |col: usize| (widths.get(col).copied().unwrap_or(1440) as f32 / 20.).clamp(80., 700.);
    let cell_width = |col: usize, span: usize| {
        (col..col.saturating_add(span))
            .map(width_at)
            .sum::<f32>()
            .clamp(80., 1500.)
            * zoom.clamp(0.5, 2.)
    };
    let mut nested_map = std::collections::HashMap::<(usize, usize), Vec<usize>>::new();
    for (i, t) in word.parts[part].tables.iter().enumerate() {
        if let Some((parent, r, c)) = t
            .parent
            .filter(|(p, r, _)| *p == table && *r >= start && *r < end)
        {
            debug_assert_eq!(parent, table);
            nested_map.entry((r, c)).or_default().push(i);
        }
    }
    ScrollArea::both()
        .id_salt(("word-table", id, part, table, word.table_page))
        .show(ui, |ui| {
            for (row_i, row) in visible.iter().enumerate() {
                let r = start + row_i;
                ui.push_id((id, part, table, r), |ui| {
                    ui.horizontal_top(|ui| {
                        ui.weak(format!("{}", r + 1));
                        let mut col = row.before;
                        if row.before > 0 {
                            ui.add_space(cell_width(0, row.before));
                        }
                        for (c, cell) in row.cells.iter().enumerate().take(64) {
                            let width = cell_width(col, cell.span);
                            ui.push_id(c, |ui| {
                                Frame::group(ui.style()).show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_min_width(width);
                                        ui.set_max_width(width);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.weak(format!(
                                                "Ô {}{}",
                                                col + 1,
                                                if cell.span > 1 {
                                                    format!("–{}", col + cell.span)
                                                } else {
                                                    String::new()
                                                }
                                            ));
                                            if let Some(v) = &cell.vertical {
                                                ui.weak(if v == "restart" {
                                                    "Gộp dọc: đầu"
                                                } else if v == "continue" {
                                                    "Gộp dọc: tiếp"
                                                } else {
                                                    "Gộp dọc"
                                                });
                                            }
                                        });
                                        if cell.paragraphs.is_empty() {
                                            ui.label(" ");
                                        }
                                        for &idx in cell.paragraphs.iter().take(24) {
                                            word_cell_paragraph(
                                                ui, word, id, part, idx, zoom, dirty,
                                            );
                                        }
                                        if cell.paragraphs.len() > 24 {
                                            ui.weak("Các đoạn còn lại xem ở chế độ Đoạn văn.");
                                        }
                                        for &n in
                                            nested_map.get(&(r, c)).into_iter().flatten().take(20)
                                        {
                                            if ui
                                                .button(format!("Mở bảng lồng {}", n + 1))
                                                .clicked()
                                            {
                                                word.table_view = Some(n);
                                                word.table_page = 0;
                                                word.format_target = None;
                                            }
                                        }
                                    });
                                });
                            });
                            col = col.saturating_add(cell.span);
                        }
                        if row.cells.len() > 64 {
                            ui.weak("Các ô còn lại xem ở chế độ Đoạn văn.");
                        }
                    });
                });
            }
        });
}
fn word_multi_tools(ui: &mut Ui, word: &mut crate::word::WordDoc, _id: u64, dirty: &mut bool) {
    use crate::composer::Align;
    use crate::word::{BodyFormat, BodyRange, SpacingEdit, StyleEdit};
    let caret = word
        .format_target
        .as_ref()
        .filter(|(p, _, r, grid)| *p == 0 && !*grid && r.is_empty())
        .map(|(_, i, r, _)| (*i, r.start));
    if word.part_index != 0 || word.table_view.is_some() || word.show_runs || word.show_sections {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if let Some(range) = word.body_range {
            ui.strong(format!(
                "Đã chọn đoạn {}–{}",
                range.start.0 + 1,
                range.end.0 + 1
            ));
            if ui.button("Bỏ chọn").clicked() {
                word.clear_body_range();
                return;
            }
            if ui.button("Sao chép chữ").clicked() {
                match word.body_range_text(range) {
                    Ok(text) => {
                        ui.ctx().copy_text(text);
                        word.tool_notice = "Đã sao chép văn bản thuần của vùng chọn".into();
                    }
                    Err(e) => word.tool_notice = e,
                }
            }
            let apply = |word: &mut crate::word::WordDoc, dirty: &mut bool, edit| match word
                .format_body_range(range, edit)
            {
                Ok(changed) => {
                    *dirty |= changed;
                    word.tool_notice.clear();
                }
                Err(e) => word.tool_notice = e,
            };
            for (label, edit) in [
                ("B", StyleEdit::Bold(true)),
                ("B tắt", StyleEdit::Bold(false)),
                ("I", StyleEdit::Italic(true)),
                ("I tắt", StyleEdit::Italic(false)),
                ("U", StyleEdit::Underline(true)),
                ("U tắt", StyleEdit::Underline(false)),
            ] {
                let b = ui.button(label);
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|d| d.insert_temp(Id::new(("word-multi-style", _id, label)), b.rect));
                if b.clicked() {
                    apply(word, dirty, BodyFormat::Character(edit));
                }
            }
            ui.menu_button("Phông chữ", |ui| {
                for (i, name) in crate::composer::FONTS.iter().enumerate() {
                    if ui.button(*name).clicked() {
                        apply(word, dirty, BodyFormat::Character(StyleEdit::Font(i)));
                        ui.close_menu();
                    }
                }
            });
            ui.menu_button("Cỡ chữ", |ui| {
                for size in [8, 10, 11, 12, 14, 16, 18, 20, 24, 36, 48, 72] {
                    if ui.button(size.to_string()).clicked() {
                        apply(
                            word,
                            dirty,
                            BodyFormat::Character(StyleEdit::Size(size * 2)),
                        );
                        ui.close_menu();
                    }
                }
            });
            ui.menu_button("Màu chữ", |ui| {
                for (name, c) in [
                    ("Đen", [0, 0, 0]),
                    ("Đỏ", [192, 0, 0]),
                    ("Xanh", [0, 83, 190]),
                ] {
                    if ui.button(name).clicked() {
                        apply(word, dirty, BodyFormat::Character(StyleEdit::Color(c)));
                        ui.close_menu();
                    }
                }
            });
            ui.menu_button("Căn đoạn", |ui| {
                for (name, a) in [
                    ("Trái", Align::Left),
                    ("Giữa", Align::Center),
                    ("Phải", Align::Right),
                    ("Đều", Align::Justify),
                ] {
                    if ui.button(name).clicked() {
                        apply(word, dirty, BodyFormat::Align(a));
                        ui.close_menu();
                    }
                }
            });
            ui.menu_button("Giãn dòng", |ui| {
                for (n, label) in [(240, "1"), (276, "1,15"), (360, "1,5"), (480, "2")] {
                    if ui.button(label).clicked() {
                        apply(word, dirty, BodyFormat::Spacing(SpacingEdit::Line(n)));
                        ui.close_menu();
                    }
                }
            });
            ui.weak("Chỉ định dạng và sao chép chữ; chưa cắt/xóa/dán vùng nhiều đoạn.");
        } else {
            let a = ui.add_enabled(caret.is_some(), Button::new("Đánh dấu đầu vùng"));
            #[cfg(test)]
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::new(("word-multi-anchor", _id)), a.rect));
            if a.clicked() {
                word.range_anchor = caret;
                word.tool_notice = "Đặt con trỏ ở đoạn khác rồi chọn tới con trỏ".into();
            }
            if let Some(anchor) = word.range_anchor {
                ui.label(format!(
                    "Đầu vùng: đoạn {}, ký tự {}",
                    anchor.0 + 1,
                    anchor.1
                ));
                let end = ui.add_enabled(caret.is_some(), Button::new("Chọn tới con trỏ"));
                #[cfg(test)]
                ui.ctx()
                    .data_mut(|d| d.insert_temp(Id::new(("word-multi-end", _id)), end.rect));
                if end.clicked() {
                    let cursor = caret.unwrap();
                    let range = BodyRange {
                        start: anchor.min(cursor),
                        end: anchor.max(cursor),
                    };
                    match word.body_ranges(range) {
                        Ok(_) => {
                            word.body_range = Some(range);
                            word.range_anchor = None;
                            word.format_target = None;
                            word.tool_notice.clear();
                            ui.ctx().memory_mut(|m| {
                                if let Some(f) = m.focused() {
                                    m.surrender_focus(f);
                                }
                            });
                        }
                        Err(e) => word.tool_notice = e,
                    }
                }
                if ui.button("Hủy đầu vùng").clicked() {
                    word.clear_body_range();
                    word.tool_notice.clear();
                }
            }
        }
    });
}
fn word_format_tools(ui: &mut Ui, word: &mut crate::word::WordDoc, id: u64, dirty: &mut bool) {
    use crate::word::{StyleEdit, StyleKind};
    let target = word.format_target.clone();
    let check = |word: &crate::word::WordDoc, kind| -> Result<Vec<usize>, String> {
        let (p, i, r, _) = target.as_ref().ok_or("Bôi đen vùng chữ cần định dạng")?;
        word.style_runs(*p, *i, r.clone(), kind)
    };
    let apply = |word: &mut crate::word::WordDoc, edit| -> Result<bool, String> {
        let (p, i, r, _) = target.as_ref().ok_or("Chọn chữ")?;
        word.format_range(*p, *i, r.clone(), edit)
    };
    ui.horizontal_wrapped(|ui|{
        ui.label("Định dạng trực tiếp:");
        for (kind,label) in [(StyleKind::Bold,"B"),(StyleKind::Italic,"I"),(StyleKind::Underline,"U")]{
            let runs=check(word,kind);
            let all=runs.as_ref().ok().is_some_and(|runs|{
                let (p,i,_,_)=target.as_ref().unwrap();
                let para=&word.parts[*p].paragraphs[*i];let effective=word.styles.paragraph(para);
                runs.iter().all(|&n|{let st=word.styles.run(&effective,&para.runs[n]);
                    match kind{StyleKind::Bold=>st.bold,StyleKind::Italic=>st.italic,_=>st.underline}})
            });
            let response=ui.add_enabled(runs.is_ok(),Button::new(label).selected(all))
                .on_disabled_hover_text(runs.err().unwrap_or_default());
            #[cfg(test)]
            ui.ctx().data_mut(|d|d.insert_temp(Id::new(("word-format",id,label)),response.rect));
            if response.clicked(){
                let edit=match kind{StyleKind::Bold=>StyleEdit::Bold(!all),StyleKind::Italic=>StyleEdit::Italic(!all),_=>StyleEdit::Underline(!all)};
                match apply(word,edit){Ok(changed)=>{*dirty|=changed;word.tool_notice.clear();},Err(e)=>word.tool_notice=e}
            }
        }
        let fonts=check(word,StyleKind::Font);
        ui.add_enabled_ui(fonts.is_ok(),|ui|{
            let current=fonts.as_ref().ok().and_then(|runs|{
                let (p,i,_,_)=target.as_ref()?;
                let para=&word.parts[*p].paragraphs[*i];
                let effective=word.styles.paragraph(para);
                let font=word.styles.run(&effective,&para.runs[*runs.first()?]).font?;
                runs.iter().all(|&n|word.styles.run(&effective,&para.runs[n]).font.as_deref()==Some(font.as_str())).then_some(font)
            });
            let font_menu=ui.menu_button(current.as_deref().unwrap_or("Phông chữ"),|ui|{
                for (index,name) in crate::composer::FONTS.iter().enumerate(){
                    let item=ui.selectable_label(current.as_deref()==Some(*name),*name);
                    #[cfg(test)]
                    ui.ctx().data_mut(|d|d.insert_temp(Id::new(("word-font-choice",id,index)),item.rect));
                    if item.clicked(){match apply(word,StyleEdit::Font(index)){Ok(changed)=>{*dirty|=changed;word.tool_notice.clear();},Err(e)=>word.tool_notice=e}ui.close_menu();}
                }
            });
            #[cfg(test)]
            ui.ctx().data_mut(|d|d.insert_temp(Id::new(("word-font-menu",id)),font_menu.response.rect));
            font_menu.response.on_hover_text("Ghi phông trực tiếp trong DOCX; xem trước tìm phông trên máy, dùng phông thay thế nếu thiếu.");
        }).response.on_disabled_hover_text(fonts.err().unwrap_or_default());
        let sizes=check(word,StyleKind::Size);
        ui.add_enabled_ui(sizes.is_ok(),|ui|{
            ui.menu_button("Cỡ chữ",|ui|{
                for size in [8,9,10,11,12,14,16,18,20,24,28,36,48,72]{
                    if ui.button(size.to_string()).clicked(){match apply(word,StyleEdit::Size(size*2)){Ok(changed)=>{*dirty|=changed;word.tool_notice.clear();},Err(e)=>word.tool_notice=e}ui.close_menu();}
                }
            });
        }).response.on_disabled_hover_text(sizes.err().unwrap_or_default());
        let colors=check(word,StyleKind::Color);
        ui.add_enabled_ui(colors.is_ok(),|ui|{
            ui.menu_button("Màu chữ",|ui|{
                for (name,color) in [("Đen",[0,0,0]),("Đỏ",[192,0,0]),("Xanh dương",[0,83,190]),("Xanh lá",[0,128,0]),("Tím",[128,0,128])]{
                    if ui.button(name).clicked(){match apply(word,StyleEdit::Color(color)){Ok(changed)=>{*dirty|=changed;word.tool_notice.clear();},Err(e)=>word.tool_notice=e}ui.close_menu();}
                }
            });
        }).response.on_disabled_hover_text(colors.err().unwrap_or_default());
        if let Some((p,i,r,grid))=target.clone().filter(|(_,_,r,_)|!r.is_empty()){
            let mut start=None;let mut end=0usize;let mut offset=0usize;
            if let Some(para)=word.parts.get(p).and_then(|p|p.paragraphs.get(i)){
                for run in &para.runs{let next=offset+run.text.chars().count();if offset<next&&offset<r.end&&r.start<next{start.get_or_insert(offset);end=next;}offset=next;}
            }
            let fragment_active=word.show_paper&&ui.ctx().data(|d|d.get_temp::<usize>(Id::new(("word-fragment-active",id))))==Some(i);
            if let Some(start)=start.filter(|&start|!fragment_active&&(start!=r.start||end!=r.end)){
                let expand=ui.button("Chọn trọn mảnh").on_hover_text("Mở rộng vùng chọn theo ranh giới các mảnh chữ gốc; không đổi nội dung hay định dạng.");
                #[cfg(test)]
                ui.ctx().data_mut(|d|d.insert_temp(Id::new(("word-format-expand",id)),expand.rect));
                if expand.clicked(){
                    let widget=Id::new(("word-paragraph",id,p,i,grid));
                    let mut state=TextEdit::load_state(ui.ctx(),widget).unwrap_or_default();
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(start),egui::text::CCursor::new(end))));
                    state.store(ui.ctx(),widget);ui.memory_mut(|m|m.request_focus(widget));
                    word.format_target=Some((p,i,start..end,grid));
                }
            }
        }
        ui.separator();
        use crate::composer::Align;
        let paragraph=target.as_ref().ok_or("Đặt con trỏ trong đoạn").and_then(|(p,i,_,_)|word.can_align(*p,*i).map_err(|_|"Đoạn không hỗ trợ căn an toàn"));
        for (align,label) in [(Align::Left,"Trái"),(Align::Center,"Giữa"),(Align::Right,"Phải"),(Align::Justify,"Đều")]{
            let current=target.as_ref().and_then(|(p,i,_,_)|word.styles.paragraph(word.parts.get(*p)?.paragraphs.get(*i)?).alignment);
            let response=ui.add_enabled(paragraph.is_ok(),Button::new(label).selected(current==Some(align)))
                .on_disabled_hover_text(paragraph.as_ref().err().copied().unwrap_or_default());
            #[cfg(test)]
            ui.ctx().data_mut(|d|d.insert_temp(Id::new(("word-align",id,label)),response.rect));
            if response.clicked(){let (p,i,_,_)=target.as_ref().unwrap();match word.align_paragraph(*p,*i,align){Ok(changed)=>{*dirty|=changed;word.tool_notice.clear()},Err(e)=>word.tool_notice=e}}
        }
        use crate::word::SpacingEdit;
        for (kind,title) in [(0,"Dòng"),(1,"Trước đoạn"),(2,"Sau đoạn")] {
            let edit_for=|n|match kind{0=>SpacingEdit::Line(n),1=>SpacingEdit::Before(n),_=>SpacingEdit::After(n)};
            let allowed=paragraph.is_ok()&&target.as_ref().is_some_and(|(p,i,_,_)|word.can_space(*p,*i,edit_for(if kind==0{240}else{0})).is_ok());
            let current=target.as_ref().and_then(|(p,i,_,_)| {
                let s=word.styles.paragraph(word.parts.get(*p)?.paragraphs.get(*i)?).spacing?;
                match kind{0=>s.auto_line(),1=>s.before(),_=>s.after()}
            });
            let label=match (kind,current) {
                (0,Some(n))=>format!("Dòng {:.2}",n as f32/240.),
                (_,Some(n))=>format!("{title} {} pt",n as f32/20.),
                _=>title.into(),
            };
            ui.add_enabled_ui(allowed,|ui|{
                let menu=ui.menu_button(label,|ui|{
                    let line_choices=[(240,"1"),(276,"1,15"),(360,"1,5"),(480,"2")];
                    let gap_choices=[(0,"0 pt"),(60,"3 pt"),(120,"6 pt"),(160,"8 pt"),(240,"12 pt"),(360,"18 pt"),(480,"24 pt")];
                    let choices:&[(u16,&str)]=if kind==0{&line_choices}else{&gap_choices};
                    for &(n,label) in choices {
                        let item=ui.selectable_label(current==Some(n),label);
                        #[cfg(test)]
                        ui.ctx().data_mut(|d|d.insert_temp(Id::new(("word-spacing-choice",id,kind,n)),item.rect));
                        if item.clicked(){
                            let (p,i,_,_)=target.as_ref().unwrap();
                            match word.space_paragraph(*p,*i,edit_for(n)){Ok(changed)=>{*dirty|=changed;word.tool_notice.clear()},Err(e)=>word.tool_notice=e}
                            ui.close_menu();
                        }
                    }
                });
                #[cfg(test)]
                ui.ctx().data_mut(|d|d.insert_temp(Id::new(("word-spacing-menu",id,kind)),menu.response.rect));
                menu.response.on_hover_text("Chỉ đổi thuộc tính khoảng cách đã chọn; xem trước gần đúng.");
            }).response.on_disabled_hover_text("Đặt con trỏ trong đoạn đơn giản; khoảng cách tự động/phức tạp được giữ nguyên.");
        }
        ui.weak("Bôi đen để định dạng chữ; đặt con trỏ để căn hoặc giãn đoạn. Xem trước gần đúng.");
    });
}
fn word_paragraph_editor(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    id: u64,
    part: usize,
    idx: usize,
    zoom: f32,
    grid: bool,
    dirty: &mut bool,
) {
    let reveal = word.reveal_split_focus == Some((part, idx, grid));
    if reveal {
        word.reveal_split_focus = None;
    }
    let p = &word.parts[part].paragraphs[idx];
    let styles = &word.styles;
    let effective = styles.paragraph(p);
    let align = match effective.alignment {
        Some(crate::composer::Align::Center) => egui::Align::Center,
        Some(crate::composer::Align::Right) => egui::Align::Max,
        _ => egui::Align::Min,
    };
    let spacing = effective.spacing.as_ref();
    let gap = |n: Option<u16>| {
        if effective.contextual {
            0.
        } else {
            n.map_or(0., |v| (v as f32 * zoom / 15.).clamp(0., 96. * zoom))
        }
    };
    let before = gap(spacing.and_then(|s| s.before()));
    let after = gap(spacing.and_then(|s| s.after()));
    let widget = Id::new(("word-paragraph", id, part, idx, grid));
    let previous =
        TextEdit::load_state(ui.ctx(), widget).and_then(|state| state.cursor.char_range());
    let selection = if ui.memory(|m| m.has_focus(widget)) {
        previous.map(|r| {
            let a = r.primary.index;
            let b = r.secondary.index;
            a.min(b)..a.max(b)
        })
    } else {
        None
    };
    // Egui inserts the newline into the temporary text buffer. A soft
    // line break (Shift+Enter) is not a paragraph and must not be converted.
    let soft_break=ui.memory(|m|m.has_focus(widget))&&ui.input(|i|i.events.iter().any(|e|matches!(e,egui::Event::Key{key:Key::Enter,pressed:true,modifiers,..} if *modifiers==Modifiers::SHIFT)));
    let original = p.plain();
    if let Some(range) = word.body_range {
        let highlight = if part == 0 && !grid && (range.start.0..=range.end.0).contains(&idx) {
            Some(
                (if idx == range.start.0 {
                    range.start.1
                } else {
                    0
                })..(if idx == range.end.0 {
                    range.end.1
                } else {
                    original.chars().count()
                }),
            )
        } else {
            None
        };
        let mut job = imported_run_job(
            ui,
            p,
            styles,
            None,
            None,
            highlight,
            ui.available_width().max(40.),
            zoom,
        );
        job.halign = align;
        if before > 0. {
            ui.add_space(before);
        }
        ui.label(job);
        if after > 0. {
            ui.add_space(after);
        }
        return;
    }
    // Only consume a single unmodified boundary key from the focused editor.
    // Defer mutation until all table/group widgets have been rendered.
    if let Some(r) = selection.as_ref() {
        let key = ui.input(|i| {
            let mut keys = i.events.iter().filter_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if *modifiers == egui::Modifiers::NONE => Some(*key),
                _ => None,
            });
            let k = keys.next()?;
            if keys.next().is_some()
                || i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Text(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Ime(_)
                            | egui::Event::PointerButton { .. }
                    )
                })
            {
                return None;
            }
            Some(k)
        });
        let break_pos = match key {
            Some(Key::Backspace) if r.is_empty() => r.start.checked_sub(1),
            Some(Key::Delete) if r.is_empty() => Some(r.start),
            Some(Key::Backspace | Key::Delete) if r.len() == 1 => Some(r.start),
            _ => None,
        }
        .filter(|&i| original.chars().nth(i) == Some('\n'));
        if let (Some(position), Some(key)) = (break_pos, key) {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                word.pending_break_delete = Some((part, idx, position, grid));
            }
        }
        let first = match key {
            Some(Key::Backspace) if r.is_empty() && r.start == 0 => idx.checked_sub(1),
            Some(Key::Delete) if r.is_empty() && r.start == original.chars().count() => Some(idx),
            _ => None,
        };
        if let (Some(first), Some(key)) = (first, key) {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
                word.pending_join = Some((part, first, idx, grid));
            }
        }
    }
    let mut text = original.clone();
    let mut layouter = |ui: &Ui, value: &str, width: f32| {
        let line_height = |font: &FontId| {
            spacing.and_then(|s| s.preview_height(ui.fonts(|f| f.row_height(font)), zoom))
        };
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = width;
        // Justification is approximate, not the Word layout engine.
        job.justify = effective.alignment == Some(crate::composer::Align::Justify);
        let preview = if value == original {
            None
        } else {
            p.proposed_texts(value, selection.clone(), None).ok()
        };
        if value != original && preview.is_none() {
            job.append(
                value,
                0.,
                TextFormat {
                    font_id: FontId::proportional(16. * zoom),
                    line_height: line_height(&FontId::proportional(16. * zoom)),
                    color: Color32::BLACK,
                    ..Default::default()
                },
            );
        } else {
            job = imported_run_job(ui, p, styles, preview.as_deref(), None, None, width, zoom);
        }
        ui.fonts(|fonts| fonts.layout_job(job))
    };
    let width = ui.available_width().max(40.);
    if before > 0. {
        ui.add_space(before);
    }
    let response = ui
        .scope(|ui| {
            ui.visuals_mut().extreme_bg_color = Color32::WHITE;
            TextEdit::multiline(&mut text)
                .id(widget)
                .desired_rows(1)
                .desired_width(width)
                .margin(Margin::symmetric(
                    (4. * zoom).round() as i8,
                    (2. * zoom).round() as i8,
                ))
                .horizontal_align(align)
                .font(FontId::proportional(16. * zoom))
                .text_color(Color32::BLACK)
                .layouter(&mut layouter)
                .show(ui)
        })
        .inner;
    if reveal {
        response.response.scroll_to_me(Some(egui::Align::Center));
    }
    if after > 0. {
        ui.add_space(after);
    }
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            Id::new(("word-paragraph-rect", id, part, idx, grid)),
            response.response.rect,
        );
        if grid {
            d.insert_temp(Id::new(("grid-test", id, part, idx, 0usize)), widget);
        }
    });
    if response.response.has_focus() {
        ui.ctx().data_mut(|d| {
            d.insert_temp(Id::new(("doc-editor-focus", id)), response.response.id);
            d.remove::<usize>(Id::new(("word-fragment-active", id)));
        });
    }
    if response.response.has_focus() || response.response.clicked() {
        let target = response.cursor_range.map(|r| {
            let a = r.primary.ccursor.index;
            let b = r.secondary.ccursor.index;
            (part, idx, a.min(b)..a.max(b), grid)
        });
        if target != word.format_target {
            word.format_target = target;
            ui.ctx().request_repaint();
        }
    }
    if response.response.changed() {
        word.clear_body_range();
        word.format_target = None;
        // Compare the exact previous selection against the new buffer.
        // Existing soft breaks are not a new Enter or paste.
        let before = original.chars().collect::<Vec<_>>();
        let after = text.chars().collect::<Vec<_>>();
        let exact = selection.clone().filter(|r| {
            r.start <= r.end
                && r.end <= before.len()
                && after.len() >= r.start + before.len() - r.end
                && before[..r.start] == after[..r.start]
                && before[r.end..] == after[after.len() - (before.len() - r.end)..]
        });
        if let Some(r) = exact {
            let insert = after[r.start..after.len() - (before.len() - r.end)]
                .iter()
                .collect::<String>();
            if insert.contains(['\r', '\n']) && (!soft_break || insert == "\n") {
                word.pending_split = Some((part, idx, r, grid, insert, soft_break));
                return;
            }
        }
        if soft_break {
            word.tool_notice = "Không xác định được vùng ngắt dòng mềm; giữ nguyên".into();
            let mut state = response.state;
            state.cursor.set_char_range(previous);
            state.store(ui.ctx(), widget);
            return;
        }
        match word.edit_paragraph(
            part,
            idx,
            text,
            selection,
            response.cursor_range.map(|r| r.primary.ccursor.index),
        ) {
            Ok(changed) => {
                *dirty |= changed;
                if changed {
                    word.tool_notice.clear();
                }
            }
            Err(e) => {
                word.tool_notice = e;
                let mut state = response.state;
                state.cursor.set_char_range(previous);
                state.store(ui.ctx(), widget);
            }
        }
    }
}
// Empty paragraphs are not automatically rewritten on open, preview or Save.
// A concrete click makes a verified blank run, then normal typing uses the
// existing continuous editor and its undo history.
fn word_empty_button(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    _id: u64,
    part: usize,
    idx: usize,
    grid: bool,
) -> bool {
    if word.body_range.is_some() || !word.can_prepare_empty(part, idx) {
        return false;
    }
    let button = ui.button("Nhập vào đoạn trống").on_hover_text(
        "Tạo đúng một mảnh chữ trống trong XML gốc; giữ nguyên định dạng và vùng khác.",
    );
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            Id::new(("word-empty-button", _id, part, idx, grid)),
            button.rect,
        )
    });
    if button.clicked() {
        word.pending_empty = Some((part, idx, grid));
    }
    true
}
fn word_cell_paragraph(
    ui: &mut Ui,
    word: &mut crate::word::WordDoc,
    id: u64,
    part: usize,
    idx: usize,
    zoom: f32,
    dirty: &mut bool,
) {
    if word_empty_button(ui, word, id, part, idx, true) {
        return;
    }
    let p = &word.parts[part].paragraphs[idx];
    if word.locked_reason.is_some() || !p.editable() || word.body_range.is_some() {
        let plain = p.plain();
        if !plain.is_empty() || p.has_picture || p.has_equation {
            imported_readonly_label(ui, word, part, p, None, zoom);
        }

        ui.weak("Chỉ đọc · giữ nguyên");
        return;
    }
    if !word.show_runs && p.continuous_editable() {
        word_paragraph_editor(ui, word, id, part, idx, zoom, true, dirty);
        return;
    }
    let runs = p.runs.len();
    for n in 0..runs {
        if word.parts[part].paragraphs[idx].runs[n].soft_break {
            ui.weak("↵ Ngắt dòng mềm");
            continue;
        }
        let mut value = word.parts[part].paragraphs[idx].runs[n].text.clone();
        let width = ui.available_width().max(40.);
        let response = ui.add(
            TextEdit::singleline(&mut value)
                .id_salt(("grid-run", id, part, idx, n))
                .desired_width(width)
                .font(FontId::proportional(14. * zoom)),
        );
        #[cfg(test)]
        ui.ctx().data_mut(|data| {
            data.insert_temp(Id::new(("grid-test", id, part, idx, n)), response.id)
        });
        if response.changed() {
            match word.edit_run(part, idx, n, value) {
                Ok(changed) => *dirty |= changed,
                Err(e) => word.tool_notice = e,
            }
        }
    }
}

fn composer_view(
    ctx: &Context,
    doc: &mut crate::composer::Composer,
    id: u64,
    zoom: f32,
    dirty: &mut bool,
) {
    use crate::composer::{Align as PAlign, Block, COLORS, FONTS, HfKind, Paper, SIZES, Target};
    // A functional ribbon, acting on the active paragraph, cell or header/footer.
    TopBottomPanel::top("docs_ribbon").frame(Frame::new().fill(ctx.style().visuals.panel_fill).inner_margin(Margin::symmetric(12,6))).show(ctx,|ui|{
        ui.horizontal_wrapped(|ui|{
            for (i,label) in ["Trang đầu","Chèn","Bố trí"].into_iter().enumerate(){
                ui.selectable_value(&mut doc.ribbon,i,label);
            }
            ui.separator();
            if ui.add_enabled(doc.can_undo(),Button::new("↶ Hoàn tác")).clicked(){*dirty|=doc.undo();}
            if ui.add_enabled(doc.can_redo(),Button::new("↷ Làm lại")).clicked(){*dirty|=doc.redo();}
            // Preserve the model-level undo history even across successful saves.
            let redo=ctx.input_mut(|i|i.consume_key(Modifiers::COMMAND|Modifiers::SHIFT,Key::Z));
            if redo{*dirty|=doc.redo();}else if ctx.input_mut(|i|i.consume_key(Modifiers::COMMAND,Key::Z)){*dirty|=doc.undo();}
            ui.separator();
            let active=match doc.active{Target::Paragraph(n)=>format!("Đoạn {}",n+1),Target::Cell(n,j)=>format!("Bảng {} · ô {}",n+1,j+1),Target::Equation(n)=>format!("Công thức {}",n+1),Target::Picture(n)=>format!("Ảnh {}",n+1),Target::PageBreak(n)=>format!("Ngắt trang {}",n+1),Target::Header=>"Đầu trang".into(),Target::Footer=>"Chân trang thường".into(),Target::FirstHeader=>"Đầu trang đầu".into(),Target::FirstFooter=>"Chân trang đầu".into(),Target::SectionBreak(n)=>format!("Ngắt phần {}",n+1),Target::SectionHf(_,k)=>match k{crate::composer::HfKind::Header=>"Đầu trang phần".into(),crate::composer::HfKind::Footer=>"Chân trang phần".into(),crate::composer::HfKind::FirstHeader=>"Đầu trang đầu phần".into(),crate::composer::HfKind::FirstFooter=>"Chân trang đầu phần".into()}};
            ui.weak(format!("Đang định dạng: {active}"));
        });
        if !doc.state.sections.is_empty(){
            ui.horizontal_wrapped(|ui|{
                let order=doc.state.section_order();
                ui.label("Phần đang chỉnh:");
                for (n,sid) in order.into_iter().enumerate(){
                    let button=ui.selectable_label(doc.active_section()==sid,format!("Phần {}",n+1));
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("section-select",id,n)),button.rect));
                    if button.clicked(){
                        if let Some(i)=(0..doc.state.blocks.len()).find(|&i|doc.state.section_at(i)==sid){doc.active=doc.state.target_for_block(i);doc.selection=None;ctx.memory_mut(|m|{if let Some(f)=m.focused(){m.surrender_focus(f);}});}
                    }
                }
            });
        }
        ui.separator();
        match doc.ribbon {
            0 if matches!(doc.active,Target::SectionBreak(_))=>{ui.weak("Ngắt phần giữ bố cục và đầu/chân riêng; dùng Hoàn tác để bỏ ngắt vừa chèn.");}
            0 if matches!(doc.active,Target::PageBreak(_))=>{ui.weak("Chọn Xóa khối trong Chèn để bỏ ngắt trang.");}
            0 if matches!(doc.active,Target::Picture(_))=>{ui.weak("Chỉnh kích thước ảnh trong khối ảnh; định dạng chữ không áp dụng cho ảnh.");}
            0 if matches!(doc.active,Target::Equation(_))=>{ui.weak("Chỉnh nội dung Equation trong ô công thức; định dạng chữ thường không áp dụng cho Equation.");}
            0 => {
                let before=doc.format();let mut f=before;let mut clear=false;
                ui.horizontal_wrapped(|ui|{
                    ComboBox::from_id_salt(("font",id)).selected_text(FONTS[f.font]).width(140.).show_ui(ui,|ui|{for (i,name) in FONTS.iter().enumerate(){ui.selectable_value(&mut f.font,i,*name);}});
                    ComboBox::from_id_salt(("size",id)).selected_text(format!("{}",f.size)).width(48.).show_ui(ui,|ui|{for size in SIZES{ui.selectable_value(&mut f.size,size,size.to_string());}});
                    if ui.add(Button::new(RichText::new("B").strong()).selected(f.bold)).clicked(){f.bold=!f.bold;}
                    if ui.add(Button::new(RichText::new("I").italics()).selected(f.italic)).clicked(){f.italic=!f.italic;}
                    if ui.add(Button::new(RichText::new("U").underline()).selected(f.underline)).clicked(){f.underline=!f.underline;}
                    if ctx.input_mut(|i|i.consume_key(Modifiers::COMMAND,Key::B)){f.bold=!f.bold;}
                    if ctx.input_mut(|i|i.consume_key(Modifiers::COMMAND,Key::I)){f.italic=!f.italic;}
                    if ctx.input_mut(|i|i.consume_key(Modifiers::COMMAND,Key::U)){f.underline=!f.underline;}
                    ui.separator();
                    for (a,label) in [(PAlign::Left,"Trái"),(PAlign::Center,"Giữa"),(PAlign::Right,"Phải"),(PAlign::Justify,"Đều")]{
                        ui.selectable_value(&mut f.align,a,label);
                    }
                    ComboBox::from_id_salt(("spacing",id)).selected_text(format!("Dòng {}",f.spacing as f32/240.)).show_ui(ui,|ui|{for (n,l) in [(240,"1"),(276,"1,15"),(360,"1,5"),(480,"2")]{ui.selectable_value(&mut f.spacing,n,l);}});
                    ComboBox::from_id_salt(("color",id)).selected_text(COLORS[f.color].0).show_ui(ui,|ui|{for (i,(n,_)) in COLORS.iter().enumerate(){ui.selectable_value(&mut f.color,i,*n);}});
                    if ui.button("Xóa định dạng").clicked(){f=crate::composer::Format::default();clear=true;}
                });
                if f!=before||clear{*dirty|=doc.apply_ribbon(before,f,clear);}
                let selected=doc.selection.as_ref().map_or(0,|r|r.end.saturating_sub(r.start));
                ui.weak(if selected>0 {format!("Đang chọn {selected} ký tự · định dạng chữ theo vùng chọn; căn đoạn/giãn dòng áp dụng cả đoạn.")}else{"Chọn chữ để định dạng từng vùng; không chọn thì áp dụng cả đoạn/ô. Phông xem trước dùng phông cài sẵn.".into()});
            }
            1 => {
                ui.horizontal_wrapped(|ui|{
                    if ui.button("+ Đoạn").clicked(){*dirty|=doc.insert_para();}
                    let eq_button=ui.button("Chèn công thức");
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("eq-insert",id)),eq_button.rect));
                    if eq_button.clicked(){*dirty|=doc.insert_equation();}
                    let pic_button=ui.button("Chèn ảnh");
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("pic-insert",id)),pic_button.rect));
                    if pic_button.clicked(){doc.request_picture=true;}
                    let break_button=ui.button("Ngắt trang").on_hover_text("Ngắt trang sau khối đang chọn");
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("break-insert",id)),break_button.rect));
                    if break_button.clicked(){*dirty|=doc.insert_page_break();}
                    let section_button=ui.add_enabled(matches!(doc.active,Target::Paragraph(_)|Target::Cell(_,_)|Target::Picture(_)|Target::Equation(_)|Target::PageBreak(_)),Button::new("Ngắt phần")).on_hover_text("Phần sau bắt đầu trang mới; đầu/chân và bố cục được sao chép độc lập.");
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("section-insert",id)),section_button.rect));
                    if section_button.clicked(){*dirty|=doc.insert_section_break();}
                    ui.separator();ui.label("Bảng:");
                    ui.add(DragValue::new(&mut doc.rows).range(1..=20).suffix(" hàng"));
                    ui.add(DragValue::new(&mut doc.cols).range(1..=12).suffix(" cột"));
                    if ui.button("Chèn bảng").clicked(){*dirty|=doc.insert_table(doc.rows,doc.cols);}
                    ui.separator();
                    let regular_h=ui.button("Đầu trang");
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"regular-header")),regular_h.rect));
                    if regular_h.clicked(){*dirty|=doc.select_header();}
                    let regular_f=ui.button("Chân trang");
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"regular-footer")),regular_f.rect));
                    if regular_f.clicked(){*dirty|=doc.select_footer();}
                    if ui.add_enabled(!doc.active_props().linked(HfKind::Footer),Button::new("Số trang").selected(doc.effective_number(HfKind::Footer))).on_hover_text("Bỏ liên kết chân trang trước khi thay đổi trường PAGE riêng.").clicked(){*dirty|=doc.toggle_page_number();}
                    ui.separator();
                    if ui.add_enabled(matches!(doc.active,Target::Paragraph(_)|Target::Cell(_,_)|Target::Equation(_)|Target::Picture(_)|Target::PageBreak(_)),Button::new("Xóa khối")).on_hover_text("Xóa đoạn, bảng, ảnh, công thức hoặc ngắt trang đang chọn; có thể hoàn tác").clicked(){*dirty|=doc.delete_block();}
                });
                ui.horizontal_wrapped(|ui|{
                    let first=ui.add(Button::new("Trang đầu khác").selected(doc.active_props().different_first));
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"first")),first.rect));
                    if first.clicked(){*dirty|=doc.toggle_different_first();}
                    let h=ui.add_enabled(doc.active_props().different_first,Button::new("Đầu trang đầu"));
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"header")),h.rect));
                    if h.clicked(){*dirty|=doc.select_first_header();}
                    let f=ui.add_enabled(doc.active_props().different_first,Button::new("Chân trang đầu"));
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"footer")),f.rect));
                    if f.clicked(){*dirty|=doc.select_first_footer();}
                    let num=ui.add_enabled(doc.active_props().different_first&&!doc.active_props().linked(HfKind::FirstFooter),Button::new("Số trang đầu").selected(doc.effective_number(HfKind::FirstFooter)));
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"number")),num.rect));
                    if num.clicked(){*dirty|=doc.toggle_first_page_number();}
                    ui.separator();ui.label("Bắt đầu từ:");
                    let mut start=doc.active_props().page_start;
                    if ui.add(DragValue::new(&mut start).range(0..=999999)).changed(){*dirty|=doc.set_page_start(start);}
                    let plus=ui.button("+1");
                    #[cfg(test)]
                    ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"plus")),plus.rect));
                    if plus.clicked(){*dirty|=doc.set_page_start(doc.active_props().page_start.saturating_add(1));}
                    if doc.state.section_order().first()!=Some(&doc.active_section()){
                        let cont=ui.add(Button::new("Nối số phần trước").selected(!doc.active_props().restart_numbering));
                        #[cfg(test)]
                        ctx.data_mut(|d|d.insert_temp(Id::new(("hf-action",id,"continue")),cont.rect));
                        if cont.clicked(){*dirty|=doc.continue_numbering();}
                        if !doc.active_props().restart_numbering{ui.weak("Số nối tiếp; chỉnh số bắt đầu để đặt lại.");}
                    }
                });
                if doc.state.section_order().first()!=Some(&doc.active_section()){
                    ui.horizontal_wrapped(|ui|{
                        ui.label("Liên kết phần trước:");
                        for (k,label) in [(HfKind::Header,"Đầu"),(HfKind::Footer,"Chân"),(HfKind::FirstHeader,"Đầu trang đầu"),(HfKind::FirstFooter,"Chân trang đầu")]{
                            let sid=doc.active_section();
                            let linked=doc.active_props().linked(k);
                            let allowed=doc.state.can_link(sid,k);
                            let button=ui.add_enabled(allowed,Button::new(label).selected(linked))
                                .on_disabled_hover_text("Không liên kết: nội dung, định dạng hoặc PAGE khác phần trước. Giữ nguyên dữ liệu.")
                                .on_hover_text(if linked{"Bỏ liên kết: sao chép nội dung, định dạng và PAGE thành phần riêng."}else{"Liên kết: các phần dùng chung nội dung; sửa chữ sẽ thay đổi cả nguồn liên kết."});
                            #[cfg(test)]
                            ctx.data_mut(|d|d.insert_temp(Id::new(("hf-link",id,k)),button.rect));
                            if button.clicked(){*dirty|=doc.toggle_hf_link(k);}
                        }
                    });
                    if HfKind::ALL.iter().any(|&k|doc.active_props().linked(k)){
                        ui.weak("Đang liên kết: sửa chữ/định dạng sẽ cập nhật phần nguồn. Bỏ liên kết để chỉnh riêng hoặc đổi PAGE.");
                    }
                }
                ui.weak(if doc.active_props().different_first {"Trang đầu dùng đầu/chân riêng; các trang sau dùng bản thường. PAGE tự cập nhật."}else if doc.active_props().first_header.is_some()||doc.active_props().first_footer.is_some(){"Đầu/chân riêng được giữ trong DOCX nhưng đang ẩn; bật Trang đầu khác để hiện lại."}else{"Chèn thật vào DOCX: bảng, ảnh, Equation, ngắt trang, đầu/chân trang và PAGE."});
            }
            _ => {
                let mut paper=doc.active_props().paper;let mut landscape=doc.active_props().landscape;let mut margin=doc.active_props().margin;
                ui.horizontal_wrapped(|ui|{
                    ComboBox::from_id_salt(("paper",id)).selected_text(match paper{Paper::A4=>"A4",Paper::A5=>"A5",Paper::Letter=>"Letter"}).show_ui(ui,|ui|{for (v,n) in [(Paper::A4,"A4"),(Paper::A5,"A5"),(Paper::Letter,"Letter")]{ui.selectable_value(&mut paper,v,n);}});
                    ui.selectable_value(&mut landscape,false,"Dọc");ui.selectable_value(&mut landscape,true,"Ngang");
                    ComboBox::from_id_salt(("margin",id)).selected_text(match margin{720=>"Lề hẹp",2160=>"Lề rộng",_=>"Lề thường"}).show_ui(ui,|ui|{for (m,n) in [(720,"Hẹp 1,27 cm"),(1440,"Thường 2,54 cm"),(2160,"Rộng 3,81 cm")]{ui.selectable_value(&mut margin,m,n);}});
                });
                if (paper,landscape,margin)!=(doc.active_props().paper,doc.active_props().landscape,doc.active_props().margin){*dirty|=doc.set_layout(paper,landscape,margin);}
                ui.weak("Khổ giấy, hướng và lề đúng tỉ lệ. Tự phân trang theo khối chỉ là xem trước.");
            }
        }
        if let Target::Cell(i,j)=doc.active {
            if let Some(Block::Table(t))=doc.state.blocks.get(i) {
                let (r,c)=(j/t.cols,j%t.cols);
                let dimensions=(t.rows,t.cols);
                ui.separator();
                ui.horizontal_wrapped(|ui|{
                    ui.label(format!("Bảng {} × {} · hàng {}, cột {}",dimensions.0,dimensions.1,r+1,c+1));
                    for (action,label) in crate::composer::TableAction::ALL {
                        let button=ui.button(label).on_hover_text(match action {
                            crate::composer::TableAction::DeleteRow|crate::composer::TableAction::DeleteCol=>"Chỉ xóa khi không còn nội dung; có thể hoàn tác.",
                            crate::composer::TableAction::MergeRight=>"Gộp ngang hai ô cùng chiều cao; giữ chữ và định dạng.",
                            crate::composer::TableAction::MergeDown=>"Gộp dọc hai ô cùng chiều rộng; giữ chữ và định dạng.",
                            crate::composer::TableAction::Split=>"Khôi phục các ô gốc và toàn bộ nội dung.",
                            _=>"Chèn hàng/cột cạnh ô đang chọn.",
                        });
                        #[cfg(test)]
                        ctx.data_mut(|d|d.insert_temp(Id::new(("table-action",id,label)),button.rect));
                        if button.clicked() {
                            match doc.table_edit(action) {
                                Ok(changed)=> {
                                    *dirty|=changed;
                                    doc.table_message.clear();
                                    ctx.memory_mut(|m| {if let Some(f)=m.focused(){m.surrender_focus(f);}});
                                }
                                Err(e)=>doc.table_message=e,
                            }
                        }
                    }
                });
                if !doc.table_message.is_empty(){ui.colored_label(Color32::DARK_RED,&doc.table_message);}
            }
        }
    });
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter)) {
        *dirty |= doc.insert_page_break();
    }
    if std::mem::take(&mut doc.reset_body_focus) {
        ctx.memory_mut(|m| {
            if let Some(f) = m.focused() {
                m.surrender_focus(f);
            }
        });
    }
    let bg = if ctx.style().visuals.dark_mode {
        Color32::from_rgb(15, 22, 34)
    } else {
        Color32::from_rgb(229, 236, 247)
    };
    CentralPanel::default().frame(Frame::new().fill(bg).inner_margin(10)).show(ctx,|ui|{
        let scale=zoom.max(0.1)/15.;
        let geometry=|p:&crate::composer::SectionProps|{
            let (tw,th)=p.width_height();let w=tw as f32*scale;let h=th as f32*scale;let m=p.margin as f32*scale;
            (w,h,m,(w-2.*m).max(30.),(h-2.*m).max(30.))
        };
        let content_w=geometry(doc.active_props()).3;
        if doc.preview_geometry!=Some((content_w,zoom)) || doc.preview_heights.len()!=doc.state.blocks.len(){
            doc.preview_geometry=Some((content_w,zoom));
            doc.preview_heights=doc.state.blocks.iter().enumerate().map(|(i,b)|estimate_block(b,geometry(doc.state.section(doc.state.section_at(i))).3,zoom)).collect();
        }
        let lines:Vec<_>=doc.state.blocks.iter().enumerate().map(|(i,b)|match b{
            Block::Paragraph(p)=>composer_lines(ui,p,geometry(doc.state.section(doc.state.section_at(i))).3,zoom),
            _=>vec![],
        }).collect();
        let plan=doc.state.preview_pages_with_lines(&doc.preview_heights,&lines,|sid|geometry(doc.state.section(sid)).4);
        #[cfg(test)]
        ctx.data_mut(|d|d.insert_temp(Id::new(("composer-plan",id)),plan.clone()));
        let mut pending_fragment=None;
        let mut measured=doc.preview_heights.clone();
        doc.picture_textures.retain(|i,(bytes,_)|matches!(doc.state.blocks.get(*i),Some(Block::Picture(p)) if std::sync::Arc::ptr_eq(bytes,&p.rgba)));
        let mut remove_break=None;
        ui.horizontal_wrapped(|ui|{
            let (tw,th)=doc.active_props().width_height();
            ui.weak(format!("{} trang xem trước · phần đang chỉnh {:.1} × {:.1} cm · lề {:.2} cm",plan.len(),tw as f32*2.54/1440.,th as f32*2.54/1440.,doc.active_props().margin as f32*2.54/1440.));
            ui.weak("Thân bài: Enter tạo đoạn · Shift+Enter xuống dòng mềm. Ô bảng và đầu/chân trang chỉnh theo khối; Word có thể phân trang lại.");
            if !doc.body_notice.is_empty(){ui.colored_label(Color32::DARK_RED,&doc.body_notice);}
            if plan.iter().any(|p|!p.fragments.is_empty()){ui.weak("Đoạn dài: chọn và sửa chữ trong từng trang; chưa chọn xuyên trang.");}
        });
        let sid=doc.active_section();
        if plan.iter().filter(|p|p.section==sid).count()==1 && doc.active_props().different_first && crate::composer::State::hf_kind(doc.active).is_some_and(|k|!k.first()){
            ui.group(|ui|{
                ui.label(if crate::composer::State::hf_kind(doc.active).unwrap().header(){"Đầu trang thường (từ trang 2 của phần)"}else{"Chân trang thường (từ trang 2 của phần)"});
                let target=doc.active;let width=ui.available_width().min(650.);
                edit_composer_para(ui,doc,target,id,zoom,width,dirty);
            });
        }
        ScrollArea::both().id_salt(("composer",id)).show(ui,|ui|{
            ui.vertical_centered(|ui|{
                ui.add_space(6.);
                for (page_no,page) in plan.iter().enumerate(){
                    let (page_w,page_h,margin,content_w,body_h)=geometry(doc.state.section(page.section));
                    ui.push_id(("page",page_no),|ui|{
                        ui.horizontal_wrapped(|ui|{
                            let section_n=doc.state.section_order().iter().position(|&s|s==page.section).unwrap_or(0)+1;
                            ui.weak(format!("Trang {} · Phần {}",page_no+1,section_n));
                            if let Some(i)=page.section_start{if ui.selectable_label(doc.active==Target::SectionBreak(i),"Ngắt phần (trang mới)").clicked(){doc.active=Target::SectionBreak(i);doc.selection=None;}ui.weak("Bỏ bằng Hoàn tác để không mất đầu/chân riêng.");}
                            if let Some(i)=page.manual_start{
                                if ui.selectable_label(doc.active==Target::PageBreak(i),"Ngắt trang thủ công").clicked(){doc.active=Target::PageBreak(i);doc.selection=None;}
                                if ui.button("Bỏ ngắt trang").on_hover_text("Nối trang với trang trước; có thể hoàn tác").clicked(){remove_break=Some(i);}
                            }
                        });
                        let paper_painter=ui.painter().clone();
                        let paper_shape=paper_painter.add(egui::Shape::Noop);
                        let page_response=Frame::new().stroke(Stroke::new(1.0_f32,Color32::from_gray(210))).show(ui,|ui|{
                            ui.set_min_width(page_w);ui.set_max_width(page_w);
                            ui.visuals_mut().override_text_color=Some(Color32::from_rgb(32,43,54));
                            ui.horizontal_top(|ui|{
                                ui.spacing_mut().item_spacing.x=0.;
                                ui.add_space(margin);
                                ui.vertical(|ui|{
                                    ui.set_min_width(content_w);ui.set_max_width(content_w);
                                    let top=ui.cursor().min.y;
                                    let header=doc.state.page_hf(page,true);
                                    if doc.state.para(header).is_some(){
                                        ui.add_space((360.0*scale).min(margin*0.45));
                                        ui.label(RichText::new(if crate::composer::State::hf_kind(header).is_some_and(|k|k.first()){"ĐẦU TRANG ĐẦU"}else{"ĐẦU TRANG"}).size((10.*zoom).max(6.)).color(Color32::DARK_GRAY));
                                        if let Some(k)=crate::composer::State::hf_kind(header){if doc.state.section(page.section).linked(k){let source=doc.state.hf_source(page.section,k);let n=doc.state.section_order().iter().position(|&sid|sid==source).unwrap_or(0)+1;ui.label(RichText::new(format!("Liên kết phần {n} · sửa chung")).size((10.*zoom).max(6.)).color(BLUE));}}
                                        edit_composer_para_instance(ui,doc,header,id,zoom,content_w,dirty,Some(page_no));
                                    }
                                    let used=ui.cursor().min.y-top;ui.add_space((margin-used).max(0.));
                                    let body_top=ui.cursor().min.y;
                                    for &i in &page.blocks{
                                        if i>=doc.state.blocks.len(){continue;}
                                        let y=ui.cursor().min.y;
                                        if let Some(range)=page.fragments.get(&i){
                                            edit_composer_fragment(ui,doc,id,i,range.clone(),false,zoom,content_w,&mut pending_fragment);
                                        }else{
                                            if let Some(p)=doc.state.para(Target::Paragraph(i)){
                                                let len=p.text.chars().count();
                                                edit_composer_fragment(ui,doc,id,i,0..len,true,zoom,content_w,&mut pending_fragment);
                                            }else{
                                                edit_composer_block(ui,doc,id,i,zoom,content_w,dirty);
                                            }
                                            measured[i]=(ui.cursor().min.y-y).max(1.);
                                        }
                                    }
                                    let used=ui.cursor().min.y-body_top;
                                    #[cfg(test)]
                                    ctx.data_mut(|d|d.insert_temp(Id::new(("page-overflow",id,page_no)),used-body_h));
                                    if used>body_h+1.{ui.weak("Khối vượt vùng nội dung; không cắt mất khi xem.");}
                                    ui.add_space((body_h-used).max(0.));
                                    let footer=doc.state.page_hf(page,false);
                                    if doc.state.para(footer).is_some(){
                                        ui.label(RichText::new(if crate::composer::State::hf_kind(footer).is_some_and(|k|k.first()){"CHÂN TRANG ĐẦU"}else{"CHÂN TRANG"}).size((10.*zoom).max(6.)).color(Color32::DARK_GRAY));
                                        if let Some(k)=crate::composer::State::hf_kind(footer){if doc.state.section(page.section).linked(k){let source=doc.state.hf_source(page.section,k);let n=doc.state.section_order().iter().position(|&sid|sid==source).unwrap_or(0)+1;ui.label(RichText::new(format!("Liên kết phần {n} · sửa chung")).size((10.*zoom).max(6.)).color(BLUE));}}
                                        edit_composer_para_instance(ui,doc,footer,id,zoom,content_w,dirty,Some(page_no));
                                    }
                                    if doc.state.show_number(page){ui.vertical_centered(|ui|{ui.label(RichText::new(page.number.to_string()).size((12.*zoom).max(7.)));});}
                                    let used=ui.cursor().min.y-top;ui.add_space((page_h-used).max(0.));
                                });
                                ui.add_space(margin);
                            });
                        });
                        let visible=page_response.response.rect.intersect(paper_painter.clip_rect());
                        if visible.is_positive(){paper_painter.set(paper_shape,egui::Shape::rect_filled(visible,0.,Color32::WHITE));}
                        #[cfg(test)]
                        ctx.data_mut(|d|d.insert_temp(Id::new(("page-rect",id,page_no)),page_response.response.rect));
                        #[cfg(not(test))]
                        let _=page_response;
                    });
                    ui.add_space(14.);
                }
                if ui.small_button("+ Đoạn mới").clicked(){*dirty|=doc.insert_para();}
            });
        });
        if let Some(edit)=pending_fragment{
            let result=match edit {
                BodyEdit::Text(edit)=>if doc.edit_fragment(edit.block,edit.range,&edit.expected,edit.text,edit.selection,edit.caret){Ok(())}else{Err("Không thể sửa đoạn: dữ liệu đã thay đổi hoặc vượt giới hạn.".into())},
                BodyEdit::Split {block,range,insert}=>doc.split_body(block,range,&insert),
                BodyEdit::Delete {block,caret,backward}=>doc.body_boundary_delete(block,caret,backward),
            };
            match result {
                Ok(())=>{*dirty=true;doc.body_notice.clear();ctx.memory_mut(|m|{if let Some(f)=m.focused(){m.surrender_focus(f);}});}
                Err(e)=>doc.body_notice=e,
            }
            ctx.request_repaint();
        }
        if let Some(i)=remove_break{
            // Deferred until the layout pass ends so indices remain stable.
            if matches!(doc.state.blocks.get(i),Some(Block::PageBreak)){
                doc.active=Target::PageBreak(i);*dirty|=doc.delete_block();
            }
        }
        if measured.len()==doc.state.blocks.len() && doc.preview_geometry.is_some(){
            if doc.state.preview_pages_with_lines(&measured,&lines,|sid|geometry(doc.state.section(sid)).4)!=plan{ctx.request_repaint();}
            doc.preview_heights=measured;
        }else{doc.preview_heights.clear();ctx.request_repaint();}
    });
}
fn estimate_block(b: &crate::composer::Block, width: f32, zoom: f32) -> f32 {
    use crate::composer::Block;
    let paragraph = |p: &crate::composer::Para, w: f32| {
        let size = p.format.size as f32 * 1.35 * zoom;
        let chars = (w / (size * 0.52).max(1.)).max(1.) as usize;
        let lines = p
            .text
            .split('\n')
            .map(|s| s.chars().count().div_ceil(chars).max(1))
            .sum::<usize>();
        lines as f32 * size * p.format.spacing as f32 / 240. + 12.
    };
    match b {
        Block::Paragraph(p) => paragraph(p, width),
        Block::Table(t) => {
            (0..t.rows)
                .map(|r| {
                    t.runs(r)
                        .iter()
                        .map(|&(c, n)| {
                            let (top, left, h, w) = t.region(r, c);
                            if r != top {
                                return 20. * zoom;
                            }
                            (top..top + h)
                                .map(|a| {
                                    t.cells[a * t.cols + left..a * t.cols + left + w]
                                        .iter()
                                        .map(|p| paragraph(p, width * n as f32 / t.cols as f32))
                                        .sum::<f32>()
                                })
                                .sum::<f32>()
                        })
                        .fold(0., f32::max)
                        + 8.
                })
                .sum::<f32>()
                + 25.
        }
        Block::Equation(_) => 90. + 20. * zoom,
        Block::Picture(p) => {
            let w = (p.width_twips as f32 * zoom / 15.).min(width);
            (w * p.pixels.1 as f32 / p.pixels.0 as f32).min(400.) + 46.
        }
        Block::PageBreak | Block::SectionBreak(_) => 0.,
    }
}
fn edit_composer_block(
    ui: &mut Ui,
    doc: &mut crate::composer::Composer,
    id: u64,
    i: usize,
    zoom: f32,
    width: f32,
    dirty: &mut bool,
) {
    use crate::composer::{Block, Target};
    match &doc.state.blocks[i] {
        Block::Picture(_) => edit_picture_block(ui, doc, id, i, zoom, dirty),
        Block::Equation(_) => edit_equation_block(ui, doc, id, i, zoom, dirty),
        Block::PageBreak | Block::SectionBreak(_) => {}
        Block::Paragraph(_) => {
            edit_composer_para(ui, doc, Target::Paragraph(i), id, zoom, width, dirty)
        }
        Block::Table(t) => {
            let (rows, cols) = (t.rows, t.cols);
            ui.label(
                RichText::new(format!("Bảng {} · {} × {}", i + 1, rows, cols))
                    .small()
                    .color(Color32::DARK_GRAY),
            );
            let runs: Vec<_> = (0..rows)
                .map(|r| {
                    t.runs(r)
                        .into_iter()
                        .map(|(c, _)| t.region(r, c))
                        .collect::<Vec<_>>()
                })
                .collect();
            let column_width = (width / cols as f32).max(50.);
            let mut outlines: std::collections::HashMap<(usize, usize), Rect> =
                std::collections::HashMap::new();
            // Avoid a child scope extending to the scroll area's unbounded
            // height. Reserve exact row geometry and draw merged outlines once.
            let spacing = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing.y = 0.;
            for (r, run) in runs.into_iter().enumerate() {
                let cells = ui
                    .horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.;
                        ui.spacing_mut().item_spacing.y = 4.;
                        let mut cells = vec![];
                        for (top, c, h, n) in run {
                            let cell_width = column_width * n as f32 - 8.;
                            let rect = Frame::new()
                                .inner_margin(4)
                                .show(ui, |ui| {
                                    ui.set_min_width(cell_width);
                                    ui.set_max_width(cell_width);
                                    ui.vertical(|ui| {
                                        ui.set_min_height((18. * zoom).max(12.));
                                        if r == top {
                                            if h > 1 || n > 1 {
                                                ui.weak(format!("Gộp {} × {}", h, n));
                                            }
                                            for a in top..top + h {
                                                for j in c..c + n {
                                                    edit_composer_para(
                                                        ui,
                                                        doc,
                                                        Target::Cell(i, a * cols + j),
                                                        id,
                                                        zoom,
                                                        cell_width,
                                                        dirty,
                                                    );
                                                }
                                            }
                                        } else {
                                            // Continuations are part of the anchor,
                                            // with no duplicate or hidden editor.
                                            ui.weak("↕");
                                        }
                                    });
                                })
                                .response
                                .rect;
                            cells.push((rect, (top, c)));
                        }
                        cells
                    })
                    .inner;
                let bottom = cells
                    .iter()
                    .map(|(rect, _)| rect.bottom())
                    .fold(0., f32::max);
                for (mut rect, key) in cells {
                    rect.max.y = bottom;
                    outlines
                        .entry(key)
                        .and_modify(|old| *old = old.union(rect))
                        .or_insert(rect);
                }
            }
            ui.spacing_mut().item_spacing = spacing;
            let selection = if let Target::Cell(b, j) = doc.active {
                if b == i {
                    let (r, c, _, _) = match &doc.state.blocks[i] {
                        Block::Table(t) => t.region(j / cols, j % cols),
                        _ => unreachable!(),
                    };
                    Some((r, c))
                } else {
                    None
                }
            } else {
                None
            };
            for (key, rect) in outlines {
                ui.painter().rect_stroke(
                    rect,
                    0.,
                    Stroke::new(
                        1.0_f32,
                        if selection == Some(key) {
                            BLUE
                        } else {
                            Color32::GRAY
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
            }
            ui.add_space(6.);
        }
    }
}
fn edit_picture_block(
    ui: &mut Ui,
    doc: &mut crate::composer::Composer,
    id: u64,
    index: usize,
    zoom: f32,
    dirty: &mut bool,
) {
    use crate::composer::{Block, Target};
    let Block::Picture(p) = &doc.state.blocks[index] else {
        return;
    };
    let pic = p.clone();
    let props = doc.state.section(doc.state.section_at(index));
    let (w, h) = props.width_height();
    let margin = props.margin;
    let (w, h) = pic.dimensions(w.saturating_sub(margin * 2), h.saturating_sub(margin * 2));
    let texture = doc
        .picture_textures
        .entry(index)
        .or_insert_with(|| {
            let t = ui.ctx().load_texture(
                format!("doc-image-{id}-{index}"),
                ColorImage::from_rgba_unmultiplied(pic.preview_size, &pic.rgba),
                TextureOptions::LINEAR,
            );
            (pic.rgba.clone(), t)
        })
        .1
        .id();
    let target = Target::Picture(index);
    Frame::new()
        .stroke(Stroke::new(
            1.0_f32,
            if doc.active == target {
                BLUE
            } else {
                Color32::GRAY
            },
        ))
        .inner_margin(7)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Ảnh · {} · {} × {} px",
                            pic.name, pic.pixels.0, pic.pixels.1
                        ))
                        .small(),
                    );
                    if ui.button("Chọn ảnh").clicked() {
                        doc.active = target;
                        doc.selection = None;
                    }
                    let mut cm = pic.width_twips as f32 * 2.54 / 1440.;
                    if ui
                        .add(
                            DragValue::new(&mut cm)
                                .range(0.2..=25.)
                                .speed(0.1)
                                .suffix(" cm"),
                        )
                        .changed()
                    {
                        *dirty |= doc.picture_width(index, (cm * 1440. / 2.54).round() as u32);
                        doc.active = target;
                        doc.selection = None;
                    }
                });
                let width = (w as f32 / 20. * 1.35 * zoom)
                    .min(ui.available_width())
                    .max(8.);
                let height = (width * h as f32 / w as f32).max(1.);
                let scale = (400. / height).min(1.);
                if ui
                    .add(
                        Image::new((texture, vec2(width * scale, height * scale)))
                            .sense(Sense::click()),
                    )
                    .clicked()
                {
                    doc.active = target;
                    doc.selection = None;
                }
                ui.weak(format!(
                    "Kích thước lưu: {:.2} × {:.2} cm · giữ nguyên byte ảnh",
                    w as f32 * 2.54 / 1440.,
                    h as f32 * 2.54 / 1440.
                ));
            });
        });
}

fn edit_equation_block(
    ui: &mut Ui,
    doc: &mut crate::composer::Composer,
    id: u64,
    index: usize,
    zoom: f32,
    dirty: &mut bool,
) {
    use crate::composer::{Block, Target};
    let Block::Equation(source) = &doc.state.blocks[index] else {
        return;
    };
    let mut text = source.clone();
    let target = Target::Equation(index);
    Frame::new()
        .stroke(Stroke::new(
            1.0_f32,
            if doc.active == target {
                BLUE
            } else {
                Color32::GRAY
            },
        ))
        .inner_margin(7)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Công thức Word (Equation)")
                        .strong()
                        .color(Color32::DARK_GRAY),
                );
                let response = ui.add(
                    TextEdit::singleline(&mut text)
                        .id(Id::new(("equation-source", id, index)))
                        .desired_width(ui.available_width())
                        .hint_text("Nhập công thức"),
                );
                if response.clicked() || response.has_focus() {
                    doc.active = target;
                    doc.selection = None;
                }
                if response.changed() {
                    if doc.edit_equation(index, text.clone()) {
                        *dirty = true;
                    } else {
                        ui.colored_label(Color32::DARK_RED, "Công thức vượt giới hạn 4096 byte.");
                    }
                }
                // Templates replace a draft only when the user expressly clicks one.
                ui.horizontal_wrapped(|ui| {
                    ui.weak("Mẫu:");
                    for (label, example) in [
                        ("Phân số", r"\frac{a}{b}"),
                        ("Lũy thừa", "x^{2}"),
                        ("Chỉ số", "v_{0}"),
                        ("Căn", r"\sqrt{x}"),
                        ("Vật lí", r"v_{0}^{2}=\frac{2s}{t}"),
                    ] {
                        if ui
                            .button(label)
                            .on_hover_text("Thay nội dung công thức bằng mẫu (có thể hoàn tác)")
                            .clicked()
                        {
                            if doc.edit_equation(index, example.into()) {
                                *dirty = true;
                                text = example.into();
                            }
                            doc.active = target;
                            doc.selection = None;
                        }
                    }
                });
                match crate::equation::parse(&text) {
                    Ok(nodes) => {
                        if text.chars().count() < 400 {
                            crate::equation::preview(ui, &nodes, 18. * zoom);
                        } else {
                            ui.weak("Công thức hợp lệ; mẫu dài chỉ xem dạng tuyến tính.");
                        }
                        ui.weak("Xem gần đúng; khi lưu là OMML chỉnh sửa được trong Word.");
                    }
                    Err(e) => {
                        ui.colored_label(Color32::DARK_RED, e);
                        ui.weak("Sửa cú pháp trước khi lưu. Không bỏ công thức lỗi khỏi tài liệu.");
                    }
                }
            });
        });
}

fn composer_galley(
    ui: &Ui,
    para: &crate::composer::Para,
    width: f32,
    zoom: f32,
) -> std::sync::Arc<egui::Galley> {
    use crate::composer::COLORS;
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    for (segment, style) in para.styled_text() {
        let code = u32::from_str_radix(COLORS[style.color].1, 16).unwrap_or(0);
        let color = Color32::from_rgb((code >> 16) as u8, (code >> 8) as u8, code as u8);
        let size = style.size as f32 * 1.35 * zoom;
        job.append(
            segment,
            0.,
            TextFormat {
                font_id: if style.bold {
                    font(size)
                } else {
                    FontId::proportional(size)
                },
                color,
                italics: style.italic,
                underline: if style.underline {
                    Stroke::new(1.0_f32, color)
                } else {
                    Stroke::NONE
                },
                line_height: Some(size * para.format.spacing as f32 / 240.),
                ..Default::default()
            },
        );
    }
    ui.fonts(|fonts| fonts.layout_job(job))
}
fn composer_lines(
    ui: &Ui,
    p: &crate::composer::Para,
    width: f32,
    zoom: f32,
) -> Vec<crate::composer::PreviewLine> {
    use crate::composer::PreviewLine;
    use unicode_segmentation::UnicodeSegmentation;
    if p.text.is_empty() {
        return vec![];
    }
    let galley = composer_galley(ui, p, width.max(42.) - 8., zoom);
    if galley.rows.len() > 20_000 {
        return vec![];
    }
    // Avoid page seams inside combining marks/emoji grapheme clusters.
    let mut graphemes = p.text.graphemes(true);
    let mut boundary = 0;
    let mut lines = vec![];
    let mut end = 0;
    let mut height = 0.;
    let mut previous_bottom = 0.0_f32;
    for row in &galley.rows {
        end += row.char_count_including_newline();
        height += (row.max_y() - previous_bottom)
            .max(row.rect.height())
            .max(1.);
        previous_bottom = row.max_y();
        while boundary < end {
            let Some(cluster) = graphemes.next() else {
                return vec![];
            };
            boundary += cluster.chars().count();
        }
        if boundary == end {
            lines.push(PreviewLine {
                end,
                height,
                newline: row.ends_with_newline,
            });
            height = 0.;
        }
    }
    if end != p.text.chars().count() {
        return vec![];
    }
    lines
}
struct FragmentEdit {
    block: usize,
    range: std::ops::Range<usize>,
    expected: String,
    text: String,
    selection: Option<std::ops::Range<usize>>,
    caret: Option<usize>,
}
enum BodyEdit {
    Text(FragmentEdit),
    Split {
        block: usize,
        range: std::ops::Range<usize>,
        insert: String,
    },
    Delete {
        block: usize,
        caret: usize,
        backward: bool,
    },
}
fn restore_fragment_cursor(
    ui: &Ui,
    doc: &mut crate::composer::Composer,
    i: usize,
    range: std::ops::Range<usize>,
    widget: Id,
) {
    let Some((block, caret)) = doc.fragment_focus else {
        return;
    };
    let len = doc
        .state
        .para(crate::composer::Target::Paragraph(i))
        .map_or(0, |p| p.text.chars().count());
    if block != i || caret < range.start || (caret >= range.end && range.end != len) {
        return;
    }
    let local = caret.min(range.end) - range.start;
    let mut state = egui::text_edit::TextEditState::load(ui.ctx(), widget).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(local),
        )));
    state.store(ui.ctx(), widget);
    ui.memory_mut(|m| m.request_focus(widget));
    doc.fragment_focus = None;
}
fn edit_composer_fragment(
    ui: &mut Ui,
    doc: &mut crate::composer::Composer,
    id: u64,
    block: usize,
    range: std::ops::Range<usize>,
    whole: bool,
    zoom: f32,
    width: f32,
    pending: &mut Option<BodyEdit>,
) {
    use crate::composer::{Align as PAlign, Target};
    let target = Target::Paragraph(block);
    let Some(p) = doc
        .state
        .para(target)
        .and_then(|p| p.fragment(range.clone()))
    else {
        return;
    };
    let widget = if whole {
        Id::new(("compose_text", id, target))
    } else {
        Id::new(("compose_fragment", id, block, range.start))
    };
    restore_fragment_cursor(ui, doc, block, range.clone(), widget);
    let focused = ui.memory(|m| m.has_focus(widget));
    let local = if focused {
        TextEdit::load_state(ui.ctx(), widget)
            .and_then(|state| state.cursor.char_range())
            .map(|r| {
                let a = r.primary.index.min(range.len());
                let b = r.secondary.index.min(range.len());
                a.min(b)..a.max(b)
            })
            .or_else(|| (range.is_empty()).then_some(0..0))
    } else {
        None
    };
    if pending.is_none() {
        if let Some(r) = local.as_ref() {
            // Handle a single composing action only; a frame with a pointer,
            // IME or multiple actions is delivered to TextEdit unchanged.
            let action=ui.input_mut(|i|{
                let candidates:Vec<_>=i.events.iter().enumerate().filter(|(_,event)|matches!(event,
                    egui::Event::Key{pressed:true,..}|egui::Event::Paste(_)|egui::Event::Text(_)|egui::Event::Ime(_)|egui::Event::PointerButton{..}
                )).map(|(n,_)|n).collect();
                let n = if candidates.len()==1 { candidates[0] } else {
                    // Some platforms deliver Cmd/Ctrl+V and Paste together.
                    let paste=candidates.iter().copied().find(|&n|matches!(&i.events[n],egui::Event::Paste(_)))?;
                    if !candidates.iter().all(|&n|n==paste || matches!(&i.events[n],egui::Event::Key{key:Key::V,modifiers,..} if modifiers.command || modifiers.ctrl)){return None;}
                    paste
                };
                let edit=match &i.events[n] {
                    egui::Event::Key{key:Key::Enter,pressed:true,modifiers,..} if *modifiers==Modifiers::NONE => Some(BodyEdit::Split{block,range:range.start+r.start..range.start+r.end,insert:"\n".into()}),
                    egui::Event::Paste(value) if value.contains(['\n','\r'])=>Some(BodyEdit::Split{block,range:range.start+r.start..range.start+r.end,insert:value.clone()}),
                    egui::Event::Key{key:Key::Backspace,pressed:true,modifiers,..} if *modifiers==Modifiers::NONE && r.is_empty() && r.start==0 =>Some(BodyEdit::Delete{block,caret:range.start,backward:true}),
                    egui::Event::Key{key:Key::Delete,pressed:true,modifiers,..} if *modifiers==Modifiers::NONE && r.is_empty() && r.start==range.len() =>Some(BodyEdit::Delete{block,caret:range.end,backward:false}),
                    _=>None,
                };
                if edit.is_some(){i.events.remove(n);}
                edit
            });
            if action.is_some() {
                *pending = action;
            }
        }
    }
    let ambiguous_structural = focused && pending.is_none() && ui.input(|i|i.events.iter().any(|e|matches!(e,egui::Event::Key{key:Key::Enter,pressed:true,modifiers,..} if *modifiers==Modifiers::NONE)||matches!(e,egui::Event::Paste(value) if value.contains(['\n','\r']))));
    let mut text = p.text.clone();
    let mut layouter = |ui: &Ui, text: &str, w: f32| {
        let preview;
        let para = if text == p.text {
            &p
        } else {
            preview = p.preview(text, local.clone());
            &preview
        };
        composer_galley(ui, para, w, zoom)
    };
    let editing = doc.active == target && (whole || focused);
    let align = match p.format.align {
        PAlign::Center => Align::Center,
        PAlign::Right => Align::Max,
        _ => Align::Min,
    };
    let response = Frame::new()
        .fill(if editing {
            Color32::from_rgb(245, 249, 255)
        } else {
            Color32::WHITE
        })
        .stroke(Stroke::new(if editing { 1.0_f32 } else { 0.0_f32 }, BLUE))
        .inner_margin(3)
        .show(ui, |ui| {
            ui.set_width(width.max(42.) - 6.);
            TextEdit::multiline(&mut text)
                .id(widget)
                .layouter(&mut layouter)
                .font(FontId::proportional(p.format.size as f32 * 1.35 * zoom))
                .frame(false)
                .desired_width(width.max(42.) - 6.)
                .desired_rows(1)
                .horizontal_align(align)
                .hint_text(if whole { "Nhập nội dung…" } else { "" })
                .show(ui)
        })
        .inner;
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            if whole {
                Id::new(("compose-rect", id, target))
            } else {
                Id::new(("fragment-rect", id, block, range.start))
            },
            response.response.rect,
        )
    });
    if response.response.has_focus() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new(("doc-editor-focus", id)), response.response.id));
    }
    let focused = response.response.clicked() || response.response.has_focus();
    if focused || response.response.changed() {
        doc.active = target;
        let cursor = response.cursor_range;
        if response.response.changed() && pending.is_none() && ambiguous_structural {
            doc.body_notice = "Không xác định được vùng tách đoạn, giữ nguyên. Hãy thử lại.".into();
            if let Some(r) = local {
                let mut state = response.state;
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(r.start),
                        egui::text::CCursor::new(r.end),
                    )));
                state.store(ui.ctx(), widget);
            }
            ui.ctx().request_repaint();
        } else if response.response.changed() && pending.is_none() {
            // Defer any edit until all pages are drawn with this immutable plan.
            *pending = Some(BodyEdit::Text(FragmentEdit {
                block,
                range: range.clone(),
                expected: p.text.clone(),
                text,
                selection: local,
                caret: cursor.map(|r| r.primary.ccursor.index),
            }));
        } else if focused {
            doc.selection = cursor.map(|r| {
                let a = range.start + r.primary.ccursor.index.min(range.len());
                let b = range.start + r.secondary.ccursor.index.min(range.len());
                a.min(b)..a.max(b)
            });
        }
    }
}
fn edit_composer_para(
    ui: &mut Ui,
    doc: &mut crate::composer::Composer,
    target: crate::composer::Target,
    id: u64,
    zoom: f32,
    width: f32,
    dirty: &mut bool,
) {
    edit_composer_para_instance(ui, doc, target, id, zoom, width, dirty, None)
}
fn edit_composer_para_instance(
    ui: &mut Ui,
    doc: &mut crate::composer::Composer,
    target: crate::composer::Target,
    id: u64,
    zoom: f32,
    width: f32,
    dirty: &mut bool,
    instance: Option<usize>,
) {
    use crate::composer::{Align as PAlign, COLORS};
    let Some(p) = doc.state.para(target).cloned() else {
        return;
    };
    let f = p.format;
    let mut text = p.text.clone();
    let selection = if doc.active == target {
        doc.selection.clone()
    } else {
        None
    };
    let code = u32::from_str_radix(COLORS[f.color].1, 16).unwrap_or(0);
    let color = Color32::from_rgb((code >> 16) as u8, (code >> 8) as u8, code as u8);
    let font_id = if f.bold {
        font(f.size as f32 * 1.35 * zoom)
    } else {
        FontId::proportional(f.size as f32 * 1.35 * zoom)
    };
    let align = match f.align {
        PAlign::Center => Align::Center,
        PAlign::Right => Align::Max,
        _ => Align::Min,
    };
    let mut layouter = |ui: &Ui, text: &str, wrap_width: f32| {
        let preview;
        let para = if text == p.text {
            &p
        } else {
            preview = p.preview(text, selection.clone());
            &preview
        };
        composer_galley(ui, para, wrap_width, zoom)
    };
    let editing = doc.active == target;
    let response = Frame::new()
        .fill(if editing {
            Color32::from_rgb(245, 249, 255)
        } else {
            Color32::WHITE
        })
        .stroke(Stroke::new(if editing { 1.0_f32 } else { 0.0_f32 }, BLUE))
        .inner_margin(3)
        .show(ui, |ui| {
            ui.set_width(width.max(42.) - 6.);
            TextEdit::multiline(&mut text)
                .id(if let Some(n) = instance {
                    Id::new(("compose_repeat", id, target, n))
                } else {
                    Id::new(("compose_text", id, target))
                })
                .layouter(&mut layouter)
                .font(font_id.clone())
                .text_color(color)
                .frame(false)
                .desired_width(width.max(42.) - 6.)
                .desired_rows(1)
                .horizontal_align(align)
                .hint_text("Nhập nội dung…")
                .show(ui)
        })
        .inner;
    #[cfg(test)]
    ui.ctx().data_mut(|d| {
        d.insert_temp(
            Id::new(("compose-rect", id, target)),
            response.response.rect,
        )
    });
    if response.response.has_focus() {
        ui.ctx()
            .data_mut(|d| d.insert_temp(Id::new(("doc-editor-focus", id)), response.response.id));
    }
    let focused = response.response.clicked() || response.response.has_focus();
    if focused && doc.active != target {
        doc.active = target;
        doc.selection = None;
    }
    if response.response.changed() {
        if doc.active != target {
            doc.active = target;
            doc.selection = None;
        }
        if doc.edit_text_at(
            target,
            text,
            response.cursor_range.map(|r| r.primary.ccursor.index),
        ) {
            *dirty = true;
        } else {
            ui.colored_label(Color32::DARK_RED, "Giới hạn nội dung đã đạt.");
        }
    }
    if focused || response.response.changed() {
        let len = doc.state.para(target).map_or(0, |p| p.text.chars().count());
        doc.selection = response.cursor_range.map(|r| {
            let a = r.primary.ccursor.index.min(len);
            let b = r.secondary.ccursor.index.min(len);
            a.min(b)..a.max(b)
        });
    }
}

#[cfg(test)]
mod measured_import_tests {
    use super::*;
    use crate::word::{Paragraph, WordDoc};
    use crate::word_layout::{self, Item};
    use egui::{Event, RawInput, Rect};
    const SOURCE: &[u8] = include_bytes!("../tests/data/measured-word.docx");
    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(1200., 1000.))
    }
    fn write(w: &WordDoc) -> Vec<u8> {
        use std::io::{Read, Seek};
        let mut f = tempfile::tempfile().unwrap();
        w.save(&mut f).unwrap();
        f.rewind().unwrap();
        let mut b = vec![];
        f.read_to_end(&mut b).unwrap();
        b
    }
    #[test]
    fn inherited_style_measures_and_toolbar_explicit_off() {
        let bytes = include_bytes!("../tests/data/inherited-style.docx");
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("style.docx");
        std::fs::write(&source, bytes).unwrap();
        let mut doc = crate::document::Document::open(411, &source).unwrap();
        let ctx = egui::Context::default();
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(screen()),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let p = &w.parts[0].paragraphs[1];
                    let actual = imported_measure(ui, p, &w.styles, 4500).unwrap();
                    let fallback =
                        imported_measure(ui, p, &crate::word::StyleSheet::default(), 4500).unwrap();
                    assert!(
                        actual.lines.len() > fallback.lines.len(),
                        "inherited font size must affect wrapping"
                    );
                    let para = w.styles.paragraph(&w.parts[0].paragraphs[0]);
                    let galley = imported_run_job(
                        ui,
                        &w.parts[0].paragraphs[0],
                        &w.styles,
                        None,
                        None,
                        None,
                        600.,
                        1.,
                    );
                    assert_eq!(para.alignment, Some(crate::composer::Align::Center));
                    assert!(galley.sections.iter().any(|s| s.format.font_id.size == 24.
                        && s.format.color == Color32::from_rgb(0, 83, 190)));
                });
            },
        );
        let render = |doc: &mut crate::document::Document, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen()),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, 1., true).unwrap(),
            );
        };
        render(&mut doc, vec![]);
        render(&mut doc, vec![]);
        let widget = Id::new(("word-paragraph", 411u64, 0usize, 0usize, false));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        let len = w.parts[0].paragraphs[0].runs[0].text.chars().count();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(len),
            )));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, vec![]);
        render(&mut doc, vec![]);
        let pos = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("word-format", 411u64, "B"))))
            .unwrap()
            .center();
        render(&mut doc, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            render(
                &mut doc,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        render(&mut doc, vec![]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        let p = &w.parts[0].paragraphs[0];
        assert!(
            !w.styles.run(&w.styles.paragraph(p), &p.runs[0]).bold,
            "{}",
            w.tool_notice
        );
        let output = td.path().join("style-edited.docx");
        doc.save(&output).unwrap();
        let edited = std::fs::read(&output).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(write(w), bytes);
        assert!(w.redo());
        assert_eq!(write(w), edited);
        assert_eq!(std::fs::read(source).unwrap(), bytes);
        if let Ok(dir) = std::env::var("DT_WORD_STYLE_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(std::path::Path::new(&dir).join("style-edited.docx"), edited).unwrap();
        }
    }
    #[test]
    fn measured_imported_paragraph_graphemes_coverage_and_section_number() {
        use unicode_segmentation::UnicodeSegmentation;
        let w = WordDoc::open(SOURCE.to_vec()).unwrap();
        let text = w.parts[0].paragraphs[0].plain();
        let ctx = egui::Context::default();
        let _ = ctx.run(
            RawInput {
                screen_rect: Some(screen()),
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let narrower =
                        imported_measure(ui, &w.parts[0].paragraphs[0], &w.styles, 3500).unwrap();
                    let wider =
                        imported_measure(ui, &w.parts[0].paragraphs[0], &w.styles, 7500).unwrap();
                    assert!(narrower.lines.len() > wider.lines.len());
                    let pages = word_layout::pages_measured(&w, |p, width| {
                        imported_measure(ui, p, &w.styles, width)
                    })
                    .unwrap();
                    let firsts = pages.iter().filter(|p| p.section == 0).collect::<Vec<_>>();
                    println!(
                        "Measured preview: {} pages, {} in section A",
                        pages.len(),
                        firsts.len()
                    );
                    assert!(firsts.len() >= 3, "{pages:?}");
                    assert!(
                        firsts
                            .iter()
                            .enumerate()
                            .all(|(i, p)| p.number == i as u32 + 1)
                    );
                    let last = pages.iter().find(|p| p.section == 1).unwrap();
                    assert_eq!(last.number, 7);
                    assert!(last.first && last.geometry.width > last.geometry.height);
                    let fragments = pages
                        .iter()
                        .flat_map(|p| p.items.iter())
                        .filter_map(|item| {
                            if let Item::Fragment {
                                paragraph: 0,
                                start,
                                end,
                            } = *item
                            {
                                Some(start..end)
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>();
                    assert!(fragments.len() >= 3, "{pages:?}");
                    let mut boundary = 0;
                    let mut offsets = vec![0];
                    for g in text.graphemes(true) {
                        boundary += g.chars().count();
                        offsets.push(boundary);
                    }
                    let mut at = 0;
                    let mut reconstructed = String::new();
                    for r in fragments {
                        assert_eq!(r.start, at);
                        assert!(offsets.contains(&r.end));
                        at = r.end;
                        reconstructed += &char_slice(&text, r);
                    }
                    assert_eq!(reconstructed, text);
                    assert!(pages.iter().all(|p| !p.overfull));
                });
            },
        );
        assert_eq!(write(&w), SOURCE);
    }
    #[test]
    fn measured_invalid_line_boundary_falls_back_and_oversize_retains_text() {
        use crate::word_layout::{MeasuredLine, MeasuredParagraph};
        let w = WordDoc::open(SOURCE.to_vec()).unwrap();
        let text = w.parts[0].paragraphs[0].plain();
        let combining = text.chars().position(|ch| ch == '\u{0301}').unwrap();
        let invalid = word_layout::pages_measured(&w, |p: &Paragraph, _| {
            if p.plain() == text {
                Some(MeasuredParagraph {
                    lines: vec![
                        MeasuredLine {
                            end: combining,
                            height: 10,
                        },
                        MeasuredLine {
                            end: text.chars().count(),
                            height: 10,
                        },
                    ],
                    before: 0,
                    after: 0,
                    padding: 10,
                })
            } else {
                None
            }
        })
        .unwrap();
        assert!(
            invalid
                .iter()
                .flat_map(|p| p.items.iter())
                .any(|i| *i == Item::Text(0))
        );
        assert!(
            !invalid
                .iter()
                .flat_map(|p| p.items.iter())
                .any(|i| matches!(i, Item::Fragment { paragraph: 0, .. }))
        );
        let large = word_layout::pages_measured(&w, |p, _| {
            if p.plain() == text {
                Some(MeasuredParagraph {
                    lines: vec![MeasuredLine {
                        end: text.chars().count(),
                        height: 999999,
                    }],
                    before: 0,
                    after: 0,
                    padding: 90,
                })
            } else {
                None
            }
        })
        .unwrap();
        assert!(
            large
                .iter()
                .any(|p| p.overfull && p.items.contains(&Item::Text(0)))
        );
        assert_eq!(write(&w), SOURCE);
    }
    #[test]
    fn measured_fragment_gui_edit_reflow_and_save() {
        let td = tempfile::tempdir().unwrap();
        let source = td.path().join("measured.docx");
        std::fs::write(&source, SOURCE).unwrap();
        let mut doc = crate::document::Document::open(401, &source).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        w.show_paper = true;
        let original = w.parts[0].paragraphs[0].plain();
        let ctx = egui::Context::default();
        let render = |doc: &mut crate::document::Document, zoom: f32, events| {
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(screen()),
                    events,
                    ..Default::default()
                },
                |ctx| crate::view::document(ctx, doc, zoom, true).unwrap(),
            );
        };
        let fragments = || {
            ctx.data(|d| {
                d.get_temp::<Vec<(usize, usize, usize)>>(Id::new(("word-paper-fragments", 401u64)))
            })
            .unwrap()
        };
        render(&mut doc, 1., vec![]);
        render(&mut doc, 1., vec![]);
        let before = fragments();
        assert!(before.len() >= 3, "{before:?}");
        render(&mut doc, 0.8, vec![]);
        assert_eq!(fragments(), before, "zoom must not move page seams");
        render(&mut doc, 1., vec![]);
        let (i, start, end) = before[1];
        assert_eq!(i, 0);
        let local = char_slice(&original, start..end);
        let chars = local.chars().collect::<Vec<_>>();
        let at = chars
            .windows(3)
            .position(|v| v[0] == 'M' && v[1].is_ascii_digit() && v[2].is_ascii_digit())
            .unwrap()
            + 3;
        let focus_at = |ctx: &egui::Context, start: usize, caret: usize| {
            let widget = Id::new(("word-fragment", 401u64, 0usize, start));
            let mut state = TextEdit::load_state(ctx, widget).unwrap();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(caret),
                )));
            state.store(ctx, widget);
            ctx.memory_mut(|m| m.request_focus(widget));
        };
        focus_at(&ctx, start, at);
        render(&mut doc, 1., vec![]);
        render(&mut doc, 1., vec![Event::Text(" [SỬA]".into())]);
        let expected = char_slice(&original, 0..start + at)
            + " [SỬA]"
            + &char_slice(&original, start + at..original.chars().count());
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            expected,
            "{}",
            w.tool_notice
        );
        render(&mut doc, 1., vec![]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.format_target.as_ref().unwrap().2,
            (start + at + 6)..(start + at + 6)
        );
        let output = td.path().join("measured-edited.docx");
        doc.save(&output).unwrap();
        let edited = std::fs::read(&output).unwrap();
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert!(w.undo());
        assert_eq!(write(w), SOURCE);
        assert!(w.redo());
        assert_eq!(write(w), edited);
        assert!(w.undo());
        render(&mut doc, 1., vec![]);
        let (_, start, _) = fragments()[1];
        focus_at(&ctx, start, 0);
        render(&mut doc, 1., vec![]);
        render(
            &mut doc,
            1.,
            vec![Event::Key {
                key: Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        use unicode_segmentation::UnicodeSegmentation;
        let prev = char_slice(&original, 0..start);
        let n = prev.graphemes(true).next_back().unwrap().chars().count();
        let erased = char_slice(&original, 0..start - n)
            + &char_slice(&original, start..original.chars().count());
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        assert_eq!(
            w.parts[0].paragraphs[0].plain(),
            erased,
            "{}",
            w.tool_notice
        );
        assert!(w.undo());
        assert_eq!(write(w), SOURCE);
        render(&mut doc, 1., vec![]);
        let (_, start, _) = fragments()[1];
        focus_at(&ctx, start, 0);
        render(&mut doc, 1., vec![]);
        render(
            &mut doc,
            1.,
            vec![Event::Key {
                key: Key::ArrowLeft,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        render(&mut doc, 1., vec![]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        let n = char_slice(&original, 0..start)
            .graphemes(true)
            .next_back()
            .unwrap()
            .chars()
            .count();
        assert_eq!(
            w.format_target.as_ref().unwrap().2,
            (start - n)..(start - n)
        );
        assert_eq!(write(w), SOURCE);
        let (_, start, end) = fragments()[1];
        // Select a whole recognizable label inside the fragment; the global
        // model range is used by the existing real formatting ribbon.
        let local = char_slice(&original, start..end);
        let chars = local.chars().collect::<Vec<_>>();
        let at = chars
            .windows(3)
            .position(|v| v[0] == 'M' && v[1].is_ascii_digit() && v[2].is_ascii_digit())
            .unwrap();
        let widget = Id::new(("word-fragment", 401u64, 0usize, start));
        let mut state = TextEdit::load_state(&ctx, widget).unwrap();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(at),
                egui::text::CCursor::new(at + 3),
            )));
        state.store(&ctx, widget);
        ctx.memory_mut(|m| m.request_focus(widget));
        render(&mut doc, 1., vec![]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(
            w.format_target.as_ref().unwrap().2,
            (start + at)..(start + at + 3)
        );
        let pos = ctx
            .data(|d| d.get_temp::<Rect>(Id::new(("word-format", 401u64, "U"))))
            .unwrap()
            .center();
        render(&mut doc, 1., vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            render(
                &mut doc,
                1.,
                vec![Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                }],
            );
        }
        render(&mut doc, 1., vec![]);
        let crate::document::Content::Word(w) = &mut doc.content else {
            panic!()
        };
        let formatted = w.parts[0].paragraphs[0]
            .runs
            .iter()
            .flat_map(|r| r.text.chars().map(move |_| r.style.underline))
            .collect::<Vec<_>>();
        assert!(formatted[start + at..start + at + 3].iter().all(|b| *b));
        assert!(
            formatted[..start + at].iter().all(|b| !*b)
                && formatted[start + at + 3..].iter().all(|b| !*b)
        );
        assert!(w.undo());
        assert_eq!(write(w), SOURCE);
        render(&mut doc, 1., vec![]);
        let (_, start, _) = fragments()[1];
        focus_at(&ctx, start, 2);
        render(&mut doc, 1., vec![]);
        render(&mut doc, 1., vec![Event::Paste("a\nb".into())]);
        let crate::document::Content::Word(w) = &doc.content else {
            panic!()
        };
        assert_eq!(write(w), SOURCE);
        assert_eq!(std::fs::read(&source).unwrap(), SOURCE);
        if let Ok(dir) = std::env::var("DT_WORD_MEASURED_SMOKE_DIR") {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join("measured-edited.docx"),
                edited,
            )
            .unwrap();
        }
    }
}

#[cfg(test)]
mod imported_math_measure_tests {
    use super::*;
    #[test]
    fn math_measure_uses_structural_height_without_splitting_protected_paragraphs() {
        let word =
            crate::word::WordDoc::open(include_bytes!("../tests/data/imported-math.docx").to_vec())
                .unwrap();
        let (idx, p) = word.parts[0]
            .paragraphs
            .iter()
            .enumerate()
            .find(|(_, p)| p.has_equation && p.plain().is_empty())
            .unwrap();
        let ctx = egui::Context::default();
        let _=ctx.run(egui::RawInput::default(),|ctx| {egui::CentralPanel::default().show(ctx,|ui|{
            let n=p.equation_slots[0].nodes.as_ref().unwrap();
            let (dim,fit)=crate::equation::measure_fitted(ui,n,imported_math_size(p,&word.styles),400.);
            assert!(!fit && dim.y > imported_math_size(p,&word.styles)*2.);
            let m=imported_measure(ui,p,&word.styles,6000).unwrap();
            assert_eq!(m.lines.len(),1);
            assert_eq!(m.lines[0].end,0);
            assert!(m.lines[0].height as f32 >= dim.y*15.);
            let (narrow,reduced)=crate::equation::measure_fitted(ui,n,imported_math_size(p,&word.styles),15.);
            assert!(reduced && narrow.x<=15.);
            let pages=crate::word_layout::pages_measured(&word,|p,w|imported_measure(ui,p,&word.styles,w)).unwrap();
            assert_eq!(pages.iter().flat_map(|p|&p.items).filter(|i|matches!(i,crate::word_layout::Item::Text(i) if *i==idx)).count(),1);
            assert!(!pages.iter().flat_map(|p|&p.items).any(|i|matches!(i,crate::word_layout::Item::Fragment{paragraph,..} if *paragraph==idx)));
            assert!(pages.iter().find(|p|p.contains(&word,idx)).unwrap().estimated_height>=m.lines[0].height);
        });});
    }
}
