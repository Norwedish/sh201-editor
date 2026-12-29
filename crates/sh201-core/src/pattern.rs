//! The arpeggio pattern editor's grid (V2, `spec/SPEC-arp-seq-editor.md`):
//! a patch's 16 pattern rows and its End Step, and the tools that change
//! many cells at once. Every function is pure: it takes a grid and returns
//! a new one.
//!
//! Rows are counted from 0, which is Note 1, the lowest row; steps from 0,
//! which is Step 1.

use crate::map::{PatchBlock, PatternNote};
use crate::params::pattern::{self, Cell, OFF, STEPS};
use crate::params::{Param, arp, find};
use crate::patch::{Patch, PatchError};
use crate::random::Rng;

/// The number of rows: Note 1 to Note 16.
pub const ROWS: usize = 16;

/// The velocity of a cell turned on with a click.
pub const CLICK_VELOCITY: u8 = 100;

/// The velocity of the starting patterns' steps.
const START_VELOCITY: u8 = 100;
/// The velocity of the starting patterns' first step of each beat.
const BEAT_VELOCITY: u8 = 120;
/// A beat's steps in the starting patterns.
const BEAT: usize = 4;
/// The note of the lowest row in use when no row below it has one: C4.
const FIRST_NOTE: u16 = 60;
/// The highest MIDI note.
const TOP_NOTE: u16 = 127;
/// The random pattern's velocities.
const RANDOM_VELOCITY: (u16, u16) = (40, 127);
/// The chance, one in this many, that an On followed by a Rest gets a Tie.
const TIE_CHANCE: u16 = 10;

/// One row of the grid: its Original Note (a MIDI note, or [`OFF`]) and its
/// 32 steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub note: u16,
    pub cells: [Cell; STEPS],
}

impl Row {
    const BLANK: Self = Self {
        note: OFF,
        cells: [Cell::Rest; STEPS],
    };

    /// Whether the row is in use: it has an Original Note.
    pub fn in_use(&self) -> bool {
        self.note != OFF
    }
}

/// Which way the shift moves the steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shift {
    /// Each step one earlier; Step 1 comes round to Step 32.
    Left,
    /// Each step one later; Step 32 comes round to Step 1.
    Right,
}

/// The starting patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Notes 1, 2, 3, 4, 3, 2 in turn: 6 steps.
    UpAndDown,
    /// Notes 1 to 4 together on steps 1 and 5, each On then Tie: 8 steps.
    ChordStabs,
    /// Note 1 on odd steps and Note 2, an octave up, on even steps: 8 steps.
    OctaveBass,
    /// Every cell Rest and every row OFF. End Step stays.
    Empty,
}

/// A patch's arpeggio style: 16 rows, Note 1 first, and End Step (1–32).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Grid {
    pub rows: [Row; ROWS],
    pub end_step: u16,
}

impl Grid {
    /// The grid of a patch. A stored value above 128, which the SH-201 does
    /// not send, reads as Rest or OFF.
    pub fn of(patch: &Patch) -> Self {
        let rows = std::array::from_fn(|index| {
            let Some(block) = row_block(index) else {
                return Row::BLANK;
            };
            let value = |param: &Param| patch.get(block, param);
            let note = value(pattern::original_note())
                .filter(|note| *note <= OFF)
                .unwrap_or(OFF);
            let cells = std::array::from_fn(|step| {
                pattern::step_param(step + 1)
                    .and_then(&value)
                    .and_then(Cell::from_raw)
                    .unwrap_or(Cell::Rest)
            });
            Row { note, cells }
        });
        let end_step = end_step_param()
            .and_then(|param| patch.get(PatchBlock::ArpeggioCommon, param))
            .unwrap_or(STEPS as u16)
            .clamp(1, STEPS as u16);
        Self { rows, end_step }
    }

    /// Writes the grid into a patch: its 16 pattern blocks and End Step.
    /// Nothing else changes.
    pub fn write_into(&self, patch: &mut Patch) -> Result<(), PatchError> {
        for (index, row) in self.rows.iter().enumerate() {
            let Some(block) = row_block(index) else {
                continue;
            };
            patch.set(block, pattern::original_note(), row.note.min(OFF))?;
            for (step, cell) in row.cells.iter().enumerate() {
                if let Some(param) = pattern::step_param(step + 1) {
                    patch.set(block, param, cell.raw())?;
                }
            }
        }
        if let Some(param) = end_step_param() {
            patch.set(
                PatchBlock::ArpeggioCommon,
                param,
                self.end_step.clamp(1, STEPS as u16),
            )?;
        }
        Ok(())
    }

