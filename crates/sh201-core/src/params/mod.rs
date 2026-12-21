//! Parameter tables, transcribed from the SH-201 MIDI Implementation v1.00.
//!
//! Each table describes one block: where every parameter sits, how it is
//! encoded, its raw range and how the panel shows it.

pub mod arp;
pub mod common;
pub mod effects;
pub mod pattern;
pub mod system;
pub mod tone;

use crate::address::Address;
use crate::map::{PatchBlock, PatchSlot};

/// How a parameter is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// One byte, 0–127.
    Byte,
    /// Split over this many 4-bit nibbles, most significant first
    /// (marked "#" in the MIDI Implementation).
    Nibbles(u8),
}

impl Encoding {
    /// Number of bytes the parameter occupies.
    pub const fn byte_count(self) -> u8 {
        match self {
            Self::Byte => 1,
            Self::Nibbles(count) => count,
        }
    }
}

/// How the panel shows a raw value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    /// The raw value.
    Plain,
    /// The raw value minus an offset, for example −63…+63 for raw 1–127 and offset 64.
    Offset(i16),
    /// (raw − offset) × step, for example −200…+200 in steps of 10.
    Stepped { offset: i16, step: i16 },
    /// OFF or ON.
    Switch,
    /// One label per raw value, starting at the parameter's minimum.
    Choice(&'static [&'static str]),
    /// A MIDI note name, where 60 is C4.
    Note,
    /// A MIDI note name for 0–127, and OFF for 128: an arpeggio pattern's
    /// Original Note.
    NoteOrOff,
    /// An arpeggio pattern's step: REST for 0, TIE for 128, and the
    /// velocity of a note in between.
    Step,
    /// The raw value, except that 0 shows this label.
    ZeroLabel(&'static str),
    /// A stereo position for raw 0–127: L64 to L1, C at 64, then R1 to R63,
    /// as the Owner's Manual prints it.
    Pan,
    /// The frequency of A4 in Hz, for a tuning of (raw − 1024) tenths of a
    /// cent: Master Tune. The Owner's Manual prints its range as 415.30 to
    /// 466.20; the exact top, 100 cents up, is 466.16.
    TuneHz,
}

/// One parameter of a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Param {
    /// Stable identifier, for example `osc1_waveform`.
    pub id: &'static str,
    /// Name shown in the editor.
    pub name: &'static str,
    /// Offset of the first byte inside the block.
    pub offset: u8,
    pub encoding: Encoding,
    /// Lowest raw value.
    pub min: u16,
    /// Highest raw value.
    pub max: u16,
    pub display: Display,
}

impl Param {
    /// Reads the raw value from a block's bytes, or `None` if the block is too short.
    pub fn read(&self, block: &[u8]) -> Option<u16> {
        let start = usize::from(self.offset);
        let bytes = block.get(start..start + usize::from(self.encoding.byte_count()))?;
        match self.encoding {
            Encoding::Byte => bytes.first().map(|&byte| u16::from(byte)),
            Encoding::Nibbles(_) => Some(
                bytes
                    .iter()
                    .fold(0, |value, &nibble| (value << 4) | u16::from(nibble & 0x0F)),
            ),
        }
    }

    /// The bytes that store `value`, or `None` if `value` is outside `min..=max`.
    pub fn encode(&self, value: u16) -> Option<Vec<u8>> {
        if !(self.min..=self.max).contains(&value) {
            return None;
        }
        Some(match self.encoding {
            Encoding::Byte => vec![(value & 0x7F) as u8],
            Encoding::Nibbles(count) => (0..count)
                .rev()
                .map(|index| ((value >> (4 * u16::from(index))) & 0x0F) as u8)
                .collect(),
        })
    }

    /// Formats a raw value the way the panel shows it. Shifted values carry a
    /// sign only when the parameter's range goes below zero.
    pub fn format(&self, value: u16) -> String {
        let shift = |raw: u16, offset: i16, step: i16| {
            (i32::from(raw) - i32::from(offset)) * i32::from(step)
        };
        match self.display {
            Display::Plain => value.to_string(),
            Display::Offset(offset) => {
                with_sign_if(shift(self.min, offset, 1) < 0, shift(value, offset, 1))
            }
            Display::Stepped { offset, step } => with_sign_if(
                shift(self.min, offset, step) < 0,
                shift(value, offset, step),
            ),
            Display::ZeroLabel(label) => {
                if value == 0 {
                    label.to_string()
                } else {
                    value.to_string()
                }
            }
            Display::Switch => if value == 0 { "OFF" } else { "ON" }.to_string(),
            Display::Choice(labels) => value
                .checked_sub(self.min)
                .and_then(|index| labels.get(usize::from(index)))
                .map_or_else(|| "?".to_string(), |label| (*label).to_string()),
            Display::Note => note_name(value),
            Display::NoteOrOff => {
                if value == pattern::OFF {
                    "OFF".to_string()
                } else {
                    note_name(value)
                }
            }
            Display::Step => match value {
                pattern::REST => "REST".to_string(),
                pattern::TIE => "TIE".to_string(),
                velocity => velocity.to_string(),
            },
            Display::Pan => match value.cmp(&64) {
                std::cmp::Ordering::Less => format!("L{}", 64 - value),
                std::cmp::Ordering::Equal => "C".to_string(),
                std::cmp::Ordering::Greater => format!("R{}", value - 64),
            },
            Display::TuneHz => {
                let cents = (f64::from(value) - 1024.0) / 10.0;
                format!("{:.2} Hz", 440.0 * 2_f64.powf(cents / 1200.0))
            }
        }
    }
}

