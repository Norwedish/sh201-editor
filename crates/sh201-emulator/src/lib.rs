//! A software SH-201 for tests. It answers the SysEx messages the real synth
//! answers, as the MIDI Implementation documents them and as hardware
//! session 1 confirmed:
//!
//! - an Identity Request gets the identity the hardware reported;
//! - an RQ1 gets one DT1 per block inside the requested range, about 20 ms
//!   apart, but only when the range starts and ends on block boundaries;
//!   otherwise nothing is sent, as the MIDI Implementation describes;
//! - a DT1 is stored, whether it covers a whole block or one parameter;
//! - CC 2 and CC 4 set the audio filter of EXT IN, which has no address.
//!
//! [`sound`] is its sound over USB: a test tone.
//!
//! No SH-201 block is larger than 256 bytes, so every block fits in one DT1
//! and the packet split of the MIDI Implementation never applies.

pub mod sound;

use std::time::Duration;

use sh201_core::Address;
use sh201_core::audio_filter::{self, AudioFilter};
use sh201_core::cc::{cc_for, cc_value};
use sh201_core::map::{PatchBlock, PatchSlot, SYSTEM_COMMON, UserPatch, locate};
use sh201_core::params::system::{self, SystemCommon};
use sh201_core::params::{Param, address, find};
use sh201_core::patch::{Patch, PatchError};
use sh201_core::program::PatchNumber;
use sh201_core::sysex::{
    DataRequest, DataSet, DeviceId, IdentityReply, Message, ROLAND_ID, SH201_FAMILY, parse,
};

/// The software revision the hardware reported in session 1.
pub const REVISION: [u8; 4] = [0x00, 0x03, 0x00, 0x00];
/// A Control Change; the synth's channel is added to it.
const CONTROL_CHANGE: u8 = 0xB0;
/// A Program Change; the synth's channel is added to it.
const PROGRAM_CHANGE: u8 = 0xC0;
/// The controller numbers of Bank Select MSB and LSB.
const BANK_SELECT_MSB: u8 = 0x00;
const BANK_SELECT_LSB: u8 = 0x20;

/// How the emulator behaves in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Pause before every reply after the first. The MIDI Implementation
    /// gives about 20 ms between packets.
    pub reply_gap: Duration,
    /// When set, a DT1 that arrives sooner than this after the previous
    /// accepted DT1 is dropped, like an overflowing receive buffer.
    /// HW-UNVERIFIED: the real limit is unknown.
    pub min_receive_gap: Option<Duration>,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            reply_gap: Duration::from_millis(20),
            min_receive_gap: None,
        }
    }
}

/// A message the emulator sends, after a pause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// Pause before this message.
    pub delay: Duration,
    /// The complete SysEx message.
    pub bytes: Vec<u8>,
}

/// A software SH-201.
#[derive(Debug, Clone)]
pub struct Emulator {
    device: DeviceId,
    timing: Timing,
    system: SystemCommon,
    temporary: Patch,
    user: Vec<Patch>,
    /// The 32 preset patches, which have no address: blank ones here.
    preset: Vec<Patch>,
    /// The last Bank Select MSB and LSB received.
    bank_select: [u8; 2],
    audio_filter: AudioFilter,
    last_write: Option<Duration>,
    dropped_writes: usize,
}

impl Default for Emulator {
    fn default() -> Self {
        Self::new()
    }
}

impl Emulator {
    /// An SH-201 with the factory device ID, default timing and blank patches.
    pub fn new() -> Self {
        Self::with_timing(Timing::default())
    }

    /// An SH-201 with the given timing.
    pub fn with_timing(timing: Timing) -> Self {
        let system = SystemCommon::new();
        let [msb, lsb, _] = system
            .current_patch()
            .map_or([0; 3], |patch| patch.bank_select());
        Self {
            device: DeviceId::DEFAULT,
            timing,
            system,
            temporary: Patch::new(),
            user: UserPatch::all().map(|_| Patch::new()).collect(),
            preset: UserPatch::all().map(|_| Patch::new()).collect(),
            bank_select: [msb, lsb],
            audio_filter: AudioFilter::default(),
            last_write: None,
            dropped_writes: 0,
        }
    }

