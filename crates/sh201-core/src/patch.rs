//! A complete patch: the data of its 22 blocks, 1240 bytes in total.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

use crate::address::Address;
use crate::map::{PATCH_DATA_SIZE, PatchBlock, PatchSlot, UserPatch, locate};
use crate::params::{Param, common, table};
use crate::sysex::{DataSet, DeviceId, Message};

/// Why a patch could not be built or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchError {
    /// A DT1 address outside the patch blocks.
    NotAPatchBlock(Address),
    /// A message for another patch slot.
    WrongSlot {
        expected: PatchSlot,
        found: PatchSlot,
    },
    /// A message that covers only part of a block.
    PartialBlock(PatchBlock),
    /// A message whose data runs past the end of its block.
    PastBlockEnd(PatchBlock),
    /// A block that appears more than once.
    DuplicateBlock(PatchBlock),
    /// A block that is missing.
    MissingBlock(PatchBlock),
    /// A value outside the parameter's range.
    OutOfRange { param: &'static str, value: u16 },
    /// A parameter that does not fit in the block it was used with.
    NotInBlock { param: &'static str },
}

impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAPatchBlock(address) => write!(f, "{address} is not inside a patch block"),
            Self::WrongSlot { expected, found } => {
                write!(f, "message for {found:?}, expected {expected:?}")
            }
            Self::PartialBlock(block) => write!(f, "message covers only part of {block:?}"),
            Self::PastBlockEnd(block) => write!(f, "message runs past the end of {block:?}"),
            Self::DuplicateBlock(block) => write!(f, "{block:?} appears more than once"),
            Self::MissingBlock(block) => write!(f, "{block:?} is missing"),
            Self::OutOfRange { param, value } => write!(f, "{value} is out of range for {param}"),
            Self::NotInBlock { param } => write!(f, "{param} does not fit in this block"),
        }
    }
}

impl std::error::Error for PatchError {}

/// Why a `.syx` file is not exactly one patch for a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyxPatchError {
    /// The file holds more than DT1 messages for the SH-201: damaged or
    /// foreign messages, bytes outside any message, or other messages.
    NotOnlyPatchData,
    /// The DT1 messages are not one complete patch for the slot.
    Patch(PatchError),
    /// A backup holds a patch for a slot that a restore does not write, such
    /// as the temporary patch.
    OtherSlot(PatchSlot),
}

impl fmt::Display for SyxPatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOnlyPatchData => {
                write!(f, "the file holds more than the patches' DT1 messages")
            }
            Self::Patch(error) => write!(f, "{error}"),
            Self::OtherSlot(slot) => write!(f, "the file holds a patch for {slot:?}"),
        }
    }
}

impl std::error::Error for SyxPatchError {}

/// Why bytes are not the data of a patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataError {
    /// Not the 1240 bytes of a patch.
    Length(usize),
    /// A byte above 7F, which SysEx cannot carry.
    Not7Bit { offset: usize },
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length(length) => {
                write!(f, "the patch data is {length} bytes, not {PATCH_DATA_SIZE}")
            }
            Self::Not7Bit { offset } => {
                write!(f, "the patch data has a byte above 7F at offset {offset}")
            }
        }
    }
}

impl std::error::Error for DataError {}

/// A complete patch: the data of all 22 blocks, in address order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    data: Vec<u8>,
}

impl Default for Patch {
    fn default() -> Self {
        Self::new()
    }
}

impl Patch {
    /// A patch with every parameter at its lowest value and a blank name.
    pub fn new() -> Self {
        let mut data = vec![0; PATCH_DATA_SIZE];
        data[common::NAME_OFFSET..common::NAME_OFFSET + common::NAME_LENGTH].fill(b' ');
        for block in PatchBlock::all() {
            let start = block_range(block).start;
            for param in table(block) {
                if let Some(bytes) = param.encode(param.min) {
                    let offset = start + usize::from(param.offset);
                    data[offset..offset + bytes.len()].copy_from_slice(&bytes);
                }
            }
        }
        Self { data }
    }

