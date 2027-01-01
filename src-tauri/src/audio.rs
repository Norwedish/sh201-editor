//! The sound in the editor, to the PC and to the synth (Tasks 50 and 51): it starts and stops with the
//! connection, and what it does goes out as the [`AUDIO_EVENT`] event.
//! `audio_bridge::sound` does the work; this gives it a synth and devices,
//! and looks after it.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use audio_bridge::capturer::{self, Capturer, Origin};
use audio_bridge::devices::{DeviceError, DeviceInfo, other_end};
use audio_bridge::player::{Choice, Player, State};
use audio_bridge::sound::{Input, InputView, Level, Output, Recorded, Sound, Synth, View};
use serde::{Deserialize, Serialize};
use sh201_emulator::sound::EmulatedSound;
use usb_audio::Running;

use crate::backup::is_plain_name;
use crate::emulator::EmulatedDevices;

/// The event that carries each [`AudioUpdate`] to the frontend.
pub const AUDIO_EVENT: &str = "audio-update";
/// Milliseconds of sound waiting to be sent to the synth. Half of it was
/// enough in the trial.
const MARGIN: usize = 4;
/// How often the meters move, and what ended by itself is noticed.
const LOOK_EVERY: Duration = Duration::from_millis(40);
/// This level and lower ones are silence, in dB.
const SILENT_DB: f32 = -60.0;
/// The most sound that may wait at first, whatever the frontend remembers.
const MOST_SPARE_MS: u64 = 50;

/// Whether the editor can carry the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Support {
    /// The synth is connected in a way that has sound.
    Ready,
    /// Windows, without a connection over USB.
    NeedsUsb,
    /// Not on this system, which does it itself.
    Absent,
}

/// What the sound to the PC does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Playback {
    Off,
    Starting,
    Playing {
        device: String,
    },
    /// The chosen device is not there.
    Missing {
        device: String,
    },
    NoDevice,
    /// A device, or without one the sound over USB. It is tried again.
    Failed {
        device: Option<String>,
        reason: String,
    },
}

/// What the sound to the synth does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ToSynth {
    Off,
    Starting,
    Sending,
    /// The synth plays on this device, the other end of the chosen cable, so
    /// its own sound would come back.
    Blocked {
        device: String,
    },
    /// The chosen device is not there.
    Missing {
        device: String,
    },
    /// It is tried again.
    Failed {
        reason: String,
    },
}

/// The sound to the synth.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputUpdate {
    pub on: bool,
    pub sending: ToSynth,
    /// From the PC's mixer to the synth.
    pub latency_ms: f64,
    /// What to begin with the next time.
    pub spare_ms: u64,
    pub dropouts: u64,
    /// The loudest samples since the last update, from 0 to 1, left and right.
    pub peaks: [f32; 2],
}

impl InputUpdate {
    fn of(view: InputView) -> Self {
        let sending = match view.state {
            None => ToSynth::Off,
            Some(capturer::State::Starting) => ToSynth::Starting,
            Some(capturer::State::Sending) => ToSynth::Sending,
            Some(capturer::State::Blocked(device)) => ToSynth::Blocked { device },
            Some(capturer::State::Missing(device)) => ToSynth::Missing { device },
            Some(capturer::State::Failed(reason)) => ToSynth::Failed { reason },
        };
        let latency_ms = if view.latency.is_zero() {
            0.0
        } else {
            // The packets that wait before it.
            tenths_of_ms(view.latency) + MARGIN as f64
        };
        Self {
            on: view.on,
            sending,
            latency_ms,
            spare_ms: view.spare.as_millis() as u64,
            dropouts: view.dropouts,
            peaks: view.peaks,
        }
    }
}

fn tenths_of_ms(time: Duration) -> f64 {
    (time.as_secs_f64() * 10_000.0).round() / 10.0
}

/// A recording that runs, or the last one.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingView {
    pub running: bool,
    pub seconds: f64,
    /// The names of its files.
    pub files: Vec<String>,
    /// How much of it is silent because it never arrived.
    pub missing_ms: u64,
    /// Why it ended, if nobody asked for it.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioUpdate {
    pub support: Support,
    pub on: bool,
    pub playback: Playback,
    pub latency_ms: f64,
    /// What to begin with the next time.
    pub spare_ms: u64,
    pub dropouts: u64,
    /// The loudest samples since the last update, from 0 to 1, left and right.
    pub peaks: [f32; 2],
    pub input: InputUpdate,
    pub recording: Option<RecordingView>,
}

