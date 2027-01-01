//! The sound as a whole, with the emulator's tone and simulated devices.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use audio_bridge::capturer::{self, Capturer, Origin};
use audio_bridge::devices::DeviceInfo;
use audio_bridge::player::{Choice, Player, State};
use audio_bridge::samples::frames_from_bytes;
use audio_bridge::sound::{Input, Output, Sound, Synth, View};
use sh201_emulator::sound::{EmulatedSound, tone_frame};
use usb_audio::{AudioError, Received, Running, SoundPipe};

mod common;
use common::{Pc, TONE_PEAK, device, id, wait_until};

/// A device that brings sound in.
fn source(name: &str) -> DeviceInfo {
    DeviceInfo {
        id: format!("id of the input {name}"),
        name: name.to_string(),
    }
}

/// The emulator's sound over a cable that can be cut.
struct Cable {
    sound: EmulatedSound,
    cut: Arc<AtomicBool>,
    heard: Arc<Mutex<Vec<u8>>>,
}

impl SoundPipe for Cable {
    fn receive(
        &mut self,
        sound: &mut Vec<u8>,
        timeout: Duration,
    ) -> Result<Option<Received>, AudioError> {
        if self.cut.load(Ordering::Relaxed) {
            return Err(AudioError::Disconnected);
        }
        self.sound.receive(sound, timeout)
    }

    fn waiting(&mut self) -> Result<usize, AudioError> {
        self.sound.waiting()
    }

    fn send(&mut self, packet: &[u8], go_on: bool) -> Result<(), AudioError> {
        self.heard.lock().expect("no thread failed").extend(packet);
        self.sound.send(packet, go_on)
    }

    fn failed(&self) -> u64 {
        self.sound.failed()
    }

    fn now(&self) -> Duration {
        self.sound.now()
    }
}

/// An emulated synth, and what a test can do to it.
#[derive(Clone, Default)]
struct Bench {
    pc: Pc,
    cut: Arc<AtomicBool>,
    /// How many packets of the next stream arrive badly.
    spoil: Arc<AtomicUsize>,
    /// How often a stream was started.
    streams: Arc<AtomicUsize>,
    /// What the synth got.
    heard: Arc<Mutex<Vec<u8>>>,
}

impl Bench {
    fn new() -> Self {
        let pc = Pc::with(&["Speakers", "Cable"], "Speakers");
        pc.change(|world| world.sources = vec![source("Microphone"), source("Cable")]);
        Self {
            pc,
            ..Self::default()
        }
    }

    fn synth(&self) -> Synth {
        let (bench, pc, sources) = (self.clone(), self.pc.clone(), self.pc.clone());
        Synth {
            stream: Box::new(move |on_packet| {
                bench.streams.fetch_add(1, Ordering::Relaxed);
                let mut sound = EmulatedSound::in_real_time(0);
                sound.spoil(bench.spoil.swap(0, Ordering::Relaxed) as u32);
                let (cut, heard) = (Arc::clone(&bench.cut), Arc::clone(&bench.heard));
                Running::start(4, move || Ok(Cable { sound, cut, heard }), on_packet)
            }),
            player: Box::new(move |setup, reader| {
                let pc = pc.clone();
                Player::start(setup, reader, move || Ok(pc))
            }),
            capturer: Box::new(move |setup| {
                let pc = sources.clone();
                Capturer::start(setup, move || Ok(pc))
            }),
        }
    }

    /// The loudest sample the synth gets in the next 200 ms.
    fn synth_hears(&self) -> f32 {
        self.heard.lock().expect("no thread failed").clear();
        thread::sleep(Duration::from_millis(200));
        let heard = self.heard.lock().expect("no thread failed");
        assert!(heard.len() > 150 * 264, "the stream to the synth runs");
        let samples = frames_from_bytes(&heard).flatten();
        samples.fold(0.0, |peak, sample| peak.max(sample.abs()))
    }

    fn tone_at(&self, name: Option<&str>) {
        let at = name.map(|name| source(name).id);
        self.pc.change(|world| world.tone_at = at);
    }

    fn streams(&self) -> usize {
        self.streams.load(Ordering::Relaxed)
    }
}

