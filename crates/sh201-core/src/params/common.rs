//! Patch Common: 33 bytes, starting with the 12-character patch name.

use std::fmt;

use super::Display::{Choice, Note, Offset, Plain, Switch};
use super::{Param, byte, nibbles};

/// Offset of the patch name.
pub const NAME_OFFSET: usize = 0;
/// Length of the patch name in characters.
pub const NAME_LENGTH: usize = 12;

const PARTS: &[&str] = &["UPPER", "LOWER", "BOTH"];

/// Patch Common parameters after the name (offsets 0C–20).
pub const PARAMS: &[Param] = &[
    byte("level", "Patch Level", 0x0C, 0, 127, Plain),
    byte("tone_balance", "Tone Balance", 0x0D, 1, 127, Offset(64)),
    nibbles("tempo", "Patch Tempo", 0x0E, 3, 5, 300, Plain),
    byte(
        "keyboard_mode",
        "Keyboard Mode",
        0x11,
        0,
        2,
        Choice(&["SINGLE", "DUAL", "SPLIT"]),
    ),
    byte(
        "keyboard_part",
        "Keyboard Part (Single Mode)",
        0x12,
        0,
        1,
        Choice(&["UPPER", "LOWER"]),
    ),
    byte("split_point", "Split Point", 0x13, 21, 108, Note),
    byte(
        "split_arpeggio",
        "Split Arpeggio",
        0x14,
        0,
        2,
        Choice(PARTS),
    ),
    byte(
        "modulation_destination",
        "Modulation Destination",
        0x15,
        0,
        2,
        Choice(PARTS),
    ),
    byte(
        "d_beam_destination",
        "D Beam Destination",
        0x16,
        0,
        2,
        Choice(PARTS),
    ),
    byte(
        "pitch_bend_destination",
        "Pitch Bend Destination",
        0x17,
        0,
        2,
        Choice(PARTS),
    ),
    byte(
        "expression_destination",
        "Expression Destination",
        0x18,
        0,
        2,
        Choice(PARTS),
    ),
    byte("active_expression", "Active Expression", 0x19, 0, 1, Switch),
    byte("arpeggio_switch", "Arpeggio", 0x1A, 0, 1, Switch),
    byte("arpeggio_hold", "Arpeggio Hold", 0x1B, 0, 1, Switch),
    byte("delay_switch", "Delay", 0x1C, 0, 1, Switch),
    byte("reverb_switch", "Reverb", 0x1D, 0, 1, Switch),
    byte(
        "modulation_assign",
        "Modulation Assign",
        0x1E,
        0,
        7,
        Choice(&[
            "OSC1&OSC2",
            "OSC1",
            "OSC2",
            "PW1",
            "PW2",
            "FILTER",
            "AMP",
            "AUDIO-FILTER",
        ]),
    ),
    // The order of the 37 targets is taken as printed in the MIDI Implementation.
    // Hardware session 2 confirmed it at three points: filter cutoff 7,
    // resonance 8, LFO1 rate 17.
    byte(
        "d_beam_assign",
        "D Beam Assign",
        0x1F,
        0,
        36,
        Choice(&[
            "OSC1-PITCH",
            "OSC1-DETUNE",
            "OSC1-PW",
            "OSC2-PITCH",
            "OSC2-DETUNE",
            "OSC2-PW",
            "MIX/MOD-BALANCE",
            "FILTER-CUTOFF",
            "FILTER-RESONANCE",
            "FILTER-CUTOFF-KEYFOLLOW",
            "AMP-LEVEL",
            "AUDIO-FILTER-CUTOFF",
            "AUDIO-FILTER-RESONANCE",
            "PITCH-ENV-A",
            "PITCH-ENV-D",
            "OSC1-PITCH-ENV-DEPTH",
            "OSC2-PITCH-ENV-DEPTH",
            "LFO1-RATE",
            "LFO1-DEPTH1",
            "LFO1-DEPTH2",
            "LFO2-RATE",
            "LFO2-DEPTH1",
            "LFO2-DEPTH2",
            "FILTER-ENV-A",
            "FILTER-ENV-D",
            "FILTER-ENV-S",
            "FILTER-ENV-R",
            "FILTER-ENV-DEPTH",
            "AMP-ENV-A",
            "AMP-ENV-D",
            "AMP-ENV-S",
            "AMP-ENV-R",
            "EFFECTS-DELAY-TIME",
            "EFFECTS-DELAY-DEPTH",
            "EFFECTS-REVERB-TIME",
            "EFFECTS-REVERB-DEPTH",
            "BENDER",
        ]),
    ),
    byte(
        "d_beam_polarity",
        "D Beam Polarity",
        0x20,
        0,
        1,
        Choice(&["NORMAL", "REVERSE"]),
    ),
];