/// Finds a parameter by its id.
pub fn find(table: &'static [Param], id: &str) -> Option<&'static Param> {
    table.iter().find(|param| param.id == id)
}

/// Absolute address of a parameter in a block of a patch.
pub fn address(slot: PatchSlot, block: PatchBlock, param: &Param) -> Address {
    let [a, b, page, _] = slot.block_address(block).bytes();
    Address::masked([a, b, page, param.offset])
}

/// The parameter table of a block. The 16 arpeggio pattern blocks share one.
pub fn table(block: PatchBlock) -> &'static [Param] {
    match block {
        PatchBlock::Common => common::PARAMS,
        PatchBlock::Tone(_) => tone::PARAMS,
        PatchBlock::Delay => effects::DELAY,
        PatchBlock::Reverb => effects::REVERB,
        PatchBlock::ArpeggioCommon => arp::COMMON,
        PatchBlock::ArpeggioPattern(_) => pattern::PARAMS,
    }
}

fn with_sign_if(signed: bool, value: i32) -> String {
    if signed && value > 0 {
        format!("+{value}")
    } else {
        value.to_string()
    }
}

fn note_name(note: u16) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    let octave = i32::from(note / 12) - 1;
    format!("{}{octave}", NAMES[usize::from(note % 12)])
}

/// A one-byte parameter.
pub(crate) const fn byte(
    id: &'static str,
    name: &'static str,
    offset: u8,
    min: u16,
    max: u16,
    display: Display,
) -> Param {
    Param {
        id,
        name,
        offset,
        encoding: Encoding::Byte,
        min,
        max,
        display,
    }
}

/// A parameter stored as `count` nibbles.
pub(crate) const fn nibbles(
    id: &'static str,
    name: &'static str,
    offset: u8,
    count: u8,
    min: u16,
    max: u16,
    display: Display,
) -> Param {
    Param {
        id,
        name,
        offset,
        encoding: Encoding::Nibbles(count),
        min,
        max,
        display,
    }
}

