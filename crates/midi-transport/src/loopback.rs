//! An in-process transport connected to a software device, such as the
//! SH-201 emulator. It runs on a logical clock, so tests are fast and give
//! the same result every time.

use std::collections::VecDeque;
use std::time::Duration;

use crate::{MidiTransport, TransportError};

/// A device the loopback talks to. It gets every message with the logical
/// time it arrives and returns its replies, each with the pause before it.
pub trait Device {
    fn receive(&mut self, at: Duration, message: &[u8]) -> Vec<(Duration, Vec<u8>)>;
}

impl<F> Device for F
where
    F: FnMut(Duration, &[u8]) -> Vec<(Duration, Vec<u8>)>,
{
    fn receive(&mut self, at: Duration, message: &[u8]) -> Vec<(Duration, Vec<u8>)> {
        self(at, message)
    }
}

/// An in-process transport connected to a [`Device`].
pub struct Loopback<D> {
    device: D,
    now: Duration,
    pending: VecDeque<(Duration, Vec<u8>)>,
}

impl<D: Device> Loopback<D> {
    pub fn new(device: D) -> Self {
        Self {
            device,
            now: Duration::ZERO,
            pending: VecDeque::new(),
        }
    }

    /// Logical time since the loopback was created.
    pub fn now(&self) -> Duration {
        self.now
    }

    /// Lets logical time pass, for example to space messages out.
    pub fn wait(&mut self, time: Duration) {
        self.now += time;
    }

    /// The connected device.
    pub fn device(&self) -> &D {
        &self.device
    }
}

impl<D: Device> MidiTransport for Loopback<D> {
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError> {
        // The device sends one message at a time, so new replies follow the
        // replies that are still pending.
        let mut at = self
            .pending
            .back()
            .map_or(self.now, |(time, _)| (*time).max(self.now));
        for (delay, bytes) in self.device.receive(self.now, message) {
            at += delay;
            self.pending.push_back((at, bytes));
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
        let deadline = self.now + timeout;
        if self.pending.front().is_some_and(|(at, _)| *at <= deadline)
            && let Some((at, bytes)) = self.pending.pop_front()
        {
            self.now = self.now.max(at);
            return Ok(Some(bytes));
        }
        self.now = deadline;
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// Echoes every message back 20 ms later and remembers when it arrived.
    #[derive(Default)]
    struct Echo {
        arrivals: Vec<Duration>,
    }

    impl Device for Echo {
        fn receive(&mut self, at: Duration, message: &[u8]) -> Vec<(Duration, Vec<u8>)> {
            self.arrivals.push(at);
            vec![(20 * MS, message.to_vec())]
        }
    }

    #[test]
    fn delivers_a_reply_after_its_delay() {
        let mut loopback = Loopback::new(Echo::default());
        loopback.send(&[0xFE]).unwrap();
        assert_eq!(loopback.receive(10 * MS).unwrap(), None);
        assert_eq!(loopback.now(), 10 * MS);
        assert_eq!(loopback.receive(15 * MS).unwrap(), Some(vec![0xFE]));
        assert_eq!(loopback.now(), 20 * MS);
    }

    #[test]
    fn gives_the_device_the_current_time() {
        let mut loopback = Loopback::new(Echo::default());
        loopback.wait(50 * MS);
        loopback.send(&[0xFE]).unwrap();
        assert_eq!(loopback.device().arrivals, vec![50 * MS]);
    }

    #[test]
    fn replies_queue_up_behind_earlier_replies() {
        let mut loopback = Loopback::new(Echo::default());
        loopback.send(&[0x01]).unwrap();
        loopback.send(&[0x02]).unwrap();
        assert_eq!(loopback.receive(100 * MS).unwrap(), Some(vec![0x01]));
        assert_eq!(loopback.receive(100 * MS).unwrap(), Some(vec![0x02]));
        assert_eq!(loopback.now(), 40 * MS);
    }

    #[test]
    fn closures_can_act_as_devices() {
        let mut loopback = Loopback::new(|_at: Duration, message: &[u8]| {
            vec![(Duration::ZERO, message.iter().rev().copied().collect())]
        });
        loopback.send(&[1, 2, 3]).unwrap();
        assert_eq!(
            loopback.receive(Duration::ZERO).unwrap(),
            Some(vec![3, 2, 1])
        );
    }
}