    /// The patch stored in a slot.
    pub fn patch(&self, slot: PatchSlot) -> &Patch {
        match slot {
            PatchSlot::Temporary => &self.temporary,
            PatchSlot::User(patch) => &self.user[user_index(patch)],
        }
    }

    /// Replaces the patch in a slot, to set up a test.
    pub fn set_patch(&mut self, slot: PatchSlot, patch: Patch) {
        *self.patch_mut(slot) = patch;
    }

    /// How many DT1 messages were dropped because they arrived too fast.
    pub fn dropped_writes(&self) -> usize {
        self.dropped_writes
    }

    /// The audio filter of EXT IN.
    pub fn audio_filter(&self) -> &AudioFilter {
        &self.audio_filter
    }

    /// The system settings, with every setting at its minimum at first.
    pub fn system(&self) -> &SystemCommon {
        &self.system
    }

    /// What the synth does when a system setting changes in its menus: it
    /// stores the value and sends it as a DT1, as Transmit Edit Data does on
    /// the hardware (Task 22a). `None`, changing nothing, for another
    /// parameter or a value outside the range.
    pub fn system_change(&mut self, param: &Param, value: u16) -> Option<Vec<u8>> {
        let data = param.encode(value)?;
        if !self.system.set(param, value) {
            return None;
        }
        DataSet::new(self.device, system::address(param), data)
            .ok()
            .map(|message| message.to_bytes())
    }

    /// What the synth does when an AUDIO FILTER knob on its panel turns: it
    /// changes the filter and sends the knob's Control Change, CC 2 or CC 4
    /// (seen on the hardware on 2026-12-15). `None`, changing nothing, for
    /// another parameter or a value outside the range.
    pub fn audio_filter_change(&mut self, param: &Param, value: u16) -> Option<Vec<u8>> {
        let message = audio_filter::message(self.channel(), param, value)?;
        self.audio_filter.set(param, value);
        Some(message.to_vec())
    }

    /// What the synth does when a user patch is chosen on its panel, as
    /// hardware session 2 saw: it loads the patch into the temporary patch,
    /// sends Bank Select and a Program Change, and then a DT1 of the patch
    /// number in System Common.
    pub fn choose_patch(&mut self, patch: UserPatch) -> Vec<Vec<u8>> {
        let chosen = PatchNumber::from_user(patch);
        self.choose(chosen);
        let patch_number = DataSet::new(self.device, SYSTEM_COMMON, chosen.bank_select().to_vec())
            .ok()
            .map(|message| message.to_bytes());
        chosen
            .messages(self.channel())
            .map(Vec::from)
            .unwrap_or_default()
            .into_iter()
            .chain(patch_number)
            .collect()
    }

    /// What the synth does when a control on its panel, or a parameter in its
    /// menus, changes a value of the temporary patch: it stores the value and
    /// sends it. A parameter with a CC number goes out as that Control Change,
    /// with a CC value that the SH-201 maps back to the raw value
    /// (`cc::cc_value`); any other parameter as a DT1, as Transmit Edit Data
    /// does (hardware session 2).
    pub fn panel_change(
        &mut self,
        block: PatchBlock,
        param: &Param,
        value: u16,
    ) -> Result<Vec<u8>, PatchError> {
        let out_of_range = PatchError::OutOfRange {
            param: param.id,
            value,
        };
        self.temporary.set(block, param, value)?;
        if let Some(cc) = cc_for(block, param.id) {
            let value = cc_value(param, value).ok_or(out_of_range)?;
            return Ok(vec![CONTROL_CHANGE | self.channel(), cc, value]);
        }
        let data = param.encode(value).ok_or(out_of_range)?;
        let message = DataSet::new(
            self.device,
            address(PatchSlot::Temporary, block, param),
            data,
        )
        .map_err(|_| out_of_range)?;
        Ok(message.to_bytes())
    }

