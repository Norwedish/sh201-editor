//! The emulator's sound over USB: a test tone, in the packets the SH-201
//! sends. The PC sets the time of the packets, one per millisecond, and the
//! synth's own clock how many frames each one holds, so a clock that runs
//! fast or slow gives more or fewer frames.
//!
//! It behaves like the real streams over WinUSB: a fixed number of packets
//! can wait to be read, and a stream that runs dry has to be started again.

use std::collections::VecDeque;
use std::f64::consts::TAU;
use std::time::{Duration, Instant};

use usb_audio::AudioError;
use usb_audio::format::{FRAME_BYTES, MAX_PACKET, MAX_SAMPLE, SAMPLE_RATE, sample_to_bytes};
use usb_audio::stream::{Received, SoundPipe};

const TONE_HZ: u64 = 440;
/// The tone's peak: -20 dBFS.
const TONE_PEAK: f64 = 0.1 * MAX_SAMPLE as f64;
/// Packets that can wait to be read, as with the real SH-201.
const IN_SLOTS: u64 = 16;

/// One frame of the tone, the same left and right.
pub fn tone_frame(frame: u64) -> [u8; FRAME_BYTES] {
    // A second holds whole periods, so the tone repeats every second.
    let second = u64::from(SAMPLE_RATE);
    let turns = (frame % second * TONE_HZ) as f64 / second as f64;
    let sample = sample_to_bytes((TONE_PEAK * (TAU * turns).sin()).round() as i32);
    let mut both = [0; FRAME_BYTES];
    for (byte, value) in both.iter_mut().zip(sample.into_iter().cycle()) {
        *byte = value;
    }
    both
}

enum Clock {
    Real(Instant),
    /// Waiting makes the time pass at once.
    Simulated(Duration),
}

/// The two streams of an emulated SH-201. Packets are numbered by their
/// millisecond.
pub struct EmulatedSound {
    clock: Clock,
    /// How much faster the synth's clock runs, in millionths.
    ppm: i32,
    /// The packets being received, the oldest first.
    incoming: VecDeque<u64>,
    /// The packets on their way to the synth, the oldest first.
    outgoing: VecDeque<u64>,
    /// How many of the next packets arrive badly.
    spoiled: u32,
    unplugged: bool,
    played: Option<Vec<u8>>,
}

impl EmulatedSound {
    /// A synth whose clock runs `ppm` millionths faster than the PC's.
    pub fn in_real_time(ppm: i32) -> Self {
        Self::new(Clock::Real(Instant::now()), ppm)
    }

    /// The same, but nothing really waits, for tests of long runs.
    pub fn simulated(ppm: i32) -> Self {
        Self::new(Clock::Simulated(Duration::ZERO), ppm)
    }

    fn new(clock: Clock, ppm: i32) -> Self {
        Self {
            clock,
            ppm,
            incoming: (0..IN_SLOTS).collect(),
            outgoing: VecDeque::new(),
            spoiled: 0,
            unplugged: false,
            played: None,
        }
    }

    /// Lets time pass while nobody reads, as when the PC is too busy.
    pub fn pass(&mut self, time: Duration) {
        match &mut self.clock {
            Clock::Real(_) => std::thread::sleep(time),
            Clock::Simulated(now) => *now += time,
        }
    }

    /// The next packets arrive badly.
    pub fn spoil(&mut self, packets: u32) {
        self.spoiled = packets;
    }

    /// From now on every call fails, as without the cable.
    pub fn unplug(&mut self) {
        self.unplugged = true;
    }

    /// From now on, keeps the sound it gets.
    pub fn keep_played(&mut self) {
        self.played.get_or_insert_default();
    }

    /// The sound kept since [`EmulatedSound::keep_played`].
    pub fn played(&self) -> &[u8] {
        self.played.as_deref().unwrap_or_default()
    }

    /// The frames the synth has made before a packet.
    fn frames_before(&self, packet: u64) -> u64 {
        let per_second =
            u128::from(SAMPLE_RATE) * u128::from(1_000_000u32.saturating_add_signed(self.ppm));
        let frames = u128::from(packet) * per_second / 1_000_000_000;
        u64::try_from(frames).unwrap_or(u64::MAX)
    }

    /// Whether a packet's millisecond is over.
    fn is_over(&self, packet: u64) -> bool {
        self.now() >= end_of(packet)
    }

