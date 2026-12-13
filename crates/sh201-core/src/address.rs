//! Roland 4-byte addresses and sizes, 7 bits per byte.

use std::fmt;

/// The largest value four 7-bit bytes can hold.
const MAX_U28: u32 = (1 << 28) - 1;

/// A byte that does not fit in 7 bits, so SysEx cannot carry it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotSevenBit(pub u8);

impl fmt::Display for NotSevenBit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "byte {:#04X} does not fit in 7 bits", self.0)
    }
}

impl std::error::Error for NotSevenBit {}

/// A Roland 4-byte address. Each byte carries 7 bits, so the address space
/// is 28 bits wide and arithmetic carries into the next byte at 0x80.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address([u8; 4]);

impl Address {
    /// Builds an address from its four bytes, most significant first.
    pub fn new(bytes: [u8; 4]) -> Result<Self, NotSevenBit> {
        match bytes.iter().find(|&&byte| byte > 0x7F) {
            Some(&byte) => Err(NotSevenBit(byte)),
            None => Ok(Self(bytes)),
        }
    }

    /// Builds an address from bytes that are known to fit in 7 bits; a set
    /// top bit is dropped. Only for the crate's own address map.
    pub(crate) const fn masked(bytes: [u8; 4]) -> Self {
        let [a, b, c, d] = bytes;
        Self([a & 0x7F, b & 0x7F, c & 0x7F, d & 0x7F])
    }

    /// The four address bytes, most significant first.
    pub const fn bytes(self) -> [u8; 4] {
        self.0
    }

    /// The address as a plain number.
    pub fn linear(self) -> u32 {
        decode_u28(self.0)
    }

    /// Builds an address from a plain number, or `None` if it needs more than 28 bits.
    pub fn from_linear(value: u32) -> Option<Self> {
        encode_u28(value).map(Self)
    }

    /// The address `offset` bytes further on, or `None` past the end of the 28-bit space.
    pub fn offset(self, offset: u32) -> Option<Self> {
        self.linear()
            .checked_add(offset)
            .and_then(Self::from_linear)
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [a, b, c, d] = self.0;
        write!(f, "{a:02X} {b:02X} {c:02X} {d:02X}")
    }
}

/// Encodes a number as four 7-bit bytes, most significant first, the way
/// Roland encodes addresses and sizes. `None` if it needs more than 28 bits.
pub fn encode_u28(value: u32) -> Option<[u8; 4]> {
    if value > MAX_U28 {
        return None;
    }
    Some([21, 14, 7, 0].map(|shift| ((value >> shift) & 0x7F) as u8))
}

/// Decodes four 7-bit bytes, most significant first. Bit 7 of each byte is ignored.
pub fn decode_u28(bytes: [u8; 4]) -> u32 {
    bytes
        .iter()
        .fold(0, |value, &byte| (value << 7) | u32::from(byte & 0x7F))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(bytes: [u8; 4]) -> Address {
        Address::new(bytes).unwrap()
    }

    #[test]
    fn rejects_bytes_that_do_not_fit_in_7_bits() {
        assert_eq!(
            Address::new([0x20, 0x80, 0x00, 0x00]),
            Err(NotSevenBit(0x80))
        );
    }

    #[test]
    fn offset_carries_into_the_next_byte() {
        assert_eq!(
            address([0x00, 0x00, 0x00, 0x7F]).offset(1),
            Some(address([0x00, 0x00, 0x01, 0x00]))
        );
    }

    #[test]
    fn whole_patch_span_ends_at_the_documented_address() {
        // RQ1 example in the MIDI Implementation: size 00 00 15 42 from 20 00 00 00.
        let size = decode_u28([0x00, 0x00, 0x15, 0x42]);
        assert_eq!(size, 2754);
        assert_eq!(
            address([0x20, 0x00, 0x00, 0x00]).offset(size),
            Some(address([0x20, 0x00, 0x15, 0x42]))
        );
    }

    #[test]
    fn linear_value_round_trips() {
        let original = address([0x20, 0x1F, 0x05, 0x40]);
        assert_eq!(Address::from_linear(original.linear()), Some(original));
    }

    #[test]
    fn offset_beyond_28_bits_is_none() {
        assert_eq!(address([0x7F, 0x7F, 0x7F, 0x7F]).offset(1), None);
    }

    #[test]
    fn encodes_sizes_as_four_7_bit_bytes() {
        assert_eq!(encode_u28(2754), Some([0x00, 0x00, 0x15, 0x42]));
        assert_eq!(encode_u28(1 << 28), None);
    }

    #[test]
    fn displays_as_hex_bytes() {
        assert_eq!(address([0x20, 0x00, 0x15, 0x42]).to_string(), "20 00 15 42");
    }
}
