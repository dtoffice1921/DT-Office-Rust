use crate::document::{FORMATS, extension};
use eframe::egui::{self, *};
use std::path::PathBuf;
pub enum Pick {
    Cancel,
    Path(PathBuf),
}
pub struct Picker {
    pub save: bool,
    dir: PathBuf,
    input: String,
    list: Vec<(bool, PathBuf)>,
    error: String,
}
impl Picker {
    pub fn new(save: bool, dir: PathBuf, name: String) -> Self {
        let mut p = Self {
            save,
            dir,
            input: name,
            list: vec![],
            error: String::new(),
        };
        p.refresh();
        p
    }
    fn refresh(&mut self) {
        self.error.clear();
        self.list.clear();
        match self.dir.read_dir() {
            Ok(files) => {
                for entry in files.flatten() {
                    let path = entry.path();
                    if entry.file_name().to_string_lossy().starts_with('.') {
                        continue;
                    }
                    let folder = path.is_dir();
                    if folder || FORMATS.contains(&extension(&path).as_str()) {
                        self.list.push((folder, path))
                    }
                }
            }
            Err(e) => self.error = e.to_string(),
        }
        self.list.sort_by(|(a, x), (b, y)| b.cmp(a).then(x.cmp(y)))
    }
    pub fn show(&mut self, ctx: &Context) -> Option<Pick> {
        let mut result = None;
        let mut change = None;
        let dlg = egui::Modal::new("files".into()).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 80.).min(600.));
            ui.heading(if self.save {
                "Lưu tài liệu"
            } else {
                "Mở tài liệu"
            });
            ui.add_space(8.);
            ui.horizontal(|ui| {
                if ui.button("↑  Thư mục cha").clicked() {
                    change = self.dir.parent().map(|p| p.to_owned())
                }
                if ui.button("Nhà").clicked() {
                    change = std::env::var_os("HOME")
                        .or_else(|| std::env::var_os("USERPROFILE"))
                        .map(PathBuf::from)
                }
                if ui.button("Hiện tại").clicked() {
                    change = std::env::current_dir().ok()
                }
            });
            ui.weak(self.dir.display().to_string());
            ui.separator();
            ScrollArea::vertical()
                .max_height((ctx.screen_rect().height() - 330.).clamp(110., 320.))
                .auto_shrink([false, false])
                .show_rows(ui, 24., self.list.len(), |ui, range| {
                    for i in range {
                        let (folder, path) = &self.list[i];
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let title = if *folder {
                            format!("▸   {name} /")
                        } else {
                            format!("     {name}")
                        };
                        let r = ui.add_sized(
                            [ui.available_width(), 24.],
                            Button::new(title).frame(false),
                        );
                        if r.clicked() {
                            if *folder {
                                change = Some(path.clone())
                            } else if !self.save {
                                self.input = name.into_owned();
                                if r.double_clicked() {
                                    result = Some(Pick::Path(path.clone()))
                                }
                            }
                        }
                    }
                });
            ui.separator();
            ui.label(if self.save {
                "Tên tệp mới hoặc đường dẫn đầy đủ"
            } else {
                "Tên tệp hoặc đường dẫn đầy đủ"
            });
            let r = ui.add(TextEdit::singleline(&mut self.input).desired_width(f32::INFINITY));
            if !self.error.is_empty() {
                ui.colored_label(Color32::LIGHT_RED, &self.error);
            }
            ui.horizontal(|ui| {
                if ui.button("Hủy").clicked() {
                    result = Some(Pick::Cancel)
                }
                if (ui.button(if self.save { "Lưu" } else { "Mở" }).clicked()
                    || r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    && !self.input.is_empty()
                {
                    let path = self.dir.join(&self.input);
                    if path.is_dir() {
                        change = Some(path);
                        self.input.clear()
                    } else {
                        result = Some(Pick::Path(path))
                    }
                }
            });
        });
        if dlg.should_close() {
            return Some(Pick::Cancel);
        }
        if let Some(dir) = change {
            self.dir = dir;
            if !self.save {
                self.input.clear()
            }
            self.refresh()
        }
        result
    }
}
