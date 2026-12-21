//! The parameters the editor sets live (Tasks 20, 22 and 22a): the DT1 or
//! the Control Change it sends when a control moves, what it learns from the
//! messages the SH-201 sends, and the queue that keeps a dragged knob from
//! flooding it.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};
use sh201_core::audio_filter::{self, AudioFilter};
use sh201_core::cc;
use sh201_core::map::{PatchBlock, PatchSlot, PatternNote, SYSTEM_COMMON, Tone, locate};
use sh201_core::params::system::{self, SystemCommon};
use sh201_core::params::{Param, address, find, table};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataSet, DeviceId, Message, parse};

/// The bytes at the start of System Common that hold the current patch. The
/// SH-201 sends them with a DT1 when another patch is chosen (hardware
/// session 2).
const PATCH_NUMBER_BYTES: u32 = 3;

/// The MIDI channel of the Control Changes the editor sends until it has
/// read the synth's own from System Common: channel 1, the SH-201's default
/// and the owner's.
const DEFAULT_CHANNEL: u8 = 0;

/// The audio filter the editor sets when it connects, because it cannot read
/// it: open, without resonance. The owner's choice (2026-12-15).
const AUDIO_FILTER_START: [(&str, u16); 2] = [("cutoff", 127), ("resonance", 0)];

/// A group of parameters, as the frontend names it: a block of the temporary
/// patch, the audio filter of EXT IN, which is not part of the patch, or
/// System Common. The arpeggio patterns are `pattern1` to `pattern16`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub enum Block {
    Common,
    Upper,
    Lower,
    Delay,
    Reverb,
    ArpeggioCommon,
    /// One row of the arpeggio style.
    Pattern(PatternNote),
    AudioFilter,
    System,
}

/// The frontend's names of the blocks that are not patterns.
const NAMES: [(Block, &str); 8] = [
    (Block::Common, "common"),
    (Block::Upper, "upper"),
    (Block::Lower, "lower"),
    (Block::Delay, "delay"),
    (Block::Reverb, "reverb"),
    (Block::ArpeggioCommon, "arpeggioCommon"),
    (Block::AudioFilter, "audioFilter"),
    (Block::System, "system"),
];

/// The start of a pattern's name, before its note number.
const PATTERN_NAME: &str = "pattern";

impl Block {
    /// Every group: the patch's blocks in address order, then the audio
    /// filter and System Common.
    pub fn all() -> impl Iterator<Item = Self> {
        [
            Self::Common,
            Self::Upper,
            Self::Lower,
            Self::Delay,
            Self::Reverb,
            Self::ArpeggioCommon,
        ]
        .into_iter()
        .chain((1..=16).filter_map(PatternNote::new).map(Self::Pattern))
        .chain([Self::AudioFilter, Self::System])
    }

    /// The block of the patch, or `None` for the audio filter and System
    /// Common.
    pub fn patch_block(self) -> Option<PatchBlock> {
        match self {
            Self::Common => Some(PatchBlock::Common),
            Self::Upper => Some(PatchBlock::Tone(Tone::Upper)),
            Self::Lower => Some(PatchBlock::Tone(Tone::Lower)),
            Self::Delay => Some(PatchBlock::Delay),
            Self::Reverb => Some(PatchBlock::Reverb),
            Self::ArpeggioCommon => Some(PatchBlock::ArpeggioCommon),
            Self::Pattern(note) => Some(PatchBlock::ArpeggioPattern(note)),
            Self::AudioFilter | Self::System => None,
        }
    }

    /// The parameters of the group.
    pub fn table(self) -> &'static [Param] {
        match (self, self.patch_block()) {
            (Self::AudioFilter, _) => audio_filter::PARAMS,
            (Self::System, _) => system::PARAMS,
            (_, Some(block)) => table(block),
            (_, None) => &[],
        }
    }

    pub(crate) fn of(block: PatchBlock) -> Option<Self> {
        Self::all().find(|candidate| candidate.patch_block() == Some(block))
    }
}

impl From<Block> for String {
    fn from(block: Block) -> Self {
        match block {
            Block::Pattern(note) => format!("{PATTERN_NAME}{}", note.number()),
            other => NAMES
                .iter()
                .find(|(known, _)| *known == other)
                .map_or_else(String::new, |(_, name)| (*name).to_string()),
        }
    }
}

impl TryFrom<String> for Block {
    type Error = String;

