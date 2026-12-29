//! The arpeggio pattern editor's backend (V2, `spec/SPEC-arp-seq-editor.md`):
//! the tools the PATTERN window offers, the steps of its history, and the
//! grid of the values the editor knows.

use serde::Deserialize;
use sh201_core::map::{PatchBlock, PatternNote};
use sh201_core::params::pattern::{Cell, OFF, STEPS};
use sh201_core::params::{find, table};
use sh201_core::patch::Patch;
use sh201_core::pattern::{self, Grid, ROWS, Recipe, Shift, Start};
use sh201_core::random::Rng;

use crate::params::{Block, ParamValue};

/// Arpeggio Common's End Step, which the starting patterns set.
const END_STEP: &str = "end_step";

/// A tool of the PATTERN window, as the frontend names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Tool {
    Clear,
    ShiftLeft,
    ShiftRight,
    Start {
        pattern: StartPattern,
    },
    /// `density` 10–100 %, `pitches` 1–16, `root` 0–11 in semitones above C,
    /// `octaves` 1–4; `keep` for the pitches that play now.
    Random {
        density: u8,
        pitches: u8,
        scale: Scale,
        root: u8,
        octaves: u8,
        keep: bool,
    },
    /// Cells and Original Notes together: a pitch that comes or goes on the
    /// piano roll lays out the rows again.
    Edits {
        edits: Vec<Edit>,
    },
}

/// One value of the grid: pattern `note` (1–16), `index` 0 for its Original
/// Note or 1–32 for a step, and the raw value (0–128).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Edit {
    pub note: u8,
    pub index: u8,
    pub value: u16,
}

impl Edit {
    fn fits(self) -> bool {
        PatternNote::new(self.note).is_some()
            && usize::from(self.index) <= STEPS
            && self.value <= OFF
    }

    /// Sets the value. One that does not fit changes nothing.
    fn write_into(self, grid: &mut Grid) {
        let row = usize::from(self.note)
            .checked_sub(1)
            .and_then(|index| grid.rows.get_mut(index));
        let Some(row) = row else { return };
        match usize::from(self.index).checked_sub(1) {
            None => row.note = self.value.min(OFF),
            Some(step) => {
                if let (Some(cell), Some(value)) =
                    (row.cells.get_mut(step), Cell::from_raw(self.value))
                {
                    *cell = value;
                }
            }
        }
    }
}

/// The starting patterns, as the frontend names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StartPattern {
    UpAndDown,
    ChordStabs,
    OctaveBass,
    Empty,
}

/// The random pattern's scales, as the frontend names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Scale {
    Major,
    Minor,
    MajorPentatonic,
    MinorPentatonic,
    Chromatic,
}

impl From<Scale> for pattern::Scale {
    fn from(scale: Scale) -> Self {
        match scale {
            Scale::Major => Self::Major,
            Scale::Minor => Self::Minor,
            Scale::MajorPentatonic => Self::MajorPentatonic,
            Scale::MinorPentatonic => Self::MinorPentatonic,
            Scale::Chromatic => Self::Chromatic,
        }
    }
}

impl Tool {
    /// Refuses a random pattern's values outside their ranges,    /// and edits outside the grid.
    pub fn check(self) -> Result<Self, String> {
        match self {
            Self::Random { density, .. } if !(10..=100).contains(&density) => {
                Err(format!("the density must be 10 to 100 %, not {density}"))
            }
            Self::Random { pitches, .. } if !(1..=ROWS as u8).contains(&pitches) => {
                Err(format!("the pitches must be 1 to 16, not {pitches}"))
            }
            Self::Random { root, .. } if root > 11 => {
                Err(format!("the root must be 0 to 11, not {root}"))
            }
            Self::Random { octaves, .. } if !(1..=4).contains(&octaves) => {
                Err(format!("the range must be 1 to 4 octaves, not {octaves}"))
            }
            Self::Edits { edits } if !edits.iter().all(|edit| edit.fits()) => {
                Err("an edit is outside the pattern's grid".to_string())
            }
            tool => Ok(tool),
        }
    }

