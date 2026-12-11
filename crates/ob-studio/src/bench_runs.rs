//! Two recorded runs side by side (docs/modding/studio.md, "Bench", Run compare): the lap and sector times, the speed
//! and the line each run drove, and what changed in play between them. No window: the Bench page and the command
//! line's `bench runs` command read these functions.
//!
//! Everything is read from the runs' records by tick and race time, never by how often anything was drawn or
//! replayed, so a run compares the same whatever rate it was replayed at. [`proof`] shows it: both runs are replayed by
//! the game at 30, 60, 120 and 200 frames a second and each pair compares to exactly what the recorded pair does.

use std::path::Path;

use glam::Vec2;

use crate::bench::{Better, Row};
use crate::runs::format::{CarKind, EventKind};
use crate::runs::record::Recording;
use crate::runs::replay::{self, RATES};
use crate::runs::telemetry::{self, Parting};

/// Metres per second in miles per hour.
const MPH: f32 = 2.236_936;

/// One car of one run, as the page shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    /// The car the figures are of (the player's slot, else the first racer).
    pub car: u32,
    /// The last tick the run holds.
    pub ticks: u64,
    /// The finish time (none: the car did not finish).
    pub time: Option<f32>,
    /// Each lap's time, in order.
    pub laps: Vec<f32>,
    /// Time from the start to each checkpoint and the finish, in order.
    pub splits: Vec<f32>,
    pub top_mph: f32,
    pub avg_mph: f32,
    pub distance_m: f32,
    pub crashes: usize,
    /// Speed over race time (mph).
    pub speed: Vec<(f32, f32)>,
    /// Where the car was at each frame after the green light (x, y in metres).
    pub line: Vec<Vec2>,
}

impl Figures {
    pub fn best_lap(&self) -> Option<f32> {
        self.laps.iter().copied().reduce(f32::min)
    }

    /// The sector times: the time between one split and the next.
    pub fn sectors(&self) -> Vec<f32> {
        let mut prev = 0.0;
        self.splits
            .iter()
            .map(|t| {
                let s = t - prev;
                prev = *t;
                s
            })
            .collect()
    }
}

/// The car a run is looked at through: its player's slot, else its first racer.
pub fn subject(rec: &Recording) -> Option<u32> {
    let mut cars: Vec<_> = rec.cars.values().collect();
    cars.sort_by_key(|c| c.id);
    cars.iter().find(|c| c.kind == CarKind::Player).or_else(|| cars.iter().find(|c| c.kind.races())).map(|c| c.id)
}

/// The figures of `car` in `rec`.
pub fn figures(rec: &Recording, car: u32) -> Figures {
    let mut f = Figures { car, ticks: rec.frames.last().map_or(0, |f| f.tick), ..Default::default() };
    let events = || rec.events.iter().filter(move |e| e.car == car);
    f.laps = events().filter(|e| e.kind == EventKind::Lap).map(|e| e.value).collect();
    f.time = events().find(|e| e.kind == EventKind::Finish).map(|e| e.value);
    f.splits = events().filter(|e| matches!(e.kind, EventKind::Checkpoint | EventKind::Finish)).map(|e| e.time).collect();
    f.crashes = events().filter(|e| e.kind == EventKind::Crash).count();
    let mut last: Option<Vec2> = None;
    for fr in rec.frames.iter().filter(|fr| fr.time >= 0.0) {
        let Some(c) = fr.cars.iter().find(|c| c.id == car) else { continue };
        let p = c.position.truncate();
        if let Some(l) = last {
            f.distance_m += l.distance(p);
        }
        last = Some(p);
        f.speed.push((fr.time, c.speed * MPH));
        f.top_mph = f.top_mph.max(c.speed * MPH);
        f.line.push(p);
    }
    if let (Some(a), Some(b)) = (f.speed.first(), f.speed.last()) {
        let span = b.0 - a.0;
        f.avg_mph = if span > 0.0 { f.distance_m / span * MPH } else { 0.0 };
    }
    f
}

/// One sector (or lap) of the two runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    /// 1-based.
    pub n: usize,
    pub a: f32,
    pub b: f32,
}

