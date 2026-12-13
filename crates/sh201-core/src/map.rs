//! The SH-201 address map (MIDI Implementation v1.00, "Parameter Address Map").

use crate::address::Address;

/// Start of the System Common block.
pub const SYSTEM_COMMON: Address = Address::masked([0x01, 0x00, 0x00, 0x00]);
/// Size of the System Common block in bytes.
pub const SYSTEM_COMMON_SIZE: usize = 0x21;
/// The span one RQ1 asks for to read a whole patch: from the start of Patch
/// Common to the end of the last arpeggio pattern (size 00 00 15 42).
pub const PATCH_SPAN: u32 = 0x15 * 128 + 0x42;
/// The data bytes of one patch: the sum of its 22 block sizes.
pub const PATCH_DATA_SIZE: usize = 1240;

const TEMPORARY_PATCH: u8 = 0x10;
const USER_PATCHES: u8 = 0x20;
const USER_PATCH_COUNT: u8 = 32;
const PATTERN_COUNT: u8 = 16;
/// Third address byte of the first arpeggio pattern block.
const FIRST_PATTERN_PAGE: u8 = 0x06;

/// One of the two tones of a patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tone {
    /// Tone 1.
    Upper,
    /// Tone 2.
    Lower,
}

/// An arpeggio pattern note, 1–16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PatternNote(u8);

impl PatternNote {
    /// The pattern for note `number` (1–16), or `None` outside that range.
    pub fn new(number: u8) -> Option<Self> {
        number
            .checked_sub(1)
            .filter(|index| *index < PATTERN_COUNT)
            .map(Self)
    }

    /// The note number, 1–16.
    pub const fn number(self) -> u8 {
        self.0 + 1
    }
}

/// A parameter block inside a patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PatchBlock {
    Common,
    Tone(Tone),
    Delay,
    Reverb,
    ArpeggioCommon,
    ArpeggioPattern(PatternNote),
}

impl PatchBlock {
    /// All 22 blocks of a patch, in address order.
    pub fn all() -> impl Iterator<Item = PatchBlock> {
        [
            Self::Common,
            Self::Tone(Tone::Upper),
            Self::Tone(Tone::Lower),
            Self::Delay,
            Self::Reverb,
            Self::ArpeggioCommon,
        ]
        .into_iter()
        .chain((0..PATTERN_COUNT).map(|index| Self::ArpeggioPattern(PatternNote(index))))
    }

    /// Size of the block in bytes.
    pub const fn size(self) -> usize {
        match self {
            Self::Common => 0x21,
            Self::Tone(_) => 0x40,
            Self::Delay => 0x05,
            Self::Reverb => 0x0A,
            Self::ArpeggioCommon => 0x08,
            Self::ArpeggioPattern(_) => 0x42,
        }
    }

    /// The third address byte: where the block starts inside a patch, in 128-byte pages.
    const fn page(self) -> u8 {
        match self {
            Self::Common => 0x00,
            Self::Tone(Tone::Upper) => 0x01,
            Self::Tone(Tone::Lower) => 0x02,
            Self::Delay => 0x03,
            Self::Reverb => 0x04,
            Self::ArpeggioCommon => 0x05,
            Self::ArpeggioPattern(note) => FIRST_PATTERN_PAGE + note.0,
        }
    }

    fn from_page(page: u8) -> Option<Self> {
        match page {
            0x00 => Some(Self::Common),
            0x01 => Some(Self::Tone(Tone::Upper)),
            0x02 => Some(Self::Tone(Tone::Lower)),
            0x03 => Some(Self::Delay),
            0x04 => Some(Self::Reverb),
            0x05 => Some(Self::ArpeggioCommon),
            _ => page
                .checked_sub(FIRST_PATTERN_PAGE)
                .filter(|index| *index < PATTERN_COUNT)
                .map(|index| Self::ArpeggioPattern(PatternNote(index))),
        }
    }
}

/// A user patch, 1–32. The panel shows them as A-1 to D-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserPatch(u8);

impl UserPatch {
    /// User patch `number` (1–32), or `None` outside that range.
    pub fn new(number: u8) -> Option<Self> {
        number
            .checked_sub(1)
            .filter(|index| *index < USER_PATCH_COUNT)
            .map(Self)
    }

    /// The patch number, 1–32.
    pub const fn number(self) -> u8 {
        self.0 + 1
    }

    /// The panel label: bank A–D and number 1–8, for example "A-1".
    pub fn label(self) -> String {
        format!("{}-{}", char::from(b'A' + self.0 / 8), self.0 % 8 + 1)
    }

    /// All 32 user patches, in order.
    pub fn all() -> impl Iterator<Item = UserPatch> {
        (0..USER_PATCH_COUNT).map(Self)
    }
}

/// Where a patch lives in the SH-201's memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PatchSlot {
    /// The edit buffer: the sound the synth plays right now.
    Temporary,
    User(UserPatch),
}

impl PatchSlot {
    /// Start address of the patch.
    pub const fn base(self) -> Address {
        match self {
            Self::Temporary => Address::masked([TEMPORARY_PATCH, 0x00, 0x00, 0x00]),
            Self::User(patch) => Address::masked([USER_PATCHES, patch.0, 0x00, 0x00]),
        }
    }

