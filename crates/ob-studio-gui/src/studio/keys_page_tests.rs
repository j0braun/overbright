//! Settings ▸ Keys and pads: the section at the six sizes for the mouse, the keys and the pad (with a clash open
//! too), a key changed by keyboard alone, a pad button changed by the pad alone, a clash shown and resolved, and
//! the change kept in the settings file and nowhere else.

use std::path::PathBuf;

use ob_look::legends::InputKind;
use ob_testkit::matrix::{self as kit, STANDARD};

use super::Studio;
use super::bindings::{self, Overrides};
use super::keys_page::Capture;
use super::matrix;
use super::nav::{Area, Key, Pad};
use super::settings::{ROWS, Row};
use super::shot::{frames, raw_input};
use super::workspace::Workspace;
use crate::editor::theme::TEST_LOCK;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ob-studio-keys-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Puts the default keys back and the settings file's place back when a test ends (even by a panic).
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        bindings::set(Overrides::default());
        crate::editor::weak::set_test_path(None);
    }
}

fn key(k: egui::Key, ctrl: bool) -> egui::Event {
    egui::Event::Key {
        key: k,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers { ctrl, command: ctrl, ..Default::default() },
    }
}

fn press(s: &mut Studio, size: (u32, u32), events: Vec<egui::Event>) {
    s.frame(raw_input(size, 1.0, 0, events));
}

/// The section's row of a command.
fn row_of(id: &str) -> usize {
    bindings::listed().iter().position(|e| e.id == id).unwrap() + 1
}

fn open(s: &mut Studio, size: (u32, u32)) {
    s.workspace(Workspace::Settings);
    frames(s, size, 1.0, 2);
    s.nav.area = Area::View;
    s.settings.focus = ROWS.iter().position(|r| *r == Row::Keys).unwrap();
    frames(s, size, 1.0, 1);
    press(s, size, vec![key(egui::Key::Enter, false)]);
    assert!(s.settings.in_keys, "Enter on the row opens the section");
    frames(s, size, 1.0, 1);
}

fn read() -> String {
    std::fs::read_to_string(crate::editor::weak::path()).unwrap_or_default()
}

