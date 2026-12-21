# Spec: Randomizer — V2

Status: approved by the owner on 2026-12-21

Module id: `randomizer` (`spec/capability-map.md`). It builds on V1 (`spec/SPEC.md`), whose tech stack, commands, code style, testing strategy and boundaries it inherits; this spec names only what it adds or changes.

## Objective

A way to find new sounds quickly: the editor makes a patch at random, varies the current one, or morphs between two patches, and the synth plays the result at once. The user keeps what they like with WRITE or in the library, and steps back through the results with Undo.

Users: SH-201 owners, starting with the project owner.

### The owner's choices (2026-12-19)

- **Order:** the randomizer before the arpeggio pattern editor.
- **Where:** a RANDOM button in the top bar opens a window, like LIBRARY and BACKUP. The panel stays visible under it, so the values can be seen changing.
- **Four ways:**
  1. **Random patch:** a whole new patch.
  2. **Variation:** the current patch changed a little or a lot, with an amount.
  3. **Per section, with locks:** only the sections that are not locked change. This applies to all four ways.
  4. **Morph:** a slider between patch A and patch B.
- **Locks:** one per panel section (see "Sections").
- **Kept usable:** a random patch stays within bounds, so it almost always makes a sound (see "Usable bounds").
- **Where the result goes:** to the temporary patch, so the synth plays it and the panel shows it. Nothing is stored in a user slot without WRITE and its confirmation.
- **Undo:** a history of the randomizer's steps, with Undo and Redo, for the current session.
- **Morph sources:** A and B can each be the current patch, a library patch or a user slot of the synth.
- **Morphing values without steps:** choices and switches, such as the waveform, the filter type or a switch, jump halfway. Below 50 % they take A's value, from 50 % on B's.
- **What the history holds:** only the randomizer's steps. Knobs turned by hand between two steps belong to the step after them, so Undo returns to the patch as it was before the randomizer's action.

## Behaviour

### Sections

The locks follow the panel's sections (`src/lib/layout/`). Each lock covers the parameters that its section shows:
- **Patch:** Keyboard (keyboard mode, part, split point, tone balance and patch level).
- **Patch settings:** Delay and Reverb (with the tones' send depths, as the panel groups them), Arpeggio (the arpeggio settings, its switches and the patch tempo) and Controllers.
- **Each tone, upper and lower:** OSC 1, OSC 2, Pitch env, Mix/Mod, Filter, Filter env, Amp, Amp env, Voice, LFO 1 and LFO 2.

That makes 27 locks. By default the tones' sections and the effects take part, while Keyboard, Arpeggio and Controllers are locked: those three change how the patch is played rather than how it sounds (the owner's choice, 2026-12-21).

**Never changed by the randomizer:** the patch name, the system settings, the 16 arpeggio patterns, and EXT IN's audio filter, which is not stored in the patch.

### The four ways

- **Random patch:** every parameter of an unlocked section gets a random value within the usable bounds.
- **Variation:** every parameter of an unlocked section moves from its current value by a random step. The amount, from 1 to 100 %, sets how far it may move.
  - **Values with steps:** up to the amount's share of the parameter's range, for example ±10 % at 10 %.
  - **Choices and switches:** each changes with a chance equal to half the amount, so at 10 % about one in twenty changes.
  - **Bounds:** the results stay within the usable bounds.
- **Morph:** the patch at a position between A and B, from 0 % (A) to 100 % (B).
  - **Values with steps:** they go in a straight line from A's raw value to B's, rounded.
  - **Choices and switches:** they jump at 50 %.
  - **Locked sections:** they keep the current patch's values, not A's or B's.
  - **The result's name:** A's name.
  - **Usable bounds:** they do not apply to a morph, which only blends two patches the user chose.
- **The name:** a random patch and a variation keep the current name. The patch is marked EDITED, as after any change, so choosing another patch asks first, as in V1.

### Usable bounds

These apply to a random patch and to a variation:
- **Loudness:** the AMP level stays above a floor, and so does each audible tone's amp envelope sustain or decay, so that a held note sounds.
- **Filter:** a low-pass filter's cutoff stays above a floor.
- **Timing:** attack and release times stay below a ceiling, so a note starts and stops within a few seconds.
- **Drive:** overdrive stays below a ceiling.

The exact floors and ceilings are worked out in the plan and kept in one table in the code, so they are easy to change. Each value stays within its parameter's range. The owner tries them and asks for changes where they are too strict or too loose (the owner's choice, 2026-12-21).

### Sending to the synth

- **Random patch and variation:** the editor writes the result to the temporary patch at the restore's pace (40 ms between messages, as Listen does). It writes only the blocks that changed, so at most the six blocks of Common, the two tones, Delay, Reverb and Arpeggio Common, which takes about a quarter of a second.
- **While the morph slider moves:** the editor writes the changed parameters as single DT1s through V1's write queue (20 ms between writes, and only the newest value of a parameter that changes again). So the sound follows the slider, as it follows a knob.
- **After each step:** the editor reads the temporary patch back, so the panel shows what the synth plays, as after Listen.

### Undo and Redo

