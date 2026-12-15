//! The device session: it checks that a transport leads to an SH-201, then
//! runs the connection in a thread until it ends. The thread sets the audio
//! filter, reads the temporary patch, sends the editor's parameter changes,
//! paced, and reports what the synth changes (Tasks 20 and 22).

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, TransportError};
use serde::Serialize;
use sh201_core::map::{
    PATCH_SPAN, PatchBlock, PatchSlot, SYSTEM_COMMON, SYSTEM_COMMON_SIZE, locate,
};
use sh201_core::params::Param;
use sh201_core::params::system::SystemCommon;
use sh201_core::patch::Patch;
use sh201_core::sysex::{
    DataRequest, DataSet, DeviceId, IdentityReply, Message, identity_request, parse,
};

use crate::params::{self, Block, Incoming, Mirror, ParamValue, Pending};

/// How long to wait for the identity reply.
const IDENTITY_TIMEOUT: Duration = Duration::from_secs(1);
/// Identity requests before giving up. Over USB the first packet after an
/// alternate-setting change can be lost (hardware session 2), so a second
/// request is worth it.
const IDENTITY_ATTEMPTS: usize = 2;
/// The longest the session thread waits for a message before it looks for
/// new parameter changes, so a knob reacts within this time.
const POLL: Duration = Duration::from_millis(10);
/// The shortest wait: some transports treat a zero timeout specially.
const MIN_WAIT: Duration = Duration::from_millis(1);

/// How a session paces its messages. The spec asks for SysEx timing that can
/// be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Time between two parameter writes. HW-UNVERIFIED: how fast the SH-201
    /// takes single-parameter DT1s. It sends its own blocks about 24 ms
    /// apart (hardware session 2), and took whole blocks 40 ms apart in the
    /// restores of part C.
    pub write_gap: Duration,
    /// How long to wait for the 22 blocks of the temporary patch.
    pub patch_timeout: Duration,
    /// How long to wait for System Common, a single block.
    pub system_timeout: Duration,
    /// How long to wait after the synth reports another patch before it is
    /// read, so that the messages of one patch change lead to one read.
    pub reread_delay: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            write_gap: Duration::from_millis(20),
            patch_timeout: Duration::from_secs(3),
            system_timeout: Duration::from_secs(1),
            reread_delay: Duration::from_millis(100),
        }
    }
}

/// What a session reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// The connection is up, or how it ended.
    Status(Status),
    /// The temporary patch was read: every value of the patch, and of the
    /// audio filter as the editor set it. The patch is read when the session
    /// starts, and again when another patch is chosen on the synth.
    Patch(Vec<ParamValue>),
    /// The temporary patch could not be read.
    PatchUnreadable,
    /// Parameters changed on the synth.
    Changed(Vec<ParamValue>),
}

/// What the UI shows about the connection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Status {
    #[default]
    Disconnected,
    /// The connection is open and waits for the identity reply.
    Connecting {
        /// The connection's label, such as "SH-201 (USB)".
        connection: String,
    },
    Connected {
        connection: String,
        device_id: u8,
        revision: [u8; 4],
    },
    Failed {
        problem: Problem,
        detail: String,
    },
}

/// Why connecting failed or the connection ended. The UI explains each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// The MIDI port is not there (any more).
    PortNotFound,
    /// No SH-201 is plugged in by USB.
    UsbNotFound,
    /// Windows: the SH-201 is plugged in but has no driver, so the WinUSB
    /// setup is needed (for this USB port).
    NeedsSetup,
    /// Windows: the SH-201 runs another driver, which the app leaves alone.
    OtherDriver,
    /// Another program has the device open.
    Busy,
    /// The port opened, but nothing answered the identity request.
    NoReply,
    /// Something answered, but it is not an SH-201.
    NotAnSh201,
    /// The device went away.
    Lost,
    Other,
}

/// Why a session could not start or ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    Transport(TransportError),
    UsbNotFound,
    UsbNeedsSetup,
    /// The SH-201 runs the driver with this service name.
    UsbOtherDriver(String),
    /// The SH-201 runs WinUSB, but Windows reports this problem code.
    UsbDeviceProblem(u32),
    NoReply,
    NotAnSh201,
}

