//! The test bench on the real game: every car's figures are the ones the garage works out from the game's own loaded
//! car types, and every launch is finished and in order (needs the player's game files).

use ob_asset_format::records as rec;
use ob_studio::bench::{self, Version};

mod testkit {
    #![allow(dead_code)]
    ob_testkit::bind!();
}

#[test]
#[cfg_attr(not(ob_game), ignore = "needs NFSU2_ROOT (the player's own game files)")]
fn every_cars_bench_figures_are_the_garages() {
    let root = testkit::game_root();
    let cars = ob_studio::records::originals(&root, rec::CAR).unwrap();
    let globalb = std::fs::read(root.join("GLOBAL/GLOBALB.BUN")).unwrap();
    let types = ob_assets::car::parse_car_types(&globalb).unwrap();
    let mine = rec::File::new(rec::CAR);
    let mut printed = 0;
    for (i, t) in types.iter().enumerate() {
        let name = rec::record_name(rec::CAR, &cars[i]);
        let c = bench::car(&cars, &mine, &name, Version::Original).unwrap();
        let theirs = ob_assets::handling::launch_times(&t.handling, t.handling.type_index);
        let l = bench::launch(&c);
        assert_eq!(l.times, theirs, "{name}");
        let f = bench::figures(&c);
        assert_eq!(f.zero_60, f64::from(theirs.zero_60), "{name}");
        // The mod's version without an overlay is the original.
        let m = bench::car(&cars, &mine, &name, Version::Mod).unwrap();
        assert_eq!(bench::figures(&m), f, "{name}");
        if theirs.zero_60 > 0.0 {
            assert!(l.at_mph(60.0).is_some(), "{name}");
            assert!(l.samples.windows(2).all(|w| w[1].t > w[0].t), "{name}");
        }
        if printed < 3 && theirs.zero_60 > 0.0 {
            let h = bench::hull(&c);
            eprintln!(
                "{name}: 0-60 {:.2} 0-100 {:.2} quarter {:.2} top {:.0} hp {:.0} hull {:?}",
                f.zero_60, f.zero_100, f.quarter, f.top_mph, f.peak_hp, h
            );
            printed += 1;
        }
    }
}