#[test]
fn the_section_draws_at_the_six_sizes_with_every_input_and_a_clash() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _r = Restore;
    let d = dir("sizes");
    crate::editor::weak::set_test_path(Some(d.join("studio-settings.toml")));
    for clash in [false, true] {
        let name = format!("Keys and pads (clash {clash})");
        let report = kit::run(&name, &STANDARD, &matrix::INPUTS, |size, input| {
            let mut s = Studio::new(d.clone(), None);
            s.nav.workspace = Workspace::Settings;
            s.nav.input = input;
            s.settings.in_keys = true;
            s.settings.keys.row = 1;
            if clash {
                s.settings.keys.capture = Some(Capture { id: "test".into(), pad: false });
                s.settings.keys.capture_key(Key { key: egui::Key::K, ctrl: true, shift: false, alt: false });
                assert!(s.settings.keys.banner.is_some());
            }
            let (_, l) = frames(&mut s, (size.w, size.h), matrix::scale_of(size), 2);
            let mut problems = l.problems();
            if !l.too_small {
                assert!(!s.settings.drawn.is_empty());
                let mut rects = s.settings.drawn.clone();
                rects.extend(s.settings.keys.cells.iter().map(|c| c.2));
                rects.extend(s.settings.keys.banner_rect);
                problems.extend(matrix::inside_view(&l, &rects));
                // No two cells of a row meet.
                let cells = &s.settings.keys.cells;
                for (i, a) in cells.iter().enumerate() {
                    for b in &cells[i + 1..] {
                        if a.2.intersects(b.2) {
                            problems.push(format!("cells {:?} and {:?} meet", a.1, b.1));
                        }
                    }
                }
                // The banner covers no row.
                if let Some(b) = s.settings.keys.banner_rect {
                    if s.settings.drawn.iter().any(|r| r.intersects(b)) {
                        problems.push("the banner covers a row".into());
                    }
                }
            }
            problems
        });
        report.finish(&name);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Keyboard only: open the section, wait for a key on Test, press F9; it is read at once and kept; Reset puts F5 back.
#[test]
fn a_key_is_changed_by_the_keyboard_alone_and_kept_in_the_settings_file() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _r = Restore;
    let d = dir("kbd");
    crate::editor::weak::set_test_path(Some(d.join("studio-settings.toml")));
    let size = (1280, 800);
    let mut s = Studio::new(d.clone(), None);
    open(&mut s, size);
    s.settings.keys.row = row_of("test") - 1;
    press(&mut s, size, vec![key(egui::Key::ArrowDown, false)]);
    assert_eq!(s.settings.keys.row, row_of("test"));
    // Enter waits for a key; Esc cancels; Enter again and F9 takes.
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    assert!(s.settings.keys.capturing());
    press(&mut s, size, vec![key(egui::Key::Escape, false)]);
    assert!(!s.settings.keys.capturing());
    assert!(s.settings.in_keys, "Esc only cancelled the wait");
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    press(&mut s, size, vec![key(egui::Key::F9, false)]);
    assert_eq!(bindings::label("test"), "F9");
    assert!(read().contains("\"test\" = \"F9\""), "{}", read());
    // The new key tests; the old one no longer does.
    assert_eq!(
        super::nav::key_command(Key { key: egui::Key::F9, ctrl: false, shift: false, alt: false }),
        Some(super::nav::Command::Test)
    );
    assert_eq!(super::nav::key_command(Key { key: egui::Key::F5, ctrl: false, shift: false, alt: false }), None);
    // A typing key is refused with its reason, nothing changes.
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    press(&mut s, size, vec![key(egui::Key::Q, false)]);
    assert_eq!(bindings::label("test"), "F9");
    assert!(s.settings.keys.note.is_some());
    // Clear: the key cell → its clear mark → Enter.
    press(&mut s, size, vec![key(egui::Key::ArrowRight, false)]);
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    assert_eq!(bindings::label("test"), "");
    assert!(read().contains("\"test\" = \"\""));
    // Reset: right to the Reset cell, Enter.
    for _ in 0..4 {
        press(&mut s, size, vec![key(egui::Key::ArrowRight, false)]);
    }
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    assert_eq!(bindings::label("test"), "F5");
    assert!(!read().contains("[keys]"), "{}", read());
    // Esc leaves the section.
    press(&mut s, size, vec![key(egui::Key::Escape, false)]);
    assert!(!s.settings.in_keys);
    let _ = std::fs::remove_dir_all(&d);
}

/// Pad only: a button already taken shows the clash; "Take it" gives it, the other loses it; B cancels first.
#[test]
fn a_pad_button_is_changed_by_the_pad_alone_and_a_clash_is_resolved_before_saving() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _r = Restore;
    let d = dir("pad");
    crate::editor::weak::set_test_path(Some(d.join("studio-settings.toml")));
    let size = (1280, 800);
    let mut s = Studio::new(d.clone(), None);
    s.workspace(Workspace::Settings);
    frames(&mut s, size, 1.0, 2);
    s.nav.area = Area::View;
    for _ in 0..ROWS.len() {
        s.pad(Pad::Down, InputKind::Xbox);
    }
    assert_eq!(ROWS[s.settings.focus], Row::Keys);
    s.pad(Pad::A, InputKind::Xbox);
    assert!(s.settings.in_keys);
    frames(&mut s, size, 1.0, 1);
    // Down to Test's row, over to its pad cell.
    s.settings.keys.row = row_of("test") - 1;
    s.pad(Pad::Down, InputKind::Xbox);
    s.pad(Pad::Right, InputKind::Xbox);
    s.pad(Pad::Right, InputKind::Xbox);
    s.pad(Pad::A, InputKind::Xbox);
    assert!(s.settings.keys.capturing());
    // B cancels the wait, nothing changed.
    s.pad(Pad::B, InputKind::Xbox);
    assert!(!s.settings.keys.capturing() && s.settings.in_keys);
    s.pad(Pad::A, InputKind::Xbox);
    // LB is Previous workspace's: the clash waits, nothing is saved.
    s.pad(Pad::LB, InputKind::Xbox);
    let b = s.settings.keys.banner.clone().expect("a clash banner");
    assert_eq!(b.clashes[0].id, "prev_workspace");
    assert_eq!(bindings::pad_of("test"), Some(Pad::Start));
    assert!(!read().contains("[pads]"));
    // B cancels the clash: still Start.
    s.pad(Pad::B, InputKind::Xbox);
    assert!(s.settings.keys.banner.is_none() && s.settings.in_keys);
    assert_eq!(bindings::pad_of("test"), Some(Pad::Start));
    // Again, and A takes it from the other.
    s.pad(Pad::A, InputKind::Xbox);
    s.pad(Pad::LB, InputKind::Xbox);
    assert!(s.settings.keys.banner.is_some());
    s.pad(Pad::A, InputKind::Xbox);
    assert_eq!(bindings::pad_of("test"), Some(Pad::LB));
    assert_eq!(bindings::pad_of("prev_workspace"), None);
    assert!(read().contains("[pads]") && read().contains("\"test\" = \"LB\""), "{}", read());
    // LB is read as Test now, and Start does nothing.
    assert_eq!(super::nav::pad_command(Pad::LB), Some(super::nav::Command::Test));
    assert_eq!(super::nav::pad_command(Pad::Start), None);
    let _ = std::fs::remove_dir_all(&d);
}

