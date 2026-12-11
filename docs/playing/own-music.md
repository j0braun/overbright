# Your own music

Overbright can play your own songs where the game would play an EA Trax song. It is off by default (a choice:
every extra is opt-in): then the game plays EA Trax exactly as the original does, and nothing of your music folder
is read.

## Turning it on

- In the game: **Options → Display → Enhancements → Packs → Your Own Music**.
- In the launcher: **Mods → Your own music**.

Both set the same option (`enh.own_music` in the options file). The folder is read when the option is turned on and
at each start with it on; songs added while the game runs play after the next start or after turning the option off
and on again.

## The music folder

Put the songs in the `music` folder inside Overbright's folder ([where that is](platform-dirs.md): on Linux
`~/.local/share/overbright/music`, on Windows `%LOCALAPPDATA%\Overbright\music`). Overbright never writes into it.

Files that play:

| Kind | File endings | What is read |
|---|---|---|
| MP3 | `.mp3` | MPEG-1/2 Layer III, mono or stereo; the encoder's delay and padding (the LAME tag) are not played |
| Ogg Vorbis | `.ogg`, `.oga` | Vorbis in an Ogg file; more than two channels play their first two |
| FLAC | `.flac` | Native FLAC, any bit depth; more than two channels play their first two |
| WAV | `.wav` | PCM 8, 16, 24 or 32-bit, or 32-bit float; mono or stereo; 8,000–192,000 Hz |
| EA audio streams | `.asf`, `.mus`, `.sch`, `.str` | A "SCHl" stream as the game's music and speech are stored (EA-XA, MicroTalk, EALayer3) |

MP3, Ogg Vorbis and FLAC are decoded by Symphonia (pure Rust, MPL-2.0; THIRD-PARTY-NOTICES.md), WAV and the EA
streams by the game's own decoders. A song is decoded a little ahead of where it plays, on the music's own thread,
never while a frame is drawn. A file that cannot be read is skipped with a line in the log (`music: your own song
<file> cannot be played: <why>; the next one plays instead`), and the next song plays a few seconds later. Other
formats (AAC, Opus, WMA) are not read: convert them first.

## The playlist

- Without a playlist file the songs play in the order of their file names (case does not matter).
- With a `playlist.txt` in the folder, its lines give the order: one file name per line; empty lines and lines that
  start with `#` are skipped, and a name that is not in the folder is left out. Songs not named in it do not play.
- The play mode of the EA Trax jukebox (Random or Sequential) also applies here: Random plays the list shuffled,
  each song once before any plays again; Sequential plays it in order. The shuffle does not use the game's random numbers,
  so races play the same with or without your music.

## When your songs play

Where an EA Trax song would play: the menus, free roam and races with the game music on (Options → Audio), and the
dyno. A song is never looped; its end starts the next. The music volumes of the Audio options apply as to EA Trax.
Drag and drift races and the menus' and races' other music (the score) are unchanged, and so are the movies and the
in-engine scenes, which stop the music as in the original (traced: the music manager's contexts,
docs/formats/audio.md). Your songs show no title caption. The EA Trax jukebox
lists EA Trax only; its choices do not change your playlist.

Turning the option on or off stops the song that plays; the next one comes from the new list.
