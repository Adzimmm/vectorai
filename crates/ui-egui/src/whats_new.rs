//! VectorAI: the app bar's What's New button, in Discord's old place, and the window it opens, listing what changed
//! in this build. `adzim/make_app.sh` writes the list into the bundle (`Resources/adzim/whats-new.json`: the version,
//! commit and build time, and `changes`, each a `date` and a `subject`, newest first). The button carries a dot until
//! the window has been opened once for this build; the commit last seen is kept in `whats-new-seen` in the app's data
//! folder.

use std::path::PathBuf;
use std::sync::OnceLock;

use craft::behavior::IconId;
use craft::ui::buttons::Button;
use craft::ui::contract::{Props, Show};
use craft::ui::primitives::IconSpec;
use egui::{Color32, Ui};
use serde_json::Value;

/// One change of the build.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Change {
    pub date: String,
    pub subject: String,
}

/// What the build's `whats-new.json` holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Notes {
    pub version: String,
    pub commit: String,
    pub built: String,
    pub changes: Vec<Change>,
}

impl Notes {
    /// The notes in `json`; empty fields for what it lacks.
    pub(crate) fn parse(json: &Value) -> Self {
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let changes = json
            .get("changes")
            .and_then(Value::as_array)
            .map(|list| list.iter().map(|c| Change { date: s(c, "date"), subject: s(c, "subject") }).filter(|c| !c.subject.is_empty()).collect())
            .unwrap_or_default();
        Notes { version: s(json, "version"), commit: s(json, "commit"), built: s(json, "built"), changes }
    }
}

/// The bundle's `Resources/adzim` folder, beside the running executable (`Contents/MacOS`).
fn resources() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.join("Resources").join("adzim"))
}

/// This build's notes, read once; `None` outside an installed app.
fn notes() -> Option<&'static Notes> {
    static NOTES: OnceLock<Option<Notes>> = OnceLock::new();
    NOTES
        .get_or_init(|| {
            let text = std::fs::read_to_string(resources()?.join("whats-new.json")).ok()?;
            Some(Notes::parse(&serde_json::from_str(&text).ok()?))
        })
        .as_ref()
}

/// The file that keeps the commit whose notes were seen last.
fn seen_file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let name = if cfg!(target_os = "macos") { "Library/Application Support/VectorAI" } else { ".config/VectorAI" };
    Some(PathBuf::from(home).join(name).join("whats-new-seen"))
}

/// The egui memory key of the window's open state, and of whether this build's notes were seen.
fn open_id() -> egui::Id {
    egui::Id::unique("vectorai.whats_new.open")
}
fn seen_id() -> egui::Id {
    egui::Id::unique("vectorai.whats_new.seen")
}

/// Whether this build's notes have been seen: on file, or opened in this run.
fn seen(ctx: &egui::Context, notes: &Notes) -> bool {
    if let Some(seen) = ctx.data(|d| d.get_temp::<bool>(seen_id())) {
        return seen;
    }
    let on_file = seen_file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|c| c.trim() == notes.commit);
    ctx.data_mut(|d| d.insert_temp(seen_id(), on_file));
    on_file
}

/// Marks this build's notes seen, on file too.
fn mark_seen(ctx: &egui::Context, notes: &Notes) {
    ctx.data_mut(|d| d.insert_temp(seen_id(), true));
    if let Some(file) = seen_file() {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).ok();
        }
        std::fs::write(file, &notes.commit).ok();
    }
}

/// The What's New button of the app bar. A dot marks a build whose notes have not been seen.
pub fn button(ui: &mut Ui) {
    let fresh = notes().is_some_and(|n| !n.commit.is_empty() && !seen(ui.ctx(), n));
    let tip = match notes() {
        Some(n) if !n.version.is_empty() => format!("What changed in this build ({})", n.version),
        _ => "What changed in this build".to_owned(),
    };
    let shown = Button::new("What's New").icon(IconSpec::svg(IconId::new("sparkles"))).tooltip(tip).show(ui);
    if fresh {
        let r = ui.min_rect();
        ui.painter().circle_filled(egui::pos2(r.right() - 3.0, r.top() + 4.0), 3.5, Color32::from_rgb(0xF2, 0x55, 0x3A));
    }
    if shown.clicks > 0 {
        let ctx = ui.ctx().clone();
        let open = ctx.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false);
        ctx.data_mut(|d| d.insert_temp(open_id(), !open));
        if let Some(n) = notes() {
            mark_seen(&ctx, n);
        }
    }
}

/// The What's New window, while it is open.
pub fn window(ctx: &egui::Context) {
    let mut open = ctx.data(|d| d.get_temp::<bool>(open_id())).unwrap_or(false);
    if !open {
        return;
    }
    egui::Window::new("What's New").open(&mut open).collapsible(false).resizable(true).default_width(460.0).default_height(420.0).show(ctx, |ui| {
        match notes() {
            None => {
                ui.label("No change list in this build. Install VectorAI with adzim/make_app.sh to see what changed.");
            }
            Some(n) => {
                let short = n.commit.get(..7).unwrap_or(&n.commit);
                ui.label(egui::RichText::new(format!("VectorAI {}", n.version)).strong().size(15.0));
                ui.label(egui::RichText::new(format!("Build {short} · {}", n.built.replace('T', " ").trim_end_matches('Z'))).weak());
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let mut last = "";
                    for c in &n.changes {
                        if c.date != last {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(&c.date).strong());
                            last = &c.date;
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label("•");
                            ui.label(&c.subject);
                        });
                    }
                });
            }
        }
    });
    ctx.data_mut(|d| d.insert_temp(open_id(), open));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_read_the_build_list_and_skip_empty_changes() {
        let n = Notes::parse(&serde_json::json!({
            "version": "1.2", "commit": "abc1234def", "built": "2026-12-09T03:00:00Z",
            "changes": [{"date": "2026-12-09", "subject": "Tools like Illustrator"}, {"date": "2026-12-08", "subject": ""}]
        }));
        assert_eq!(n.version, "1.2");
        assert_eq!(n.changes, vec![Change { date: "2026-12-09".into(), subject: "Tools like Illustrator".into() }]);
        assert_eq!(Notes::parse(&serde_json::json!({})), Notes::default());
    }
}