    /// The grid after the tool. `seed` makes a random pattern.
    pub fn apply(self, grid: &Grid, seed: u64) -> Grid {
        match self {
            Self::Clear => grid.cleared(),
            Self::ShiftLeft => grid.shifted(Shift::Left),
            Self::ShiftRight => grid.shifted(Shift::Right),
            Self::Start { pattern } => grid.with_start(match pattern {
                StartPattern::UpAndDown => Start::UpAndDown,
                StartPattern::ChordStabs => Start::ChordStabs,
                StartPattern::OctaveBass => Start::OctaveBass,
                StartPattern::Empty => Start::Empty,
            }),
            Self::Random {
                density,
                pitches,
                scale,
                root,
                octaves,
                keep,
            } => {
                let recipe = Recipe {
                    density,
                    pitches,
                    scale: scale.into(),
                    root,
                    octaves,
                    keep,
                };
                grid.random(&recipe, &mut Rng::new(seed))
            }
            Self::Edits { edits } => {
                let mut changed = *grid;
                for edit in edits {
                    edit.write_into(&mut changed);
                }
                changed
            }
        }
    }
}

/// A step of the pattern history: the grid before and after it. The cell
/// edits of one gesture, a drag from press to release, share a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternStep {
    pub before: Grid,
    pub after: Grid,
    /// The gesture of cell edits, or `None` for a tool.
    pub gesture: Option<u32>,
}

/// `patch` with `grid` in its patterns and End Step. A grid always fits,
/// as its values are kept within their ranges; if one did not, `patch`
/// stays as it is.
pub fn with_grid(patch: &Patch, grid: &Grid) -> Patch {
    let mut changed = patch.clone();
    match grid.write_into(&mut changed) {
        Ok(()) => changed,
        Err(_) => patch.clone(),
    }
}

/// `patch` with the 16 pattern blocks of `from`, for the randomizer's Undo
/// and Redo, which keep the patterns as they are. A value of `from` that
/// does not fit keeps `patch`'s.
pub fn keep_patterns(mut patch: Patch, from: &Patch) -> Patch {
    for note in (1..=16).filter_map(PatternNote::new) {
        let block = PatchBlock::ArpeggioPattern(note);
        for param in table(block) {
            if let Some(value) = from.get(block, param) {
                let _kept_if_it_does_not_fit = patch.set(block, param, value);
            }
        }
    }
    patch
}

