//! A profile save read into typed parts: what the Profile view shows (career progress, money, cars with their
//! parts and vinyls, unlocks, statistics, settings). It reads the payload through `native_save`'s offsets
//! (docs/formats/saves-options.md) and changes nothing; the edits are [`super::edit`].

use ob_formats::formats::native_save as ns;
use ob_formats::formats::native_save::NativeSave;

/// The career's last stage number: the stage field counts 0 (the prologue) to 5, and 6 is a finished career.
pub const CAREER_COMPLETE: u32 = 6;

/// Where a car record sits in the garage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// One of the five career slots (CAREER_SLOT_n).
    Career(u8),
    /// One of the 20 customized cars of My Cars.
    MyCar(u8),
    /// One of the six ranked-race cars.
    Ranked(u8),
}

impl Place {
    /// A short name for lists and the command line: `career 1`, `mycar 3`, `ranked 2` (counted from 1).
    pub fn key(self) -> String {
        match self {
            Place::Career(n) => format!("career {}", n + 1),
            Place::MyCar(n) => format!("mycar {}", n + 1),
            Place::Ranked(n) => format!("ranked {}", n + 1),
        }
    }

    /// The place a key names (`career 2`).
    pub fn parse(s: &str) -> Option<Place> {
        let (kind, n) = s.trim().split_once(' ')?;
        let n: u8 = n.trim().parse().ok()?;
        let i = n.checked_sub(1)?;
        match kind {
            "career" if usize::from(i) < 5 => Some(Place::Career(i)),
            "mycar" if usize::from(i) < ns::GARAGE_CAR_MAX => Some(Place::MyCar(i)),
            "ranked" if usize::from(i) < ns::RANKED_CAR_MAX => Some(Place::Ranked(i)),
            _ => None,
        }
    }

    /// The payload offset of the record's head (its id at +4).
    pub fn head(self, s: &NativeSave) -> usize {
        match self {
            Place::Career(n) => s.slot(usize::from(n)),
            Place::MyCar(n) => ns::GARAGE_CARS + usize::from(n) * ns::GARAGE_CAR_LEN,
            Place::Ranked(n) => ns::RANKED_CARS + usize::from(n) * ns::RANKED_CAR_LEN,
        }
    }

    /// The payload offset of the car record (the type hash at +8, the parts from +0xC).
    pub fn record(self, s: &NativeSave) -> usize {
        self.head(s) + if matches!(self, Place::Career(_)) { ns::SLOT_RECORD } else { 0x14 }
    }
}

/// One of the eight stage records.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage {
    pub index: u8,
    /// The record's completed latch (the stage's end check sets it once; docs: `Profile::stage_done`).
    pub completed: bool,
    /// Events won, by list: normal (of 35), sponsor (of 4), URL (of 10).
    pub normal_wins: u8,
    pub sponsor_wins: u8,
    pub url_wins: u8,
    pub outruns: u32,
    pub reputation: f32,
    pub rep_races: u32,
    /// The signed sponsor's name hash (0 none).
    pub sponsor: u32,
}

/// A car record of the garage.
#[derive(Clone, Debug, PartialEq)]
pub struct Car {
    pub place: Place,
    /// The record's id hash (the slot's CAREER_SLOT_n, or TUNED_CAR_n).
    pub id: u32,
    /// The car type's bin hash, 0 when the record holds no car.
    pub type_hash: u32,
    /// Career slots only: the slot's locked flag and whether it has a car of its own.
    pub locked: Option<bool>,
    pub has_car: Option<bool>,
    /// The part fitted in each of the 0xAA part slots (slot, value; 0 none left out).
    pub parts: Vec<(u8, u32)>,
    /// The ten category levels of the upgrade state.
    pub levels: [u32; 10],
    /// Performance parts fitted (the upgrade state's fitted bytes that are set).
    pub fitted: u32,
    /// Career slots only: bits set in the owned-part sets, and the money spent on the car.
    pub owned: Option<u32>,
    pub spent: Option<u32>,
    /// The paint (part slot 0x3F), the four vinyl layers (0x40..0x43) and the vinyl colours (0x4D..0x5C), as hashes.
    pub paint: u32,
    pub vinyls: [u32; 4],
    pub colours: Vec<u32>,
}

impl Car {
    /// Whether the record holds a car at all.
    pub fn is_used(&self) -> bool {
        self.id != 0 && (self.type_hash != 0 || !matches!(self.place, Place::Career(_)))
    }
}

