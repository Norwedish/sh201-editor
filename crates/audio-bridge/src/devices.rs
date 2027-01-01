//! The PC's sound devices, behind traits so that tests need none.

use std::fmt;
use std::time::Duration;

use crate::Frame;
use crate::capturer::Origin;

/// A device that is plugged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Stays the same as long as the device keeps its place.
    pub id: String,
    /// As Windows shows it, such as "Speakers (…)".
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    /// The device was unplugged or switched off, or its settings changed. It
    /// has to be opened again, if it is still there.
    Gone,
    /// Any other failure, with a description.
    Other(String),
}

impl fmt::Display for DeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => write!(f, "the sound device is gone"),
            Self::Other(reason) => write!(f, "{reason}"),
        }
    }
}

impl std::error::Error for DeviceError {}

/// The devices that play.
pub trait Devices {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError>;

    /// The id of the device Windows plays on, if there is any.
    fn default_id(&self) -> Result<Option<String>, DeviceError>;

    /// Whether devices or the default changed since this was last asked. It
    /// must not take long, as a stream asks it all the time.
    fn changed(&self) -> bool;
}

/// Devices to play on.
pub trait Sinks: Devices {
    type Sink: Sink;

    fn open(&self, id: &str) -> Result<Self::Sink, DeviceError>;
}

/// Devices to take the sound of that they play.
pub trait Sources: Devices {
    type Source: Source;

    fn open_source(&self, origin: &Origin) -> Result<Self::Source, DeviceError>;
}

/// What the PC plays, as it plays it.
pub trait Source {
    /// Frames per second.
    fn rate(&self) -> u32;

    /// How long a frame waits before it is given, on average.
    fn latency(&self) -> Duration;

    /// Waits for sound and gives it to `take`. When nothing plays there may
    /// be none: then it returns after a moment.
    fn next(&mut self, take: &mut dyn FnMut(&[Frame])) -> Result<(), DeviceError>;
}

/// An open device that plays.
pub trait Sink {
    /// Frames per second.
    fn rate(&self) -> u32;

    /// How long a frame waits in the device's buffer, on average.
    fn latency(&self) -> Duration;

    /// Waits until the device wants sound, and has `fill` make it.
    fn next(&mut self, fill: &mut dyn FnMut(&mut [Frame])) -> Result<(), DeviceError>;
}