/// Checks a block table: unique ids, valid ranges for each encoding, choice
/// lists that match their range, and every byte of the block covered exactly
/// once by a parameter or by the `reserved` range.
#[cfg(test)]
pub(crate) fn check_table(table: &[Param], block_size: usize, reserved: std::ops::Range<usize>) {
    let mut covered = vec![0_u8; block_size];
    for index in reserved {
        covered[index] += 1;
    }
    let mut ids = std::collections::HashSet::new();
    for param in table {
        assert!(ids.insert(param.id), "duplicate id {}", param.id);
        assert!(param.min <= param.max, "{}: min above max", param.id);
        match param.encoding {
            Encoding::Byte => assert!(param.max <= 127, "{}: byte above 127", param.id),
            Encoding::Nibbles(count) => assert!(
                u32::from(param.max) < 16_u32.pow(u32::from(count)),
                "{}: does not fit {count} nibbles",
                param.id
            ),
        }
        match param.display {
            Display::Choice(labels) => assert_eq!(
                labels.len(),
                usize::from(param.max - param.min) + 1,
                "{}: label count",
                param.id
            ),
            Display::Switch => assert_eq!((param.min, param.max), (0, 1), "{}: switch", param.id),
            _ => {}
        }
        let start = usize::from(param.offset);
        let end = start + usize::from(param.encoding.byte_count());
        assert!(end <= block_size, "{}: outside the block", param.id);
        for count in &mut covered[start..end] {
            *count += 1;
        }
    }
    for (index, count) in covered.iter().enumerate() {
        assert_eq!(*count, 1, "byte {index:#04X} is covered {count} times");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: Param = byte("level", "Level", 0x0C, 0, 127, Display::Plain);
    const TEMPO: Param = nibbles("tempo", "Tempo", 0x0E, 3, 5, 300, Display::Plain);
    const WIDE: Param = nibbles("wide", "Wide", 0x00, 4, 0, 0xFFFF, Display::Plain);

    #[test]
    fn reads_and_encodes_a_byte_parameter() {
        let mut block = [0_u8; 33];
        block[0x0C] = 100;
        assert_eq!(LEVEL.read(&block), Some(100));
        assert_eq!(LEVEL.encode(127), Some(vec![127]));
        assert_eq!(LEVEL.encode(128), None);
    }

    #[test]
    fn nibbled_values_match_the_midi_implementation_examples() {
        // Example 3: the nibbled value 0A 03 09 0D is 41885.
        assert_eq!(WIDE.read(&[0x0A, 0x03, 0x09, 0x0D]), Some(41885));
        // Example 4: 1258 is sent as 00 04 0E 0A.
        assert_eq!(WIDE.encode(1258), Some(vec![0x00, 0x04, 0x0E, 0x0A]));
    }

    #[test]
    fn reads_and_encodes_a_three_nibble_tempo() {
        let mut block = [0_u8; 33];
        block[0x0E..0x11].copy_from_slice(&[0x01, 0x02, 0x0C]);
        assert_eq!(TEMPO.read(&block), Some(300));
        assert_eq!(TEMPO.encode(120), Some(vec![0x00, 0x07, 0x08]));
        assert_eq!(TEMPO.encode(4), None);
    }

    #[test]
    fn reading_past_the_end_of_a_block_is_none() {
        assert_eq!(TEMPO.read(&[0_u8; 0x0F]), None);
    }

    #[test]
    fn formats_values_like_the_panel() {
        let balance = byte("b", "B", 0, 1, 127, Display::Offset(64));
        assert_eq!(balance.format(1), "-63");
        assert_eq!(balance.format(64), "0");
        assert_eq!(balance.format(127), "+63");

        let keyfollow = byte(
            "k",
            "K",
            0,
            44,
            84,
            Display::Stepped {
                offset: 64,
                step: 10,
            },
        );
        assert_eq!(keyfollow.format(44), "-200");
        assert_eq!(keyfollow.format(84), "+200");

        let switch = byte("s", "S", 0, 0, 1, Display::Switch);
        assert_eq!(switch.format(0), "OFF");
        assert_eq!(switch.format(1), "ON");

        let mode = byte(
            "m",
            "M",
            0,
            0,
            2,
            Display::Choice(&["SINGLE", "DUAL", "SPLIT"]),
        );
        assert_eq!(mode.format(2), "SPLIT");
        assert_eq!(mode.format(3), "?");

        let split = byte("n", "N", 0, 21, 108, Display::Note);
        assert_eq!(split.format(21), "A0");
        assert_eq!(split.format(60), "C4");
        assert_eq!(split.format(108), "C8");
    }

    #[test]
    fn shows_a_sign_only_when_the_range_goes_below_zero() {
        let size = byte("size", "Size", 0, 0, 7, Display::Offset(-1));
        assert_eq!(size.format(0), "1");
        let gain = byte("gain", "Gain", 0, 0, 36, Display::Offset(36));
        assert_eq!(gain.format(0), "-36");
        assert_eq!(gain.format(36), "0");
    }

    #[test]
    fn shows_pan_from_left_through_centre_to_right() {
        let pan = byte("p", "P", 0, 0, 127, Display::Pan);
        assert_eq!(pan.format(0), "L64");
        assert_eq!(pan.format(63), "L1");
        assert_eq!(pan.format(64), "C");
        assert_eq!(pan.format(127), "R63");
    }

    #[test]
    fn a_zero_label_replaces_only_zero() {
        let velocity = byte("v", "V", 0, 0, 127, Display::ZeroLabel("REAL"));
        assert_eq!(velocity.format(0), "REAL");
        assert_eq!(velocity.format(1), "1");
    }

    #[test]
    fn every_block_has_a_table() {
        use crate::map::{PatchBlock, PatternNote, Tone};
        assert_eq!(table(PatchBlock::Common).len(), 19);
        assert_eq!(table(PatchBlock::Tone(Tone::Lower)).len(), 64);
        assert_eq!(table(PatchBlock::Delay).len(), 5);
        assert_eq!(table(PatchBlock::Reverb).len(), 10);
        assert_eq!(table(PatchBlock::ArpeggioCommon).len(), 7);
        for note in (1..=16).filter_map(PatternNote::new) {
            assert_eq!(table(PatchBlock::ArpeggioPattern(note)).len(), 33);
        }
    }

    #[test]
    fn finds_a_parameter_by_id() {
        const TABLE: &[Param] = &[LEVEL, TEMPO];
        assert_eq!(find(TABLE, "tempo"), Some(&TEMPO));
        assert_eq!(find(TABLE, "missing"), None);
    }
}
