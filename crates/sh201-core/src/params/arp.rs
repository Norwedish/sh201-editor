//! Patch Arpeggio Common (8 bytes). The 16 arpeggio pattern blocks are in
//! `pattern`.

use super::Display::{Choice, Offset, Plain, ZeroLabel};
use super::{Param, byte, nibbles};

/// Patch Arpeggio Common parameters. Grid, duration and motif read as the
/// Owner's Manual prints them; the MIDI Implementation's labels are 04_ to
/// 16t, 30 to FUL, and UP/L to PHRASE, in the same order.
pub const COMMON: &[Param] = &[
    byte(
        "grid",
        "Arpeggio Grid",
        0x00,
        0,
        8,
        Choice(&[
            "1/4", "1/8", "1/8 L", "1/8 H", "1/12", "1/16", "1/16 L", "1/16 H", "1/24",
        ]),
    ),
    byte(
        "duration",
        "Arpeggio Duration",
        0x01,
        0,
        9,
        Choice(&[
            "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%", "120%", "FUL",
        ]),
    ),
    byte(
        "motif",
        "Arpeggio Motif",
        0x02,
        0,
        11,
        Choice(&[
            "UP (L)",
            "UP (L&H)",
            "UP (-)",
            "DOWN (L)",
            "DOWN (L&H)",
            "DOWN (-)",
            "UP&DOWN (L)",
            "UP&DOWN (L&H)",
            "UP&DOWN (-)",
            "RANDOM (L)",
            "RANDOM (-)",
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
    fn grid_duration_and_motif_read_as_in_the_owners_manual() {
        let label = |id: &str, value: u16| find(COMMON, id).unwrap().format(value);
        assert_eq!(label("grid", 0), "1/4");
        assert_eq!(label("grid", 4), "1/12");
        assert_eq!(label("grid", 7), "1/16 H");
        assert_eq!(label("grid", 8), "1/24");
        assert_eq!(label("duration", 4), "70%");
        assert_eq!(label("duration", 9), "FUL");
        assert_eq!(label("motif", 0), "UP (L)");
        assert_eq!(label("motif", 7), "UP&DOWN (L&H)");
        assert_eq!(label("motif", 10), "RANDOM (-)");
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
