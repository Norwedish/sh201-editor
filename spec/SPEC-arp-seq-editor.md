# Spec: Arpeggio pattern editor — V2

Status: approved by the owner on 2026-12-21; the grid became a piano roll on 2026-12-29, at the owner's request

Module id: `arp-seq-editor` (`spec/capability-map.md`). It builds on V1 (`spec/SPEC.md`) and sits next to the randomizer (`spec/SPEC-randomizer.md`). It inherits their tech stack, commands, code style, testing strategy and boundaries; this spec names only what it adds or changes.

## Objective

Each SH-201 patch holds one arpeggio style: a grid of up to 32 steps × 16 pitches, which the arpeggiator plays (Owner's Manual, "About arpeggio styles", p. 67). The synth cannot edit it from its panel; Roland's own editor was the only way. This module lets the user draw that grid in the editor, hear it at once while the arpeggiator runs, and keep it with the patch through WRITE or the library.

Users: SH-201 owners, starting with the project owner.

### The owner's choices (2026-12-21)

- **Where:** the PATTERN button in the panel's Arpeggio section, a disabled placeholder since V1, opens a window over the panel, as RANDOM does.
- **Editing a cell:**
  - a click turns a cell on or off (On and Rest);
  - dragging up or down on an On cell changes its velocity;
  - Shift-click makes a Tie.
- **Sending:** live, cell by cell. Each change goes to the temporary patch at once, through V1's paced write queue, as a knob's does.
- **Extras in this version:**
  - Clear, and shifting the pattern a step left or right;
  - Undo and Redo of grid changes;
  - starting patterns: up and down, chord stabs, octave bass, and empty;
  - a random pattern, with a density, the number of pitches that take part, a scale and a range.
- **Undo:** a history of its own, apart from RANDOM's.
- **Original Note:** at first each row showed its Original Note in a list; since 2026-12-29 a piano keyboard that scrolls takes its place on the left of the grid (the owner's request while trying Checkpoint G2).
- **End Step:** a starting pattern sets End Step to its own length (answered on 2026-12-21).
- **Hardware check:** one short check on the SH-201 at the end: edit a pattern while the arpeggiator runs, and listen whether Rest, On and Tie are right. This revises the owner's choice of 2026-12-19 not to test the pattern editor on hardware.

## Behaviour

### The data

The MIDI Implementation (v1.00, p. 6) gives each patch 16 Arpeggio Pattern blocks, Note 1 to Note 16, at `10 00 06 00` to `10 00 15 00` for the temporary patch. Each has 66 bytes: 33 values of 0–128, each in two nibbles:
- offset `00`: **Original Note**;
- offsets `02`, `04` … `40`: **Step 1 to Step 32**.

What the values mean is not documented. One of the owner's user patches, read from the SH-201 on 2026-12-21 and kept out of git, shows part of it (`docs/hardware-findings.md`):
- **Original Note:** the rows in use hold MIDI note numbers that rise from Note 1 upward, and the rows not in use hold 128. So 0–127 is the row's note, shown as a note name such as C4, and 128 is OFF: the row is not used.
- **What Original Note does:** that patch's motif is PHRASE, which "plays a phrase based on the pitch of that key" (Owner's Manual, p. 66). The rows' notes, measured from the lowest row's, are the phrase's intervals: "the position of each key you play relative to the lowest-pitched key" (p. 67).
- **A step:** that patch uses only 0 and 127, where 0 plays nothing and 127 plays a note. So 0 is Rest, and 1–127 is On with that velocity. The owner's check on 2026-12-29 confirmed that 128 is Tie, and that other velocities play as such.

Note 1 is the lowest pitch and Note 16 the highest, as in the manual's picture. The editor keeps that order: it lays out the rows from the lowest pitch up. Whether the SH-201 needs that order is not known, and no longer matters, as the editor always writes it. The grid shows all 32 steps. Steps after the patch's End Step (Arpeggio Common, 1–32) are dimmed: the synth does not play them, but they keep their values.

### The window

- **The grid:** a piano roll with a row for each of the 128 MIDI notes, high notes at the top, × 32 columns. It scrolls up and down under the step numbers, and opens at the pattern's notes, or at C4 without any.
  - **On:** a filled cell, whose height or brightness shows its velocity.
  - **Tie:** a bar joined to the cell before it.
  - **Rest:** an empty cell.
- **The piano:** each row's head is a piano key with its note name, marked when its pitch plays. "3 of 16 notes used" shows how many of the synth's 16 rows are taken.
- **From pitches to the synth's rows:**
  - A pitch plays if one of the 16 rows has it as its Original Note and has a step that is not Rest. Rows with the same pitch show as one, and rows that are OFF or have only Rests do not show.
  - A change to a pitch that keeps playing changes only that cell.
  - When a pitch comes or goes, the rows are laid out again: one row per pitch that plays, from Note 1 up, and the others OFF with only Rests. The steps of the other pitches stay as they are.
  - A 17th pitch is refused, with a message.
- **The motif:** with a motif other than PHRASE, the window says that the SH-201 plays the keys held instead of these pitches, with the lowest row for the first key. The owner heard the held keys play with UP (L); which row plays which key is from the Owner's Manual (p. 67).
- **End Step:** a stepper for Arpeggio Common's End Step, the same parameter as in the panel's Arpeggio section.
- **Tools:**
  - Clear;
  - shift left and right by one step, with the step that falls off coming round at the other end, within steps 1 to 32;
  - the starting patterns;
  - Random pattern, with its density and number of pitches;
  - Undo and Redo.
- **Disabled:** without a connection the PATTERN button is disabled, as RANDOM is. The emulator counts as a connection.

### Editing a cell

- **A click:** Rest becomes On at velocity 100, and On or Tie becomes Rest.
- **Dragging up or down** on an On cell changes its velocity, 1–127. The cell shows the value while it moves.
- **Shift-click** on a cell after an On or a Tie of the same pitch makes it a Tie, and Shift-click on a Tie makes it Rest. The first step, or a cell after a Rest, cannot be a Tie.
- **With the keyboard:**
  - the arrow keys move between cells;
  - Space works as a click;
  - Page Up and Page Down change the velocity by 10, and + and − by 1;
  - T works as Shift-click.
  The grid is one focusable widget with a roving focus, and each cell has an accessible name such as "E4, step 5, On, velocity 100".
- **One step for Undo:** a click, a Shift-click, or a whole drag, from press to release.

### Sending to the synth

- **A cell, also with the Original Note of a new highest pitch:** one DT1 of two bytes for each value to its offset in the temporary patch, through V1's write queue (20 ms between writes, and only the newest value of a cell that changes again). During a drag, only the newest velocity goes out. The SH-201 takes these inside a pattern block and plays the change at once (the owner's check).
- **A pitch that comes or goes and moves other rows, Clear, shift, a starting pattern, a random pattern, Undo and Redo:** these change many cells at once. They write the pattern blocks that changed as whole blocks at the store's pace (40 ms apart), and read the temporary patch back, as the randomizer's steps do. A starting pattern changes up to 16 blocks, which takes about 0.7 s.
- **The read-back** keeps the editor truthful. A mismatch is an error, as with the randomizer. The SH-201 takes whole pattern blocks in its temporary patch (the owner's check).
- **The patch:** a change to the grid marks it EDITED, as any change does.

### Starting patterns

Each one replaces the whole grid and is one step for Undo. Each also sets End Step to its length, so it plays as drawn. The rows it uses get the Original Notes C4, E4, G4 and C5 for Notes 1 to 4, and the other rows OFF. Velocities are 100, with the first step of each beat at 120:
- **Up and down:** Notes 1, 2, 3, 4, 3, 2 in turn, one step each: 6 steps.
- **Chord stabs:** Notes 1 to 4 together on steps 1 and 5, each On then Tie, with Rest between: 8 steps.
- **Octave bass:** Note 1 on odd steps and Note 2 on even steps: 8 steps. Note 2 gets C5 instead of E4, an octave above Note 1 (changed during Task 37).
- **Empty:** every cell Rest and every row OFF. End Step stays as it is. Clear, by contrast, keeps the Original Notes.

### Random pattern

- **Density (10–100 %):** about that share of the cells of the pitches that take part, within steps 1 to End Step, become On.
- **Pitches (1–16):** how many pitches take part, one row each; the other rows become Rest and OFF. Every pitch that takes part gets at least one On.
- **Which pitches (the owner's choice, 2026-12-29):** new ones each time, from a scale: minor or major pentatonic, minor, major or chromatic, with a root.
  - **Range:** 1 to 4 octaves around C4, from root to root: with root C, C4–C5, C3–C5, C3–C6 or C2–C6.
  - **The lowest root** always takes part, as the intervals of a phrase are measured from the lowest row.
  - **Fewer pitches:** if the scale has fewer pitches in the range than asked for, all of them take part.
  - **Keep my notes:** the pitches that play now all stay, on new steps. New ones come from the scale only when there are fewer than asked for.
- **Velocities:** random, from 40 to 127.
- **Ties:** an On cell is followed by a Tie with a chance of one in ten.
- **The generator:** the randomizer's seeded generator (`sh201_core::random::Rng`), so a test can repeat a result from its seed.
- **Undo:** a random pattern is one step.

### Undo and Redo

- **Size:** the window's own history keeps the last 50 grid changes, using the randomizer's `History`.
- **What a step holds:** the 16 pattern blocks before and after it, and End Step for starting patterns.
- **Undo and Redo** write the changed blocks back, as a tool does.
- **Clearing:** choosing another patch, WRITE, a restore, Listen and disconnecting clear the history, as RANDOM's.

### What stays the same

- **The randomizer** still never changes the patterns. Its morph keeps the current patch's patterns.
- **The library and backups** already keep the 16 pattern blocks with each patch, so nothing changes there.
- **The panel** keeps the patterns out of its sections; they show only in the PATTERN window.

## Project structure

- **`crates/sh201-core/src/params/pattern.rs` (new):** the pattern block's 33 parameters (`original_note`, `step_01` … `step_32`, two nibbles each, 0–128), and what a step value means (`Cell::Rest`, `On(velocity)`, `Tie`). `params::table` returns them for every pattern block.
- **`crates/sh201-core/src/pattern.rs` (new):** the grid of a patch's 16 blocks, as pure functions:
  - clear;
  - shift left and right;
  - the four starting patterns;
  - the random pattern.
- **`src-tauri/`:** the patterns as parameters the frontend can name, and commands such as:
  - `pattern_set` for one cell or Original Note;
  - `pattern_tool` for clear, shift, a starting pattern, a random pattern, or edits that lay out the rows again;
  - `pattern_undo`, `pattern_redo` and `pattern_history`.

  The tools write through the randomizer's `Session::step`.
- **`src/lib/Pattern.svelte`, `src/lib/PatternRow.svelte` and `src/lib/pattern.ts` (new):** the window, the piano roll and its keyboard handling, and the tools. `src/lib/layout/settings.ts`: the PATTERN button opens the window.
- **`e2e/specs/pattern.e2e.js` (new):** the smoke test against the emulator.

## Testing strategy

- **Unit (`sh201-core`):**
  - each step value reads as the right cell and back, and 0–128 fit in two nibbles at the right offsets;
  - clear, shift and the starting patterns give the grids they should;
  - shifting left then right gives the grid back;
  - a random pattern with a fixed seed stays within End Step, its scale and its range, and its density is close to the one asked for over many seeds.
- **The randomizer's tests:** they still pass, with the pattern parameters left out of its sections.
- **Integration (against the emulator):**
  - a cell change sends one DT1 to the right address;
  - a tool writes only the changed pattern blocks, and the emulator's temporary patch equals the result afterwards;
  - Undo and Redo restore the grid;
  - the history is cleared when another patch is chosen.
- **Vitest:**
  - what a click, a Shift-click and a drag do to a cell;
  - how a pitch that comes or goes lays out the rows, and that a 17th is refused;
  - which cells may be a Tie;
  - the keyboard's moves;
  - the cells' accessible names.
- **Smoke test (`e2e/specs/pattern.e2e.js`):** open PATTERN, click a cell on and see the emulator hold it, apply a starting pattern, Undo, and see the grid back.

## Boundaries

As in V1 and the randomizer, plus:
- **Always:** the editor writes patterns only to the temporary patch. Storing them goes through WRITE or the library.
- **Ask first:** changing the meaning of the step values or of Original Note after the owner's hardware check.
- **Never:** writing a user slot from the pattern window itself.

## Success criteria

- [x] PATTERN opens the window, and the grid shows the temporary patch's 16 patterns as read.
- [x] Clicking, Shift-clicking and dragging edit cells, and so does the keyboard, and each change reaches the emulator's temporary patch.
- [x] Clear, shift, the four starting patterns and the random pattern work, and each is one step for Undo and Redo, through 50 steps.
- [x] The unit, integration, Vitest and smoke tests above pass in CI.
- [x] The grid can be used with the keyboard alone, and its cells have accessible names.
- [x] The owner's check on the hardware: see Open Questions 1 and 2. Done on 2026-12-29.

## Out of scope (deferred)

- **Recording a pattern from the keyboard:** the editor does not play or record notes.
- **A library of patterns of their own,** apart from patches: patches in the library already keep their patterns.
- **Copying one row or one patch's pattern to another:** not asked for. A whole patch can already be copied through the library.
- **Playing notes from the editor** to hear the pattern: the user plays the SH-201's keys.

## Open questions

1. **What the values mean on the hardware:** a patch of the owner's settled Rest (0), On (127) and Original Note (a note, or 128 for OFF); see "The data". The owner's check on 2026-12-29 settled the rest: 128 is Tie, and other velocities play as such. Whether the rows must keep their order was not tried, as the editor always keeps it.
2. **Writes inside the pattern blocks:** answered on 2026-12-29: both work, so the fallback is not needed. The question was whether the SH-201 takes single-parameter DT1s inside a pattern block and plays the change at once, while the arpeggiator runs; and whether it takes whole pattern blocks, which would also answer V1's Listen. If single DT1s do not work, a cell change writes its whole block instead, at the store's pace.
3. **Starting patterns and End Step:** answered on 2026-12-21. The owner agreed that a starting pattern sets End Step to its length, and Undo sets it back.
