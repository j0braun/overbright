//! The player's own music (opt-in `enh.own_music`, docs/playing/own-music.md): the songs of the `music` folder in
//! Overbright's data folder play where the game would play an EA Trax song (the front end, free roam and races with
//! the game music on, the dyno), in the folder's playlist order. Off (the default) nothing here is read and EA Trax
//! plays exactly as the original.
//!
//! * [`songs`]: the folder's songs in playlist order: the lines of `playlist.txt` when it is there, else every song
//!   file by name.
//! * [`stream`]: a song file decoded piece by piece on the music's decoder thread: MP3, Ogg Vorbis and FLAC through
//!   symphonia (pure Rust, MPL-2.0; only these codecs are built in), WAV (PCM 8/16/24/32-bit or 32-bit float) and
//!   EA audio streams ("SCHl": EA-XA, MicroTalk, EALayer3, as the game's music and speech are stored) through the
//!   game's own decoders; [`decode`] the same into one buffer (tests and tools).
//! * [`Playlist`]: the next song, in order or shuffled (the profile's EA Trax play mode).

use std::path::{Path, PathBuf};

use crate::audio::codec::schl::Pcm;

/// The folder's name in Overbright's data folder.
pub const DIR: &str = "music";
/// The playlist file in it.
pub const PLAYLIST: &str = "playlist.txt";
/// The file endings listed as songs (the content decides how one is read).
pub const EXTENSIONS: [&str; 9] = ["mp3", "ogg", "oga", "flac", "wav", "asf", "mus", "sch", "str"];
/// The largest song file read (a 20-minute stereo WAV at 48 kHz is about 230 MB).
pub const MAX_BYTES: u64 = 512 << 20;

/// Whether `p` has a song file's ending.
pub fn is_song(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// The songs of `folder` in playlist order: `playlist.txt`'s lines (a file name in the folder per line; empty lines
/// and lines starting with `#` are skipped, a name that is not there is left out) when it is there, else every song
/// file of the folder by name (case does not matter). None when the folder cannot be read.
pub fn songs(folder: &Path) -> Option<Vec<PathBuf>> {
    let entries = std::fs::read_dir(folder).ok()?;
    let mut files: Vec<PathBuf> =
        entries.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.is_file() && is_song(p)).collect();
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let Ok(list) = std::fs::read_to_string(folder.join(PLAYLIST)) else { return Some(files) };
    let picked = list
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let name = Path::new(l).file_name()?.to_string_lossy().to_lowercase();
            files.iter().find(|f| f.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == name)).cloned()
        })
        .collect();
    Some(picked)
}

fn u16le(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(o..o + 2)?.try_into().ok()?))
}

fn u32le(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

/// A RIFF/WAVE file's samples: PCM 8, 16, 24 or 32-bit, or 32-bit float (format 1, 3, or 0xFFFE with one of them),
/// one or two channels.
fn wav(d: &[u8]) -> Result<Pcm, String> {
    let mut o = 12;
    let mut fmt = None;
    while o + 8 <= d.len() {
        let id = &d[o..o + 4];
        let size = u32le(d, o + 4).ok_or("cut short")? as usize;
        let body = d.get(o + 8..(o + 8).saturating_add(size).min(d.len())).ok_or("cut short")?;
        match id {
            b"fmt " => {
                let mut tag = u16le(body, 0).ok_or("short fmt chunk")?;
                if tag == 0xFFFE {
                    tag = u16le(body, 24).ok_or("short fmt chunk")?;
                }
                let ch = u16le(body, 2).ok_or("short fmt chunk")?;
                let rate = u32le(body, 4).ok_or("short fmt chunk")?;
                let bits = u16le(body, 14).ok_or("short fmt chunk")?;
                fmt = Some((tag, ch, rate, bits));
            }
            b"data" => {
                let (tag, ch, rate, bits) = fmt.ok_or("no fmt chunk before the data")?;
                if !(1..=2).contains(&ch) {
                    return Err(format!("{ch} channels (1 or 2 are played)"));
                }
                if !(8_000..=192_000).contains(&rate) {
                    return Err(format!("a rate of {rate} Hz"));
                }
                let samples: Vec<f32> = match (tag, bits) {
                    (1, 8) => body.iter().map(|&b| (f32::from(b) - 128.0) / 128.0).collect(),
                    (1, 16) => {
                        body.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0).collect()
                    }
                    (1, 24) => body
                        .chunks_exact(3)
                        .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0)
                        .collect(),
                    (1, 32) => body
                        .chunks_exact(4)
                        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0)
                        .collect(),
                    (3, 32) => body
                        .chunks_exact(4)
                        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).clamp(-1.0, 1.0))
                        .collect(),
                    _ => return Err(format!("WAV format {tag} with {bits} bits is not read (PCM or 32-bit float)")),
                };
                return Ok(Pcm { rate, channels: ch as u8, samples });
            }
            _ => {}
        }
        o += 8 + size + (size & 1);
    }
    Err("no data chunk".into())
}

