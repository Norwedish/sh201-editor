//! Patch Arpeggio Common (8 bytes). The 16 arpeggio pattern blocks are V2.

use super::Display::{Choice, Offset, Plain, ZeroLabel};
use super::{Param, byte, nibbles};

/// Patch Arpeggio Common parameters.
pub const COMMON: &[Param] = &[
    byte(
        "grid",
        "Arpeggio Grid",
        0x00,
        0,
        8,
        Choice(&[
            "04_", "08_", "08L", "08H", "08t", "16_", "16L", "16H", "16t",
        ]),
    ),
    byte(
        "duration",
        "Arpeggio Duration",
        0x01,
        0,
        9,
        Choice(&[
            "30", "40", "50", "60", "70", "80", "90", "100", "120", "FUL",
        ]),
    ),
    byte(
        "motif",
        "Arpeggio Motif",
        0x02,
        0,
        11,
        Choice(&[
            "UP/L",
            "UP/L&H",
            "UP/_",
            "DOWN/L",
            "DOWN/L&H",
            "DOWN/_",
            "UP&DOWN/L",
            "UP&DOWN/L&H",
            "UP&DOWN/_",
            "RANDOM/L",
            "RANDOM/_",
            "PHRASE",
        ]),
    ),
    byte(
        "octave_range",
        "Arpeggio Octave Range",
        0x03,
        61,
        67,
        Offset(64),
    ),
    byte("accent_rate", "Arpeggio Accent Rate", 0x04, 0, 100, Plain),
    byte(
        "velocity",
        "Arpeggio Velocity",
        0x05,
        0,
        127,
        ZeroLabel("REAL"),
    ),
    nibbles("end_step", "Arpeggio End Step", 0x06, 2, 1, 32, Plain),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{Encoding, check_table, find};

    #[test]
    fn table_covers_arpeggio_common_exactly() {
        check_table(COMMON, 0x08, 0..0);
    }

    #[test]
    fn end_step_is_two_nibbles_at_06() {
        let end_step = find(COMMON, "end_step").unwrap();
        assert_eq!(end_step.offset, 0x06);
        assert_eq!(end_step.encoding, Encoding::Nibbles(2));
        assert_eq!((end_step.min, end_step.max), (1, 32));
        assert_eq!(end_step.read(&[0, 0, 0, 0, 0, 0, 0x02, 0x00]), Some(32));
    }

    #[test]
    fn velocity_zero_means_real_velocity() {
        let velocity = find(COMMON, "velocity").unwrap();
        assert_eq!(velocity.format(0), "REAL");
        assert_eq!(velocity.format(100), "100");
    }

    #[test]
    fn octave_range_runs_from_minus_3_to_plus_3() {
        let range = find(COMMON, "octave_range").unwrap();
        assert_eq!(
            (range.format(61), range.format(67)),
            ("-3".into(), "+3".into())
        );
    }
}
