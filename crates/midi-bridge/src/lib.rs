//! MIDI between the SH-201 and a DAW: what may pass. The same rules hold in
//! both directions, in the editor and in the DAW driver.

/// Whether a complete MIDI message may pass: notes, aftertouch, controllers,
/// program changes, pitch bend, and the clock with its start, continue and
/// stop.
///
/// SysEx may not, so a DAW cannot overwrite patches by accident. Active
/// Sensing and resets belong to one connection, and not to the one behind it.
pub fn passes(message: &[u8]) -> bool {
    let Some((&status, data)) = message.split_first() else {
        return false;
    };
    let length = match status {
        // Program changes and channel aftertouch.
        0xC0..=0xDF => 1,
        0x80..=0xEF => 2,
        0xF8 | 0xFA..=0xFC => 0,
        _ => return false,
    };
    data.len() == length && data.iter().all(|&byte| byte < 0x80)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_is_played_passes_on_every_channel() {
        for channel in 0..16 {
            for kind in [0x80, 0x90, 0xA0, 0xB0, 0xE0] {
                assert!(passes(&[kind | channel, 0, 127]), "{kind:#x} {channel}");
            }
            for kind in [0xC0, 0xD0] {
                assert!(passes(&[kind | channel, 127]), "{kind:#x} {channel}");
            }
        }
    }

    #[test]
    fn the_clock_passes() {
        for status in [0xF8, 0xFA, 0xFB, 0xFC] {
            assert!(passes(&[status]), "{status:#x}");
        }
    }

    #[test]
    fn sysex_and_the_rest_of_the_system_messages_do_not() {
        let messages: [&[u8]; 8] = [
            &[0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7],
            &[0xF0, 0x41, 0x10],
            &[0xF7],
            &[0xF1, 0x00],
            &[0xF2, 0x00, 0x00],
            &[0xF6],
            &[0xFE],
            &[0xFF],
        ];
        for message in messages {
            assert!(!passes(message), "{message:x?}");
        }
    }

    #[test]
    fn what_is_no_complete_message_does_not() {
        let messages: [&[u8]; 8] = [
            &[],
            &[0x40, 0x40],
            &[0x90, 0x40],
            &[0x90, 0x40, 0x40, 0x40],
            &[0x90, 0x40, 0xF7],
            &[0xC0],
            &[0xC0, 0x01, 0x02],
            // SysEx behind something that may pass.
            &[0xF8, 0xF0, 0x41],
        ];
        for message in messages {
            assert!(!passes(message), "{message:x?}");
        }
    }
}