    /// The first packet that can still be started.
    fn next_free(&self) -> u64 {
        u64::try_from(self.now().as_millis()).unwrap_or(u64::MAX - 1) + 1
    }

    fn plugged_in(&self) -> Result<(), AudioError> {
        if self.unplugged {
            Err(AudioError::Disconnected)
        } else {
            Ok(())
        }
    }
}

fn end_of(packet: u64) -> Duration {
    Duration::from_millis(packet + 1)
}

impl SoundPipe for EmulatedSound {
    fn receive(
        &mut self,
        sound: &mut Vec<u8>,
        timeout: Duration,
    ) -> Result<Option<Received>, AudioError> {
        self.plugged_in()?;
        let Some(&packet) = self.incoming.front() else {
            return Ok(None);
        };
        let wait = end_of(packet).saturating_sub(self.now());
        self.pass(wait.min(timeout));
        if wait > timeout {
            return Ok(None);
        }
        self.incoming.pop_front();
        let waiting = self
            .incoming
            .iter()
            .filter(|packet| self.is_over(**packet))
            .count();
        let last = self.incoming.back().copied().unwrap_or(packet);
        let restarted = self.is_over(last);
        self.incoming.push_back(if restarted {
            self.next_free()
        } else {
            last + 1
        });
        let good = self.spoiled == 0;
        self.spoiled = self.spoiled.saturating_sub(1);
        if good {
            for frame in self.frames_before(packet)..self.frames_before(packet + 1) {
                sound.extend_from_slice(&tone_frame(frame));
            }
        }
        Ok(Some(Received {
            good,
            waiting,
            restarted,
        }))
    }

    fn waiting(&mut self) -> Result<usize, AudioError> {
        self.plugged_in()?;
        while self
            .outgoing
            .front()
            .is_some_and(|packet| self.is_over(*packet))
        {
            self.outgoing.pop_front();
        }
        Ok(self.outgoing.len())
    }

    fn send(&mut self, packet: &[u8], go_on: bool) -> Result<(), AudioError> {
        let waiting = self.waiting()?;
        let length = packet.len();
        if length == 0 || length > MAX_PACKET || !length.is_multiple_of(FRAME_BYTES) {
            return Err(AudioError::BadPacket(length));
        }
        let next = match self.outgoing.back() {
            Some(last) if go_on => last + 1,
            None if go_on => return Err(AudioError::BadPacket(waiting)),
            _ => self.next_free(),
        };
        self.outgoing.push_back(next);
        if let Some(played) = &mut self.played {
            played.extend_from_slice(packet);
        }
        Ok(())
    }

    fn failed(&self) -> u64 {
        0
    }

    fn now(&self) -> Duration {
        match self.clock {
            Clock::Real(start) => start.elapsed(),
            Clock::Simulated(now) => now,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use usb_audio::format::sample_from_bytes;

    #[test]
    fn the_tone_is_440_hz_at_20_db_below_full() {
        let samples: Vec<i32> = (0..u64::from(SAMPLE_RATE))
            .map(|frame| {
                let [low, middle, high, right @ ..] = tone_frame(frame);
                assert_eq!([low, middle, high], right);
                sample_from_bytes([low, middle, high])
            })
            .collect();
        let peak = samples.iter().max().copied().unwrap_or_default();
        assert!((f64::from(peak) / TONE_PEAK - 1.0).abs() < 0.001);
        let rises = samples
            .windows(2)
            .filter(|pair| pair[0] < 0 && pair[1] >= 0)
            .count();
        // The first period starts at zero, without a rise from below.
        assert_eq!(rises, 439);
        assert_eq!(tone_frame(7), tone_frame(7 + u64::from(SAMPLE_RATE)));
    }

    #[test]
    fn a_stream_that_ran_dry_must_start_again() {
        let mut sound = EmulatedSound::simulated(0);
        let packet = [0; 264];
        assert!(sound.send(&packet, true).is_err());
        sound.send(&packet, false).unwrap();
        sound.send(&packet, true).unwrap();
        assert_eq!(sound.waiting(), Ok(2));
        sound.pass(Duration::from_millis(5));
        assert_eq!(sound.waiting(), Ok(0));
        assert!(sound.send(&packet, true).is_err());
    }
}
