//! The sizes of the SH-201's sound, its samples, and its packets.

use std::ops::Range;

/// Frames per second, in both directions.
pub const SAMPLE_RATE: u32 = 44_100;
/// Bytes in one 24-bit sample.
pub const SAMPLE_BYTES: usize = 3;
/// Bytes in one frame: a left and a right sample.
pub const FRAME_BYTES: usize = 2 * SAMPLE_BYTES;
/// The most bytes one packet can hold, in both directions.
pub const MAX_PACKET: usize = 288;
/// Packets per second, in both directions.
pub const PACKETS_PER_SECOND: u32 = 1000;

/// The largest 24-bit sample.
pub const MAX_SAMPLE: i32 = 0x7F_FFFF;
/// The smallest 24-bit sample.
pub const MIN_SAMPLE: i32 = -0x80_0000;

/// A sample from its three bytes, the lowest first.
pub fn sample_from_bytes([low, middle, high]: [u8; SAMPLE_BYTES]) -> i32 {
    i32::from_le_bytes([0, low, middle, high]) >> 8
}

/// A sample as three bytes, the lowest first. A value beyond 24 bits becomes
/// the nearest that fits.
pub fn sample_to_bytes(sample: i32) -> [u8; SAMPLE_BYTES] {
    let [low, middle, high, _] = sample.clamp(MIN_SAMPLE, MAX_SAMPLE).to_le_bytes();
    [low, middle, high]
}

/// How many frames each packet holds when nothing else sets the pace: 44 or
/// 45, so that ten packets hold 441.
#[derive(Debug, Clone, Default)]
pub struct Pace {
    /// What the packets so far fall short, in thousandths of a frame.
    owed: u32,
}

impl Pace {
    /// The frames of the next packet.
    pub fn next_frames(&mut self) -> usize {
        self.owed += SAMPLE_RATE;
        let frames = self.owed / PACKETS_PER_SECOND;
        self.owed %= PACKETS_PER_SECOND;
        frames as usize
    }
}

/// Where a received packet lies within its transfer's `MAX_PACKET` bytes.
/// WinUSB counts the offset from the start of the transfer, not of the whole
/// registered memory. `None` if the packet would lie outside the transfer, or
/// does not hold whole frames.
pub fn packet_range(offset: u32, length: u32) -> Option<Range<usize>> {
    let start = usize::try_from(offset).ok()?;
    let length = usize::try_from(length).ok()?;
    let end = start.checked_add(length)?;
    (end <= MAX_PACKET && length.is_multiple_of(FRAME_BYTES)).then_some(start..end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_go_to_bytes_and_back_unchanged() {
        for sample in [0, 1, -1, 0x12_3456, -0x12_3456, MAX_SAMPLE, MIN_SAMPLE] {
            assert_eq!(sample_from_bytes(sample_to_bytes(sample)), sample);
        }
        assert_eq!(sample_to_bytes(0x12_3456), [0x56, 0x34, 0x12]);
        assert_eq!(sample_from_bytes([0xFF, 0xFF, 0xFF]), -1);
        assert_eq!(sample_from_bytes([0x00, 0x00, 0x80]), MIN_SAMPLE);
    }

    #[test]
    fn a_sample_beyond_24_bits_becomes_the_nearest_that_fits() {
        assert_eq!(sample_from_bytes(sample_to_bytes(i32::MAX)), MAX_SAMPLE);
        assert_eq!(sample_from_bytes(sample_to_bytes(i32::MIN)), MIN_SAMPLE);
    }

    #[test]
    fn ten_packets_hold_441_frames() {
        let mut pace = Pace::default();
        for _ in 0..100 {
            let packets: Vec<usize> = (0..10).map(|_| pace.next_frames()).collect();
            assert!(packets.iter().all(|frames| [44, 45].contains(frames)));
            assert_eq!(packets.iter().sum::<usize>(), 441);
        }
    }

    #[test]
    fn a_day_of_packets_does_not_drift() {
        let mut pace = Pace::default();
        let day = 24 * 60 * 60;
        let frames: u64 = (0..u64::from(PACKETS_PER_SECOND) * day)
            .map(|_| pace.next_frames() as u64)
            .sum();
        assert_eq!(frames, u64::from(SAMPLE_RATE) * day);
    }

    #[test]
    fn a_packet_lies_where_its_transfer_says() {
        assert_eq!(packet_range(0, 264), Some(0..264));
        assert_eq!(packet_range(18, 270), Some(18..288));
        assert_eq!(packet_range(0, 0), Some(0..0));
    }

    #[test]
    fn a_packet_outside_its_transfer_is_refused() {
        assert_eq!(packet_range(288, 6), None);
        assert_eq!(packet_range(24, 270), None);
        assert_eq!(packet_range(u32::MAX, u32::MAX), None);
        assert_eq!(packet_range(0, 265), None);
    }
}
