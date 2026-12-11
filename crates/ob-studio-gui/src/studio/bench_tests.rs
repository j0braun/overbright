//! The Bench workspace: its rows and keys, every view at the window sizes, the launch playing at any frame rate, and
//! the Dyno it hosts (held to the game's range unless the mod opted in). Cars are made in the test; no game files.

use std::sync::Arc;

use ob_asset_format::records as rec;

use super::{Page, Source, TURN_STEP, VIEWS, View};
use crate::studio::data::Ask;
use crate::studio::shot::raw_input;

fn set(r: &mut [u8], key: &str, v: f64) {
    rec::write(rec::field(rec::CAR, key).unwrap(), r, v);
}

fn record(name: &str, k: f64, mass: f64) -> Vec<u8> {
    let mut r = vec![0u8; rec::CAR_SIZE];
    r[..name.len()].copy_from_slice(name.as_bytes());
    set(&mut r, "mass", mass);
    set(&mut r, "aero.drag", 0.0004);
    set(&mut r, "engine.idle_rpm", 900.0);
    set(&mut r, "engine.redline_rpm", 7000.0);
    set(&mut r, "engine.max_rpm", 7600.0);
    for i in 0..9 {
        set(&mut r, &format!("engine.torque.{i}"), (0.18 + 0.02 * i as f64) * k);
    }
    set(&mut r, "gearbox.gears", 5.0);
    for g in 1..=5 {
        set(&mut r, &format!("gearbox.ratio.{g}"), 4.0 - 0.6 * g as f64);
    }
    set(&mut r, "gearbox.final_drive_rear", 3.5);
    set(&mut r, "gearbox.final_drive_front", 3.5);
    set(&mut r, "gearbox.rear_split", 1.0);
    for (i, w) in ["fl", "fr", "rr", "rl"].iter().enumerate() {
        set(&mut r, &format!("wheel.{w}.radius"), 0.32);
        set(&mut r, &format!("wheel.{w}.width"), 0.2);
        set(&mut r, &format!("wheel.{w}.x"), if i < 2 { 1.3 } else { -1.3 });
        set(&mut r, &format!("wheel.{w}.y"), if i == 0 || i == 3 { 0.75 } else { -0.75 });
        set(&mut r, &format!("wheel.{w}.z"), 0.3);
    }
    set(&mut r, "size.length", 4.3);
    set(&mut r, "size.width", 1.8);
    set(&mut r, "size.height", 1.3);
    r
}

fn records() -> Arc<Vec<Vec<u8>>> {
    Arc::new(vec![record("ALPHA", 1.0, 1.3), record("BRAVO", 1.4, 1.1), record("CHARLIE", 1.2, 1.5)])
}

const OVERLAY: &str = "";

fn draw_at(p: &mut Page, ctx: &egui::Context, size: (u32, u32), inner: egui::Rect, time: f64, text: Option<&str>) {
    let mut raw = raw_input(size, 1.0, 1, vec![]);
    raw.time = Some(time);
    let mut out = ctx.run_ui(raw, |ui| {
        p.draw(ui, inner, true, Source { originals: Some(records()), text, has_mod: true });
    });
    out.textures_delta.clear();
}

fn page() -> (Page, egui::Context) {
    let ctx = egui::Context::default();
    crate::editor::theme::apply(&ctx);
    let mut p = Page::new();
    p.spin = false;
    (p, ctx)
}

#[test]
fn without_the_game_it_says_so() {
    let (mut p, ctx) = page();
    let inner = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(800.0, 400.0));
    let mut out = ctx.run_ui(raw_input((1280, 800), 1.0, 1, vec![]), |ui| {
        assert!(p.draw(ui, inner, false, Source { originals: None, text: None, has_mod: false }).is_none());
    });
    out.textures_delta.clear();
    assert!(p.last.rows.is_empty() && p.last.main.is_none());
}

