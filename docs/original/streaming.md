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

## Memory: the Track Streaming pool (verified)

* **Size.** When a track loads, 0x57A5B8 picks 0x79DC5C[i] KB: i = 1 in a two-player game (0x89E7C0 = 2), i = 2 on
  the region L4RG, else 0. The table holds **60,000**, 43,000 and 36,000 KB, so a one-player game on Bayview (L4RA)
  has a pool of 61,440,000 bytes (58.6 MB). The size goes to **0x5E4E80** on the streamer 0x88EB00.
* **Allocation.** 0x5E4E80 takes the whole block from the main heap once (bMalloc 0x440820, flags 0x2000) and keeps
  base +0x69C, size +0x6A0; **0x5E4B80** makes it memory pool 1, "Track Streaming" (+0x6A4: a free list of blocks,
  each address +8, size +0x0C, used +0x10).
* **Filling.** **0x5DADC0** walks the wanted sections (+0x29C, count +0x298) and gives each one that is not loaded
  (state +0x0C = 0) a block of its stream size (+0x18) with bMalloc(size, 0x2011): pool 1, best fit, from the top
  of the free block. **0x5DA4B0** rounds every block up to a multiple of 0x80 bytes. A section larger than the
  largest free block (0x43E910 → 0x5DEF10) is not given one: it is counted (+0x28) and stays unloaded until room is
  made. At most two blocks are handed out per call.
* **Other users.** 0x5E8680 lends blocks of the same pool to other code (0x435C98, for requests of 20,000 to
  1,600,000 bytes; count +0x6A8), and 0x5E8790 takes 0x1770-byte blocks; while they hold them the sections have less
  room. Not modelled by Studio: the check uses the whole pool.
* **Observed** (memory reads in the original, free roam on Bayview, docs/evidence/stream-pool/pool.json): the pool is
  61,440,000 bytes at the streamer's base, nothing borrowed; its blocks add up to the size and every used block is a
  multiple of 128 bytes. At the airport 12 sections hold 36,757,248 bytes, after a drive 15 hold 37,500,032 bytes; each
  block is its section's stream size rounded up to 128, and the held sets and bytes are the ones Studio computes for
  that road section. No section was left without a block (+0x28 = 0).

Studio's size check adds each loaded section as the pool holds it (rounded to 0x80) and flags a road section whose
loaded set, with the additions in their sections, is larger than the one-player pool. Every road section of
Bayview loads at most 40,381,056 bytes this way (test `every_loaded_set_of_bayview_fits_the_streaming_pool`), about
two thirds of the pool.