fn output(on: bool, choice: Choice) -> Output {
    Output {
        on,
        choice,
        spare: Duration::from_millis(10),
    }
}

fn wait_for(sound: &mut Sound, done: impl Fn(&View) -> bool) -> View {
    let mut last = sound.view();
    let came = wait_until(|| {
        last = sound.view();
        done(&last)
    });
    assert!(came, "{last:?}");
    last
}

fn plays_on(name: &str) -> impl Fn(&View) -> bool {
    let state = Some(State::Playing(name.to_string()));
    move |view| view.state == state
}

/// A folder of its own, that is removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("sh201-sound-{name}-{}", std::process::id());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn it_plays_once_it_is_on_and_a_synth_is_there_in_any_order() {
    let bench = Bench::new();
    let mut sound = Sound::default();
    sound.attach(bench.synth());
    let view = sound.view();
    assert!(view.attached && !view.on);
    assert_eq!((view.state, bench.streams()), (None, 0), "off at first");

    sound.set_output(output(true, Choice::Default));
    assert!(bench.pc.hears("Speakers"));
    let view = wait_for(&mut sound, plays_on("Speakers"));
    assert!(view.latency > Duration::from_millis(5));

    // Gone and back: it starts by itself.
    sound.detach();
    let view = sound.view();
    assert_eq!((view.attached, view.on, view.state), (false, true, None));
    assert_eq!(view.peaks, [0.0; 2]);
    sound.attach(bench.synth());
    assert!(bench.pc.hears("Speakers"));

    sound.set_output(output(false, Choice::Default));
    assert_eq!(sound.view().state, None);
    let streams = bench.streams();
    thread::sleep(Duration::from_millis(50));
    sound.view();
    assert_eq!(bench.streams(), streams);
}

#[test]
fn another_device_does_not_interrupt_the_stream() {
    let bench = Bench::new();
    let mut sound = Sound::default();
    sound.set_output(output(true, Choice::Default));
    sound.attach(bench.synth());
    assert!(bench.pc.hears("Speakers"));
    sound.set_output(output(true, Choice::Device(device("Cable"))));
    assert!(bench.pc.hears("Cable"));
    wait_for(&mut sound, plays_on("Cable"));
    assert_eq!(bench.streams(), 1);
}

#[test]
fn the_meter_shows_the_synth_and_the_level_only_changes_the_pc() {
    let bench = Bench::new();
    let mut sound = Sound::default();
    sound.level().set(0.0);
    sound.set_output(output(true, Choice::Default));
    sound.attach(bench.synth());
    // The tone's peak is -20 dBFS.
    let heard = |view: &View| view.peaks.iter().all(|peak| (peak - 0.1).abs() < 0.001);
    wait_for(&mut sound, heard);
    wait_for(&mut sound, plays_on("Speakers"));
    let loudest = |bench: &Bench| {
        bench.pc.world().played.clear();
        thread::sleep(Duration::from_millis(300));
        let world = bench.pc.world();
        let samples = world.played.iter().map(|(_, frame)| frame[0].abs());
        samples.fold(0.0, f32::max)
    };
    assert!(loudest(&bench) < 1e-6);
    sound.level().set(0.5);
    thread::sleep(Duration::from_millis(200));
    assert!((loudest(&bench) - 0.05).abs() < 0.002);
    wait_for(&mut sound, heard);
}

#[test]
fn it_records_without_playing_and_says_what_is_missing() {
    let bench = Bench::new();
    let folder = Folder::new("records");
    let mut sound = Sound::default();
    assert!(sound.record(&folder.0, "take").is_err(), "no synth");
    sound.attach(bench.synth());
    bench.spoil.store(50, Ordering::Relaxed);
    sound.record(&folder.0, "take").expect("a recording");
    assert!(sound.record(&folder.0, "take").is_err(), "one at a time");
    let long = Duration::from_millis(300);
    let recorded = |view: &View| view.recorded.clone().unwrap_or_default();
    let view = wait_for(&mut sound, |view| recorded(view).progress.length() > long);
    assert!(recorded(&view).running);
    assert_eq!(view.state, None, "nothing plays");

    sound.stop_recording();
    let done = recorded(&sound.view());
    assert!(!done.running);
    assert_eq!(done.progress.failed, None);
    assert_eq!(done.progress.files, [folder.0.join("take.wav")]);
    // Some of the bad packets may have come before the recording began.
    assert!(done.missing <= Duration::from_millis(50));
    assert!(done.missing > Duration::from_millis(20), "{done:?}");
    let file = std::fs::read(&done.progress.files[0]).expect("the file");
    let sound_bytes = &file[44..];
    // After the silence comes the tone, sample for sample.
    let last = &sound_bytes[sound_bytes.len() - 6000..];
    let tone: Vec<u8> = (0..88_200).flat_map(tone_frame).collect();
    assert!(tone.windows(6000).step_by(6).any(|part| part == last));
}

