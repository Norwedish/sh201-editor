//! The streams against the emulator's sound, in simulated time.

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use sh201_emulator::sound::{EmulatedSound, tone_frame};
use usb_audio::format::FRAME_BYTES;
use usb_audio::stream::{Running, SoundPipe, Stream};
use usb_audio::{AudioError, Counters};

const MARGIN: usize = 4;
/// Packets before something goes wrong. The tone is not at zero then, so its
/// first frame does not look like silence.
const BEFORE: usize = 53;

fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

fn silent(frame: &[u8]) -> bool {
    frame.iter().all(|byte| *byte == 0)
}

/// Runs `packets` steps, and gives back what came from the synth. What goes
/// to it is a copy of that.
fn steps(stream: &mut Stream<EmulatedSound>, packets: usize) -> Vec<u8> {
    let mut heard = Vec::new();
    for _ in 0..packets {
        stream
            .step(&mut |from: &[u8], to: &mut [u8]| {
                heard.extend_from_slice(from);
                to.copy_from_slice(from);
            })
            .expect("the stream goes on");
    }
    heard
}

/// Checks that the sound is the tone from its first frame on, apart from at
/// most one silent part, and gives that part's length in frames.
fn silent_part(heard: &[u8]) -> usize {
    let frames: Vec<&[u8]> = heard.chunks(FRAME_BYTES).collect();
    let is_tone = |index: usize| frames[index] == tone_frame(index as u64);
    let Some(start) = (0..frames.len()).find(|index| !is_tone(*index)) else {
        return 0;
    };
    // The silence may be a frame longer or shorter than what is missing, as
    // a packet holds 44 or 45 frames.
    let mut end = start;
    while silent(frames[end]) {
        end += 1;
    }
    let shift = (-1i64..=1)
        .find(|shift| {
            (end..frames.len())
                .all(|index| frames[index] == tone_frame((index as i64 + shift) as u64))
        })
        .expect("the tone goes on at its own time after the silence");
    (end as i64 - start as i64 + shift) as usize
}

#[test]
fn an_undisturbed_stream_passes_every_frame_both_ways() {
    let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
    stream.pipe_mut().keep_played();
    let heard = steps(&mut stream, 1000);
    assert_eq!(heard.len(), 44_100 * FRAME_BYTES);
    assert_eq!(silent_part(&heard), 0);
    assert_eq!(
        stream.counters(),
        Counters {
            packets: 1000,
            ..Counters::default()
        }
    );
    // The margin's silence comes first, then the same sound.
    let played = stream.pipe_mut().played();
    let margin = played.len() - heard.len();
    assert!(silent(&played[..margin]));
    assert_eq!(margin / FRAME_BYTES, 176);
    assert!(played[margin..] == heard);
}

#[test]
fn a_bad_packet_becomes_silence_of_the_same_length() {
    let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
    let mut heard = steps(&mut stream, BEFORE);
    stream.pipe_mut().spoil(1);
    heard.extend(steps(&mut stream, 50));
    assert!((44..=45).contains(&silent_part(&heard)));
    let counters = stream.counters();
    assert_eq!((counters.bad, counters.lost), (1, 0));
    assert_eq!(counters.ran_dry, 0);
}

#[test]
fn a_thread_that_is_a_little_late_loses_nothing() {
    let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
    let mut heard = steps(&mut stream, BEFORE);
    stream.pipe_mut().pass(ms(3));
    heard.extend(steps(&mut stream, 50));
    assert_eq!(silent_part(&heard), 0);
    assert_eq!(stream.counters().ran_dry, 0);
}

#[test]
fn after_running_dry_the_margin_is_as_before() {
    let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
    let mut heard = steps(&mut stream, BEFORE);
    let before = stream.pipe_mut().waiting().unwrap();
    // Longer than the margin, but the synth's packets still fit.
    stream.pipe_mut().pass(ms(10));
    heard.extend(steps(&mut stream, 50));
    assert_eq!(silent_part(&heard), 0);
    let counters = stream.counters();
    assert_eq!((counters.lost, counters.ran_dry), (0, 1));
    assert_eq!(stream.pipe_mut().waiting().unwrap(), before);
}