    /// Every cell Rest. The Original Notes and End Step stay.
    pub fn cleared(&self) -> Self {
        let mut grid = *self;
        for row in &mut grid.rows {
            row.cells = [Cell::Rest; STEPS];
        }
        grid
    }

    /// Every row's 32 steps moved by one, the step that falls off coming
    /// round at the other end. A Tie keeps its place after its note, also
    /// when that brings it round to Step 1.
    pub fn shifted(&self, shift: Shift) -> Self {
        let mut grid = *self;
        for row in &mut grid.rows {
            match shift {
                Shift::Left => row.cells.rotate_left(1),
                Shift::Right => row.cells.rotate_right(1),
            }
        }
        grid
    }

    /// Whether a cell may become a Tie: it follows an On or a Tie in its
    /// row. Step 1 may not.
    pub fn may_tie(&self, row: usize, step: usize) -> bool {
        step > 0
            && step < STEPS
            && self
                .rows
                .get(row)
                .is_some_and(|row| matches!(row.cells[step - 1], Cell::On(_) | Cell::Tie))
    }

    /// The notes an Original Note of `row` may have: above the nearest row
    /// in use below it, and below the nearest row in use above it. `None`
    /// if there is no room, or the row does not exist.
    pub fn room(&self, row: usize) -> Option<(u16, u16)> {
        if row >= ROWS {
            return None;
        }
        let below = self.rows[..row].iter().rev().find(|row| row.in_use());
        let above = self.rows[row + 1..].iter().find(|row| row.in_use());
        let low = below.map_or(0, |below| below.note + 1);
        let high = above.map_or(Some(TOP_NOTE), |above| above.note.checked_sub(1));
        high.filter(|high| low <= *high).map(|high| (low, high))
    }

    /// The note a row that is OFF gets when a cell in it is turned on: a
    /// semitone above the nearest row in use below it, or C4 if there is
    /// none, kept within the row's room. `None` if there is no room.
    pub fn first_note(&self, row: usize) -> Option<u16> {
        let (low, high) = self.room(row)?;
        let below = self.rows[..row].iter().rev().find(|row| row.in_use());
        let wanted = below.map_or(FIRST_NOTE, |below| below.note + 1);
        Some(wanted.clamp(low, high))
    }

    /// A starting pattern. It replaces every cell and Original Note, and
    /// sets End Step to its length; Empty keeps End Step.
    pub fn with_start(&self, start: Start) -> Self {
        let mut grid = Self {
            rows: [Row::BLANK; ROWS],
            end_step: self.end_step,
        };
        let notes: &[u16] = match start {
            Start::UpAndDown | Start::ChordStabs => &[60, 64, 67, 72],
            Start::OctaveBass => &[60, 72],
            Start::Empty => &[],
        };
        for (row, note) in grid.rows.iter_mut().zip(notes) {
            row.note = *note;
        }
        let on = |step: usize| {
            Cell::On(if step.is_multiple_of(BEAT) {
                BEAT_VELOCITY
            } else {
                START_VELOCITY
            })
        };
        match start {
            Start::UpAndDown => {
                for (step, row) in [0, 1, 2, 3, 2, 1].into_iter().enumerate() {
                    grid.rows[row].cells[step] = on(step);
                }
                grid.end_step = 6;
            }
            Start::ChordStabs => {
                for row in &mut grid.rows[..4] {
                    for step in [0, 4] {
                        row.cells[step] = on(step);
                        row.cells[step + 1] = Cell::Tie;
                    }
                }
                grid.end_step = 8;
            }
            Start::OctaveBass => {
                for (step, row) in [0, 1].into_iter().cycle().take(8).enumerate() {
                    grid.rows[row].cells[step] = on(step);
                }
                grid.end_step = 8;
            }
            Start::Empty => {}
        }
        grid
    }

