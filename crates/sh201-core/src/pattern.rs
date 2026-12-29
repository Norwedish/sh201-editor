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
/// The note around which a random pattern's range lies: C4.
const MIDDLE_C: u16 = 60;
const OCTAVE: u16 = 12;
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

    /// Whether the row plays: it is in use, and not all its steps are Rests.
    pub fn plays(&self) -> bool {
        self.in_use() && self.cells.iter().any(|cell| *cell != Cell::Rest)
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

/// The scales a random pattern takes its pitches from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    Major,
    Minor,
    MajorPentatonic,
    MinorPentatonic,
    Chromatic,
}

impl Scale {
    /// The scale's notes in semitones above its root.
    fn semitones(self) -> &'static [u16] {
        match self {
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::MajorPentatonic => &[0, 2, 4, 7, 9],
            Self::MinorPentatonic => &[0, 3, 5, 7, 10],
            Self::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        }
    }
}

/// What a random pattern is made of. Values outside their ranges are kept
/// within them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recipe {
    /// The chance of each cell to be On, 10–100 %.
    pub density: u8,
    /// How many pitches take part, 1–16.
    pub pitches: u8,
    pub scale: Scale,
    /// The scale's root in semitones above C, 0–11.
    pub root: u8,
    /// How far the pitches lie apart at most, 1–4 octaves.
    pub octaves: u8,
    /// Whether the pitches that play now stay.
    pub keep: bool,
}

impl Recipe {
    /// The pitches to choose from, the lowest first: the scale from its root
    /// up to the root `octaves` higher, around C4.
    fn pool(&self) -> Vec<u16> {
        let octaves = u16::from(self.octaves.clamp(1, 4));
        let low = MIDDLE_C - octaves / 2 * OCTAVE + u16::from(self.root.min(11));
        (0..octaves)
            .flat_map(|octave| {
                self.scale
                    .semitones()
                    .iter()
                    .map(move |semitone| low + octave * OCTAVE + semitone)
            })
            .chain([low + octaves * OCTAVE])
            .collect()
    }

    /// The pitches of a new pattern, the lowest first. `kept` are the ones
    /// that stay. Without any, the lowest root takes part, as the SH-201
    /// measures a phrase's intervals from its lowest row.
    fn choose(&self, mut kept: Vec<u16>, rng: &mut Rng) -> Vec<u16> {
        kept.sort_unstable();
        kept.dedup();
        let wanted = usize::from(self.pitches.clamp(1, ROWS as u8));
        let mut pool = self.pool();
        if kept.is_empty() {
            kept.push(pool.remove(0));
        }
        pool.retain(|pitch| !kept.contains(pitch));
        while kept.len() < wanted && !pool.is_empty() {
            let index = rng.between(0, pool.len() as u16 - 1);
            kept.push(pool.swap_remove(usize::from(index)));
        }
        kept.sort_unstable();
        kept
    }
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

    /// A random pattern: the pitches of [`Recipe`], one row each, the lowest
    /// first. Within Step 1 to End Step, each of their cells is On with a
    /// chance of `density` percent, at a velocity of 40–127, and an On
    /// followed by a Rest gets a Tie with a chance of one in ten. Every pitch
    /// gets at least one On. The other rows become Rest and OFF. End Step
    /// stays.
    pub fn random(&self, recipe: &Recipe, rng: &mut Rng) -> Self {
        let density = u16::from(recipe.density.clamp(10, 100));
        let end = self.end_step.clamp(1, STEPS as u16);
        let playing = self.rows.iter().filter(|row| recipe.keep && row.plays());
        let pitches = recipe.choose(playing.map(|row| row.note).collect(), rng);
        let mut grid = Self {
            rows: [Row::BLANK; ROWS],
            end_step: self.end_step,
        };
        for (row, pitch) in grid.rows.iter_mut().zip(pitches) {
            row.note = pitch;
            let cells = &mut row.cells[..usize::from(end)];
            for cell in cells.iter_mut() {
                if rng.between(1, 100) <= density {
                    *cell = random_on(rng);
                }
            }
            if cells.iter().all(|cell| *cell == Cell::Rest) {
                cells[usize::from(rng.between(0, end - 1))] = random_on(rng);
            }
            for step in 1..cells.len() {
                if matches!(cells[step - 1], Cell::On(_))
                    && cells[step] == Cell::Rest
                    && rng.between(1, TIE_CHANCE) == 1
                {
                    cells[step] = Cell::Tie;
                }
            }
        }
        grid
    }
}

