use crate::document::{FORMATS, extension};
use eframe::egui::{self, *};
use std::path::PathBuf;
pub enum Pick {
    Cancel,
    Path(PathBuf),
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub struct Picker {
    pub save: bool,
    pub image_target: Option<u64>,
    dir: PathBuf,
    input: String,
    list: Vec<(bool, PathBuf)>,
    error: String,
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl Picker {
    pub fn new(save: bool, dir: PathBuf, name: String) -> Self {
        let mut p = Self {
            save,
            image_target: None,
            dir,
            input: name,
            list: vec![],
            error: String::new(),
        };
        p.refresh();
        p
    }
    pub fn image(dir: PathBuf, document: u64) -> Self {
        let mut p = Self::new(false, dir, String::new());
        p.image_target = Some(document);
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
                    if folder
                        || if self.image_target.is_some() {
                            matches!(extension(&path).as_str(), "png" | "jpg" | "jpeg")
                        } else {
                            FORMATS.contains(&extension(&path).as_str())
                        }
                    {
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
            ui.heading(if self.image_target.is_some() {
                "Chèn ảnh PNG/JPEG"
            } else if self.save {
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

// Use the OS file panel on macOS and Windows. The existing app-level
// Document::open/save checks still decide whether a selected path is safe.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub struct Picker {
    pub save: bool,
    pub image_target: Option<u64>,
    dir: PathBuf,
    name: String,
}
#[cfg(any(target_os = "macos", target_os = "windows"))]
impl Picker {
    pub fn new(save: bool, dir: PathBuf, name: String) -> Self {
        Self {
            save,
            image_target: None,
            dir,
            name,
        }
    }
    pub fn image(dir: PathBuf, document: u64) -> Self {
        Self {
            save: false,
            image_target: Some(document),
            dir,
            name: String::new(),
        }
    }
    pub fn show(&mut self, _ctx: &Context) -> Option<Pick> {
        // eframe calls this on the application’s main UI thread.
        let mut dialog = rfd::FileDialog::new()
            .set_title(if self.image_target.is_some() {
                "Chèn ảnh PNG/JPEG"
            } else if self.save {
                "Lưu tài liệu"
            } else {
                "Mở tài liệu"
            })
            .set_directory(&self.dir);
        let selected = if self.save {
            let ext = extension(std::path::Path::new(&self.name));
            dialog = dialog.set_file_name(&self.name);
            if !ext.is_empty() {
                dialog = dialog.add_filter(ext.to_uppercase(), &[ext.as_str()]);
            }
            dialog.save_file().map(|p| ensure_extension(p, &ext))
        } else if self.image_target.is_some() {
            dialog
                .add_filter("Ảnh PNG / JPEG", &["png", "jpg", "jpeg"])
                .pick_file()
        } else {
            dialog.add_filter("Tài liệu DT Office", FORMATS).pick_file()
        };
        Some(selected.map_or(Pick::Cancel, Pick::Path))
    }
}
#[cfg(any(test, target_os = "macos", target_os = "windows"))]
fn ensure_extension(mut path: PathBuf, ext: &str) -> PathBuf {
    if path.extension().is_none() && !ext.is_empty() {
        path.set_extension(ext);
    }
    // An explicitly different extension is never silently changed; the
    // existing save/export code rejects it.
    path
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appends_only_missing_extension() {
        assert_eq!(
            ensure_extension("Tài liệu".into(), "docx"),
            PathBuf::from("Tài liệu.docx")
        );
        assert_eq!(
            ensure_extension("Bài.DOCX".into(), "docx"),
            PathBuf::from("Bài.DOCX")
        );
        assert_eq!(
            ensure_extension("Bài.pdf".into(), "docx"),
            PathBuf::from("Bài.pdf")
        );
    }
}
