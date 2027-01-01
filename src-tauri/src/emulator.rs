//! A software SH-201 in real time, to try the app without hardware. The
//! transport answers after the emulator's delays. The handle is shared, so
//! the smoke test and the integration tests can pull the cable, move a
//! control on the emulated panel, choose a patch, and look at what the
//! emulator received.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use audio_bridge::Frame;
use audio_bridge::capturer::Origin;
use audio_bridge::devices::{DeviceError, DeviceInfo, Devices, Sink, Sinks, Source, Sources};
use midi_transport::{MidiTransport, TransportError};
use sh201_core::audio_filter::AudioFilter;
use sh201_core::map::{PatchBlock, PatchSlot, SYSTEM_COMMON, UserPatch};
use sh201_core::params::Param;
use sh201_core::params::system::SystemCommon;
use sh201_core::patch::{Patch, PatchError};
use sh201_core::sysex::{Message, parse};
use sh201_emulator::Emulator;

/// How long a wait sleeps at most before it looks again for a pulled cable
/// or a message the synth sends on its own.
const POLL: Duration = Duration::from_millis(5);

/// A software SH-201, shared between its transport and whoever plays with
/// its panel.
#[derive(Clone, Default)]
pub struct EmulatorHandle(Arc<Mutex<Shared>>);

#[derive(Default)]
struct Shared {
    synth: Emulator,
    unplugged: bool,
    /// Whether the synth leaves requests for System Common unanswered, to
    /// try the editor without its system settings.
    silent_system: bool,
    /// What the synth sends on its own, such as a moved control.
    outgoing: VecDeque<Vec<u8>>,
    /// How many messages the synth has received.
    received: usize,
}

impl EmulatorHandle {
    /// A synth that answers faster than the hardware, for tests of long
    /// transfers such as a backup.
    #[cfg(test)]
    pub fn with_reply_gap(gap: Duration) -> Self {
        let timing = sh201_emulator::Timing {
            reply_gap: gap,
            ..sh201_emulator::Timing::default()
        };
        Self(Arc::new(Mutex::new(Shared {
            synth: Emulator::with_timing(timing),
            ..Shared::default()
        })))
    }

    /// A transport for a new connection, with the cable plugged in again.
    /// The synth keeps its patches, as a real one does.
    pub fn connect(&self) -> EmulatorTransport {
        self.with(|shared| {
            shared.unplugged = false;
            shared.outgoing.clear();
        });
        EmulatorTransport {
            handle: self.clone(),
            started: Instant::now(),
            pending: VecDeque::new(),
        }
    }

    /// Makes the synth act as if its cable was pulled.
    pub fn unplug(&self) {
        self.with(|shared| shared.unplugged = true);
    }

    /// Makes the synth leave requests for System Common unanswered, or
    /// answer them again.
    pub fn ignore_system_requests(&self, ignore: bool) {
        self.with(|shared| shared.silent_system = ignore);
    }

    /// Moves a control on the emulated panel. The synth sends the change as
    /// the SH-201 would.
    pub fn panel_change(
        &self,
        block: PatchBlock,
        param: &Param,
        value: u16,
    ) -> Result<(), PatchError> {
        self.with(|shared| {
            let message = shared.synth.panel_change(block, param, value)?;
            shared.outgoing.push_back(message);
            Ok(())
        })
    }

    /// Chooses a user patch on the emulated panel.
    pub fn choose_patch(&self, patch: UserPatch) {
        self.with(|shared| {
            let messages = shared.synth.choose_patch(patch);
            shared.outgoing.extend(messages);
        });
    }

    /// The value of a parameter in the synth's temporary patch.
    pub fn value(&self, block: PatchBlock, param: &Param) -> Option<u16> {
        self.with(|shared| shared.synth.patch(PatchSlot::Temporary).get(block, param))
    }

    /// Turns an AUDIO FILTER knob on the emulated panel. The synth sends its
    /// Control Change. Returns `false` for a value outside the range.
    pub fn audio_filter_change(&self, param: &Param, value: u16) -> bool {
        self.with(
            |shared| match shared.synth.audio_filter_change(param, value) {
                Some(message) => {
                    shared.outgoing.push_back(message);
                    true
                }
                None => false,
            },
        )
    }

    /// The synth's audio filter.
    pub fn audio_filter(&self) -> AudioFilter {
        self.with(|shared| *shared.synth.audio_filter())
    }

    /// Changes a system setting in the emulated synth's menus. The synth
    /// sends it as a DT1. Returns `false` for a value outside the range.
    pub fn system_change(&self, param: &Param, value: u16) -> bool {
        self.with(|shared| match shared.synth.system_change(param, value) {
            Some(message) => {
                shared.outgoing.push_back(message);
                true
            }
            None => false,
        })
    }