impl AudioUpdate {
    fn of(view: View) -> Self {
        let support = if view.attached {
            Support::Ready
        } else if cfg!(windows) {
            Support::NeedsUsb
        } else {
            Support::Absent
        };
        let playback = match (view.failed, view.state) {
            (Some(reason), _) => Playback::Failed {
                device: None,
                reason,
            },
            (None, None) => Playback::Off,
            (None, Some(state)) => match state {
                State::Starting => Playback::Starting,
                State::Playing(device) => Playback::Playing { device },
                State::Missing(device) => Playback::Missing { device },
                State::NoDevice => Playback::NoDevice,
                State::Failed { device, reason } => Playback::Failed {
                    device: Some(device).filter(|device| !device.is_empty()),
                    reason,
                },
            },
        };
        Self {
            support,
            on: view.on,
            playback,
            latency_ms: tenths_of_ms(view.latency),
            spare_ms: view.spare.as_millis() as u64,
            dropouts: view.dropouts,
            peaks: view.peaks,
            input: InputUpdate::of(view.input),
            recording: view.recorded.map(RecordingView::of),
        }
    }
}

impl RecordingView {
    fn of(recorded: Recorded) -> Self {
        let progress = recorded.progress;
        Self {
            running: recorded.running,
            seconds: progress.length().as_secs_f64(),
            files: progress
                .files
                .iter()
                .filter_map(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .collect(),
            missing_ms: recorded.missing.as_millis() as u64,
            problem: progress.failed,
        }
    }
}

/// A sound device, as the frontend names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
}

impl From<DeviceInfo> for DeviceView {
    fn from(DeviceInfo { id, name }: DeviceInfo) -> Self {
        Self { id, name }
    }
}

impl From<DeviceView> for DeviceInfo {
    fn from(DeviceView { id, name }: DeviceView) -> Self {
        Self { id, name }
    }
}

/// The devices to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceList {
    /// Those that play, for TO PC.
    pub outputs: Vec<DeviceView>,
    /// Which one is Windows' default device now.
    pub default_id: Option<String>,
    /// Those that bring sound in, for TO SYNTH.
    pub inputs: Vec<InputDeviceView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDeviceView {
    #[serde(flatten)]
    pub device: DeviceView,
    /// The id of the output whose sound comes in here, as with a virtual
    /// cable. The synth must not play there then.
    pub other_end: Option<String>,
}

struct Shared {
    sound: Mutex<Sound>,
    /// Whether the synth is the emulator, which gets emulated devices.
    emulated: AtomicBool,
    publish: Box<dyn Fn(&AudioUpdate) + Send + Sync>,
}

impl Shared {
    fn sound(&self) -> MutexGuard<'_, Sound> {
        self.sound.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The sound, and the thread that looks after it.
pub struct Audio {
    shared: Arc<Shared>,
    level: Level,
    input_level: Level,
}

impl Audio {
    /// `publish` gets every change, and the meters while there is sound.
    pub fn new(publish: impl Fn(&AudioUpdate) + Send + Sync + 'static) -> Self {
        let sound = Sound::default();
        let (level, input_level) = (sound.level(), sound.input_level());
        let shared = Arc::new(Shared {
            sound: Mutex::new(sound),
            emulated: AtomicBool::new(false),
            publish: Box::new(publish),
        });
        let looked_after = Arc::downgrade(&shared);
        std::thread::spawn(move || {
            let mut last = None;
            while let Some(shared) = looked_after.upgrade() {
                let update = AudioUpdate::of(shared.sound().view());
                if is_news(last.as_ref(), &update) {
                    (shared.publish)(&update);
                    last = Some(update);
                }
                drop(shared);
                std::thread::sleep(LOOK_EVERY);
            }
        });
        Self {
            shared,
            level,
            input_level,
        }
    }

    /// The SH-201 behind `synth` is connected.
    pub fn attach(&self, synth: Synth, emulated: bool) {
        self.shared.emulated.store(emulated, Ordering::Relaxed);
        self.shared.sound().attach(synth);
    }

    /// The synth is gone or about to be. Once this returns, the sound uses
    /// it no more.
    pub fn detach(&self) {
        self.shared.sound().detach();
    }

    pub fn update(&self) -> AudioUpdate {
        AudioUpdate::of(self.shared.sound().view())
    }

    /// The devices that the sound can play on, and those that bring it in.
    pub fn devices(&self) -> Result<DeviceList, String> {
        let (outputs, default_id, inputs) = if self.shared.emulated.load(Ordering::Relaxed) {
            let devices = EmulatedDevices::devices();
            let default_id = devices.first().map(|device| device.id.clone());
            (devices, default_id, EmulatedDevices::sources())
        } else {
            system_devices().map_err(|error| error.to_string())?
        };
        Ok(DeviceList {
            inputs: inputs
                .into_iter()
                .map(|input| InputDeviceView {
                    other_end: other_end(&input, &outputs).map(|end| end.id.clone()),
                    device: input.into(),
                })
                .collect(),
            outputs: outputs.into_iter().map(DeviceView::from).collect(),
            default_id,
        })
    }

