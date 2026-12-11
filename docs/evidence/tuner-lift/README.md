# Engine sound packs off the throttle: original vs Overbright

Question: with a Car Sound Tuner engine pack, a car whose record plays one recording over another car's AEMS bank
sounds doubled ("the original engine behind the mod", an echo) when the throttle is released. Does the original
play the same voices?

Record used: an engine sound pack's Civic at the Street level (`EngineData/04.ini`: `CAR_02_ENG_MB_EE.abk`,
`GIN_B16A2_Street.gin`, `UseDualGinsu= 0`, AEMSVol 18500, GinsuAccelVol 42500, mixes 0.2 / 0.8 / 0.3 / 0.7,
UnkFloat1 / UnkFloat2 0.6 / 0.4). The original was not given the plugin: the record was written into the
executable's engine record 23 (the Quick Race Peugeot's stock entry, 0x7F0DE0 + 23 · 0x4C) at the title screen,
before the race loads (`scripts/patch_rec.py`; bank pointers taken from record 2), and the pack's recording was put
in the copy under record 23's GIN file name. Overbright read the same record through its Car Sound Tuner reader
(`scripts/CarSoundData/EngineData/23.ini`, the recording beside it).

Drive: Quick Race, first circuit, the Peugeot, automatic; throttle held 7 s, released 5 s, twice.
Original: `scripts/liftpoll.py` (memory reads every ~3 ms, sim clock 4000/s); Overbright: `game --flow lift`
(every 1/60 s update). `gin0` / `gin1`: the GIN voice bytes (CARSFX_PlayerEngine +0x108 / +0x10C in the
original; 0xAAAAAAAA there = the second slot was never created).

| | on the throttle | released |
|---|---|---|
| original, pack record: HM +0x7C / +0x80 / +0x84 | ~5 500 / ~31 000 / 0 (gains 0.29 / 0.71) | 11 366 / 17 407 / 0 (gains 0.600 / 0.400) |
| Overbright, same record | ~5 500 / ~31 000 / 0 (gains 0.29 / 0.71) | 11 366 / 17 407 / 0 (gains 0.600 / 0.400) |
| original, the Peugeot's own record (two recordings) | +0x84 0 | +0x84 up to ~10 000 (the `_DCL` recording) |

Verdict: not native until the recording's cutoff was added. The gains above match, but the original also sets
the GIN voice's cutoff from HM +0xBC (0x470346..0x4704AB: rec80 +0x48 + throttle % · (24000 − rec80 +0x48) · 0.01,
clamped to [+0x48, 24000] and Engine +0x138, ±6000 an update while the gains smooth), and 0x473E60 passes
trunc(+0xBC) to the voice (0x72403E, kind 6 → 0x729EA3 → 0x72D3EC: the library's one-pole low-pass, a = 2·c / 44100,
none from c ≥ 22050). Polled `cutoff` (HM +0xBC): 23920 on the throttle, 500 released, in between at part
throttle, the same in both games after the fix. Before the fix Overbright played the recording unfiltered; with the
CAR event and the accel GIN solo the released recording was 4–7 dB louder than the original's at the same voice
byte (rpm bins 4000–6000: original −25.2 / −26.0 / −27.0 dB, Overbright −21.3 / −18.8 / −22.1 dB); after it −24.1 /
−22.8 / −27.6 dB against the original's −21.7 / −26.1 / −26.3 dB in the second capture (bins with few samples,
1–3 dB both ways). The Car Sound Tuner plugin itself changes no mixing code: it only points the executable's table
reads at its own 100-entry tables and raises the limits to 99, so writing the record into memory is equivalent.

Files: `original-pack.tsv`, `original-vanilla.tsv` (every 10th poll), `clone-pack.tsv` (every 5th update);
`original-cutoff.tsv` and `clone-cutoff.tsv` (the second capture with HM +0xBC as `cutoff`, every 10th / 5th row).
