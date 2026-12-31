//! The player with simulated devices, fed by the emulator's sound.

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use audio_bridge::devices::{DeviceError, DeviceInfo, Sink, Sinks};
use audio_bridge::player::{Choice, Player, Setup, State};
use audio_bridge::samples::frames_from_bytes;
use audio_bridge::{Frame, Reader, ring};
use sh201_emulator::sound::EmulatedSound;
use usb_audio::Running;

const PERIOD: usize = 240;

/// The PC's devices: what is plugged in, and what each one played.
#[derive(Default)]
struct World {
    devices: Vec<DeviceInfo>,
    default: Option<String>,
    changed: bool,
    refuses: bool,
    played: Vec<(String, Frame)>,
}

#[derive(Clone, Default)]
struct Pc(Arc<Mutex<World>>);

impl Pc {
    fn with(devices: &[&str], default: &str) -> Self {
        let pc = Self::default();
        pc.change(|world| {
            world.devices = devices.iter().map(|name| device(name)).collect();
            world.default = Some(id(default));
        });
        pc
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.0.lock().expect("no thread failed")
    }

    fn change(&self, change: impl FnOnce(&mut World)) {
        let mut world = self.world();
        change(&mut world);
        world.changed = true;
    }

    fn unplug(&self, name: &str) {
        self.change(|world| world.devices.retain(|device| device.name != name));
    }

    /// Whether a device has played anything but silence since this is asked.
    fn hears(&self, name: &str) -> bool {
        self.world().played.clear();
        wait_until(|| {
            let world = self.world();
            let loud = |(on, frame): &(String, Frame)| *on == id(name) && frame[0].abs() > 0.05;
            world.played.iter().any(loud)
        })
    }
}

fn id(name: &str) -> String {
    format!("id of {name}")
}

fn device(name: &str) -> DeviceInfo {
    DeviceInfo {
        id: id(name),
        name: name.to_string(),
    }
}

struct FakeSink {
    pc: Pc,
    id: String,
}

impl Sinks for Pc {
    type Sink = FakeSink;

    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        Ok(self.world().devices.clone())
    }

    fn default_id(&self) -> Result<Option<String>, DeviceError> {
        Ok(self.world().default.clone())
    }

    fn changed(&self) -> bool {
        std::mem::take(&mut self.world().changed)
    }

    fn open(&self, id: &str) -> Result<FakeSink, DeviceError> {
        if self.world().refuses {
            return Err(DeviceError::Other("in use".to_string()));
        }
        Ok(FakeSink {
            pc: self.clone(),
            id: id.to_string(),
        })
    }
}

impl Sink for FakeSink {
    fn rate(&self) -> u32 {
        48_000
    }

    fn latency(&self) -> Duration {
        Duration::from_millis(5)
    }

    fn next(&mut self, fill: &mut dyn FnMut(&mut [Frame])) -> Result<(), DeviceError> {
        thread::sleep(Duration::from_millis(5));
        let mut frames = [[0.0; 2]; PERIOD];
        fill(&mut frames);
        let mut world = self.pc.world();
        if !world.devices.iter().any(|device| device.id == self.id) {
            return Err(DeviceError::Gone);
        }
        let played = frames.iter().map(|frame| (self.id.clone(), *frame));
        world.played.extend(played);
        Ok(())
    }
}

fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(2));
    }
    false
}

/// The emulator's sound into a ring, until the `Running` is dropped.
fn emulator(epoch: Instant) -> (Running, Reader) {
    let (mut writer, reader) = ring(1 << 14);
    let running = Running::start(
        4,
        || Ok(EmulatedSound::in_real_time(0)),
        move |from: &[u8], _: &mut [u8]| {
            writer.write(frames_from_bytes(from), epoch.elapsed());
        },
    );
    (running.expect("a thread for the emulator"), reader)
}

fn play(pc: &Pc, choice: Choice, epoch: Instant, reader: Reader) -> Player {
    let pc = pc.clone();
    let setup = Setup {
        choice,
        epoch,
        spare: Duration::from_millis(10),
    };
    Player::start(setup, reader, move || Ok(pc)).expect("a thread for the player")
}

fn playing(name: &str) -> State {
    State::Playing(name.to_string())
}

