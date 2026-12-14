//! The parameters of the temporary patch, live (Task 20): the DT1 the editor
//! sends when a knob moves, what the editor learns from the messages the
//! SH-201 sends, and the queue that keeps a dragged knob from flooding it.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use sh201_core::cc;
use sh201_core::map::{PatchBlock, PatchSlot, SYSTEM_COMMON, Tone, locate};
use sh201_core::params::{Param, address, find, table};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataSet, DeviceId, Message, parse};

/// The bytes at the start of System Common that hold the current patch. The
/// SH-201 sends them with a DT1 when another patch is chosen (hardware
/// session 2).
const PATCH_NUMBER_BYTES: u32 = 3;

/// A block of the temporary patch, as the frontend names it. The arpeggio
/// patterns have no parameter table yet (V2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Block {
    Common,
    Upper,
    Lower,
    Delay,
    Reverb,
    ArpeggioCommon,
}

impl Block {
    pub const ALL: [Self; 6] = [
        Self::Common,
        Self::Upper,
        Self::Lower,
        Self::Delay,
        Self::Reverb,
        Self::ArpeggioCommon,
    ];

    pub fn patch_block(self) -> PatchBlock {
        match self {
            Self::Common => PatchBlock::Common,
            Self::Upper => PatchBlock::Tone(Tone::Upper),
            Self::Lower => PatchBlock::Tone(Tone::Lower),
            Self::Delay => PatchBlock::Delay,
            Self::Reverb => PatchBlock::Reverb,
            Self::ArpeggioCommon => PatchBlock::ArpeggioCommon,
        }
    }

    fn of(block: PatchBlock) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.patch_block() == block)
    }
}

/// A parameter of the temporary patch and its raw value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamValue {
    pub block: Block,
    /// The parameter's id in its block's table.
    pub param: &'static str,
    pub value: u16,
}

/// Finds a parameter of a block by its id.
pub fn lookup(block: Block, id: &str) -> Option<&'static Param> {
    find(table(block.patch_block()), id)
}

/// The DT1 that sets a parameter of the temporary patch, or `None` if the
/// value is outside the parameter's range.
pub fn data_set(device: DeviceId, block: Block, param: &Param, value: u16) -> Option<Vec<u8>> {
    let data = param.encode(value)?;
    let target = address(PatchSlot::Temporary, block.patch_block(), param);
    DataSet::new(device, target, data)
        .ok()
        .map(|message| message.to_bytes())
}

/// Every parameter value of a patch, block by block.
pub fn values(patch: &Patch) -> Vec<ParamValue> {
    Block::ALL
        .into_iter()
        .flat_map(|block| {
            table(block.patch_block()).iter().filter_map(move |param| {
                patch
                    .get(block.patch_block(), param)
                    .map(|value| ParamValue {
                        block,
                        param: param.id,
                        value,
                    })
            })
        })
        .collect()
}

/// What a message from the SH-201 means for its temporary patch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// Parameters of the temporary patch changed to these values.
    Changed(Vec<ParamValue>),
    /// The synth switched to another patch, so the temporary patch has to be
    /// read again.
    PatchChanged,
    /// Nothing that changes the temporary patch.
    Other,
}

/// Applies a message from the SH-201 to `patch`, the editor's copy of the
/// temporary patch, and says what changed.
pub fn incoming(patch: &mut Patch, bytes: &[u8]) -> Incoming {
    match *bytes {
        [status, number, value] if status & 0xF0 == 0xB0 => control_change(patch, number, value),
        [status, _] if status & 0xF0 == 0xC0 => Incoming::PatchChanged,
        _ => match parse(bytes) {
            Ok(Message::DataSet(set)) => data_set_received(patch, &set),
            _ => Incoming::Other,
        },
    }
}

/// A panel control: the SH-201 sends a Control Change, on any channel. Its
/// value becomes the raw value the way the SH-201 maps it (`cc::raw_value`).
fn control_change(patch: &mut Patch, number: u8, value: u8) -> Incoming {
    let Some(target) = cc::target(number) else {
        return Incoming::Other;
    };
    let (Some(block), Some(param)) = (
        Block::of(target.block),
        find(table(target.block), target.param),
    ) else {
        return Incoming::Other;
    };
    let value = cc::raw_value(param, value);
    if patch.get(target.block, param) == Some(value)
        || patch.set(target.block, param, value).is_err()
    {
        return Incoming::Other;
    }
    Incoming::Changed(vec![ParamValue {
        block,
        param: param.id,
        value,
    }])
}

/// A DT1: either a parameter of the temporary patch (Transmit Edit Data), or
/// the patch number in System Common when another patch is chosen.
fn data_set_received(patch: &mut Patch, set: &DataSet) -> Incoming {
    let system_offset = set.address().linear().checked_sub(SYSTEM_COMMON.linear());
    if system_offset.is_some_and(|offset| offset < PATCH_NUMBER_BYTES) {
        return Incoming::PatchChanged;
    }
    let Some(location) = locate(set.address()) else {
        return Incoming::Other;
    };
    let Some(block) = Block::of(location.block) else {
        return Incoming::Other;
    };
    if location.slot != PatchSlot::Temporary {
        return Incoming::Other;
    }
    let before = patch.clone();
    if patch.apply(PatchSlot::Temporary, set).is_err() {
        return Incoming::Other;
    }
    let changes: Vec<ParamValue> = table(location.block)
        .iter()
        .filter_map(|param| {
            let value = patch.get(location.block, param)?;
            (before.get(location.block, param) != Some(value)).then_some(ParamValue {
                block,
                param: param.id,
                value,
            })
        })
        .collect();
    if changes.is_empty() {
        Incoming::Other
    } else {
        Incoming::Changed(changes)
    }
}

