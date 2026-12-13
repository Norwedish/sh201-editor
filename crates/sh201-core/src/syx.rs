//! `.syx` files: SysEx messages stored back to back.

use crate::sysex::{Message, ParseError, parse};

const SYSEX_START: u8 = 0xF0;
const SYSEX_END: u8 = 0xF7;

/// What a `.syx` file contained.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyxContents {
    /// The SH-201 messages, in file order.
    pub messages: Vec<Message>,
    /// Damaged messages, with the byte offset where each one starts.
    pub errors: Vec<(usize, ParseError)>,
    /// Messages for other devices or models, which are skipped.
    pub foreign: usize,
    /// Bytes outside any F0 … F7 message.
    pub stray_bytes: usize,
}

/// Splits a `.syx` file into messages. Messages for other devices are
/// counted and skipped; damaged messages are reported with their offset.
pub fn read(bytes: &[u8]) -> SyxContents {
    let mut contents = SyxContents::default();
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte != SYSEX_START {
            contents.stray_bytes += 1;
            index += 1;
            continue;
        }
        let rest = &bytes[index + 1..];
        match rest
            .iter()
            .position(|&b| b == SYSEX_END || b == SYSEX_START)
        {
            Some(length) if rest[length] == SYSEX_END => {
                let end = index + 1 + length;
                record(&mut contents, index, &bytes[index..=end]);
                index = end + 1;
            }
            Some(length) => {
                // A new message starts before this one ended.
                contents.errors.push((index, ParseError::Truncated));
                index += 1 + length;
            }
            None => {
                contents.errors.push((index, ParseError::Truncated));
                index = bytes.len();
            }
        }
    }
    contents
}

fn record(contents: &mut SyxContents, offset: usize, message: &[u8]) {
    match parse(message) {
        Ok(message) => contents.messages.push(message),
        Err(ParseError::Unsupported | ParseError::WrongModel(_)) => contents.foreign += 1,
        Err(error) => contents.errors.push((offset, error)),
    }
}

/// Writes messages back to back, as a `.syx` file.
pub fn write<'a>(messages: impl IntoIterator<Item = &'a Message>) -> Vec<u8> {
    messages.into_iter().flat_map(Message::to_bytes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{PatchSlot, UserPatch};
    use crate::patch::Patch;
    use crate::sysex::{DeviceId, identity_request};

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn sample_messages() -> Vec<Message> {
        let slot = PatchSlot::User(UserPatch::new(3).unwrap());
        Patch::new()
            .to_messages(slot, DeviceId::DEFAULT)
            .into_iter()
            .map(Message::DataSet)
            .collect()
    }

    #[test]
    fn round_trips_a_backup() {
        let messages = sample_messages();
        let contents = read(&write(&messages));
        assert_eq!(contents.messages, messages);
        assert!(contents.errors.is_empty());
        assert_eq!((contents.foreign, contents.stray_bytes), (0, 0));
    }

    #[test]
    fn skips_messages_for_other_devices() {
        let mut bytes = hex("F0 43 10 4C 00 00 7E 00 F7"); // Yamaha
        bytes.extend(hex("F0 41 10 00 00 41 12 10 00 04 02 00 6A F7")); // GAIA SH-01
        bytes.extend(identity_request(DeviceId::BROADCAST));
        let contents = read(&bytes);
        assert_eq!(contents.foreign, 2);
        assert_eq!(
            contents.messages,
            vec![Message::IdentityRequest(DeviceId::BROADCAST)]
        );
    }

    #[test]
    fn reports_a_checksum_error_with_its_offset() {
        let mut bytes = identity_request(DeviceId::BROADCAST).to_vec();
        bytes.extend(hex("F0 41 10 00 00 16 12 10 00 04 02 00 6B F7"));
        let contents = read(&bytes);
        assert_eq!(
            contents.errors,
            vec![(
                6,
                ParseError::BadChecksum {
                    expected: 0x6A,
                    found: 0x6B
                }
            )]
        );
    }

    #[test]
    fn reports_a_message_cut_off_by_the_next_one_and_keeps_going() {
        let mut bytes = hex("F0 41 10 00 00 16 12 10");
        bytes.extend(identity_request(DeviceId::BROADCAST));
        let contents = read(&bytes);
        assert_eq!(contents.errors, vec![(0, ParseError::Truncated)]);
        assert_eq!(contents.messages.len(), 1);
    }

    #[test]
    fn reports_a_message_cut_off_at_the_end_of_the_file() {
        let contents = read(&hex("F0 7E 7F 06"));
        assert_eq!(contents.errors, vec![(0, ParseError::Truncated)]);
    }

    #[test]
    fn counts_bytes_outside_any_message() {
        let mut bytes = vec![0x00, 0x90, 0x3C];
        bytes.extend(identity_request(DeviceId::BROADCAST));
        let contents = read(&bytes);
        assert_eq!(contents.stray_bytes, 3);
        assert_eq!(contents.messages.len(), 1);
    }
}