#[test]
fn it_plays_on_the_chosen_device_only() {
    let pc = Pc::with(&["Speakers", "Cable"], "Speakers");
    let epoch = Instant::now();
    let (_synth, reader) = emulator(epoch);
    let player = play(&pc, Choice::Device(device("Cable")), epoch, reader);
    assert!(pc.hears("Cable"));
    assert_eq!(player.status().state, playing("Cable"));
    assert!(player.status().latency > Duration::from_millis(5));
    let world = pc.world();
    assert!(world.played.iter().all(|(on, _)| *on == id("Cable")));
}

#[test]
fn it_follows_windows_default_device() {
    let pc = Pc::with(&["Speakers", "Headphones"], "Speakers");
    let epoch = Instant::now();
    let (_synth, reader) = emulator(epoch);
    let player = play(&pc, Choice::Default, epoch, reader);
    assert!(pc.hears("Speakers"));
    pc.change(|world| world.default = Some(id("Headphones")));
    assert!(pc.hears("Headphones"));
    assert_eq!(player.status().state, playing("Headphones"));
    // Also when the device itself goes away.
    pc.change(|world| {
        world.devices.pop();
        world.default = Some(id("Speakers"));
    });
    assert!(pc.hears("Speakers"));
}

#[test]
fn a_chosen_device_does_not_follow_the_default() {
    let pc = Pc::with(&["Speakers", "Cable"], "Speakers");
    let epoch = Instant::now();
    let (_synth, reader) = emulator(epoch);
    let player = play(&pc, Choice::Device(device("Speakers")), epoch, reader);
    assert!(pc.hears("Speakers"));
    pc.change(|world| world.default = Some(id("Cable")));
    assert!(pc.hears("Speakers"));
    assert_eq!(player.status().state, playing("Speakers"));
}

#[test]
fn a_missing_device_is_named_and_plays_once_it_is_there() {
    let pc = Pc::with(&["Speakers"], "Speakers");
    let epoch = Instant::now();
    let (_synth, reader) = emulator(epoch);
    let player = play(&pc, Choice::Device(device("Cable")), epoch, reader);
    let missing = State::Missing("Cable".to_string());
    assert!(wait_until(|| player.status().state == missing));
    pc.change(|world| world.devices.push(device("Cable")));
    assert!(pc.hears("Cable"));
    pc.unplug("Cable");
    assert!(wait_until(|| player.status().state == missing));
    assert_eq!(player.status().latency, Duration::ZERO);
    // It went nowhere else.
    let world = pc.world();
    assert!(world.played.iter().all(|(on, _)| *on == id("Cable")));
}

#[test]
fn without_any_device_it_waits_for_one() {
    let pc = Pc::default();
    let epoch = Instant::now();
    let (_synth, reader) = emulator(epoch);
    let player = play(&pc, Choice::Default, epoch, reader);
    assert!(wait_until(|| player.status().state == State::NoDevice));
    pc.change(|world| {
        world.devices.push(device("Speakers"));
        world.default = Some(id("Speakers"));
    });
    assert!(pc.hears("Speakers"));
}

#[test]
fn a_device_that_refuses_is_tried_again() {
    let pc = Pc::with(&["Speakers"], "Speakers");
    pc.change(|world| world.refuses = true);
    let epoch = Instant::now();
    let (_synth, reader) = emulator(epoch);
    let player = play(&pc, Choice::Default, epoch, reader);
    let failed = State::Failed {
        device: "Speakers".to_string(),
        reason: "in use".to_string(),
    };
    assert!(wait_until(|| player.status().state == failed));
    pc.change(|world| world.refuses = false);
    assert!(pc.hears("Speakers"));
}

#[test]
fn stopping_gives_the_sound_back_for_another_device() {
    let pc = Pc::with(&["Speakers", "Cable"], "Speakers");
    let epoch = Instant::now();
    let (_synth, reader) = emulator(epoch);
    let player = play(&pc, Choice::Default, epoch, reader);
    assert!(pc.hears("Speakers"));
    let reader = player.stop().unwrap();
    // The ring is full by now, with sound that nobody wants to hear any more.
    thread::sleep(Duration::from_millis(500));
    let player = play(&pc, Choice::Device(device("Cable")), epoch, reader);
    assert!(pc.hears("Cable"));
    assert!(player.status().latency < Duration::from_millis(100));
}
