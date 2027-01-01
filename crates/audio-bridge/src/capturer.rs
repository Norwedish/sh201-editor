//! Takes what the PC plays, on a thread of its own, for the synth. The
//! stream's thread takes it from the [`Inlet`], at the synth's pace.
//!
//! The synth's own sound must not go back to it. So nothing is taken from the
//! device that the synth plays on, also when that changes meanwhile.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use usb_audio::format::SAMPLE_RATE;

use crate::Frame;
use crate::devices::{DeviceError, DeviceInfo, Source, Sources};
use crate::follow::{Converter, Follower, Settings};
use crate::player::Choice;
use crate::ring::ring;

/// The most sound that may wait besides what arrives at a time.
const MOST_SPARE: Duration = Duration::from_millis(50);
/// The frames that can wait: over a third of a second.
const RING_FRAMES: usize = 1 << 14;
/// Without sound to take, how often it looks whether that changed.
const LOOK_EVERY: Duration = Duration::from_millis(20);
/// How long it waits before it tries a device again that failed.
const TRY_AGAIN: Duration = Duration::from_secs(1);
/// How much is left of the last frame after each next one, when the sound is
/// cut off: silent after some milliseconds, without a click.
const DECAY: f32 = 0.97;

/// What the synth gets to hear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Everything the PC plays, except this program's own sound.
    Everything,
    /// What this device plays.
    Device(DeviceInfo),
}

/// Whether sound of `origin` would hold the synth's own, which plays on
/// `synth_on`. `default` is the id of Windows' default device.
pub fn feeds_back(origin: &Origin, synth_on: Option<&Choice>, default: Option<&str>) -> bool {
    match (origin, synth_on) {
        (Origin::Everything, _) | (_, None) => false,
        (Origin::Device(from), Some(Choice::Default)) => Some(from.id.as_str()) == default,
        (Origin::Device(from), Some(Choice::Device(to))) => from.id == to.id,
    }
}

/// Where the synth plays on the PC, for the thread that has to avoid it.
#[derive(Default)]
pub struct SynthOn {
    choice: Mutex<Option<Choice>>,
    version: AtomicU64,
}

impl SynthOn {
    /// From now on, no sound of that device reaches the synth.
    pub fn set(&self, choice: Option<Choice>) {
        *lock(&self.choice) = choice;
        self.version.fetch_add(1, Ordering::Release);
    }
}

/// How the sound goes, for who shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flow {
    /// From the PC's mixer to the packet for the synth. Zero without sound.
    pub latency: Duration,
    /// What to start with the next time.
    pub spare: Duration,
    pub dropouts: u64,
}

/// Where the stream's thread gets the sound.
#[derive(Default)]
pub struct Inlet {
    /// Held elsewhere only to put another one in.
    follower: Mutex<Option<Follower>>,
    flow: Mutex<Flow>,
}

impl Inlet {
    fn put(&self, follower: Option<Follower>) {
        // The old one is dropped after the lock.
        let _old = std::mem::replace(&mut *lock(&self.follower), follower);
    }

    pub fn flow(&self) -> Flow {
        *lock(&self.flow)
    }
}

/// The stream's side of an [`Inlet`].
pub struct Outlet {
    inlet: Arc<Inlet>,
    last: Frame,
}

impl Outlet {
    pub fn new(inlet: Arc<Inlet>) -> Self {
        Self {
            inlet,
            last: [0.0; 2],
        }
    }

    /// Fills `out` with the next frames, or silence. It never waits.
    pub fn fill(&mut self, out: &mut [Frame], now: Duration) {
        let mut flow = None;
        match self.inlet.follower.try_lock().as_deref_mut() {
            Ok(Some(follower)) => {
                follower.fill(out, now);
                flow = Some(Flow {
                    latency: follower.latency(),
                    spare: follower.spare(),
                    dropouts: follower.counters().dropouts,
                });
            }
            _ => {
                for frame in &mut *out {
                    self.last = self.last.map(|sample| sample * DECAY);
                    *frame = self.last;
                }
            }
        }
        self.last = out.last().copied().unwrap_or(self.last);
        // Not now if someone is reading it.
        if let Some(flow) = flow
            && let Ok(mut shown) = self.inlet.flow.try_lock()
        {
            *shown = flow;
        }
    }
}

pub struct Setup {
    pub origin: Origin,
    /// The moment from which the times of [`Outlet::fill`] count.
    pub epoch: Instant,
    /// How much sound waits at first: the last size that was stable.
    pub spare: Duration,
    pub synth_on: Arc<SynthOn>,
    pub inlet: Arc<Inlet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Starting,
    /// Also while the PC plays nothing.
    Sending,
    /// The synth plays on this device, so its sound would come back.
    Blocked(String),
    /// The chosen device is not there.
    Missing(String),
    /// It does not work. It is tried again.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub state: State,
    /// How long a frame waits before it is given, on average.
    pub latency: Duration,
}

/// The thread that takes the sound. It stops when this is dropped.
pub struct Capturer {
    over: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    thread: Option<JoinHandle<()>>,
}

impl Capturer {
    /// Starts the thread. `open` makes the devices on it, because on Windows
    /// they belong to that thread.
    pub fn start<S: Sources>(
        setup: Setup,
        open: impl FnOnce() -> Result<S, DeviceError> + Send + 'static,
    ) -> std::io::Result<Self> {
        let over = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(Status {
            state: State::Starting,
            latency: Duration::ZERO,
        }));
        let capturing = Capturing {
            setup,
            over: Arc::clone(&over),
            status: Arc::clone(&status),
        };
        let thread = thread::Builder::new()
            .name("sound of the PC".to_string())
            .spawn(move || match open() {
                Ok(sources) => capturing.run(&sources),
                Err(error) => capturing.show(State::Failed(error.to_string())),
            })?;
        Ok(Self {
            over,
            status,
            thread: Some(thread),
        })
    }

    pub fn status(&self) -> Status {
        lock(&self.status).clone()
    }
}

