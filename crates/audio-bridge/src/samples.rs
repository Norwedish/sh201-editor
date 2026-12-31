//! The SH-201's 24-bit samples as the converter's `f32` and back. An `f32`
//! holds every 24-bit sample exactly.

use usb_audio::format::{FRAME_BYTES, SAMPLE_BYTES, sample_from_bytes, sample_to_bytes};

use crate::Frame;

/// What a sample of 1.0 is in 24 bits, one more than the largest.
const FULL_SCALE: f32 = 8_388_608.0;

/// The frames of a packet.
pub fn frames_from_bytes(bytes: &[u8]) -> impl Iterator<Item = Frame> {
    bytes.as_chunks::<FRAME_BYTES>().0.iter().map(|frame| {
        let sample = |at: usize| {
            sample_from_bytes([frame[at], frame[at + 1], frame[at + 2]]) as f32 / FULL_SCALE
        };
        [sample(0), sample(SAMPLE_BYTES)]
    })
}

/// Writes frames into a packet, as many as both hold. Too loud a sample
/// becomes the loudest that fits.
pub fn frames_to_bytes(frames: &[Frame], bytes: &mut [u8]) {
    for (frame, bytes) in frames.iter().zip(bytes.as_chunks_mut::<FRAME_BYTES>().0) {
        for (sample, bytes) in frame.iter().zip(bytes.as_chunks_mut::<SAMPLE_BYTES>().0) {
            *bytes = sample_to_bytes((sample * FULL_SCALE).round() as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use usb_audio::format::{MAX_SAMPLE, MIN_SAMPLE};

    #[test]
    fn samples_go_to_the_converters_format_and_back_unchanged() {
        let samples = (MIN_SAMPLE..=MAX_SAMPLE).step_by(997);
        for sample in samples.chain([MIN_SAMPLE, -1, 0, 1, MAX_SAMPLE]) {
            let other = -1 - sample;
            let bytes = [sample_to_bytes(sample), sample_to_bytes(other)].concat();
            let frames: Vec<Frame> = frames_from_bytes(&bytes).collect();
            assert_eq!(frames.len(), 1);
            let mut back = [0; FRAME_BYTES];
            frames_to_bytes(&frames, &mut back);
            assert_eq!(back[..], bytes);
        }
    }

    #[test]
    fn a_sample_that_is_too_loud_becomes_the_loudest_that_fits() {
        let mut bytes = [0; FRAME_BYTES];
        frames_to_bytes(&[[1.5, -1.5]], &mut bytes);
        assert_eq!(bytes[..3], sample_to_bytes(MAX_SAMPLE));
        assert_eq!(bytes[3..], sample_to_bytes(MIN_SAMPLE));
    }
}
