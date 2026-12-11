//! The Settings page's "Keys and pads" section: every command with its key and pad button, as the player set them
//! ([`super::bindings`]). ↑ ↓ move between commands, ← → between the cells of a row (Key, its clear mark, Pad, its
//! clear mark, Reset), Enter (A) takes the focused cell: a key or pad cell then waits for the new key or button
//! (Esc or B cancels), a clear mark clears it, Reset puts the command back. A key or button another command has is
//! shown in a banner and the change waits there until it is resolved: take it from the other command, or cancel.
//! Nothing that meets another command is ever saved. Keyboard-only and pad-only both reach every cell that they can
//! change (a pad-only player changes pad buttons, a keyboard-only player changes keys).

use egui::{Align2, Rect, Stroke, pos2, vec2};

use crate::editor::theme::{font, rgb, tokens};

use super::bindings::{self, Clash, Entry, Overrides, Scope};
use super::draw;
use super::focus;
use super::nav::{Key, Pad};
use super::words;

/// The cells of a row, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Key,
    ClearKey,
    Pad,
    ClearPad,
    Reset,
}

const CELLS: [Cell; 5] = [Cell::Key, Cell::ClearKey, Cell::Pad, Cell::ClearPad, Cell::Reset];

/// What is waited for: the new key or button of a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub id: String,
    pub pad: bool,
}

/// The key or button a change would give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Key(Option<Key>),
    Pad(Option<Pad>),
}

/// A change that meets another command and waits to be resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Banner {
    pub id: String,
    pub value: Value,
    pub clashes: Vec<Clash>,
    /// 0: take it from the others (only when none is fixed), then Cancel.
    pub focus: usize,
}

impl Banner {
    fn can_take(&self) -> bool {
        self.clashes.iter().all(|c| !c.fixed)
    }

    /// The buttons: Take it, Cancel (Take it is left out for a fixed role).
    pub fn buttons(&self) -> usize {
        if self.can_take() { 2 } else { 1 }
    }

    fn names(&self) -> String {
        let mut n: Vec<&str> = self.clashes.iter().map(|c| words::t(c.what)).collect();
        n.dedup();
        n.join(", ")
    }

    pub fn line(&self) -> String {
        let what = match self.value {
            Value::Key(Some(k)) => bindings::chord_text(k),
            Value::Pad(Some(p)) => bindings::pad_text(p).to_string(),
            _ => String::new(),
        };
        words::clash_line(&what, &self.names())
    }
}

/// The section's state.
#[derive(Default)]
pub struct KeysPage {
    /// 0 is the head row (Back, Reset all), then one row per command.
    pub row: usize,
    pub cell: usize,
    top: usize,
    pub capture: Option<Capture>,
    pub banner: Option<Banner>,
    /// The last thing that did not work (a key that types text).
    pub note: Option<String>,
    /// The rows as drawn (the layout check reads them).
    pub drawn: Vec<Rect>,
    /// What the section's controls were drawn at, for the checks.
    pub cells: Vec<(usize, Cell, Rect)>,
    /// The banner as drawn.
    pub banner_rect: Option<Rect>,
}

/// What a frame of the section asks the page to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// Leave the section.
    Close,
}

const ROW_H: f32 = 38.0;
const HEAD: f32 = 84.0;
const BANNER_H: f32 = 66.0;

fn listed() -> Vec<&'static Entry> {
    bindings::listed()
}

fn scope_name(e: &Entry) -> Option<&'static str> {
    match e.scope {
        Scope::Pages(ws) => ws.first().map(|w| w.name()),
        Scope::Editor => Some(words::t(words::MAP_EDITOR)),
        Scope::Shell => None,
    }
}

impl KeysPage {
    fn rows(&self) -> usize {
        listed().len() + 1
    }

    /// Whether the cell exists on the row (a cell that cannot be changed or cleared is not there).
    fn valid(&self, row: usize, cell: usize, ov: &Overrides) -> bool {
        if row == 0 {
            return cell == 0 || (cell == 1 && !ov.is_default());
        }
        let Some(e) = listed().get(row - 1).copied() else { return false };
        match CELLS[cell.min(4)] {
            Cell::Key => e.key_free,
            Cell::ClearKey => e.key_free && ov.key(e).is_some(),
            Cell::Pad => e.pad_free,
            Cell::ClearPad => e.pad_free && ov.pad(e).is_some(),
            Cell::Reset => ov.changed(&e.id),
        }
    }

    /// The nearest cell that exists, at or after `cell` (else before).
    fn settle(&mut self) {
        let ov = bindings::current();
        let cells = if self.row == 0 { 2 } else { 5 };
        if self.valid(self.row, self.cell, &ov) {
            return;
        }
        let after = (self.cell..cells).find(|c| self.valid(self.row, *c, &ov));
        let before = (0..self.cell.min(cells)).rev().find(|c| self.valid(self.row, *c, &ov));
        if let Some(c) = after.or(before) {
            self.cell = c;
        }
    }