/// What the player has opened or collected.
#[derive(Clone, Debug, PartialEq)]
pub struct Unlocks {
    /// Entries of the visit table by state: (state, count); state 1 won, 2 offered.
    pub visits: Vec<(u8, u32)>,
    /// Entries of the visit table the player was at (the byte at +4 set).
    pub visited: u32,
    pub visit_entries: u32,
    /// The hidden cash pickups collected, of the table's 256 flags.
    pub cash_pickups: u32,
    /// The World Map legend groups shown, of 16.
    pub legend_shown: u32,
    pub inbox: u32,
    pub unread: u32,
    pub intro_closed: bool,
    pub intro_races: bool,
}

/// The record book and its totals.
#[derive(Clone, Debug, PartialEq)]
pub struct Stats {
    pub races_entered: u32,
    /// Records in use of 0x140, and the totals the game adds after a race.
    pub records: u32,
    pub races_counted: u32,
    pub firsts: u32,
    pub drive_time: f32,
    pub reputation: f32,
    pub style_number: u32,
}

/// The options the profile carries.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// 0 Easy, 1 Normal, 2 Hard (what the game's own rows write; other values are kept as read).
    pub difficulty: u32,
    pub autosave: bool,
    pub save_prompts: bool,
    pub metric: bool,
    /// The seven volumes and the audio mode, as stored.
    pub volumes: [f32; 7],
    pub audio_mode: u32,
    pub trax_random: bool,
}

/// A profile save, typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub stage: u32,
    pub cash: u32,
    pub career_under_way: bool,
    pub has_own_car: bool,
    /// The slot the player drives (its name hash).
    pub current_slot: u32,
    pub stages: Vec<Stage>,
    pub cars: Vec<Car>,
    pub unlocks: Unlocks,
    pub stats: Stats,
    pub settings: Settings,
}

/// "Prologue", "Stage 1" … "Career complete".
pub fn stage_label(stage: u32) -> String {
    match stage {
        0 => "Prologue".into(),
        1..=5 => format!("Stage {stage}"),
        _ => "Career complete".into(),
    }
}

fn count(s: &NativeSave, at: usize, n: usize) -> u8 {
    (0..n).filter(|i| s.u32(at + 4 * i) != 0).count() as u8
}

fn ones(s: &NativeSave, at: usize, len: usize) -> u32 {
    s.payload[at..at + len].iter().map(|b| b.count_ones()).sum()
}

/// The owned-part sets inside a slot's extra block: (offset, length), from `native_save::OWNED_REMAP`'s saved side.
const OWNED_SETS: [(usize, usize); 8] = [(0, 0x15C), (0x15C, 0x10), (0x16C, 0x100), (0x26C, 0x10), (0x27C, 0x10), (0x28C, 8), (0x298, 8), (0x3B0, 0x10)];

fn car(s: &NativeSave, place: Place) -> Car {
    let head = place.head(s);
    let rec = place.record(s);
    let career = matches!(place, Place::Career(_));
    let parts = (0..ns::PART_SLOTS as u8)
        .filter_map(|k| {
            let v = s.u32(rec + ns::REC_PARTS + 4 * usize::from(k));
            (v != 0).then_some((k, v))
        })
        .collect();
    let up = rec + ns::REC_UPGRADE;
    let part = |k: usize| s.u32(rec + ns::REC_PARTS + 4 * k);
    let extra = head + ns::SLOT_EXTRA;
    Car {
        place,
        id: s.u32(head + ns::SLOT_ID),
        type_hash: s.u32(rec + ns::REC_CAR),
        locked: career.then(|| s.u8(head + ns::SLOT_LOCKED) != 0),
        has_car: career.then(|| s.u8(head + ns::SLOT_HAS_CAR) != 0),
        parts,
        levels: std::array::from_fn(|i| s.u32(up + 4 * i)),
        fitted: s.payload[up + ns::UPGRADE_FITTED..up + 0x94].iter().filter(|&&b| b != 0).count() as u32,
        owned: career.then(|| OWNED_SETS.iter().map(|&(o, n)| ones(s, extra + o, n)).sum()),
        spent: career.then(|| s.u32(extra + ns::EXTRA_SPENT)),
        paint: part(0x3F),
        vinyls: std::array::from_fn(|i| part(0x40 + i)),
        colours: (0x4D..=0x5C).map(part).filter(|&v| v != 0).collect(),
    }
}

