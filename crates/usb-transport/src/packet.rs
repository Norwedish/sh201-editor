//! USB-MIDI 1.0 event packets, from the USB Device Class Definition for MIDI
//! Devices 1.0, section 4. Every packet is 4 bytes: the cable number and the
//! Code Index Number (CIN), then up to 3 MIDI bytes padded with zeros. The CIN
//! says how many of those bytes count.
//!
//! The SH-201's MIDI interface has a Roland-specific descriptor, but Linux
//! drives it with its standard USB-MIDI packet code (hardware session 1), so
//! it uses these packets on cable 0. HW-UNVERIFIED: which CINs the SH-201
//! itself sends is checked in the Windows USB spike (Task 15).

use std::fmt;

/// One USB-MIDI event packet.
pub type Packet = [u8; 4];

const SYSEX_START: u8 = 0xF0;
const SYSEX_END: u8 = 0xF7;

/// How many MIDI bytes each Code Index Number carries (table 4-1). CIN 0x0
/// and 0x1 are reserved and carry none.
const CIN_LENGTH: [usize; 16] = [0, 0, 2, 3, 3, 1, 2, 3, 3, 3, 3, 3, 2, 2, 3, 1];

/// Why a message cannot be packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackError {
    /// The message is empty.
    Empty,
    /// The message does not start with a status byte that can be sent: it
    /// starts with a data byte (packets do not use running status), an
    /// undefined status byte, or an end of SysEx.
    UnsupportedStatus(u8),
    /// The length does not fit the status byte, a status byte is where a data
    /// byte belongs, or a SysEx does not end with F7.
    Malformed,
}

impl fmt::Display for PackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the MIDI message is empty"),
            Self::UnsupportedStatus(status) => {
                write!(f, "a MIDI message cannot start with {status:02X}")
            }
            Self::Malformed => write!(f, "the MIDI message is malformed"),
        }
    }
}

impl std::error::Error for PackError {}

/// Packs one complete MIDI message into packets for cable 0.
pub fn pack(message: &[u8]) -> Result<Vec<Packet>, PackError> {
    let &status = message.first().ok_or(PackError::Empty)?;
    if status == SYSEX_START {
        return pack_sysex(message);
    }
    let length = message_length(status).ok_or(PackError::UnsupportedStatus(status))?;
    if message.len() != length || message[1..].iter().any(|&byte| byte >= 0x80) {
        return Err(PackError::Malformed);
    }
    let cin = match status {
        0x80..=0xEF => status >> 4,
        0xF1 | 0xF3 => 0x2,
        0xF2 => 0x3,
        0xF6 => 0x5,
        _ => 0xF,
    };
    let mut packet = [cin, 0, 0, 0];
    packet[1..=length].copy_from_slice(message);
    Ok(vec![packet])
}

/// SysEx goes in packets of three bytes with CIN 0x4. The last packet has
/// CIN 0x5, 0x6 or 0x7 for one, two or three bytes.
fn pack_sysex(message: &[u8]) -> Result<Vec<Packet>, PackError> {
    let complete = message.len() >= 2
        && message.last() == Some(&SYSEX_END)
        && message[1..message.len() - 1]
            .iter()
            .all(|&byte| byte < 0x80);
    if !complete {
        return Err(PackError::Malformed);
    }
    let last = message.len().div_ceil(3) - 1;
    Ok(message
        .chunks(3)
        .enumerate()
        .map(|(index, chunk)| {
            let cin = match chunk.len() {
                _ if index < last => 0x4,
                1 => 0x5,
                2 => 0x6,
                _ => 0x7,
            };
            let mut packet = [cin, 0, 0, 0];
            packet[1..=chunk.len()].copy_from_slice(chunk);
            packet
        })
        .collect())
}

/// The length of the message a status byte starts. `None` for SysEx, which
/// has no fixed length, and for undefined status bytes.
fn message_length(status: u8) -> Option<usize> {
    match status {
        0x80..=0xBF | 0xE0..=0xEF | 0xF2 => Some(3),
        0xC0..=0xDF | 0xF1 | 0xF3 => Some(2),
        0xF6 | 0xF8 | 0xFA..=0xFC | 0xFE | 0xFF => Some(1),
        _ => None,
    }
}

/// The MIDI bytes a packet carries. The SH-201 uses cable 0 only, so packets
/// for other cables are ignored.
fn payload(packet: &Packet) -> &[u8] {
    let cable = packet[0] >> 4;
    let cin = usize::from(packet[0] & 0x0F);
    if cable == 0 {
        &packet[1..1 + CIN_LENGTH[cin]]
    } else {
        &[]
    }
}

/// Turns received packets back into complete MIDI messages. It reads their
/// bytes as a MIDI stream, as Linux does, so it also copes with single-byte
/// packets (CIN 0xF) and running status.
#[derive(Debug, Default)]
pub struct Unpacker {
    partial: Vec<u8>,
    running_status: Option<u8>,
}