    pub fn step_row(&mut self, d: i32) -> bool {
        if self.capture.is_some() || self.banner.is_some() {
            return false;
        }
        let to = (self.row as i32 + d).clamp(0, self.rows() as i32 - 1) as usize;
        let moved = to != self.row;
        self.row = to;
        self.settle();
        moved
    }

    /// ← → move over the row's cells (or the banner's buttons).
    pub fn step_cell(&mut self, d: i32) -> bool {
        if let Some(b) = self.banner.as_mut() {
            let n = b.buttons() as i32;
            b.focus = (b.focus as i32 + d).clamp(0, n - 1) as usize;
            return true;
        }
        if self.capture.is_some() {
            return false;
        }
        let ov = bindings::current();
        let cells = if self.row == 0 { 2 } else { 5 } as i32;
        let mut c = self.cell as i32 + d;
        while (0..cells).contains(&c) {
            if self.valid(self.row, c as usize, &ov) {
                self.cell = c as usize;
                return true;
            }
            c += d;
        }
        false
    }

    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    /// Esc / B: cancel what waits, else leave the section. True when it did something.
    pub fn back(&mut self) -> bool {
        if self.capture.take().is_some() || self.banner.take().is_some() {
            self.note = None;
            return true;
        }
        false
    }

    /// Enter / A on the focused cell. Returns Some(Out::Close) to leave the section.
    pub fn activate(&mut self) -> Option<Out> {
        if let Some(b) = self.banner.clone() {
            if b.can_take() && b.focus == 0 {
                self.take(&b);
            }
            self.banner = None;
            return None;
        }
        if self.capture.is_some() {
            return None;
        }
        self.note = None;
        self.press(self.row, self.cell)
    }

    fn press(&mut self, row: usize, cell: usize) -> Option<Out> {
        self.row = row;
        self.cell = cell;
        if row == 0 {
            if cell == 0 {
                return Some(Out::Close);
            }
            bindings::set(Overrides::default());
            self.kept();
            return None;
        }
        let e = listed().get(row - 1).copied()?;
        match CELLS[cell.min(4)] {
            Cell::Key => self.capture = Some(Capture { id: e.id.clone(), pad: false }),
            Cell::Pad => self.capture = Some(Capture { id: e.id.clone(), pad: true }),
            Cell::ClearKey => self.assign(&e.id, Value::Key(None)),
            Cell::ClearPad => self.assign(&e.id, Value::Pad(None)),
            Cell::Reset => {
                self.assign(&e.id, Value::Key(e.key));
                if self.banner.is_none() {
                    self.assign(&e.id, Value::Pad(e.pad));
                }
                if self.banner.is_none() {
                    let mut o = bindings::current();
                    o.reset(&e.id);
                    bindings::set(o);
                    self.kept();
                }
            }
        }
        self.settle();
        None
    }

    /// The player pressed `chord` while a key was waited for.
    pub fn capture_key(&mut self, chord: Key) {
        let Some(c) = self.capture.clone().filter(|c| !c.pad) else { return };
        if chord.key == egui::Key::Escape && !chord.ctrl && !chord.shift && !chord.alt {
            self.capture = None;
            return;
        }
        self.capture = None;
        if !bindings::key_allowed(&c.id, chord) {
            self.note = Some(words::t(words::KEY_NEEDS_CTRL).to_string());
            return;
        }
        self.assign(&c.id, Value::Key(Some(chord)));
    }

    /// A pad button while a button (or a key: B cancels) was waited for. True when it was taken here.
    pub fn capture_pad(&mut self, b: Pad) -> bool {
        let Some(c) = self.capture.clone() else { return false };
        self.capture = None;
        if b == Pad::B || !c.pad {
            return true;
        }
        self.assign(&c.id, Value::Pad(Some(b)));
        true
    }

    /// Give `id` the value, or show what it meets.
    fn assign(&mut self, id: &str, v: Value) {
        let ov = bindings::current();
        let clashes = match v {
            Value::Key(Some(c)) => ov.key_clashes(id, c),
            Value::Pad(Some(p)) => ov.pad_clashes(id, p),
            _ => vec![],
        };
        if clashes.is_empty() {
            self.commit(id, v);
        } else {
            self.banner = Some(Banner { id: id.to_string(), value: v, clashes, focus: 0 });
        }
    }

    fn commit(&mut self, id: &str, v: Value) {
        let mut o = bindings::current();
        match v {
            Value::Key(k) => o.set_key(id, k),
            Value::Pad(p) => o.set_pad(id, p),
        }
        bindings::set(o);
        self.kept();
    }