    /// A random pattern. Notes 1 to `pitches` (1–16) take part: within Step
    /// 1 to End Step, each of their cells is On with a chance of `density`
    /// percent (10–100), at a velocity of 40–127, and an On followed by a
    /// Rest gets a Tie with a chance of one in ten. A row that takes part
    /// keeps its Original Note if that is above the rows' below it, and
    /// otherwise gets the note of `first_note`. The other rows become Rest
    /// and OFF. End Step stays.
    pub fn random(&self, density: u8, pitches: u8, rng: &mut Rng) -> Self {
        let density = u16::from(density.clamp(10, 100));
        let pitches = usize::from(pitches.clamp(1, ROWS as u8));
        let end = usize::from(self.end_step.clamp(1, STEPS as u16));
        let mut grid = *self;
        for row in &mut grid.rows[pitches..] {
            *row = Row::BLANK;
        }
        let mut highest = None;
        for row in &mut grid.rows[..pitches] {
            if row.in_use() && highest.is_some_and(|highest| row.note <= highest) {
                row.note = OFF;
            } else if row.in_use() {
                highest = Some(row.note);
            }
        }
        for index in 0..pitches {
            if !grid.rows[index].in_use() {
                grid.rows[index].note = grid.first_note(index).unwrap_or(OFF);
            }
            let row = &mut grid.rows[index];
            row.cells = [Cell::Rest; STEPS];
            if !row.in_use() {
                continue;
            }
            for cell in &mut row.cells[..end] {
                if rng.between(1, 100) <= density {
                    let velocity = rng.between(RANDOM_VELOCITY.0, RANDOM_VELOCITY.1);
                    *cell = Cell::On(u8::try_from(velocity).unwrap_or(127));
                }
            }
            for step in 1..end {
                if matches!(row.cells[step - 1], Cell::On(_))
                    && row.cells[step] == Cell::Rest
                    && rng.between(1, TIE_CHANCE) == 1
                {
                    row.cells[step] = Cell::Tie;
                }
            }
        }
        grid
    }
}

/// The pattern block of row `index`, 0 for Note 1.
fn row_block(index: usize) -> Option<PatchBlock> {
    u8::try_from(index + 1)
        .ok()
        .and_then(PatternNote::new)
        .map(PatchBlock::ArpeggioPattern)
}

