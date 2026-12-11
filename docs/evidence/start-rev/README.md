# The start line's revs

How the throttle reaches the engine on the start line, before the green light, in the original and in
the clone (docs/formats/career-2.md, "Drag gas in neutral"; docs/formats/cars-1.md, "Pedals").

- `drag-countdown-60.tsv` (private): the original under Wine (DXVK), the career's first drag
  (STAGE_1_DRAG_1), the countdown from its first frame (race status 3) at the cave's fixed 1/60 s frames in
  lockstep, the keyboard's throttle key (a real X key press) held about 1 s, let go, pressed again and tapped.
  Per frame: the update's ticks, the raw pedal (input +0x2D4), the gas (+0x20C), the shown rpm (car +0x440),
  the engine's pedal (mover +0x48 → +0x78), the gear and the brake.
- `drag-countdown-30.tsv` (private): the same at fixed 1/30 s frames, up to the green: the gas moves by the
  same 1/s and 1.5/s per second of game time (0.033 and 0.05 a frame).
- `green-held.tsv` (private): the throttle key held from the countdown through the green, the career's first
  circuit and first drag, from two frames before the green to 20 after: for the 11 frames the gearbox is still
  in neutral the resting analog brake (1/255) stays on the input block beside the full gas; from the first
  update that starts in first gear it reads 0.
- `revlog.py` (private): the capture, built on the parity harness's native session, cave and navigator.

Observed: the gas starts at 0.6, climbs 1/60 a frame to 1 and the revs reach the limiter (about 6950 rpm)
in about 0.9 s; let go, the gas falls 0.025 a frame through half travel to 0, with the engine taking it
until it is 0.15 or less, while the brake stays at 1; a press climbs again from where the fall had got to.
The key reaches the game's pedal one or two frames after the press (the X server and Wine's input,
not the game). At rest the raw pedal reads 1/255 through the neutral graph (0.003): an analog channel of
the Wine session, below the engine's 0.15 dead zone.

Tests: `ob-sim` `drive::tests::start_line_gas_matches_native_drag_countdown` replays every frame of the
capture at both rates through the clone's pedal update (within 1e-4), and `start_line_gas_is_not_cut_in_neutral` checks
the same rules without data.

## Countdown length

A countdown-armed capture of the career's first circuit went green about 50 frames later in the clone
(frame 221 at 60 fps) than in the original (frame 171), while the first drag lined up. The gap is the
start scene, not the countdown: each race start draws its scene at random (0x436840 case 0, 0x43C1C0 on
the shared generator; the candidates depend on the track, the racer count and the player's grid slot),
and the countdown step is the scene's own, (mark 1 − mark 2) / 90 (0x437910). That original run played
IntroNis13 (85 frames between the marks: 170 frames of countdown at 60 fps), the clone run, with its player
on grid slot 3, IntroNis26 (111: 222 frames). Neither the scene draw nor the grid slot is reproduced
between the two games in a parity capture (the shared generator is seeded at boot), so the countdown's
length from its first frame is not comparable between two captures unless both played the same scene.
Read the step (race status +0xC) before comparing.

- `countdown-scene.tsv` (private): the original recorded from the start scene's first frame (race status
  2) for the career's first circuit, sprint and drag and a Quick Race circuit (Lap KO): the scene's length
  in game time matches the clone's (mark 2 / 30 s), the countdown's start +0x08 is the world tick of the
  first record with race status 3 (the tick the update passing the cut ends on), and the green is the first
  update that starts three steps or more past it.

What it did show: the clone started the countdown from the tick the cut's update starts from, one scene
update (1/30 s) early, so its green came two 60 fps frames early. Fixed in
`src/bin/game/sim/session/race_scene.rs`; tests in `src/bin/game/tests/countdown_timing.rs` (the start
tick, the four captures' update counts from the cut to the green replayed with their tick patterns, and
the same ticks, start and green at 30, 60, 120 and 200 fps).
