//! The Streaming tab: what the game loads and draws from the camera's spot, what draws the selected prop, and the
//! flags for the props the mod added or moved (pop-in, collision gaps, a loaded set over the original's largest),
//! each with Show and, for an addition, the one-step fix "Stream with section N" (`Op::StreamWith`).
//! The rules and their evidence are `ob_studio::streaming`; this is its page in World's dock.

use glam::Vec2;
use ob_map::tools::map::format::MapMod;
use ob_studio::streaming::{self, Finding, Spot};

use super::state::{EditorState, Level, Panel};
use super::{undo, validate};
use crate::studio::words::{self, t};

/// The tab's key (`--tab`, the dock).
pub const TAB: &str = "streaming";

/// The report for one state of the mod and one spot, kept until either changes.
#[derive(Default)]
pub struct StreamTab {
    seen: Option<(MapMod, usize)>,
    findings: Vec<Finding>,
    spot: Option<(Vec2, Spot)>,
}

/// The camera's position on the ground, snapped to 2 m: the spot is made again only when it moves to another.
fn cell(p: Vec2) -> Vec2 {
    (p / 2.0).floor() * 2.0
}

fn check_of(f: &Finding) -> validate::Check {
    let mut c = validate::Check::general(Level::Warning, f.text.clone(), f.at.unwrap_or(Vec2::ZERO));
    c.at = f.at;
    c.prop = f.prop;
    c.code = Some(f.kind.code());
    c
}

impl StreamTab {
    fn update(&mut self, s: &EditorState) {
        let w = &s.session.world;
        let changed = self.seen.as_ref().is_none_or(|(m, n)| *m != s.session.map || *n != w.placements.len());
        if changed {
            self.findings = streaming::findings(w);
            self.seen = Some((s.session.map.clone(), w.placements.len()));
            self.spot = None;
        }
        let at = cell(s.camera.position.truncate());
        if self.spot.as_ref().is_none_or(|(c, _)| *c != at) {
            self.spot = Some((at, streaming::spot(w, s.camera.position.truncate())));
        }
    }

    /// The findings now (for tests and the Problems list).
    pub fn findings(&mut self, s: &EditorState) -> &[Finding] {
        self.update(s);
        &self.findings
    }

    pub fn page(&mut self, s: &mut EditorState, ui: &mut egui::Ui) {
        self.update(s);
        let spot = self.spot.as_ref().map(|x| x.1.clone()).unwrap_or_default();
        match spot.road {
            Some(road) => {
                ui.label(words::stream_spot(
                    road,
                    spot.loaded.len(),
                    spot.pooled as f64 / 1_048_576.0,
                    streaming::POOL_BYTES as f64 / 1_048_576.0,
                    spot.drawn.len(),
                ));
            }
            None => {
                ui.label(t(words::STREAM_NO_ROAD));
            }
        }
        if let [i] = s.selection[..]
            && let Some(it) = streaming::item(&s.session.world, i)
        {
            let name = s.session.world.solids.get(s.session.world.placements[i].solid).map_or("", |x| x.name.as_str()).to_string();
            let c = if it.reachable { words::STREAM_COLLISION_OK } else { words::STREAM_COLLISION_GAP };
            ui.label(words::stream_item(&name, it.section, it.drawn_from.len(), c));
        }
        ui.separator();
        let has_edits = s.session.world.map_overlay.first_added.is_some() || !s.session.world.map_overlay.original_at.is_empty();
        if self.findings.is_empty() {
            ui.label(t(if has_edits { words::STREAM_ALL_GOOD } else { words::STREAM_NOTHING }));
        }
        let findings = self.findings.clone();
        let mut fixed = None;
        egui::ScrollArea::vertical().id_salt("stream").auto_shrink([false, true]).show(ui, |ui| {
            for (i, f) in findings.iter().enumerate() {
                let c = check_of(f);
                ui.push_id(i, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        validate::mark(ui, &c);
                        if let (Some(fix), Some(id)) = (&f.fix, &f.id)
                            && ui
                                .button(words::stream_fix(fix.section))
                                .on_hover_text(t(words::STREAM_FIX_HELP))
                                .clicked()
                        {
                            fixed = Some((id.clone(), fix.section));
                        }
                        if (f.at.is_some() || f.prop.is_some()) && ui.button(t(words::SHOW)).clicked() {
                            validate::show(s, &c);
                        }
                        ui.label(&f.text);
                    });
                });
            }
            if spot.road.is_some() {
                ui.label(words::stream_list(words::STREAM_DRAWS, &spot.drawn));
                ui.label(words::stream_list(words::STREAM_LOADS, &spot.loaded));
            }
            ui.label(egui::RichText::new(t(words::STREAM_NOTE)).small().weak());
        });
        if let Some((id, section)) = fixed {
            let _ = undo::run(s, streaming::stream_op(&id, section));
        }
    }
}

impl Panel for StreamTab {
    fn ui(&mut self, s: &mut EditorState, ui: &mut egui::Ui) {
        self.page(s, ui);
    }
}
