//! Simulated sound devices.

use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use audio_bridge::Frame;
use audio_bridge::capturer::Origin;
use audio_bridge::devices::{DeviceError, DeviceInfo, Devices, Sink, Sinks, Source, Sources};

const PERIOD: usize = 240;

/// The PC's devices: what is plugged in, and what each one played.
#[derive(Default)]
pub struct World {
    pub devices: Vec<DeviceInfo>,
    /// Those that bring sound in.
    pub sources: Vec<DeviceInfo>,
    pub default: Option<String>,
    /// How often anything changed.
    pub changes: u64,
    pub refuses: bool,
    pub played: Vec<(String, Frame)>,
    /// The input that a tone comes in at, if any.
    pub tone_at: Option<String>,
}

#[derive(Clone, Default)]
pub struct Pc {
    world: Arc<Mutex<World>>,
    /// The changes that this holder knows of.
    seen: Cell<u64>,
}

impl Pc {
    pub fn with(devices: &[&str], default: &str) -> Self {
        let pc = Self::default();
        pc.change(|world| {
            world.devices = devices.iter().map(|name| device(name)).collect();
            world.default = Some(id(default));
        });
        pc
    }

    pub fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().expect("no thread failed")
    }

    pub fn change(&self, change: impl FnOnce(&mut World)) {
        let mut world = self.world();
        change(&mut world);
        world.changes += 1;
    }

    /// Whether a device has played anything but silence since this is asked.
    pub fn hears(&self, name: &str) -> bool {
        self.world().played.clear();
        wait_until(|| {
            let world = self.world();
            let loud = |(on, frame): &(String, Frame)| *on == id(name) && frame[0].abs() > 0.05;
            world.played.iter().any(loud)
        })
    }
}

pub fn id(name: &str) -> String {
    format!("id of {name}")
}

pub fn device(name: &str) -> DeviceInfo {
    DeviceInfo {
        id: id(name),
        name: name.to_string(),
    }
}

pub struct FakeSink {
    pc: Pc,
    id: String,
}

impl Devices for Pc {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        Ok(self.world().devices.clone())
    }

    fn default_id(&self) -> Result<Option<String>, DeviceError> {
        Ok(self.world().default.clone())
    }

    fn changed(&self) -> bool {
        let changes = self.world().changes;
        self.seen.replace(changes) != changes
    }
}

impl Sinks for Pc {
    type Sink = FakeSink;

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

pub fn wait_until(mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(2));
    }
    false
}

/// The peak of the tone that comes in.
pub const TONE_PEAK: f32 = 0.25;

/// An input, or all that the PC plays: a tone, or nothing at all.
pub struct FakeSource {
    pc: Pc,
    origin: Origin,
    frame: usize,
    /// When the next sound comes. By the clock, as a sleep takes too long.
    due: Instant,
}

impl Sources for Pc {
    type Source = FakeSource;

    fn list_sources(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        Ok(self.world().sources.clone())
    }

    fn open_source(&self, origin: &Origin) -> Result<FakeSource, DeviceError> {
        if self.world().refuses {
            return Err(DeviceError::Other("in use".to_string()));
        }
        Ok(FakeSource {
            pc: self.clone(),
            origin: origin.clone(),
            frame: 0,
            due: Instant::now(),
        })
    }
}

impl Source for FakeSource {
    fn rate(&self) -> u32 {
        48_000
    }

    fn latency(&self) -> Duration {
        Duration::from_micros(2500)
    }

    fn next(&mut self, take: &mut dyn FnMut(&[Frame])) -> Result<(), DeviceError> {
        self.due += Duration::from_millis(5);
        thread::sleep(self.due.saturating_duration_since(Instant::now()));
        let plays = {
            let world = self.pc.world();
            match &self.origin {
                Origin::Everything => world.tone_at.is_some(),
                Origin::Device(from) => {
                    if !world.sources.contains(from) {
                        return Err(DeviceError::Gone);
                    }
                    world.tone_at.as_ref() == Some(&from.id)
                }
            }
        };
        if plays {
            let tone = |index: usize| {
                let turns = (self.frame + index) as f32 * 1000.0 / 48_000.0;
                [TONE_PEAK * (turns * std::f32::consts::TAU).sin(); 2]
            };
            let frames: Vec<Frame> = (0..PERIOD).map(tone).collect();
            self.frame = (self.frame + PERIOD) % 48_000;
            take(&frames);
        }
        Ok(())
    }
}