impl Unpacker {
    /// Feeds one packet and returns the messages it completes.
    pub fn push(&mut self, packet: Packet) -> Vec<Vec<u8>> {
        payload(&packet)
            .iter()
            .filter_map(|&byte| self.feed(byte))
            .collect()
    }

    /// Feeds the data of one bulk transfer, a series of packets, and returns
    /// the messages it completes.
    pub fn push_transfer(&mut self, transfer: &[u8]) -> Vec<Vec<u8>> {
        let (packets, _incomplete) = transfer.as_chunks::<4>();
        packets
            .iter()
            .flat_map(|&packet| self.push(packet))
            .collect()
    }

    fn feed(&mut self, byte: u8) -> Option<Vec<u8>> {
        match byte {
            // System Real-Time can come anywhere, even inside SysEx.
            0xF8..=0xFF => Some(vec![byte]),
            SYSEX_END => {
                self.running_status = None;
                let is_sysex = self.partial.first() == Some(&SYSEX_START);
                let mut message = std::mem::take(&mut self.partial);
                message.push(byte);
                is_sysex.then_some(message)
            }
            // Undefined status bytes.
            0xF4 | 0xF5 => {
                self.running_status = None;
                self.partial.clear();
                None
            }
            // Any other status byte starts a message and ends an unfinished
            // SysEx, which is dropped.
            0x80..=0xF6 => {
                self.running_status = (byte < 0xF0).then_some(byte);
                self.partial = vec![byte];
                self.take_if_complete()
            }
            _ => {
                if self.partial.is_empty() {
                    self.partial.push(self.running_status?);
                }
                self.partial.push(byte);
                self.take_if_complete()
            }
        }
    }