impl Split {
    /// The row it is read as: B read against A, a lower time better.
    pub fn row(&self) -> Row {
        Row { id: "sector", a: f64::from(self.a), b: f64::from(self.b), better: Better::Lower, decimals: 2 }
    }
}

/// Two runs compared: B read against A.
#[derive(Clone, Debug, PartialEq)]
pub struct Compare {
    pub a: Figures,
    pub b: Figures,
    /// The rows of numbers, in the order the page shows them.
    pub rows: Vec<Row>,
    /// The sectors both runs have, and the laps.
    pub sectors: Vec<Split>,
    pub laps: Vec<Split>,
    /// Where B parts from A: the first state hash that differs, and when.
    pub parting: Parting,
    /// How far B's line runs from A's: the most and the mean distance (m) from a point of B to A's line.
    pub apart_max: f32,
    pub apart_mean: f32,
}

/// The distance from `p` to the polyline `line` (0 for no line).
fn to_line(line: &[Vec2], p: Vec2) -> f32 {
    match line {
        [] => 0.0,
        [one] => one.distance(p),
        _ => line
            .windows(2)
            .map(|w| {
                let d = w[1] - w[0];
                let l2 = d.length_squared();
                let t = if l2 > 0.0 { ((p - w[0]).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
                (w[0] + d * t).distance(p)
            })
            .fold(f32::MAX, f32::min),
    }
}

/// How far `b`'s line runs from `a`'s: the most and the mean.
pub fn line_apart(a: &[Vec2], b: &[Vec2]) -> (f32, f32) {
    if a.is_empty() || b.is_empty() {
        return (0.0, 0.0);
    }
    let d: Vec<f32> = b.iter().map(|p| to_line(a, *p)).collect();
    (d.iter().copied().fold(0.0, f32::max), d.iter().sum::<f32>() / d.len() as f32)
}

/// The rows of two runs' figures: only the figures both have.
pub fn rows(a: &Figures, b: &Figures, apart: (f32, f32)) -> Vec<Row> {
    let r = |id, a: f64, b: f64, better, decimals| Row { id, a, b, better, decimals };
    let mut v = Vec::new();
    if let (Some(x), Some(y)) = (a.time, b.time) {
        v.push(r("run_time", x.into(), y.into(), Better::Lower, 2));
    }
    if let (Some(x), Some(y)) = (a.best_lap(), b.best_lap()) {
        v.push(r("best_lap", x.into(), y.into(), Better::Lower, 2));
    }
    v.push(r("run_top_mph", a.top_mph.into(), b.top_mph.into(), Better::Higher, 1));
    v.push(r("avg_mph", a.avg_mph.into(), b.avg_mph.into(), Better::Higher, 1));
    v.push(r("distance_m", a.distance_m.into(), b.distance_m.into(), Better::Neither, 0));
    v.push(r("crashes", a.crashes as f64, b.crashes as f64, Better::Lower, 0));
    v.push(r("apart_max", 0.0, apart.0.into(), Better::Neither, 1));
    v.push(r("apart_mean", 0.0, apart.1.into(), Better::Neither, 1));
    v
}

/// Compares two recordings (None: either has no car to look at).
pub fn compare(a: &Recording, b: &Recording) -> Option<Compare> {
    let (ca, cb) = (subject(a)?, subject(b)?);
    let (fa, fb) = (figures(a, ca), figures(b, cb));
    let (apart_max, apart_mean) = line_apart(&fa.line, &fb.line);
    let pairs = |x: Vec<f32>, y: Vec<f32>| -> Vec<Split> {
        x.iter().zip(&y).enumerate().map(|(i, (a, b))| Split { n: i + 1, a: *a, b: *b }).collect()
    };
    let sectors = pairs(fa.sectors(), fb.sectors());
    let laps = pairs(fa.laps.clone(), fb.laps.clone());
    Some(Compare {
        rows: rows(&fa, &fb, (apart_max, apart_mean)),
        sectors,
        laps,
        parting: telemetry::parting(a, b, ca),
        apart_max,
        apart_mean,
        a: fa,
        b: fb,
    })
}

impl Compare {
    /// The rows a driver feels, as the strip lists them: the ones that differ to their shown precision.
    pub fn changed(&self) -> Vec<Row> {
        const FELT: [&str; 6] = ["run_time", "best_lap", "run_top_mph", "avg_mph", "crashes", "apart_max"];
        FELT.iter()
            .filter_map(|id| self.rows.iter().find(|r| r.id == *id))
            .filter(|r| r.tone() != crate::bench::Tone::Same || (r.id == "apart_max" && r.b >= 0.05))
            .cloned()
            .collect()
    }

    /// The sectors that differ to the hundredth of a second.
    pub fn sectors_changed(&self) -> Vec<Split> {
        self.sectors.iter().filter(|s| s.row().tone() != crate::bench::Tone::Same).copied().collect()
    }
}

/// What the cross-rate proof found.
#[derive(Clone, Debug, PartialEq)]
pub enum Proof {
    /// Each rate's replays compare to exactly what the recorded runs do.
    Identical { rates: Vec<u32> },
    /// The replays at `fps` compare otherwise: what differs, in words.
    Differs { fps: u32, what: String },
    /// The proof could not be made (no game, a run that cannot be replayed).
    Cannot(String),
}

impl Proof {
    pub fn identical(&self) -> bool {
        matches!(self, Proof::Identical { .. })
    }
}

/// What differs between the comparison of the recorded runs and one made of their replays, in words.
fn what_differs(base: &Compare, got: Option<&Compare>) -> Option<String> {
    let Some(got) = got else { return Some("a replay has no car to look at".into()) };
    if got == base {
        return None;
    }
    if let Some(r) = base.rows.iter().zip(&got.rows).find(|(x, y)| x != y) {
        return Some(format!("{} is {} (recorded {})", r.0.id, r.1.b, r.0.b));
    }
    if base.rows.len() != got.rows.len() {
        return Some("the rows differ".into());
    }
    if base.sectors != got.sectors || base.laps != got.laps {
        return Some("a sector or lap time differs".into());
    }
    if base.parting != got.parting {
        return Some("the runs part elsewhere".into());
    }
    Some("the traces differ".into())
}

/// The proof from the replays: `replays` holds, per rate, A's and B's replay. Each pair must compare exactly as the
/// recorded pair `base` does.
pub fn proof_of(base: &Compare, replays: &[(u32, Recording, Recording)]) -> Proof {
    for (fps, a, b) in replays {
        if let Some(what) = what_differs(base, compare(a, b).as_ref()) {
            return Proof::Differs { fps: *fps, what };
        }
    }
    Proof::Identical { rates: replays.iter().map(|r| r.0).collect() }
}

/// The whole proof of the run files `a` and `b` with the game `exe` (its files at `root`) on the mod file `map_file`:
/// both replayed at each rate of [`RATES`] into `work` (`progress` hears each rate as it starts; `cancel` is looked at
/// between replays), then [`proof_of`]. The replays' files are removed after.
pub fn proof(
    exe: &Path,
    root: &Path,
    map_file: &Path,
    a: &Path,
    b: &Path,
    work: &Path,
    cancel: &std::sync::atomic::AtomicBool,
    mut progress: impl FnMut(u32),
) -> Proof {
    let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
    let (ta, tb) = match (read(a), read(b)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(e), _) | (_, Err(e)) => return Proof::Cannot(e),
    };
    let (ra, rb) = (Recording::read(&ta), Recording::read(&tb));
    let Some(base) = compare(&ra, &rb) else { return Proof::Cannot("a run has no car to look at".into()) };
    let mut replays = Vec::new();
    for fps in RATES {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Proof::Cannot("stopped".into());
        }
        progress(fps);
        let mut pair = Vec::new();
        for (path, text) in [(a, &ta), (b, &tb)] {
            match replay::replay_once(exe, root, map_file, text, path, fps, work) {
                Ok(r) => pair.push(r),
                Err(e) => return Proof::Cannot(e),
            }
        }
        let rb = pair.pop().unwrap_or_default();
        let ra = pair.pop().unwrap_or_default();
        replays.push((fps, ra, rb));
    }
    proof_of(&base, &replays)
}

#[cfg(test)]
#[path = "bench_runs_tests.rs"]
pub(crate) mod tests;
