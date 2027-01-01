//! Plays the synth's sound on a device of the PC, on a thread of its own. It
//! follows Windows' default device, or waits for the chosen one: the sound
//! never goes to a device that nobody chose.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use usb_audio::format::SAMPLE_RATE;

use crate::devices::{DeviceError, DeviceInfo, Sink, Sinks};
use crate::follow::{Converter, Counters, Follower, Settings};
use crate::ring::Reader;

/// The most sound that may wait besides what arrives at a time.
const MOST_SPARE: Duration = Duration::from_millis(50);
/// Without a device, how often it looks whether one came, or the player has
/// to stop.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// How long it waits before it tries a device again that failed.
const TRY_AGAIN: Duration = Duration::from_secs(1);

/// Where the sound should go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Windows' default device, also when that changes.
    Default,
    /// This one only.
    Device(DeviceInfo),
}

#[derive(Debug, Clone)]
pub struct Setup {
    pub choice: Choice,
    /// The moment from which the writer's times count.
    pub epoch: Instant,
    /// How much sound waits at first: the last size that was stable.
    pub spare: Duration,
}

/// What the player does now. The names are those of devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Starting,
    Playing(String),
    /// The chosen device is not there.
    Missing(String),
    /// Windows has no device that plays.
    NoDevice,
    /// The device is there, but does not work. It is tried again.
    Failed {
        device: String,
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    /// From the USB port up to and including the device's buffer. Zero while
    /// nothing plays.
    pub latency: Duration,
    /// What to start with the next time, on this device.
    pub spare: Duration,
    /// Since the player started, on all devices.
    pub counters: Counters,
}

/// The thread that plays. It stops when this is dropped.
pub struct Player {
    over: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    thread: Option<JoinHandle<Reader>>,
}

impl Player {
    /// Starts the thread. `open` makes the devices on it, because on Windows
    /// they belong to that thread.
    pub fn start<S: Sinks>(
        setup: Setup,
        reader: Reader,
        open: impl FnOnce() -> Result<S, DeviceError> + Send + 'static,
    ) -> std::io::Result<Self> {
        let over = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(Status {
            state: State::Starting,
            latency: Duration::ZERO,
            spare: setup.spare,
            counters: Counters::default(),
        }));
        let (stop, shown) = (Arc::clone(&over), Arc::clone(&status));
        let thread = thread::Builder::new()
            .name("sound to the PC".to_string())
            .spawn(move || {
                let mut playing = Playing {
                    spares: HashMap::new(),
                    earlier: Counters::default(),
                    setup,
                    over: stop,
                    status: shown,
                };
                match open() {
                    Ok(sinks) => playing.run(&sinks, reader),
                    Err(error) => {
                        playing.show(State::Failed {
                            device: String::new(),
                            reason: error.to_string(),
                        });
                        reader
                    }
                }
            })?;
        Ok(Self {
            over,
            status,
            thread: Some(thread),
        })
    }

    pub fn status(&self) -> Status {
        self.status
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Stops, and gives the sound back to play it elsewhere. `None` if the
    /// thread failed.
    pub fn stop(mut self) -> Option<Reader> {
        self.end()
    }

    fn end(&mut self) -> Option<Reader> {
        self.over.store(true, Ordering::Relaxed);
        self.thread.take()?.join().ok()
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.end();
    }
}

/// What the thread keeps from device to device.
struct Playing {
    setup: Setup,
    /// How much had to wait on each device so far, by its id.
    spares: HashMap<String, Duration>,
    /// What went wrong on the devices before this one.
    earlier: Counters,
    over: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
}