    /// Handles one complete message received at `at` (time since the start
    /// of the session) and returns the replies.
    pub fn receive(&mut self, at: Duration, bytes: &[u8]) -> Vec<Reply> {
        if let [status, number, value] = *bytes
            && status == CONTROL_CHANGE | self.channel()
        {
            // Of the other Control Changes, only the audio filter's are
            // handled.
            match number {
                BANK_SELECT_MSB | BANK_SELECT_LSB if self.receives("rx_bank_select") => {
                    let index = usize::from(number == BANK_SELECT_LSB);
                    if let Some(slot) = self.bank_select.get_mut(index) {
                        *slot = value;
                    }
                }
                _ => {
                    self.audio_filter.control_change(number, value);
                }
            }
            return Vec::new();
        }
        if let [status, program] = *bytes
            && status == PROGRAM_CHANGE | self.channel()
        {
            if self.receives("rx_program_change") {
                self.program_change(program);
            }
            return Vec::new();
        }
        match parse(bytes) {
            Ok(Message::IdentityRequest(device)) if self.is_addressed(device) => vec![Reply {
                delay: Duration::ZERO,
                bytes: self.identity().to_bytes(),
            }],
            Ok(Message::DataRequest(request)) if self.is_addressed(request.device()) => {
                self.answer(&request)
            }
            Ok(Message::DataSet(set)) if self.is_addressed(set.device()) => {
                self.write(at, &set);
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn patch_mut(&mut self, slot: PatchSlot) -> &mut Patch {
        match slot {
            PatchSlot::Temporary => &mut self.temporary,
            PatchSlot::User(patch) => &mut self.user[user_index(patch)],
        }
    }

    /// A Program Change chooses a patch in the group that the last Bank
    /// Select names, or without Receive Bank Select, in the current group.
    fn program_change(&mut self, program: u8) {
        let current = self.system.current_patch().map(|patch| patch.bank_select());
        let [msb, lsb] = match current {
            Some([msb, lsb, _]) if !self.receives("rx_bank_select") => [msb, lsb],
            _ => self.bank_select,
        };
        if let Some(patch) = PatchNumber::from_bank_select(msb, lsb, program) {
            self.choose(patch);
        }
    }

    /// Loads a patch into the temporary patch, and names it in System Common.
    fn choose(&mut self, patch: PatchNumber) {
        let [_, _, program] = patch.bank_select();
        let source = match patch.user() {
            Some(user) => self.user.get(user_index(user)),
            None => self.preset.get(usize::from(program)),
        };
        self.temporary = source.cloned().unwrap_or_default();
        self.system.set_current_patch(patch);
    }

    /// Whether a system switch is on, such as Receive Program Change.
    fn receives(&self, id: &str) -> bool {
        find(system::PARAMS, id).and_then(|param| self.system.get(param)) == Some(1)
    }

    /// The MIDI channel the synth listens and sends on: its Rx/Tx Channel, 0
    /// to 15 for channels 1 to 16. Channel 1 at first, as in hardware
    /// session 2.
    fn channel(&self) -> u8 {
        find(system::PARAMS, "rx_tx_channel")
            .and_then(|param| self.system.get(param))
            .and_then(|channel| u8::try_from(channel).ok())
            .unwrap_or(0)
    }

    fn is_addressed(&self, device: DeviceId) -> bool {
        device == self.device || device == DeviceId::BROADCAST
    }

    fn identity(&self) -> IdentityReply {
        IdentityReply {
            device: self.device,
            manufacturer: ROLAND_ID,
            family: SH201_FAMILY,
            family_number: [0x00, 0x00],
            revision: REVISION,
        }
    }

    /// One DT1 per block inside the requested range, or nothing when the
    /// range does not start and end on block boundaries.
    fn answer(&self, request: &DataRequest) -> Vec<Reply> {
        let start = request.address().linear();
        let end = start + request.size();
        let blocks: Vec<(Address, &[u8])> = self
            .blocks()
            .filter(|(address, data)| {
                address.linear() >= start && address.linear() + data.len() as u32 <= end
            })
            .collect();
        let covers_range = match (blocks.first(), blocks.last()) {
            (Some((first, _)), Some((last, data))) => {
                first.linear() == start && last.linear() + data.len() as u32 == end
            }
            _ => false,
        };
        if !covers_range {
            return Vec::new();
        }
        blocks
            .into_iter()
            .enumerate()
            .filter_map(|(index, (address, data))| {
                let message = DataSet::new(self.device, address, data.to_vec()).ok()?;
                let delay = if index == 0 {
                    Duration::ZERO
                } else {
                    self.timing.reply_gap
                };
                Some(Reply {
                    delay,
                    bytes: message.to_bytes(),
                })
            })
            .collect()
    }

    /// Every block the SH-201 can send, with its start address: System
    /// Common and the 22 blocks of the temporary and the 32 user patches.
    fn blocks(&self) -> impl Iterator<Item = (Address, &[u8])> {
        let slots =
            std::iter::once(PatchSlot::Temporary).chain(UserPatch::all().map(PatchSlot::User));
        std::iter::once((SYSTEM_COMMON, self.system.data())).chain(slots.flat_map(move |slot| {
            PatchBlock::all()
                .map(move |block| (slot.block_address(block), self.patch(slot).block(block)))
        }))
    }

    fn write(&mut self, at: Duration, set: &DataSet) {
        if let (Some(gap), Some(last)) = (self.timing.min_receive_gap, self.last_write)
            && at.saturating_sub(last) < gap
        {
            self.dropped_writes += 1;
            return;
        }
        self.last_write = Some(at);

        if self.system.apply(set).is_some() {
            return;
        }
        // HW-UNVERIFIED: the real SH-201 may store a DT1 to a user patch only
        // after WRITE is pressed; the emulator stores it at once.
        if let Some(location) = locate(set.address()) {
            // The SH-201 ignores data it cannot store, such as a write past a block.
            let _ignored = self.patch_mut(location.slot).apply(location.slot, set);
        }
    }
}

fn user_index(patch: UserPatch) -> usize {
    usize::from(patch.number() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh201_core::Address;
    use sh201_core::audio_filter;
    use sh201_core::map::{PATCH_SPAN, PatchBlock, PatchSlot, SYSTEM_COMMON, UserPatch};
    use sh201_core::params::{address, effects, find, system, tone};
    use sh201_core::patch::Patch;
    use sh201_core::program::Group;
    use sh201_core::sysex::{DataRequest, DataSet, DeviceId, Message, identity_request, parse};

    const MS: Duration = Duration::from_millis(1);

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn user(number: u8) -> PatchSlot {
        PatchSlot::User(UserPatch::new(number).unwrap())
    }

    fn whole_patch_request(slot: PatchSlot) -> Vec<u8> {
        DataRequest::new(DeviceId::DEFAULT, slot.base(), PATCH_SPAN)
            .unwrap()
            .to_bytes()
    }

    /// Parses replies that must all be DT1 messages.
    fn data_sets(replies: &[Reply]) -> Vec<DataSet> {
        replies
            .iter()
            .map(|reply| match parse(&reply.bytes) {
                Ok(Message::DataSet(set)) => set,
                other => panic!("not a DT1: {other:?}"),
            })
            .collect()
    }

    fn sample_patch() -> Patch {
        let mut patch = Patch::new();
        patch.set_name("Emulated").unwrap();
        let size = find(effects::REVERB, "size").unwrap();
        patch.set(PatchBlock::Reverb, size, 5).unwrap();
        patch
    }

    #[test]
    fn answers_the_identity_request_like_the_hardware() {
        let mut synth = Emulator::new();
        let replies = synth.receive(Duration::ZERO, &identity_request(DeviceId::BROADCAST));
        assert_eq!(replies.len(), 1);
        assert_eq!(
            replies[0].bytes,
            hex("F0 7E 10 06 02 41 16 02 00 00 00 03 00 00 F7")
        );
    }

    #[test]
    fn ignores_an_identity_request_for_another_device() {
        let mut synth = Emulator::new();
        let other = DeviceId::new(0x11).unwrap();
        assert!(
            synth
                .receive(Duration::ZERO, &identity_request(other))
                .is_empty()
        );
    }

    #[test]
    fn answers_a_whole_patch_request_for_every_slot_with_22_dt1_messages() {
        let mut synth = Emulator::new();
        let slots =
            std::iter::once(PatchSlot::Temporary).chain(UserPatch::all().map(PatchSlot::User));
        for slot in slots {
            let replies = synth.receive(Duration::ZERO, &whole_patch_request(slot));
            assert_eq!(replies.len(), 22, "{slot:?}");
            let sets = data_sets(&replies);
            assert_eq!(
                Patch::from_messages(slot, &sets).as_ref(),
                Ok(synth.patch(slot))
            );
        }
    }

    #[test]
    fn spaces_replies_like_the_hardware() {
        let mut synth = Emulator::new();
        let replies = synth.receive(Duration::ZERO, &whole_patch_request(user(1)));
        assert_eq!(replies[0].delay, Duration::ZERO);
        assert!(replies[1..].iter().all(|reply| reply.delay == 20 * MS));
    }

    #[test]
    fn answers_a_single_block_request() {
        let mut synth = Emulator::new();
        // MIDI Implementation, example 2: PATCH DELAY of USER PATCH:003.
        let replies = synth.receive(
            Duration::ZERO,
            &hex("F0 41 10 00 00 16 11 20 02 03 00 00 00 00 05 56 F7"),
        );
        let sets = data_sets(&replies);
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].address().bytes(), [0x20, 0x02, 0x03, 0x00]);
        assert_eq!(sets[0].data().len(), 5);
    }

    #[test]
    fn answers_a_system_common_request() {
        let mut synth = Emulator::new();
        let request = DataRequest::new(DeviceId::DEFAULT, SYSTEM_COMMON, 0x21).unwrap();
        let sets = data_sets(&synth.receive(Duration::ZERO, &request.to_bytes()));
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].data().len(), 0x21);
    }

