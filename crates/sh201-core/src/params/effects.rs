//! Patch Delay (5 bytes) and Patch Reverb (10 bytes).

use super::Display::{Choice, Offset, Plain, Stepped};
use super::{Param, byte};

/// Patch Delay parameters.
pub const DELAY: &[Param] = &[
    byte("time", "Delay Time", 0x00, 0, 127, Plain),
    // Raw 0–98 is −98…+98 % in steps of 2 around 49. The panel sets raw 49–98,
    // which it documents as 0…+98 % (hardware session 2).
    byte(
        "feedback",
        "Delay Feedback",
        0x01,
        0,
        98,
        Stepped {
            offset: 49,
            step: 2,
        },
    ),
    byte(
        "hf_damp",
        "Delay HF Damp",
        0x02,
        0,
        17,
        Choice(&[
            "200 Hz", "250 Hz", "315 Hz", "400 Hz", "500 Hz", "630 Hz", "800 Hz", "1000 Hz",
            "1250 Hz", "1600 Hz", "2000 Hz", "2500 Hz", "3150 Hz", "4000 Hz", "5000 Hz", "6300 Hz",
            "8000 Hz", "BYPASS",
        ]),
    ),
    byte(
        "modulation_rate",
        "Delay Modulation Rate",
        0x03,
        0,
        127,
        Plain,
    ),
    byte(
        "modulation_depth",
        "Delay Modulation Depth",
        0x04,
        0,
        127,
        Plain,
    ),
];

/// Patch Reverb parameters.
pub const REVERB: &[Param] = &[
    byte("time", "Reverb Time", 0x00, 0, 127, Plain),
    // The panel shows 0.0–100 ms; the curve from raw value to milliseconds is not documented.
    byte("pre_delay", "Reverb Pre Delay", 0x01, 0, 125, Plain),
    byte("size", "Reverb Size", 0x02, 0, 7, Offset(-1)),
    byte(
        "high_cut",
        "Reverb High Cut",
        0x03,
        0,
        20,
        Choice(&[
            "160 Hz", "200 Hz", "250 Hz", "320 Hz", "400 Hz", "500 Hz", "640 Hz", "800 Hz",
            "1000 Hz", "1250 Hz", "1600 Hz", "2000 Hz", "2500 Hz", "3200 Hz", "4000 Hz", "5000 Hz",
            "6400 Hz", "8000 Hz", "10000 Hz", "12500 Hz", "BYPASS",
        ]),
    ),
    byte("density", "Reverb Density", 0x04, 0, 127, Plain),
    byte("diffusion", "Reverb Diffusion", 0x05, 0, 127, Plain),
    byte(
        "lf_damp_frequency",
        "Reverb LF Damp Frequency",
        0x06,
        0,
        19,
        Choice(&[
            "50 Hz", "64 Hz", "80 Hz", "100 Hz", "125 Hz", "160 Hz", "200 Hz", "250 Hz", "320 Hz",
            "400 Hz", "500 Hz", "640 Hz", "800 Hz", "1000 Hz", "1250 Hz", "1600 Hz", "2000 Hz",
            "2500 Hz", "3200 Hz", "4000 Hz",
        ]),
    ),
    byte(
        "lf_damp_gain",
        "Reverb LF Damp Gain",
        0x07,
        0,
        36,
        Offset(36),
    ),
    byte(
        "hf_damp_frequency",
        "Reverb HF Damp Frequency",
        0x08,
        0,
        5,
        Choice(&[
            "4000 Hz", "5000 Hz", "6400 Hz", "8000 Hz", "10000 Hz", "12500 Hz",
        ]),
    ),
    byte(
        "hf_damp_gain",
        "Reverb HF Damp Gain",
        0x09,
        0,
        36,
        Offset(36),
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::{check_table, find};

    #[test]
    fn delay_table_covers_the_block() {
        check_table(DELAY, 0x05, 0..0);
    }

    #[test]
    fn reverb_table_covers_the_block() {
        check_table(REVERB, 0x0A, 0..0);
    }

    #[test]
    fn delay_and_reverb_use_their_own_frequency_lists() {
        // The MIDI Implementation lists 3150 Hz for the delay and 3200 Hz for the reverb.
        assert_eq!(find(DELAY, "hf_damp").unwrap().format(12), "3150 Hz");
        assert_eq!(find(DELAY, "hf_damp").unwrap().format(17), "BYPASS");
        assert_eq!(find(REVERB, "high_cut").unwrap().format(13), "3200 Hz");
        assert_eq!(find(REVERB, "high_cut").unwrap().format(20), "BYPASS");
    }

    #[test]
    fn delay_feedback_spans_minus_98_to_plus_98_percent() {
        let feedback = find(DELAY, "feedback").unwrap();
        assert_eq!(feedback.format(0), "-98");
        assert_eq!(feedback.format(49), "0");
        assert_eq!(feedback.format(98), "+98");
    }

    #[test]
    fn reverb_size_shows_1_to_8() {
        let size = find(REVERB, "size").unwrap();
        assert_eq!(size.format(0), "1");
        assert_eq!(size.format(7), "8");
    }

    #[test]
    fn reverb_damp_gain_runs_from_minus_36_to_0_db() {
        let gain = find(REVERB, "lf_damp_gain").unwrap();
        assert_eq!(gain.format(0), "-36");
        assert_eq!(gain.format(36), "0");
    }
}