impl Drop for Capturer {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Capturing {
    setup: Setup,
    over: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
}

impl Capturing {
    fn run<S: Sources>(&self, sources: &S) {
        while !self.stopped() {
            // Read first: a change after it is seen in the next round.
            let version = self.version();
            let state = match self.obstacle(sources) {
                Some(state) => state,
                None => match self.capture(sources, version) {
                    Ok(()) | Err(DeviceError::Gone) => continue,
                    Err(DeviceError::Other(reason)) => State::Failed(reason),
                },
            };
            self.show(state);
            self.wait(sources, version);
        }
    }

    /// Why there can be no sound now, if so.
    fn obstacle<S: Sources>(&self, sources: &S) -> Option<State> {
        let Origin::Device(device) = &self.setup.origin else {
            return None;
        };
        let failed = |error: DeviceError| State::Failed(error.to_string());
        let default = match sources.default_id() {
            Ok(default) => default,
            Err(error) => return Some(failed(error)),
        };
        let synth_on = lock(&self.setup.synth_on.choice).clone();
        if feeds_back(&self.setup.origin, synth_on.as_ref(), default.as_deref()) {
            return Some(State::Blocked(device.name.clone()));
        }
        match sources.list() {
            Ok(devices) if devices.iter().any(|there| there.id == device.id) => None,
            Ok(_) => Some(State::Missing(device.name.clone())),
            Err(error) => Some(failed(error)),
        }
    }

    /// Takes the sound until it has to stop, something changed that is in the
    /// way, or the device fails.
    fn capture<S: Sources>(&self, sources: &S, version: u64) -> Result<(), DeviceError> {
        let mut source = sources.open_source(&self.setup.origin)?;
        let converter = Converter::new(source.rate(), SAMPLE_RATE)
            .map_err(|error| DeviceError::Other(error.to_string()))?;
        let (mut writer, reader) = ring(RING_FRAMES);
        let inlet = &self.setup.inlet;
        // After a restart it goes on with what proved to be enough.
        let settings = Settings {
            spare: self.setup.spare.max(inlet.flow().spare),
            most: MOST_SPARE,
            pauses: true,
        };
        inlet.put(Some(Follower::new(reader, converter, settings)));
        *lock(&self.status) = Status {
            state: State::Sending,
            latency: source.latency(),
        };
        let result = loop {
            if self.stopped() || self.version() != version {
                break Ok(());
            }
            if sources.changed() && self.obstacle(sources).is_some() {
                break Ok(());
            }
            let taken = source.next(&mut |frames| {
                // What comes after a change may hold the synth's sound.
                if self.version() == version {
                    writer.write(frames.iter().copied(), self.setup.epoch.elapsed());
                }
            });
            if let Err(error) = taken {
                break Err(error);
            }
        };
        inlet.put(None);
        result
    }

    fn version(&self) -> u64 {
        self.setup.synth_on.version.load(Ordering::Acquire)
    }

    fn stopped(&self) -> bool {
        self.over.load(Ordering::Relaxed)
    }

    /// Waits until something changes, but no longer than [`TRY_AGAIN`].
    fn wait<S: Sources>(&self, sources: &S, version: u64) {
        let start = Instant::now();
        while !self.stopped()
            && self.version() == version
            && !sources.changed()
            && start.elapsed() < TRY_AGAIN
        {
            thread::sleep(LOOK_EVERY);
        }
    }

    fn show(&self, state: State) {
        *lock(&self.status) = Status {
            state,
            latency: Duration::ZERO,
        };
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str) -> DeviceInfo {
        DeviceInfo {
            id: id.to_string(),
            name: id.to_string(),
        }
    }

    #[test]
    fn only_the_device_that_the_synth_plays_on_is_refused() {
        let from = |id| Origin::Device(device(id));
        let on = |id| Some(Choice::Device(device(id)));
        let default = Some(Choice::Default);
        // (source, where the synth plays, Windows' default, refused)
        let pairs = [
            (from("a"), on("a"), Some("b"), true),
            (from("a"), on("b"), Some("a"), false),
            (from("a"), default.clone(), Some("a"), true),
            (from("a"), default.clone(), Some("b"), false),
            (from("a"), default.clone(), None, false),
            (from("a"), None, Some("a"), false),
            (Origin::Everything, on("a"), Some("a"), false),
            (Origin::Everything, default, Some("a"), false),
        ];
        for (origin, synth_on, default, refused) in pairs {
            let found = feeds_back(&origin, synth_on.as_ref(), default);
            assert_eq!(found, refused, "{origin:?} {synth_on:?} {default:?}");
        }
    }

    #[test]
    fn a_sound_that_is_cut_off_fades_without_a_click() {
        let mut outlet = Outlet::new(Arc::default());
        outlet.last = [0.5, -0.5];
        let mut out = [[9.0; 2]; 441];
        outlet.fill(&mut out, Duration::ZERO);
        assert!((out[0][0] - 0.5).abs() < 0.02);
        assert!(out.windows(2).all(|pair| pair[1][0] < pair[0][0]));
        assert!(out[440][0] < 1e-5);
    }
}