#[test]
fn recording_and_playing_do_not_disturb_each_other() {
    let bench = Bench::new();
    let folder = Folder::new("both");
    let mut sound = Sound::default();
    sound.attach(bench.synth());
    sound.record(&folder.0, "take").expect("a recording");
    sound.set_output(output(true, Choice::Default));
    assert!(bench.pc.hears("Speakers"));
    sound.set_output(output(false, Choice::Default));
    let running = |view: &View| view.recorded.as_ref().is_some_and(|take| take.running);
    assert!(running(&sound.view()));
    sound.set_output(output(true, Choice::Default));
    sound.stop_recording();
    assert!(!running(&sound.view()));
    assert!(bench.pc.hears("Speakers"));
    assert_eq!(bench.streams(), 1);
}

#[test]
fn a_cut_cable_ends_the_recording_and_the_sound_comes_back() {
    let bench = Bench::new();
    let folder = Folder::new("cut");
    let mut sound = Sound::default();
    sound.set_output(output(true, Choice::Default));
    sound.attach(bench.synth());
    sound.record(&folder.0, "take").expect("a recording");
    assert!(bench.pc.hears("Speakers"));
    bench.cut.store(true, Ordering::Relaxed);
    let view = wait_for(&mut sound, |view| view.failed.is_some());
    assert_eq!(view.failed.as_deref(), Some("the SH-201 is gone"));
    let take = view.recorded.expect("the recording");
    assert!(!take.running);
    assert_eq!(take.progress.failed.as_deref(), Some("the SH-201 is gone"));
    assert!(take.progress.frames > 0);
    bench.cut.store(false, Ordering::Relaxed);
    let view = wait_for(&mut sound, plays_on("Speakers"));
    assert_eq!(view.failed, None);
    assert!(bench.pc.hears("Speakers"));
}

#[test]
fn a_folder_that_cannot_be_written_to_leaves_nothing_running() {
    let bench = Bench::new();
    let folder = Folder::new("refused");
    std::fs::write(&folder.0, "a file").expect("a file in the way");
    let mut sound = Sound::default();
    sound.attach(bench.synth());
    assert!(sound.record(&folder.0, "take").is_err());
    let view = sound.view();
    assert_eq!((view.recorded, view.failed), (None, None));
    std::fs::remove_file(&folder.0).expect("the file");
}

fn input(on: bool, origin: Origin) -> Input {
    Input {
        on,
        origin,
        spare: Duration::from_millis(30),
    }
}

fn from(name: &str) -> Origin {
    Origin::Device(source(name))
}

fn input_is(state: capturer::State) -> impl Fn(&View) -> bool {
    move |view| view.input.state.as_ref() == Some(&state)
}

fn near(level: f32, wanted: f32) -> bool {
    (level - wanted).abs() < 0.01 * wanted.max(0.01)
}

