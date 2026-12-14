//! A real-time transport to the SH-201 emulator, to try the app without
//! hardware. It answers after the emulator's delays, and it can pretend to be
//! unplugged, which the smoke test uses.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, TransportError};
use sh201_emulator::Emulator;

/// How long a wait for a reply sleeps at most before it looks at the unplug
/// flag again.
const UNPLUG_CHECK: Duration = Duration::from_millis(20);

/// A [`MidiTransport`] to a software SH-201.
pub struct EmulatorTransport {
    synth: Emulator,
    started: Instant,
    /// Replies with the time they are due.
    pending: VecDeque<(Instant, Vec<u8>)>,
    unplugged: Arc<AtomicBool>,
}

impl EmulatorTransport {
    /// An emulator with blank patches. Setting `unplugged` makes it act as if
    /// its cable was pulled.
    pub fn new(unplugged: Arc<AtomicBool>) -> Self {
        Self {
            synth: Emulator::new(),
            started: Instant::now(),
            pending: VecDeque::new(),
            unplugged,
        }
    }

    fn check_plugged_in(&self) -> Result<(), TransportError> {
        if self.unplugged.load(Ordering::Relaxed) {
            Err(TransportError::Disconnected)
        } else {
            Ok(())
        }
    }
}

impl MidiTransport for EmulatorTransport {
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError> {
        self.check_plugged_in()?;
        let now = Instant::now();
        // The synth sends one message at a time: new replies queue up behind
        // the ones still pending.
        let mut at = self.pending.back().map_or(now, |(due, _)| (*due).max(now));
        for reply in self.synth.receive(now - self.started, message) {
            at += reply.delay;
            self.pending.push_back((at, reply.bytes));
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
        let deadline = Instant::now() + timeout;
        loop {
            self.check_plugged_in()?;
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
            std::thread::sleep((wake - now).min(UNPLUG_CHECK));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY_REQUEST: [u8; 6] = [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7];

    #[test]
    fn answers_an_identity_request() {
        let mut transport = EmulatorTransport::new(Arc::default());
        transport.send(&IDENTITY_REQUEST).unwrap();
        let reply = transport
            .receive(Duration::from_millis(200))
            .unwrap()
            .unwrap();
        assert_eq!(&reply[..5], &[0xF0, 0x7E, 0x10, 0x06, 0x02]);
    }

    #[test]
    fn waits_for_the_reply_delay() {
        let mut transport = EmulatorTransport::new(Arc::default());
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
        let mut transport = EmulatorTransport::new(Arc::default());
        assert_eq!(transport.receive(Duration::from_millis(30)).unwrap(), None);
    }

    #[test]
    fn an_unplugged_emulator_is_disconnected() {
        let unplugged = Arc::new(AtomicBool::new(false));
        let mut transport = EmulatorTransport::new(Arc::clone(&unplugged));
        unplugged.store(true, Ordering::Relaxed);
        assert_eq!(
            transport.receive(Duration::from_millis(10)),
            Err(TransportError::Disconnected)
        );
        assert_eq!(
            transport.send(&IDENTITY_REQUEST),
            Err(TransportError::Disconnected)
        );
    }
}