/// The grid of the values the editor knows, or `None` before the patterns
/// have been read.
pub fn grid_of(values: &[ParamValue]) -> Option<Grid> {
    let mut patch = Patch::new();
    let mut patterns = false;
    for value in values {
        match value.block {
            Block::Pattern(_) => patterns = true,
            Block::ArpeggioCommon if value.param == END_STEP => {}
            _ => continue,
        }
        let Some(block) = value.block.patch_block() else {
            continue;
        };
        if let Some(param) = find(table(block), value.param) {
            let _skipped_if_it_does_not_fit = patch.set(block, param, value.value);
        }
    }
    patterns.then(|| Grid::of(&patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(number: u8) -> Block {
        Block::Pattern(PatternNote::new(number).unwrap())
    }

    fn value(block: Block, param: &'static str, value: u16) -> ParamValue {
        ParamValue {
            block,
            param,
            value,
        }
    }

    #[test]
    fn tools_have_the_frontends_names() {
        let tool: Tool = serde_json::from_str(r#"{"kind":"shiftLeft"}"#).unwrap();
        assert_eq!(tool, Tool::ShiftLeft);
        let tool: Tool =
            serde_json::from_str(r#"{"kind":"start","pattern":"octaveBass"}"#).unwrap();
        assert_eq!(
            tool,
            Tool::Start {
                pattern: StartPattern::OctaveBass
            }
        );
        let tool: Tool = serde_json::from_str(
            r#"{"kind":"random","density":40,"pitches":4,"scale":"minorPentatonic",
                "root":9,"octaves":2,"keep":true}"#,
        )
        .unwrap();
        assert_eq!(
            tool,
            Tool::Random {
                density: 40,
                pitches: 4,
                scale: Scale::MinorPentatonic,
                root: 9,
                octaves: 2,
                keep: true,
            }
        );
    }

    #[test]
    fn a_random_pattern_outside_its_ranges_is_refused() {
        let random = |density, pitches, root, octaves| {
            Tool::Random {
                density,
                pitches,
                scale: Scale::Major,
                root,
                octaves,
                keep: false,
            }
            .check()
        };
        assert!(random(10, 1, 0, 1).is_ok());
        assert!(random(100, 16, 11, 4).is_ok());
        assert!(random(9, 4, 0, 2).is_err());
        assert!(random(101, 4, 0, 2).is_err());
        assert!(random(50, 0, 0, 2).is_err());
        assert!(random(50, 17, 0, 2).is_err());
        assert!(random(50, 4, 12, 2).is_err());
        assert!(random(50, 4, 0, 0).is_err());
        assert!(random(50, 4, 0, 5).is_err());
        assert!(Tool::Clear.check().is_ok());
    }

    #[test]
    fn edits_set_original_notes_and_steps() {
        let tool: Tool = serde_json::from_str(
            r#"{"kind":"edits","edits":[{"note":2,"index":0,"value":62},
                {"note":2,"index":5,"value":100},{"note":3,"index":32,"value":128}]}"#,
        )
        .unwrap();
        let before = Grid::of(&Patch::new());
        let after = tool.check().unwrap().apply(&before, 1);
        let mut expected = before;
        expected.rows[1].note = 62;
        expected.rows[1].cells[4] = Cell::On(100);
        expected.rows[2].cells[31] = Cell::Tie;
        assert_eq!(after, expected);
    }

    #[test]
    fn edits_outside_the_grid_are_refused() {
        let edits = |note, index, value| {
            Tool::Edits {
                edits: vec![Edit { note, index, value }],
            }
            .check()
        };
        assert!(edits(1, 0, 0).is_ok());
        assert!(edits(16, 32, 128).is_ok());
        assert!(edits(0, 1, 1).is_err());
        assert!(edits(17, 1, 1).is_err());
        assert!(edits(1, 33, 1).is_err());
        assert!(edits(1, 1, 129).is_err());
    }

    #[test]
    fn the_grid_comes_from_the_known_values() {
        assert_eq!(grid_of(&[]), None, "nothing read yet");
        let values = [
            value(note(3), "original_note", 64),
            value(note(3), "step_05", 100),
            value(Block::ArpeggioCommon, "end_step", 12),
            value(Block::Upper, "filter_cutoff", 30),
        ];
        let grid = grid_of(&values).unwrap();
        assert_eq!(grid.rows[2].note, 64);
        assert_eq!(grid.rows[2].cells[4], Cell::On(100));
        assert_eq!(grid.end_step, 12);
    }

    #[test]
    fn a_grid_changes_only_the_patterns_and_end_step() {
        let patch = Patch::new();
        let after = Tool::Start {
            pattern: StartPattern::UpAndDown,
        }
        .apply(&Grid::of(&patch), 1);
        let changed = with_grid(&patch, &after);
        assert_eq!(Grid::of(&changed), after);
        assert_eq!(
            changed.block(PatchBlock::Common),
            patch.block(PatchBlock::Common)
        );
    }

    #[test]
    fn keeping_the_patterns_takes_only_the_pattern_blocks() {
        let empty = Patch::new();
        let mut drawn = with_grid(
            &empty,
            &Tool::Start {
                pattern: StartPattern::ChordStabs,
            }
            .apply(&Grid::of(&empty), 1),
        );
        drawn.set_name("Drawn").unwrap();
        let kept = keep_patterns(empty.clone(), &drawn);
        assert_eq!(Grid::of(&kept).rows, Grid::of(&drawn).rows);
        assert_eq!(Grid::of(&kept).end_step, Grid::of(&empty).end_step);
        assert_eq!(kept.name(), empty.name());
    }
}
