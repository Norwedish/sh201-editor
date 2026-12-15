//! The parameters the editor sets live (Tasks 20 and 22): the DT1 or the
//! Control Change it sends when a knob moves, what it learns from the
//! messages the SH-201 sends, and the queue that keeps a dragged knob from
//! flooding it.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use sh201_core::audio_filter::{self, AudioFilter};
use sh201_core::cc;
use sh201_core::map::{PatchBlock, PatchSlot, SYSTEM_COMMON, Tone, locate};
use sh201_core::params::{Param, address, find, table};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataSet, DeviceId, Message, parse};

/// The bytes at the start of System Common that hold the current patch. The
/// SH-201 sends them with a DT1 when another patch is chosen (hardware
/// session 2).
const PATCH_NUMBER_BYTES: u32 = 3;

/// The MIDI channel of the Control Changes the editor sends: channel 1, the
/// SH-201's default and the owner's. Task 22a reads the synth's own channel
/// from System Common.
const CHANNEL: u8 = 0;

/// The audio filter the editor sets when it connects, because it cannot read
/// it: open, without resonance. The owner's choice (2026-12-15).
const AUDIO_FILTER_START: [(&str, u16); 2] = [("cutoff", 127), ("resonance", 0)];

/// A group of parameters, as the frontend names it: a block of the temporary
/// patch, or the audio filter of EXT IN, which is not part of the patch. The
/// arpeggio patterns have no parameter table yet (V2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Block {
    Common,
    Upper,
    Lower,
    Delay,
    Reverb,
    ArpeggioCommon,
    AudioFilter,
}

impl Block {
    pub const ALL: [Self; 7] = [
        Self::Common,
        Self::Upper,
        Self::Lower,
        Self::Delay,
        Self::Reverb,
        Self::ArpeggioCommon,
        Self::AudioFilter,
    ];

    /// The block of the patch, or `None` for the audio filter.
    pub fn patch_block(self) -> Option<PatchBlock> {
        match self {
            Self::Common => Some(PatchBlock::Common),
            Self::Upper => Some(PatchBlock::Tone(Tone::Upper)),
            Self::Lower => Some(PatchBlock::Tone(Tone::Lower)),
            Self::Delay => Some(PatchBlock::Delay),
            Self::Reverb => Some(PatchBlock::Reverb),
            Self::ArpeggioCommon => Some(PatchBlock::ArpeggioCommon),
            Self::AudioFilter => None,
        }
    }

    /// The parameters of the group.
    pub fn table(self) -> &'static [Param] {
        self.patch_block().map_or(audio_filter::PARAMS, table)
    }

    fn of(block: PatchBlock) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.patch_block() == Some(block))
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
    find(block.table(), id)
}

/// The message that sets a parameter: a DT1 to the temporary patch, or the
/// audio filter's Control Change. `None` if the value is outside the
/// parameter's range.
pub fn message(device: DeviceId, block: Block, param: &Param, value: u16) -> Option<Vec<u8>> {
    let Some(patch_block) = block.patch_block() else {
        return audio_filter::message(CHANNEL, param, value).map(Vec::from);
    };
    let data = param.encode(value)?;
    let target = address(PatchSlot::Temporary, patch_block, param);
    DataSet::new(device, target, data)
        .ok()
        .map(|message| message.to_bytes())
}

/// The audio filter the editor sets when it connects.
pub fn audio_filter_start() -> Vec<ParamValue> {
    AUDIO_FILTER_START
        .into_iter()
        .filter_map(|(id, value)| {
            lookup(Block::AudioFilter, id).map(|param| ParamValue {
                block: Block::AudioFilter,
                param: param.id,
                value,
            })
        })
        .collect()
}

/// What the editor knows of the synth: its temporary patch, and the audio
/// filter of EXT IN, which the editor sets itself because it cannot read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mirror {
    pub patch: Patch,
    pub audio_filter: AudioFilter,
}

