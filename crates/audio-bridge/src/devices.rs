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

/// The device among `sinks` whose sound comes out at `source`, because both
/// are the ends of one virtual cable. Their names tell: "CABLE Input" and
/// "CABLE Output", or the same name twice. What a mixer does with its sound
/// cannot be told.
pub fn other_end<'a>(source: &DeviceInfo, sinks: &'a [DeviceInfo]) -> Option<&'a DeviceInfo> {
    let cable = |name: &str| {
        let name = name.to_lowercase();
        name.contains("cable")
            .then(|| name.replace(" input", "").replace(" output", ""))
    };
    let source = cable(&source.name)?;
    sinks
        .iter()
        .find(|sink| cable(&sink.name).is_some_and(|sink| sink == source))
}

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

/// Devices that bring sound in: a microphone, a line input, or what comes out
/// of a virtual cable or mixer.
pub trait Sources: Devices {
    type Source: Source;

    fn list_sources(&self) -> Result<Vec<DeviceInfo>, DeviceError>;

    fn open_source(&self, origin: &Origin) -> Result<Self::Source, DeviceError>;
}

/// The sound of an input, or everything that the PC plays.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ends_of_a_cable_are_known_by_their_names() {
        let device = |name: &str| DeviceInfo {
            id: name.to_string(),
            name: name.to_string(),
        };
        let sinks = [
            "Speakers (Sound Card)",
            "CABLE Input (VB-Audio Virtual Cable)",
            "CABLE-A Input (VB-Audio Cable A)",
            "Line 1 (Virtual Audio Cable)",
            "Voicemeeter Input (VB-Audio Voicemeeter VAIO)",
        ]
        .map(device);
        // (source, the sink at its other end)
        let pairs = [
            ("CABLE Output (VB-Audio Virtual Cable)", Some(1)),
            ("CABLE-A Output (VB-Audio Cable A)", Some(2)),
            ("Line 1 (Virtual Audio Cable)", Some(3)),
            ("Line 2 (Virtual Audio Cable)", None),
            ("Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)", None),
            ("Voicemeeter Output (VB-Audio Voicemeeter VAIO)", None),
            ("Microphone (Sound Card)", None),
        ];
        for (source, end) in pairs {
            let found = other_end(&device(source), &sinks);
            assert_eq!(found, end.map(|index: usize| &sinks[index]), "{source}");
        }
    }
}