#[test]
fn the_synth_gets_the_pcs_sound_and_silence_when_nothing_plays() {
    let bench = Bench::new();
    let mut sound = Sound::default();
    sound.attach(bench.synth());
    sound.set_input(input(true, Origin::Everything));
    wait_for(&mut sound, input_is(capturer::State::Sending));
    assert_eq!(bench.synth_hears(), 0.0, "nothing plays yet");
    for name in ["Microphone", "Cable"] {
        bench.tone_at(Some(name));
        thread::sleep(Duration::from_millis(200));
        assert!(near(bench.synth_hears(), TONE_PEAK));
        let view = sound.view();
        assert!(near(view.input.peaks[0], TONE_PEAK));
        assert!(view.input.latency > Duration::from_millis(5));
        bench.tone_at(None);
        thread::sleep(Duration::from_millis(200));
        assert_eq!(bench.synth_hears(), 0.0);
    }
    let view = sound.view();
    assert_eq!(view.input.dropouts, 0, "a pause is no dropout");
    assert_eq!(view.input.spare, Duration::from_millis(30));
    assert_eq!(view.state, None, "the synth itself does not play");
    sound.set_input(input(false, Origin::Everything));
    assert_eq!(sound.view().input.state, None);
}

#[test]
fn the_level_to_the_synth_leaves_its_meter_alone() {
    let bench = Bench::new();
    bench.tone_at(Some("Microphone"));
    let mut sound = Sound::default();
    sound.input_level().set(0.5);
    sound.set_input(input(true, from("Microphone")));
    sound.attach(bench.synth());
    wait_for(&mut sound, |view| near(view.input.peaks[0], TONE_PEAK));
    thread::sleep(Duration::from_millis(100));
    assert!(near(bench.synth_hears(), TONE_PEAK / 2.0));
}

#[test]
fn a_device_gives_only_its_own_sound_and_can_go_and_come() {
    let bench = Bench::new();
    bench.tone_at(Some("Microphone"));
    let mut sound = Sound::default();
    sound.attach(bench.synth());
    sound.set_input(input(true, from("Cable")));
    wait_for(&mut sound, input_is(capturer::State::Sending));
    assert_eq!(bench.synth_hears(), 0.0);
    bench
        .pc
        .change(|world| world.sources.retain(|there| *there != source("Cable")));
    wait_for(
        &mut sound,
        input_is(capturer::State::Missing("Cable".to_string())),
    );
    assert_eq!(bench.synth_hears(), 0.0, "no other device takes its place");
    bench.tone_at(Some("Cable"));
    bench.pc.change(|world| world.sources.push(source("Cable")));
    wait_for(&mut sound, |view| near(view.input.peaks[0], TONE_PEAK));
}

#[test]
fn the_synths_own_sound_never_goes_back_to_it() {
    let bench = Bench::new();
    bench.tone_at(Some("Cable"));
    let blocked = || input_is(capturer::State::Blocked("Cable".to_string()));
    let sends = |view: &View| near(view.input.peaks[0], TONE_PEAK);
    let mut sound = Sound::default();
    sound.attach(bench.synth());
    sound.set_input(input(true, from("Cable")));
    sound.set_output(output(true, Choice::Default));
    wait_for(&mut sound, sends);

    // Windows' default device becomes the other end of the source.
    bench.pc.change(|world| world.default = Some(id("Cable")));
    wait_for(&mut sound, blocked());
    thread::sleep(Duration::from_millis(50));
    assert_eq!(bench.synth_hears(), 0.0);
    bench
        .pc
        .change(|world| world.default = Some(id("Speakers")));
    wait_for(&mut sound, sends);
    // By choice.
    sound.set_output(output(true, Choice::Device(device("Cable"))));
    wait_for(&mut sound, blocked());
    sound.set_output(output(true, Choice::Device(device("Speakers"))));
    wait_for(&mut sound, sends);
    sound.set_output(output(true, Choice::Device(device("Cable"))));
    wait_for(&mut sound, blocked());
    // The synth plays all the while, and everything else still goes to it.
    wait_for(&mut sound, plays_on("Cable"));
    sound.set_input(input(true, Origin::Everything));
    wait_for(&mut sound, sends);
}

#[test]
fn a_source_that_refuses_is_tried_again() {
    let bench = Bench::new();
    bench.tone_at(Some("Microphone"));
    bench.pc.change(|world| world.refuses = true);
    let mut sound = Sound::default();
    sound.attach(bench.synth());
    sound.set_input(input(true, Origin::Everything));
    wait_for(
        &mut sound,
        input_is(capturer::State::Failed("in use".to_string())),
    );
    bench.pc.change(|world| world.refuses = false);
    wait_for(&mut sound, |view| near(view.input.peaks[0], TONE_PEAK));
}
