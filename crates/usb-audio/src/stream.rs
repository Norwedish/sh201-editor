//! The sound both ways, one packet at a time: for every packet from the synth
//! one of the same length goes back, as Linux does it. So the synth's clock
//! sets the pace, and the stream needs no clock of its own.
//!
//! What goes wrong is put right here, for the editor and the driver alike:
//! - what is missing from the synth becomes silence of the same length;
//! - after a dropout to the synth, the stream starts again with its margin,
//!   and what is too late is left out, so the latency does not grow.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::error::AudioError;
use crate::format::{FRAME_BYTES, MAX_PACKET, Pace};

/// Without a packet for this long, the stream has stopped.
const SILENT_LINE: Duration = Duration::from_millis(500);
/// The most packets in a row that become silence. Longer than these ten
/// seconds, such as after the PC slept, the stream ends instead.
const MOST_LOST: u64 = 10_000;
/// The most bad packets in a row. More of them mean that the synth is going
/// away: such packets can come much faster than one per millisecond.
const MOST_BAD: u32 = 100;

/// What came with one packet from the synth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Received {
    /// Whether the packet arrived well. If not, nothing was added.
    pub good: bool,
    /// How many later packets were already waiting: how many milliseconds
    /// late this one is read.
    pub waiting: usize,
    /// Whether the stream had run dry and was started again. Packets are then
    /// missing after the `waiting` ones.
    pub restarted: bool,
}

/// The two streams of an SH-201: a real one, or the emulator's.
pub trait SoundPipe {
    /// Waits for the next packet and adds its bytes to `sound`. `None` when
    /// nothing arrives within `timeout`.
    fn receive(
        &mut self,
        sound: &mut Vec<u8>,
        timeout: Duration,
    ) -> Result<Option<Received>, AudioError>;

    /// The packets that have not been sent yet, each one millisecond.
    fn waiting(&mut self) -> Result<usize, AudioError>;

    /// Hands over one packet of whole frames. `go_on` puts it right after the
    /// packets on their way, and fails when there are none; without it, it
    /// starts the stream anew.
    fn send(&mut self, packet: &[u8], go_on: bool) -> Result<(), AudioError>;

    /// How many packets to the synth ended badly so far.
    fn failed(&self) -> u64;

    /// The time since a moment that stays the same.
    fn now(&self) -> Duration;
}

/// What the stream did so far. A packet is one millisecond of sound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Packets from the synth, the bad ones included.
    pub packets: u64,
    /// Packets from the synth that arrived badly, and became silence.
    pub bad: u64,
    /// Packets from the synth that never arrived, and became silence.
    pub lost: u64,
    /// How often the stream from the synth was started again.
    pub restarts: u64,
    /// How often the synth got nothing for a moment.
    pub ran_dry: u64,
    /// Packets to the synth that ended badly.
    pub failed: u64,
}

/// The sound both ways over a [`SoundPipe`].
pub struct Stream<P> {
    pipe: P,
    margin: usize,
    counters: Counters,
    from_synth: Vec<u8>,
    to_synth: Vec<u8>,
    bad_in_a_row: u32,
    /// How long the silence for each missing packet is.
    pace: Pace,
    /// When a packet was last read as it arrived, and the packets since then.
    in_time: Option<(Duration, u64)>,
    /// After a restart, how many packets from before it are still to come.
    old: Option<usize>,
    /// Whether the stream to the synth runs.
    sending: bool,
}

impl<P: SoundPipe> Stream<P> {
    /// `margin` is how many packets of silence go to the synth ahead of the
    /// sound: how many milliseconds a dropout has to be away.
    pub fn new(pipe: P, margin: usize) -> Self {
        Self {
            pipe,
            margin,
            counters: Counters::default(),
            from_synth: Vec::with_capacity(MAX_PACKET),
            to_synth: Vec::with_capacity(MAX_PACKET),
            bad_in_a_row: 0,
            pace: Pace::default(),
            in_time: None,
            old: None,
            sending: false,
        }
    }

    pub fn pipe_mut(&mut self) -> &mut P {
        &mut self.pipe
    }

    pub fn counters(&self) -> Counters {
        Counters {
            failed: self.pipe.failed(),
            ..self.counters
        }
    }

    /// Waits for the next packet from the synth, and sends one back. `sound`
    /// gets the bytes from the synth and as many to fill for it, which are
    /// silent until then. It is called for missing packets too, so that no
    /// time is lost. After an error, the stream is over.
    pub fn step(&mut self, sound: &mut impl FnMut(&[u8], &mut [u8])) -> Result<(), AudioError> {
        self.from_synth.clear();
        let Some(packet) = self.pipe.receive(&mut self.from_synth, SILENT_LINE)? else {
            return Err(AudioError::Stalled);
        };
        let now = self.pipe.now();
        self.counters.packets += 1;
        if let Some((_, packets)) = &mut self.in_time {
            *packets += 1;
        }
        match self.old {
            Some(0) => {
                self.old = None;
                self.fill_gap(now, sound)?;
            }
            Some(old) => self.old = Some(old - 1),
            None => {}
        }
        if packet.restarted {
            self.counters.restarts += 1;
            self.old = Some(packet.waiting);
        }
        let caught_up = packet.waiting == 0 && self.old.is_none();
        if caught_up {
            self.in_time = Some((now, 0));
        }
        if packet.good {
            self.bad_in_a_row = 0;
        } else {
            self.counters.bad += 1;
            self.bad_in_a_row += 1;
            if self.bad_in_a_row > MOST_BAD {
                return Err(AudioError::Stalled);
            }
        }
        if self.from_synth.is_empty() {
            let frames = self.pace.next_frames();
            self.from_synth.resize(frames * FRAME_BYTES, 0);
        }
        self.to_synth.clear();
        self.to_synth.resize(self.from_synth.len(), 0);
        sound(&self.from_synth, &mut self.to_synth);
        self.send(caught_up)
    }