    #[test]
    fn ignores_requests_that_do_not_follow_block_boundaries() {
        let mut synth = Emulator::new();
        let inside = Address::new([0x10, 0x00, 0x04, 0x02]).unwrap();
        let request = DataRequest::new(DeviceId::DEFAULT, inside, 1).unwrap();
        assert!(
            synth
                .receive(Duration::ZERO, &request.to_bytes())
                .is_empty()
        );
    }

    #[test]
    fn a_written_patch_reads_back() {
        let mut synth = Emulator::new();
        let written = sample_patch();
        for (index, message) in written
            .to_messages(user(5), DeviceId::DEFAULT)
            .iter()
            .enumerate()
        {
            let at = Duration::from_millis(20 * index as u64);
            assert!(synth.receive(at, &message.to_bytes()).is_empty());
        }
        let replies = synth.receive(Duration::from_secs(1), &whole_patch_request(user(5)));
        assert_eq!(
            Patch::from_messages(user(5), &data_sets(&replies)),
            Ok(written)
        );
    }

    #[test]
    fn a_single_parameter_write_changes_the_temporary_patch() {
        let mut synth = Emulator::new();
        // MIDI Implementation, example 1, with value 3: REVERB SIZE of the temporary patch.
        synth.receive(
            Duration::ZERO,
            &hex("F0 41 10 00 00 16 12 10 00 04 02 03 67 F7"),
        );
        let size = find(effects::REVERB, "size").unwrap();
        assert_eq!(
            synth
                .patch(PatchSlot::Temporary)
                .get(PatchBlock::Reverb, size),
            Some(3)
        );
    }