    /// The banner's "take it": the others lose it, the command gets it.
    fn take(&mut self, b: &Banner) {
        let mut o = bindings::current();
        for c in &b.clashes {
            match b.value {
                Value::Key(_) => o.set_key(&c.id, None),
                Value::Pad(_) => o.set_pad(&c.id, None),
            }
        }
        match b.value {
            Value::Key(k) => o.set_key(&b.id, k),
            Value::Pad(p) => o.set_pad(&b.id, p),
        }
        bindings::set(o);
        self.kept();
    }

    fn kept(&mut self) {
        super::access::save();
        self.settle();
    }

    pub fn draw(&mut self, ui: &mut egui::Ui, inner: Rect, focused: bool) -> Option<Out> {
        let t = tokens();
        let p = ui.painter().clone();
        let ov = bindings::current();
        let all = listed();
        p.text(
            inner.left_top(),
            Align2::LEFT_TOP,
            words::t(words::KEYS_AND_PADS),
            font(crate::editor::theme::TITLE, 34.0),
            rgb(t.lime),
        );
        let line = match &self.capture {
            Some(c) if c.pad => words::t(words::PRESS_A_BUTTON).to_string(),
            Some(_) => words::t(words::PRESS_A_KEY).to_string(),
            None => self.note.clone().unwrap_or_else(|| words::t(words::KEYS_AND_PADS_LINE).to_string()),
        };
        let g = p.layout(line, font("body", 13.0), rgb(t.dim), inner.width());
        p.galley(inner.left_top() + vec2(0.0, 46.0), g, rgb(t.dim));

        let banner_h = if self.banner.is_some() { BANNER_H } else { 0.0 };
        let list_top = inner.top() + HEAD + ROW_H + 6.0;
        let room = inner.bottom() - list_top - banner_h - 4.0;
        let visible = ((room / ROW_H).floor() as usize).clamp(1, all.len().max(1));
        // The focused row stays in view.
        let list_row = self.row.saturating_sub(1);
        if self.row > 0 {
            if list_row < self.top {
                self.top = list_row;
            } else if list_row >= self.top + visible {
                self.top = list_row + 1 - visible;
            }
        }
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 && ui.rect_contains_pointer(inner) {
            let step = if scroll > 0.0 { -1 } else { 1 };
            self.top = (self.top as i32 + step).clamp(0, all.len().saturating_sub(visible) as i32) as usize;
        }
        self.top = self.top.min(all.len().saturating_sub(visible));

        let name_w = (inner.width() * 0.36).clamp(190.0, 300.0);
        let x_key = inner.left() + name_w;
        let xs = [x_key, x_key + 168.0, x_key + 214.0, x_key + 308.0, x_key + 354.0];
        let ws = [160.0, 38.0, 90.0, 38.0, 84.0];
        self.drawn.clear();
        self.cells.clear();
        let mut act: Option<(usize, usize)> = None;
        let on = |s: &Self, row: usize, cell: usize| focused && s.banner.is_none() && s.row == row && s.cell == cell;

        // The head row: Back, Reset all, and the columns' names.
        let hy = inner.top() + HEAD;
        let head = Rect::from_min_size(pos2(inner.left(), hy), vec2(inner.width(), ROW_H));
        if focused && self.row == 0 {
            focus::fill(&p, head.expand(2.0));
        }
        for (i, text) in [words::t(words::BACK), words::t(words::KEYS_RESET_ALL)].into_iter().enumerate() {
            let w = if i == 0 { 80.0 } else { 120.0 };
            let x = inner.left() + if i == 0 { 0.0 } else { 88.0 };
            let r = Rect::from_min_size(pos2(x, hy), vec2(w, ROW_H - 2.0));
            let enabled = self.valid(0, i, &ov);
            let resp = draw::named(
                ui.put(r, draw::pill(text).sense(if enabled { egui::Sense::click() } else { egui::Sense::hover() })),
                text,
            );
            if resp.clicked() && enabled {
                act = Some((0, i));
            }
            self.cells.push((0, if i == 0 { Cell::Key } else { Cell::ClearKey }, r));
            if on(self, 0, i) {
                focus::ring(&p, r.expand(3.0));
            }
        }
        for (text, x) in [(words::t(words::KEYS_KEY), xs[0]), (words::t(words::KEYS_PAD), xs[2])] {
            p.text(pos2(x + 8.0, hy + ROW_H / 2.0), Align2::LEFT_CENTER, text, font("body", 13.0), rgb(t.dim));
        }
        let to = (self.top + visible).min(all.len());
        p.text(
            pos2(inner.right(), hy + ROW_H / 2.0),
            Align2::RIGHT_CENTER,
            words::keys_range(self.top + 1, to, all.len()),
            font("body", 13.0),
            rgb(t.dim),
        );

        for (n, e) in all.iter().enumerate().skip(self.top).take(visible) {
            let row = n + 1;
            let y = list_top + (n - self.top) as f32 * ROW_H;
            let rr = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), ROW_H));
            self.drawn.push(rr);
            if focused && self.banner.is_none() && self.row == row {
                focus::fill(&p, rr.expand(2.0));
            }
            let name = match scope_name(e) {
                Some(s) => format!("{s} · {}", words::t(e.what)),
                None => words::t(e.what).to_string(),
            };
            let mut clip = p.clone();
            clip.set_clip_rect(Rect::from_min_max(rr.min, pos2(x_key - 8.0, rr.bottom())));
            clip.text(
                pos2(inner.left() + 4.0, y + ROW_H / 2.0),
                Align2::LEFT_CENTER,
                name,
                font("body", 13.0),
                rgb(t.ink),
            );
            for (ci, cell) in CELLS.iter().enumerate() {
                if !self.valid(row, ci, &ov) {
                    continue;
                }
                let r = Rect::from_min_size(pos2(xs[ci], y), vec2(ws[ci], ROW_H - 2.0));
                let waiting = self.capture.as_ref().is_some_and(|c| c.id == e.id && c.pad == (*cell == Cell::Pad))
                    && matches!(cell, Cell::Key | Cell::Pad);
                let text = match cell {
                    Cell::Key if waiting => words::t(words::KEYS_WAITING).to_string(),
                    Cell::Key => {
                        ov.key(e).map(bindings::chord_text).unwrap_or_else(|| words::t(words::NO_KEY).to_string())
                    }
                    Cell::Pad if waiting => words::t(words::KEYS_WAITING).to_string(),
                    Cell::Pad => ov
                        .pad(e)
                        .map(|p| bindings::pad_text(p).to_string())
                        .unwrap_or_else(|| words::t(words::NO_BUTTON).to_string()),
                    Cell::ClearKey | Cell::ClearPad => words::t(words::KEYS_CLEAR_MARK).to_string(),
                    Cell::Reset => words::t(words::RESET).to_string(),
                };
                let mut b = draw::pill(&text);
                if waiting {
                    b = b.stroke(Stroke::new(2.0, rgb(t.lime)));
                }
                let label = match cell {
                    Cell::ClearKey => format!("{} {}", words::t(words::KEYS_CLEAR), words::t(words::KEYS_KEY)),
                    Cell::ClearPad => format!("{} {}", words::t(words::KEYS_CLEAR), words::t(words::KEYS_PAD)),
                    _ => format!("{}: {text}", words::t(e.what)),
                };
                let resp = draw::named(ui.put(r, b), label);
                if resp.clicked() {
                    act = Some((row, ci));
                }
                self.cells.push((row, *cell, r));
                if on(self, row, ci) {
                    focus::ring(&p, r.expand(3.0));
                }
            }
        }

        // The clash banner: what the key or button meets, and the two ways out.
        self.banner_rect = None;
        let mut take_it = None;
        if let Some(b) = self.banner.clone() {
            let br =
                Rect::from_min_size(pos2(inner.left(), inner.bottom() - BANNER_H), vec2(inner.width(), BANNER_H - 4.0));
            self.banner_rect = Some(br);
            p.rect_filled(br, 8.0, rgb(t.sel));
            p.rect_stroke(br, 8.0, Stroke::new(1.5, rgb(t.outline)), egui::StrokeKind::Inside);
            let mut q = p.clone();
            q.set_clip_rect(br);
            let g = q.layout(b.line(), font("body", 14.0), rgb(t.ink), br.width() - 24.0);
            q.galley(br.left_top() + vec2(12.0, 6.0), g, rgb(t.ink));
            let mut x = br.left() + 12.0;
            let y = br.bottom() - 36.0;
            let mut names = vec![];
            if b.can_take() {
                names.push(words::take_from(&b.names()));
            }
            names.push(words::t(words::CANCEL).to_string());
            for (i, text) in names.into_iter().enumerate() {
                let w = (text.chars().count() as f32 * 9.5 + 30.0).clamp(90.0, br.width() - 24.0);
                let r = Rect::from_min_size(pos2(x, y), vec2(w, 32.0));
                let resp = draw::named(ui.put(r, draw::pill(&text).min_size(vec2(0.0, 32.0))), text.clone());
                if resp.clicked() {
                    take_it = Some(b.can_take() && i == 0);
                }
                if focused && b.focus == i {
                    focus::ring(&p, r.expand(3.0));
                }
                x += w + 10.0;
            }
        }
        if let Some(take) = take_it {
            if let Some(b) = self.banner.take()
                && take
            {
                self.take(&b);
            }
            return None;
        }
        if let Some((row, cell)) = act {
            return self.press(row, cell);
        }
        None
    }
}