/// A song's samples as they are decoded: the rate, the channels (1 or 2) and a piece of interleaved samples in
/// −1..1. The sink answers whether to go on (false: the song was stopped).
pub trait Sink {
    fn piece(&mut self, rate: u32, channels: usize, samples: &[f32]) -> bool;
}

impl<F: FnMut(u32, usize, &[f32]) -> bool> Sink for F {
    fn piece(&mut self, rate: u32, channels: usize, samples: &[f32]) -> bool {
        self(rate, channels, samples)
    }
}

/// The log line for a song that cannot be played: its file and why, for the first 20 such songs of a run
/// (the next song plays a few seconds later).
pub fn cannot_play(file: &str, why: &str) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static LOGGED: AtomicUsize = AtomicUsize::new(0);
    let n = LOGGED.fetch_add(1, Ordering::Relaxed);
    if n < 20 {
        log::warn!(
            "music: your own song {file} cannot be played: {why}; the next one plays instead{}",
            if n == 19 { " (further ones not logged)" } else { "" }
        );
    }
}

/// Whether the file at `path` starts as the game's own formats (WAV, an EA stream) do.
fn own_format(head: &[u8]) -> bool {
    (head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WAVE") || head.starts_with(b"SCHl")
}

/// The song at `path`, decoded piece by piece into `sink` (run on a decoder thread, never on the game's). The
/// reason it cannot be played otherwise; a song the sink stopped is `Ok`.
pub fn stream(path: &Path, sink: &mut dyn Sink) -> Result<(), String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(format!("{size} bytes, over the {MAX_BYTES}-byte limit"));
    }
    let mut head = [0u8; 12];
    let n = {
        use std::io::Read;
        let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
        f.read(&mut head).map_err(|e| e.to_string())?
    };
    if own_format(&head[..n]) {
        let pcm = decode_own(&std::fs::read(path).map_err(|e| e.to_string())?)?;
        let ch = usize::from(pcm.channels);
        // In pieces of about a second, as the other decoders hand theirs.
        let step = (pcm.rate as usize).max(1) * ch;
        for piece in pcm.samples.chunks(step) {
            if !sink.piece(pcm.rate, ch, piece) {
                return Ok(());
            }
        }
        return Ok(());
    }
    stream_symphonia(path, sink)
}

/// MP3, Ogg Vorbis and FLAC through symphonia: the first audio track, packet by packet; more than two channels
/// play their first two.
fn stream_symphonia(path: &Path, sink: &mut dyn Sink) -> Result<(), String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(&e.to_ascii_lowercase());
    }
    let probed = symphonia::default::get_probe()
        // Gapless: the encoder delay and padding an MP3 notes (its LAME tag) are not played.
        .format(&hint, mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())
        .map_err(|_| "not a WAV, MP3, Ogg Vorbis or FLAC file, or an EA audio stream".to_string())?;
    let mut format = probed.format;
    let track =
        format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or("no audio in it")?.clone();
    let mut dec = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("its codec is not read ({e})"))?;
    let mut buf: Option<SampleBuffer<f32>> = None;
    let mut out: Vec<f32> = Vec::new();
    let mut any = false;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => {
                if any {
                    break;
                }
                return Err(format!("cannot be read ({e})"));
            }
        };
        if packet.track_id() != track.id {
            continue;
        }
        let decoded = match dec.decode(&packet) {
            Ok(d) => d,
            // A damaged packet is skipped, as players do.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(format!("cannot be decoded ({e})")),
        };
        let spec = *decoded.spec();
        let ch = spec.channels.count();
        if ch == 0 || !(8_000..=192_000).contains(&spec.rate) {
            return Err(format!("{ch} channels at {} Hz", spec.rate));
        }
        let b = buf.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        if b.capacity() < decoded.capacity() * ch {
            *b = SampleBuffer::new(decoded.capacity() as u64, spec);
        }
        b.copy_interleaved_ref(decoded);
        let keep = ch.min(2);
        out.clear();
        out.extend(b.samples().chunks(ch).flat_map(|f| f[..keep].iter().map(|s| s.clamp(-1.0, 1.0))));
        any |= !out.is_empty();
        if !sink.piece(spec.rate, keep, &out) {
            return Ok(());
        }
    }
    if any { Ok(()) } else { Err("it decoded to no samples".into()) }
}

