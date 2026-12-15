//! System Common: the settings of the whole SH-201, 33 bytes at
//! `01 00 00 00` (MIDI Implementation). Names and values follow the Owner's
//! Manual's parameter list. Bytes 0–2 hold the current patch, as Bank Select
//! MSB and LSB and a program number; the patch bar shows that (Task 22b).

use std::ops::Range;

use super::Display::{Choice, Offset, Plain, Switch, TuneHz};
use super::{Param, byte, nibbles};
use crate::address::Address;
use crate::map::{SYSTEM_COMMON, SYSTEM_COMMON_SIZE};
use crate::program::{Group, PatchNumber};
use crate::sysex::DataSet;

/// The settings after the current patch (offsets 03–20).
pub const PARAMS: &[Param] = &[
    byte("rx_tx_channel", "Rx/Tx Channel", 0x03, 0, 15, Offset(-1)),
    byte("patch_remain", "Patch Remain", 0x04, 0, 1, Switch),
    nibbles("master_tune", "Master Tune", 0x05, 4, 24, 2024, TuneHz),
    byte(
        "master_key_shift",
        "Master Key Shift",
        0x09,
        40,
        88,
        Offset(64),
    ),
    byte("master_level", "Master Level", 0x0A, 0, 127, Plain),
    byte(
        "clock_source",
        "Clock Source",
        0x0B,
        0,
        3,
        Choice(&["PATCH", "SYSTEM", "MIDI", "USB"]),
    ),
    nibbles("system_tempo", "System Tempo", 0x0C, 3, 5, 300, Plain),
    byte(
        "rx_program_change",
        "Receive Program Change",
        0x0F,
        0,
        1,
        Switch,
    ),
    byte("rx_bank_select", "Receive Bank Select", 0x10, 0, 1, Switch),
    byte("tx_edit_data", "Transmit Edit Data", 0x11, 0, 1, Switch),
    byte("soft_thru", "Soft Thru", 0x12, 0, 1, Switch),
    byte("midi_usb_thru", "MIDI-USB Thru", 0x13, 0, 1, Switch),
    byte(
        "tx_program_change",
        "Transmit Program Change",
        0x14,
        0,
        1,
        Switch,
    ),
    byte("tx_bank_select", "Transmit Bank Select", 0x15, 0, 1, Switch),
    byte(
        "tx_active_sensing",
        "Transmit Active Sensing",
        0x16,
        0,
        1,
        Switch,
    ),
    byte("octave_shift", "Octave Shift", 0x17, 61, 67, Offset(64)),
    byte("transpose", "Transpose", 0x18, 59, 70, Offset(64)),
    byte("local_switch", "Local Switch", 0x19, 0, 1, Switch),
    byte("remote_keyboard", "Remote Keyboard", 0x1A, 0, 1, Switch),
    byte(
        "pedal_polarity",
        "Pedal Polarity",
        0x1B,
        0,
        1,
        Choice(&["STANDARD", "REVERSE"]),
    ),
    byte(
        "pedal_assign",
        "Pedal Assign",
        0x1C,
        0,
        7,
        Choice(&[
            "HOLD",
            "MODULATION",
            "VOLUME",
            "BALANCE",
            "PAN",
            "EXPRESSION",
            "START/STOP",
            "ARP-SW",
        ]),
    ),
    byte("d_beam_sens", "D Beam Sens", 0x1D, 1, 8, Plain),
    byte(
        "recorder_sync_output",
        "Recorder Sync Output",
        0x1E,
        0,
        1,
        Switch,
    ),
    byte(
        "metronome_mode",
        "Recorder Metronome Mode",
        0x1F,
        0,
        3,
        Choice(&["OFF", "REC-ONLY", "REC&PLAY", "ALWAYS"]),
    ),
    byte(
        "metronome_level",
        "Recorder Metronome Level",
        0x20,
        0,
        7,
        Plain,
    ),
];

/// The address of a setting.
pub fn address(param: &Param) -> Address {
    let [a, b, c, _] = SYSTEM_COMMON.bytes();
    Address::masked([a, b, c, param.offset])
}

/// The settings of System Common, as the synth holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemCommon {
    data: [u8; SYSTEM_COMMON_SIZE],
}

impl Default for SystemCommon {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemCommon {
    /// Every setting at its minimum, and USER A-1 as the current patch.
    pub fn new() -> Self {
        let mut system = Self {
            data: [0; SYSTEM_COMMON_SIZE],
        };
        for param in PARAMS {
            system.set(param, param.min);
        }
        if let Some(first) = PatchNumber::new(Group::User, 0, 1) {
            system.set_current_patch(first);
        }
        system
    }

    /// The current patch, which the first three bytes name.
    pub fn current_patch(&self) -> Option<PatchNumber> {
        let [msb, lsb, program, ..] = self.data;
        PatchNumber::from_bank_select(msb, lsb, program)
    }

    pub fn set_current_patch(&mut self, patch: PatchNumber) {
        if let Some(bytes) = self.data.get_mut(..3) {
            bytes.copy_from_slice(&patch.bank_select());
        }
    }

    /// The settings in a DT1 that holds the whole of System Common, as the
    /// synth answers an RQ1. `None` for any other DT1.
    pub fn from_data_set(set: &DataSet) -> Option<Self> {
        let data = set.data().try_into().ok()?;
        (set.address() == SYSTEM_COMMON).then_some(Self { data })
    }

    /// The block's bytes.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The value of one of [`PARAMS`].
    pub fn get(&self, param: &Param) -> Option<u16> {
        if !PARAMS.contains(param) {
            return None;
        }
        param.read(&self.data)
    }