/// An On cell of a random pattern.
fn random_on(rng: &mut Rng) -> Cell {
    let velocity = rng.between(RANDOM_VELOCITY.0, RANDOM_VELOCITY.1);
    Cell::On(u8::try_from(velocity).unwrap_or(127))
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

    const RECIPE: Recipe = Recipe {
        density: 60,
        pitches: 5,
        scale: Scale::MinorPentatonic,
        root: 0,
        octaves: 2,
        keep: false,
    };

    fn notes(grid: &Grid) -> Vec<u16> {
        let rows = grid.rows.iter().filter(|row| row.in_use());
        rows.map(|row| row.note).collect()
    }

    #[test]
    fn a_random_pattern_repeats_from_its_seed_and_keeps_to_its_rows_and_steps() {
        let mut grid = sample();
        grid.end_step = 12;
        let first = grid.random(&RECIPE, &mut Rng::new(9));
        assert_eq!(first, grid.random(&RECIPE, &mut Rng::new(9)));
        for seed in 0..1_000 {
            let random = grid.random(&RECIPE, &mut Rng::new(seed));
            assert_eq!(random.end_step, 12);
            for (index, row) in random.rows.iter().enumerate() {
                if index >= 5 {
                    assert_eq!(*row, Row::BLANK, "seed {seed} row {index}");
                    continue;
                }
                assert!(row.plays(), "seed {seed}: a pitch without a note");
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
        }
    }

    #[test]
    fn a_random_pattern_takes_new_pitches_from_its_scale() {
        let recipe = Recipe { root: 2, ..RECIPE };
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..200 {
            let notes = notes(&sample().random(&recipe, &mut Rng::new(seed)));
            assert_eq!(notes.len(), 5);
            assert!(notes.windows(2).all(|pair| pair[0] < pair[1]), "rising");
            assert_eq!(notes[0], 50, "the lowest is the root, D3");
            seen.extend(notes);
        }
        // D minor pentatonic from D3 to D5, all of it.
        let scale = [50, 53, 55, 57, 60, 62, 65, 67, 69, 72, 74];
        assert_eq!(seen.into_iter().collect::<Vec<_>>(), scale);
    }

    #[test]
    fn a_random_patterns_range_lies_around_c4() {
        let ends = |octaves| {
            let pool = Recipe { octaves, ..RECIPE }.pool();
            (pool[0], pool[pool.len() - 1])
        };
        assert_eq!(ends(1), (60, 72));
        assert_eq!(ends(2), (48, 72));
        assert_eq!(ends(3), (48, 84));
        assert_eq!(ends(4), (36, 84));
    }

    #[test]
    fn a_random_pattern_has_no_more_pitches_than_its_scale() {
        let recipe = Recipe {
            pitches: 16,
            octaves: 1,
            ..RECIPE
        };
        let random = sample().random(&recipe, &mut Rng::new(1));
        assert_eq!(notes(&random), [60, 63, 65, 67, 70, 72]);
    }

    #[test]
    fn a_random_pattern_can_keep_the_pitches_that_play() {
        let keep = |pitches| Recipe {
            pitches,
            keep: true,
            ..RECIPE
        };
        let mut grid = sample();
        grid.rows[3].note = 90;
        for seed in 0..100 {
            let same = grid.random(&keep(2), &mut Rng::new(seed));
            assert_eq!(notes(&same), [48, 52, 55], "all three stay, not row 4");
            let more = notes(&grid.random(&keep(6), &mut Rng::new(seed)));
            assert_eq!(more.len(), 6);
            assert!([48, 52, 55].iter().all(|note| more.contains(note)));
        }
        let fresh = grid.cleared().random(&keep(5), &mut Rng::new(1));
        assert_eq!(notes(&fresh).len(), 5, "nothing to keep: new pitches");
    }

    #[test]
    fn a_random_pattern_has_about_the_density_asked_for() {
        for density in [10, 30, 50, 80, 100] {
            let recipe = Recipe {
                density,
                pitches: 16,
                scale: Scale::Chromatic,
                ..RECIPE
            };
            let mut on = 0;
            let mut cells = 0;
            for seed in 0..1_000 {
                let random = sample().random(&recipe, &mut Rng::new(seed));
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