impl Mirror {
    pub fn get(&self, block: Block, param: &Param) -> Option<u16> {
        match block.patch_block() {
            Some(patch_block) => self.patch.get(patch_block, param),
            None => self.audio_filter.get(param),
        }
    }

    /// Sets a parameter. Returns `false`, and changes nothing, if the value
    /// does not fit.
    pub fn set(&mut self, block: Block, param: &Param, value: u16) -> bool {
        match block.patch_block() {
            Some(patch_block) => self.patch.set(patch_block, param, value).is_ok(),
            None => self.audio_filter.set(param, value),
        }
    }

    /// Every value, block by block.
    pub fn values(&self) -> Vec<ParamValue> {
        Block::ALL
            .into_iter()
            .flat_map(|block| {
                block.table().iter().filter_map(move |param| {
                    self.get(block, param).map(|value| ParamValue {
                        block,
                        param: param.id,
                        value,
                    })
                })
            })
            .collect()
    }
}

/// What a message from the SH-201 means for the editor's mirror of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Incoming {
    /// Parameters changed to these values.
    Changed(Vec<ParamValue>),
    /// The synth switched to another patch, so the temporary patch has to be
    /// read again.
    PatchChanged,
    /// Nothing that changes a parameter.
    Other,
}

/// Applies a message from the SH-201 to `mirror`, and says what changed.
pub fn incoming(mirror: &mut Mirror, bytes: &[u8]) -> Incoming {
    match *bytes {
        [status, number, value] if status & 0xF0 == 0xB0 => control_change(mirror, number, value),
        [status, _] if status & 0xF0 == 0xC0 => Incoming::PatchChanged,
        _ => match parse(bytes) {
            Ok(Message::DataSet(set)) => data_set_received(&mut mirror.patch, &set),
            _ => Incoming::Other,
        },
    }
}