#[test]
fn keys_change_the_view_the_car_and_the_rows_round_the_ends() {
    let (mut p, ctx) = page();
    let inner = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(800.0, 400.0));
    draw_at(&mut p, &ctx, (1280, 800), inner, 0.0, None);
    assert_eq!((p.view, p.car.as_deref()), (View::Turntable, Some("ALPHA")));
    // The view row: ← → walk the four views, round the ends.
    for want in [View::Launch, View::Dyno, View::Compare, View::Turntable] {
        assert!(p.horizontal(1, false).is_none());
        assert_eq!(p.view, want);
    }
    p.horizontal(-1, false);
    assert_eq!(p.view, View::Compare);
    p.horizontal(1, false);
    // The car row.
    assert!(p.step_focus(1));
    p.horizontal(1, false);
    assert_eq!(p.car.as_deref(), Some("BRAVO"));
    p.horizontal(-1, false);
    p.horizontal(-1, false);
    assert_eq!(p.car.as_deref(), Some("CHARLIE"), "round the first car");
    // The turntable row: ← → turn the car by a step and hold it, Enter turns or holds it.
    assert!(p.step_focus(1));
    let a0 = p.angle;
    p.horizontal(1, false);
    assert!((p.angle - a0 - TURN_STEP).abs() < 1e-6 && !p.spin);
    p.activate();
    assert!(p.spin);
    // The compare row: its own original, then every car.
    p.view = View::Compare;
    draw_at(&mut p, &ctx, (1280, 800), inner, 0.1, None);
    p.horizontal(1, false);
    assert_eq!(p.other.as_deref(), Some("ALPHA"));
    p.horizontal(-1, false);
    assert_eq!(p.other, None);
    p.horizontal(-1, false);
    assert_eq!(p.other.as_deref(), Some("CHARLIE"));
    // The table's rows are rows of the focus too, down to the last.
    let n = p.lines();
    assert!(n > 10);
    p.focus_row(n + 5);
    assert_eq!(p.focus, n - 1);
    assert!(!p.step_focus(1));
}

#[test]
fn every_view_fits_at_the_window_sizes() {
    for (size, inner) in [
        ((960, 600), egui::Rect::from_min_size(egui::pos2(76.0, 150.0), egui::vec2(840.0, 300.0))),
        ((1280, 800), egui::Rect::from_min_size(egui::pos2(76.0, 160.0), egui::vec2(1160.0, 500.0))),
        ((1920, 1080), egui::Rect::from_min_size(egui::pos2(76.0, 160.0), egui::vec2(1800.0, 780.0))),
        ((3840, 1080), egui::Rect::from_min_size(egui::pos2(76.0, 160.0), egui::vec2(3700.0, 780.0))),
    ] {
        for v in VIEWS {
            let (mut p, ctx) = page();
            p.view = v;
            for t in 0..3 {
                draw_at(&mut p, &ctx, size, inner, f64::from(t) / 60.0, None);
            }
            for r in p
                .last
                .rows
                .iter()
                .chain(&p.last.main)
                .chain(&p.last.chart)
                .chain(&p.last.hulls)
                .chain(&p.last.table)
                .chain(&p.last.strip)
            {
                assert!(inner.expand(1.0).contains_rect(*r), "{v:?} at {size:?}: {r:?} outside {inner:?}");
            }
            let heads = match v {
                View::Turntable => 5,
                View::Compare => 4,
                _ => 3,
            };
            assert_eq!(p.last.rows.len(), heads, "{v:?}");
            assert_eq!(p.wants.len(), p.wanted_slots(), "{v:?}: the pictures the view asks the stage for");
            match v {
                View::Turntable => assert_eq!(p.last.hulls.len(), 1),
                View::Launch => assert!(p.last.chart.is_some() && p.last.table.len() == 5),
                View::Compare => assert!(p.last.hulls.len() == 2 && p.last.strip.is_some() && !p.last.table.is_empty()),
                View::Dyno => {}
            }
        }
    }
}

/// The launch plays at the pace of the window's time: the step shown after the same time is the same at 30, 60, 120
/// and 200 frames a second, with irregular frames and with stalls; the figures it ends on are the same.
#[test]
fn the_launch_shows_the_same_step_at_any_frame_rate_and_ends_on_the_same_figures() {
    let inner = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(800.0, 400.0));
    let play = |frame_times: &dyn Fn(usize) -> f64, total: f64| {
        let (mut p, ctx) = page();
        p.view = View::Launch;
        draw_at(&mut p, &ctx, (1280, 800), inner, 0.0, None);
        p.run();
        let (mut t, mut i) = (0.0, 0);
        while t + 1e-9 < total {
            t = (t + frame_times(i)).min(total);
            draw_at(&mut p, &ctx, (1280, 800), inner, t, None);
            i += 1;
        }
        (p.steps_shown(), p.last.chart.is_some())
    };
    // Whole 1/60 s steps of the launch's own time (the window's time times three) after 0.5 s and 2 s.
    for total in [0.5, 2.0] {
        let want = play(&|_| 1.0 / 60.0, total).0;
        for ft in [
            Box::new(|_: usize| 1.0 / 30.0) as Box<dyn Fn(usize) -> f64>,
            Box::new(|_| 1.0 / 120.0),
            Box::new(|_| 1.0 / 200.0),
            Box::new(|i| [0.003, 0.017, 0.005, 0.031, 0.008][i % 5]),
            Box::new(|i| if i % 7 == 6 { 0.6 } else { 0.004 }),
        ] {
            assert_eq!(play(&*ft, total).0, want, "{total} s");
        }
        assert!(want.unwrap() > 0);
    }
    // After a run to the end every schedule shows all of the launch.
    for ft in [
        Box::new(|_: usize| 1.0 / 30.0) as Box<dyn Fn(usize) -> f64>,
        Box::new(|i| if i % 3 == 0 { 2.0 } else { 0.01 }),
    ] {
        let (mut p, ctx) = page();
        p.view = View::Launch;
        draw_at(&mut p, &ctx, (1280, 800), inner, 0.0, None);
        p.run();
        let (mut t, mut i) = (0.0, 0);
        while p.running() || i == 0 {
            t += ft(i);
            draw_at(&mut p, &ctx, (1280, 800), inner, t, None);
            i += 1;
            assert!(i < 100_000);
        }
        assert!(!p.running());
    }
}

