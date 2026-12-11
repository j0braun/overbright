//! An edited copy of a profile loads in Overbright with the values the editor wrote, and Overbright writes the
//! same values back (the same edited copies were loaded by the original under Wine and read back from its memory:
//! docs/formats/saves-options.md, "Known fields the Studio save editor reads and writes"). Needs the game files
//! and the maintainer's private set of saves.

use ob_formats::formats::native_save::{self as ns, NativeSave};
use ob_menus::frontend::career::{CareerData, NativeContext, Profile};
use ob_studio::saves::edit::{Change, Draft, Field, Value};
use ob_studio::saves::view::Profile as View;

mod testkit {
    #![allow(dead_code)]
    ob_testkit::bind!();
}

#[test]
#[cfg_attr(not(all(ob_game, ob_private)), ignore = "needs NFSU2_ROOT (the player's own game files) and OB_PRIVATE (private captures and saves)")]
fn an_edited_copy_loads_in_overbright_with_the_edited_values() {
    let root = testkit::game_root();
    let data = CareerData::load(&root).expect("the career data");
    let ctx = NativeContext::new(&root, &data);
    let bytes = testkit::private("tests/fixtures/native_saves/stage4_start.sav");
    let base = NativeSave::parse(&bytes).unwrap();
    let was = Profile::from_native(&base, &ctx);

    let mut d = Draft::default();
    for (f, v) in [
        (Field::Cash, Value::U(777_777)),
        (Field::Stage, Value::U(5)),
        (Field::RacesEntered, Value::U(55)),
        (Field::Locked(0), Value::B(true)),
        (Field::Difficulty, Value::U(2)),
    ] {
        d.set(&base, Change { field: f, value: v }).unwrap();
    }
    let edited = d.applied(&base).unwrap();
    // A written copy is read back as written, and only the named bytes moved.
    let reread = NativeSave::parse(&edited.to_bytes()).unwrap();
    assert_eq!(reread, edited);
    let moved = (0..ns::PAYLOAD_LEN).filter(|&i| base.payload[i] != edited.payload[i]).count();
    assert!(moved <= 4 + 4 + 4 + 1 + 4, "{moved} bytes moved");

    let now = Profile::from_native(&edited, &ctx);
    assert_eq!((now.cash, now.stage, now.races_entered), (777_777, 5, 55));
    assert_eq!(now.name, was.name);
    assert_ne!((was.cash, was.stage), (now.cash, now.stage));
    // The editor's own typed read agrees with the game's loader.
    let v = View::read(&edited);
    assert_eq!((v.cash, v.stage, v.stats.races_entered), (now.cash, u32::from(now.stage), now.races_entered));
    // Overbright's own save writes the edited fields back as they are.
    let back = now.to_native(&edited, &ctx);
    for f in [Field::Cash, Field::Stage, Field::RacesEntered, Field::Locked(0), Field::Difficulty] {
        assert_eq!(f.read(&back), f.read(&edited), "{}", f.key());
    }
}

/// The editor's part and owned-part edits (`saves set` with the game's part tables): on the original's stage-2
/// save, the 206's hood COBRA fitted, vinyl 1A on the bottom layer, the hoods TSUNAMI and SPEEDLINE owned. The
/// same copy loaded in the original under Wine (docs/formats/saves-options.md, "Known fields", the load proof):
/// the record held the values, the garage's ride had the parts, and the parts storage listed STOCK, TSUNAMI and
/// SPEEDLINE. Overbright loads the same parts and owned parts and writes them back as they are.
#[test]
#[cfg_attr(not(all(ob_game, ob_private)), ignore = "needs NFSU2_ROOT (the player's own game files) and OB_PRIVATE (private captures and saves)")]
fn edited_parts_and_owned_parts_load_in_overbright() {
    use ob_studio::saves::parts::{Catalogue, resolve};
    let root = testkit::game_root();
    let data = CareerData::load(&root).expect("the career data");
    let ctx = NativeContext::new(&root, &data);
    let cat = Catalogue::load(&root).unwrap();
    let base = NativeSave::parse(&testkit::private("tests/fixtures/native_saves/stage2_url1.sav")).unwrap();
    let was = Profile::from_native(&base, &ctx);
    assert_eq!(was.car, "PEUGOT");
    const COBRA: u32 = 0xE643_0012;
    const TSUNAMI: u32 = 0x9249_496E;
    const SPEEDLINE: u32 = 0x9B9D_EBF2;
    const VINYL_1A: u32 = 0x342B_915D;
    let mut d = Draft::default();
    let mut fields = Vec::new();
    for (f, v) in [
        ("slot.1.own.0x09.SPEEDLINE", "on"),
        ("slot.1.own.0x09.TSUNAMI", "on"),
        ("part.career.1.0x09", "COBRA"),
        ("part.career.1.0x40", "1A"),
    ] {
        let (field, value) = resolve(f, v, &base, &cat).unwrap();
        d.set_checked(&base, Change { field, value }, Some(&cat)).unwrap();
        fields.push(field);
    }
    let edited = d.applied(&base).unwrap();
    // Exactly the bytes the original was given: two owned bits, two part slots.
    let moved: Vec<usize> = (0..ns::PAYLOAD_LEN).filter(|&i| base.payload[i] != edited.payload[i]).collect();
    let rec = edited.slot(0) + ns::SLOT_RECORD + ns::REC_PARTS;
    let extra = edited.slot(0) + ns::SLOT_EXTRA;
    assert!(moved.iter().all(|&i| i == extra + 0x299 || i == extra + 0x29A || (rec + 4 * 9..rec + 4 * 9 + 4).contains(&i) || (rec + 0x100..rec + 0x104).contains(&i)), "{moved:x?}");
    assert_eq!((edited.u32(rec + 4 * 9), edited.u32(rec + 0x100)), (COBRA, VINYL_1A));
    assert_eq!((edited.u8(extra + 0x299) & 0x40, edited.u8(extra + 0x29A) & 0x40), (0x40, 0x40));

    let now = Profile::from_native(&edited, &ctx);
    assert_eq!(now.installed.get(&9), Some(&COBRA));
    assert_eq!(now.installed.get(&0x40), Some(&VINYL_1A));
    for h in [TSUNAMI, SPEEDLINE] {
        assert!(now.owned.contains(&(9, h)) && !was.owned.contains(&(9, h)), "{h:08X} owned");
    }
    assert!(!now.owned.contains(&(9, COBRA)), "fitting a part does not own it");
    let back = now.to_native(&edited, &ctx);
    for f in fields {
        assert_eq!(f.read(&back), f.read(&edited), "{}", f.key());
    }
}