    /// Turns the sound to the PC on or off, on `device`, or on Windows'
    /// default device without one.
    pub fn set_output(&self, on: bool, device: Option<DeviceView>, spare_ms: u64) {
        let choice = device.map_or(Choice::Default, |device| Choice::Device(device.into()));
        let spare = Duration::from_millis(spare_ms.min(MOST_SPARE_MS));
        self.shared.sound().set_output(Output { on, choice, spare });
    }

    /// Turns the sound to the synth on or off: what `device` brings in, or
    /// without one everything except the editor.
    pub fn set_input(&self, on: bool, device: Option<DeviceView>, spare_ms: u64) {
        let origin = device.map_or(Origin::Everything, |device| Origin::Device(device.into()));
        let spare = Duration::from_millis(spare_ms.min(MOST_SPARE_MS));
        self.shared.sound().set_input(Input { on, origin, spare });
    }

    /// The volume on the PC, in dB. It never waits, as a knob calls it.
    pub fn set_level(&self, db: f32) {
        self.level.set(factor(db));
    }

    /// The volume to the synth, in dB. It never waits either.
    pub fn set_input_level(&self, db: f32) {
        self.input_level.set(factor(db));
    }

    /// Records the synth to `name`.wav in `folder`.
    pub fn record(&self, folder: &Path, name: &str) -> Result<(), String> {
        if !is_plain_name(name) {
            return Err(format!("{name:?} is not a plain file name"));
        }
        self.shared.sound().record(folder, name)
    }