#[test]
fn lost_packets_become_silence_of_the_same_length() {
    for late in [20, 40, 700] {
        let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
        let mut heard = steps(&mut stream, BEFORE);
        let before = stream.pipe_mut().waiting().unwrap();
        stream.pipe_mut().pass(ms(late));
        heard.extend(steps(&mut stream, 100));
        let counters = stream.counters();
        assert_eq!(counters.restarts, 1, "{late} ms late");
        assert!(counters.lost > 0, "{late} ms late");
        let silence = silent_part(&heard) as u64;
        assert!(
            (counters.lost * 44..=counters.lost * 45).contains(&silence),
            "{late} ms late: {silence} silent frames for {} packets",
            counters.lost
        );
        assert_eq!(counters.ran_dry, 1, "{late} ms late");
        assert_eq!(stream.pipe_mut().waiting().unwrap(), before);
    }
}

#[test]
fn a_stream_that_was_away_too_long_ends() {
    let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
    steps(&mut stream, BEFORE);
    stream.pipe_mut().pass(Duration::from_secs(60));
    let error = (0..100).find_map(|_| stream.step(&mut |_: &[u8], _: &mut [u8]| {}).err());
    assert_eq!(error, Some(AudioError::Stalled));
}

#[test]
fn a_stream_of_only_bad_packets_ends() {
    let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
    steps(&mut stream, BEFORE);
    stream.pipe_mut().spoil(100);
    steps(&mut stream, 200);
    stream.pipe_mut().spoil(1000);
    steps(&mut stream, 100);
    let ended = stream.step(&mut |_: &[u8], _: &mut [u8]| {});
    assert_eq!(ended, Err(AudioError::Stalled));
}

#[test]
fn the_synths_clock_sets_the_frames() {
    for ppm in [-200, 200] {
        let mut stream = Stream::new(EmulatedSound::simulated(ppm), MARGIN);
        let frames = steps(&mut stream, 100_000).len() / FRAME_BYTES;
        let expected = 4_410_000 + i64::from(ppm) * 441 / 100;
        assert!((frames as i64 - expected).abs() <= 1, "{ppm} ppm: {frames}");
        assert_eq!(stream.counters().ran_dry, 0);
    }
}

#[test]
fn unplugging_ends_the_stream_with_an_error() {
    let mut stream = Stream::new(EmulatedSound::simulated(0), MARGIN);
    steps(&mut stream, BEFORE);
    stream.pipe_mut().unplug();
    let ended = stream.step(&mut |_: &[u8], _: &mut [u8]| {});
    assert_eq!(ended, Err(AudioError::Disconnected));
}

#[test]
fn a_running_stream_stops_when_asked() {
    let (sender, sound) = channel();
    let running = Running::start(
        MARGIN,
        || Ok(EmulatedSound::in_real_time(0)),
        move |from: &[u8], _: &mut [u8]| {
            let _ = sender.send(from.len());
        },
    )
    .unwrap();
    for _ in 0..20 {
        assert!(sound.recv_timeout(Duration::from_secs(5)).unwrap() >= 264);
    }
    assert!(running.is_running());
    assert!(running.counters().packets > 0);
    let stopping = Instant::now();
    assert_eq!(running.stop(), Ok(()));
    assert!(stopping.elapsed() < Duration::from_secs(5));
    // The sound's closure is gone, so nothing plays on.
    while sound.recv().is_ok() {}
}

#[test]
fn a_running_stream_tells_why_it_ended() {
    let unplugged = || {
        let mut sound = EmulatedSound::in_real_time(0);
        sound.unplug();
        Ok(sound)
    };
    for (running, reason) in [
        (
            Running::start(MARGIN, unplugged, |_: &[u8], _: &mut [u8]| {}),
            AudioError::Disconnected,
        ),
        (
            Running::start(
                MARGIN,
                || Err::<EmulatedSound, _>(AudioError::NotFound),
                |_: &[u8], _: &mut [u8]| {},
            ),
            AudioError::NotFound,
        ),
    ] {
        let running = running.unwrap();
        let waiting = Instant::now();
        while running.is_running() && waiting.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(ms(1));
        }
        assert!(!running.is_running());
        assert_eq!(running.stop(), Err(reason));
    }
}