    /// The synth's system settings.
    pub fn system(&self) -> SystemCommon {
        self.with(|shared| shared.synth.system().clone())
    }

    /// Replaces a patch of the synth, to set up a test.
    pub fn set_patch(&self, slot: PatchSlot, patch: Patch) {
        self.with(|shared| shared.synth.set_patch(slot, patch));
    }

    /// A patch of the synth.
    pub fn patch(&self, slot: PatchSlot) -> Patch {
        self.with(|shared| shared.synth.patch(slot).clone())
    }

    /// How many messages the synth has received.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn received(&self) -> usize {
        self.with(|shared| shared.received)
    }

    fn with<T>(&self, work: impl FnOnce(&mut Shared) -> T) -> T {
        work(&mut lock(&self.0))
    }
}

/// A lock that survives a panic in another thread.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether a message is an RQ1 for System Common.
fn asks_for_system_common(message: &[u8]) -> bool {
    matches!(parse(message), Ok(Message::DataRequest(request)) if request.address() == SYSTEM_COMMON)
}

/// A [`MidiTransport`] to the software SH-201.
pub struct EmulatorTransport {
    handle: EmulatorHandle,
    started: Instant,
    /// Replies with the time they are due.
    pending: VecDeque<(Instant, Vec<u8>)>,
}

impl MidiTransport for EmulatorTransport {
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError> {
        let now = Instant::now();
        let replies = self.handle.with(|shared| {
            if shared.unplugged {
                return Err(TransportError::Disconnected);
            }
            shared.received += 1;
            if shared.silent_system && asks_for_system_common(message) {
                return Ok(Vec::new());
            }
            Ok(shared.synth.receive(now - self.started, message))
        })?;
        // The synth sends one message at a time: new replies queue up behind
        // the ones still pending.
        let mut at = self.pending.back().map_or(now, |(due, _)| (*due).max(now));
        for reply in replies {
            at += reply.delay;
            self.pending.push_back((at, reply.bytes));
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
        let deadline = Instant::now() + timeout;
        loop {
            let own = self.handle.with(|shared| {
                if shared.unplugged {
                    Err(TransportError::Disconnected)
                } else {
                    Ok(shared.outgoing.pop_front())
                }
            })?;
            if own.is_some() {
                return Ok(own);
            }
            let now = Instant::now();
            if self.pending.front().is_some_and(|(due, _)| *due <= now) {
                return Ok(self.pending.pop_front().map(|(_, bytes)| bytes));
            }
            if now >= deadline {
                return Ok(None);
            }
            let wake = self
                .pending
                .front()
                .map_or(deadline, |(due, _)| (*due).min(deadline));
            std::thread::sleep((wake - now).min(POLL));
        }
    }
}

/// Sound devices for the emulator, which play nothing, so that trying the
/// editor makes no noise.
pub struct EmulatedDevices;

impl EmulatedDevices {
    pub fn devices() -> Vec<DeviceInfo> {
        named(["Emulated speakers", "Emulated headphones", "Emulated cable"])
    }

    pub fn sources() -> Vec<DeviceInfo> {
        named(["Emulated microphone", "Emulated cable"])
    }
}

fn named<const N: usize>(names: [&str; N]) -> Vec<DeviceInfo> {
    names
        .map(|name| DeviceInfo {
            id: name.to_string(),
            name: name.to_string(),
        })
        .into()
}

impl Devices for EmulatedDevices {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        Ok(Self::devices())
    }

    fn default_id(&self) -> Result<Option<String>, DeviceError> {
        Ok(Self::devices().into_iter().next().map(|device| device.id))
    }

    fn changed(&self) -> bool {
        false
    }
}

impl Sinks for EmulatedDevices {
    type Sink = EmulatedSink;

    fn open(&self, _id: &str) -> Result<EmulatedSink, DeviceError> {
        Ok(EmulatedSink {
            next: Instant::now(),
        })
    }
}

/// Takes sound at the pace of a real device, and drops it.
pub struct EmulatedSink {
    next: Instant,
}

impl EmulatedSink {
    const RATE: u32 = 48_000;
    const PERIOD: Duration = Duration::from_millis(5);
    const FRAMES: usize = 240;
}

impl Sink for EmulatedSink {
    fn rate(&self) -> u32 {
        Self::RATE
    }

    fn latency(&self) -> Duration {
        Self::PERIOD
    }

    fn next(&mut self, fill: &mut dyn FnMut(&mut [Frame])) -> Result<(), DeviceError> {
        std::thread::sleep(self.next.saturating_duration_since(Instant::now()));
        self.next += Self::PERIOD;
        fill(&mut [[0.0; 2]; Self::FRAMES]);
        Ok(())
    }
}