#[test]
fn the_dyno_inside_the_bench_edits_as_the_data_pages_does_and_holds_the_games_range() {
    let (mut p, ctx) = page();
    let inner = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(900.0, 500.0));
    p.view = View::Dyno;
    for t in 0..3 {
        draw_at(&mut p, &ctx, (1280, 800), inner, f64::from(t) / 60.0, Some(OVERLAY));
    }
    assert!(p.dyno.sheet.is_some(), "the dyno has the car");
    // Enter on "Edit the values" goes inside; ↑ makes one step of the focused value, as an edit of the car.
    p.focus = 2;
    assert!(p.activate().is_none() && p.inside);
    match p.vertical(-1, false) {
        Some(Ask::Dyno { edits, label }) => {
            assert_eq!(edits.len(), 1);
            assert!(label.starts_with("ALPHA"), "{label}");
        }
        other => panic!("{other:?}"),
    }
    // A typed value outside the range of the game's own cars is refused with the reason.
    assert!(p.activate().is_none() && p.typing());
    p.editing = Some("99999".into());
    assert!(p.activate().is_none() && p.typing(), "a refusal keeps the text");
    assert!(p.note.as_deref().is_some_and(|n| n.contains("Beyond the original's limits")), "{:?}", p.note);
    // Esc: stop typing, then leave the values.
    assert!(p.back() && !p.typing() && p.inside);
    assert!(p.back() && !p.inside && !p.back());
    // With the mod's opt-in the same value is taken.
    let opted = "schema = \"ob.record-overlay/1.0\"\nkind = \"car\"\nbeyond_limits = true\n";
    for t in 0..3 {
        draw_at(&mut p, &ctx, (1280, 800), inner, 1.0 + f64::from(t) / 60.0, Some(opted));
    }
    assert!(p.dyno.sheet.as_ref().is_some_and(|s| s.beyond), "the opt-in reached the hosted dyno");
}

#[test]
fn the_turntable_asks_for_the_real_car_and_the_mouse_and_rows_orbit_and_zoom_it() {
    let (mut p, ctx) = page();
    let inner = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(800.0, 400.0));
    draw_at(&mut p, &ctx, (1280, 800), inner, 0.0, None);
    assert_eq!(p.wants.len(), 1);
    assert_eq!(p.wants[0].model, "ALPHA");
    let d0 = p.wants[0].camera.position.length();
    // The zoom row: ← → zoom, Enter takes it back to 100 percent; it stays inside its limits.
    p.focus = 3;
    for _ in 0..20 {
        p.horizontal(1, false);
    }
    assert_eq!(p.zoom, super::MAX_ZOOM);
    p.activate();
    assert_eq!(p.zoom, 1.0);
    p.horizontal(1, false);
    draw_at(&mut p, &ctx, (1280, 800), inner, 0.1, None);
    assert!(p.wants[0].camera.position.length() < d0, "zoomed in: the camera is nearer");
    // Dimensions: a row (and in Compare too).
    p.focus = 4;
    assert!(!p.dims);
    p.activate();
    assert!(p.dims);
    // In Compare each side asks for its own picture; B is the mod's car and A its original.
    p.view = View::Compare;
    draw_at(&mut p, &ctx, (1280, 800), inner, 0.2, None);
    assert_eq!(p.wants.iter().map(|w| w.slot).collect::<Vec<_>>(), vec![0, 1]);
}
