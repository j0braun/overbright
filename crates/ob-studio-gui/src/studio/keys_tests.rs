//! No two shortcuts meet: the shell's key table, every page's own keys ([`super::keymap::LOCAL`]) and the map
//! editor's table and tool keys, checked against each other for every workspace.

use super::bindings::{self, Overrides, editor_chords};
use super::keymap::{LOCAL, SHARED, SHELL_OVER_EDITOR};
use super::nav::{KEYS, Key, key_command};
use super::workspace::{Kind, Workspace};
use crate::editor::menu::{KEYS as EDITOR_KEYS, Tool};

fn text(k: Key) -> String {
    format!("{}{}{}{}", if k.ctrl { "Ctrl+" } else { "" }, if k.shift { "Shift+" } else { "" }, if k.alt { "Alt+" } else { "" }, k.key.name())
}

/// Every chord of the map editor: its key table and its tools' keys.
fn editor_all() -> Vec<(Key, String)> {
    let mut v: Vec<(Key, String)> = vec![];
    for b in EDITOR_KEYS {
        for c in editor_chords(b.keys) {
            v.push((c, b.what.to_string()));
        }
    }
    for t in Tool::ALL {
        v.push((Key { key: t.key(), ctrl: false, shift: false, alt: false }, format!("the {} tool", t.name())));
    }
    v
}

fn shell_chords() -> Vec<Key> {
    let mut v = vec![];
    for key in egui::Key::ALL {
        for bits in 0..8 {
            let k = Key { key: *key, ctrl: bits & 1 != 0, shift: bits & 2 != 0, alt: bits & 4 != 0 };
            if key_command(k).is_some() {
                v.push(k);
            }
        }
    }
    v
}

#[test]
fn the_editor_table_parses_into_chords() {
    let c = editor_chords("Ctrl+Z, Ctrl+Y (Ctrl+Shift+Z)");
    assert_eq!(c.len(), 3);
    assert!(c.iter().any(|k| k.key == egui::Key::Z && k.ctrl && k.shift));
    assert!(editor_chords("RMB + W A S D").is_empty());
    assert!(editor_all().len() > 25);
}

/// Within one workspace no page-local chord is twice in the table, and a workspace's rows never take a chord the
/// shell has (the shell reads it first: the page would never see it).
#[test]
fn no_two_local_keys_meet_and_none_is_the_shells() {
    let shell = shell_chords();
    assert!(shell.len() > 20, "the shell's chords were found");
    // The pop-out and shading keys are in the shell's table, so every page and the editor are checked against them.
    let has = |key: egui::Key, ctrl: bool, shift: bool| shell.iter().any(|k| k.key == key && k.ctrl == ctrl && k.shift == shift && !k.alt);
    assert!(has(egui::Key::F8, false, false) && has(egui::Key::P, true, true));
    for w in Workspace::ALL {
        let here: Vec<_> = LOCAL.iter().filter(|l| l.on.contains(&w)).collect();
        for (i, a) in here.iter().enumerate() {
            for b in &here[i + 1..] {
                assert!(a.key != b.key, "{w:?}: {} is both '{}' and '{}'", text(a.key), a.what, b.what);
            }
            assert!(!shell.contains(&a.key), "{w:?}: {} ('{}') is a key of the shell", text(a.key), a.what);
            assert!(!SHARED.contains(&a.key.key) || a.key.ctrl, "{w:?}: {} is a moving key every page shares", text(a.key));
        }
    }
    // The shell's key table words each chord once (the table Help lists).
    for (i, r) in KEYS.iter().enumerate() {
        assert!(!KEYS[i + 1..].iter().any(|o| o.keys == r.keys), "{} is on two commands", r.keys);
    }
}

/// A page's key that is also an editor key is declared (`over_editor`) on a tool workspace, and a declaration is not
/// stale: the editor really has the chord.
#[test]
fn a_page_key_that_is_an_editors_is_declared_and_a_declaration_is_true() {
    let editor = editor_all();
    for l in LOCAL {
        let hosts_editor = l.on.iter().any(|w| w.kind() == Kind::Tool);
        let clash = editor.iter().find(|(k, _)| *k == l.key);
        match (hosts_editor, clash, l.over_editor) {
            (true, Some((_, what)), false) => {
                panic!("{} ('{}') is also the editor's '{what}' on a tool workspace: declare it over_editor", text(l.key), l.what)
            }
            (_, None, true) => panic!("{} ('{}') says over_editor, but the editor has no such key", text(l.key), l.what),
            (false, Some(_), true) => panic!("{} ('{}') is over_editor on no tool workspace", text(l.key), l.what),
            _ => {}
        }
    }
}