    fn take_if_complete(&mut self) -> Option<Vec<u8>> {
        let length = message_length(*self.partial.first()?)?;
        (self.partial.len() == length).then(|| std::mem::take(&mut self.partial))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unpacks packets and returns every message they complete.
    fn unpack(packets: &[Packet]) -> Vec<Vec<u8>> {
        let mut unpacker = Unpacker::default();
        packets
            .iter()
            .flat_map(|&packet| unpacker.push(packet))
            .collect()
    }

    /// A message and its packets, for every CIN the packer produces.
    const CASES: &[(&[u8], &[Packet])] = &[
        // CIN 0x2: two-byte System Common (MTC quarter frame, Song Select).
        (&[0xF1, 0x05], &[[0x02, 0xF1, 0x05, 0x00]]),
        (&[0xF3, 0x07], &[[0x02, 0xF3, 0x07, 0x00]]),
        // CIN 0x3: three-byte System Common (Song Position Pointer).
        (&[0xF2, 0x10, 0x20], &[[0x03, 0xF2, 0x10, 0x20]]),
        // CIN 0x4, then 0x7: SysEx that ends with three bytes (Identity Request).
        (
            &[0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7],
            &[[0x04, 0xF0, 0x7E, 0x7F], [0x07, 0x06, 0x01, 0xF7]],
        ),
        // CIN 0x4, then 0x6: SysEx that ends with two bytes (a DT1).
        (
            &[
                0xF0, 0x41, 0x10, 0x00, 0x00, 0x16, 0x12, 0x10, 0x00, 0x04, 0x02, 0x00, 0x6A, 0xF7,
            ],
            &[
                [0x04, 0xF0, 0x41, 0x10],
                [0x04, 0x00, 0x00, 0x16],
                [0x04, 0x12, 0x10, 0x00],
                [0x04, 0x04, 0x02, 0x00],
                [0x06, 0x6A, 0xF7, 0x00],
            ],
        ),
        // CIN 0x4, then 0x5: SysEx that ends with one byte.
        (
            &[0xF0, 0x7D, 0x01, 0xF7],
            &[[0x04, 0xF0, 0x7D, 0x01], [0x05, 0xF7, 0x00, 0x00]],
        ),
        // CIN 0x7 alone: SysEx that fits in one packet.
        (&[0xF0, 0x7D, 0xF7], &[[0x07, 0xF0, 0x7D, 0xF7]]),
        // CIN 0x5: single-byte System Common (Tune Request).
        (&[0xF6], &[[0x05, 0xF6, 0x00, 0x00]]),
        // CIN 0x8 to 0xE: channel messages.
        (&[0x80, 0x3C, 0x40], &[[0x08, 0x80, 0x3C, 0x40]]),
        (&[0x90, 0x3C, 0x64], &[[0x09, 0x90, 0x3C, 0x64]]),
        (&[0xA0, 0x3C, 0x20], &[[0x0A, 0xA0, 0x3C, 0x20]]),
        (&[0xB0, 0x4A, 0x40], &[[0x0B, 0xB0, 0x4A, 0x40]]),
        (&[0xC0, 0x05], &[[0x0C, 0xC0, 0x05, 0x00]]),
        (&[0xD0, 0x30], &[[0x0D, 0xD0, 0x30, 0x00]]),
        (&[0xE0, 0x00, 0x40], &[[0x0E, 0xE0, 0x00, 0x40]]),
        // CIN 0xF: single byte, for System Real-Time (Clock, Active Sensing).
        (&[0xF8], &[[0x0F, 0xF8, 0x00, 0x00]]),
        (&[0xFE], &[[0x0F, 0xFE, 0x00, 0x00]]),
    ];

    #[test]
    fn packs_every_message_type_with_its_code_index_number() {
        for (message, packets) in CASES {
            assert_eq!(pack(message), Ok(packets.to_vec()), "{message:02X?}");
        }
    }

    #[test]
    fn unpacks_every_code_index_number() {
        for (message, packets) in CASES {
            assert_eq!(unpack(packets), vec![message.to_vec()], "{message:02X?}");
        }
    }

    #[test]
    fn ignores_the_reserved_code_index_numbers_and_padding() {
        // CIN 0x0 and 0x1 are reserved; an all-zero packet is padding.
        let packets = [
            [0x00, 0x90, 0x3C, 0x64],
            [0x01, 0x90, 0x3C, 0x64],
            [0x00, 0x00, 0x00, 0x00],
        ];
        assert!(unpack(&packets).is_empty());
    }

    #[test]
    fn ignores_other_cables() {
        assert!(unpack(&[[0x19, 0x90, 0x3C, 0x64]]).is_empty());
    }

    #[test]
    fn single_bytes_form_messages_with_running_status() {
        // Some devices send a stream of single bytes (CIN 0xF), with running status.
        let packets = [0x90, 0x3C, 0x64, 0x3E, 0x64].map(|byte| [0x0F, byte, 0x00, 0x00]);
        assert_eq!(
            unpack(&packets),
            vec![vec![0x90, 0x3C, 0x64], vec![0x90, 0x3E, 0x64]]
        );
    }

    #[test]
    fn real_time_messages_can_interrupt_sysex() {
        let packets = [
            [0x04, 0xF0, 0x7E, 0x7F],
            [0x0F, 0xF8, 0x00, 0x00],
            [0x07, 0x06, 0x01, 0xF7],
        ];
        assert_eq!(
            unpack(&packets),
            vec![vec![0xF8], vec![0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7]]
        );
    }

    #[test]
    fn drops_sysex_cut_off_by_another_message() {
        let packets = [[0x04, 0xF0, 0x41, 0x10], [0x09, 0x90, 0x3C, 0x64]];
        assert_eq!(unpack(&packets), vec![vec![0x90, 0x3C, 0x64]]);
    }

    #[test]
    fn unpacks_a_whole_bulk_transfer() {
        let transfer = [
            0x09, 0x90, 0x3C, 0x64, // Note On
            0x0F, 0xFE, 0x00, 0x00, // Active Sensing
            0x00, 0x00, 0x00, 0x00, // padding
        ];
        let mut unpacker = Unpacker::default();
        assert_eq!(
            unpacker.push_transfer(&transfer),
            vec![vec![0x90, 0x3C, 0x64], vec![0xFE]]
        );
    }

    #[test]
    fn a_2700_byte_sysex_round_trips() {
        let mut message = vec![0xF0];
        message.extend((0..2698).map(|index: u32| (index % 128) as u8));
        message.push(0xF7);
        let packets = pack(&message).unwrap();
        assert_eq!(packets.len(), 900);
        assert_eq!(unpack(&packets), vec![message]);
    }

    #[test]
    fn rejects_messages_it_cannot_pack() {
        assert_eq!(pack(&[]), Err(PackError::Empty));
        // Running status is not used in packets, and these status bytes are
        // undefined or a lone end of SysEx.
        for status in [0x3C, 0xF4, 0xF5, 0xF7, 0xF9, 0xFD] {
            assert_eq!(
                pack(&[status, 0x64]),
                Err(PackError::UnsupportedStatus(status))
            );
        }
        for message in [
            &[0xB0, 0x4A][..],             // too short
            &[0xB0, 0x4A, 0x40, 0x00][..], // too long
            &[0x90, 0x3C, 0xA4][..],       // a status byte where data belongs
            &[0xF0][..],                   // SysEx without an end
            &[0xF0, 0x41, 0x10][..],       // SysEx without an end
            &[0xF0, 0x41, 0x90, 0xF7][..], // a status byte inside SysEx
        ] {
            assert_eq!(pack(message), Err(PackError::Malformed), "{message:02X?}");
        }
    }
}
