use super::decode_thread::{Decoding, new_buf, spawn_decoder};
use super::*;

/// Holds the music manager off after a song or score piece that failed to
/// play (a corrupt stream ends at once; a missing archive never starts), so
/// a broken archive stays quiet instead of picking again every tick (no
/// native counterpart). Timed on the lines' clock ([`LineClock`]: the
/// mixer frames the game hands per tick), so the next pick falls on the
/// same tick at any display rate.
#[derive(Default)]
pub(super) struct Backoff {
    /// Since when it holds.
    since: Option<LineStamp>,
}

impl Backoff {
    /// A piece that ended sooner than this (s) never really played.
    const SHORTEST: f32 = 1.0;
    /// How long a failure holds the manager off (s).
    const HOLD: f32 = 5.0;

    pub(super) fn fail(&mut self, now: LineStamp) {
        self.since = Some(now);
    }

    /// A piece started at `since` is over at `now`: a failure if it was short.
    pub(super) fn ended(&mut self, since: LineStamp, now: LineStamp) {
        if since.secs_to(now) < Self::SHORTEST {
            self.fail(now);
        }
    }

    pub(super) fn held(&self, now: LineStamp) -> bool {
        self.since.is_some_and(|s| s.secs_to(now) < Self::HOLD)
    }
}

impl Streams {
    /// Start song `i` (0x47AF90); its caption.
    pub fn play_song(&mut self, mixer: &Mixer, i: usize) -> Option<Caption> {
        let (Some(viv), Some(mpf)) = (self.viv.clone(), self.mpf.clone()) else {
            super::music_log::not_started(
                &format!("EA Trax song {i}"),
                "no music files (see the music line at the start)",
            );
            self.backoff.fail(self.line_now());
            return None;
        };
        if mpf.song_sample(i).is_none() {
            super::music_log::not_started(&format!("EA Trax song {i}"), "pfdata/MusicSFx.mpf has no stream for it");
            self.backoff.fail(self.line_now());
            return None;
        }
        self.stop_song(mixer);
        let buf = new_buf();
        // The decoder holds the buffer's only other strong count (it stops
        // once the song is dropped, `music::decode_sample`).
        let b = Decoding(buf.clone());
        // Always on a thread, also offline: the song decodes progressively
        // and nothing in the game reads its progress (only whether its
        // track still plays, which the mixer decides; the offline pump
        // waits for the samples it needs, `Mixer::pump`). Live, spread
        // over the song's playing time (`music::Pace`).
        let pace = (!mixer.is_offline()).then_some(music::Pace::LIVE);
        spawn_decoder(false, move || {
            let end = match mpf.song_sample(i) {
                Some(s) => music::decode_sample_checked(&viv, &mpf, s, &b.0, pace),
                None => Err(music::DecodeEnd::NoStream),
            };
            super::music_log::decode_ended(&format!("EA Trax song {i}"), end);
        });
        let id = mixer.play_track(buf.clone(), 1.0, 3);
        self.song = Some((i, id, buf));
        self.song_since = Some(self.line_now());
        Some(Caption { song: i })
    }

    /// The player's own songs (`music::own`, opt-in `enh.own_music`): `songs` in playlist order, shuffled with the
    /// profile's Random play mode; None (the default) plays EA Trax as the original. A change stops the song playing,
    /// so the next pick is from the new list.
    pub fn set_own_music(&mut self, mixer: &Mixer, songs: Option<Vec<std::path::PathBuf>>, shuffle: bool) {
        let same = match (&self.own, &songs) {
            (None, None) => true,
            (Some(o), Some(s)) => o.songs == *s && o.shuffle == shuffle,
            _ => false,
        };
        if same {
            return;
        }
        if self.song.is_some() {
            self.stop_song(mixer);
        }
        self.own = songs.map(|s| music::own::Playlist::new(s, shuffle));
    }