/// A clash by keyboard: the key is shown against what has it, Cancel keeps both, Take it moves the key.
#[test]
fn a_key_clash_is_shown_and_resolved_by_the_keyboard() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _r = Restore;
    let d = dir("clash");
    crate::editor::weak::set_test_path(Some(d.join("studio-settings.toml")));
    let size = (1280, 800);
    let mut s = Studio::new(d.clone(), None);
    open(&mut s, size);
    s.settings.keys.row = row_of("test");
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    press(&mut s, size, vec![key(egui::Key::K, true)]);
    let b = s.settings.keys.banner.clone().expect("Ctrl+K is Find's");
    assert_eq!(b.line(), "Ctrl+K is already Find.");
    assert_eq!(bindings::label("test"), "F5");
    // ← → move over the banner's buttons; Cancel (→ Enter) keeps both.
    press(&mut s, size, vec![key(egui::Key::ArrowRight, false)]);
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    assert!(s.settings.keys.banner.is_none());
    assert_eq!((bindings::label("test"), bindings::label("find")), ("F5".into(), "Ctrl+K".into()));
    // Again; Enter on the first button takes it.
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    press(&mut s, size, vec![key(egui::Key::K, true)]);
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    assert_eq!((bindings::label("test"), bindings::label("find")), ("Ctrl+K".into(), "".into()));
    // The Menu key keeps its role: a clash with it cannot be taken, only cancelled.
    press(&mut s, size, vec![key(egui::Key::Enter, false)]);
    press(&mut s, size, vec![key(egui::Key::Menu, false)]);
    let b = s.settings.keys.banner.clone().expect("the Menu key is a fixed role");
    assert_eq!(b.buttons(), 1);
    assert!(b.clashes[0].fixed);
    let _ = std::fs::remove_dir_all(&d);
}

/// A rebound key shows where the player looks for it: the key table, Help, the menus and the legend.
#[test]
fn the_keys_as_set_show_in_the_table_and_the_legend() {
    use ob_look::legends::{Btn, Glyph, GlyphSet};
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _r = Restore;
    let mut o = Overrides::default();
    o.set_key("find", Some(Key { key: egui::Key::F, ctrl: true, shift: true, alt: false }));
    o.set_pad("find", None);
    o.set_pad("test", Some(Pad::Y));
    bindings::set(o);
    assert_eq!(bindings::label("find"), "Ctrl+Shift+F");
    let keys = bindings::legend_glyphs(GlyphSet::Keys, Btn::Y, &[Glyph::Key("Ctrl+K")]);
    assert_eq!(keys, [Glyph::Key("Ctrl+Shift+F")]);
    let pad = bindings::legend_glyphs(GlyphSet::Xbox, Btn::Start, &[Glyph::Start]);
    assert_eq!(pad, [Glyph::Face("Y")]);
    let same = bindings::legend_glyphs(GlyphSet::Xbox, Btn::Pages, &[Glyph::Bumper("LB"), Glyph::Bumper("RB")]);
    assert_eq!(same, [Glyph::Bumper("LB"), Glyph::Bumper("RB")]);
    assert_eq!(bindings::test_label(), "Test  F5");
}