fn end_step_param() -> Option<&'static Param> {
    find(arp::COMMON, "end_step")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid with Notes 1 to 3 in use (C3, E3, G3), some cells set, and
    /// End Step 16.
    fn sample() -> Grid {
        let mut grid = Grid {
            rows: [Row::BLANK; ROWS],
            end_step: 16,
        };
        for (row, note) in grid.rows.iter_mut().zip([48, 52, 55]) {
            row.note = note;
        }
        grid.rows[0].cells[0] = Cell::On(127);
        grid.rows[0].cells[1] = Cell::Tie;
        grid.rows[1].cells[4] = Cell::On(90);
        grid.rows[2].cells[31] = Cell::On(64);
        grid
    }

    fn count(grid: &Grid, wanted: impl Fn(&Cell) -> bool) -> usize {
        grid.rows
            .iter()
            .flat_map(|row| row.cells.iter())
            .filter(|cell| wanted(cell))
            .count()
    }

    #[test]
    fn a_grid_goes_into_a_patch_and_back() {
        let mut patch = Patch::new();
        let grid = sample();
        grid.write_into(&mut patch).expect("fits");
        assert_eq!(Grid::of(&patch), grid);
    }

    #[test]
    fn writing_a_grid_changes_only_the_patterns_and_end_step() {
        let before = Patch::new();
        let mut patch = before.clone();
        let mut grid = sample();
        grid.end_step = 7;
        grid.write_into(&mut patch).expect("fits");
        for block in PatchBlock::all() {
            match block {
                PatchBlock::ArpeggioPattern(_) => {}
                PatchBlock::ArpeggioCommon => {
                    assert_eq!(patch.block(block)[..6], before.block(block)[..6]);
                    assert_eq!(patch.block(block)[6..8], [0x00, 0x07]);
                }
                _ => assert_eq!(patch.block(block), before.block(block), "{block:?}"),
            }
        }
    }

    #[test]
    fn values_above_128_read_as_rest_and_off() {
        let mut bytes = Patch::new().bytes().to_vec();
        let first_pattern = 0x21 + 0x40 + 0x40 + 0x05 + 0x0A + 0x08;
        bytes[first_pattern..first_pattern + 4].copy_from_slice(&[0x0F, 0x0F, 0x0F, 0x0F]);
        let patch = Patch::from_bytes(&bytes).expect("7-bit");
        let grid = Grid::of(&patch);
        assert_eq!(grid.rows[0].note, OFF);
        assert_eq!(grid.rows[0].cells[0], Cell::Rest);
    }

    #[test]
    fn clear_rests_every_cell_and_keeps_the_notes_and_end_step() {
        let grid = sample();
        let cleared = grid.cleared();
        assert_eq!(count(&cleared, |cell| *cell != Cell::Rest), 0);
        for (row, before) in cleared.rows.iter().zip(&grid.rows) {
            assert_eq!(row.note, before.note);
        }
        assert_eq!(cleared.end_step, 16);
    }

    #[test]
    fn a_shift_comes_round_and_left_then_right_gives_the_grid_back() {
        let grid = sample();
        let right = grid.shifted(Shift::Right);
        assert_eq!(right.rows[0].cells[1], Cell::On(127));
        assert_eq!(right.rows[0].cells[2], Cell::Tie);
        assert_eq!(right.rows[2].cells[0], Cell::On(64), "Step 32 comes round");
        let left = grid.shifted(Shift::Left);
        assert_eq!(left.rows[0].cells[31], Cell::On(127), "Step 1 comes round");
        assert_eq!(left.rows[0].cells[0], Cell::Tie);
        assert_eq!(left.shifted(Shift::Right), grid);
        assert_eq!(right.shifted(Shift::Left), grid);
    }

    #[test]
    fn a_tie_may_follow_only_an_on_or_a_tie() {
        let grid = sample();
        assert!(!grid.may_tie(0, 0), "Step 1");
        assert!(grid.may_tie(0, 1), "after an On");
        assert!(grid.may_tie(0, 2), "after a Tie");
        assert!(!grid.may_tie(0, 3), "after a Rest");
        assert!(!grid.may_tie(16, 1), "no such row");
    }

    #[test]
    fn an_original_note_stays_between_the_rows_in_use() {
        let grid = sample();
        assert_eq!(grid.room(0), Some((0, 51)));
        assert_eq!(grid.room(1), Some((49, 54)));
        assert_eq!(grid.room(3), Some((56, 127)));
        let mut tight = grid;
        tight.rows[2].note = 49;
        assert_eq!(tight.room(1), None, "between C3 and C#3 there is no room");
        assert_eq!(grid.room(16), None);
    }

    #[test]
    fn an_off_row_gets_a_semitone_above_the_row_below_or_c4() {
        let grid = sample();
        assert_eq!(grid.first_note(3), Some(56), "above G3");
        assert_eq!(grid.first_note(9), Some(56), "rows 4 to 9 are OFF too");
        let blank = Grid {
            rows: [Row::BLANK; ROWS],
            end_step: 16,
        };
        assert_eq!(blank.first_note(0), Some(60));
        assert_eq!(blank.first_note(5), Some(60));
        let mut below_c4 = blank;
        below_c4.rows[1].note = 50;
        assert_eq!(below_c4.first_note(0), Some(49), "kept below the row above");
    }

    #[test]
    fn up_and_down_plays_notes_1_2_3_4_3_2() {
        let grid = sample().with_start(Start::UpAndDown);
        assert_eq!(grid.end_step, 6);
        let notes: Vec<_> = grid.rows.iter().map(|row| row.note).collect();
        assert_eq!(notes[..4], [60, 64, 67, 72]);
        assert!(notes[4..].iter().all(|note| *note == OFF));
        for (step, wanted) in [0, 1, 2, 3, 2, 1].into_iter().enumerate() {
            for (index, row) in grid.rows.iter().enumerate() {
                let on = matches!(row.cells[step], Cell::On(_));
                assert_eq!(on, index == wanted, "step {step} row {index}");
            }
        }
        assert_eq!(grid.rows[0].cells[0], Cell::On(120), "the beat");
        assert_eq!(grid.rows[1].cells[1], Cell::On(100));
        assert_eq!(grid.rows[2].cells[4], Cell::On(120), "the next beat");
        assert_eq!(count(&grid, |cell| *cell != Cell::Rest), 6);
    }

    #[test]
    fn chord_stabs_hold_notes_1_to_4_on_steps_1_and_5() {
        let grid = sample().with_start(Start::ChordStabs);
        assert_eq!(grid.end_step, 8);
        for row in &grid.rows[..4] {
            assert_eq!(row.cells[0], Cell::On(120));
            assert_eq!(row.cells[1], Cell::Tie);
            assert_eq!(row.cells[4], Cell::On(120));
            assert_eq!(row.cells[5], Cell::Tie);
        }
        assert_eq!(count(&grid, |cell| *cell != Cell::Rest), 16);
    }

    #[test]
    fn octave_bass_alternates_c4_and_c5() {
        let grid = sample().with_start(Start::OctaveBass);
        assert_eq!(grid.end_step, 8);
        assert_eq!((grid.rows[0].note, grid.rows[1].note), (60, 72));
        assert!(grid.rows[2..].iter().all(|row| !row.in_use()));
        for step in 0..8 {
            assert!(matches!(grid.rows[step % 2].cells[step], Cell::On(_)));
            assert_eq!(grid.rows[(step + 1) % 2].cells[step], Cell::Rest);
        }
        assert_eq!(count(&grid, |cell| *cell != Cell::Rest), 8);
    }

    #[test]
    fn empty_turns_every_row_off_and_keeps_end_step() {
        let mut grid = sample();
        grid.end_step = 12;
        let empty = grid.with_start(Start::Empty);
        assert_eq!(empty.end_step, 12);
        assert!(empty.rows.iter().all(|row| *row == Row::BLANK));
    }

    #[test]
    fn a_random_pattern_repeats_from_its_seed_and_keeps_to_its_rows_and_steps() {
        let mut grid = sample();
        grid.end_step = 12;
        let first = grid.random(50, 5, &mut Rng::new(9));
        assert_eq!(first, grid.random(50, 5, &mut Rng::new(9)));
        for seed in 0..1_000 {
            let random = grid.random(60, 5, &mut Rng::new(seed));
            assert_eq!(random.end_step, 12);
            for (index, row) in random.rows.iter().enumerate() {
                if index >= 5 {
                    assert_eq!(*row, Row::BLANK, "seed {seed} row {index}");
                    continue;
                }
                assert!(row.cells[12..].iter().all(|cell| *cell == Cell::Rest));
                for (step, cell) in row.cells.iter().enumerate() {
                    match cell {
                        Cell::On(velocity) => assert!((40..=127).contains(velocity)),
                        Cell::Tie => assert!(
                            step > 0 && matches!(row.cells[step - 1], Cell::On(_)),
                            "seed {seed}: a Tie after a Rest"
                        ),
                        Cell::Rest => {}
                    }
                }
            }
            let notes: Vec<_> = random.rows[..5].iter().map(|row| row.note).collect();
            assert_eq!(notes, [48, 52, 55, 56, 57], "kept, then a semitone up");
        }
    }

    #[test]
    fn a_random_pattern_gives_every_row_a_pitch_of_its_own() {
        let mut grid = sample();
        for (row, note) in grid.rows.iter_mut().zip([50, 50, 48, 60]) {
            row.note = note;
        }
        let random = grid.random(100, 5, &mut Rng::new(1));
        let notes: Vec<_> = random.rows[..5].iter().map(|row| row.note).collect();
        assert_eq!(notes, [50, 51, 52, 60, 61]);
    }

    #[test]
    fn a_random_pattern_has_about_the_density_asked_for() {
        let grid = Grid {
            rows: [Row::BLANK; ROWS],
            end_step: 16,
        };
        for density in [10, 30, 50, 80, 100] {
            let mut on = 0;
            let mut cells = 0;
            for seed in 0..1_000 {
                let random = grid.random(density, 16, &mut Rng::new(seed));
                on += count(&random, |cell| matches!(cell, Cell::On(_)));
                cells += 16 * 16;
            }
            let share = on as f64 * 100.0 / cells as f64;
            assert!(
                (share - f64::from(density)).abs() <= 5.0,
                "density {density}: {share:.1} %"
            );
        }
    }
}
