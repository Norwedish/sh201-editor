//! The device session: it checks that a transport leads to an SH-201, then
//! runs the connection in a thread until it ends. The thread reads System
//! Common, sets the audio filter, reads the temporary patch, sends the
//! editor's changes, paced, chooses and stores patches, and reports what the
//! synth changes (Tasks 20 to 22b).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, TransportError};
use serde::{Deserialize, Serialize};
use sh201_core::map::{
    PATCH_SPAN, PatchBlock, PatchSlot, SYSTEM_COMMON, SYSTEM_COMMON_SIZE, UserPatch, locate,
};
use sh201_core::params::system::SystemCommon;
use sh201_core::params::{Param, common};
use sh201_core::patch::Patch;
use sh201_core::program::PatchNumber;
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
    /// How long to wait for the 22 blocks of a patch.
    pub patch_timeout: Duration,
    /// How long to wait for a single block, such as System Common.
    pub block_timeout: Duration,
    /// How long to wait after the synth reports another patch before it is
    /// read, so that the messages of one patch change lead to one read.
    pub reread_delay: Duration,
    /// Time between the 22 DT1s that store a patch in a user slot: the pace
    /// of the restores in hardware session 2, part C.
    pub store_gap: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            write_gap: Duration::from_millis(20),
            patch_timeout: Duration::from_secs(3),
            block_timeout: Duration::from_secs(1),
            reread_delay: Duration::from_millis(100),
            store_gap: Duration::from_millis(40),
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
    /// starts, and again when another patch is chosen.
    Patch(Vec<ParamValue>),
    /// The temporary patch's name and the current patch, after each
    /// [`SessionEvent::Patch`].
    PatchInfo(PatchInfo),
    /// The temporary patch could not be read.
    PatchUnreadable,
    /// Parameters changed on the synth.
    Changed(Vec<ParamValue>),
    /// The temporary patch was read back after a randomizer's step: every
    /// value, as with [`SessionEvent::Patch`], but the patch stays edited.
    Stepped(Vec<ParamValue>),
}

/// A randomizer's step: the temporary patch before it, and after it, as the
/// synth holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub before: Patch,
    pub after: Patch,
}

/// What makes a step: the new patch from the one the panel shows.
type Change = Box<dyn FnOnce(&Patch) -> Patch + Send>;

/// What the patch bar shows of the temporary patch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchInfo {
    pub name: String,
    /// The patch the synth has chosen, once System Common has been read.
    pub current: Option<PatchNumber>,
}

/// How a backup or a restore goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress<T> {
    /// `done` of `total` patches are read, or written and checked.
    Step { done: usize, total: usize },
    /// The end, with the outcome. None comes if the session ends first.
    Done(T),
}

/// How fast a restore writes: the pause between its DT1 messages, and
/// between two patches. The restores of hardware session 2, part C, took 40
/// and 250 ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    pub message_gap: Duration,
    pub patch_gap: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            message_gap: Duration::from_millis(40),
            patch_gap: Duration::from_millis(250),
        }
    }
}

/// Why a backup or a restore stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    /// A user patch could not be read.
    Unreadable(UserPatch),
    /// A user patch reads back otherwise than it was written.
    Mismatch(UserPatch),
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(slot) => {
                write!(f, "{} could not be read", PatchNumber::from_user(*slot))
            }
            Self::Mismatch(slot) => write!(
                f,
                "{} does not hold what was written",
                PatchNumber::from_user(*slot)
            ),
        }
    }
}

/// What a backup sends: the steps, then the patches.
pub type BackupProgress = Progress<Result<BTreeMap<UserPatch, Patch>, TransferError>>;
/// What a restore sends: the steps, then the outcome.
pub type RestoreProgress = Progress<Result<(), TransferError>>;

/// Why a WRITE, listening to a patch or reading the temporary patch did not
/// work out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatchError {
    /// A patch could not be read: the temporary patch, or a slot after it
    /// was written.
    Unreadable,
    /// A slot reads back otherwise than it was written.
    Mismatch,
    /// The session ended first.
    Stopped,
}

impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unreadable => "the patch could not be read from the SH-201",
            Self::Mismatch => "the SH-201 does not hold what was written",
            Self::Stopped => "the connection ended",
        })
    }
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

/// Why connecting failed or the connection ended. The UI explains each one,
/// and sends it back to open the setup guide at its section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// What the editor asks of the session thread.
enum Command {
    Set(Write),
    /// The temporary patch's name, which fits.
    Name(String),
    Choose(PatchNumber),
    Store(UserPatch, Sender<Result<(), PatchError>>),
    ReadName(UserPatch, Sender<Option<String>>),
    ReadTemporary(Sender<Result<Patch, PatchError>>),
    Audition(Patch, Sender<Result<(), PatchError>>),
    Step(Change, Sender<Result<Step, PatchError>>),
    /// The mirror's temporary patch, answered at once.
    Mirror(Sender<Option<Patch>>),
    ReadUser(BTreeSet<UserPatch>, Sender<BackupProgress>),
    Restore(BTreeMap<UserPatch, Patch>, Pace, Sender<RestoreProgress>),
}