    pub fn stop_recording(&self) {
        self.shared.sound().stop_recording();
    }
}

fn factor(db: f32) -> f32 {
    if db > SILENT_DB {
        10f32.powf(db.min(0.0) / 20.0)
    } else {
        0.0
    }
}

/// Whether the frontend has to hear of an update. The same peaks again are
/// news too, as with a steady tone: without them the meter falls.
fn is_news(last: Option<&AudioUpdate>, update: &AudioUpdate) -> bool {
    update.peaks != [0.0; 2] || update.input.peaks != [0.0; 2] || last != Some(update)
}

/// The outputs, the id of the default one, and the inputs.
type SystemDevices = (Vec<DeviceInfo>, Option<String>, Vec<DeviceInfo>);

#[cfg(windows)]
fn system_devices() -> Result<SystemDevices, DeviceError> {
    let lists = audio_bridge::windows::list_devices()?;
    Ok((lists.sinks, lists.default_id, lists.sources))
}

#[cfg(not(windows))]
fn system_devices() -> Result<SystemDevices, DeviceError> {
    Ok((Vec::new(), None, Vec::new()))
}

/// The emulator's test tone, on emulated devices.
pub fn emulated_synth() -> Synth {
    Synth {
        stream: Box::new(|on_packet| {
            Running::start(MARGIN, || Ok(EmulatedSound::in_real_time(0)), on_packet)
        }),
        player: Box::new(|setup, reader| Player::start(setup, reader, || Ok(EmulatedDevices))),
        capturer: Box::new(|setup| Capturer::start(setup, || Ok(EmulatedDevices))),
    }
}

/// The sound of the open SH-201, on Windows' devices.
#[cfg(windows)]
pub fn usb_synth(device: Arc<usb_audio::Device>) -> Synth {
    use audio_bridge::windows::WindowsDevices;
    use usb_audio::SynthSound;

    Synth {
        stream: Box::new(move |on_packet| {
            let device = Arc::clone(&device);
            Running::start(MARGIN, move || SynthSound::open(&device), on_packet)
        }),
        player: Box::new(|setup, reader| Player::start(setup, reader, WindowsDevices::new)),
        capturer: Box::new(|setup| Capturer::start(setup, WindowsDevices::new)),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};

    use super::*;

    fn audio() -> (Audio, Receiver<AudioUpdate>) {
        let (sender, updates) = mpsc::channel();
        let audio = Audio::new(move |update| {
            let _ignored = sender.send(update.clone());
        });
        (audio, updates)
    }

    fn wait_for(updates: &Receiver<AudioUpdate>, done: impl Fn(&AudioUpdate) -> bool) {
        loop {
            let update = updates.recv_timeout(Duration::from_secs(5)).unwrap();
            if done(&update) {
                return;
            }
        }
    }

    #[test]
    fn it_publishes_the_meters_while_there_is_sound_and_then_nothing() {
        let (audio, updates) = audio();
        wait_for(&updates, |update| update.support != Support::Ready);
        audio.attach(emulated_synth(), true);
        let devices = audio.devices().unwrap().outputs;
        audio.set_output(true, Some(devices[1].clone()), 5);
        let playback = Playback::Playing {
            device: devices[1].name.clone(),
        };
        wait_for(&updates, |update| {
            update.playback == playback && update.peaks[0] > 0.09 && update.latency_ms > 0.0
        });
        audio.set_output(false, None, 5);
        wait_for(&updates, |update| {
            update.playback == Playback::Off && update.peaks == [0.0; 2]
        });
        std::thread::sleep(3 * LOOK_EVERY);
        let _late = updates.try_iter().count();
        std::thread::sleep(5 * LOOK_EVERY);
        assert_eq!(updates.try_iter().count(), 0, "nothing changes any more");
    }

    #[test]
    fn the_pcs_sound_goes_to_the_synth_but_not_from_where_it_plays() {
        let (audio, updates) = audio();
        audio.attach(emulated_synth(), true);
        let list = audio.devices().unwrap();
        assert_eq!(list.default_id.as_ref(), Some(&list.outputs[0].id));
        assert_eq!(list.inputs[0].other_end, None);
        let (cable, end) = (list.inputs[1].clone(), list.outputs[2].clone());
        assert_eq!(cable.other_end.as_ref(), Some(&end.id));
        audio.set_input(true, Some(cable.device), 5);
        wait_for(&updates, |update| {
            let input = &update.input;
            input.sending == ToSynth::Sending
                && (input.peaks[0] - 0.2).abs() < 0.01
                && input.latency_ms > MARGIN as f64
                && update.playback == Playback::Off
        });
        let blocked = ToSynth::Blocked {
            device: end.name.clone(),
        };
        audio.set_output(true, Some(end), 5);
        wait_for(&updates, |update| update.input.sending == blocked);
        audio.set_input(true, None, 5);
        wait_for(&updates, |update| update.input.sending == ToSynth::Sending);
        audio.set_input(false, None, 5);
        wait_for(&updates, |update| update.input.sending == ToSynth::Off);
    }

    #[test]
    fn a_steady_tone_keeps_the_meter_up() {
        let silent = AudioUpdate::of(Sound::default().view());
        assert!(is_news(None, &silent));
        assert!(!is_news(Some(&silent), &silent));
        let steady = AudioUpdate {
            peaks: [0.1, 0.1],
            ..silent.clone()
        };
        assert!(is_news(Some(&steady), &steady));
        assert!(is_news(Some(&steady), &silent));
    }

    #[test]
    fn a_recording_needs_a_plain_name() {
        let (audio, _updates) = audio();
        audio.attach(emulated_synth(), true);
        let folder = std::env::temp_dir().join(format!("sh201-audio-{}", std::process::id()));
        for name in ["", "../out", "a/b", r"C:\x"] {
            assert!(audio.record(&folder, name).is_err(), "{name:?}");
        }
        assert!(!folder.exists());
        audio.record(&folder, "SH-201 2026-12-31 18-05-02").unwrap();
        audio.stop_recording();
        let recording = audio.update().recording.unwrap();
        assert_eq!(recording.files, ["SH-201 2026-12-31 18-05-02.wav"]);
        assert_eq!((recording.running, recording.problem), (false, None));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_frontend_gets_the_names_it_expects() {
        let update = AudioUpdate {
            support: Support::NeedsUsb,
            on: true,
            playback: Playback::Failed {
                device: None,
                reason: "why".to_string(),
            },
            latency_ms: 10.5,
            spare_ms: 3,
            dropouts: 0,
            peaks: [0.0, 1.0],
            input: InputUpdate {
                on: true,
                sending: ToSynth::Blocked {
                    device: "a".to_string(),
                },
                latency_ms: 9.5,
                spare_ms: 4,
                dropouts: 1,
                peaks: [0.5, 0.0],
            },
            recording: Some(RecordingView {
                running: false,
                seconds: 1.5,
                files: vec!["a.wav".to_string()],
                missing_ms: 2,
                problem: None,
            }),
        };
        assert_eq!(
            serde_json::to_value(update).unwrap(),
            serde_json::json!({
                "support": "needsUsb",
                "on": true,
                "playback": { "state": "failed", "device": null, "reason": "why" },
                "latencyMs": 10.5,
                "spareMs": 3,
                "dropouts": 0,
                "peaks": [0.0, 1.0],
                "input": {
                    "on": true,
                    "sending": { "state": "blocked", "device": "a" },
                    "latencyMs": 9.5,
                    "spareMs": 4,
                    "dropouts": 1,
                    "peaks": [0.5, 0.0],
                },
                "recording": {
                    "running": false,
                    "seconds": 1.5,
                    "files": ["a.wav"],
                    "missingMs": 2,
                    "problem": null,
                },
            })
        );
    }
}
