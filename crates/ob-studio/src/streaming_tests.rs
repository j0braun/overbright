use ob_formats::formats::visibility::{DrivableBoundary, VisibleSections};

use super::*;
use glam::Vec3;
use ob_assets::world::World;

fn square(section: u32, x: f32) -> DrivableBoundary {
    let (lo, hi) = (Vec2::new(x, 0.0), Vec2::new(x + 100.0, 100.0));
    DrivableBoundary {
        section,
        bbox_min: lo,
        bbox_max: hi,
        points: vec![lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)],
    }
}

/// Road 101 (x 0..100) draws 101 and 102; road 102 (x 100..200) draws 102 and 103; road 103 (x 200..300) draws 103.
/// The shared section 2401 is in every list.
fn vis() -> Visibility {
    Visibility {
        boundaries: vec![square(101, 0.0), square(102, 100.0), square(103, 200.0)],
        lists: vec![
            VisibleSections { section: 101, visible: vec![101, 102, 2401] },
            VisibleSections { section: 102, visible: vec![102, 103, 2401] },
            VisibleSections { section: 103, visible: vec![103, 2401] },
        ],
        detail_limit: 20,
    }
}

fn prop(section: u32, at: Vec3) -> Prop {
    Prop {
        name: "XO_Cone".into(),
        added: true,
        at,
        was: None,
        section,
        radius: 6.0,
        solid: 1,
        empty: false,
        index: 0,
        z: (at.z, at.z + 1.0),
    }
}



#[test]
fn the_loaded_set_has_the_fixed_sections_the_list_and_the_detail_twins() {
    let v = vis();
    let set = loaded_for(&v, 101);
    for s in [2400, 2500, 2600, 101, 102, 2401, 121, 122] {
        assert!(set.contains(&s), "{s} in {set:?}");
    }
    // A shared section (letter 24) has no twin.
    assert!(!set.contains(&2421));
    assert!(loaded_for(&v, 103).iter().all(|s| *s != 102 && *s != 122));
}

#[test]
fn the_best_section_is_the_one_the_most_roads_in_sight_draw() {
    let v = vis();
    // In 103's strip but streamed with 103 only: road 101 is 100 m off; its sight (about 130 m) reaches it.
    let mut p = prop(103, Vec3::new(210.0, 50.0, 0.0));
    p.radius = 6.0;
    let fix = best_section(&v, &p).expect("a section does better");
    // 102's list does draw 103; the shared 2401 is drawn from all three.
    assert_eq!(fix.section, 2401);
    assert_eq!(fix.blind_after, 0);
    assert!(fix.blind_before > 0);
    // A prop every road in sight already draws needs no fix.
    assert_eq!(best_section(&v, &prop(2401, Vec3::new(150.0, 50.0, 0.0))), None);
}

#[test]
fn the_detail_twin_follows_the_detail_limit() {
    assert_eq!(detail_twin(101, 20), Some(121));
    assert_eq!(detail_twin(120, 20), None);
    assert_eq!(detail_twin(2401, 20), None);
}

fn world_with_roads() -> World {
    use ob_assets::world::Placement;
    let solid = ob_formats::formats::solid::Solid {
        name: "XC_CONE_01".into(),
        hash: ob_formats::formats::hash::bin_hash("XC_CONE_01"),
        bbox_min: [-0.5, -0.5, 0.0],
        bbox_max: [0.5, 0.5, 1.0],
        textures: Vec::new(),
        vertices: Vec::new(),
        normals: Vec::new(),
        light_materials: Vec::new(),
        indices: vec![0, 1, 2],
        materials: Vec::new(),
        mesh_flags: 0,
        markers: Vec::new(),
        light_markers: Vec::new(),
    };
    let mut w = World::flat(400.0);
    w.solids = vec![solid];
    // The only placement stands in road 103's strip, so an added prop near it streams with section 103.
    w.placements = vec![Placement {
        solid: 0,
        low_solid: None,
        mid_solid: None,
        transform: glam::Mat4::from_translation(Vec3::new(280.0, 50.0, 0.0)),
        section: 103,
        flags: 0,
        cull_radius: 5.0,
    }];
    w.visibility = vis();
    w
}

