//! Patch Arpeggio Pattern, Note 1 to Note 16 (66 bytes each): the patch's
//! arpeggio style, one block per row of its grid (MIDI Implementation v1.00,
//! p. 6). Each block holds 33 values of 0–128 in two nibbles: the row's
//! Original Note, then Step 1 to Step 32.
//!
//! What the values mean is not documented. One of the owner's patches, read
//! from the SH-201 on 2026-12-21 (`docs/hardware-findings.md`), shows that 0
//! is Rest, 127 is On, an Original Note is a MIDI note and 128 there is OFF.
//! HW-UNVERIFIED: that 128 is Tie, and that velocities other than 127 play as
//! such (`spec/SPEC-arp-seq-editor.md`, Open Question 1).

use super::Display::{NoteOrOff, Step};
use super::{Param, nibbles};

/// The number of steps in a row.
pub const STEPS: usize = 32;

/// An Original Note that is OFF: the row is not used.
pub const OFF: u16 = 128;

/// The raw value of a Rest.
pub const REST: u16 = 0;

/// The raw value of a Tie. HW-UNVERIFIED.
pub const TIE: u16 = 128;

const fn step(id: &'static str, name: &'static str, offset: u8) -> Param {
    nibbles(id, name, offset, 2, 0, 128, Step)
}

/// The parameters of one pattern block: `original_note`, then `step_01` to
/// `step_32`.
pub const PARAMS: &[Param] = &[
    nibbles("original_note", "Original Note", 0x00, 2, 0, 128, NoteOrOff),
    step("step_01", "Step 1", 0x02),
    step("step_02", "Step 2", 0x04),
    step("step_03", "Step 3", 0x06),
    step("step_04", "Step 4", 0x08),
    step("step_05", "Step 5", 0x0A),
    step("step_06", "Step 6", 0x0C),
    step("step_07", "Step 7", 0x0E),
    step("step_08", "Step 8", 0x10),
    step("step_09", "Step 9", 0x12),
    step("step_10", "Step 10", 0x14),
    step("step_11", "Step 11", 0x16),
    step("step_12", "Step 12", 0x18),
    step("step_13", "Step 13", 0x1A),
    step("step_14", "Step 14", 0x1C),
    step("step_15", "Step 15", 0x1E),
    step("step_16", "Step 16", 0x20),
    step("step_17", "Step 17", 0x22),
    step("step_18", "Step 18", 0x24),
    step("step_19", "Step 19", 0x26),
    step("step_20", "Step 20", 0x28),
    step("step_21", "Step 21", 0x2A),
    step("step_22", "Step 22", 0x2C),
    step("step_23", "Step 23", 0x2E),
    step("step_24", "Step 24", 0x30),
    step("step_25", "Step 25", 0x32),
    step("step_26", "Step 26", 0x34),
    step("step_27", "Step 27", 0x36),
    step("step_28", "Step 28", 0x38),
    step("step_29", "Step 29", 0x3A),
    step("step_30", "Step 30", 0x3C),
    step("step_31", "Step 31", 0x3E),
    step("step_32", "Step 32", 0x40),
];

/// The Original Note parameter.
pub fn original_note() -> &'static Param {
    &PARAMS[0]
}

/// The parameter of step `number`, 1–32, or `None` outside that range.
pub fn step_param(number: usize) -> Option<&'static Param> {
    (1..=STEPS).contains(&number).then(|| &PARAMS[number])
}

/// What one step of a row plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// Nothing.
    Rest,
    /// A note with this velocity, 1–127.
    On(u8),
    /// The note before it, held. HW-UNVERIFIED.
    Tie,
}

impl Cell {
    /// The cell a raw step value stands for, or `None` above 128.
    pub fn from_raw(raw: u16) -> Option<Self> {
        match raw {
            REST => Some(Self::Rest),
            TIE => Some(Self::Tie),
            1..=127 => u8::try_from(raw).ok().map(Self::On),
            _ => None,
        }
    }

    /// The raw step value. An On's velocity is kept within 1–127.
    pub fn raw(self) -> u16 {
        match self {
            Self::Rest => REST,
            Self::Tie => TIE,
            Self::On(velocity) => u16::from(velocity.clamp(1, 127)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{Encoding, check_table};

    #[test]
    fn table_covers_a_pattern_block_exactly() {
        check_table(PARAMS, 0x42, 0..0);
        assert_eq!(PARAMS.len(), 33);
    }

    #[test]
    fn every_value_is_two_nibbles_from_0_to_128() {
        for param in PARAMS {
            assert_eq!(param.encoding, Encoding::Nibbles(2), "{}", param.id);
            assert_eq!((param.min, param.max), (0, 128), "{}", param.id);
        }
        assert_eq!(original_note().encode(OFF), Some(vec![0x08, 0x00]));
        assert_eq!(original_note().encode(129), None);
    }

    #[test]
    fn steps_sit_two_bytes_apart_after_the_original_note() {
        assert_eq!(original_note().offset, 0x00);
        assert_eq!(step_param(1).map(|param| param.offset), Some(0x02));
        assert_eq!(step_param(5).map(|param| param.id), Some("step_05"));
        assert_eq!(step_param(32).map(|param| param.offset), Some(0x40));
        assert_eq!(step_param(0), None);
        assert_eq!(step_param(33), None);

        let mut block = [0_u8; 0x42];
        block[0x0A..0x0C].copy_from_slice(&[0x07, 0x0F]);
        assert_eq!(
            step_param(5).and_then(|param| param.read(&block)),
            Some(127)
        );
    }

    #[test]
    fn step_values_read_as_cells_and_back() {
        assert_eq!(Cell::from_raw(0), Some(Cell::Rest));
        assert_eq!(Cell::from_raw(1), Some(Cell::On(1)));
        assert_eq!(Cell::from_raw(127), Some(Cell::On(127)));
        assert_eq!(Cell::from_raw(128), Some(Cell::Tie));
        assert_eq!(Cell::from_raw(129), None);
        for raw in 0..=128 {
            assert_eq!(Cell::from_raw(raw).map(Cell::raw), Some(raw));
        }
        assert_eq!(Cell::On(0).raw(), 1);
        assert_eq!(Cell::On(200).raw(), 127);
    }

    #[test]
    fn values_show_as_the_window_names_them() {
        assert_eq!(original_note().format(60), "C4");
        assert_eq!(original_note().format(0), "C-1");
        assert_eq!(original_note().format(OFF), "OFF");
        let step = step_param(1).expect("exists");
        assert_eq!(step.format(REST), "REST");
        assert_eq!(step.format(100), "100");
        assert_eq!(step.format(TIE), "TIE");
    }
}