    fn try_from(name: String) -> Result<Self, Self::Error> {
        let pattern = name
            .strip_prefix(PATTERN_NAME)
            .filter(|number| !number.starts_with('0'))
            .and_then(|number| number.parse().ok())
            .and_then(PatternNote::new)
            .map(Self::Pattern);
        pattern
            .or_else(|| {
                NAMES
                    .iter()
                    .find(|(_, known)| *known == name)
                    .map(|(block, _)| *block)
            })
            .ok_or_else(|| format!("there is no block {name:?}"))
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

/// The message that sets a parameter: a DT1 to the temporary patch or to
/// System Common, or the audio filter's Control Change on MIDI channel
/// `channel` (0 to 15). `None` if the value is outside the parameter's range.
pub fn message(
    device: DeviceId,
    channel: u8,
    block: Block,
    param: &Param,
    value: u16,
) -> Option<Vec<u8>> {
    let target = match (block, block.patch_block()) {
        (Block::AudioFilter, _) => {
            return audio_filter::message(channel, param, value).map(Vec::from);
        }
        (Block::System, _) => system::address(param),
        (_, Some(patch_block)) => address(PatchSlot::Temporary, patch_block, param),
        (_, None) => return None,
    };
    let data = param.encode(value)?;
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

/// What the editor knows of the synth: its temporary patch, the audio filter
/// of EXT IN, which the editor sets itself because it cannot read it, and
/// System Common once it has been read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mirror {
    pub patch: Patch,
    pub audio_filter: AudioFilter,
    pub system: Option<SystemCommon>,
}

impl Mirror {
    pub fn get(&self, block: Block, param: &Param) -> Option<u16> {
        match (block, block.patch_block()) {
            (Block::AudioFilter, _) => self.audio_filter.get(param),
            (Block::System, _) => self.system.as_ref()?.get(param),
            (_, Some(patch_block)) => self.patch.get(patch_block, param),
            (_, None) => None,
        }
    }

    /// Sets a parameter. Returns `false`, and changes nothing, if the value
    /// does not fit, or System Common has not been read.
    pub fn set(&mut self, block: Block, param: &Param, value: u16) -> bool {
        match (block, block.patch_block()) {
            (Block::AudioFilter, _) => self.audio_filter.set(param, value),
            (Block::System, _) => self
                .system
                .as_mut()
                .is_some_and(|system| system.set(param, value)),
            (_, Some(patch_block)) => self.patch.set(patch_block, param, value).is_ok(),
            (_, None) => false,
        }
    }

    /// The MIDI channel the synth listens on, 0 to 15: its Rx/Tx Channel,
    /// or channel 1 until System Common has been read.
    pub fn channel(&self) -> u8 {
        find(system::PARAMS, "rx_tx_channel")
            .and_then(|param| self.get(Block::System, param))
            .and_then(|channel| u8::try_from(channel).ok())
            .unwrap_or(DEFAULT_CHANNEL)
    }

    /// Every value, block by block.
    pub fn values(&self) -> Vec<ParamValue> {
        Block::all()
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
            Ok(Message::DataSet(set)) => data_set_received(mirror, &set),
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

/// A DT1 (Transmit Edit Data): a parameter of the temporary patch, a system
/// setting (seen on the hardware in Task 22a), or the patch number in System
/// Common when another patch is chosen.
fn data_set_received(mirror: &mut Mirror, set: &DataSet) -> Incoming {
    let before = mirror.clone();
    let system_offset = set.address().linear().checked_sub(SYSTEM_COMMON.linear());
    if system_offset.is_some_and(|offset| offset < PATCH_NUMBER_BYTES) {
        if let Some(system) = mirror.system.as_mut() {
            system.apply(set);
        }
        return Incoming::PatchChanged;
    }
    if mirror
        .system
        .as_mut()
        .is_some_and(|system| system.apply(set).is_some())
    {
        return changes(Block::System, &before, mirror);
    }
    let Some(location) = locate(set.address()) else {
        return Incoming::Other;
    };
    let Some(block) = Block::of(location.block) else {
        return Incoming::Other;
    };
    if location.slot != PatchSlot::Temporary
        || mirror.patch.apply(PatchSlot::Temporary, set).is_err()
    {
        return Incoming::Other;
    }
    changes(block, &before, mirror)
}

/// The values of a block that differ between two mirrors.
fn changes(block: Block, before: &Mirror, after: &Mirror) -> Incoming {
    let changes: Vec<ParamValue> = block
        .table()
        .iter()
        .filter_map(|param| {
            let value = after.get(block, param)?;
            (before.get(block, param) != Some(value)).then_some(ParamValue {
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
    use sh201_core::address::Address;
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

    fn system(param: &'static str, value: u16) -> ParamValue {
        ParamValue {
            block: Block::System,
            param,
            value,
        }
    }

    /// A mirror whose System Common has been read.
    fn mirror_with_system() -> Mirror {
        Mirror {
            system: Some(SystemCommon::new()),
            ..Mirror::default()
        }
    }

    #[test]
    fn writes_a_parameter_of_the_temporary_patch() {
        // MIDI Implementation, example 1, with value 3: REVERB SIZE.
        let size = param(Block::Reverb, "size");
        assert_eq!(
            message(DeviceId::DEFAULT, 0, Block::Reverb, size, 3),
            Some(hex("F0 41 10 00 00 16 12 10 00 04 02 03 67 F7"))
        );
        assert_eq!(
            message(DeviceId::DEFAULT, 0, Block::Reverb, size, 999),
            None
        );
    }

    #[test]
    fn writes_a_system_setting_to_system_common() {
        let level = param(Block::System, "metronome_level");
        assert_eq!(
            message(DeviceId::DEFAULT, 0, Block::System, level, 5),
            Some(hex("F0 41 10 00 00 16 12 01 00 00 20 05 5A F7"))
        );
        assert_eq!(message(DeviceId::DEFAULT, 0, Block::System, level, 8), None);
    }

    #[test]
    fn sets_the_audio_filter_with_its_cc_on_the_synths_channel() {
        let resonance = param(Block::AudioFilter, "resonance");
        assert_eq!(
            message(DeviceId::DEFAULT, 0, Block::AudioFilter, resonance, 30),
            Some(vec![0xB0, 4, 30])
        );
        assert_eq!(
            message(DeviceId::DEFAULT, 2, Block::AudioFilter, resonance, 30),
            Some(vec![0xB2, 4, 30])
        );
        assert_eq!(
            message(DeviceId::DEFAULT, 0, Block::AudioFilter, resonance, 128),
            None
        );
    }

    #[test]
    fn the_channel_is_the_synths_own_once_system_common_is_read() {
        let mut mirror = Mirror::default();
        assert_eq!(mirror.channel(), 0);
        mirror = mirror_with_system();
        assert!(mirror.set(Block::System, param(Block::System, "rx_tx_channel"), 5));
        assert_eq!(mirror.channel(), 5);
    }

    #[test]
    fn a_system_dt1_from_the_synth_changes_its_setting() {
        let mut mirror = mirror_with_system();
        let level = param(Block::System, "metronome_level");
        let message = DataSet::new(DeviceId::DEFAULT, system::address(level), vec![4])
            .unwrap()
            .to_bytes();
        assert_eq!(
            incoming(&mut mirror, &message),
            Incoming::Changed(vec![system("metronome_level", 4)])
        );
        assert_eq!(incoming(&mut mirror, &message), Incoming::Other);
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
        // Also once System Common is read.
        let mut mirror = mirror_with_system();
        assert_eq!(incoming(&mut mirror, &patch_number), Incoming::PatchChanged);
    }

    #[test]
    fn lists_every_value_it_knows() {
        let mut mirror = Mirror::default();
        assert!(mirror.set(Block::AudioFilter, param(Block::AudioFilter, "cutoff"), 127));
        let count =
            |blocks: &[Block]| -> usize { blocks.iter().map(|block| block.table().len()).sum() };
        // Until System Common is read, its settings are unknown.
        let known: Vec<Block> = Block::all()
            .filter(|block| *block != Block::System)
            .collect();
        assert_eq!(mirror.values().len(), count(&known));
        mirror.system = Some(SystemCommon::new());
        let all = mirror.values();
        assert_eq!(all.len(), count(&Block::all().collect::<Vec<_>>()));
        assert!(all.contains(&ParamValue {
            block: pattern(1),
            param: "step_32",
            value: 0,
        }));
        assert!(all.contains(&ParamValue {
            block: Block::Lower,
            param: "filter_cutoff",
            value: 0,
        }));
        assert!(all.contains(&audio("cutoff", 127)));
        assert!(all.contains(&system("d_beam_sens", 1)));
    }

    fn pattern(number: u8) -> Block {
        Block::Pattern(PatternNote::new(number).unwrap())
    }

    #[test]
    fn blocks_have_the_frontends_names() {
        let names: Vec<String> = Block::all().map(String::from).collect();
        assert_eq!(names.len(), 24);
        assert_eq!(
            names[..6],
            [
                "common",
                "upper",
                "lower",
                "delay",
                "reverb",
                "arpeggioCommon"
            ]
        );
        assert_eq!(names[6], "pattern1");
        assert_eq!(names[21], "pattern16");
        assert_eq!(names[22..], ["audioFilter", "system"]);
        for block in Block::all() {
            let json = serde_json::to_string(&block).unwrap();
            assert_eq!(serde_json::from_str::<Block>(&json).unwrap(), block);
        }
        assert_eq!(serde_json::to_string(&pattern(3)).unwrap(), "\"pattern3\"");
        for unknown in ["\"pattern0\"", "\"pattern17\"", "\"pattern\"", "\"tone\""] {
            assert!(serde_json::from_str::<Block>(unknown).is_err(), "{unknown}");
        }
    }

    #[test]
    fn writes_one_step_of_an_arpeggio_pattern() {
        // Note 3 is page 08; Step 5 is at offset 0A; 100 is 06 04.
        let step = param(pattern(3), "step_05");
        assert_eq!(
            message(DeviceId::DEFAULT, 0, pattern(3), step, 100),
            Some(hex("F0 41 10 00 00 16 12 10 00 08 0A 06 04 54 F7"))
        );
        assert_eq!(message(DeviceId::DEFAULT, 0, pattern(3), step, 129), None);
    }

    #[test]
    fn a_pattern_change_from_the_synth_reaches_the_mirror() {
        let mut mirror = Mirror::default();
        let set = DataSet::new(
            DeviceId::DEFAULT,
            Address::new([0x10, 0x00, 0x15, 0x00]).unwrap(),
            vec![0x08, 0x00],
        )
        .unwrap()
        .to_bytes();
        assert_eq!(
            incoming(&mut mirror, &set),
            Incoming::Changed(vec![ParamValue {
                block: pattern(16),
                param: "original_note",
                value: 128,
            }])
        );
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
