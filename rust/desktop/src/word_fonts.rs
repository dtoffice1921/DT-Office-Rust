//! Lazily resolve fonts from the current computer, not from the document or
//! network. System font bytes are kept only in memory; never redistributed.
use crate::word::EffectiveRun;
use eframe::egui::{self, FontFamily, FontId};
use eframe::egui::{FontData, Id};
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Request {
    name: String,
    bold: bool,
    italic: bool,
}
fn key(r: &Request) -> String {
    format!(
        "dt-word:{}:{}:{}",
        r.name.to_lowercase(),
        r.bold as u8,
        r.italic as u8
    )
}
pub fn font(ui: &egui::Ui, style: &EffectiveRun, size: f32) -> (FontId, bool) {
    if let Some(name) = style.font.as_ref() {
        let req = Request {
            name: name.clone(),
            bold: style.bold,
            italic: style.italic,
        };
        let family = FontFamily::Name(key(&req).into());
        if ui.fonts(|f| f.families().contains(&family)) {
            return (FontId::new(size, family), false);
        }
        #[cfg(not(test))]
        if ui.ctx().data_mut(|d| {
            let attempted = d.get_temp_mut_or_default::<std::collections::HashSet<Request>>(
                Id::new("word-font-attempted"),
            );
            if attempted.contains(&req) || attempted.len() >= 64 {
                return false;
            }
            let pending = d.get_temp_mut_or_default::<Vec<Request>>(Id::new("word-font-pending"));
            if pending.contains(&req) || pending.len() >= 24 {
                return false;
            }
            pending.push(req);
            true
        }) {
            ui.ctx().request_repaint();
        }
    }
    let id =
        if style.bold && ui.fonts(|f| f.families().contains(&FontFamily::Name("strong".into()))) {
            crate::font(size)
        } else {
            FontId::proportional(size)
        };
    (id, style.italic)
}
/// Load at most a bounded number of requested variants. The loaded families
/// become active next egui pass; metric and render then use the same face.
pub fn load_pending(ctx: &egui::Context) {
    use fontdb::{Database, Family, Query, Stretch, Style, Weight};
    use std::sync::{Mutex, OnceLock};
    static DB: OnceLock<Mutex<Database>> = OnceLock::new();
    let pending = ctx.data_mut(|d| {
        let p = d
            .get_temp::<Vec<Request>>(Id::new("word-font-pending"))
            .unwrap_or_default();
        d.remove::<Vec<Request>>(Id::new("word-font-pending"));
        p
    });
    if pending.is_empty() {
        return;
    }
    let mut attempted = ctx
        .data(|d| d.get_temp::<std::collections::HashSet<Request>>(Id::new("word-font-attempted")))
        .unwrap_or_default();
    let mut total = ctx
        .data(|d| d.get_temp::<usize>(Id::new("word-font-total")))
        .unwrap_or(0);
    let Some(mut defs) =
        ctx.data(|d| d.get_temp::<egui::FontDefinitions>(Id::new("word-font-definitions")))
    else {
        return;
    };
    let db = DB.get_or_init(|| {
        let mut db = Database::new();
        db.load_system_fonts();
        Mutex::new(db)
    });
    let Ok(db) = db.lock() else {
        return;
    };
    let mut changed = false;
    for req in pending.into_iter().take(24) {
        if attempted.len() >= 64 {
            break;
        }
        if !attempted.insert(req.clone()) {
            continue;
        }
        if total >= 64 * 1024 * 1024 {
            continue;
        }
        let family = FontFamily::Name(key(&req).into());
        if defs.families.contains_key(&family) {
            continue;
        }
        let q = Query {
            families: &[Family::Name(&req.name)],
            weight: if req.bold {
                Weight::BOLD
            } else {
                Weight::NORMAL
            },
            stretch: Stretch::Normal,
            style: if req.italic {
                Style::Italic
            } else {
                Style::Normal
            },
        };
        let Some(id) = db.query(&q) else {
            continue;
        };
        let Some(info) = db.face(id) else {
            continue;
        };
        if !info
            .families
            .iter()
            .any(|(f, _)| f.eq_ignore_ascii_case(&req.name))
            || req.bold && info.weight.0 < 600
            || !req.bold && info.weight.0 > 550
            || req.italic && info.style == Style::Normal
            || !req.italic && info.style != Style::Normal
        {
            continue;
        }
        let data = db
            .with_face_data(id, |bytes, index| {
                if bytes.len() > 16 * 1024 * 1024
                    || total.saturating_add(bytes.len()) > 64 * 1024 * 1024
                {
                    return None;
                }
                if ab_glyph::FontRef::try_from_slice_and_index(bytes, index).is_err() {
                    return None;
                }
                let mut data = FontData::from_owned(bytes.to_vec());
                data.index = index;
                Some(data)
            })
            .flatten();
        let Some(data) = data else {
            continue;
        };
        total += data.font.len();
        let name = key(&req);
        let mut fallback = defs
            .families
            .get(&if req.bold {
                FontFamily::Name("strong".into())
            } else {
                FontFamily::Proportional
            })
            .cloned()
            .or_else(|| defs.families.get(&FontFamily::Proportional).cloned())
            .unwrap_or_default();
        fallback.insert(0, name.clone());
        defs.font_data.insert(name, data.into());
        defs.families.insert(family, fallback);
        changed = true;
    }
    ctx.data_mut(|d| {
        d.insert_temp(Id::new("word-font-attempted"), attempted);
        d.insert_temp(Id::new("word-font-total"), total);
    });
    if changed {
        remember_definitions(ctx, &defs);
        ctx.set_fonts(defs);
        ctx.request_repaint();
    }
}

