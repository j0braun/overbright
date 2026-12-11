//! Wet Roads under cover (clone deviation, docs/notes/graphics/reflections.md "Dry under cover"):
//! the road under the game's own cover zones (the route triggers of kinds 5 and 6, under which
//! 0x61E710 hides the rain) keeps its dry look. The zones around the eye ([`window`]) are drawn into a
//! top-down map ([`super::cover_map`]) that the main view reads once a pixel (wet_road_world.wgsl
//! `wet_cover`); the tick asks [`share`] for each car (its spray and its body's road film). The map's
//! window snaps to a fixed grid, so both depend on the place alone: the same at every frame rate.
use glam::{Vec2, Vec3};
use ob_assets::frontend::career::triggers::{TRIGGER_POINTS, Trigger};

use super::puddle::smoothstep;

/// The road dries over this many metres outside a zone's edge (inside, two zones that meet would
/// leave a wet line between them).
pub const FADE: f32 = 5.0;
/// And over this many above its height.
pub const ABOVE: f32 = 1.0;
/// The zones the map takes at most (the nearest to its centre).
pub const MAX_COVERS: usize = 64;
/// The map: texels a side, metres a side, and the grid its centre snaps to (m).
pub const MAP_TEXELS: u32 = 512;
pub const MAP_SIZE: f32 = 768.0;
pub const MAP_SNAP: f32 = 96.0;
/// A zone fades out between these distances from the map's centre (m), inside its half size: none
/// appears at once, and none reaches the window's edge.
const RANGE: (f32, f32) = (260.0, 330.0);

/// A zone as the map's shader reads it (cover_map.wgsl `Zone`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Cover {
    /// Its box grown by [`FADE`]: min x, y, max x, y.
    pub bounds: [f32; 4],
    /// Height, points, strength, 0.
    pub info: [f32; 4],
    /// Its polygon, two points each (the box's corners without one).
    pub points: [[f32; 4]; TRIGGER_POINTS / 2],
}

fn polygon(t: &Trigger) -> ([Vec2; TRIGGER_POINTS], usize) {
    if t.points >= 3 {
        return (t.polygon, t.points as usize);
    }
    let mut p = [Vec2::ZERO; TRIGGER_POINTS];
    p[..4].copy_from_slice(&[t.min, Vec2::new(t.max.x, t.min.y), t.max, Vec2::new(t.min.x, t.max.y)]);
    (p, 4)
}

/// How far `at` lies outside the polygon (0 inside).
fn outside(points: &[Vec2], at: Vec2) -> f32 {
    let mut inside = false;
    let mut nearest = f32::MAX;
    let mut b = points[points.len() - 1];
    for &a in points {
        let e = b - a;
        let w = at - a;
        let t = (w.dot(e) / e.length_squared().max(1e-6)).clamp(0.0, 1.0);
        nearest = nearest.min((w - e * t).length_squared());
        if (a.y > at.y) != (b.y > at.y) && at.x < e.x * (at.y - a.y) / e.y + a.x {
            inside = !inside;
        }
        b = a;
    }
    if inside { 0.0 } else { nearest.sqrt() }
}

/// How much of the rain the zones keep off the road at `at` (0 in the open, 1 under a cover).
pub fn share<'a>(zones: impl Iterator<Item = &'a Trigger>, at: Vec3) -> f32 {
    let p = at.truncate();
    let mut cover = 0.0f32;
    for t in zones {
        let grown = Vec2::splat(FADE);
        if p.cmplt(t.min - grown).any() || p.cmpgt(t.max + grown).any() || at.z > t.position.z + ABOVE {
            continue;
        }
        let (points, n) = polygon(t);
        let side = 1.0 - smoothstep(0.0, FADE, outside(&points[..n], p));
        cover = cover.max(side * (1.0 - smoothstep(0.0, ABOVE, at.z - t.position.z)));
    }
    cover
}

/// The map's centre for an eye at `eye`: the grid point nearest to it.
pub fn centre(eye: Vec3) -> Vec2 {
    (eye.truncate() / MAP_SNAP).round() * MAP_SNAP
}