/// The shell's chords that the editor reads too are the documented ones, no more and no fewer.
#[test]
fn the_shell_and_the_editor_share_only_the_documented_chords() {
    let editor = editor_all();
    let mut meet: Vec<Key> = shell_chords().into_iter().filter(|k| editor.iter().any(|(e, _)| e == k)).collect();
    meet.sort_by_key(|k| text(*k));
    let mut known: Vec<Key> = SHELL_OVER_EDITOR.iter().map(|(k, _)| *k).collect();
    known.sort_by_key(|k| text(*k));
    assert_eq!(
        meet.iter().map(|k| text(*k)).collect::<Vec<_>>(),
        known.iter().map(|k| text(*k)).collect::<Vec<_>>(),
        "the shell and the map editor read the same chords: document each in keymap::SHELL_OVER_EDITOR"
    );
}

/// The keys the page-local rows of `shell.rs` take are all in the table: a scan of the key handler for the keys
/// of every page that is not the shared moving keys or the text-editing set.
#[test]
fn every_key_the_shell_takes_for_a_page_is_in_the_table() {
    let src = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/studio/shell.rs")).unwrap();
    let from = src.find("raw.events.retain(|e| match e {").expect("the key handler");
    let to = from + src[from..].find("\n        });").expect("its end");
    let block = &src[from..to];
    // Text editing and the plain movement keys are not page keys.
    let editing = ["A", "C", "V", "X", "Z", "Y"];
    let moving = ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Enter", "Tab", "Escape", "Home", "End"];
    let mut found = std::collections::BTreeSet::new();
    let mut rest = block;
    while let Some(i) = rest.find("egui::Key::") {
        rest = &rest[i + "egui::Key::".len()..];
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
        found.insert(name);
    }
    let table: std::collections::BTreeSet<String> = LOCAL.iter().map(|l| l.key.key.name().to_string()).collect();
    for name in found {
        if moving.contains(&name.as_str()) || (editing.contains(&name.as_str()) && !table.contains(&name)) {
            continue;
        }
        assert!(table.contains(&name), "the shell takes the key {name} for a page: add it to keymap::LOCAL");
    }
}

/// The defaults meet nowhere: no command's key or pad button is another's, apart from the documented shell-over-editor
/// chords.
#[test]
fn the_defaults_are_clash_free() {
    let o = Overrides::default();
    for e in bindings::entries().iter().filter(|e| e.key_free) {
        if let Some(c) = e.key {
            assert!(o.key_clashes(&e.id, c).is_empty(), "{}: {} meets {:?}", e.id, text(c), o.key_clashes(&e.id, c));
        }
        if let Some(p) = e.pad {
            assert!(o.pad_clashes(&e.id, p).is_empty(), "{}: {p:?} meets {:?}", e.id, o.pad_clashes(&e.id, p));
        }
    }
}

/// The shell reads the keys through the table and the table has every default of the old fixed one.
#[test]
fn the_shell_reads_the_keys_through_the_table() {
    use super::nav::{Command, Pad, key_command, pad_command};
    let k = |key, ctrl, shift, alt| key_command(Key { key, ctrl, shift, alt });
    assert_eq!(k(egui::Key::F5, false, false, false), Some(Command::Test));
    assert_eq!(k(egui::Key::K, true, false, false), Some(Command::Find));
    assert_eq!(k(egui::Key::F6, false, true, false), Some(Command::PrevArea));
    assert_eq!(k(egui::Key::Num2, true, false, false), Some(Command::Workspace(Workspace::World)));
    assert_eq!(k(egui::Key::Comma, true, false, false), Some(Command::Workspace(Workspace::Settings)));
    assert_eq!(k(egui::Key::Enter, false, false, false), Some(Command::Select));
    assert_eq!(pad_command(Pad::RB), Some(Command::NextWorkspace));
    assert_eq!(pad_command(Pad::Y), Some(Command::Find));
    assert_eq!(pad_command(Pad::X), Some(Command::Menu));
}

