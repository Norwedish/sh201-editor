//! The tone that goes to the synth, and what is measured in the sound that
//! comes back.

use std::f64::consts::TAU;

use usb_audio::format::{
    FRAME_BYTES, MAX_SAMPLE, SAMPLE_BYTES, SAMPLE_RATE, sample_from_bytes, sample_to_bytes,
};

const TONE_HERTZ: f64 = 440.0;
/// -20 dBFS.
const TONE_LEVEL: f64 = 0.1;
/// How long the tone takes to fade in and out.
pub const FADE_SECONDS: f64 = 1.0;

/// The angle of the tone at a frame.
fn angle(frame: u64) -> f64 {
    let turns = TONE_HERTZ * frame as f64 / f64::from(SAMPLE_RATE);
    turns.fract() * TAU
}

/// The sound for the synth: the tone, or silence.
pub struct Tone {
    on: bool,
    frame: u64,
    /// 0 to 1, for the fades.
    gain: f64,
}

impl Tone {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            frame: 0,
            gain: 0.0,
        }
    }

    /// From now on the tone fades out.
    pub fn end(&mut self) {
        self.on = false;
    }

    /// Whether it has faded out, or never sounded.
    pub fn is_silent(&self) -> bool {
        !self.on && self.gain <= 0.0
    }

    /// Fills `packet` with the next `frames` frames.
    pub fn fill(&mut self, packet: &mut Vec<u8>, frames: usize) {
        packet.clear();
        let step = 1.0 / (FADE_SECONDS * f64::from(SAMPLE_RATE));
        for _ in 0..frames {
            let step = if self.on { step } else { -step };
            self.gain = (self.gain + step).clamp(0.0, 1.0);
            let value = angle(self.frame).sin() * TONE_LEVEL * self.gain;
            let sample = sample_to_bytes((value * f64::from(MAX_SAMPLE)) as i32);
            packet.extend_from_slice(&sample);
            packet.extend_from_slice(&sample);
            self.frame += 1;
        }
    }
}

/// What is heard in the sound from the synth.
#[derive(Default)]
pub struct Heard {
    pub frames: u64,
    /// The highest sample, left and right.
    peak: [i32; 2],
    /// How much the left channel looks like the tone, in two phases.
    like_tone: (f64, f64),
}

impl Heard {
    pub fn listen(&mut self, sound: &[u8]) {
        for frame in sound.as_chunks::<FRAME_BYTES>().0 {
            let (left, right) = frame.split_at(SAMPLE_BYTES);
            let samples = [left, right]
                .map(|bytes| sample_from_bytes(std::array::from_fn(|index| bytes[index])));
            for (peak, sample) in self.peak.iter_mut().zip(samples) {
                *peak = (*peak).max(sample.abs());
            }
            let value = f64::from(samples[0]) / f64::from(MAX_SAMPLE);
            let (sin, cos) = angle(self.frames).sin_cos();
            self.like_tone.0 += value * sin;
            self.like_tone.1 += value * cos;
            self.frames += 1;
        }
    }

    /// The highest level of each channel, in dBFS.
    pub fn peak_dbfs(&self) -> [f64; 2] {
        self.peak
            .map(|peak| dbfs(f64::from(peak) / f64::from(MAX_SAMPLE)))
    }

    /// The level of the tone in the left channel, in dBFS.
    pub fn tone_dbfs(&self) -> f64 {
        let (sin, cos) = self.like_tone;
        dbfs(2.0 * sin.hypot(cos) / self.frames.max(1) as f64)
    }
}

fn dbfs(level: f64) -> f64 {
    20.0 * level.max(1e-9).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(tone: &mut Tone, seconds: usize) -> Vec<u8> {
        let mut packet = Vec::new();
        tone.fill(&mut packet, seconds * SAMPLE_RATE as usize);
        packet
    }

    #[test]
    fn silence_is_only_zeros() {
        let mut silence = Tone::new(false);
        assert!(silence.is_silent());
        assert!(seconds(&mut silence, 1).iter().all(|byte| *byte == 0));
        assert!(silence.is_silent());
    }

    #[test]
    fn the_tone_is_never_louder_than_20_db_below_the_maximum() {
        let mut heard = Heard::default();
        heard.listen(&seconds(&mut Tone::new(true), 3));
        for peak in heard.peak_dbfs() {
            assert!((-20.01..=-19.99).contains(&peak), "{peak}");
        }
    }

    #[test]
    fn the_tone_fades_in_and_out() {
        let mut tone = Tone::new(true);
        let start = seconds(&mut tone, 1);
        let mut heard = Heard::default();
        heard.listen(&start[..FRAME_BYTES * 441]);
        assert!(heard.peak_dbfs()[0] < -55.0);
        tone.end();
        assert!(!tone.is_silent());
        seconds(&mut tone, 1);
        assert!(tone.is_silent());
    }

    #[test]
    fn the_tone_is_found_in_what_is_heard() {
        let mut tone = Tone::new(true);
        seconds(&mut tone, 1);
        // Later than it was sent, as over the cable.
        let mut late = Vec::new();
        tone.fill(&mut late, 37);
        let mut heard = Heard::default();
        heard.listen(&seconds(&mut tone, 2));
        assert!((-20.1..=-19.9).contains(&heard.tone_dbfs()));

        let mut nothing = Heard::default();
        nothing.listen(&seconds(&mut Tone::new(false), 2));
        assert!(nothing.tone_dbfs() < -100.0);
    }
}