    /// A patch from its data: the 1240 bytes of its 22 blocks in address
    /// order, as [`Patch::bytes`] gives them, for example from a file.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, DataError> {
        if bytes.len() != PATCH_DATA_SIZE {
            return Err(DataError::Length(bytes.len()));
        }
        if let Some(offset) = bytes.iter().position(|byte| *byte > 0x7F) {
            return Err(DataError::Not7Bit { offset });
        }
        Ok(Self {
            data: bytes.to_vec(),
        })
    }

    /// The patch's data: the 1240 bytes of its 22 blocks, in address order.
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    /// The bytes of one block.
    pub fn block(&self, block: PatchBlock) -> &[u8] {
        &self.data[block_range(block)]
    }

    /// The raw value of a parameter, or `None` if it does not fit in the block.
    pub fn get(&self, block: PatchBlock, param: &Param) -> Option<u16> {
        param.read(self.block(block))
    }

    /// Sets a parameter of a block.
    pub fn set(&mut self, block: PatchBlock, param: &Param, value: u16) -> Result<(), PatchError> {
        let bytes = param.encode(value).ok_or(PatchError::OutOfRange {
            param: param.id,
            value,
        })?;
        let range = block_range(block);
        let start = range.start + usize::from(param.offset);
        let end = start + bytes.len();
        if end > range.end {
            return Err(PatchError::NotInBlock { param: param.id });
        }
        self.data[start..end].copy_from_slice(&bytes);
        Ok(())
    }

    /// The patch name without its trailing spaces.
    pub fn name(&self) -> String {
        common::decode_name(self.block(PatchBlock::Common))
    }

    /// Sets the patch name.
    pub fn set_name(&mut self, name: &str) -> Result<(), common::NameError> {
        let bytes = common::encode_name(name)?;
        self.data[common::NAME_OFFSET..common::NAME_OFFSET + common::NAME_LENGTH]
            .copy_from_slice(&bytes);
        Ok(())
    }

    /// Every parameter whose stored value is outside its range, as
    /// (block, parameter id, value).
    pub fn out_of_range(&self) -> Vec<(PatchBlock, &'static str, u16)> {
        PatchBlock::all()
            .flat_map(|block| {
                table(block).iter().filter_map(move |param| {
                    let value = self.get(block, param)?;
                    (!(param.min..=param.max).contains(&value)).then_some((block, param.id, value))
                })
            })
            .collect()
    }

    /// Builds a patch from the 22 DT1 messages the synth sends for one patch:
    /// one complete block per message, in any order.
    pub fn from_messages<'a>(
        slot: PatchSlot,
        messages: impl IntoIterator<Item = &'a DataSet>,
    ) -> Result<Self, PatchError> {
        let mut data = vec![0; PATCH_DATA_SIZE];
        let mut seen = BTreeSet::new();
        for message in messages {
            let location =
                locate(message.address()).ok_or(PatchError::NotAPatchBlock(message.address()))?;
            if location.slot != slot {
                return Err(PatchError::WrongSlot {
                    expected: slot,
                    found: location.slot,
                });
            }
            if location.offset != 0 || message.data().len() != location.block.size() {
                return Err(PatchError::PartialBlock(location.block));
            }
            if !seen.insert(location.block) {
                return Err(PatchError::DuplicateBlock(location.block));
            }
            data[block_range(location.block)].copy_from_slice(message.data());
        }
        if let Some(missing) = PatchBlock::all().find(|block| !seen.contains(block)) {
            return Err(PatchError::MissingBlock(missing));
        }
        Ok(Self { data })
    }

    /// Reads a `.syx` file that holds exactly one patch for `slot`, as each
    /// file of a backup does, for example to restore it. A file with
    /// anything else in it is refused, so a restore writes nothing unexpected.
    pub fn from_syx(slot: PatchSlot, bytes: &[u8]) -> Result<Self, SyxPatchError> {
        Self::from_messages(slot, &only_data_sets(bytes)?).map_err(SyxPatchError::Patch)
    }

    /// Applies a DT1 message addressed to this patch in `slot`. The message
    /// may cover a whole block or a single parameter.
    pub fn apply(&mut self, slot: PatchSlot, message: &DataSet) -> Result<(), PatchError> {
        let location =
            locate(message.address()).ok_or(PatchError::NotAPatchBlock(message.address()))?;
        if location.slot != slot {
            return Err(PatchError::WrongSlot {
                expected: slot,
                found: location.slot,
            });
        }
        let offset = usize::from(location.offset);
        let length = message.data().len();
        if offset + length > location.block.size() {
            return Err(PatchError::PastBlockEnd(location.block));
        }
        let start = block_range(location.block).start + offset;
        self.data[start..start + length].copy_from_slice(message.data());
        Ok(())
    }

    /// The 22 DT1 messages that store this patch in `slot`, in address order.
    pub fn to_messages(&self, slot: PatchSlot, device: DeviceId) -> Vec<DataSet> {
        PatchBlock::all()
            .map(|block| {
                DataSet::from_valid_parts(
                    device,
                    slot.block_address(block),
                    self.block(block).to_vec(),
                )
            })
            .collect()
    }

    /// A `.syx` file with this patch for `slot`: its 22 DT1 messages.
    pub fn to_syx(&self, slot: PatchSlot, device: DeviceId) -> Vec<u8> {
        let messages: Vec<Message> = self
            .to_messages(slot, device)
            .into_iter()
            .map(Message::DataSet)
            .collect();
        crate::syx::write(&messages)
    }
}