- **What a step is:** each random patch, variation and finished morph (when the slider is let go) is one step. The history holds the patch before and after it.
- **Undo:** it writes the patch from before the step back to the temporary patch. **Redo** writes the step's result again.
- **Size:** the history keeps the last 50 steps.
- **Clearing:** choosing another patch, WRITE, a restore, Listen and disconnecting clear it. The history only makes sense for the patch it started from.
- **Lifetime:** the history lives in memory and is lost when the editor closes.

### Without a connection

- **Disabled:** the RANDOM button is disabled, because there is no temporary patch to write to.
- **The emulator:** it counts as a connection, so everything can be tried without hardware.

## Tech stack

- **No new dependencies.** The random numbers come from a small seeded generator in `sh201-core`, such as SplitMix64, so tests can repeat a result from its seed. The editor seeds it from the clock.

## Project structure

- `crates/sh201-core/src/random.rs` (new):
  - the generator;
  - the sections and their parameters;
  - the usable bounds;
  - `random_patch`, `vary` and `morph`, as pure functions over `Patch`.
- `src-tauri/src/session.rs` and `src-tauri/src/commands.rs`: writing a step to the temporary patch, the history, and commands such as `random_patch`, `vary_patch`, `morph_begin`, `morph_to`, `morph_end`, `random_undo` and `random_redo`.
- `src/lib/Random.svelte` and `src/lib/random.ts` (new): the window, the locks, the amount, the morph's sources and slider, and Undo and Redo.
- `e2e/specs/randomizer.e2e.js` (new): the smoke test against the emulator.

## Code style

As in V1. The usable bounds are data, in one table next to the sections, not constants scattered through the code:

```rust
/// A random value of `param` stays within these raw values.
Bound { param: "amp_level", min: 64, max: 127 },
```

## Testing strategy

- **Unit (`sh201-core`), with fixed seeds:**
  - every result is a valid patch, with every value in its parameter's range;
  - locked sections, the name, the system settings and the arpeggio patterns never change;
  - the usable bounds hold over 10,000 seeds;
  - a variation of 0 % changes nothing, and larger amounts move values further on average;
  - a morph at 0 % is A and at 100 % is B. Values with steps lie between A's and B's, and choices jump at 50 %.
- **Integration (session against the emulator):**
  - a step writes only the changed blocks, and afterwards the emulator's temporary patch equals the result;
  - Undo and Redo restore the patches before and after;
  - the history is cleared when another patch is chosen;
  - the morph slider sends single DT1s through the write queue.
- **Vitest:** the window's logic, such as the locks' defaults, which buttons are enabled, and the amount.
- **Smoke test (`e2e/specs/randomizer.e2e.js`):** open RANDOM, make a random patch, see the panel change, Undo, and see it back.

## Boundaries

As in V1, plus:
- **Always:** the randomizer writes only to the temporary patch. Changing the patch name, the system settings or the arpeggio patterns is a bug.
- **Ask first:** changing the defaults of the locks or the usable bounds after the owner approved them.
- **Never:** writing a user slot from the randomizer itself. Storing a result goes through WRITE or the library, with their confirmations.

## Success criteria

Met on 2026-12-21:
- [x] All four ways work against the emulator, from the RANDOM window: random patch, variation with an amount, morph between each kind of source, and locks per panel section.
- [x] The unit tests above pass, including the usable bounds over 10,000 seeds. The amount runs from 1 %, so there is no variation of 0 %; at 1 % a value moves by one step at most.
- [x] Undo and Redo go back and forward through at least 50 steps, and the panel follows.
- [x] Nothing outside the temporary patch is written, and the name, the system settings and the arpeggio patterns never change (tests). The morph is the one exception the spec makes: its result takes A's name.
- [x] The smoke test passes in CI.
- [x] The owner's check on the hardware: see Open Question 1.

## Out of scope (deferred)

- **Saving a random seed to repeat a result:** the library already keeps what the user likes.
- **Locks for single parameters:** the owner chose locks per section.
- **Randomizing the arpeggio patterns:** these belong with the pattern editor (module `arp-seq-editor`).
- **Undo for knobs turned by hand:** the owner chose a history of the randomizer's steps only.
- **A history that lasts after the editor closes:** the library is for keeping patches.
- **Morphing between more than two patches:** not asked for.

## Open questions

1. **Writing to the temporary patch on the hardware:** whether the SH-201 takes whole blocks written to the temporary patch and plays them is HW-UNVERIFIED. It is the same question as V1's Listen, which was never tried. Block writes to user slots (the restores) and to System Common were verified, and so were single-parameter DT1s to the temporary patch.
   - **The owner's choice (2026-12-21):** one short check on the SH-201 once the randomizer works against the emulator: a random patch, Undo, and a morph, while listening. It writes only to the temporary patch.
   - **Fallback, if blocks do not work:** single-parameter DT1s, which were verified. A full random patch would then take about 3 s at 20 ms per write.
   - **Answered on 2026-12-21:** the SH-201 takes the blocks and plays them; random patch, Undo, Redo, Vary and the morph all worked on the hardware, so the fallback is not needed (`docs/hardware-findings.md`).

Answered on 2026-12-21: the locks' defaults (see "Sections") and how the usable bounds are set (see "Usable bounds").