    /// Passes on silence for the packets that are missing before the one just
    /// received. It arrived in time, so the clock tells how many should have
    /// come since the last one that did. What goes to the synth meanwhile is
    /// left out, as its time has passed.
    fn fill_gap(
        &mut self,
        now: Duration,
        sound: &mut impl FnMut(&[u8], &mut [u8]),
    ) -> Result<(), AudioError> {
        let Some((then, packets)) = self.in_time else {
            return Ok(());
        };
        let due = (now.saturating_sub(then) + Duration::from_micros(500)).as_millis();
        let lost = u64::try_from(due)
            .unwrap_or(u64::MAX)
            .saturating_sub(packets);
        if lost > MOST_LOST {
            return Err(AudioError::Stalled);
        }
        let silence = [0; MAX_PACKET];
        let mut ignored = [0; MAX_PACKET];
        for _ in 0..lost {
            let length = self.pace.next_frames() * FRAME_BYTES;
            ignored.fill(0);
            sound(&silence[..length], &mut ignored[..length]);
        }
        self.counters.lost += lost;
        self.in_time = Some((then, packets + lost));
        Ok(())
    }

    /// Sends the packet for the synth. When the stream has run dry, it starts
    /// again only after everything that is late has been read. Until then
    /// the packets are left out, or they would add to the latency for good.
    fn send(&mut self, caught_up: bool) -> Result<(), AudioError> {
        if self.sending && self.pipe.waiting()? > 0 {
            match self.pipe.send(&self.to_synth, true) {
                Err(AudioError::Disconnected) => return Err(AudioError::Disconnected),
                // It ran dry between counting and sending.
                Err(_) => {}
                Ok(()) => return Ok(()),
            }
        }
        if self.sending {
            self.counters.ran_dry += 1;
            self.sending = false;
        }
        if !caught_up {
            return Ok(());
        }
        let silence = [0; MAX_PACKET];
        let mut pace = Pace::default();
        for packet in 0..self.margin {
            let length = pace.next_frames() * FRAME_BYTES;
            self.pipe.send(&silence[..length], packet > 0)?;
        }
        self.pipe.send(&self.to_synth, self.margin > 0)?;
        self.sending = true;
        Ok(())
    }
}

/// A [`Stream`] on a thread of its own. It stops when this is dropped.
pub struct Running {
    over: Arc<AtomicBool>,
    counters: Arc<Mutex<Counters>>,
    thread: Option<JoinHandle<Result<(), AudioError>>>,
}

impl Running {
    /// Starts the thread. `open` opens the pipe on it, because a thread's
    /// priority belongs to that thread. `sound` is as in [`Stream::step`],
    /// and must never wait: it has less than a millisecond.
    pub fn start<P: SoundPipe>(
        margin: usize,
        open: impl FnOnce() -> Result<P, AudioError> + Send + 'static,
        mut sound: impl FnMut(&[u8], &mut [u8]) + Send + 'static,
    ) -> std::io::Result<Self> {
        let over = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(Mutex::new(Counters::default()));
        let (stop, shown) = (Arc::clone(&over), Arc::clone(&counters));
        let thread = thread::Builder::new()
            .name("SH-201 sound".to_string())
            .spawn(move || {
                let mut stream = Stream::new(open()?, margin);
                let mut result = Ok(());
                while result.is_ok() && !stop.load(Ordering::Relaxed) {
                    result = stream.step(&mut sound);
                    // Not now if someone is reading them: this never waits.
                    if let Ok(mut shown) = shown.try_lock() {
                        *shown = stream.counters();
                    }
                }
                result
            })?;
        Ok(Self {
            over,
            counters,
            thread: Some(thread),
        })
    }

    /// False once it ended by itself; [`Running::stop`] then tells why.
    pub fn is_running(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }

    pub fn counters(&self) -> Counters {
        *self.counters.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stops the stream, or tells why it had ended already.
    pub fn stop(mut self) -> Result<(), AudioError> {
        self.end()
    }

    fn end(&mut self) -> Result<(), AudioError> {
        self.over.store(true, Ordering::Relaxed);
        match self.thread.take().map(JoinHandle::join) {
            Some(Ok(result)) => result,
            Some(Err(_)) => Err(AudioError::Stalled),
            None => Ok(()),
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.end();
    }
}
