//! Joins SysEx that a MIDI backend delivers in pieces into complete messages.

const SYSEX_START: u8 = 0xF0;
const SYSEX_END: u8 = 0xF7;

/// Collects the pieces of a SysEx message until it is complete.
#[derive(Debug, Default)]
pub(crate) struct Assembler {
    sysex: Option<Vec<u8>>,
}

impl Assembler {
    /// Feeds one piece as the MIDI backend delivered it and returns the
    /// messages it completes. Non-SysEx messages arrive whole and pass
    /// straight through. A SysEx cut off by the next one is dropped.
    pub(crate) fn push(&mut self, piece: &[u8]) -> Vec<Vec<u8>> {
        let mut complete = Vec::new();
        let mut rest = piece;
        while let Some(&first) = rest.first() {
            match self.sysex.take() {
                None if first == SYSEX_START => {
                    self.sysex = Some(vec![first]);
                    rest = &rest[1..];
                }
                None => {
                    complete.push(rest.to_vec());
                    rest = &[];
                }
                Some(mut buffer) => {
                    match rest
                        .iter()
                        .position(|&byte| byte == SYSEX_END || byte == SYSEX_START)
                    {
                        Some(end) if rest[end] == SYSEX_END => {
                            buffer.extend_from_slice(&rest[..=end]);
                            complete.push(buffer);
                            rest = &rest[end + 1..];
                        }
                        // A new SysEx starts before this one ended: drop this one.
                        Some(start) => rest = &rest[start..],
                        None => {
                            buffer.extend_from_slice(rest);
                            self.sysex = Some(buffer);
                            rest = &[];
                        }
                    }
                }
            }
        }
        complete
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY_REQUEST: [u8; 6] = [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7];

    #[test]
    fn passes_a_complete_sysex_through() {
        let mut assembler = Assembler::default();
        assert_eq!(
            assembler.push(&IDENTITY_REQUEST),
            vec![IDENTITY_REQUEST.to_vec()]
        );
    }

    #[test]
    fn joins_a_sysex_that_arrives_in_pieces() {
        let mut assembler = Assembler::default();
        assert!(assembler.push(&[0xF0, 0x41, 0x10]).is_empty());
        assert!(assembler.push(&[0x00, 0x00, 0x16, 0x12]).is_empty());
        assert_eq!(
            assembler.push(&[0x10, 0x00, 0x04, 0x02, 0x00, 0x6A, 0xF7]),
            vec![vec![
                0xF0, 0x41, 0x10, 0x00, 0x00, 0x16, 0x12, 0x10, 0x00, 0x04, 0x02, 0x00, 0x6A, 0xF7
            ]]
        );
    }

    #[test]
    fn passes_channel_messages_through() {
        let mut assembler = Assembler::default();
        assert_eq!(assembler.push(&[0xB0, 74, 100]), vec![vec![0xB0, 74, 100]]);
    }

    #[test]
    fn drops_a_sysex_cut_off_by_the_next_one() {
        let mut assembler = Assembler::default();
        assert!(assembler.push(&[0xF0, 0x41, 0x10]).is_empty());
        assert_eq!(
            assembler.push(&IDENTITY_REQUEST),
            vec![IDENTITY_REQUEST.to_vec()]
        );
    }

    #[test]
    fn splits_two_messages_delivered_together() {
        let mut assembler = Assembler::default();
        let both = [IDENTITY_REQUEST, IDENTITY_REQUEST].concat();
        assert_eq!(
            assembler.push(&both),
            vec![IDENTITY_REQUEST.to_vec(), IDENTITY_REQUEST.to_vec()]
        );
    }
}