impl SessionError {
    pub fn problem(&self) -> Problem {
        match self {
            Self::Transport(TransportError::PortNotFound(_)) => Problem::PortNotFound,
            Self::Transport(TransportError::Busy) => Problem::Busy,
            Self::Transport(TransportError::Disconnected) => Problem::Lost,
            Self::Transport(_) | Self::UsbDeviceProblem(_) => Problem::Other,
            Self::UsbNotFound => Problem::UsbNotFound,
            Self::UsbNeedsSetup => Problem::NeedsSetup,
            Self::UsbOtherDriver(_) => Problem::OtherDriver,
            Self::NoReply => Problem::NoReply,
            Self::NotAnSh201 => Problem::NotAnSh201,
        }
    }

    pub fn status(&self) -> Status {
        Status::Failed {
            problem: self.problem(),
            detail: self.to_string(),
        }
    }
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Transport(error) => write!(f, "{error}"),
            Self::UsbNotFound => write!(f, "no SH-201 was found on USB"),
            Self::UsbNeedsSetup => write!(f, "the SH-201 is plugged in, but has no driver"),
            Self::UsbOtherDriver(service) => {
                write!(f, "the SH-201 runs the driver {service:?}, not WinUSB")
            }
            Self::UsbDeviceProblem(code) => write!(
                f,
                "the SH-201 runs WinUSB, but Windows reports problem code {code}"
            ),
            Self::NoReply => write!(f, "nothing answered the identity request"),
            Self::NotAnSh201 => write!(f, "the device that answered is not an SH-201"),
        }
    }
}

impl std::error::Error for SessionError {}

impl From<TransportError> for SessionError {
    fn from(error: TransportError) -> Self {
        Self::Transport(error)
    }
}

/// Sends the identity request and waits for the reply, once more if none
/// comes. Other messages that arrive meanwhile are skipped.
pub fn identify(transport: &mut dyn MidiTransport) -> Result<IdentityReply, SessionError> {
    for _ in 0..IDENTITY_ATTEMPTS {
        transport.send(&identity_request(DeviceId::BROADCAST))?;
        let deadline = Instant::now() + IDENTITY_TIMEOUT;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            let Some(message) = transport.receive(remaining)? else {
                break;
            };
            if let Ok(Message::IdentityReply(reply)) = parse(&message) {
                return if reply.is_sh201() {
                    Ok(reply)
                } else {
                    Err(SessionError::NotAnSh201)
                };
            }
        }
    }
    Err(SessionError::NoReply)
}

/// A parameter change for the session thread, whose value fits the
/// parameter. The thread turns it into a message, because a Control Change
/// needs the synth's channel, which the thread knows.
struct Write {
    block: Block,
    param: &'static Param,
    value: u16,
}

/// A connected session: a thread that owns the transport, sends the
/// editor's parameter changes and reports what happens on the synth.
pub struct Session {
    /// Dropping it tells the thread to stop.
    writes: Option<Sender<Write>>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Identifies the device behind `transport`, reports it as connected,
    /// then runs the connection in a thread. `report` gets the connected
    /// status first, then the temporary patch, the changes made on the
    /// synth, and how the connection ended if it ends on its own.
    pub fn start(
        mut transport: Box<dyn MidiTransport + Send>,
        connection: String,
        timing: Timing,
        report: impl Fn(SessionEvent) + Send + 'static,
    ) -> Result<Self, SessionError> {
        let reply = identify(transport.as_mut())?;
        // Reported before the thread starts, so a connection lost right away
        // is reported after it, not before.
        report(SessionEvent::Status(Status::Connected {
            connection,
            device_id: reply.device.value(),
            revision: reply.revision,
        }));
        let (writes, queued) = mpsc::channel();
        let device = reply.device;
        let thread = std::thread::spawn(move || {
            Live::new(transport, device, timing).run(&queued, &report);
        });
        Ok(Self {
            writes: Some(writes),
            thread: Some(thread),
        })
    }

    /// Sends a parameter to the synth. Writes are paced, and a parameter
    /// that changes again before its turn sends only its newest value.
    /// Returns `false` if the value is outside the parameter's range, or the
    /// session has ended.
    pub fn set(&self, block: Block, param: &'static Param, value: u16) -> bool {
        if param.encode(value).is_none() {
            return false;
        }
        let write = Write {
            block,
            param,
            value,
        };
        self.writes
            .as_ref()
            .is_some_and(|writes| writes.send(write).is_ok())
    }