    /// Start one of the player's own songs: decoded piece by piece on a decoder thread (inline offline) into the
    /// track's buffer, paced over its playing time as an EA Trax song is (`music::Pace`), never on the game's thread.
    fn play_own(&mut self, mixer: &Mixer, path: std::path::PathBuf, gain: f32) {
        self.stop_song(mixer);
        let buf = new_buf();
        let b = Decoding(buf.clone());
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let pace = (!mixer.is_offline()).then_some(music::Pace::LIVE);
        let file = name.clone();
        spawn_decoder(mixer.is_offline(), move || {
            let started = std::time::Instant::now();
            let mut first = true;
            let mut sink = |rate: u32, ch: usize, s: &[f32]| -> bool {
                let decoded = {
                    let mut t = b.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    if first {
                        t.rate = rate;
                        t.channels = ch;
                        first = false;
                    }
                    t.samples.extend_from_slice(s);
                    (t.samples.len() / ch.max(1)) as f64 / f64::from(rate.max(1))
                };
                // Nobody else holds the buffer: the song was stopped.
                if std::sync::Arc::strong_count(&b.0) == 1 {
                    return false;
                }
                if let Some(pace) = pace {
                    loop {
                        let wait = pace.wait(decoded, started.elapsed().as_secs_f64());
                        if wait <= 0.0 {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_secs_f64(wait.min(0.05)));
                        if std::sync::Arc::strong_count(&b.0) == 1 {
                            return false;
                        }
                    }
                }
                true
            };
            if let Err(e) = music::own::stream(&path, &mut sink) {
                music::own::cannot_play(&file, &e);
            }
        });
        let id = mixer.play_track(buf.clone(), gain, 3);
        self.song = Some((super::OWN_SONG, id, buf));
        self.song_since = Some(self.line_now());
        log::info!("music: {name} (your own music)");
    }

    /// 0x479220 again with the same playlist (the jukebox's exit,
    /// 0x56B25A; a profile load): the pools refill, the positions go back.
    pub fn reset_playlist(&mut self) {
        self.playlist = None;
    }

    /// The title screen (UG_LS_Splash, 0x4A90F0) starts the front end's
    /// music: 0x480C30(−2) → 0x47AC50 state 1 stops the song (0x739320)
    /// and, with −2, makes the next front-end pick song 0
    /// ([`music::Playlist::title_start`], on the next running front-end
    /// frame, once the playlist is built). Only on the change into state 1:
    /// the boot movies and the attract movie before the title leave it.
    pub fn title_music(&mut self, mixer: &Mixer) {
        self.stop_song(mixer);
        self.title_pick = true;
    }

    /// The music object's playlist state (masks, pools, last positions)
    /// as the next pick will find it; none until the first frame that
    /// builds it.
    pub fn playlist(&self) -> Option<&music::Playlist> {
        self.playlist.as_ref()
    }

    pub fn stop_song(&mut self, mixer: &Mixer) {
        self.song_since = None;
        if let Some((_, id, _)) = self.song.take() {
            mixer.stop_track(id);
        }
    }

    pub fn song(&self) -> Option<usize> {
        self.song.as_ref().map(|s| s.0)
    }
    /// The playing song's mixer track: another one once a song is started,
    /// the same song again included.
    pub fn song_track(&self) -> Option<u32> {
        self.song.as_ref().map(|s| s.1)
    }

