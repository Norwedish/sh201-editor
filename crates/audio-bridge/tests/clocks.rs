//! The bridge between two simulated clocks.

use std::f64::consts::TAU;
use std::time::Duration;

use audio_bridge::{Counters, Follower, Frame, Settings, Writer, bridge};

const FROM: u32 = 44_100;
const SETTINGS: Settings = Settings {
    spare: Duration::from_millis(3),
    most: Duration::from_millis(50),
    pauses: false,
};
/// Everything but the sine, against the sine.
const NOISE_LIMIT_DB: f64 = -95.0;
/// How far the pitch may be off, in millionths. A semitone is 60 000.
const PITCH_LIMIT_PPM: f64 = 30.0;

/// A synth that brings a sine each millisecond, and a device that takes
/// `period` frames at a time. Both are up to `jitter` late.
struct Simulation {
    writer: Writer,
    follower: Follower,
    hertz: f64,
    /// Frames per second, by the clock that `now` counts.
    from: f64,
    to: f64,
    period: usize,
    jitter: f64,
    packets: u64,
    written: u64,
    periods: u64,
    random: u64,
    /// Until then, no packets arrive.
    quiet_until: f64,
}

impl Simulation {
    fn new(to: u32, period: usize, synth_ppm: f64, device_ppm: f64) -> Self {
        let (writer, follower) = bridge(FROM, to, SETTINGS).expect("both rates are fine");
        Self {
            writer,
            follower,
            hertz: 1000.0,
            from: f64::from(FROM) * (1.0 + synth_ppm / 1e6),
            to: f64::from(to) * (1.0 + device_ppm / 1e6),
            period,
            jitter: 0.0005,
            packets: 0,
            written: 0,
            periods: 0,
            random: 1,
            quiet_until: 0.0,
        }
    }

    /// From 0 to 1.
    fn random(&mut self) -> f64 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        self.random as f64 / u64::MAX as f64
    }

    fn time(&self) -> f64 {
        self.periods as f64 * self.period as f64 / self.to
    }

    /// Brings what arrives until the device's next period, and fills it.
    fn next(&mut self) -> Vec<Frame> {
        self.periods += 1;
        let now = self.time() + self.random() * self.jitter;
        loop {
            let due = (self.packets + 1) as f64 / 1000.0;
            // Late by a part that depends on the packet, so it stays the same
            // when it is looked at again.
            let late = (self.packets * 7919 % 1000) as f64 / 1000.0 * self.jitter;
            if due + late > now {
                break;
            }
            self.packets += 1;
            let end = (due * self.from) as u64;
            if due >= self.quiet_until {
                let (hertz, frames) = (self.hertz, self.written..end);
                let sine = frames.map(|frame| {
                    let turns = (frame as f64 * hertz / f64::from(FROM)).fract();
                    [(0.5 * (TAU * turns).sin()) as f32; 2]
                });
                self.writer.write(sine, Duration::from_secs_f64(due + late));
            }
            self.written = end;
        }
        let mut out = vec![[9.0; 2]; self.period];
        self.follower.fill(&mut out, Duration::from_secs_f64(now));
        out
    }

    fn run(&mut self, seconds: f64) -> Vec<Frame> {
        let end = self.time() + seconds;
        let mut out = Vec::new();
        while self.time() < end {
            out.extend(self.next());
        }
        out
    }
}

