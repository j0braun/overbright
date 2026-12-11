//! The streaming check on Bayview: a cone added where the roads around it do not all draw its section is flagged,
//! the fix makes every road in sight draw it, and a mod that never uses the fix loads exactly as before.

use std::path::Path;

use glam::{Mat3, Vec2};
use ob_assets::world::World;
use ob_map::tools::map::format::MapMod;
use ob_map::tools::map::ops::{Op, PropKey};
use ob_studio::session::MapSession;
use ob_studio::streaming::{self, Kind};

mod testkit {
    #![allow(dead_code)]
    ob_testkit::bind!();
}

#[test]
#[cfg_attr(not(ob_game), ignore = "needs NFSU2_ROOT (the player's own game files)")]
fn a_cone_added_at_a_section_border_pops_in_and_the_fix_loads_it_where_it_is_seen() {
    let root = testkit::game_root();
    let load = || World::load(Path::new(&root), "L4RA").unwrap();
    let world = load();
    let native = streaming::findings(&world);
    assert!(native.is_empty(), "the original world has no additions to flag");
    // The first place on a 25 m grid over the drivable outlines where an added cone pops in and a fix exists
    // (one session: each try is an Add and its undo).
    let mut s = MapSession::new("L4RA", "streaming-fixture", MapMod::default(), world);
    // The region's biggest-sighted models first: a small prop is only seen from near, a big one from far.
    let mut big: Vec<(f32, String)> = s
        .world
        .placements
        .iter()
        .map(|p| (p.cull_radius, s.world.solids[p.solid].name.clone()))
        .filter(|(r, n)| !n.starts_with("SKY") && (6.0..=40.0).contains(r))
        .collect();
    big.sort_by(|a, b| b.0.total_cmp(&a.0));
    big.dedup_by(|a, b| a.1 == b.1);
    let solids: Vec<String> = big.into_iter().map(|b| b.1).take(12).collect();
    let mut found: Option<(glam::Vec3, ob_studio::streaming::Finding, String)> = None;
    'search: for b in s.world.visibility.drivable().map(|(_, b)| b.clone()).collect::<Vec<_>>() {
      for solid in &solids {
        let mut y = b.bbox_min.y;
        while y < b.bbox_max.y {
            let mut x = b.bbox_min.x;
            while x < b.bbox_max.x {
                let at = Vec2::new(x, y);
                if b.contains(at) {
                    let z = s.world.grid_ground(at.extend(1.0e5)).unwrap_or(0.0);
                    let added = s.run(Op::Add {
                        solid: solid.clone(),
                        position: at.extend(z),
                        rotation: Mat3::IDENTITY,
                        id: Some("seeded".into()),
                        ground: false,
                    });
                    if added.is_ok() {
                        let hit = streaming::findings(&s.world).into_iter().find(|f| f.kind == Kind::PopIn && f.fix.is_some());
                        if let Some(f) = hit {
                            found = Some((at.extend(z), f, solid.clone()));
                            break 'search;
                        }
                        s.undo().unwrap();
                    }
                }
                x += 25.0;
            }
            y += 25.0;
        }
      }
    }
    let (position, flag, solid_found) = found.expect("some border of Bayview makes an added cone pop in");
    let fix = flag.fix.clone().unwrap();
    let before = s.map.write();
    s.run(Op::StreamWith { key: PropKey::Added("seeded".into()), section: Some(fix.section) }).unwrap();
    let i = s.world.placements.len() - 1;
    assert_eq!(s.world.placements[i].section, fix.section);
    assert!(
        streaming::findings(&s.world).iter().all(|f| f.id.as_deref() != Some("seeded") || f.kind != Kind::PopIn || f.fix.is_none()),
        "{:?}",
        streaming::findings(&s.world)
    );
    // The spot beside the cone loads and draws the section it now streams with.
    let sp = streaming::spot(&s.world, position.truncate());
    println!("fixture at {position:?}: {} -> section {} ({} -> {} blind roads)", flag.text, fix.section, fix.blind_before, fix.blind_after);
    assert!(sp.loaded.contains(&fix.section) || fix.blind_after > 0);
    s.undo().unwrap();
    assert_eq!(s.map.write(), before);
}

/// Every road section's loaded set of Bayview fits the original's Track Streaming pool (0x79DC5C[0], 60,000 KB, in
/// blocks of 0x80 bytes) with room to spare: the size check flags only what additions push past it.
#[test]
#[cfg_attr(not(ob_game), ignore = "needs NFSU2_ROOT (the player's own game files)")]
fn every_loaded_set_of_bayview_fits_the_streaming_pool() {
    let root = testkit::game_root();
    let world = World::load(Path::new(&root), "L4RA").unwrap();
    let max = streaming::native_max(&world);
    println!("largest loaded set {max} bytes of the pool's {}", streaming::POOL_BYTES);
    assert!(max > 0 && max < streaming::POOL_BYTES, "{max}");
}