    /// Each frame (0x482350 → 0x482180 → 0x47B080): the song follows the
    /// music manager's context. Front end ↔ game stops the song (0x481440
    /// → state 2 leaving the game; state 7 as the track load's LOADING
    /// starts), `Paused` holds it and the next running context lets it go
    /// on (state 6), `Stopped` ends it. With no song playing (0x82AFD4 =
    /// −1, the stream ran out or was stopped) the front end and the game
    /// start the next of their playlist (0x46B6F0): a song is never
    /// looped, its end starts the next.
    ///
    /// `zone` is the score's music context (+0xB4: the front end's 0x1C,
    /// in game the Ambience map's at the player car): the score plays in
    /// `Score`, and when the playlist has no song for the side (0x47B080
    /// returns −1, 0x482180 then runs 0x47B260).
    ///
    /// `order` / `random` are the profile's playlist and play mode: when
    /// they differ from the ones the playlist was built from, it is built
    /// again (0x479220 on each jukebox change).
    ///
    /// `levels`: section 0's [EA Trax slot 0, slot 1, score slot 0, slot
    /// 1] (none without a mix map: full scale); `volumes_mb` the
    /// "Volumes" map at the player car (in game).
    #[allow(clippy::too_many_arguments)]
    pub fn music_frame(
        &mut self,
        mixer: &Mixer,
        context: MusicContext,
        order: &[(usize, u8)],
        random: bool,
        zone: u8,
        levels: Option<[i32; 4]>,
        volumes_mb: Option<i32>,
        dt: f32,
    ) -> Option<Caption> {
        self.context = context;
        let pause = |s: &Option<(usize, u32, TrackBuf)>, on: bool| {
            if let Some((_, id, _)) = s {
                mixer.pause_track(*id, on);
            }
        };
        let pause_score = |s: &Option<(u8, usize, u32, TrackBuf)>, on: bool| {
            if let Some((.., id, _)) = s {
                mixer.pause_track(*id, on);
            }
        };
        match context {
            MusicContext::Off | MusicContext::Stopped => {
                self.stop_song(mixer);
                self.stop_score(mixer);
                return None;
            }
            MusicContext::Paused => {
                pause(&self.song, true);
                pause_score(&self.score, true);
                return None;
            }
            // 0x482180 in a drag or drift race: a song playing is
            // ended (0x739320 while +0x14 < 0x1B), the score runs.
            MusicContext::Score | MusicContext::ScoreFrontEnd => {
                let game = context == MusicContext::Score;
                self.stop_song(mixer);
                if self.side.is_some_and(|b| b != game) {
                    self.stop_score(mixer);
                }
                self.side = Some(game);
                pause_score(&self.score, false);
                self.score_frame(mixer, zone, game, levels.map(|l| l[2 + game as usize]), volumes_mb, dt);
                return None;
            }
            MusicContext::FrontEnd | MusicContext::Game | MusicContext::Dyno => {}
        }
        if self.playlist.as_ref().is_none_or(|p| p.order != order || p.random != random) {
            self.playlist = Some(music::Playlist::new(order, random));
        }
        if std::mem::take(&mut self.title_pick)
            && let Some(p) = self.playlist.as_mut()
        {
            p.title_start();
        }
        // EA Trax again: the score ends (0x739320 while +0x14 > 0x1A).
        let side_now = matches!(context, MusicContext::Game | MusicContext::Dyno);
        if self.side.is_some_and(|b| b != side_now) {
            self.stop_score(mixer);
        }
        // Between the front end and the game the song is stopped, not
        // carried over (a pause in between keeps the side it came from).
        let side = side_now;
        if self.side.is_some_and(|b| b != side) {
            self.stop_song(mixer);
        }
        self.side = Some(side);
        pause(&self.song, false);
        // The song's volume each frame (0x482180: the EA Trax object's
        // vtable +0x38(slot 0 front end / 1 game) → +0xBC, 0x46C800(>> 8)).
        let song_gain = levels.map_or(1.0, |l| vol(l[side as usize] >> 8));
        if let Some((_, id, _)) = &self.song
            && mixer.track_playing(*id)
        {
            mixer.set_track_gain(*id, song_gain);
            return None;
        }
        if self.song.is_some()
            && let Some(since) = self.song_since.take()
        {
            self.backoff.ended(since, self.line_now());
        }
        self.song = None;
        if self.backoff.held(self.line_now()) {
            return None;
        }
        // The player's own songs (opt-in) play in EA Trax's place; the EA Trax playlist is not drawn from.
        if let Some(path) = self.own.as_mut().and_then(|o| o.next().map(std::path::Path::to_path_buf)) {
            self.stop_score(mixer);
            self.play_own(mixer, path, song_gain);
            return None;
        }
        // 0x46B6F0 takes the song out of the pool before it plays, so one
        // with no stream is passed over, not tried again each frame.
        // The dyno (race type 8): 0x482180 asks for the race mask, 0x46B6F0
        // then draws from the front end's pool.
        let next = self
            .playlist
            .as_mut()
            .filter(|p| context != MusicContext::Dyno || p.has_songs(true))
            .and_then(|p| crate::audio::collision::with_rng(|rng| p.next(context == MusicContext::Game, rng)));
        if ob_core::env_set!("NFSU2_AUDIO_DEBUG") {
            eprintln!(
                "audio: trax pick {next:?} ({}, {})",
                match context {
                    MusicContext::Game => "game",
                    MusicContext::Dyno => "dyno",
                    _ => "front end",
                },
                if random { "random" } else { "sequential" }
            );
        }
        let Some(next) = next else {
            // No song for this side: the score (0x47B080 → −1 → 0x47B260).
            pause_score(&self.score, false);
            self.score_frame(mixer, zone, side, levels.map(|l| l[2 + side as usize]), volumes_mb, dt);
            return None;
        };
        self.stop_score(mixer);
        let c = self.play_song(mixer, next);
        if let Some((_, id, _)) = &self.song {
            mixer.set_track_gain(*id, song_gain);
            super::music_log::song_started(next, if side { "game" } else { "front end" }, song_gain);
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::LineStamp;

    /// The player's own songs (opt-in): with a list they play where EA Trax would, as their own song index; without
    /// one (the default) nothing of the list is used and no own song starts.
    #[test]
    fn own_songs_play_in_ea_traxs_place_only_when_given() {
        use crate::audio::mixer::Mixer;
        use crate::audio::streams::{MusicContext, OWN_SONG, Streams};
        let s = ob_testkit::Scratch::new("own-music-play");
        let mut wav = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        for v in [16u32, 0x0001_0001, 22050, 44100, 0x0010_0002] {
            wav.extend_from_slice(&v.to_le_bytes());
        }
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(2 * 22050u32).to_le_bytes());
        wav.extend((0..22050).flat_map(|i: i32| (((i % 100) - 50) as i16 * 200).to_le_bytes()));
        let song = s.path().join("a.wav");
        std::fs::write(&song, &wav).unwrap();
        let mixer = Mixer::offline(48_000);
        let mut off = Streams::new(&s.path().join("no-game"));
        off.set_inline_decode(true);
        off.music_frame(&mixer, MusicContext::FrontEnd, &[], false, 0, None, None, 1.0 / 60.0);
        assert_ne!(off.song(), Some(OWN_SONG), "off: no own song");
        let mut st = Streams::new(&s.path().join("no-game"));
        st.set_inline_decode(true);
        st.set_own_music(&mixer, Some(vec![song.clone()]), false);
        st.music_frame(&mixer, MusicContext::FrontEnd, &[], false, 0, None, None, 1.0 / 60.0);
        assert_eq!(st.song(), Some(OWN_SONG));
        // Off again: the own song stops.
        st.set_own_music(&mixer, None, false);
        assert_eq!(st.song(), None);
    }

    #[test]
    fn a_failed_piece_holds_the_manager_off() {
        // On the mixer-frame clock at 48 kHz.
        let at = |s: f64| LineStamp::Frames((s * 48000.0) as u64, 48000);
        let mut b = super::Backoff::default();
        assert!(!b.held(at(0.0)));
        // A piece that ran for a minute is a normal end.
        b.ended(at(0.0), at(60.0));
        assert!(!b.held(at(60.0)));
        // One that ended at once is a failure: held for 5 s from its end.
        b.ended(at(60.0), at(60.005));
        assert!(b.held(at(61.0)) && b.held(at(65.0)));
        assert!(!b.held(at(65.005)) && !b.held(at(66.0)));
    }
}