/// Fits a sine of about `turns` turns per frame, and gives the level of
/// everything else in dB against it, and how much higher its pitch is, in
/// millionths. The pitch may change gradually, as the converter steers.
fn fit(sound: &[Frame], turns: f64) -> (f64, f64) {
    let middle = sound.len() as f64 / 2.0;
    let terms = |index: usize| {
        let (sine, cosine) = (TAU * (turns * index as f64).fract()).sin_cos();
        let away = index as f64 / middle - 1.0;
        let bend = away * away;
        [
            sine,
            cosine,
            away * sine,
            away * cosine,
            bend * sine,
            bend * cosine,
        ]
    };
    // Least squares: solve the six equations by elimination.
    let mut rows = [[0.0; 7]; 6];
    for (index, frame) in sound.iter().enumerate() {
        let terms = terms(index);
        for (row, term) in rows.iter_mut().zip(terms) {
            let others = terms.iter().copied().chain([f64::from(frame[0])]);
            for (cell, other) in row.iter_mut().zip(others) {
                *cell += term * other;
            }
        }
    }
    for pivot in 0..6 {
        let above = rows[pivot];
        for (row, cells) in rows.iter_mut().enumerate() {
            if row != pivot {
                let part = cells[pivot] / above[pivot];
                for (cell, above) in cells.iter_mut().zip(above) {
                    *cell -= part * above;
                }
            }
        }
    }
    let fit: Vec<f64> = (0..6).map(|row| rows[row][6] / rows[row][row]).collect();
    let (mut noise, mut sine) = (0.0, 0.0);
    for (index, frame) in sound.iter().enumerate() {
        let fitted: f64 = terms(index).iter().zip(&fit).map(|(a, b)| a * b).sum();
        noise += (f64::from(frame[0]) - fitted).powi(2);
        sine += fitted.powi(2);
    }
    let turned = (fit[0] * fit[3] - fit[1] * fit[2]) / (fit[0].powi(2) + fit[1].powi(2));
    let pitch = turned / (TAU * turns * middle) * 1e6;
    (10.0 * (noise / sine).log10(), pitch)
}

/// Checks 0.2 s of a sine: the noise in parts of 10 ms, as the pitch wanders
/// by a few millionths over a longer time, and the pitch over all of it.
fn check_sine(sound: &[Frame], hertz: f64, rate: u32, ppm: f64, what: &str) {
    let turns = hertz / f64::from(rate);
    for part in sound.chunks_exact(sound.len() / 20) {
        let (noise, _) = fit(part, turns);
        assert!(noise < NOISE_LIMIT_DB, "{what}: noise {noise:.1} dB");
    }
    let (_, pitch) = fit(sound, turns);
    let off = (pitch - ppm).abs();
    assert!(off < PITCH_LIMIT_PPM, "{what}: pitch {pitch:.1} ppm");
}

/// The largest step from one frame to the next. The sine itself goes 0.065
/// up or down at most.
fn largest_step(sound: &[Frame]) -> f32 {
    sound
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).abs())
        .fold(0.0, f32::max)
}

fn hour(synth_ppm: f64, device_ppm: f64) {
    let mut simulation = Simulation::new(48_000, 480, synth_ppm, device_ppm);
    simulation.run(5.0);
    let start = simulation.follower.latency();
    for minute in 0..60 {
        simulation.run(59.8);
        let sound = simulation.run(0.2);
        let ppm = synth_ppm - device_ppm;
        check_sine(&sound, 1000.0, 48_000, ppm, &format!("minute {minute}"));
        let off = simulation.follower.latency().abs_diff(start);
        assert!(off < Duration::from_millis(2), "minute {minute}: {off:?}");
    }
    assert_eq!(simulation.follower.counters(), Counters::default());
    assert_eq!(simulation.follower.spare(), SETTINGS.spare);
}

#[test]
fn an_hour_with_a_faster_synth_neither_empties_nor_overfills() {
    hour(100.0, -100.0);
}

#[test]
fn an_hour_with_a_slower_synth_neither_empties_nor_overfills() {
    hour(-100.0, 100.0);
}

#[test]
fn a_sine_stays_a_sine_at_every_rate_and_period() {
    for (to, period) in [(44_100, 441), (48_000, 128), (96_000, 960), (192_000, 1920)] {
        for hertz in [100.0, 1000.0, 10_000.0, 18_000.0] {
            let mut simulation = Simulation::new(to, period, 30.0, -20.0);
            simulation.hertz = hertz;
            simulation.run(20.0);
            let sound = simulation.run(0.2);
            check_sine(&sound, hertz, to, 50.0, &format!("{hertz} Hz at {to} Hz"));
            assert_eq!(simulation.follower.counters(), Counters::default());
        }
    }
}

#[test]
fn it_starts_from_silence_without_a_click() {
    let mut simulation = Simulation::new(48_000, 480, 0.0, 0.0);
    let sound = simulation.run(0.5);
    assert_eq!(sound[0], [0.0; 2]);
    assert!(largest_step(&sound) < 0.07);
}

