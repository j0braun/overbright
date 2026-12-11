# What the original loads and draws from a spot (streaming rules)

Traced in SPEED2.EXE with the decompiler; **verified** means read in the code, **inferred** means not traced.
Studio's streaming check (`ob_studio::streaming`, docs/modding/studio.md "Streaming check") applies these rules.

## The loaded set (verified)

* **0x5E5120** builds the list of section numbers one view loads and marks each through **0x5DACC0** (once per view,
  two views):
  1. the fixed numbers 2500, 2400 and 2600 (0x9C4, 0x960, 0xA28);
  2. the visible list of the view's current road section (the 0x883E98 list whose section equals the view's section,
     +0x8A of the camera object), all of its numbers;
  3. a number from 0x883DE4 when 0x883DE0 is set, and up to four extra numbers of the view (+0x6AC, +0x6AE, +0x6B0,
     +0x6B2), each only when not zero;
  4. per view whose +0xC6 entry is positive: the list 0x5DFF60 builds from the view's entry in the 0x883E90 list or
     the 0x883E80 list, capped at 0x180 numbers.
* **0x5DFF60** adds, for each number it takes from a list, the number plus the detail limit (0x800DFC, 20) when the
  number's letter (number / 100) is A to T and its place (number % 100) is 1 up to the limit. Duplicates are skipped.
* **0x5DACC0** marks a section only when its number is in the stream table (+8 of the 0x50-byte records); it keeps a
  per-view count and the sum of the records' size (+0x18) of the marked sections whose state (+0xC) is below 3.
  In the two-player mode (0x89E7C0 = 2) numbers 2400..2449 and 2500..2549 move up by 0x32.
* **0x5E5310** finds each view's current road section through **0x5E4F30** (the road under the eye, tried on
  rings from the camera's predicted position; falls back to the nearest drivable outline) and counts frames: a
  new section is taken at once only after it has stayed for a frame (counter 1), and a view that had none (-1)
  waits 1000 counts.

## What is drawn (verified, see docs/formats/world.md "Pop-in")

The Z sections 2600 to 2699 that are loaded, then the visible list of the section under the eye, each entry only
when loaded, at most 0x80. A prop streams and draws with its scenery section number; a section is drawn only from
road sections whose list holds it.

## Collision (inferred)

The collision pack of a section is read with the section's other data (a detail twin shares the pack of
section - limit), so a section that is not loaded has no collision. Studio flags a prop whose section a road within
30 m of it does not load as a collision gap. Not observed in the original.

## Memory (open)

The pool the sections are read into, and its size, are not traced; 0x5DACC0 only sums the record sizes per view.
Studio therefore compares a spot's loaded bytes with the largest loaded set the original itself has in the region
and says so; it makes no claim about the original's pool limit.