/// The zones the map centred at `centre` takes: near it, nearest first, each with its strength.
pub fn window<'a>(zones: impl Iterator<Item = &'a Trigger>, centre: Vec2) -> Vec<Cover> {
    let mut found: Vec<(f32, Cover)> = zones
        .filter_map(|t| {
            let (lo, hi) = (t.min - Vec2::splat(FADE), t.max + Vec2::splat(FADE));
            let away = (centre - centre.clamp(lo, hi)).length();
            let strength = 1.0 - smoothstep(RANGE.0, RANGE.1, away);
            if strength <= 0.0 {
                return None;
            }
            let (p, n) = polygon(t);
            let points = std::array::from_fn(|i| [p[2 * i].x, p[2 * i].y, p[2 * i + 1].x, p[2 * i + 1].y]);
            Some((away, Cover { bounds: [lo.x, lo.y, hi.x, hi.y], info: [t.position.z, n as f32, strength, 0.0], points }))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.truncate(MAX_COVERS);
    found.into_iter().map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(points: &[[f32; 2]], top: f32) -> Trigger {
        let mut polygon = [Vec2::ZERO; TRIGGER_POINTS];
        let (mut min, mut max) = (Vec2::MAX, Vec2::MIN);
        for (p, v) in polygon.iter_mut().zip(points) {
            *p = Vec2::from(*v);
            min = min.min(*p);
            max = max.max(*p);
        }
        Trigger { name: 0, position: Vec3::new(0.0, 0.0, top), gps: Vec3::ZERO, min, max, polygon, points: points.len() as u8 }
    }

    /// Dry inside, wet from [`FADE`] outside and above the roof, and no step on the way; two
    /// zones that meet leave no wet line between them.
    #[test]
    fn the_cover_fades_outside_and_has_no_seam() {
        let zones = [
            zone(&[[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]], 30.0),
            zone(&[[20.0, 0.0], [40.0, 0.0], [40.0, 10.0], [20.0, 10.0]], 35.0),
        ];
        let at = |x: f32, z: f32| share(zones.iter(), Vec3::new(x, 5.0, z));
        for x in 0..=400 {
            assert_eq!(at(x as f32 * 0.1, 20.0), 1.0, "x {x}");
        }
        assert_eq!((at(40.0 + FADE, 20.0), at(5.0, 30.0 + ABOVE), at(5.0, 30.0)), (0.0, 0.0, 1.0));
        let mut last = at(39.0, 20.0);
        for i in 0..80 {
            let now = at(39.0 + i as f32 * 0.1, 20.0);
            assert!(now <= last && last - now < 0.05, "{last} -> {now}");
            last = now;
        }
        assert_eq!(last, 0.0);
    }

    /// A zone without a polygon is its box; the map takes the zones near its centre, [`MAX_COVERS`] at
    /// most, and one far away has faded out before it goes, inside the map. The centre is the eye's grid
    /// point (the place alone decides it).
    #[test]
    fn the_map_takes_the_near_zones() {
        let mut boxed = zone(&[[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]], 30.0);
        boxed.points = 0;
        assert_eq!(share([boxed].iter(), Vec3::new(9.0, 9.0, 0.0)), 1.0);
        let c = window([boxed].iter(), Vec2::new(-50.0, 5.0));
        assert_eq!((c.len(), c[0].info), (1, [30.0, 4.0, 1.0, 0.0]));
        let far = window([boxed].iter(), Vec2::new(-RANGE.1 - FADE + 0.5, 5.0));
        assert!(far[0].info[2] < 0.001);
        assert!(window([boxed].iter(), Vec2::new(-RANGE.1 - FADE - 0.5, 5.0)).is_empty());
        // (A zone has faded before the map's edge, where the sampler wraps.)
        assert!(RANGE.1 + FADE < MAP_SIZE * 0.5);
        assert_eq!(window([boxed; 80].iter(), Vec2::ZERO).len(), MAX_COVERS);
        assert_eq!((centre(Vec3::new(47.0, -49.0, 3.0)), centre(Vec3::new(-47.0, 49.0, 3.0))), (Vec2::new(0.0, -96.0), Vec2::new(-0.0, 96.0)));
    }
}