/// Groups DT1 messages by patch slot and builds the patch of each slot, for
/// example from a 32-patch backup.
pub fn collect_patches<'a>(
    messages: impl IntoIterator<Item = &'a DataSet>,
) -> Result<BTreeMap<PatchSlot, Patch>, PatchError> {
    let mut by_slot: BTreeMap<PatchSlot, Vec<&DataSet>> = BTreeMap::new();
    for message in messages {
        let location =
            locate(message.address()).ok_or(PatchError::NotAPatchBlock(message.address()))?;
        by_slot.entry(location.slot).or_default().push(message);
    }
    by_slot
        .into_iter()
        .map(|(slot, messages)| Ok((slot, Patch::from_messages(slot, messages)?)))
        .collect()
}

/// Reads a backup: a `.syx` file of whole user patches, the 22 DT1 messages
/// of each, as the editor saves them. A file with anything else in it is
/// refused, so a restore writes nothing unexpected.
pub fn user_patches_from_syx(bytes: &[u8]) -> Result<BTreeMap<UserPatch, Patch>, SyxPatchError> {
    patches_from_syx(bytes)?
        .into_iter()
        .map(|(slot, patch)| match slot {
            PatchSlot::User(user) => Ok((user, patch)),
            other => Err(SyxPatchError::OtherSlot(other)),
        })
        .collect()
}

/// Reads the whole patches of a `.syx` file, for any slot: the temporary
/// patch or user slots, the 22 DT1 messages of each. A file with anything
/// else in it is refused. A file without messages holds no patches.
pub fn patches_from_syx(bytes: &[u8]) -> Result<BTreeMap<PatchSlot, Patch>, SyxPatchError> {
    collect_patches(&only_data_sets(bytes)?).map_err(SyxPatchError::Patch)
}

/// Writes user patches as a backup: the 22 DT1 messages of each, in the
/// order of the slots.
pub fn user_patches_to_syx(patches: &BTreeMap<UserPatch, Patch>, device: DeviceId) -> Vec<u8> {
    let messages: Vec<Message> = patches
        .iter()
        .flat_map(|(user, patch)| patch.to_messages(PatchSlot::User(*user), device))
        .map(Message::DataSet)
        .collect();
    crate::syx::write(&messages)
}

/// The DT1 messages of a `.syx` file that holds nothing else.
fn only_data_sets(bytes: &[u8]) -> Result<Vec<DataSet>, SyxPatchError> {
    let contents = crate::syx::read(bytes);
    if !contents.errors.is_empty() || contents.foreign > 0 || contents.stray_bytes > 0 {
        return Err(SyxPatchError::NotOnlyPatchData);
    }
    contents
        .messages
        .into_iter()
        .map(|message| match message {
            Message::DataSet(set) => Ok(set),
            _ => Err(SyxPatchError::NotOnlyPatchData),
        })
        .collect()
}

