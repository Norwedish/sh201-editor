//! Choosing a patch with Bank Select and a Program Change, as the SH-201
//! sends them when a patch is chosen on its panel (hardware session 2):
//! CC 0 = 87, CC 32 = 0 for USER or 64 for PRESET, and then Program Change
//! 0–31 for A-1 to D-8. System Common starts with the same three values.

use std::fmt;

use crate::map::UserPatch;

const BANK_MSB: u8 = 87;
const USER_LSB: u8 = 0;
const PRESET_LSB: u8 = 64;
const BANK_SELECT_MSB: u8 = 0x00;
const BANK_SELECT_LSB: u8 = 0x20;
/// A Control Change; the channel is added to it.
const CONTROL_CHANGE: u8 = 0xB0;
/// A Program Change; the channel is added to it.
const PROGRAM_CHANGE: u8 = 0xC0;
const BANKS: u8 = 4;
const NUMBERS: u8 = 8;
const BANK_NAMES: [char; 4] = ['A', 'B', 'C', 'D'];

/// The two groups of 32 patches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Preset,
    User,
}

/// A patch the synth can choose: its group, bank A–D and number 1–8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PatchNumber {
    group: Group,
    /// 0–31 for A-1 to D-8.
    program: u8,
}

impl PatchNumber {
    /// The patch in `bank` 0–3 (A–D) with `number` 1–8, or `None` outside
    /// those.
    pub fn new(group: Group, bank: u8, number: u8) -> Option<Self> {
        let index = number.checked_sub(1).filter(|index| *index < NUMBERS)?;
        (bank < BANKS).then_some(Self {
            group,
            program: bank * NUMBERS + index,
        })
    }

    /// The USER patch in a user slot.
    pub fn from_user(patch: UserPatch) -> Self {
        Self {
            group: Group::User,
            program: patch.number() - 1,
        }
    }

    /// The patch that Bank Select MSB and LSB and a program number name, as
    /// System Common's first three bytes do; `None` if they name no patch.
    pub fn from_bank_select(msb: u8, lsb: u8, program: u8) -> Option<Self> {
        let group = match (msb, lsb) {
            (BANK_MSB, USER_LSB) => Group::User,
            (BANK_MSB, PRESET_LSB) => Group::Preset,
            _ => return None,
        };
        (program < BANKS * NUMBERS).then_some(Self { group, program })
    }

    pub fn group(self) -> Group {
        self.group
    }

    /// 0–3 for A–D.
    pub fn bank(self) -> u8 {
        self.program / NUMBERS
    }

    /// 1–8.
    pub fn number(self) -> u8 {
        self.program % NUMBERS + 1
    }

    /// The user slot of a USER patch.
    pub fn user(self) -> Option<UserPatch> {
        match self.group {
            Group::User => UserPatch::new(self.program + 1),
            Group::Preset => None,
        }
    }

    /// Bank Select MSB and LSB, and the program number: the values of the
    /// messages that choose the patch, and System Common's first three bytes.
    pub fn bank_select(self) -> [u8; 3] {
        let lsb = match self.group {
            Group::User => USER_LSB,
            Group::Preset => PRESET_LSB,
        };
        [BANK_MSB, lsb, self.program]
    }

    /// The messages that choose the patch on MIDI channel `channel` (0 to 15
    /// for channels 1 to 16): Bank Select MSB and LSB, and the Program
    /// Change. `None` for a channel above 15.
    pub fn messages(self, channel: u8) -> Option<[Vec<u8>; 3]> {
        if channel > 15 {
            return None;
        }
        let [msb, lsb, program] = self.bank_select();
        Some([
            vec![CONTROL_CHANGE | channel, BANK_SELECT_MSB, msb],
            vec![CONTROL_CHANGE | channel, BANK_SELECT_LSB, lsb],
            vec![PROGRAM_CHANGE | channel, program],
        ])
    }
}

/// As the panel names a patch, such as "USER A-1".
impl fmt::Display for PatchNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let group = match self.group {
            Group::Preset => "PRESET",
            Group::User => "USER",
        };
        let bank = BANK_NAMES
            .get(usize::from(self.bank()))
            .copied()
            .unwrap_or('?');
        write!(f, "{group} {bank}-{}", self.number())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::UserPatch;

    #[test]
    fn user_a3_is_chosen_as_the_synth_chooses_it() {
        // Hardware session 2: user patch 3 sent 87, 0 and program 2, and
        // System Common read 57 00 02.
        let patch = PatchNumber::new(Group::User, 0, 3).unwrap();
        assert_eq!(patch.bank_select(), [87, 0, 2]);
        assert_eq!(
            patch.messages(0),
            Some([vec![0xB0, 0x00, 87], vec![0xB0, 0x20, 0], vec![0xC0, 2]])
        );
        assert_eq!(patch.to_string(), "USER A-3");
    }

    #[test]
    fn presets_use_lsb_64() {
        let patch = PatchNumber::new(Group::Preset, 3, 8).unwrap();
        assert_eq!(patch.bank_select(), [87, 64, 31]);
        assert_eq!(patch.to_string(), "PRESET D-8");
        assert_eq!(
            (patch.group(), patch.bank(), patch.number()),
            (Group::Preset, 3, 8)
        );
    }

    #[test]
    fn goes_out_on_the_synths_channel() {
        let patch = PatchNumber::new(Group::User, 1, 1).unwrap();
        assert_eq!(
            patch.messages(2),
            Some([vec![0xB2, 0x00, 87], vec![0xB2, 0x20, 0], vec![0xC2, 8]])
        );
        assert_eq!(patch.messages(16), None);
    }

    #[test]
    fn reads_the_patch_that_system_common_names() {
        let patch = PatchNumber::new(Group::Preset, 2, 5).unwrap();
        let [msb, lsb, program] = patch.bank_select();
        assert_eq!(
            PatchNumber::from_bank_select(msb, lsb, program),
            Some(patch)
        );
        assert_eq!(PatchNumber::from_bank_select(0, 0, 0), None);
        assert_eq!(PatchNumber::from_bank_select(87, 32, 0), None);
        assert_eq!(PatchNumber::from_bank_select(87, 0, 32), None);
    }

    #[test]
    fn has_banks_a_to_d_and_numbers_1_to_8() {
        assert_eq!(PatchNumber::new(Group::User, 4, 1), None);
        assert_eq!(PatchNumber::new(Group::User, 0, 0), None);
        assert_eq!(PatchNumber::new(Group::User, 0, 9), None);
    }

    #[test]
    fn a_user_patch_has_a_slot_and_a_preset_has_none() {
        let user = PatchNumber::new(Group::User, 1, 1).unwrap();
        assert_eq!(user.user(), UserPatch::new(9));
        assert_eq!(PatchNumber::from_user(UserPatch::new(9).unwrap()), user);
        let preset = PatchNumber::new(Group::Preset, 1, 1).unwrap();
        assert_eq!(preset.user(), None);
    }
}