#[test]
fn a_rebound_key_is_read_and_the_old_one_is_not() {
    use super::nav::{Command, key_command};
    let mut o = Overrides::default();
    let new = Key { key: egui::Key::F9, ctrl: false, shift: false, alt: false };
    assert!(o.key_clashes("test", new).is_empty());
    o.set_key("test", Some(new));
    bindings::set(o);
    assert_eq!(key_command(new), Some(Command::Test));
    assert_eq!(key_command(Key { key: egui::Key::F5, ctrl: false, shift: false, alt: false }), None);
    assert_eq!(bindings::label("test"), "F9");
    bindings::set(Overrides::default());
    assert_eq!(bindings::label("test"), "F5");
}

#[test]
fn clashes_are_found_in_scope_and_fixed_roles_cannot_be_taken() {
    let o = Overrides::default();
    let ctrl_k = Key { key: egui::Key::K, ctrl: true, shift: false, alt: false };
    let c = o.key_clashes("test", ctrl_k);
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].id, "find");
    assert!(!c[0].fixed);
    // Enter is a role the keys keep; a map editor key (Q, the select tool) is fixed too.
    let enter = Key { key: egui::Key::Enter, ctrl: false, shift: false, alt: false };
    assert!(o.key_clashes("runs.rename", enter).iter().all(|c| c.fixed));
    assert!(!o.key_clashes("runs.rename", enter).is_empty());
    // The same chord on two pages that never show together is no clash: Data's Ctrl+E and the Browser's.
    let ctrl_e = Key { key: egui::Key::E, ctrl: true, shift: false, alt: false };
    assert!(o.key_clashes("looks.blank", ctrl_e).is_empty());
    assert!(!o.key_clashes("data.import", ctrl_e).is_empty());
    // A pad button another command has, and one that keeps its role.
    assert_eq!(o.pad_clashes("test", super::nav::Pad::Y)[0].id, "find");
    assert!(o.pad_clashes("test", super::nav::Pad::A)[0].fixed);
    // Typing keys need Ctrl or Alt for the shell's commands.
    assert!(!bindings::key_allowed("find", Key { key: egui::Key::Q, ctrl: false, shift: false, alt: false }));
    assert!(bindings::key_allowed("find", Key { key: egui::Key::F9, ctrl: false, shift: false, alt: false }));
}

#[test]
fn the_changes_round_trip_through_the_settings_file() {
    let mut o = Overrides::default();
    o.set_key("find", Some(Key { key: egui::Key::F, ctrl: true, shift: true, alt: false }));
    o.set_key("undo", None);
    o.set_key("runs.rename", Some(Key { key: egui::Key::F3, ctrl: false, shift: false, alt: false }));
    o.set_pad("find", None);
    o.set_pad("test", Some(super::nav::Pad::Y));
    let text = o.to_text();
    assert_eq!(Overrides::from_text(&text), o);
    // Setting a command back to its default is no change; garbage and unknown ids are dropped.
    let mut p = o.clone();
    p.set_key("find", Some(Key { key: egui::Key::K, ctrl: true, shift: false, alt: false }));
    assert!(!p.keys.contains_key("find"));
    assert_eq!(Overrides::from_text("[keys]\nnope = \"Ctrl+K\"\nfind = \"Ctrl+Banana\"\n"), Overrides::default());
    assert_eq!(Overrides::from_text("[[[["), Overrides::default());
    // A hand-edited file that makes two commands meet keeps the first.
    let both = Overrides::from_text("[keys]\nfind = \"F9\"\ntest = \"F9\"\n");
    assert_eq!(both.keys.len(), 1);
}

#[test]
fn the_key_table_shows_the_keys_as_set() {
    let mut o = Overrides::default();
    let row = KEYS.iter().find(|r| r.command == super::nav::Command::Find).unwrap();
    assert_eq!(row.keys_now(), "Ctrl+K");
    o.set_key("find", Some(Key { key: egui::Key::F, ctrl: true, shift: true, alt: false }));
    bindings::set(o);
    assert_eq!(row.keys_now(), "Ctrl+Shift+F");
    bindings::set(Overrides::default());
}
