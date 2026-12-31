//! Simulated sound devices.

use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use audio_bridge::Frame;
use audio_bridge::devices::{DeviceError, DeviceInfo, Sink, Sinks};

const PERIOD: usize = 240;

/// The PC's devices: what is plugged in, and what each one played.
#[derive(Default)]
pub struct World {
    pub devices: Vec<DeviceInfo>,
    pub default: Option<String>,
    pub changed: bool,
    pub refuses: bool,
    pub played: Vec<(String, Frame)>,
}

#[derive(Clone, Default)]
pub struct Pc(Arc<Mutex<World>>);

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
        self.0.lock().expect("no thread failed")
    }

    pub fn change(&self, change: impl FnOnce(&mut World)) {
        let mut world = self.world();
        change(&mut world);
        world.changed = true;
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
