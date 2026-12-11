use crate::*;

/// `--flow lift OUT.tsv`: a Quick Race (the first circuit, the Peugeot) with the Car Sound Tuner's records of the
/// game folder in use; the throttle held `NFSU2_LIFT_HOLD` s (7) and released `NFSU2_LIFT_REL` s (5), twice; per
/// 1/60 s update the player's engine chain: HM +0x7C (the CAR event's steady layers), +0x80 (the accel GIN), +0x84
/// (the decel GIN), the A / B gains, the recording rpm, the rpm change filter, the GIN voice bytes and the CAR
/// event's p4 (the record's layer level). The columns of the original's capture beside it.
pub(crate) fn flow_lift(game: &mut Game) -> Result<()> {
    let out = std::env::args().nth(3).context("--flow lift OUT.tsv")?;
    let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (hold, rel) = (env("NFSU2_LIFT_HOLD", 7.0), env("NFSU2_LIFT_REL", 5.0));
    let names: Vec<String> = game.game_data.car_types.iter().map(|t| t.name.clone()).collect();
    ob_audio::audio::car::tuner::install(
        &game.game_data.root,
        &names.iter().map(String::as_str).collect::<Vec<_>>(),
        true,
    );
    anyhow::ensure!(ob_audio::audio::car::tuner::active().is_some(), "the game folder has a Car Sound Tuner install");
    game.settings.game_music = 0.0;
    game.settings.menu_music = 0.0;
    game.settings.speech = 0.0;
    game.audio = Some(game.new_audio(Mixer::offline(audio_capture_rate())));
    *AUDIO_CAPTURE.lock().unwrap() = Some((Vec::new(), 0.0));
    game.profile = None;
    game.mode = game.icon_menu(MenuKind::Main);
    game.quick.tracks = game.quick_track_select(screens::QrMode::Circuit, 0.0);
    let e = game.quick_event(screens::QrMode::Circuit);
    game.quick.car = Some("PEUGOT".into());
    game.start_race(e, true, false)?;
    // Past the countdown.
    for _ in 0..(6.0 * 60.0) as u32 {
        game.advance_for(1.0 / 60.0)?;
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(&out)?);
    use std::io::Write;
    writeln!(
        f,
        "t\tkey\thm7c\thm80\thm84\thmb8\tgainA\tgainB\tf8\td0\tthrottle\tgin0\tgin1\tp4\thybrid\tentry\tcutoff"
    )?;
    let mut t = 0.0f32;
    for _ in 0..2 {
        for (secs, on) in [(hold, true), (rel, false)] {
            if on {
                game.platform.keys.insert(KeyCode::ArrowUp);
            } else {
                game.platform.keys.remove(&KeyCode::ArrowUp);
            }
            for _ in 0..(secs * 60.0) as u32 {
                game.advance_for(1.0 / 60.0)?;
                t += 1.0 / 60.0;
                let Some(a) = game.audio.as_ref() else { continue };
                let Some((entry, h, min)) = a.engine.as_ref() else { continue };
                let level0 = a.levels.level(0, 0);
                let (_, bytes) = h.voices(level0, *min);
                let p4 = h.abk_block_fx(level0, a.reverb.out[2], a.reverb.out[3])[4];
                writeln!(
                    f,
                    "{t:.3}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{:.3}\t{:.1}\t{:.3}\t{:.1}\t{}\t{}\t{p4}\t{}\t{entry}\t{}",
                    on as u8,
                    h.out[0],
                    h.out[1],
                    h.out[2],
                    h.out[3],
                    h.gain_a,
                    h.gain_b,
                    h.rpm_map,
                    h.d0,
                    h.eng_throttle,
                    bytes[0],
                    bytes[1],
                    h.rec80().hybrid as u8,
                    h.gin_cutoff(),
                )?;
            }
        }
    }
    game.platform.keys.remove(&KeyCode::ArrowUp);
    // NFSU2_AUDIO_WAV: the drive's sound (the last NFSU2_LIFT_HOLD + NFSU2_LIFT_REL twice of it are the rows).
    match debug_env().audio_wav.clone() {
        Some(path) => crate::dev::audio_capture::write_audio_capture(&path)?,
        None => *AUDIO_CAPTURE.lock().unwrap() = None,
    }
    println!("lift: wrote {out}");
    Ok(())
}