/// A song file's samples (interleaved, −1..1) in one buffer ([`stream`] collected).
pub fn decode_file(path: &Path) -> Result<Pcm, String> {
    let mut pcm = Pcm::default();
    stream(path, &mut |rate: u32, ch: usize, s: &[f32]| {
        pcm.rate = rate;
        pcm.channels = ch as u8;
        pcm.samples.extend_from_slice(s);
        true
    })?;
    Ok(pcm)
}

/// A WAV file's or an EA stream's samples (interleaved, −1..1), through the game's own decoders.
pub fn decode(d: &[u8]) -> Result<Pcm, String> {
    decode_own(d)
}

fn decode_own(d: &[u8]) -> Result<Pcm, String> {
    let pcm = if d.len() >= 12 && &d[..4] == b"RIFF" && &d[8..12] == b"WAVE" {
        wav(d)?
    } else if d.starts_with(b"SCHl") {
        crate::audio::codec::schl::decode(d).ok_or("an EA audio stream this decoder does not read")?
    } else {
        return Err("not a WAV file or an EA audio stream".into());
    };
    if pcm.samples.is_empty() || pcm.channels == 0 {
        return Err("no samples".into());
    }
    Ok(pcm)
}

/// The next song to play: the playlist in order, or shuffled (each song once before any plays again).
#[derive(Clone, Debug)]
pub struct Playlist {
    pub songs: Vec<PathBuf>,
    pub shuffle: bool,
    order: Vec<usize>,
    at: usize,
    seed: u64,
}

impl Playlist {
    pub fn new(songs: Vec<PathBuf>, shuffle: bool) -> Playlist {
        let mut p = Playlist { songs, shuffle, order: Vec::new(), at: 0, seed: 0x9E37_79B9_7F4A_7C15 };
        p.deal();
        p
    }

    /// A round's order (a shuffle of its own: the game's random numbers are not used, so play stays the same).
    fn deal(&mut self) {
        self.order = (0..self.songs.len()).collect();
        if self.shuffle {
            for i in (1..self.order.len()).rev() {
                self.seed ^= self.seed << 13;
                self.seed ^= self.seed >> 7;
                self.seed ^= self.seed << 17;
                self.order.swap(i, (self.seed % (i as u64 + 1)) as usize);
            }
        }
        self.at = 0;
    }