impl Sources for EmulatedDevices {
    type Source = EmulatedSource;

    fn list_sources(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        Ok(Self::sources())
    }

    fn open_source(&self, _origin: &Origin) -> Result<EmulatedSource, DeviceError> {
        Ok(EmulatedSource {
            next: Instant::now(),
            frame: 0,
        })
    }
}

/// What the emulated PC plays and its inputs bring: a tone of 440 Hz with its peak at -14 dBFS.
pub struct EmulatedSource {
    next: Instant,
    frame: usize,
}

impl Source for EmulatedSource {
    fn rate(&self) -> u32 {
        EmulatedSink::RATE
    }

    fn latency(&self) -> Duration {
        EmulatedSink::PERIOD / 2
    }

    fn next(&mut self, take: &mut dyn FnMut(&[Frame])) -> Result<(), DeviceError> {
        std::thread::sleep(self.next.saturating_duration_since(Instant::now()));
        self.next += EmulatedSink::PERIOD;
        let rate = EmulatedSink::RATE as usize;
        let frames: [Frame; EmulatedSink::FRAMES] = std::array::from_fn(|index| {
            let turns = ((self.frame + index) * 440 % rate) as f32 / rate as f32;
            [0.2 * (turns * std::f32::consts::TAU).sin(); 2]
        });
        self.frame = (self.frame + EmulatedSink::FRAMES) % rate;
        take(&frames);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use sh201_core::map::Tone;
    use sh201_core::params::{find, tone};

    use super::*;

    const IDENTITY_REQUEST: [u8; 6] = [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7];
    const UPPER: PatchBlock = PatchBlock::Tone(Tone::Upper);

    #[test]
    fn answers_an_identity_request() {
        let handle = EmulatorHandle::default();
        let mut transport = handle.connect();
        transport.send(&IDENTITY_REQUEST).unwrap();
        let reply = transport
            .receive(Duration::from_millis(200))
            .unwrap()
            .unwrap();
        assert_eq!(&reply[..5], &[0xF0, 0x7E, 0x10, 0x06, 0x02]);
        assert_eq!(handle.received(), 1);
    }

    #[test]
    fn waits_for_the_reply_delay() {
        let mut transport = EmulatorHandle::default().connect();
        // A whole patch: 22 blocks, 20 ms apart.
        transport
            .send(&[
                0xF0, 0x41, 0x10, 0x00, 0x00, 0x16, 0x11, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x15,
                0x42, 0x09, 0xF7,
            ])
            .unwrap();
        let start = Instant::now();
        let mut blocks = 0;
        while transport
            .receive(Duration::from_millis(100))
            .unwrap()
            .is_some()
        {
            blocks += 1;
        }
        assert_eq!(blocks, 22);
        assert!(start.elapsed() >= Duration::from_millis(21 * 20));
    }

    #[test]
    fn returns_none_after_the_timeout() {
        let mut transport = EmulatorHandle::default().connect();
        assert_eq!(transport.receive(Duration::from_millis(30)).unwrap(), None);
    }

    #[test]
    fn an_unplugged_emulator_is_disconnected_until_the_next_connection() {
        let handle = EmulatorHandle::default();
        let mut transport = handle.connect();
        handle.unplug();
        assert_eq!(
            transport.receive(Duration::from_millis(10)),
            Err(TransportError::Disconnected)
        );
        assert_eq!(
            transport.send(&IDENTITY_REQUEST),
            Err(TransportError::Disconnected)
        );
        let mut again = handle.connect();
        assert_eq!(again.send(&IDENTITY_REQUEST), Ok(()));
    }

    #[test]
    fn a_moved_control_arrives_and_stays_in_the_synth() {
        let handle = EmulatorHandle::default();
        let mut transport = handle.connect();
        let resonance = find(tone::PARAMS, "filter_resonance").unwrap();
        handle.panel_change(UPPER, resonance, 100).unwrap();
        assert_eq!(
            transport.receive(Duration::from_millis(10)),
            Ok(Some(vec![0xB0, 71, 100]))
        );
        assert_eq!(handle.value(UPPER, resonance), Some(100));
    }

    #[test]
    fn a_chosen_patch_sends_its_messages() {
        let handle = EmulatorHandle::default();
        let mut transport = handle.connect();
        handle.choose_patch(UserPatch::new(2).unwrap());
        let mut messages = Vec::new();
        while let Some(message) = transport.receive(Duration::from_millis(10)).unwrap() {
            messages.push(message);
        }
        // Bank Select, the Program Change, and the patch number's DT1.
        assert_eq!(messages.get(2), Some(&vec![0xC0, 1]));
        assert_eq!(messages.len(), 4);
    }
}