/// Why a patch name was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// Longer than 12 characters; holds the length.
    TooLong(usize),
    /// A character outside printable ASCII.
    NotPrintableAscii(char),
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong(length) => {
                write!(
                    f,
                    "name has {length} characters; the maximum is {NAME_LENGTH}"
                )
            }
            Self::NotPrintableAscii(character) => {
                write!(f, "{character:?} is not a printable ASCII character")
            }
        }
    }
}

impl std::error::Error for NameError {}

/// Encodes a patch name: printable ASCII, at most 12 characters, padded with spaces.
pub fn encode_name(name: &str) -> Result<[u8; NAME_LENGTH], NameError> {
    if let Some(character) = name
        .chars()
        .find(|character| !(' '..='~').contains(character))
    {
        return Err(NameError::NotPrintableAscii(character));
    }
    if name.len() > NAME_LENGTH {
        return Err(NameError::TooLong(name.len()));
    }
    let mut bytes = [b' '; NAME_LENGTH];
    bytes[..name.len()].copy_from_slice(name.as_bytes());
    Ok(bytes)
}

/// Decodes a patch name without its trailing padding. Bytes outside
/// printable ASCII become '?'.
pub fn decode_name(bytes: &[u8]) -> String {
    let name: String = bytes
        .iter()
        .take(NAME_LENGTH)
        .map(|&byte| {
            if (0x20..=0x7E).contains(&byte) {
                char::from(byte)
            } else {
                '?'
            }
        })
        .collect();
    name.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::check_table;

    #[test]
    fn table_covers_patch_common_exactly() {
        check_table(PARAMS, 0x21, 0..NAME_LENGTH);
    }

    #[test]
    fn tempo_is_three_nibbles_at_0e() {
        let tempo = crate::params::find(PARAMS, "tempo").unwrap();
        assert_eq!(tempo.offset, 0x0E);
        assert_eq!(tempo.encoding, crate::params::Encoding::Nibbles(3));
        assert_eq!((tempo.min, tempo.max), (5, 300));
    }

    #[test]
    fn split_point_runs_from_a0_to_c8() {
        let split = crate::params::find(PARAMS, "split_point").unwrap();
        assert_eq!(split.format(split.min), "A0");
        assert_eq!(split.format(split.max), "C8");
    }

    #[test]
    fn names_are_padded_to_12_characters() {
        assert_eq!(encode_name("Test Lead"), Ok(*b"Test Lead   "));
    }

    #[test]
    fn names_longer_than_12_characters_are_rejected() {
        assert_eq!(encode_name("Thirteen chrs"), Err(NameError::TooLong(13)));
    }

    #[test]
    fn names_must_be_printable_ascii() {
        assert_eq!(encode_name("Café"), Err(NameError::NotPrintableAscii('é')));
        assert_eq!(
            encode_name("Tab\there"),
            Err(NameError::NotPrintableAscii('\t'))
        );
    }

    #[test]
    fn decoded_names_drop_trailing_padding() {
        assert_eq!(decode_name(b"Test Lead   "), "Test Lead");
    }

    #[test]
    fn decoding_replaces_bytes_that_are_not_printable() {
        assert_eq!(decode_name(&[b'A', 0x7F, b'B']), "A?B");
    }
}