impl Playing {
    fn run<S: Sinks>(&mut self, sinks: &S, mut reader: Reader) -> Reader {
        while !self.stopped() {
            let device = match self.find(sinks) {
                Ok(device) => device,
                Err(state) => {
                    self.show(state);
                    self.wait(sinks, TRY_AGAIN);
                    continue;
                }
            };
            let (back, ended) = self.play(sinks, &device, reader);
            reader = back;
            if let Err(DeviceError::Other(reason)) = ended {
                self.show(State::Failed {
                    device: device.name,
                    reason,
                });
                self.wait(sinks, TRY_AGAIN);
            }
        }
        reader
    }

    /// The device to play on, or why there is none.
    fn find<S: Sinks>(&self, sinks: &S) -> Result<DeviceInfo, State> {
        let failed = |error: DeviceError| State::Failed {
            device: String::new(),
            reason: error.to_string(),
        };
        let (id, missing) = match &self.setup.choice {
            Choice::Default => (sinks.default_id().map_err(failed)?, State::NoDevice),
            Choice::Device(device) => {
                (Some(device.id.clone()), State::Missing(device.name.clone()))
            }
        };
        sinks
            .list()
            .map_err(failed)?
            .into_iter()
            .find(|device| Some(&device.id) == id.as_ref())
            .ok_or(missing)
    }

    /// Plays until it has to stop, the device fails, or another device became
    /// the default.
    fn play<S: Sinks>(
        &mut self,
        sinks: &S,
        device: &DeviceInfo,
        mut reader: Reader,
    ) -> (Reader, Result<(), DeviceError>) {
        let opened = sinks.open(&device.id).and_then(|sink| {
            Converter::new(SAMPLE_RATE, sink.rate())
                .map(|converter| (sink, converter))
                .map_err(|error| DeviceError::Other(error.to_string()))
        });
        let (mut sink, converter) = match opened {
            Ok(opened) => opened,
            Err(error) => return (reader, Err(error)),
        };
        // What waited until now is too old.
        reader.skip(reader.len());
        let settings = Settings {
            spare: self.spare(device),
            most: MOST_SPARE,
            pauses: false,
        };
        let mut follower = Follower::new(reader, converter, settings);
        self.show(State::Playing(device.name.clone()));
        let epoch = self.setup.epoch;
        let ended = loop {
            if self.stopped() || (sinks.changed() && !self.still_wanted(sinks, device)) {
                break Ok(());
            }
            let played = sink.next(&mut |frames| follower.fill(frames, epoch.elapsed()));
            if let Err(error) = played {
                break Err(error);
            }
            self.show_progress(&follower, sink.latency());
        };
        self.spares.insert(device.id.clone(), follower.spare());
        self.earlier = self.earlier.and(follower.counters());
        (follower.into_reader(), ended)
    }

    /// Whether the sound still belongs on this device.
    fn still_wanted<S: Sinks>(&self, sinks: &S, device: &DeviceInfo) -> bool {
        match self.setup.choice {
            Choice::Default => match sinks.default_id() {
                Ok(Some(id)) => id == device.id,
                // Then the device itself will tell when it is gone.
                Ok(None) | Err(_) => true,
            },
            Choice::Device(_) => true,
        }
    }

    fn spare(&self, device: &DeviceInfo) -> Duration {
        let known = self.spares.get(&device.id);
        known.copied().unwrap_or(self.setup.spare)
    }

    fn stopped(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }

    /// Waits until devices change, but no longer than `longest`.
    fn wait<S: Sinks>(&self, sinks: &S, longest: Duration) {
        let start = Instant::now();
        while !self.stopped() && !sinks.changed() && start.elapsed() < longest {
            thread::sleep(LOOK_EVERY);
        }
    }

    fn show(&self, state: State) {
        let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
        status.state = state;
        status.latency = Duration::ZERO;
        status.counters = self.earlier;
    }

    fn show_progress(&self, follower: &Follower, device: Duration) {
        // Not now if someone is reading it: the sound never waits.
        if let Ok(mut status) = self.status.try_lock() {
            status.latency = follower.latency() + device;
            status.spare = follower.spare();
            status.counters = self.earlier.and(follower.counters());
        }
    }
}