    #[test]
    fn drops_writes_that_arrive_too_fast() {
        let mut synth = Emulator::with_timing(Timing {
            min_receive_gap: Some(10 * MS),
            ..Timing::default()
        });
        let write = |value: u8| {
            DataSet::new(
                DeviceId::DEFAULT,
                Address::new([0x10, 0x00, 0x04, 0x02]).unwrap(),
                vec![value],
            )
            .unwrap()
            .to_bytes()
        };
        synth.receive(Duration::ZERO, &write(1));
        synth.receive(5 * MS, &write(2));
        assert_eq!(synth.dropped_writes(), 1);
        synth.receive(20 * MS, &write(4));
        let size = find(effects::REVERB, "size").unwrap();
        assert_eq!(
            synth
                .patch(PatchSlot::Temporary)
                .get(PatchBlock::Reverb, size),
            Some(4)
        );
    }

    const UPPER: PatchBlock = PatchBlock::Tone(sh201_core::map::Tone::Upper);

    #[test]
    fn a_panel_control_with_a_cc_sends_the_cc_and_changes_the_temporary_patch() {
        let mut synth = Emulator::new();
        let cutoff = find(tone::PARAMS, "filter_cutoff").unwrap();
        assert_eq!(
            synth.panel_change(UPPER, cutoff, 90),
            Ok(vec![0xB0, 74, 90])
        );
        assert_eq!(
            synth.patch(PatchSlot::Temporary).get(UPPER, cutoff),
            Some(90)
        );
    }