/// Parameter writes waiting to be sent. Each parameter keeps only its newest
/// value, in its place in the queue, so a knob that is being dragged sends
/// its latest value without crowding out the other knobs.
#[derive(Debug, Default)]
pub struct Pending {
    queue: VecDeque<((Block, &'static str), Vec<u8>)>,
}

impl Pending {
    pub fn push(&mut self, block: Block, param: &'static str, bytes: Vec<u8>) {
        match self
            .queue
            .iter_mut()
            .find(|(key, _)| *key == (block, param))
        {
            Some(entry) => entry.1 = bytes,
            None => self.queue.push_back(((block, param), bytes)),
        }
    }

    pub fn pop(&mut self) -> Option<Vec<u8>> {
        self.queue.pop_front().map(|(_, bytes)| bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use sh201_core::map::{PatchBlock, SYSTEM_COMMON, Tone};
    use sh201_core::params::tone;
    use sh201_emulator::Emulator;

    use super::*;

    const UPPER: PatchBlock = PatchBlock::Tone(Tone::Upper);

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn param(block: Block, id: &str) -> &'static Param {
        lookup(block, id).unwrap()
    }

    #[test]
    fn writes_a_parameter_of_the_temporary_patch() {
        // MIDI Implementation, example 1, with value 3: REVERB SIZE.
        let size = param(Block::Reverb, "size");
        assert_eq!(
            data_set(DeviceId::DEFAULT, Block::Reverb, size, 3),
            Some(hex("F0 41 10 00 00 16 12 10 00 04 02 03 67 F7"))
        );
        assert_eq!(data_set(DeviceId::DEFAULT, Block::Reverb, size, 999), None);
    }

    #[test]
    fn a_panel_cc_changes_its_parameter() {
        let mut patch = Patch::new();
        assert_eq!(
            incoming(&mut patch, &[0xB0, 74, 90]),
            Incoming::Changed(vec![ParamValue {
                block: Block::Upper,
                param: "filter_cutoff",
                value: 90,
            }])
        );
        assert_eq!(
            patch.get(UPPER, param(Block::Upper, "filter_cutoff")),
            Some(90)
        );
    }

    #[test]
    fn a_cc_on_any_channel_counts_and_an_unknown_cc_does_not() {
        let mut patch = Patch::new();
        assert!(matches!(
            incoming(&mut patch, &[0xB3, 71, 10]),
            Incoming::Changed(_)
        ));
        assert_eq!(incoming(&mut patch, &[0xB0, 1, 64]), Incoming::Other);
    }

    #[test]
    fn a_cc_value_becomes_the_raw_value_the_synth_stores() {
        // Filter keyfollow runs from 44 to 84; the SH-201 stores 75 for CC
        // value 100 (hardware session 2, part D).
        let mut patch = Patch::new();
        assert_eq!(
            incoming(&mut patch, &[0xB0, 30, 100]),
            Incoming::Changed(vec![ParamValue {
                block: Block::Upper,
                param: "filter_keyfollow",
                value: 75,
            }])
        );
    }

    #[test]
    fn a_value_that_does_not_change_is_not_reported() {
        let mut patch = Patch::new();
        assert_eq!(incoming(&mut patch, &[0xB0, 74, 0]), Incoming::Other);
    }

    #[test]
    fn a_dt1_from_transmit_edit_data_changes_its_parameter() {
        let mut synth = Emulator::new();
        let drive = find(tone::PARAMS, "amp_overdrive_drive").unwrap();
        let message = synth.panel_change(UPPER, drive, 33).unwrap();
        let mut patch = Patch::new();
        assert_eq!(
            incoming(&mut patch, &message),
            Incoming::Changed(vec![ParamValue {
                block: Block::Upper,
                param: "amp_overdrive_drive",
                value: 33,
            }])
        );
    }

    #[test]
    fn a_dt1_for_a_user_patch_is_not_the_temporary_patch() {
        // MIDI Implementation, example 1, sent to USER PATCH:001 instead.
        let mut patch = Patch::new();
        let message = hex("F0 41 10 00 00 16 12 20 00 04 02 03 57 F7");
        assert_eq!(incoming(&mut patch, &message), Incoming::Other);
        assert_eq!(patch, Patch::new());
    }

    #[test]
    fn another_patch_on_the_synth_is_noticed() {
        let mut patch = Patch::new();
        assert_eq!(incoming(&mut patch, &[0xC0, 5]), Incoming::PatchChanged);
        // The patch number in System Common, which a patch change also sends.
        let patch_number = DataSet::new(DeviceId::DEFAULT, SYSTEM_COMMON, vec![0, 0, 5])
            .unwrap()
            .to_bytes();
        assert_eq!(incoming(&mut patch, &patch_number), Incoming::PatchChanged);
    }

    #[test]
    fn lists_every_parameter_of_a_patch() {
        let all = values(&Patch::new());
        let count: usize = Block::ALL
            .iter()
            .map(|block| table(block.patch_block()).len())
            .sum();
        assert_eq!(all.len(), count);
        assert!(all.contains(&ParamValue {
            block: Block::Lower,
            param: "filter_cutoff",
            value: 0,
        }));
    }

    #[test]
    fn the_queue_keeps_the_newest_value_in_its_place() {
        let mut pending = Pending::default();
        pending.push(Block::Upper, "filter_cutoff", vec![1]);
        pending.push(Block::Upper, "filter_resonance", vec![2]);
        pending.push(Block::Upper, "filter_cutoff", vec![3]);
        assert_eq!(pending.pop(), Some(vec![3]));
        assert_eq!(pending.pop(), Some(vec![2]));
        assert_eq!(pending.pop(), None);
        assert!(pending.is_empty());
    }
}
