//! `bench launch` and `bench compare`: the Bench page's launch test and its two-car numbers ([`crate::bench`]).

use serde_json::{Value, json};

use super::{Done, Env, Mod, OK, USAGE, args, fail, open_read};
use crate::bench::{self, Better, Car, Tone, Version};

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The car `name` as `version`, or the usage error that names the cars the game has.
fn find(
    originals: &[Vec<u8>],
    mine: &ob_asset_format::records::File,
    name: &str,
    version: Version,
    flag: &str,
) -> Result<Car, Done> {
    bench::car(originals, mine, name, version).ok_or_else(|| {
        let mut d = fail(USAGE, format!("--{flag}: no car `{name}` (see `data show --kind car`)"));
        d.doc["error"]["reason"] = json!("bad_row");
        d
    })
}

fn inputs(line: &args::Line, env: &Env, m: &Mod) -> Result<(ob_asset_format::records::File, Vec<Vec<u8>>), Done> {
    let (h, _) = open_read(m)?;
    super::data::record_inputs(line, env, &h, crate::records::CAR)
}

fn text_arg(line: &args::Line, key: &str) -> String {
    line.args.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn mph(v: f64) -> String {
    format!("{v:.0}")
}

pub(super) fn launch(line: &args::Line, env: &Env, m: &Mod) -> Done {
    match try_launch(line, env, m) {
        Ok(d) | Err(d) => d,
    }
}

fn try_launch(line: &args::Line, env: &Env, m: &Mod) -> Result<Done, Done> {
    let (mine, originals) = inputs(line, env, m)?;
    let name = text_arg(line, "car");
    let version = if text_arg(line, "version") == "original" { Version::Original } else { Version::Mod };
    let c = find(&originals, &mine, &name, version, "car")?;
    let l = bench::launch(&c);
    let f = bench::figures(&c);
    let shifts: Vec<Value> =
        l.shifts().iter().map(|(g, t, v)| json!({ "gear": g, "seconds": round(*t), "mph": round(*v) })).collect();
    let mut text = vec![format!(
        "{} ({}): 0-60 mph {:.2} s, 0-100 mph {:.2} s, quarter mile {:.2} s at {} mph, top speed {} mph, {:.0} hp",
        c.name,
        if version == Version::Mod { "the mod's" } else { "the original's" },
        f.zero_60,
        f.zero_100,
        f.quarter,
        mph(f.quarter_mph),
        mph(f.top_mph),
        f.peak_hp
    )];
    for (g, t, v) in l.shifts() {
        text.push(format!("shift out of gear {g} at {t:.2} s, {} mph", mph(v)));
    }
    if !c.held.is_empty() {
        text.push(format!("held at the game's own range (Beyond the original's limits is off): {}", c.held.join(", ")));
    }
    Ok(Done {
        code: OK,
        text,
        doc: json!({
            "car": c.name, "version": if version == Version::Mod { "mod" } else { "original" },
            "zero_60": round(f.zero_60), "zero_100": round(f.zero_100),
            "quarter": round(f.quarter), "quarter_mph": round(f.quarter_mph),
            "top_mph": round(f.top_mph), "peak_hp": round(f.peak_hp), "class": f.class,
            "steps": l.samples.len(), "shifts": shifts, "held": c.held,
        }),
    })
}

pub(super) fn compare(line: &args::Line, env: &Env, m: &Mod) -> Done {
    match try_compare(line, env, m) {
        Ok(d) | Err(d) => d,
    }
}

fn try_compare(line: &args::Line, env: &Env, m: &Mod) -> Result<Done, Done> {
    let (mine, originals) = inputs(line, env, m)?;
    let name = text_arg(line, "car");
    let with = text_arg(line, "with");
    // Without `--with` A is the car as the original has it and B the same car as the mod has it (what the mod
    // changed). With it A is the car as the mod has it and B the other one. A row's tone reads B against A.
    let (a, b) = if with.is_empty() || with == "original" {
        (
            find(&originals, &mine, &name, Version::Original, "car")?,
            find(&originals, &mine, &name, Version::Mod, "car")?,
        )
    } else {
        (find(&originals, &mine, &name, Version::Mod, "car")?, find(&originals, &mine, &with, Version::Mod, "with")?)
    };
    let (fa, fb) = (bench::figures(&a), bench::figures(&b));
    let rows = bench::rows(&fa, &fb);
    let changed = bench::what_changed(&rows);
    let other = bench::other_changes(&a, &b);
    let word = |r: &bench::Row| match r.tone() {
        Tone::Better => "better",
        Tone::Worse => "worse",
        Tone::Same => "same",
    };
    let side = |c: &Car| if c.version == Version::Mod { "the mod's" } else { "the original's" };
    let mut text = vec![format!("A: {} ({}), B: {} ({})", a.name, side(&a), b.name, side(&b))];
    for r in &rows {
        text.push(format!(
            "{}: {:.*} | {:.*} | {:+.*} ({})",
            r.id,
            r.decimals,
            r.a,
            r.decimals,
            r.b,
            r.decimals,
            r.delta(),
            word(r)
        ));
    }
    for (g, n) in &other {
        text.push(format!("{n} other {g} values differ"));
    }
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "row": r.id, "a": round(r.a), "b": round(r.b), "delta": round(r.delta()), "tone": word(r),
                "better": match r.better { Better::Higher => "higher", Better::Lower => "lower", Better::Neither => "neither" },
            })
        })
        .collect();
    Ok(Done {
        code: OK,
        text,
        doc: json!({
            "a": a.name, "b": b.name, "rows": list,
            "changed_in_play": changed.iter().map(|r| r.id).collect::<Vec<_>>(),
            "other_changes": other.iter().map(|(g, n)| json!({ "group": g, "count": n })).collect::<Vec<_>>(),
            "held": b.held,
        }),
    })
}