impl Profile {
    /// Read a parsed save. Never fails: the offsets are inside the payload's fixed size.
    pub fn read(s: &NativeSave) -> Profile {
        let stages = (0..ns::STAGE_COUNT)
            .map(|k| {
                let at = s.stage(k);
                Stage {
                    index: k as u8,
                    completed: s.u8(at + ns::ST_UNLOCKED) != 0,
                    normal_wins: count(s, at + ns::ST_NORMAL, 35),
                    sponsor_wins: count(s, at + ns::ST_SPONSOR, 4),
                    url_wins: count(s, at + ns::ST_URL, 10),
                    outruns: s.u32(at + ns::ST_OUTRUNS),
                    reputation: s.f32(at + ns::ST_REP),
                    rep_races: s.u32(at + ns::ST_REP_COUNT),
                    sponsor: s.u32(at + ns::ST_SPONSOR_SIGNED),
                }
            })
            .collect::<Vec<_>>();
        let mut cars: Vec<Car> = (0..5).map(|n| car(s, Place::Career(n))).collect();
        cars.extend((0..ns::GARAGE_CAR_MAX as u8).map(|n| car(s, Place::MyCar(n))));
        cars.extend((0..ns::RANKED_CAR_MAX as u8).map(|n| car(s, Place::Ranked(n))));
        let visits = s.visits();
        let mut by_state: Vec<(u8, u32)> = Vec::new();
        for (_, b) in &visits {
            match by_state.iter_mut().find(|(st, _)| *st == b[2]) {
                Some((_, n)) => *n += 1,
                None => by_state.push((b[2], 1)),
            }
        }
        by_state.sort();
        let rep: f32 = stages.iter().map(|g| g.reputation.max(0.0)).sum();
        let rec = |o: usize| s.u32(ns::RECORDS + o);
        Profile {
            name: s.name(),
            stage: s.u32(ns::STAGE),
            cash: s.u32(ns::CASH),
            career_under_way: s.u8(ns::UNDER_WAY) != 0,
            has_own_car: s.u8(ns::HAS_OWN_CAR) != 0,
            current_slot: s.u32(ns::CURRENT_SLOT),
            unlocks: Unlocks {
                visit_entries: visits.len() as u32,
                visited: visits.iter().filter(|(_, b)| b[0] != 0).count() as u32,
                visits: by_state,
                cash_pickups: s.payload[ns::BANK_FLAGS..ns::BANK_FLAGS + ns::BANK_FLAGS_LEN].iter().filter(|&&b| b != 0).count() as u32,
                legend_shown: s.payload[ns::LEGEND_SHOWN..ns::LEGEND_SHOWN + 16].iter().filter(|&&b| b != 0).count() as u32,
                inbox: s.u32(ns::INBOX_COUNT),
                unread: s.u32(ns::INBOX_UNREAD),
                intro_closed: s.u8(ns::INTRO_CLOSED) != 0,
                intro_races: s.u8(ns::INTRO_RACES) != 0,
            },
            stats: Stats {
                races_entered: s.u32(ns::RACES_ENTERED),
                records: (0..ns::RECORD_MAX).filter(|i| s.u16(ns::RECORDS + 8 * i) != 0).count() as u32,
                races_counted: rec(0xA0C),
                firsts: rec(0xA08),
                drive_time: s.f32(ns::DRIVE_TIME),
                reputation: rep,
                style_number: s.u32(ns::STYLE_NUMBER),
            },
            settings: Settings {
                difficulty: s.u32(ns::DIFFICULTY),
                autosave: s.u8(ns::AUTOSAVE) != 0,
                save_prompts: s.u8(ns::SAVE_PROMPTS) != 0,
                metric: s.u8(ns::SETTINGS_14 + 2) != 0,
                volumes: std::array::from_fn(|i| s.f32(ns::VOLUMES + 4 * i)),
                audio_mode: s.u32(ns::AUDIO_MODE),
                trax_random: s.u32(ns::TRAX_MODE) != 0,
            },
            stages,
            cars,
        }
    }

    /// The garage's cars that hold something, career slots first.
    pub fn used_cars(&self) -> impl Iterator<Item = &Car> {
        self.cars.iter().filter(|c| c.is_used())
    }

    /// Stages completed (the records whose latch is set).
    pub fn stages_done(&self) -> usize {
        self.stages.iter().filter(|g| g.completed).count()
    }
}

/// `$ 390,885`.
pub fn money(cash: u32) -> String {
    let s = cash.to_string();
    let mut out = String::from("$ ");
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}