/// A panel control: the SH-201 sends a Control Change, on any channel. Its
/// value becomes the raw value the way the SH-201 maps it (`cc::raw_value`).
/// The audio filter's knobs send CC 2 and CC 4, whose value is the setting
/// (seen on the hardware on 2026-12-15).
fn control_change(mirror: &mut Mirror, number: u8, value: u8) -> Incoming {
    let target = match audio_filter::target(number) {
        Some(param) => Some((Block::AudioFilter, param, u16::from(value))),
        None => cc::target(number).and_then(|target| {
            let block = Block::of(target.block)?;
            let param = find(table(target.block), target.param)?;
            Some((block, param, cc::raw_value(param, value)))
        }),
    };
    let Some((block, param, value)) = target else {
        return Incoming::Other;
    };
    if mirror.get(block, param) == Some(value) || !mirror.set(block, param, value) {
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

    fn audio(param: &'static str, value: u16) -> ParamValue {
        ParamValue {
            block: Block::AudioFilter,
            param,
            value,
        }
    }

    #[test]
    fn writes_a_parameter_of_the_temporary_patch() {
        // MIDI Implementation, example 1, with value 3: REVERB SIZE.
        let size = param(Block::Reverb, "size");
        assert_eq!(
            message(DeviceId::DEFAULT, Block::Reverb, size, 3),
            Some(hex("F0 41 10 00 00 16 12 10 00 04 02 03 67 F7"))
        );
        assert_eq!(message(DeviceId::DEFAULT, Block::Reverb, size, 999), None);
    }

    #[test]
    fn sets_the_audio_filter_with_its_cc_on_channel_1() {
        let resonance = param(Block::AudioFilter, "resonance");
        assert_eq!(
            message(DeviceId::DEFAULT, Block::AudioFilter, resonance, 30),
            Some(vec![0xB0, 4, 30])
        );
        assert_eq!(
            message(DeviceId::DEFAULT, Block::AudioFilter, resonance, 128),
            None
        );
    }

    #[test]
    fn a_panel_cc_changes_its_parameter() {
        let mut mirror = Mirror::default();
        assert_eq!(
            incoming(&mut mirror, &[0xB0, 74, 90]),
            Incoming::Changed(vec![ParamValue {
                block: Block::Upper,
                param: "filter_cutoff",
                value: 90,
            }])
        );
        assert_eq!(
            mirror
                .patch
                .get(UPPER, param(Block::Upper, "filter_cutoff")),
            Some(90)
        );
    }

    #[test]
    fn a_cc_on_any_channel_counts_and_an_unknown_cc_does_not() {
        let mut mirror = Mirror::default();
        assert!(matches!(
            incoming(&mut mirror, &[0xB3, 71, 10]),
            Incoming::Changed(_)
        ));
        assert_eq!(incoming(&mut mirror, &[0xB0, 1, 64]), Incoming::Other);
    }

    #[test]
    fn a_cc_value_becomes_the_raw_value_the_synth_stores() {
        // Filter keyfollow runs from 44 to 84; the SH-201 stores 75 for CC
        // value 100 (hardware session 2, part D).
        let mut mirror = Mirror::default();
        assert_eq!(
            incoming(&mut mirror, &[0xB0, 30, 100]),
            Incoming::Changed(vec![ParamValue {
                block: Block::Upper,
                param: "filter_keyfollow",
                value: 75,
            }])
        );
    }

    #[test]
    fn a_value_that_does_not_change_is_not_reported() {
        let mut mirror = Mirror::default();
        assert_eq!(incoming(&mut mirror, &[0xB0, 74, 0]), Incoming::Other);
    }

    #[test]
    fn an_audio_filter_knob_turned_on_the_synth_is_reported() {
        let mut mirror = Mirror::default();
        assert_eq!(
            incoming(&mut mirror, &[0xB0, 2, 99]),
            Incoming::Changed(vec![audio("cutoff", 99)])
        );
        assert_eq!(incoming(&mut mirror, &[0xB0, 2, 99]), Incoming::Other);
        assert_eq!(mirror.patch, Patch::new());
    }

    #[test]
    fn a_dt1_from_transmit_edit_data_changes_its_parameter() {
        let mut synth = Emulator::new();
        let drive = find(tone::PARAMS, "amp_overdrive_drive").unwrap();
        let message = synth.panel_change(UPPER, drive, 33).unwrap();
        let mut mirror = Mirror::default();
        assert_eq!(
            incoming(&mut mirror, &message),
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
        let mut mirror = Mirror::default();
        let message = hex("F0 41 10 00 00 16 12 20 00 04 02 03 57 F7");
        assert_eq!(incoming(&mut mirror, &message), Incoming::Other);
        assert_eq!(mirror, Mirror::default());
    }

    #[test]
    fn another_patch_on_the_synth_is_noticed() {
        let mut mirror = Mirror::default();
        assert_eq!(incoming(&mut mirror, &[0xC0, 5]), Incoming::PatchChanged);
        // The patch number in System Common, which a patch change also sends.
        let patch_number = DataSet::new(DeviceId::DEFAULT, SYSTEM_COMMON, vec![0, 0, 5])
            .unwrap()
            .to_bytes();
        assert_eq!(incoming(&mut mirror, &patch_number), Incoming::PatchChanged);
    }

    #[test]
    fn lists_every_parameter_of_the_patch_and_the_audio_filter() {
        let mut mirror = Mirror::default();
        assert!(mirror.set(Block::AudioFilter, param(Block::AudioFilter, "cutoff"), 127));
        let all = mirror.values();
        let count: usize = Block::ALL.iter().map(|block| block.table().len()).sum();
        assert_eq!(all.len(), count);
        assert!(all.contains(&ParamValue {
            block: Block::Lower,
            param: "filter_cutoff",
            value: 0,
        }));
        assert!(all.contains(&audio("cutoff", 127)));
    }

    #[test]
    fn the_editor_sets_the_audio_filter_open_without_resonance() {
        assert_eq!(
            audio_filter_start(),
            vec![audio("cutoff", 127), audio("resonance", 0)]
        );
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