    #[test]
    fn a_panel_knob_sends_the_cc_value_the_synth_would() {
        // Filter keyfollow 65 is the step that starts at CC value 68
        // (hardware session 2, part D).
        let mut synth = Emulator::new();
        let keyfollow = find(tone::PARAMS, "filter_keyfollow").unwrap();
        assert_eq!(
            synth.panel_change(UPPER, keyfollow, 65),
            Ok(vec![0xB0, 30, 68])
        );
    }

    #[test]
    fn a_parameter_without_a_cc_is_sent_as_a_dt1_like_transmit_edit_data() {
        let mut synth = Emulator::new();
        let drive = find(tone::PARAMS, "amp_overdrive_drive").unwrap();
        let bytes = synth.panel_change(UPPER, drive, 33).unwrap();
        let expected = DataSet::new(
            DeviceId::DEFAULT,
            address(PatchSlot::Temporary, UPPER, drive),
            vec![33],
        )
        .unwrap();
        assert_eq!(parse(&bytes), Ok(Message::DataSet(expected)));
        assert_eq!(
            synth.patch(PatchSlot::Temporary).get(UPPER, drive),
            Some(33)
        );
    }

    #[test]
    fn a_panel_value_outside_the_range_changes_nothing() {
        let mut synth = Emulator::new();
        let depth = find(tone::PARAMS, "filter_env_depth").unwrap();
        assert!(synth.panel_change(UPPER, depth, 0).is_err());
        assert_eq!(synth.patch(PatchSlot::Temporary), &Patch::new());
    }

    #[test]
    fn choosing_a_user_patch_loads_it_and_sends_bank_select_and_program_change() {
        let mut synth = Emulator::new();
        synth.set_patch(user(7), sample_patch());
        let patch_number = DataSet::new(DeviceId::DEFAULT, SYSTEM_COMMON, vec![87, 0, 6])
            .unwrap()
            .to_bytes();
        assert_eq!(
            synth.choose_patch(UserPatch::new(7).unwrap()),
            vec![
                vec![0xB0, 0x00, 87],
                vec![0xB0, 0x20, 0],
                vec![0xC0, 6],
                patch_number
            ]
        );
        assert_eq!(synth.patch(PatchSlot::Temporary), &sample_patch());
    }

    #[test]
    fn its_system_settings_start_valid_and_take_a_dt1() {
        let mut synth = Emulator::new();
        let level = find(system::PARAMS, "metronome_level").unwrap();
        let tune = find(system::PARAMS, "master_tune").unwrap();
        assert_eq!(synth.system().get(tune), Some(tune.min));
        let write = DataSet::new(DeviceId::DEFAULT, system::address(level), vec![6]).unwrap();
        assert!(synth.receive(Duration::ZERO, &write.to_bytes()).is_empty());
        assert_eq!(synth.system().get(level), Some(6));
    }

    #[test]
    fn a_system_setting_changed_on_the_panel_is_sent_as_a_dt1() {
        let mut synth = Emulator::new();
        let level = find(system::PARAMS, "metronome_level").unwrap();
        let bytes = synth.system_change(level, 3).unwrap();
        let expected = DataSet::new(DeviceId::DEFAULT, system::address(level), vec![3]).unwrap();
        assert_eq!(parse(&bytes), Ok(Message::DataSet(expected)));
        assert_eq!(synth.system().get(level), Some(3));
        assert_eq!(synth.system_change(level, 8), None);
    }

    /// Turns a system switch on, such as Receive Program Change.
    fn switch_on(synth: &mut Emulator, id: &str) {
        synth
            .system_change(find(system::PARAMS, id).unwrap(), 1)
            .unwrap();
    }

    fn send_all(synth: &mut Emulator, messages: [Vec<u8>; 3]) {
        for message in messages {
            assert!(synth.receive(Duration::ZERO, &message).is_empty());
        }
    }