fn session_with_addition() -> (crate::session::MapSession, String) {
    use ob_map::tools::map::ops::{Op, PropKey};
    let mut s = crate::session::MapSession::new("L4RA", "m", Default::default(), world_with_roads());
    let c = s
        .run(Op::Add {
            solid: "XC_CONE_01".into(),
            position: Vec3::new(210.0, 50.0, 0.0),
            rotation: glam::Mat3::IDENTITY,
            id: Some("seeded".into()),
            ground: false,
        })
        .expect("the cone is added");
    assert_eq!(c.added, vec![PropKey::Added("seeded".into())]);
    (s, "seeded".into())
}

/// A seeded addition that pops in is flagged, one step puts it where the roads around it draw it, and it is then
/// in the drawn set of every road in sight; undo takes it back. A mod that never asks for it is unchanged.
#[test]
fn a_seeded_pop_in_is_flagged_and_the_fix_makes_it_load_where_it_is_seen() {
    use ob_map::tools::map::ops::{Op, PropKey};
    let (mut s, id) = session_with_addition();
    let i = s.world.placements.len() - 1;
    assert_eq!(s.world.placements[i].section, 103, "an addition takes the nearest placement's section");
    let before = s.map.write();
    let f = findings(&s.world);
    let pop = f.iter().find(|f| f.kind == Kind::PopIn).expect("flagged");
    assert_eq!(pop.id.as_deref(), Some(id.as_str()));
    let fix = pop.fix.clone().expect("a fix");
    assert_eq!(fix.section, 2401);
    // The roads in sight of the prop do not all draw 103; after the fix they all draw its section.
    let c = s.run(Op::StreamWith { key: PropKey::Added(id.clone()), section: Some(fix.section) }).unwrap();
    assert!(c.changed);
    assert!(s.map.write().contains("section = 2401"));
    assert_eq!(s.world.placements[i].section, 2401);
    assert!(findings(&s.world).iter().all(|f| f.kind != Kind::PopIn), "{:?}", findings(&s.world));
    for road_at in [Vec2::new(50.0, 50.0), Vec2::new(150.0, 50.0), Vec2::new(250.0, 50.0)] {
        let sp = spot(&s.world, road_at);
        assert!(sp.drawn.contains(&2401) && sp.loaded.contains(&2401), "{sp:?}");
    }
    // One history step: undo puts the file and the world back.
    assert!(s.undo().is_some());
    assert_eq!(s.map.write(), before);
    assert_eq!(s.world.placements[i].section, 103);
    assert!(findings(&s.world).iter().any(|f| f.kind == Kind::PopIn));
}

#[test]
fn only_an_addition_can_be_streamed_with_a_section_and_the_section_survives_the_file() {
    use ob_map::tools::map::ops::{Op, PropKey};
    let (mut s, id) = session_with_addition();
    let o = PropKey::Original(ob_map::tools::map::format::PropRef {
        region: "L4RA".into(),
        section: 103,
        solid: "XC_CONE_01".into(),
        at: Vec3::new(280.0, 50.0, 0.0),
        nth: 0,
    });
    assert!(s.run(Op::StreamWith { key: o, section: Some(2401) }).is_err());
    s.run(Op::StreamWith { key: PropKey::Added(id), section: Some(2401) }).unwrap();
    let again = ob_map::tools::map::format::MapMod::parse(&s.map.write()).unwrap();
    assert_eq!(again, s.map);
}

#[test]
fn a_prop_beside_its_own_roads_is_not_flagged() {
    let mut w = world_with_roads();
    // The only placement itself is an original: nothing added or moved, nothing to flag.
    assert!(findings(&w).is_empty());
    w.visibility = Visibility::default();
    assert!(findings(&w).is_empty());
}

#[test]
fn a_prop_whose_section_a_road_beside_it_does_not_load_is_a_collision_gap() {
    let v = vis();
    let mut w = world_with_roads();
    w.visibility = v;
    let mut p = prop(103, Vec3::new(210.0, 50.0, 0.0));
    p.index = 0;
    // Road 102 (100 m wide, ending at x 200) lists 103: loaded and drawn. Road 101 is 110 m off: out of reach.
    let lists = visible_lists(&w.visibility);
    let gaps = blind(&w.visibility, &lists, p.at.truncate(), 103, p.radius + REACH);
    assert!(gaps.is_empty(), "{gaps:?}");
    let near = prop(103, Vec3::new(105.0, 50.0, 0.0));
    let gaps = blind(&w.visibility, &lists, near.at.truncate(), 103, near.radius + REACH);
    assert_eq!(gaps.iter().map(|g| g.0).collect::<Vec<_>>(), vec![101]);
    assert!(!loaded_for(&w.visibility, 101).contains(&103));
}