/// Where a block's bytes sit inside the patch data.
fn block_range(block: PatchBlock) -> Range<usize> {
    let start: usize = PatchBlock::all()
        .take_while(|other| *other != block)
        .map(PatchBlock::size)
        .sum();
    start..start + block.size()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{PatternNote, Tone, UserPatch};
    use crate::params::{common, find, tone};
    use crate::sysex::{Message, parse};

    fn user(number: u8) -> PatchSlot {
        PatchSlot::User(UserPatch::new(number).unwrap())
    }

    fn tone_param(id: &str) -> &'static Param {
        find(tone::PARAMS, id).unwrap()
    }

    const UPPER: PatchBlock = PatchBlock::Tone(Tone::Upper);
    const LOWER: PatchBlock = PatchBlock::Tone(Tone::Lower);

    /// A patch with a name and a few values away from their minimum.
    fn sample_patch() -> Patch {
        let mut patch = Patch::new();
        patch.set_name("Test Lead").unwrap();
        patch
            .set(
                PatchBlock::Common,
                find(common::PARAMS, "tempo").unwrap(),
                128,
            )
            .unwrap();
        patch.set(UPPER, tone_param("osc1_waveform"), 7).unwrap();
        patch.set(LOWER, tone_param("filter_cutoff"), 100).unwrap();
        patch
    }

    #[test]
    fn a_new_patch_has_every_parameter_at_its_minimum_and_a_blank_name() {
        let patch = Patch::new();
        assert_eq!(patch.name(), "");
        assert_eq!(patch.get(UPPER, tone_param("osc1_coarse_tune")), Some(28));
        let tempo = find(common::PARAMS, "tempo").unwrap();
        assert_eq!(patch.get(PatchBlock::Common, tempo), Some(5));
        assert!(patch.out_of_range().is_empty());
    }

    #[test]
    fn sets_and_reads_a_parameter() {
        let mut patch = Patch::new();
        patch.set(LOWER, tone_param("filter_cutoff"), 100).unwrap();
        assert_eq!(patch.get(LOWER, tone_param("filter_cutoff")), Some(100));
        assert_eq!(patch.block(LOWER)[0x13], 100);
        assert_eq!(patch.get(UPPER, tone_param("filter_cutoff")), Some(0));
    }

    #[test]
    fn rejects_values_outside_the_range() {
        let mut patch = Patch::new();
        assert_eq!(
            patch.set(UPPER, tone_param("osc1_coarse_tune"), 27),
            Err(PatchError::OutOfRange {
                param: "osc1_coarse_tune",
                value: 27
            })
        );
    }

    #[test]
    fn name_round_trips() {
        let mut patch = Patch::new();
        patch.set_name("Test Lead").unwrap();
        assert_eq!(patch.name(), "Test Lead");
        assert_eq!(&patch.block(PatchBlock::Common)[..12], b"Test Lead   ");
    }

    #[test]
    fn messages_follow_the_layout_the_synth_sends() {
        // Hardware session 1: a patch arrives as 22 DT1 messages, 1526 bytes in total.
        let messages = sample_patch().to_messages(user(1), DeviceId::DEFAULT);
        assert_eq!(messages.len(), 22);
        let sizes: Vec<usize> = messages.iter().map(|m| m.data().len()).collect();
        assert_eq!(&sizes[..6], &[33, 64, 64, 5, 10, 8]);
        assert!(sizes[6..].iter().all(|&size| size == 66));
        let total: usize = messages.iter().map(|m| m.to_bytes().len()).sum();
        assert_eq!(total, 1526);
    }

    #[test]
    fn a_patch_survives_messages_and_back_byte_for_byte() {
        let patch = sample_patch();
        let messages = patch.to_messages(user(7), DeviceId::DEFAULT);
        // Through raw bytes, as a backup file would carry them.
        let parsed: Vec<DataSet> = messages
            .iter()
            .map(|m| match parse(&m.to_bytes()) {
                Ok(Message::DataSet(set)) => set,
                other => panic!("unexpected {other:?}"),
            })
            .collect();
        assert_eq!(parsed, messages);
        assert_eq!(Patch::from_messages(user(7), &parsed), Ok(patch));
    }

    #[test]
    fn reports_a_missing_block() {
        let mut messages = sample_patch().to_messages(user(1), DeviceId::DEFAULT);
        messages.remove(3);
        assert_eq!(
            Patch::from_messages(user(1), &messages),
            Err(PatchError::MissingBlock(PatchBlock::Delay))
        );
    }

    #[test]
    fn rejects_messages_for_another_slot() {
        let messages = sample_patch().to_messages(user(2), DeviceId::DEFAULT);
        assert_eq!(
            Patch::from_messages(user(1), &messages),
            Err(PatchError::WrongSlot {
                expected: user(1),
                found: user(2)
            })
        );
    }

    #[test]
    fn rejects_a_message_that_covers_part_of_a_block() {
        // A single-parameter DT1: REVERB SIZE of the temporary patch.
        let single = DataSet::new(
            DeviceId::DEFAULT,
            crate::Address::new([0x10, 0x00, 0x04, 0x02]).unwrap(),
            vec![0x00],
        )
        .unwrap();
        assert_eq!(
            Patch::from_messages(PatchSlot::Temporary, [&single]),
            Err(PatchError::PartialBlock(PatchBlock::Reverb))
        );
    }

    #[test]
    fn reports_a_block_that_appears_twice() {
        let mut messages = sample_patch().to_messages(user(1), DeviceId::DEFAULT);
        messages.push(messages[0].clone());
        assert_eq!(
            Patch::from_messages(user(1), &messages),
            Err(PatchError::DuplicateBlock(PatchBlock::Common))
        );
    }

    #[test]
    fn collects_a_backup_into_patches_per_slot() {
        let first = sample_patch();
        let mut second = Patch::new();
        second.set_name("Second").unwrap();
        let mut messages = first.to_messages(user(1), DeviceId::DEFAULT);
        messages.extend(second.to_messages(user(2), DeviceId::DEFAULT));

        let patches = collect_patches(&messages).unwrap();
        assert_eq!(patches.len(), 2);
        assert_eq!(patches[&user(1)], first);
        assert_eq!(patches[&user(2)], second);
    }

    fn backup() -> BTreeMap<UserPatch, Patch> {
        let mut patches = BTreeMap::new();
        patches.insert(UserPatch::new(1).unwrap(), sample_patch());
        patches.insert(UserPatch::new(28).unwrap(), Patch::new());
        patches
    }

    #[test]
    fn a_backup_of_user_patches_reads_back() {
        let bytes = user_patches_to_syx(&backup(), DeviceId::DEFAULT);
        assert_eq!(bytes.len(), 2 * 1526);
        assert_eq!(user_patches_from_syx(&bytes), Ok(backup()));
    }

    #[test]
    fn a_backup_with_anything_else_is_refused() {
        let mut stray = user_patches_to_syx(&backup(), DeviceId::DEFAULT);
        stray.push(0x00);
        assert_eq!(
            user_patches_from_syx(&stray),
            Err(SyxPatchError::NotOnlyPatchData)
        );
        let temporary: Vec<Message> = Patch::new()
            .to_messages(PatchSlot::Temporary, DeviceId::DEFAULT)
            .into_iter()
            .map(Message::DataSet)
            .collect();
        assert_eq!(
            user_patches_from_syx(&crate::syx::write(&temporary)),
            Err(SyxPatchError::OtherSlot(PatchSlot::Temporary))
        );
        let mut incomplete = Patch::new().to_messages(user(3), DeviceId::DEFAULT);
        incomplete.pop();
        let incomplete: Vec<Message> = incomplete.into_iter().map(Message::DataSet).collect();
        assert!(matches!(
            user_patches_from_syx(&crate::syx::write(&incomplete)),
            Err(SyxPatchError::Patch(PatchError::MissingBlock(_)))
        ));
    }

    #[test]
    fn reports_values_outside_their_range() {
        let mut messages = Patch::new().to_messages(user(1), DeviceId::DEFAULT);
        // Corrupt the upper OSC1 coarse tune (offset 02 of the upper tone block) to 0.
        let mut data = messages[1].data().to_vec();
        data[0x02] = 0;
        messages[1] = DataSet::new(DeviceId::DEFAULT, messages[1].address(), data).unwrap();
        let patch = Patch::from_messages(user(1), &messages).unwrap();
        assert_eq!(patch.out_of_range(), vec![(UPPER, "osc1_coarse_tune", 0)]);
    }

    fn reverb_size_dt1(value: u8) -> DataSet {
        // MIDI Implementation, example 1: REVERB SIZE of the temporary patch is at 10 00 04 02.
        DataSet::new(
            DeviceId::DEFAULT,
            crate::Address::new([0x10, 0x00, 0x04, 0x02]).unwrap(),
            vec![value],
        )
        .unwrap()
    }

    #[test]
    fn applies_a_dt1_for_a_single_parameter() {
        let mut patch = Patch::new();
        patch
            .apply(PatchSlot::Temporary, &reverb_size_dt1(3))
            .unwrap();
        let size = find(crate::params::effects::REVERB, "size").unwrap();
        assert_eq!(patch.get(PatchBlock::Reverb, size), Some(3));
    }

    #[test]
    fn applies_a_dt1_for_a_whole_block() {
        let source = sample_patch();
        let mut patch = Patch::new();
        for message in source.to_messages(user(4), DeviceId::DEFAULT) {
            patch.apply(user(4), &message).unwrap();
        }
        assert_eq!(patch, source);
    }

    #[test]
    fn rejects_a_dt1_that_runs_past_its_block() {
        // Three bytes from REVERB offset 08 would run past the 10-byte block.
        let message = DataSet::new(
            DeviceId::DEFAULT,
            crate::Address::new([0x10, 0x00, 0x04, 0x08]).unwrap(),
            vec![0, 0, 0],
        )
        .unwrap();
        assert_eq!(
            Patch::new().apply(PatchSlot::Temporary, &message),
            Err(PatchError::PastBlockEnd(PatchBlock::Reverb))
        );
    }

    #[test]
    fn rejects_a_dt1_for_another_slot() {
        assert_eq!(
            Patch::new().apply(user(1), &reverb_size_dt1(3)),
            Err(PatchError::WrongSlot {
                expected: user(1),
                found: PatchSlot::Temporary
            })
        );
    }

    #[test]
    fn pattern_blocks_are_kept_as_they_arrive() {
        let pattern = PatchBlock::ArpeggioPattern(PatternNote::new(16).unwrap());
        let mut messages = Patch::new().to_messages(user(1), DeviceId::DEFAULT);
        let data: Vec<u8> = (0..66).map(|i| i % 16).collect();
        messages[21] =
            DataSet::new(DeviceId::DEFAULT, messages[21].address(), data.clone()).unwrap();
        let patch = Patch::from_messages(user(1), &messages).unwrap();
        assert_eq!(patch.block(pattern), data.as_slice());
    }

    /// A `.syx` file as a backup stores one patch: its 22 DT1 messages.
    fn one_patch_file(patch: &Patch, slot: PatchSlot) -> Vec<u8> {
        let messages: Vec<Message> = patch
            .to_messages(slot, DeviceId::DEFAULT)
            .into_iter()
            .map(Message::DataSet)
            .collect();
        crate::syx::write(&messages)
    }

    #[test]
    fn reads_a_backup_file_for_its_slot() {
        let file = one_patch_file(&sample_patch(), user(3));
        assert_eq!(Patch::from_syx(user(3), &file), Ok(sample_patch()));
    }

    #[test]
    fn refuses_a_backup_file_for_another_slot() {
        let file = one_patch_file(&sample_patch(), user(3));
        assert!(matches!(
            Patch::from_syx(user(4), &file),
            Err(SyxPatchError::Patch(PatchError::WrongSlot { .. }))
        ));
    }

    #[test]
    fn refuses_anything_besides_the_patch() {
        let mut with_request = one_patch_file(&sample_patch(), user(3));
        with_request.extend(crate::sysex::identity_request(DeviceId::BROADCAST));
        assert_eq!(
            Patch::from_syx(user(3), &with_request),
            Err(SyxPatchError::NotOnlyPatchData)
        );
        let mut with_stray_byte = one_patch_file(&sample_patch(), user(3));
        with_stray_byte.push(0x00);
        assert_eq!(
            Patch::from_syx(user(3), &with_stray_byte),
            Err(SyxPatchError::NotOnlyPatchData)
        );
        let damaged = &one_patch_file(&sample_patch(), user(3))[..100];
        assert_eq!(
            Patch::from_syx(user(3), damaged),
            Err(SyxPatchError::NotOnlyPatchData)
        );
    }

    #[test]
    fn refuses_an_incomplete_patch() {
        let messages: Vec<Message> = sample_patch()
            .to_messages(user(3), DeviceId::DEFAULT)
            .into_iter()
            .take(21)
            .map(Message::DataSet)
            .collect();
        let file = crate::syx::write(&messages);
        assert!(matches!(
            Patch::from_syx(user(3), &file),
            Err(SyxPatchError::Patch(PatchError::MissingBlock(_)))
        ));
    }

    #[test]
    fn a_patch_survives_its_bytes_and_back() {
        let patch = sample_patch();
        assert_eq!(patch.bytes().len(), PATCH_DATA_SIZE);
        assert_eq!(&patch.bytes()[..12], b"Test Lead   ");
        assert_eq!(Patch::from_bytes(patch.bytes()), Ok(patch));
    }

    #[test]
    fn refuses_bytes_that_are_not_one_patch() {
        assert_eq!(Patch::from_bytes(&[0; 1239]), Err(DataError::Length(1239)));
        assert_eq!(Patch::from_bytes(&[]), Err(DataError::Length(0)));
        // SysEx carries only 7-bit data, so such a patch could not be sent.
        let mut data = sample_patch().bytes().to_vec();
        data[100] = 0x80;
        assert_eq!(
            Patch::from_bytes(&data),
            Err(DataError::Not7Bit { offset: 100 })
        );
    }

    #[test]
    fn writes_a_file_with_one_patch_for_a_slot() {
        let file = sample_patch().to_syx(PatchSlot::Temporary, DeviceId::DEFAULT);
        assert_eq!(file, one_patch_file(&sample_patch(), PatchSlot::Temporary));
        assert_eq!(file.len(), 1526);
    }

    #[test]
    fn reads_the_patches_of_a_file_for_any_slot() {
        let mut file = one_patch_file(&sample_patch(), PatchSlot::Temporary);
        file.extend(one_patch_file(&Patch::new(), user(5)));
        let patches = patches_from_syx(&file).unwrap();
        assert_eq!(patches.len(), 2);
        assert_eq!(patches[&PatchSlot::Temporary], sample_patch());
        assert_eq!(patches[&user(5)], Patch::new());
        // A file without messages holds no patches.
        assert_eq!(patches_from_syx(&[]), Ok(BTreeMap::new()));
    }

    #[test]
    fn reads_no_patches_from_a_file_with_anything_else() {
        let mut file = one_patch_file(&sample_patch(), PatchSlot::Temporary);
        file.extend(crate::sysex::identity_request(DeviceId::BROADCAST));
        assert_eq!(
            patches_from_syx(&file),
            Err(SyxPatchError::NotOnlyPatchData)
        );
        // Without the last block of the second patch: a pattern block of 66
        // data bytes, 79 bytes as a message.
        let mut incomplete = one_patch_file(&sample_patch(), user(2));
        incomplete.extend(one_patch_file(&sample_patch(), user(3)));
        incomplete.truncate(incomplete.len() - 79);
        assert!(matches!(
            patches_from_syx(&incomplete),
            Err(SyxPatchError::Patch(PatchError::MissingBlock(_)))
        ));
    }
}