    /// Start address of a block of this patch.
    pub const fn block_address(self, block: PatchBlock) -> Address {
        let [a, b, _, _] = self.base().bytes();
        Address::masked([a, b, block.page(), 0x00])
    }

    fn from_prefix(a: u8, b: u8) -> Option<Self> {
        match (a, b) {
            (TEMPORARY_PATCH, 0x00) => Some(Self::Temporary),
            (USER_PATCHES, index) if index < USER_PATCH_COUNT => Some(Self::User(UserPatch(index))),
            _ => None,
        }
    }
}

/// A position inside a patch block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Location {
    pub slot: PatchSlot,
    pub block: PatchBlock,
    /// Byte offset inside the block.
    pub offset: u8,
}

/// Finds the patch, block and offset of an address, or `None` when the
/// address is not inside a patch block.
pub fn locate(address: Address) -> Option<Location> {
    let [a, b, page, offset] = address.bytes();
    let slot = PatchSlot::from_prefix(a, b)?;
    let block = PatchBlock::from_page(page)?;
    (usize::from(offset) < block.size()).then_some(Location {
        slot,
        block,
        offset,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(number: u8) -> PatchSlot {
        PatchSlot::User(UserPatch::new(number).unwrap())
    }

    fn last_pattern() -> PatchBlock {
        PatchBlock::ArpeggioPattern(PatternNote::new(16).unwrap())
    }

    #[test]
    fn user_patch_numbers_run_from_1_to_32() {
        assert!(UserPatch::new(0).is_none());
        assert_eq!(UserPatch::new(32).map(UserPatch::number), Some(32));
        assert!(UserPatch::new(33).is_none());
        assert_eq!(UserPatch::all().count(), 32);
    }

    #[test]
    fn user_patch_labels_follow_the_panel_banks() {
        let label = |number| UserPatch::new(number).unwrap().label();
        assert_eq!(label(1), "A-1");
        assert_eq!(label(8), "A-8");
        assert_eq!(label(9), "B-1");
        assert_eq!(label(32), "D-8");
    }

    #[test]
    fn pattern_notes_run_from_1_to_16() {
        assert!(PatternNote::new(0).is_none());
        assert_eq!(PatternNote::new(16).map(PatternNote::number), Some(16));
        assert!(PatternNote::new(17).is_none());
    }

    #[test]
    fn patch_bases_match_the_address_map() {
        assert_eq!(
            PatchSlot::Temporary.base().bytes(),
            [0x10, 0x00, 0x00, 0x00]
        );
        assert_eq!(user(1).base().bytes(), [0x20, 0x00, 0x00, 0x00]);
        assert_eq!(user(32).base().bytes(), [0x20, 0x1F, 0x00, 0x00]);
    }

    #[test]
    fn block_addresses_match_the_address_map() {
        // MIDI Implementation, example 2: PATCH DELAY of USER PATCH:003 starts at 20 02 03 00.
        assert_eq!(
            user(3).block_address(PatchBlock::Delay).bytes(),
            [0x20, 0x02, 0x03, 0x00]
        );
        assert_eq!(
            PatchSlot::Temporary
                .block_address(PatchBlock::Tone(Tone::Lower))
                .bytes(),
            [0x10, 0x00, 0x02, 0x00]
        );
        assert_eq!(
            PatchSlot::Temporary.block_address(last_pattern()).bytes(),
            [0x10, 0x00, 0x15, 0x00]
        );
    }

    #[test]
    fn a_patch_has_22_blocks_holding_1240_bytes() {
        assert_eq!(PatchBlock::all().count(), 22);
        let total: usize = PatchBlock::all().map(PatchBlock::size).sum();
        assert_eq!(total, PATCH_DATA_SIZE);
    }

    #[test]
    fn the_patch_span_ends_with_the_last_pattern() {
        // MIDI Implementation, example 3: a whole patch is requested with size 00 00 15 42.
        let base = PatchSlot::Temporary.base();
        let last = last_pattern();
        let end = PatchSlot::Temporary
            .block_address(last)
            .offset(last.size() as u32)
            .unwrap();
        assert_eq!(end.linear() - base.linear(), PATCH_SPAN);
    }

    #[test]
    fn locates_a_parameter_address() {
        // MIDI Implementation, example 1: REVERB SIZE of the temporary patch is at 10 00 04 02.
        let address = Address::new([0x10, 0x00, 0x04, 0x02]).unwrap();
        assert_eq!(
            locate(address),
            Some(Location {
                slot: PatchSlot::Temporary,
                block: PatchBlock::Reverb,
                offset: 2
            })
        );
    }

    #[test]
    fn locates_the_start_of_every_block() {
        for block in PatchBlock::all() {
            let address = user(5).block_address(block);
            assert_eq!(
                locate(address),
                Some(Location {
                    slot: user(5),
                    block,
                    offset: 0
                })
            );
        }
    }

    #[test]
    fn does_not_locate_addresses_outside_the_patches() {
        for bytes in [
            [0x01, 0x00, 0x00, 0x00], // System Common
            [0x20, 0x20, 0x00, 0x00], // a 33rd user patch
            [0x10, 0x00, 0x16, 0x00], // past the last block
            [0x10, 0x00, 0x03, 0x05], // past the end of the 5-byte Delay block
        ] {
            assert_eq!(locate(Address::new(bytes).unwrap()), None, "{bytes:02X?}");
        }
    }
}