    #[test]
    fn chooses_a_patch_over_midi_only_with_its_receive_switches_on() {
        let mut synth = Emulator::new();
        synth.set_patch(user(3), sample_patch());
        let a3 = PatchNumber::new(Group::User, 0, 3).unwrap();
        send_all(&mut synth, a3.messages(0).unwrap());
        assert_eq!(synth.patch(PatchSlot::Temporary), &Patch::new());
        switch_on(&mut synth, "rx_program_change");
        switch_on(&mut synth, "rx_bank_select");
        send_all(&mut synth, a3.messages(0).unwrap());
        assert_eq!(synth.patch(PatchSlot::Temporary), &sample_patch());
        assert_eq!(synth.system().current_patch(), Some(a3));
    }

    #[test]
    fn a_program_change_without_bank_select_stays_in_the_group() {
        let mut synth = Emulator::new();
        switch_on(&mut synth, "rx_program_change");
        let d8 = PatchNumber::new(Group::Preset, 3, 8).unwrap();
        send_all(&mut synth, d8.messages(0).unwrap());
        // The current patch was USER A-1, so program 31 is USER D-8.
        assert_eq!(
            synth.system().current_patch(),
            PatchNumber::new(Group::User, 3, 8)
        );
    }

    #[test]
    fn choosing_a_user_patch_on_the_panel_names_it_in_system_common() {
        let mut synth = Emulator::new();
        let seventh = UserPatch::new(7).unwrap();
        synth.choose_patch(seventh);
        assert_eq!(
            synth.system().current_patch(),
            Some(PatchNumber::from_user(seventh))
        );
    }

    #[test]
    fn listens_and_sends_on_its_own_channel() {
        let mut synth = Emulator::new();
        let channel = find(system::PARAMS, "rx_tx_channel").unwrap();
        synth.system_change(channel, 2).unwrap();
        let cutoff = audio_filter::target(2).unwrap();
        synth.receive(Duration::ZERO, &[0xB0, 2, 10]);
        assert_eq!(synth.audio_filter().get(cutoff), Some(0));
        synth.receive(Duration::ZERO, &[0xB2, 2, 10]);
        assert_eq!(synth.audio_filter().get(cutoff), Some(10));
        assert_eq!(
            synth.audio_filter_change(cutoff, 20),
            Some(vec![0xB2, 2, 20])
        );
        let upper_cutoff = find(tone::PARAMS, "filter_cutoff").unwrap();
        assert_eq!(
            synth.panel_change(UPPER, upper_cutoff, 90),
            Ok(vec![0xB2, 74, 90])
        );
        assert_eq!(
            synth.choose_patch(UserPatch::new(1).unwrap())[..3],
            [vec![0xB2, 0x00, 87], vec![0xB2, 0x20, 0], vec![0xC2, 0]]
        );
    }

    #[test]
    fn cc_2_and_4_on_its_channel_set_the_audio_filter() {
        let mut synth = Emulator::new();
        let cutoff = audio_filter::target(2).unwrap();
        let resonance = audio_filter::target(4).unwrap();
        assert!(synth.receive(Duration::ZERO, &[0xB0, 2, 127]).is_empty());
        synth.receive(Duration::ZERO, &[0xB0, 4, 30]);
        // Channel 2 is not the synth's.
        synth.receive(Duration::ZERO, &[0xB1, 4, 99]);
        assert_eq!(
            (
                synth.audio_filter().get(cutoff),
                synth.audio_filter().get(resonance)
            ),
            (Some(127), Some(30))
        );
        assert_eq!(synth.patch(PatchSlot::Temporary), &Patch::new());
    }

    #[test]
    fn an_audio_filter_knob_on_the_panel_sends_its_cc() {
        let mut synth = Emulator::new();
        let resonance = audio_filter::target(4).unwrap();
        assert_eq!(
            synth.audio_filter_change(resonance, 80),
            Some(vec![0xB0, 4, 80])
        );
        assert_eq!(synth.audio_filter().get(resonance), Some(80));
        assert_eq!(synth.audio_filter_change(resonance, 128), None);
        assert_eq!(synth.audio_filter().get(resonance), Some(80));
    }

    #[test]
    fn ignores_damaged_messages() {
        let mut synth = Emulator::new();
        let before = synth.patch(PatchSlot::Temporary).clone();
        let replies = synth.receive(
            Duration::ZERO,
            &hex("F0 41 10 00 00 16 12 10 00 04 02 03 00 F7"),
        );
        assert!(replies.is_empty());
        assert_eq!(synth.patch(PatchSlot::Temporary), &before);
    }
}
