//! The player with simulated devices, fed by the emulator's sound.

use std::thread;
use std::time::{Duration, Instant};

use audio_bridge::player::{Choice, Player, Setup, State};
use audio_bridge::samples::frames_from_bytes;
use audio_bridge::{Reader, ring};
use sh201_emulator::sound::EmulatedSound;
use usb_audio::Running;

mod common;
use common::{Pc, device, id, wait_until};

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
    pc.change(|world| world.devices.retain(|device| device.name != "Cable"));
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
