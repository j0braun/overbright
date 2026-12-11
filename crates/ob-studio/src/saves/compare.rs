//! Two saves side by side: every field the editor knows that differs, and how many bytes differ in all. Used to
//! compare a working copy with its profile (what a session of play changed) or with an earlier state of itself
//! (what the last apply changed). It only reads.

use ob_formats::formats::native_save as ns;
use ob_formats::formats::native_save::NativeSave;

use super::edit::{Field, Value};
use super::view::Place;

/// One field that differs.
#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    pub field: Field,
    pub before: Value,
    pub after: Value,
}

/// What differs between `a` (before) and `b` (after).
#[derive(Clone, Debug, PartialEq)]
pub struct Comparison {
    pub diffs: Vec<Diff>,
    /// Payload bytes that differ in all, named fields or not.
    pub bytes: usize,
    /// Cars (by place) that hold a different car type in the two.
    pub car_changes: Vec<(Place, u32, u32)>,
}

impl Comparison {
    pub fn same(&self) -> bool {
        self.bytes == 0
    }

    /// Bytes that differ but belong to no field named here (the visit table, messages, controls ...).
    pub fn unnamed(&self) -> bool {
        self.bytes > 0 && self.diffs.is_empty() && self.car_changes.is_empty()
    }
}

/// Every field the editor can name, for the places that hold something in `a` or `b`.
fn fields(a: &NativeSave, b: &NativeSave) -> Vec<Field> {
    let mut v = vec![Field::Cash, Field::Stage, Field::RacesEntered, Field::DriveTime, Field::Difficulty, Field::Autosave, Field::SavePrompts];
    v.extend((0..7).map(Field::Volume));
    for n in 0..ns::STAGE_COUNT as u8 {
        v.extend([Field::Completed(n), Field::Reputation(n), Field::Outruns(n)]);
    }
    for n in 0..5u8 {
        v.extend([Field::Locked(n), Field::Spent(n)]);
    }
    let mut places: Vec<Place> = (0..5).map(Place::Career).collect();
    places.extend((0..ns::GARAGE_CAR_MAX as u8).map(Place::MyCar));
    places.extend((0..ns::RANKED_CAR_MAX as u8).map(Place::Ranked));
    for p in places {
        let held = |s: &NativeSave| s.u32(p.record(s) + ns::REC_CAR) != 0;
        if held(a) || held(b) {
            v.extend((0..ns::PART_SLOTS as u8).map(|k| Field::Part(p, k)));
        }
    }
    v
}

pub fn compare(a: &NativeSave, b: &NativeSave) -> Comparison {
    let diffs = fields(a, b)
        .into_iter()
        .filter_map(|f| {
            let (x, y) = (f.read(a), f.read(b));
            (x != y).then_some(Diff { field: f, before: x, after: y })
        })
        .collect();
    let mut car_changes = Vec::new();
    let mut places: Vec<Place> = (0..5).map(Place::Career).collect();
    places.extend((0..ns::GARAGE_CAR_MAX as u8).map(Place::MyCar));
    places.extend((0..ns::RANKED_CAR_MAX as u8).map(Place::Ranked));
    for p in places {
        let (x, y) = (a.u32(p.record(a) + ns::REC_CAR), b.u32(p.record(b) + ns::REC_CAR));
        if x != y {
            car_changes.push((p, x, y));
        }
    }
    let bytes = a.payload.iter().zip(&b.payload).filter(|(x, y)| x != y).count();
    Comparison { diffs, bytes, car_changes }
}