/// A connected session: a thread that owns the transport, sends the
/// editor's parameter changes and reports what happens on the synth.
pub struct Session {
    /// Dropping it tells the thread to stop.
    commands: Option<Sender<Command>>,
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
        let (commands, queued) = mpsc::channel();
        let device = reply.device;
        let thread = std::thread::spawn(move || {
            Live::new(transport, device, timing).run(&queued, &report);
        });
        Ok(Self {
            commands: Some(commands),
            thread: Some(thread),
        })
    }

    /// Sends a parameter to the synth. Writes are paced, and a parameter
    /// that changes again before its turn sends only its newest value.
    /// Returns `false` if the value is outside the parameter's range, or the
    /// session has ended.
    pub fn set(&self, block: Block, param: &'static Param, value: u16) -> bool {
        param.encode(value).is_some()
            && self.send(Command::Set(Write {
                block,
                param,
                value,
            }))
    }

    /// Renames the temporary patch. Returns `false` for a name that is not
    /// printable ASCII of at most 12 characters, or when the session has
    /// ended.
    pub fn set_name(&self, name: &str) -> bool {
        common::encode_name(name).is_ok() && self.send(Command::Name(name.to_string()))
    }

    /// Chooses a patch on the synth with Bank Select and a Program Change,
    /// then reads System Common and the patch again. The synth follows only
    /// while its Receive Program Change and Receive Bank Select are on.
    pub fn choose(&self, patch: PatchNumber) -> bool {
        self.send(Command::Choose(patch))
    }

    /// Stores the temporary patch, as the synth holds it, in a user slot,
    /// and reads the slot back to check it. The answer comes when that is
    /// done; none comes if the session ends.
    pub fn store(&self, slot: UserPatch) -> Receiver<Result<(), PatchError>> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::Store(slot, reply));
        answer
    }

    /// The name of the patch in a user slot, read from the synth.
    pub fn read_name(&self, slot: UserPatch) -> Receiver<Option<String>> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::ReadName(slot, reply));
        answer
    }

    /// The temporary patch as the synth holds it, read after the queued
    /// writes have gone out, with the changes the synth did not report. The
    /// panel keeps what it shows.
    pub fn read_temporary(&self) -> Receiver<Result<Patch, PatchError>> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::ReadTemporary(reply));
        answer
    }

    /// Plays a patch: writes it to the temporary patch at the store's pace,
    /// after the queued writes, then reads the temporary patch again and
    /// reports it, as after choosing a patch. No user slot changes. The
    /// answer says whether the synth holds the patch as it was written.
    pub fn audition(&self, patch: Patch) -> Receiver<Result<(), PatchError>> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::Audition(patch, reply));
        answer
    }

    /// A randomizer's step. After the queued writes, `change` makes the new
    /// patch from the temporary patch as the panel shows it. Only the blocks
    /// that differ are written, at the store's pace; then the temporary
    /// patch is read back and reported as [`SessionEvent::Stepped`]. The
    /// answer has the patches before and after, or says that the synth does
    /// not hold what was written. HW-UNVERIFIED: whether the SH-201 takes
    /// whole blocks written to the temporary patch (spec, Open Question 1).
    pub fn step(
        &self,
        change: impl FnOnce(&Patch) -> Patch + Send + 'static,
    ) -> Receiver<Result<Step, PatchError>> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::Step(Box::new(change), reply));
        answer
    }

    /// The temporary patch as the panel shows it: as last read, with the
    /// editor's writes, also those still queued, and the changes the synth
    /// reported. It answers at once, without a message to the synth; `None`
    /// while the patch is not known.
    pub fn mirror(&self) -> Receiver<Option<Patch>> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::Mirror(reply));
        answer
    }

    /// Reads the 32 user patches, one RQ1 each, reporting each step.
    pub fn back_up(&self) -> Receiver<BackupProgress> {
        self.read_user(UserPatch::all().collect())
    }

    /// Reads the chosen user patches, one RQ1 each, reporting each step.
    pub fn read_user(&self, slots: BTreeSet<UserPatch>) -> Receiver<BackupProgress> {
        let (reply, progress) = mpsc::channel();
        self.send(Command::ReadUser(slots, reply));
        progress
    }

    /// Writes user patches to their slots at `pace`, and reads each back to
    /// check it, reporting each step. It stops at the first slot that does
    /// not check out.
    pub fn restore(
        &self,
        patches: BTreeMap<UserPatch, Patch>,
        pace: Pace,
    ) -> Receiver<RestoreProgress> {
        let (reply, progress) = mpsc::channel();
        self.send(Command::Restore(patches, pace, reply));
        progress
    }

    fn send(&self, command: Command) -> bool {
        self.commands
            .as_ref()
            .is_some_and(|commands| commands.send(command).is_ok())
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
        drop(self.commands.take());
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
    /// Choices, stores and name reads, which the main loop runs in turn.
    jobs: VecDeque<Command>,
    last_write: Option<Instant>,
    /// When to read System Common and the temporary patch again, after
    /// another patch was chosen.
    reread_at: Option<Instant>,
    /// Whether the mirror holds the temporary patch: its last read worked.
    patch_known: bool,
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
            jobs: VecDeque::new(),
            last_write: None,
            reread_at: None,
            patch_known: false,
        }
    }

    fn run(mut self, commands: &Receiver<Command>, report: &impl Fn(SessionEvent)) {
        if let Err(error) = self.serve(commands, report) {
            report(SessionEvent::Status(
                SessionError::Transport(error).status(),
            ));
        }
    }

    /// Runs until the session is stopped, or the transport fails.
    fn serve(
        &mut self,
        commands: &Receiver<Command>,
        report: &impl Fn(SessionEvent),
    ) -> Result<(), TransportError> {
        // System Common first: it holds the channel for the audio filter's
        // Control Changes.
        if !self.read_system(commands)? {
            return Ok(());
        }
        self.set_audio_filter();
        if !self.read_patch(commands, report)? {
            return Ok(());
        }
        while self.take_commands(commands) {
            self.write_if_due()?;
            if let Some(job) = self.jobs.pop_front()
                && !self.run_job(job, commands, report)?
            {
                return Ok(());
            }
            if self.reread_at.is_some_and(|at| Instant::now() >= at) {
                self.reread_at = None;
                if !self.read_system(commands)? || !self.read_patch(commands, report)? {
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

    /// Queues the editor's new changes, and its other requests as jobs for
    /// the main loop. Returns `false` once the session has been stopped.
    fn take_commands(&mut self, commands: &Receiver<Command>) -> bool {
        loop {
            match commands.try_recv() {
                Ok(Command::Set(write)) => self.queue(write),
                Ok(Command::Name(name)) => self.queue_name(&name),
                Ok(Command::Mirror(reply)) => self.answer_mirror(&reply),
                Ok(job) => self.jobs.push_back(job),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        }
    }

    /// Runs a job: a choice, a store, a read or a write of patches. Returns
    /// `false` if the session was stopped meanwhile.
    fn run_job(
        &mut self,
        job: Command,
        commands: &Receiver<Command>,
        report: &impl Fn(SessionEvent),
    ) -> Result<bool, TransportError> {
        match job {
            Command::Set(write) => self.queue(write),
            Command::Name(name) => self.queue_name(&name),
            Command::Choose(patch) => {
                if let Some(messages) = patch.messages(self.mirror.channel()) {
                    for message in messages {
                        self.transport.send(&message)?;
                    }
                }
                self.reread_at = Some(Instant::now() + self.timing.reread_delay);
            }
            Command::Store(slot, reply) => {
                let stored = self.store(slot, commands)?;
                let stopped = stored == Err(PatchError::Stopped);
                let _gone = reply.send(stored);
                return Ok(!stopped);
            }
            Command::ReadName(slot, reply) => match self.read_name(slot, commands)? {
                Collected::All(name) => {
                    let _gone = reply.send(Some(name));
                }
                Collected::Incomplete => {
                    let _gone = reply.send(None);
                }
                Collected::Stopped => return Ok(false),
            },
            Command::ReadTemporary(reply) => {
                self.flush()?;
                let read = match self.read_slot(commands, PatchSlot::Temporary)? {
                    Read::Patch(patch) => Ok(patch),
                    Read::Unreadable => Err(PatchError::Unreadable),
                    Read::Stopped => return Ok(false),
                };
                let _gone = reply.send(read);
            }
            Command::Audition(patch, reply) => {
                return self.audition(&patch, commands, report, &reply);
            }
            Command::Step(change, reply) => return self.step(change, commands, report, &reply),
            Command::Mirror(reply) => self.answer_mirror(&reply),
            Command::ReadUser(slots, reply) => return self.read_user(&slots, commands, &reply),
            Command::Restore(patches, pace, reply) => {
                return self.restore(&patches, pace, commands, &reply);
            }
        }
        Ok(true)
    }

    /// Writes a patch to the temporary patch and reads it back, which the
    /// panel follows. Returns `false` if the session was stopped meanwhile.
    fn audition(
        &mut self,
        patch: &Patch,
        commands: &Receiver<Command>,
        report: &impl Fn(SessionEvent),
        reply: &Sender<Result<(), PatchError>>,
    ) -> Result<bool, TransportError> {
        // The queued writes go first, so that none of them changes the
        // patch afterwards.
        self.flush()?;
        self.write_slot(PatchSlot::Temporary, patch, self.timing.store_gap)?;
        let Some(played) = holds(self.load_patch(commands, report)?, patch) else {
            return Ok(false);
        };
        let _gone = reply.send(played);
        Ok(true)
    }

    /// Makes a randomizer's step: writes the blocks that `change` alters to
    /// the temporary patch and reads it back. Returns `false` if the session
    /// was stopped meanwhile.
    fn step(
        &mut self,
        change: Change,
        commands: &Receiver<Command>,
        report: &impl Fn(SessionEvent),
        reply: &Sender<Result<Step, PatchError>>,
    ) -> Result<bool, TransportError> {
        // The queued writes go first: they belong to the patch before.
        self.flush()?;
        if !self.patch_known {
            let _gone = reply.send(Err(PatchError::Unreadable));
            return Ok(true);
        }
        let before = self.mirror.patch.clone();
        let after = change(&before);
        let messages = after.to_messages(PatchSlot::Temporary, self.device);
        let changed = PatchBlock::all()
            .zip(messages)
            .filter(|(block, _)| before.block(*block) != after.block(*block));
        for (index, (_, message)) in changed.enumerate() {
            if index > 0 {
                std::thread::sleep(self.timing.store_gap);
            }
            self.transport.send(&message.to_bytes())?;
            self.last_write = Some(Instant::now());
        }
        // Reported as a step, so the patch stays edited.
        let stepped = |event| {
            report(match event {
                SessionEvent::Patch(values) => SessionEvent::Stepped(values),
                other => other,
            });
        };
        let Some(held) = holds(self.load_patch(commands, &stepped)?, &after) else {
            return Ok(false);
        };
        let _gone = reply.send(held.map(|()| Step { before, after }));
        Ok(true)
    }

    fn answer_mirror(&self, reply: &Sender<Option<Patch>>) {
        let _gone = reply.send(self.patch_known.then(|| self.mirror.patch.clone()));
    }

    /// Reads the chosen user patches. Returns `false` if the session was
    /// stopped meanwhile.
    fn read_user(
        &mut self,
        slots: &BTreeSet<UserPatch>,
        commands: &Receiver<Command>,
        reply: &Sender<BackupProgress>,
    ) -> Result<bool, TransportError> {
        let total = slots.len();
        let mut patches = BTreeMap::new();
        for (index, &slot) in slots.iter().enumerate() {
            match self.read_slot(commands, PatchSlot::User(slot))? {
                Read::Patch(patch) => {
                    patches.insert(slot, patch);
                }
                Read::Unreadable => {
                    let _gone = reply.send(Progress::Done(Err(TransferError::Unreadable(slot))));
                    return Ok(true);
                }
                Read::Stopped => return Ok(false),
            }
            let _gone = reply.send(Progress::Step {
                done: index + 1,
                total,
            });
        }
        let _gone = reply.send(Progress::Done(Ok(patches)));
        Ok(true)
    }

    /// Writes user patches and checks each. Returns `false` if the session
    /// was stopped meanwhile.
    fn restore(
        &mut self,
        patches: &BTreeMap<UserPatch, Patch>,
        pace: Pace,
        commands: &Receiver<Command>,
        reply: &Sender<RestoreProgress>,
    ) -> Result<bool, TransportError> {
        self.flush()?;
        let total = patches.len();
        for (index, (slot, patch)) in patches.iter().enumerate() {
            if index > 0 {
                std::thread::sleep(pace.patch_gap);
            }
            let target = PatchSlot::User(*slot);
            self.write_slot(target, patch, pace.message_gap)?;
            let problem = match self.read_slot(commands, target)? {
                Read::Patch(stored) if stored == *patch => None,
                Read::Patch(_) => Some(TransferError::Mismatch(*slot)),
                Read::Unreadable => Some(TransferError::Unreadable(*slot)),
                Read::Stopped => return Ok(false),
            };
            if let Some(problem) = problem {
                let _gone = reply.send(Progress::Done(Err(problem)));
                return Ok(true);
            }
            let _gone = reply.send(Progress::Step {
                done: index + 1,
                total,
            });
        }
        let _gone = reply.send(Progress::Done(Ok(())));
        Ok(true)
    }

    /// Writes the 22 blocks of a patch to a slot, `gap` apart.
    fn write_slot(
        &mut self,
        slot: PatchSlot,
        patch: &Patch,
        gap: Duration,
    ) -> Result<(), TransportError> {
        for (index, message) in patch.to_messages(slot, self.device).iter().enumerate() {
            if index > 0 {
                std::thread::sleep(gap);
            }
            self.transport.send(&message.to_bytes())?;
        }
        self.last_write = Some(Instant::now());
        Ok(())
    }

    /// Queues the DT1 of the temporary patch's name.
    fn queue_name(&mut self, name: &str) {
        let Ok(bytes) = common::encode_name(name) else {
            return;
        };
        let address = PatchSlot::Temporary.block_address(PatchBlock::Common);
        let Ok(message) = DataSet::new(self.device, address, bytes.to_vec()) else {
            return;
        };
        let _named = self.mirror.patch.set_name(name);
        self.pending.push(Block::Common, "name", message.to_bytes());
    }

    /// Stores the temporary patch in a user slot: it sends the queued
    /// writes, reads the patch as the synth holds it, writes its 22 blocks to
    /// the slot, and reads the slot back.
    fn store(
        &mut self,
        slot: UserPatch,
        commands: &Receiver<Command>,
    ) -> Result<Result<(), PatchError>, TransportError> {
        self.flush()?;
        let patch = match self.read_slot(commands, PatchSlot::Temporary)? {
            Read::Patch(patch) => patch,
            Read::Unreadable => return Ok(Err(PatchError::Unreadable)),
            Read::Stopped => return Ok(Err(PatchError::Stopped)),
        };
        let target = PatchSlot::User(slot);
        self.write_slot(target, &patch, self.timing.store_gap)?;
        Ok(match self.read_slot(commands, target)? {
            Read::Patch(stored) if stored == patch => Ok(()),
            Read::Patch(_) => Err(PatchError::Mismatch),
            Read::Unreadable => Err(PatchError::Unreadable),
            Read::Stopped => Err(PatchError::Stopped),
        })
    }

    /// Reads the name of the patch in a user slot: its Common block.
    fn read_name(
        &mut self,
        slot: UserPatch,
        commands: &Receiver<Command>,
    ) -> Result<Collected<String>, TransportError> {
        let address = PatchSlot::User(slot).block_address(PatchBlock::Common);
        let size = PatchBlock::Common.size();
        let request = u32::try_from(size)
            .ok()
            .and_then(|span| DataRequest::new(self.device, address, span).ok());
        let Some(request) = request else {
            return Ok(Collected::Incomplete);
        };
        let accept = |message: &[u8]| {
            let Ok(Message::DataSet(set)) = parse(message) else {
                return None;
            };
            let whole = set.address() == address && set.data().len() == size;
            whole.then(|| ((), common::decode_name(set.data())))
        };
        let timeout = self.timing.block_timeout;
        Ok(
            match self.collect(commands, &request.to_bytes(), 1, timeout, accept)? {
                Collected::All(mut names) => names
                    .pop_first()
                    .map_or(Collected::Incomplete, |(_, name)| Collected::All(name)),
                Collected::Incomplete => Collected::Incomplete,
                Collected::Stopped => Collected::Stopped,
            },
        )
    }

    /// Sends every queued write, paced.
    fn flush(&mut self) -> Result<(), TransportError> {
        while !self.pending.is_empty() {
            if let Some(at) = self.last_write {
                let due = at + self.timing.write_gap;
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
            }
            self.write_if_due()?;
        }
        Ok(())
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

    /// Reads the temporary patch and reports it, with its name and the
    /// current patch. Returns `false` if the session was stopped meanwhile.
    fn read_patch(
        &mut self,
        commands: &Receiver<Command>,
        report: &impl Fn(SessionEvent),
    ) -> Result<bool, TransportError> {
        Ok(!matches!(self.load_patch(commands, report)?, Read::Stopped))
    }

    /// Reads the temporary patch into the mirror and reports it, or that it
    /// could not be read, and gives what the read found.
    fn load_patch(
        &mut self,
        commands: &Receiver<Command>,
        report: &impl Fn(SessionEvent),
    ) -> Result<Read, TransportError> {
        let read = self.read_slot(commands, PatchSlot::Temporary)?;
        self.patch_known = matches!(read, Read::Patch(_));
        match &read {
            Read::Patch(patch) => {
                self.mirror.patch = patch.clone();
                report(SessionEvent::Patch(self.mirror.values()));
                report(SessionEvent::PatchInfo(PatchInfo {
                    name: self.mirror.patch.name(),
                    current: self
                        .mirror
                        .system
                        .as_ref()
                        .and_then(SystemCommon::current_patch),
                }));
            }
            Read::Unreadable => report(SessionEvent::PatchUnreadable),
            Read::Stopped => {}
        }
        Ok(read)
    }

    /// Asks for a whole patch with one RQ1 and collects its 22 blocks.
    fn read_slot(
        &mut self,
        commands: &Receiver<Command>,
        slot: PatchSlot,
    ) -> Result<Read, TransportError> {
        let Ok(request) = DataRequest::new(self.device, slot.base(), PATCH_SPAN) else {
            return Ok(Read::Unreadable);
        };
        let count = PatchBlock::all().count();
        let timeout = self.timing.patch_timeout;
        let accept = |message: &[u8]| whole_block(message, slot);
        Ok(
            match self.collect(commands, &request.to_bytes(), count, timeout, accept)? {
                Collected::All(blocks) => Patch::from_messages(slot, blocks.values())
                    .map_or(Read::Unreadable, Read::Patch),
                Collected::Incomplete => Read::Unreadable,
                Collected::Stopped => Read::Stopped,
            },
        )
    }

    /// Reads System Common into the mirror, as the SH-201 sends it (hardware
    /// check of Task 22a). If it does not come, the system settings stay
    /// unknown. Returns `false` if the session was stopped meanwhile.
    fn read_system(&mut self, commands: &Receiver<Command>) -> Result<bool, TransportError> {
        let request = u32::try_from(SYSTEM_COMMON_SIZE)
            .ok()
            .and_then(|size| DataRequest::new(self.device, SYSTEM_COMMON, size).ok());
        let Some(request) = request else {
            return Ok(true);
        };
        let whole = |message: &[u8]| whole_system_common(message).map(|system| ((), system));
        let timeout = self.timing.block_timeout;
        match self.collect(commands, &request.to_bytes(), 1, timeout, whole)? {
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
        commands: &Receiver<Command>,
        request: &[u8],
        count: usize,
        timeout: Duration,
        accept: impl Fn(&[u8]) -> Option<(K, V)>,
    ) -> Result<Collected<BTreeMap<K, V>>, TransportError> {
        self.transport.send(request)?;
        let mut replies = BTreeMap::new();
        let deadline = Instant::now() + timeout;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            if !self.take_commands(commands) {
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

/// Whether a read of the temporary patch found `written`; `None` if the
/// session was stopped meanwhile.
fn holds(read: Read, written: &Patch) -> Option<Result<(), PatchError>> {
    match read {
        Read::Patch(patch) if patch == *written => Some(Ok(())),
        Read::Patch(_) => Some(Err(PatchError::Mismatch)),
        Read::Unreadable => Some(Err(PatchError::Unreadable)),
        Read::Stopped => None,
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

/// A DT1 that holds a whole block of the patch in `slot`, as the synth
/// answers an RQ1. A single-parameter DT1 from Transmit Edit Data is not.
fn whole_block(message: &[u8], slot: PatchSlot) -> Option<(PatchBlock, DataSet)> {
    let Ok(Message::DataSet(set)) = parse(message) else {
        return None;
    };
    let location = locate(set.address())?;
    let whole =
        location.slot == slot && location.offset == 0 && set.data().len() == location.block.size();
    whole.then_some((location.block, set))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::emulator::EmulatorHandle;
    use sh201_core::program::Group;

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
            block_timeout: Duration::from_millis(50),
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
            block_timeout: Duration::from_millis(100),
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

    // The patch bar (Task 22b).

    fn patch_info(events: &mpsc::Receiver<SessionEvent>) -> PatchInfo {
        match next(events, |event| matches!(event, SessionEvent::PatchInfo(_))) {
            SessionEvent::PatchInfo(info) => info,
            _ => PatchInfo::default(),
        }
    }

    fn named(name: &str) -> Patch {
        let mut patch = Patch::new();
        patch.set_name(name).unwrap();
        patch
    }

    fn user_patch(number: u8) -> sh201_core::map::UserPatch {
        sh201_core::map::UserPatch::new(number).unwrap()
    }

    #[test]
    fn reports_the_name_and_the_current_patch_with_the_patch() {
        let handle = EmulatorHandle::default();
        handle.set_patch(PatchSlot::Temporary, named("Brass Pad"));
        let (_session, events) = start_live(&handle);
        assert_eq!(
            patch_info(&events),
            PatchInfo {
                name: "Brass Pad".to_string(),
                current: PatchNumber::new(Group::User, 0, 1),
            }
        );
    }

    #[test]
    fn writes_the_name_as_a_dt1() {
        let handle = EmulatorHandle::default();
        let (session, _events) = start_settled(&handle);
        assert!(session.set_name("Solo Lead"));
        until(|| handle.patch(PatchSlot::Temporary).name() == "Solo Lead");
        assert!(!session.set_name("Much too long a name"));
    }

    #[test]
    fn chooses_a_patch_and_reads_it() {
        let handle = EmulatorHandle::default();
        handle.system_change(system_param("rx_program_change"), 1);
        handle.system_change(system_param("rx_bank_select"), 1);
        handle.set_patch(PatchSlot::User(user_patch(3)), named("Third"));
        let (session, events) = start_settled(&handle);
        patch_info(&events);
        let third = PatchNumber::new(Group::User, 0, 3).unwrap();
        assert!(session.choose(third));
        assert_eq!(
            patch_info(&events),
            PatchInfo {
                name: "Third".to_string(),
                current: Some(third),
            }
        );
    }

    #[test]
    fn stores_the_temporary_patch_in_a_user_slot_and_checks_it() {
        let handle = EmulatorHandle::default();
        let (session, _events) = start_settled(&handle);
        let cutoff = tone_param("filter_cutoff");
        assert!(session.set(Block::Upper, cutoff, 99));
        assert!(session.set_name("Stored"));
        let reply = session.store(user_patch(5));
        assert_eq!(reply.recv_timeout(Duration::from_secs(5)), Ok(Ok(())));
        let stored = handle.patch(PatchSlot::User(user_patch(5)));
        assert_eq!(stored.get(UPPER, cutoff), Some(99));
        assert_eq!(stored.name(), "Stored");
    }

    #[test]
    fn reads_the_name_of_a_user_patch() {
        let handle = EmulatorHandle::default();
        handle.set_patch(PatchSlot::User(user_patch(6)), named("Sixth"));
        let (session, _events) = start_settled(&handle);
        let reply = session.read_name(user_patch(6));
        assert_eq!(
            reply.recv_timeout(Duration::from_secs(3)),
            Ok(Some("Sixth".to_string()))
        );
    }

    // Backup and restore (Task 23).

    /// The steps of a transfer, and its outcome, within ten seconds.
    fn finish<T>(progress: Receiver<Progress<T>>) -> (Vec<(usize, usize)>, T) {
        let mut steps = Vec::new();
        loop {
            match progress.recv_timeout(Duration::from_secs(10)) {
                Ok(Progress::Step { done, total }) => steps.push((done, total)),
                Ok(Progress::Done(outcome)) => return (steps, outcome),
                Err(error) => panic!("the transfer never finished: {error}"),
            }
        }
    }

    #[test]
    fn backs_up_every_user_patch() {
        let handle = EmulatorHandle::with_reply_gap(Duration::from_millis(1));
        handle.set_patch(PatchSlot::User(user_patch(5)), named("Fifth"));
        let (session, _events) = start_settled(&handle);
        let (steps, outcome) = finish(session.back_up());
        assert_eq!(steps.first(), Some(&(1, 32)));
        assert_eq!(steps.last(), Some(&(32, 32)));
        let patches = outcome.unwrap();
        assert_eq!(patches.len(), 32);
        assert_eq!(patches[&user_patch(5)].name(), "Fifth");
    }

    #[test]
    fn restores_the_chosen_user_patches_and_checks_them() {
        let handle = EmulatorHandle::with_reply_gap(Duration::from_millis(1));
        handle.set_patch(PatchSlot::User(user_patch(8)), named("Eighth"));
        let (session, _events) = start_settled(&handle);
        let patches = BTreeMap::from([
            (user_patch(7), named("Seventh")),
            (user_patch(9), named("Ninth")),
        ]);
        let pace = Pace {
            message_gap: Duration::from_millis(1),
            patch_gap: Duration::from_millis(1),
        };
        let (steps, outcome) = finish(session.restore(patches, pace));
        assert_eq!(outcome, Ok(()));
        assert_eq!(steps, vec![(1, 2), (2, 2)]);
        let name = |number| handle.patch(PatchSlot::User(user_patch(number))).name();
        assert_eq!(
            (name(7), name(8), name(9)),
            ("Seventh".into(), "Eighth".into(), "Ninth".into())
        );
    }

    #[test]
    fn a_backup_restored_and_backed_up_again_is_the_same_byte_for_byte() {
        let handle = EmulatorHandle::with_reply_gap(Duration::from_millis(1));
        for number in [1, 12, 32] {
            handle.set_patch(
                PatchSlot::User(user_patch(number)),
                named(&format!("Patch {number}")),
            );
        }
        let (session, _events) = start_settled(&handle);
        let first = finish(session.back_up()).1.unwrap();
        let saved = sh201_core::patch::user_patches_to_syx(&first, DeviceId::DEFAULT);
        // Something changes on the synth, and the backup undoes it.
        handle.set_patch(PatchSlot::User(user_patch(12)), named("Changed"));
        let pace = Pace {
            message_gap: Duration::from_millis(1),
            patch_gap: Duration::from_millis(1),
        };
        let restored = sh201_core::patch::user_patches_from_syx(&saved).unwrap();
        assert_eq!(finish(session.restore(restored, pace)).1, Ok(()));
        let second = finish(session.back_up()).1.unwrap();
        assert_eq!(
            sh201_core::patch::user_patches_to_syx(&second, DeviceId::DEFAULT),
            saved
        );
    }

    // The patch library (Task 25).

    #[test]
    fn reads_the_temporary_patch_as_the_synth_holds_it() {
        let handle = EmulatorHandle::default();
        let (session, _events) = start_settled(&handle);
        let cutoff = tone_param("filter_cutoff");
        assert!(session.set(Block::Upper, cutoff, 42));
        // The queued write reaches the synth before the read.
        let read = session.read_temporary();
        let patch = read.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(patch.get(UPPER, cutoff), Some(42));
        assert_eq!(patch, handle.patch(PatchSlot::Temporary));
    }

    #[test]
    fn plays_a_patch_through_the_temporary_patch_and_reads_it_again() {
        let handle = EmulatorHandle::with_reply_gap(Duration::from_millis(1));
        let (session, events) = start_settled(&handle);
        patch_info(&events);
        let mut patch = named("Listen");
        patch.set(UPPER, tone_param("filter_cutoff"), 88).unwrap();
        let reply = session.audition(patch.clone());
        assert_eq!(reply.recv_timeout(Duration::from_secs(5)), Ok(Ok(())));
        assert_eq!(handle.patch(PatchSlot::Temporary), patch);
        // The panel follows, as the patch is read again.
        assert!(patch_values(&events).contains(&upper("filter_cutoff", 88)));
        assert_eq!(patch_info(&events).name, "Listen");
        // No user slot changes.
        let first = handle.patch(PatchSlot::User(user_patch(1)));
        assert_ne!(first.name(), "Listen");
    }

    // The randomizer (V2).

    fn stepped_values(events: &mpsc::Receiver<SessionEvent>) -> Vec<ParamValue> {
        match next(events, |event| matches!(event, SessionEvent::Stepped(_))) {
            SessionEvent::Stepped(values) => values,
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_step_writes_only_the_changed_blocks_and_reads_the_patch_back() {
        let handle = EmulatorHandle::with_reply_gap(Duration::from_millis(1));
        handle.set_patch(PatchSlot::Temporary, named("Start"));
        let (session, events) = start_settled(&handle);
        patch_info(&events);
        let cutoff = tone_param("filter_cutoff");
        // A knob turned before the step belongs to the patch it starts from.
        assert!(session.set(Block::Upper, tone_param("filter_resonance"), 20));
        until(|| handle.value(UPPER, tone_param("filter_resonance")) == Some(20));
        let sent = handle.received();
        let step = session.step(move |patch| {
            let mut changed = patch.clone();
            let _fits = changed.set(UPPER, cutoff, 99);
            changed
        });
        let step = step.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(
            step.before.get(UPPER, tone_param("filter_resonance")),
            Some(20)
        );
        assert_eq!(step.before.get(UPPER, cutoff), Some(0));
        assert_eq!(step.after.get(UPPER, cutoff), Some(99));
        assert_eq!(handle.patch(PatchSlot::Temporary), step.after);
        // One block written, and one request to read the patch back.
        assert_eq!(handle.received() - sent, 2);
        // The panel follows, and hears that it was a step.
        assert!(stepped_values(&events).contains(&upper("filter_cutoff", 99)));
        assert_eq!(patch_info(&events).name, "Start");
    }

    #[test]
    fn gives_the_patch_the_panel_shows_with_the_writes_still_queued() {
        let handle = EmulatorHandle::default();
        let (session, _events) = start_settled(&handle);
        let cutoff = tone_param("filter_cutoff");
        assert!(session.set(Block::Upper, cutoff, 55));
        let mirror = session.mirror();
        let patch = mirror.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(patch.unwrap().get(UPPER, cutoff), Some(55));
    }

    #[test]
    fn a_step_that_changes_nothing_writes_nothing() {
        let handle = EmulatorHandle::with_reply_gap(Duration::from_millis(1));
        let (session, _events) = start_settled(&handle);
        // A read goes after the writes the session queued when it started.
        let read = session.read_temporary();
        read.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        let sent = handle.received();
        let step = session.step(Patch::clone);
        let step = step.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(step.before, step.after);
        assert_eq!(handle.received() - sent, 1, "only the read-back");
    }

    #[test]
    fn reads_only_the_chosen_user_patches() {
        let handle = EmulatorHandle::with_reply_gap(Duration::from_millis(1));
        handle.set_patch(PatchSlot::User(user_patch(4)), named("Fourth"));
        handle.set_patch(PatchSlot::User(user_patch(30)), named("Thirtieth"));
        let (session, _events) = start_settled(&handle);
        let chosen = BTreeSet::from([user_patch(30), user_patch(4)]);
        let (steps, outcome) = finish(session.read_user(chosen));
        assert_eq!(steps, vec![(1, 2), (2, 2)]);
        let names: Vec<String> = outcome.unwrap().values().map(Patch::name).collect();
        assert_eq!(names, ["Fourth", "Thirtieth"]);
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