#[test]
fn after_a_dropout_it_waits_a_step_longer_and_goes_on() {
    let mut simulation = Simulation::new(48_000, 480, 50.0, 0.0);
    simulation.run(5.0);
    let before = simulation.follower.latency();
    simulation.quiet_until = simulation.time() + 0.1;
    let gap = simulation.run(1.0);
    assert!(
        gap.chunks(480)
            .any(|part| part.iter().all(|frame| *frame == [0.0; 2]))
    );
    assert!(largest_step(&gap) < 0.07);
    let sound = simulation.run(20.0);
    assert_eq!(simulation.follower.counters().dropouts, 1);
    assert_eq!(simulation.follower.spare(), Duration::from_millis(5));
    let more = simulation.follower.latency().saturating_sub(before);
    assert!((1..=3).contains(&more.as_millis()), "{more:?} more");
    let end = &sound[sound.len() - 9600..];
    check_sine(end, 1000.0, 48_000, 50.0, "after the dropout");
}

#[test]
fn a_pause_is_no_dropout_but_a_short_gap_is() {
    let mut simulation = Simulation::new(48_000, 480, 0.0, 0.0);
    let settings = Settings {
        pauses: true,
        ..SETTINGS
    };
    (simulation.writer, simulation.follower) =
        bridge(FROM, 48_000, settings).expect("both rates are fine");
    for (quiet, dropouts) in [(1.0, 0), (0.04, 1), (1.0, 1)] {
        simulation.run(2.0);
        simulation.quiet_until = simulation.time() + quiet;
        let sound = simulation.run(quiet + 1.0);
        assert!(largest_step(&sound) < 0.07, "{quiet} s");
        let counters = simulation.follower.counters();
        assert_eq!(
            (counters.dropouts, counters.skips),
            (dropouts, 0),
            "{quiet} s"
        );
    }
    assert_eq!(simulation.follower.spare(), Duration::from_millis(5));
}

#[test]
fn the_waiting_sound_grows_up_to_its_limit() {
    let mut simulation = Simulation::new(48_000, 480, 0.0, 0.0);
    for _ in 0..40 {
        simulation.run(0.3);
        simulation.quiet_until = simulation.time() + 0.1;
    }
    assert_eq!(simulation.follower.spare(), SETTINGS.most);
    simulation.run(1.0);
    let before = simulation.follower.counters();
    simulation.run(10.0);
    assert_eq!(simulation.follower.counters(), before);
}

#[test]
fn when_the_device_was_away_the_old_sound_is_left_out() {
    let mut simulation = Simulation::new(48_000, 480, 0.0, 0.0);
    simulation.run(5.0);
    let before = simulation.follower.latency();
    // Half a second without a period.
    simulation.periods += 50;
    let sound = simulation.run(5.0);
    let counters = simulation.follower.counters();
    assert_eq!((counters.dropouts, counters.skips), (0, 1));
    assert_eq!(simulation.follower.spare(), SETTINGS.spare);
    let off = simulation.follower.latency().abs_diff(before);
    assert!(off < Duration::from_millis(2), "{off:?}");
    assert!(largest_step(&sound) < 0.07);
}

#[test]
fn it_also_follows_large_blocks_into_small_ones() {
    // The way back: a device brings 10 ms at a time, and the synth takes a
    // packet each millisecond.
    let (mut writer, mut follower) = bridge(48_000, FROM, SETTINGS).unwrap();
    let mut frame = 0u32;
    let mut sound = Vec::new();
    for millisecond in 0..20_000u64 {
        let now = Duration::from_millis(millisecond);
        if millisecond % 10 == 0 {
            let start = frame;
            frame += 480;
            let sine = (start..frame).map(|frame| {
                let turns = f64::from(frame % 48) / 48.0;
                [(0.5 * (TAU * turns).sin()) as f32; 2]
            });
            writer.write(sine, now);
        }
        let mut packet = [[9.0; 2]; 45];
        let length = if millisecond % 10 == 9 { 45 } else { 44 };
        follower.fill(&mut packet[..length], now + Duration::from_micros(300));
        sound.extend_from_slice(&packet[..length]);
    }
    assert_eq!(follower.counters(), Counters::default());
    let latency = follower.latency();
    assert!(latency < Duration::from_millis(16), "{latency:?}");
    let end = &sound[sound.len() - 8820..];
    check_sine(end, 1000.0, FROM, 0.0, "at the end");
}

#[test]
fn a_rate_of_zero_is_refused() {
    assert!(bridge(0, 48_000, SETTINGS).is_err());
    assert!(bridge(FROM, 0, SETTINGS).is_err());
}