/// The car in a career slot, changed by the editor (the stage-2 body-parts save, the 206 to the 240SX): the same
/// copy loaded in the original under Wine with the 240SX, its stock parts and an empty owned set
/// (docs/formats/saves-options.md, "Known fields", the load proof). Overbright loads the 240SX and writes it back.
#[test]
#[cfg_attr(not(all(ob_game, ob_private)), ignore = "needs NFSU2_ROOT (the player's own game files) and OB_PRIVATE (private captures and saves)")]
fn a_changed_car_loads_in_overbright_and_is_written_back() {
    use ob_studio::saves::parts::Catalogue;
    let root = testkit::game_root();
    let data = CareerData::load(&root).expect("the career data");
    let ctx = NativeContext::new(&root, &data);
    let cat = Catalogue::load(&root).unwrap();
    let base = NativeSave::parse(&testkit::private("tests/fixtures/native_saves/stage2_body.sav")).unwrap();
    let nsx = ob_formats::formats::hash::bin_hash("240SX");
    let mut d = Draft::default();
    d.set_checked(&base, Change { field: Field::Car(0), value: Value::U(nsx) }, Some(&cat)).unwrap();
    let edited = d.applied(&base).unwrap();
    let now = Profile::from_native(&edited, &ctx);
    assert_eq!(now.car, "240SX");
    assert_eq!(now.spent, 0);
    let back = now.to_native(&edited, &ctx);
    assert_eq!(Field::Car(0).read(&back), Value::U(nsx));
    let rec = ob_studio::saves::view::Place::Career(0).record(&back);
    let at = rec + ns::REC_PARTS;
    assert_eq!(&back.payload[at..at + 4 * ns::PART_SLOTS], &edited.payload[at..at + 4 * ns::PART_SLOTS], "the stock parts are written back as they are");
}

/// The stage records' completed flag (+0xFC) as the original's readers use it (0x500C00): Career Statistics lists
/// "Stage n" reputation rows for stage 1 and then stage k + 1 while record k is set (0x4E13C0), the region page shows
/// its sponsor, URL and cover rows only while record 1 is set (0x497040), and the World Map's stage scroller holds
/// Stage n while records 1..n are set (0x4CBF80). The same edited copies of the original's stage-4 save (record 4 set,
/// record 1 cleared) were loaded by the original under Wine, which showed these rows and stages
/// (docs/formats/saves-options.md, the latch table under the load proof); Overbright shows what it showed.
#[test]
#[cfg_attr(not(all(ob_game, ob_private)), ignore = "needs NFSU2_ROOT (the player's own game files) and OB_PRIVATE (private captures and saves)")]
fn an_edited_stage_record_flag_shows_as_in_the_original() {
    use ob_menus::frontend::career::{CareerStats, Row, career_rows};
    let root = testkit::game_root();
    let data = CareerData::load(&root).expect("the career data");
    let ctx = NativeContext::new(&root, &data);
    let base = NativeSave::parse(&testkit::private("tests/fixtures/native_saves/stage4_start.sav")).unwrap();
    let edit = |record: u8, on: bool| {
        let mut d = Draft::default();
        d.set(&base, Change { field: Field::Completed(record), value: Value::B(on) }).unwrap();
        let edited = d.applied(&base).unwrap();
        let moved: Vec<usize> = (0..ns::PAYLOAD_LEN).filter(|&i| base.payload[i] != edited.payload[i]).collect();
        assert_eq!(moved, vec![base.stage(usize::from(record)) + ns::ST_UNLOCKED], "only the flag moves");
        Profile::from_native(&edited, &ctx)
    };
    // "Stage n:" rows under Total Reputation (the first heading of the two that list them).
    let stage_rows = |p: &Profile| {
        let s = CareerStats::new(p, &data);
        let label = |h: u32| if h == 0x8B84_E940 { "Stage %d:".to_string() } else { format!("#{h:08X}") };
        let rows = career_rows(&s, &label, 0);
        let at = rows.iter().position(|r| *r == Row::Header("#A49003BA".into())).expect("Total Reputation");
        rows[at + 1..].iter().take_while(|r| matches!(r, Row::Value(l, _) if l.trim_start().starts_with("Stage"))).count()
    };
    let was = Profile::from_native(&base, &ctx);
    assert_eq!(was.stage, 4);
    assert_eq!((stage_rows(&was), was.world_map_stages()), (4, 3), "the save as the original wrote it");
    let on = edit(4, true);
    assert_eq!(on.stage, 4, "the flag does not move the stage");
    assert_eq!((stage_rows(&on), on.world_map_stages()), (5, 4), "record 4 set");
    let off = edit(1, false);
    assert_eq!((stage_rows(&off), off.world_map_stages()), (1, 0), "record 1 cleared");
    assert!(!CareerStats::new(&off, &data).unlocked[1] && CareerStats::new(&was, &data).unlocked[1]);
}