    /// Sets one of [`PARAMS`]. Returns `false`, and changes nothing, for
    /// another parameter or a value outside its range.
    pub fn set(&mut self, param: &Param, value: u16) -> bool {
        let (true, Some(bytes)) = (PARAMS.contains(param), param.encode(value)) else {
            return false;
        };
        let start = usize::from(param.offset);
        match self.data.get_mut(start..start + bytes.len()) {
            Some(slot) => {
                slot.copy_from_slice(&bytes);
                true
            }
            None => false,
        }
    }

    /// Applies a DT1 that falls inside System Common, and returns the
    /// offsets it wrote. `None`, changing nothing, for one that does not fit.
    pub fn apply(&mut self, set: &DataSet) -> Option<Range<usize>> {
        let offset = set.address().linear().checked_sub(SYSTEM_COMMON.linear())?;
        let start = usize::try_from(offset).ok()?;
        let range = start..start + set.data().len();
        self.data
            .get_mut(range.clone())?
            .copy_from_slice(set.data());
        Some(range)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::SYSTEM_COMMON_SIZE;
    use crate::params::{Encoding, check_table, find, tone};
    use crate::program::Group;
    use crate::sysex::{DataSet, DeviceId};

    fn param(id: &str) -> &'static Param {
        find(PARAMS, id).unwrap()
    }

    #[test]
    fn table_covers_system_common_after_the_current_patch() {
        // Bytes 0-2 hold the current patch: Bank Select MSB and LSB, and the
        // program number.
        check_table(PARAMS, SYSTEM_COMMON_SIZE, 0..3);
        assert_eq!(PARAMS.len(), 25);
    }

    #[test]
    fn master_tune_reads_in_hz() {
        let tune = param("master_tune");
        assert_eq!((tune.offset, tune.encoding), (0x05, Encoding::Nibbles(4)));
        assert_eq!(tune.format(24), "415.30 Hz");
        assert_eq!(tune.format(1024), "440.00 Hz");
        assert_eq!(tune.format(2024), "466.16 Hz");
    }

    #[test]
    fn shifts_read_as_signed_steps_and_the_channel_counts_from_1() {
        assert_eq!(param("master_key_shift").format(40), "-24");
        assert_eq!(param("master_key_shift").format(88), "+24");
        assert_eq!(param("octave_shift").format(67), "+3");
        assert_eq!(param("transpose").format(59), "-5");
        assert_eq!(param("rx_tx_channel").format(0), "1");
        assert_eq!(param("rx_tx_channel").format(15), "16");
    }

    #[test]
    fn a_setting_has_its_address_in_system_common() {
        assert_eq!(
            address(param("metronome_level")).bytes(),
            [0x01, 0x00, 0x00, 0x20]
        );
        assert_eq!(
            address(param("system_tempo")).bytes(),
            [0x01, 0x00, 0x00, 0x0C]
        );
    }

    #[test]
    fn starts_with_every_setting_at_its_minimum() {
        let system = SystemCommon::new();
        assert_eq!(system.data().len(), SYSTEM_COMMON_SIZE);
        for setting in PARAMS {
            assert_eq!(system.get(setting), Some(setting.min), "{}", setting.id);
        }
        // The current patch starts at USER A-1.
        assert_eq!(&system.data()[..3], &[87, 0, 0]);
    }

    #[test]
    fn holds_the_current_patch_in_its_first_three_bytes() {
        let mut system = SystemCommon::new();
        let a1 = PatchNumber::new(Group::User, 0, 1).unwrap();
        assert_eq!(system.current_patch(), Some(a1));
        let d8 = PatchNumber::new(Group::Preset, 3, 8).unwrap();
        system.set_current_patch(d8);
        assert_eq!(system.current_patch(), Some(d8));
        assert_eq!(&system.data()[..3], &[87, 64, 31]);
    }

    #[test]
    fn takes_only_its_own_settings_within_their_range() {
        let mut system = SystemCommon::new();
        assert!(system.set(param("system_tempo"), 120));
        assert_eq!(system.get(param("system_tempo")), Some(120));
        assert!(!system.set(param("system_tempo"), 301));
        let other = find(tone::PARAMS, "filter_cutoff").unwrap();
        assert!(!system.set(other, 1));
        assert_eq!(system.get(other), None);
    }

    #[test]
    fn reads_the_whole_block_from_the_synths_dt1() {
        let mut data = SystemCommon::new().data().to_vec();
        data[0x20] = 5;
        let set = DataSet::new(DeviceId::DEFAULT, SYSTEM_COMMON, data).unwrap();
        let system = SystemCommon::from_data_set(&set).unwrap();
        assert_eq!(system.get(param("metronome_level")), Some(5));
        // A single setting is not the whole block.
        let one = DataSet::new(
            DeviceId::DEFAULT,
            address(param("metronome_level")),
            vec![5],
        )
        .unwrap();
        assert_eq!(SystemCommon::from_data_set(&one), None);
    }

    #[test]
    fn applies_a_dt1_inside_system_common_and_says_where() {
        let mut system = SystemCommon::new();
        let level = DataSet::new(
            DeviceId::DEFAULT,
            address(param("metronome_level")),
            vec![6],
        )
        .unwrap();
        assert_eq!(system.apply(&level), Some(0x20..0x21));
        assert_eq!(system.get(param("metronome_level")), Some(6));
        // Past the end of the block, or outside it: nothing changes.
        let past = DataSet::new(
            DeviceId::DEFAULT,
            address(param("metronome_level")),
            vec![1, 2],
        )
        .unwrap();
        assert_eq!(system.apply(&past), None);
        let patch = DataSet::new(
            DeviceId::DEFAULT,
            crate::Address::masked([0x10, 0x00, 0x00, 0x00]),
            vec![1],
        )
        .unwrap();
        assert_eq!(system.apply(&patch), None);
        assert_eq!(system.get(param("metronome_level")), Some(6));
    }
}
