use super::*;

/// The surface table's contact effects (0x800EE0, 0x98 bytes each; 0x5E0630
/// hashes the names into the lists 0x5DC4D0 walks): per surface the group
/// and the 0..1 share's range for event 5 (the push |J|, +0x80 / +0x84 /
/// +0x88) and event 6 (the push's sliding speed, +0x8C / +0x90 / +0x94).
pub struct SurfaceEffects {
    pub impulse: Option<(&'static str, f32, f32)>,
    pub closing: Option<(&'static str, f32, f32)>,
}

/// The surfaces with contact effects; every other has none.
pub fn surface_effects(surface: u8) -> SurfaceEffects {
    let (impulse, closing) = match surface {
        1 => (Some(("XEBO_ROAD", 10.0, 15.0)), Some(("XECS_SOLID_WALL", 5.0, 50.0))),
        15 => (Some(("XECS_GRASS", 15.0, 100.0)), Some(("XECS_GRASS", 15.0, 50.0))),
        17 => (Some(("XECS_WOOD_WALL", 4.0, 15.0)), Some(("XECS_WOOD_WALL", 15.0, 50.0))),
        18 => (Some(("XECS_PLASTIC_WALL", 4.0, 15.0)), Some(("XECS_PLASTIC_WALL", 15.0, 50.0))),
        19 => (Some(("XECS_GLASS_WALL", 4.0, 15.0)), Some(("XECS_GLASS_WALL", 15.0, 50.0))),
        20 => (Some(("XECS_SOLID_WALL", 10.0, 15.0)), Some(("XECS_SOLID_WALL", 15.0, 50.0))),
        28 => (Some(("XECI_CAR", 10.0, 15.0)), None),
        _ => (None, None),
    };
    SurfaceEffects { impulse, closing }
}

/// The share 0x5DC4D0 hands the emitters: (x − lo) / (hi − lo), 0 when the
/// span is under 1e−5, clamped 0..1; `None` when x does not pass lo.
pub fn share(x: f32, lo: f32, hi: f32) -> Option<f32> {
    if x <= lo {
        return None;
    }
    let span = hi - lo;
    Some(if span < 1e-5 { 0.0 } else { ((x - lo) / span).clamp(0.0, 1.0) })
}

/// A contact effect posted by the physics: a group burst at a point.
#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub group: u32,
    pub at: Vec3,
    pub velocity: Vec3,
    pub share: f32,
    /// The push behind it (clone only, read by the Sparks & Fire tier;
    /// the native burst uses none of it): the sliding speed (m/s), |J|
    /// and the contact normal.
    pub slide: f32,
    pub impulse: f32,
    pub normal: Vec3,
}

thread_local! {
    /// The bursts posted and not yet taken: the thread's own, as the
    /// physics that posts them and the effects step that takes them run on
    /// one thread (the original fires them at once, 0x5A9630, with no
    /// queue). One queue per thread, so a second simulation on another
    /// thread (a test running beside another, a tool) never takes or adds
    /// to this one's.
    static PENDING: std::cell::RefCell<Vec<Burst>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 0x5A9630's effects for one push on a contact record with `surface`
/// (the pair's, 0x592C20): event 6 when the push's sliding speed (its
/// third argument, record +0x40: `drive::slide_speed`) passes its low
/// bound, event 5 when |J| passes its own, each with the faster body's
/// velocity. (The game also needs the point within 50 m of the view,
/// 0x5F0FC0; the clone's spawn range test stands in.)
pub fn post_contact(surface: u8, at: Vec3, slide: f32, impulse: f32, velocity: Vec3, normal: Vec3) {
    let fx = surface_effects(surface);
    let mut bursts = Vec::new();
    if let Some((group, lo, hi)) = fx.closing {
        if let Some(s) = share(slide, lo, hi) {
            bursts.push(Burst {
                group: ob_formats::formats::hash::bin_hash(group),
                at,
                velocity,
                share: s,
                slide,
                impulse,
                normal,
            });
        }
    }
    if let Some((group, lo, hi)) = fx.impulse {
        if let Some(s) = share(impulse, lo, hi) {
            bursts.push(Burst {
                group: ob_formats::formats::hash::bin_hash(group),
                at,
                velocity,
                share: s,
                slide,
                impulse,
                normal,
            });
        }
    }
    PENDING.with_borrow_mut(|p| {
        if p.len() + bursts.len() > 256 {
            p.clear();
        }
        p.extend(bursts);
    });
}

/// Take the posted bursts (this thread's).
pub fn drain() -> Vec<Burst> {
    PENDING.with_borrow_mut(std::mem::take)
}

/// The contact surface a pair takes (0x592C20): each body's surface, the
/// one whose table float +0x34 is larger (car 28: 0; the track's road and
/// walls 0.1, grass 1, wood/plastic/glass 0.5). Ties keep the first.
pub fn pair_surface(a: u8, b: u8) -> u8 {
    static WEIGHT: ob_formats::exe_tables::Table<[f32; 29]> = ob_formats::exe_tables::Table::new(|t| &t.surface_weight);
    let w = |s: u8| WEIGHT.get(s as usize).copied().unwrap_or(0.0);
    if w(b) > w(a) { b } else { a }
}

/// The car's surface index in the table (28, `XECI_CAR`'s row).
pub const CAR_SURFACE: u8 = 28;

/// Fire a burst: every description of the group, each as a one-off
/// emitter at the point (identity orientation, 0x5DC4D0 sets only the
/// translation and +0x80) with −share.
pub fn burst(system: &mut System, library: &Library, b: &Burst, seed: &mut Rng) {
    for d in library.group(b.group) {
        let mut e = Emitter::new(d, Mat4::from_translation(b.at), (seed.next() * 4.0e9) as u32);
        e.velocity = b.velocity;
        system.emit(library, &mut e, -b.share);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A burst posted on one thread is taken there only: another thread's
    /// simulation (a test running beside it) neither sees nor takes it.
    #[test]
    fn posted_bursts_stay_on_their_thread() {
        let _ = drain();
        post_contact(20, Vec3::ONE, 30.0, 50.0, Vec3::X, Vec3::Z);
        let elsewhere = std::thread::spawn(|| {
            let seen = drain().len();
            post_contact(20, Vec3::ZERO, 30.0, 50.0, Vec3::X, Vec3::Z);
            seen
        })
        .join()
        .unwrap();
        assert_eq!(elsewhere, 0, "another thread's queue is empty");
        let mine = drain();
        assert_eq!(mine.len(), 2, "this thread's two bursts (closing and push), not the other's");
        assert!(mine.iter().all(|b| b.at == Vec3::ONE));
        assert!(drain().is_empty());
    }
}
