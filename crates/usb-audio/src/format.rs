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

/// Where a received packet lies in the buffer. WinUSB counts a packet's
/// offset from the start of its transfer, not of the buffer, so `slot` is
/// where that transfer's own `MAX_PACKET` bytes start. `None` if the packet
/// would lie outside them, or does not hold whole frames.
pub fn packet_range(slot: usize, offset: u32, length: u32) -> Option<Range<usize>> {
    let offset = usize::try_from(offset).ok()?;
    let length = usize::try_from(length).ok()?;
    let end = offset.checked_add(length)?;
    let fits = end <= MAX_PACKET && length.is_multiple_of(FRAME_BYTES);
    fits.then(|| slot + offset..slot + end)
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
    fn a_packets_offset_counts_from_its_own_transfer() {
        assert_eq!(packet_range(0, 0, 264), Some(0..264));
        assert_eq!(
            packet_range(3 * MAX_PACKET, 0, 270),
            Some(3 * MAX_PACKET..3 * MAX_PACKET + 270)
        );
        assert_eq!(packet_range(MAX_PACKET, 0, 0), Some(288..288));
    }

    #[test]
    fn a_packet_outside_its_transfer_is_refused() {
        assert_eq!(packet_range(0, 288, 6), None);
        assert_eq!(packet_range(0, 24, 270), None);
        assert_eq!(packet_range(0, u32::MAX, u32::MAX), None);
        assert_eq!(packet_range(0, 0, 265), None);
    }
}