    /// Ends the session and closes the transport. Once this returns, nothing
    /// more is reported.
    pub fn stop(mut self) {
        self.shutdown();
    }

    /// Waits until the connection ends on its own.
    #[cfg(test)]
    fn join(mut self) {
        if let Some(thread) = self.thread.take() {
            let _ignored = thread.join();
        }
    }

    fn shutdown(&mut self) {
        // Dropping the sender tells the thread to stop.
        drop(self.writes.take());
        if let Some(thread) = self.thread.take() {
            let _ignored = thread.join();
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// How a read of the temporary patch ended.
enum Read {
    Patch(Patch),
    Unreadable,
    /// The session was stopped meanwhile.
    Stopped,
}

/// How collecting the replies to a request ended.
enum Collected<T> {
    /// Every reply came.
    All(T),
    /// Not every reply came in time.
    Incomplete,
    /// The session was stopped meanwhile.
    Stopped,
}

/// The session thread's state: the transport, and the editor's mirror of the
/// synth.
struct Live {
    transport: Box<dyn MidiTransport + Send>,
    device: DeviceId,
    timing: Timing,
    mirror: Mirror,
    pending: Pending,
    /// Messages that arrived while the patch was being read.
    held: VecDeque<Vec<u8>>,
    last_write: Option<Instant>,
    /// When to read the temporary patch again, after the synth reported
    /// another patch.
    reread_at: Option<Instant>,
}

impl Live {
    fn new(transport: Box<dyn MidiTransport + Send>, device: DeviceId, timing: Timing) -> Self {
        Self {
            transport,
            device,
            timing,
            mirror: Mirror::default(),
            pending: Pending::default(),
            held: VecDeque::new(),
            last_write: None,
            reread_at: None,
        }
    }

    fn run(mut self, writes: &Receiver<Write>, report: &impl Fn(SessionEvent)) {
        if let Err(error) = self.serve(writes, report) {
            report(SessionEvent::Status(
                SessionError::Transport(error).status(),
            ));
        }
    }

    /// Runs until the session is stopped, or the transport fails.
    fn serve(
        &mut self,
        writes: &Receiver<Write>,
        report: &impl Fn(SessionEvent),
    ) -> Result<(), TransportError> {
        // System Common first: it holds the channel for the audio filter's
        // Control Changes.
        if !self.read_system(writes)? {
            return Ok(());
        }
        self.set_audio_filter();
        if !self.read_patch(writes, report)? {
            return Ok(());
        }
        while self.take_writes(writes) {
            self.write_if_due()?;
            if self.reread_at.is_some_and(|at| Instant::now() >= at) {
                self.reread_at = None;
                if !self.read_patch(writes, report)? {
                    return Ok(());
                }
            }
            if let Some(message) = self.next_message()? {
                match params::incoming(&mut self.mirror, &message) {
                    Incoming::Changed(changes) => report(SessionEvent::Changed(changes)),
                    Incoming::PatchChanged => {
                        let at = Instant::now() + self.timing.reread_delay;
                        self.reread_at.get_or_insert(at);
                    }
                    Incoming::Other => {}
                }
            }
        }
        Ok(())
    }

    /// Queues the audio filter's values for a new connection. The editor
    /// cannot read them, so it sets them.
    fn set_audio_filter(&mut self) {
        for start in params::audio_filter_start() {
            if let Some(param) = params::lookup(start.block, start.param) {
                self.queue(Write {
                    block: start.block,
                    param,
                    value: start.value,
                });
            }
        }
    }

    /// Queues the editor's new parameter changes. Returns `false` once the
    /// session has been stopped.
    fn take_writes(&mut self, writes: &Receiver<Write>) -> bool {
        loop {
            match writes.try_recv() {
                Ok(write) => self.queue(write),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    fn queue(&mut self, write: Write) {
        let channel = self.mirror.channel();
        let Some(bytes) =
            params::message(self.device, channel, write.block, write.param, write.value)
        else {
            return;
        };
        // The mirror follows the editor's own changes. Until System Common
        // is read, it cannot hold a system setting.
        let _known = self.mirror.set(write.block, write.param, write.value);
        self.pending.push(write.block, write.param.id, bytes);
    }

    /// Sends the next queued write once the gap since the last one has
    /// passed.
    fn write_if_due(&mut self) -> Result<(), TransportError> {
        let now = Instant::now();
        if self
            .last_write
            .is_some_and(|at| now.duration_since(at) < self.timing.write_gap)
        {
            return Ok(());
        }
        if let Some(bytes) = self.pending.pop() {
            self.transport.send(&bytes)?;
            self.last_write = Some(now);
        }
        Ok(())
    }

    /// The next message from the synth: one held back during a patch read,
    /// or one that arrives within a short wait. The wait ends in time for
    /// the next write or patch read.
    fn next_message(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        if let Some(message) = self.held.pop_front() {
            return Ok(Some(message));
        }
        let now = Instant::now();
        let mut wait = POLL;
        if !self.pending.is_empty() {
            let next_write = self.last_write.map_or(now, |at| at + self.timing.write_gap);
            wait = wait.min(next_write.saturating_duration_since(now));
        }
        if let Some(at) = self.reread_at {
            wait = wait.min(at.saturating_duration_since(now));
        }
        self.transport.receive(wait.max(MIN_WAIT))
    }

    /// Reads the temporary patch and reports it. Returns `false` if the
    /// session was stopped meanwhile.
    fn read_patch(
        &mut self,
        writes: &Receiver<Write>,
        report: &impl Fn(SessionEvent),
    ) -> Result<bool, TransportError> {
        match self.read_temporary(writes)? {
            Read::Patch(patch) => {
                self.mirror.patch = patch;
                report(SessionEvent::Patch(self.mirror.values()));
            }
            Read::Unreadable => report(SessionEvent::PatchUnreadable),
            Read::Stopped => return Ok(false),
        }
        Ok(true)
    }

    /// Asks for the whole temporary patch with one RQ1 and collects its 22
    /// blocks.
    fn read_temporary(&mut self, writes: &Receiver<Write>) -> Result<Read, TransportError> {
        let Ok(request) = DataRequest::new(self.device, PatchSlot::Temporary.base(), PATCH_SPAN)
        else {
            return Ok(Read::Unreadable);
        };
        let count = PatchBlock::all().count();
        let timeout = self.timing.patch_timeout;
        Ok(
            match self.collect(
                writes,
                &request.to_bytes(),
                count,
                timeout,
                whole_temporary_block,
            )? {
                Collected::All(blocks) => {
                    Patch::from_messages(PatchSlot::Temporary, blocks.values())
                        .map_or(Read::Unreadable, Read::Patch)
                }
                Collected::Incomplete => Read::Unreadable,
                Collected::Stopped => Read::Stopped,
            },
        )
    }

    /// Reads System Common into the mirror, as the SH-201 sends it (hardware
    /// check of Task 22a). If it does not come, the system settings stay
    /// unknown. Returns `false` if the session was stopped meanwhile.
    fn read_system(&mut self, writes: &Receiver<Write>) -> Result<bool, TransportError> {
        let request = u32::try_from(SYSTEM_COMMON_SIZE)
            .ok()
            .and_then(|size| DataRequest::new(self.device, SYSTEM_COMMON, size).ok());
        let Some(request) = request else {
            return Ok(true);
        };
        let whole = |message: &[u8]| whole_system_common(message).map(|system| ((), system));
        let timeout = self.timing.system_timeout;
        match self.collect(writes, &request.to_bytes(), 1, timeout, whole)? {
            Collected::All(mut replies) => {
                self.mirror.system = replies.pop_first().map(|(_, system)| system);
            }
            Collected::Incomplete => {}
            Collected::Stopped => return Ok(false),
        }
        Ok(true)
    }

    /// Sends `request` and collects the replies that `accept` takes, until
    /// there are `count` of them or `timeout` has passed. Other messages that
    /// arrive meanwhile are held back for later.
    fn collect<K: Ord, V>(
        &mut self,
        writes: &Receiver<Write>,
        request: &[u8],
        count: usize,
        timeout: Duration,
        accept: impl Fn(&[u8]) -> Option<(K, V)>,
    ) -> Result<Collected<BTreeMap<K, V>>, TransportError> {
        self.transport.send(request)?;
        let mut replies = BTreeMap::new();
        let deadline = Instant::now() + timeout;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            if !self.take_writes(writes) {
                return Ok(Collected::Stopped);
            }
            let Some(message) = self.transport.receive(remaining.min(POLL).max(MIN_WAIT))? else {
                continue;
            };
            match accept(&message) {
                Some((key, value)) => {
                    replies.insert(key, value);
                    if replies.len() == count {
                        return Ok(Collected::All(replies));
                    }
                }
                None => self.held.push_back(message),
            }
        }
        Ok(Collected::Incomplete)
    }
}

/// The settings in a DT1 that holds the whole of System Common, as the synth
/// answers an RQ1.
fn whole_system_common(message: &[u8]) -> Option<SystemCommon> {
    let Ok(Message::DataSet(set)) = parse(message) else {
        return None;
    };
    SystemCommon::from_data_set(&set)
}

/// A DT1 that holds a whole block of the temporary patch, as the synth
/// answers an RQ1. A single-parameter DT1 from Transmit Edit Data is not.
fn whole_temporary_block(message: &[u8]) -> Option<(PatchBlock, DataSet)> {
    let Ok(Message::DataSet(set)) = parse(message) else {
        return None;
    };
    let location = locate(set.address())?;
    let whole = location.slot == PatchSlot::Temporary
        && location.offset == 0
        && set.data().len() == location.block.size();
    whole.then_some((location.block, set))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::emulator::EmulatorHandle;

    const REPLY: [u8; 15] = [
        0xF0, 0x7E, 0x10, 0x06, 0x02, 0x41, 0x16, 0x02, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0xF7,
    ];
    const OTHER_SYNTH: [u8; 15] = [
        0xF0, 0x7E, 0x10, 0x06, 0x02, 0x41, 0x2B, 0x02, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0xF7,
    ];

    /// A transport that answers each identity request with the next scripted
    /// reply. `None` means the reply is lost.
    struct Script {
        replies: VecDeque<Option<Vec<u8>>>,
        incoming: VecDeque<Result<Vec<u8>, TransportError>>,
        /// What arrives after each reply, such as a disconnect.
        after_reply: Vec<Result<Vec<u8>, TransportError>>,
        sent: usize,
    }

    impl Script {
        fn new(replies: impl IntoIterator<Item = Option<Vec<u8>>>) -> Self {
            Self {
                replies: replies.into_iter().collect(),
                incoming: VecDeque::new(),
                after_reply: Vec::new(),
                sent: 0,
            }
        }
    }

    impl MidiTransport for Script {
        fn send(&mut self, _message: &[u8]) -> Result<(), TransportError> {
            self.sent += 1;
            if let Some(Some(reply)) = self.replies.pop_front() {
                self.incoming.push_back(Ok(vec![0x90, 0x3C, 0x64]));
                self.incoming.push_back(Ok(reply));
                self.incoming.extend(self.after_reply.iter().cloned());
            }
            Ok(())
        }

        fn receive(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
            if self.incoming.is_empty() {
                // Keeps the watching thread from spinning.
                std::thread::sleep(Duration::from_millis(1));
            }
            self.incoming.pop_front().transpose()
        }
    }

    fn connected() -> SessionEvent {
        SessionEvent::Status(Status::Connected {
            connection: "Test".to_string(),
            device_id: 0x10,
            revision: [0x00, 0x03, 0x00, 0x00],
        })
    }

    type Reports = Arc<Mutex<Vec<SessionEvent>>>;

    /// Starts a session and returns the events it reports.
    fn start(transport: Script, timing: Timing) -> (Result<Session, SessionError>, Reports) {
        let reports = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&reports);
        let session = Session::start(
            Box::new(transport),
            "Test".to_string(),
            timing,
            move |event| {
                if let Ok(mut reports) = recorded.lock() {
                    reports.push(event);
                }
            },
        );
        (session, reports)
    }

    #[test]
    fn identifies_an_sh201() {
        let mut transport = Script::new([Some(REPLY.to_vec())]);
        let reply = identify(&mut transport).unwrap();
        assert_eq!(reply.revision, [0x00, 0x03, 0x00, 0x00]);
        assert_eq!(transport.sent, 1);
    }

    #[test]
    fn asks_again_when_the_first_reply_is_lost() {
        let mut transport = Script::new([None, Some(REPLY.to_vec())]);
        assert!(identify(&mut transport).is_ok());
        assert_eq!(transport.sent, 2);
    }

    #[test]
    fn gives_up_after_two_requests() {
        let mut transport = Script::new([None, None, Some(REPLY.to_vec())]);
        assert_eq!(identify(&mut transport), Err(SessionError::NoReply));
        assert_eq!(transport.sent, 2);
    }

    #[test]
    fn refuses_another_synth() {
        let mut transport = Script::new([Some(OTHER_SYNTH.to_vec())]);
        assert_eq!(identify(&mut transport), Err(SessionError::NotAnSh201));
    }

    #[test]
    fn transport_errors_pass_through() {
        let mut transport = Script::new([None]);
        transport
            .incoming
            .push_back(Err(TransportError::Disconnected));
        assert_eq!(
            identify(&mut transport),
            Err(SessionError::Transport(TransportError::Disconnected))
        );
    }

    #[test]
    fn a_connection_lost_at_once_is_reported_after_the_connection() {
        let mut transport = Script::new([Some(REPLY.to_vec())]);
        transport.after_reply = vec![Err(TransportError::Disconnected)];
        let (session, reports) = start(transport, Timing::default());
        session.unwrap().join();
        assert_eq!(
            *reports.lock().unwrap(),
            vec![
                connected(),
                SessionEvent::Status(Status::Failed {
                    problem: Problem::Lost,
                    detail: TransportError::Disconnected.to_string(),
                })
            ]
        );
    }

    #[test]
    fn stopping_a_session_reports_nothing_more() {
        let (session, reports) = start(Script::new([Some(REPLY.to_vec())]), Timing::default());
        session.unwrap().stop();
        assert_eq!(*reports.lock().unwrap(), vec![connected()]);
    }

    #[test]
    fn a_failed_identification_reports_nothing() {
        let (session, reports) = start(Script::new([None, None]), Timing::default());
        assert!(matches!(session, Err(SessionError::NoReply)));
        assert!(reports.lock().unwrap().is_empty());
    }

    #[test]
    fn a_patch_that_does_not_come_is_reported() {
        let timing = Timing {
            patch_timeout: Duration::from_millis(50),
            system_timeout: Duration::from_millis(50),
            ..Timing::default()
        };
        let (session, reports) = start(Script::new([Some(REPLY.to_vec())]), timing);
        let session = session.unwrap();
        until(|| reports.lock().unwrap().len() == 2);
        session.stop();
        assert_eq!(
            *reports.lock().unwrap(),
            vec![connected(), SessionEvent::PatchUnreadable]
        );
    }

    // Live editing against the emulator (Task 20).

    const UPPER: PatchBlock = PatchBlock::Tone(sh201_core::map::Tone::Upper);

    fn tone_param(id: &str) -> &'static Param {
        sh201_core::params::find(sh201_core::params::tone::PARAMS, id).unwrap()
    }

    /// Waits up to three seconds for `condition`.
    fn until(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while !condition() {
            assert!(Instant::now() < deadline, "the condition never became true");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Starts a session to the emulator and returns its events.
    fn start_live(handle: &EmulatorHandle) -> (Session, mpsc::Receiver<SessionEvent>) {
        let (sender, events) = mpsc::channel();
        let session = Session::start(
            Box::new(handle.connect()),
            "Emulator".to_string(),
            Timing::default(),
            move |event| {
                let _ignored = sender.send(event);
            },
        )
        .unwrap();
        (session, events)
    }

    /// The next event that `wanted` accepts, within three seconds.
    fn next(
        events: &mpsc::Receiver<SessionEvent>,
        wanted: impl Fn(&SessionEvent) -> bool,
    ) -> SessionEvent {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .expect("the event never came");
            let event = events
                .recv_timeout(remaining)
                .expect("the event never came");
            if wanted(&event) {
                return event;
            }
        }
    }

    fn patch_values(events: &mpsc::Receiver<SessionEvent>) -> Vec<ParamValue> {
        match next(events, |event| matches!(event, SessionEvent::Patch(_))) {
            SessionEvent::Patch(values) => values,
            _ => Vec::new(),
        }
    }

    fn upper(param: &'static str, value: u16) -> ParamValue {
        ParamValue {
            block: Block::Upper,
            param,
            value,
        }
    }

    #[test]
    fn reads_the_temporary_patch_when_it_starts() {
        let handle = EmulatorHandle::default();
        let mut patch = Patch::new();
        patch.set(UPPER, tone_param("filter_cutoff"), 77).unwrap();
        handle.set_patch(PatchSlot::Temporary, patch);
        let (_session, events) = start_live(&handle);
        assert!(patch_values(&events).contains(&upper("filter_cutoff", 77)));
    }

    #[test]
    fn a_knob_change_reaches_the_synth() {
        let handle = EmulatorHandle::default();
        let (session, events) = start_live(&handle);
        patch_values(&events);
        let cutoff = tone_param("filter_cutoff");
        assert!(session.set(Block::Upper, cutoff, 90));
        until(|| handle.value(UPPER, cutoff) == Some(90));
    }

    #[test]
    fn a_drag_sends_few_writes_and_ends_on_the_last_value() {
        let handle = EmulatorHandle::default();
        let (session, events) = start_live(&handle);
        patch_values(&events);
        let before = handle.received();
        let cutoff = tone_param("filter_cutoff");
        for value in 1..=100 {
            session.set(Block::Upper, cutoff, value);
        }
        until(|| handle.value(UPPER, cutoff) == Some(100));
        let writes = handle.received() - before;
        assert!(writes < 20, "{writes} writes for 100 values");
    }

    #[test]
    fn a_value_outside_the_range_is_refused() {
        let handle = EmulatorHandle::default();
        let (session, _events) = start_live(&handle);
        assert!(!session.set(Block::Upper, tone_param("filter_env_depth"), 0));
    }

    #[test]
    fn a_control_moved_on_the_synth_is_reported() {
        let handle = EmulatorHandle::default();
        let (_session, events) = start_live(&handle);
        patch_values(&events);
        let resonance = tone_param("filter_resonance");
        handle.panel_change(UPPER, resonance, 100).unwrap();
        assert_eq!(
            next(&events, |event| matches!(event, SessionEvent::Changed(_))),
            SessionEvent::Changed(vec![upper("filter_resonance", 100)])
        );
    }

    #[test]
    fn another_patch_chosen_on_the_synth_is_read_again() {
        let handle = EmulatorHandle::default();
        let mut patch = Patch::new();
        patch.set(UPPER, tone_param("filter_cutoff"), 55).unwrap();
        let fourth = sh201_core::map::UserPatch::new(4).unwrap();
        handle.set_patch(PatchSlot::User(fourth), patch);
        let (_session, events) = start_live(&handle);
        assert!(patch_values(&events).contains(&upper("filter_cutoff", 0)));
        handle.choose_patch(fourth);
        assert!(patch_values(&events).contains(&upper("filter_cutoff", 55)));
    }

    fn audio(param: &'static str, value: u16) -> ParamValue {
        ParamValue {
            block: Block::AudioFilter,
            param,
            value,
        }
    }

    fn audio_param(id: &str) -> &'static Param {
        params::lookup(Block::AudioFilter, id).unwrap()
    }

    /// Starts a session and waits until the audio filter it sets on
    /// connecting has reached the synth.
    fn start_settled(handle: &EmulatorHandle) -> (Session, mpsc::Receiver<SessionEvent>) {
        let (session, events) = start_live(handle);
        patch_values(&events);
        until(|| handle.audio_filter().get(audio_param("cutoff")) == Some(127));
        (session, events)
    }

    #[test]
    fn sets_the_audio_filter_when_it_starts_because_it_cannot_read_it() {
        let handle = EmulatorHandle::default();
        let (_session, events) = start_live(&handle);
        let values = patch_values(&events);
        assert!(values.contains(&audio("cutoff", 127)));
        assert!(values.contains(&audio("resonance", 0)));
        until(|| handle.audio_filter().get(audio_param("cutoff")) == Some(127));
    }

    #[test]
    fn an_audio_filter_knob_reaches_the_synth_as_its_cc() {
        let handle = EmulatorHandle::default();
        let (session, _events) = start_settled(&handle);
        let resonance = audio_param("resonance");
        assert!(session.set(Block::AudioFilter, resonance, 77));
        until(|| handle.audio_filter().get(resonance) == Some(77));
    }

    #[test]
    fn an_audio_filter_knob_turned_on_the_synth_is_reported() {
        let handle = EmulatorHandle::default();
        let (_session, events) = start_settled(&handle);
        assert!(handle.audio_filter_change(audio_param("cutoff"), 40));
        assert_eq!(
            next(&events, |event| matches!(event, SessionEvent::Changed(_))),
            SessionEvent::Changed(vec![audio("cutoff", 40)])
        );
    }

    #[test]
    fn the_audio_filter_stays_when_another_patch_is_chosen() {
        let handle = EmulatorHandle::default();
        let (session, events) = start_settled(&handle);
        let resonance = audio_param("resonance");
        session.set(Block::AudioFilter, resonance, 77);
        until(|| handle.audio_filter().get(resonance) == Some(77));
        handle.choose_patch(sh201_core::map::UserPatch::new(4).unwrap());
        assert!(patch_values(&events).contains(&audio("resonance", 77)));
    }

    fn system(param: &'static str, value: u16) -> ParamValue {
        ParamValue {
            block: Block::System,
            param,
            value,
        }
    }

    fn system_param(id: &str) -> &'static Param {
        params::lookup(Block::System, id).unwrap()
    }

    #[test]
    fn reads_the_system_settings_when_it_starts() {
        let handle = EmulatorHandle::default();
        assert!(handle.system_change(system_param("metronome_level"), 5));
        let (_session, events) = start_live(&handle);
        assert!(patch_values(&events).contains(&system("metronome_level", 5)));
    }

    #[test]
    fn a_system_setting_reaches_the_synth_as_a_dt1() {
        let handle = EmulatorHandle::default();
        let (session, _events) = start_settled(&handle);
        let level = system_param("metronome_level");
        assert!(session.set(Block::System, level, 6));
        until(|| handle.system().get(level) == Some(6));
    }

    #[test]
    fn a_system_setting_changed_on_the_synth_is_reported() {
        let handle = EmulatorHandle::default();
        let (_session, events) = start_settled(&handle);
        assert!(handle.system_change(system_param("metronome_level"), 4));
        assert_eq!(
            next(&events, |event| matches!(event, SessionEvent::Changed(_))),
            SessionEvent::Changed(vec![system("metronome_level", 4)])
        );
    }

    #[test]
    fn leaves_the_system_settings_unknown_when_the_synth_does_not_send_them() {
        let handle = EmulatorHandle::default();
        handle.ignore_system_requests(true);
        let (sender, events) = mpsc::channel();
        let timing = Timing {
            system_timeout: Duration::from_millis(100),
            ..Timing::default()
        };
        let _session = Session::start(
            Box::new(handle.connect()),
            "Emulator".to_string(),
            timing,
            move |event| {
                let _ignored = sender.send(event);
            },
        )
        .unwrap();
        let values = patch_values(&events);
        assert!(values.iter().all(|value| value.block != Block::System));
        assert!(values.contains(&upper("filter_cutoff", 0)));
        until(|| handle.audio_filter().get(audio_param("cutoff")) == Some(127));
    }

    #[test]
    fn sends_the_audio_filter_on_the_synths_own_channel() {
        let handle = EmulatorHandle::default();
        // The synth listens on channel 3.
        assert!(handle.system_change(system_param("rx_tx_channel"), 2));
        let (_session, events) = start_live(&handle);
        patch_values(&events);
        until(|| handle.audio_filter().get(audio_param("cutoff")) == Some(127));
    }

    #[test]
    fn errors_are_sorted_into_problems() {
        assert_eq!(
            SessionError::Transport(TransportError::PortNotFound("x".into())).problem(),
            Problem::PortNotFound
        );
        assert_eq!(SessionError::UsbNotFound.problem(), Problem::UsbNotFound);
        assert_eq!(SessionError::UsbNeedsSetup.problem(), Problem::NeedsSetup);
        assert_eq!(
            SessionError::UsbOtherDriver("usbaudio".into()).problem(),
            Problem::OtherDriver
        );
        assert_eq!(SessionError::UsbDeviceProblem(10).problem(), Problem::Other);
        assert_eq!(
            SessionError::Transport(TransportError::Busy).problem(),
            Problem::Busy
        );
        assert_eq!(SessionError::NoReply.problem(), Problem::NoReply);
        assert_eq!(SessionError::NotAnSh201.problem(), Problem::NotAnSh201);
        assert_eq!(
            SessionError::Transport(TransportError::Disconnected).problem(),
            Problem::Lost
        );
        assert_eq!(
            SessionError::Transport(TransportError::Open("x".into())).problem(),
            Problem::Other
        );
    }
}