    /// The next song, None for an empty list.
    pub fn next(&mut self) -> Option<&Path> {
        if self.songs.is_empty() {
            return None;
        }
        if self.at >= self.order.len() {
            self.deal();
        }
        let i = self.order[self.at];
        self.at += 1;
        Some(&self.songs[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav16(rate: u32, ch: u16, s: &[i16]) -> Vec<u8> {
        let mut d = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        d.extend_from_slice(&16u32.to_le_bytes());
        d.extend_from_slice(&1u16.to_le_bytes());
        d.extend_from_slice(&ch.to_le_bytes());
        d.extend_from_slice(&rate.to_le_bytes());
        d.extend_from_slice(&(rate * 2 * u32::from(ch)).to_le_bytes());
        d.extend_from_slice(&(2 * ch).to_le_bytes());
        d.extend_from_slice(&16u16.to_le_bytes());
        d.extend_from_slice(b"data");
        d.extend_from_slice(&(s.len() as u32 * 2).to_le_bytes());
        s.iter().for_each(|v| d.extend_from_slice(&v.to_le_bytes()));
        d
    }

    #[test]
    fn a_wav_decodes_and_other_files_are_refused() {
        let p = decode(&wav16(44100, 2, &[16384, -16384, 0, 32767])).unwrap();
        assert_eq!((p.rate, p.channels), (44100, 2));
        assert_eq!(p.samples, [0.5, -0.5, 0.0, 32767.0 / 32768.0]);
        assert!(decode(b"\xFF\xFB\x90\x00 an mp3 frame").is_err(), "the game's own formats only");
        assert!(decode(&wav16(44100, 6, &[0; 6])).is_err());
        assert!(decode(&wav16(44100, 1, &[])).is_err());
    }

    /// The test tones (made-up audio: 440 Hz left, 660 Hz right, 0.25 s at 11,025 Hz; crates/ob-audio/tests/fixtures).
    fn tone(name: &str) -> std::path::PathBuf {
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/own-music")).join(name)
    }

    /// The power of channel `c` at `hz` (Goertzel).
    fn power(p: &Pcm, c: usize, hz: f32) -> f32 {
        let ch = usize::from(p.channels);
        let k = 2.0 * (2.0 * std::f32::consts::PI * hz / p.rate as f32).cos();
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &x in p.samples.iter().skip(c).step_by(ch) {
            let s0 = x + k * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        s1 * s1 + s2 * s2 - k * s1 * s2
    }

    #[test]
    fn mp3_ogg_vorbis_and_flac_decode_to_their_tones() {
        for name in ["tone.mp3", "tone.ogg", "tone.flac"] {
            let p = decode_file(&tone(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!((p.rate, p.channels), (11025, 2), "{name}");
            let secs = p.samples.len() as f32 / 2.0 / p.rate as f32;
            assert!((0.24..0.35).contains(&secs), "{name}: {secs} s");
            // Left is the 440 Hz tone, right the 660 Hz one.
            let (l4, l6, r4, r6) = (power(&p, 0, 440.0), power(&p, 0, 660.0), power(&p, 1, 440.0), power(&p, 1, 660.0));
            assert!(l4 > 20.0 * l6 && r6 > 20.0 * r4, "{name}: {l4} {l6} {r4} {r6}");
        }
        // FLAC is lossless: the same samples as the tone's own WAV form would give, up to 16-bit rounding.
        let flac = decode_file(&tone("tone.flac")).unwrap();
        assert!(flac.samples.iter().all(|s| s.abs() <= 1.0));
    }

    #[test]
    fn a_file_no_decoder_reads_is_refused_with_a_reason() {
        let s = ob_testkit::Scratch::new("own-music-bad");
        let bad = s.path().join("broken.mp3");
        std::fs::write(&bad, b"this is not audio at all, only words in a file").unwrap();
        let e = decode_file(&bad).unwrap_err();
        assert!(e.contains("not a WAV, MP3, Ogg Vorbis or FLAC file"), "{e}");
        // A stopped song ends the decode early and is no failure.
        let mut pieces = 0;
        stream(&tone("tone.ogg"), &mut |_: u32, _: usize, _: &[f32]| {
            pieces += 1;
            false
        })
        .unwrap();
        assert_eq!(pieces, 1);
    }

    #[test]
    fn the_playlist_file_orders_the_songs_and_without_it_the_names_do() {
        let s = ob_testkit::Scratch::new("own-music");
        let d = s.path();
        for n in ["b.wav", "A.wav", "c.WAV", "notes.txt"] {
            std::fs::write(d.join(n), b"x").unwrap();
        }
        let names = |v: Vec<PathBuf>| {
            v.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>()
        };
        assert_eq!(names(songs(d).unwrap()), ["A.wav", "b.wav", "c.WAV"]);
        std::fs::write(d.join(PLAYLIST), "# my order\nc.wav\n\nmissing.wav\nA.wav\n").unwrap();
        assert_eq!(names(songs(d).unwrap()), ["c.WAV", "A.wav"]);
        assert!(songs(&d.join("nope")).is_none());
    }

    #[test]
    fn a_playlist_plays_each_song_once_per_round() {
        let songs: Vec<PathBuf> = (0..5).map(|i| PathBuf::from(format!("{i}.wav"))).collect();
        let mut inorder = Playlist::new(songs.clone(), false);
        let got: Vec<PathBuf> = (0..7).map(|_| inorder.next().unwrap().to_path_buf()).collect();
        assert_eq!(got[..5], songs[..]);
        assert_eq!(got[5], songs[0]);
        let mut shuffled = Playlist::new(songs.clone(), true);
        let mut round: Vec<PathBuf> = (0..5).map(|_| shuffled.next().unwrap().to_path_buf()).collect();
        round.sort();
        assert_eq!(round, songs);
        assert!(Playlist::new(Vec::new(), true).next().is_none());
    }
}