pub fn remember_definitions(ctx: &egui::Context, defs: &egui::FontDefinitions) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("word-font-definitions"), defs.clone()));
}
pub fn status(ctx: &egui::Context) -> Option<(usize, usize)> {
    {
        let attempted = ctx
            .data(|d| {
                d.get_temp::<std::collections::HashSet<Request>>(Id::new("word-font-attempted"))
            })
            .map(|v| v.len())
            .unwrap_or(0);
        let found = ctx.fonts(|f| {
            f.families()
                .iter()
                .filter(|f| matches!(f,FontFamily::Name(n) if n.starts_with("dt-word:")))
                .count()
        });
        if attempted > 0 {
            return Some((found, attempted));
        }
    }
    let _ = ctx;
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registered_local_face_used_for_layout_when_available() {
        // Only a small set of ordinary local family names is queried. The
        // same loader is used by the actual app; no network/font redistribution.
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let name = ["Arial", "Liberation Sans", "DejaVu Sans", "Open Sans"]
            .into_iter()
            .find(|n| {
                let family = fontdb::Family::Name(n);
                let q = fontdb::Query {
                    families: &[family],
                    weight: fontdb::Weight::NORMAL,
                    stretch: fontdb::Stretch::Normal,
                    style: fontdb::Style::Normal,
                };
                db.query(&q).is_some_and(|id| {
                    db.face(id).is_some_and(|f| {
                        f.style == fontdb::Style::Normal
                            && f.weight.0 <= 550
                            && f.families.iter().any(|(s, _)| s.eq_ignore_ascii_case(n))
                    }) && db
                        .with_face_data(id, |b, i| {
                            b.len() <= 16 * 1024 * 1024
                                && ab_glyph::FontRef::try_from_slice_and_index(b, i).is_ok()
                        })
                        .unwrap_or(false)
                })
            });
        let Some(name) = name else {
            println!("No standard local test font; loader fallback only");
            return;
        };
        let ctx = egui::Context::default();
        remember_definitions(&ctx, &egui::FontDefinitions::default());
        let req = Request {
            name: name.into(),
            bold: false,
            italic: false,
        };
        ctx.data_mut(|d| d.insert_temp(Id::new("word-font-pending"), vec![req.clone()]));
        let _ = ctx.run(egui::RawInput::default(), |ctx| load_pending(ctx));
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let style = EffectiveRun {
                    font: Some(name.into()),
                    ..Default::default()
                };
                let (id, italic) = font(ui, &style, 16.);
                assert_eq!(id.family, FontFamily::Name(key(&req).into()));
                assert!(!italic);
                println!("Actual installed face resolved: {name}");
                assert_eq!(status(ctx), Some((1, 1)));
                ui.label(egui::RichText::new("Vật lí").font(id));
            });
        });
    }
}
