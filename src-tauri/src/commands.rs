//! The commands the frontend calls to connect to the SH-201 and to edit its
//! temporary patch. Every status change goes out as the [`STATUS_EVENT`]
//! event, numbered so that the frontend can tell the latest status from one
//! that arrives late. What happens to the temporary patch goes out as the
//! [`PATCH_EVENT`] event.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, SystemTime};

use audio_bridge::sound::Synth;
use midi_transport::{MidiTransport, MidirTransport, TransportError};
use serde::{Deserialize, Serialize};
use sh201_core::map::{PatchSlot, PatternNote, UserPatch};
use sh201_core::params::{self as core_params, Param};
use sh201_core::patch::Patch;
use sh201_core::pattern::Grid;
use sh201_core::random::{self, Rng};
use tauri::{AppHandle, Emitter, Manager, State};
#[cfg(windows)]
use usb_transport::UsbMidiTransport;
use win_pnp::{DeviceNode, Driver};

use sh201_core::program::{Group, PatchNumber};

use crate::audio::{self, Audio, AudioUpdate, DeviceList, DeviceView};
use crate::backup;
use crate::emulator::EmulatorHandle;
use crate::history::{History, HistoryView};
use crate::library;
use crate::params::{self, Block, ParamValue};
use crate::pattern::{self, PatternStep};
use crate::session::{
    Pace, PatchInfo, Progress, Session, SessionError, SessionEvent, Status, Step, Timing,
    TransferError,
};

/// The event that carries each [`StatusUpdate`] to the frontend.
pub const STATUS_EVENT: &str = "connection-status";
/// The event that carries each [`PatchUpdate`] to the frontend.
pub const PATCH_EVENT: &str = "patch-update";
/// The event that carries each [`TransferStep`] of a backup or a restore.
pub const TRANSFER_EVENT: &str = "transfer-step";

const USB: &str = "usb";
const USB_LABEL: &str = "SH-201 (USB)";
const EMULATOR: &str = "emulator";
const EMULATOR_LABEL: &str = "Emulator (no hardware)";
const MIDI_PREFIX: &str = "midi:";
/// The longest a WRITE may take: it sends the queued writes, reads the
/// patch, writes 22 blocks 40 ms apart and reads the slot back. Listening
/// to a patch and reading the temporary patch do less.
const STORE_TIMEOUT: Duration = Duration::from_secs(20);
/// The longest the session may take to give its mirror of the patch, which
/// it answers without the synth.
const MIRROR_TIMEOUT: Duration = Duration::from_secs(1);
/// The longest the name of a user patch may take to read.
const NAME_TIMEOUT: Duration = Duration::from_secs(3);
/// The longest one step of a backup or a restore may take: reading a patch,
/// or writing one at the slowest pace allowed (21 pauses of 1 s and one of
/// 5 s) and reading it back. A synth that stops answering ends the transfer
/// sooner, as each read times out on its own.
const STEP_TIMEOUT: Duration = Duration::from_secs(60);
/// ALSA's port that sends back what it gets; it is never an SH-201.
const MIDI_THROUGH: &str = "Midi Through";

/// A way to reach an SH-201.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionOption {
    /// What `connect` expects.
    pub id: String,
    pub label: String,
}

/// A status and its number. Each change gets the next number. A command's
/// answer and the event for the same change can arrive in either order, so
/// the frontend keeps the status with the highest number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusUpdate {
    pub seq: u64,
    pub status: Status,
}

/// Where a connection option leads.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Usb,
    /// An input and an output port with this name.
    Midi(String),
    Emulator,
}

impl Target {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            USB => Some(Self::Usb),
            EMULATOR => emulator_enabled().then_some(Self::Emulator),
            _ => id
                .strip_prefix(MIDI_PREFIX)
                .map(|port| Self::Midi(port.to_string())),
        }
    }

    fn id(&self) -> String {
        match self {
            Self::Usb => USB.to_string(),
            Self::Midi(port) => format!("{MIDI_PREFIX}{port}"),
            Self::Emulator => EMULATOR.to_string(),
        }
    }

    fn label(&self) -> String {
        match self {
            Self::Usb => USB_LABEL.to_string(),
            Self::Midi(port) => port.clone(),
            Self::Emulator => EMULATOR_LABEL.to_string(),
        }
    }
}

/// The latest status, and where every change goes.
struct Board {
    latest: Mutex<StatusUpdate>,
    publish: Box<dyn Fn(&StatusUpdate) + Send + Sync>,
}

impl Board {
    fn set(&self, status: Status) -> StatusUpdate {
        let update = {
            let mut latest = lock(&self.latest);
            latest.seq += 1;
            latest.status = status;
            latest.clone()
        };
        // Published outside the lock; the number keeps the order.
        (self.publish)(&update);
        update
    }

    fn latest(&self) -> StatusUpdate {
        lock(&self.latest).clone()
    }
}

/// What the frontend hears about the temporary patch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PatchUpdate {
    /// The patch was read: every value.
    Loaded { values: Vec<ParamValue> },
    /// The patch's name and the current patch, after each read.
    Info(PatchInfoView),
    /// The patch could not be read.
    Unreadable,
    /// The synth changed these values.
    Changed { values: Vec<ParamValue> },
    /// The patch was read back after a randomizer's step: every value. The
    /// patch counts as changed.
    Stepped { values: Vec<ParamValue> },
}

/// Where A or B of a morph comes from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MorphSource {
    /// The temporary patch, as the synth holds it.
    Current,
    /// A patch of the library.
    Library { id: String },
    /// A user slot, read from the synth: bank 0–3 for A–D, number 1–8.
    User { bank: u8, number: u8 },
}

/// The names of a morph's A and B, for the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MorphNames {
    pub a: String,
    pub b: String,
}

/// A morph between two patches. A move of the slider starts a segment from
/// the patch the panel shows; letting go makes it one step.
struct Morph {
    a: Patch,
    b: Patch,
    segment: Option<Segment>,
}

struct Segment {
    /// The patch when the slider started to move: the step's patch before.
    start: Patch,
    /// The patch at the slider's last position, as sent.
    last: Patch,
}

/// A section of the panel that the randomizer can lock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionView {
    pub id: String,
    pub title: &'static str,
    /// `patch`, `settings`, `upper` or `lower`.
    pub area: &'static str,
    /// Whether it is locked when the window opens.
    pub locked: bool,
}

impl SectionView {
    fn of(section: &random::Section) -> Self {
        Self {
            id: section.id.clone(),
            title: section.title,
            area: match section.area {
                random::Area::Patch => "patch",
                random::Area::Settings => "settings",
                random::Area::Upper => "upper",
                random::Area::Lower => "lower",
            },
            locked: section.locked_by_default,
        }
    }
}

/// The two groups of patches, as the frontend names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PatchGroup {
    Preset,
    User,
}

impl PatchGroup {
    fn of(group: Group) -> Self {
        match group {
            Group::Preset => Self::Preset,
            Group::User => Self::User,
        }
    }

    fn group(self) -> Group {
        match self {
            Self::Preset => Group::Preset,
            Self::User => Group::User,
        }
    }
}

/// A patch the synth can choose, as the frontend names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchChoice {
    pub group: PatchGroup,
    /// 0–3 for A–D.
    pub bank: u8,
    /// 1–8.
    pub number: u8,
}

impl PatchChoice {
    fn of(patch: PatchNumber) -> Self {
        Self {
            group: PatchGroup::of(patch.group()),
            bank: patch.bank(),
            number: patch.number(),
        }
    }

    fn patch(self) -> Option<PatchNumber> {
        PatchNumber::new(self.group.group(), self.bank, self.number)
    }
}

/// A user slot, as the frontend names it: bank 0–3 for A–D, number 1–8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSlot {
    pub bank: u8,
    pub number: u8,
}

/// A user slot of a backup, with the name of its patch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotName {
    pub bank: u8,
    pub number: u8,
    pub name: String,
}

/// How far a backup or a restore has come, for the progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferStep {
    pub done: usize,
    pub total: usize,
}

/// What listening to a patch of the library did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Audition {
    /// The synth plays the patch, and the panel shows it.
    Played,
    /// Nothing yet: the temporary patch has changes that listening would
    /// replace, so the owner is asked first.
    Changed,
}

/// The temporary patch's name and the current patch, for the patch bar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchInfoView {
    pub name: String,
    pub current: Option<PatchChoice>,
}

impl PatchInfoView {
    fn of(info: PatchInfo) -> Self {
        Self {
            name: info.name,
            current: info.current.map(PatchChoice::of),
        }
    }
}

/// A parameter, as the frontend names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamKey {
    pub block: Block,
    pub param: String,
}

/// What the frontend needs to show a parameter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParamInfo {
    pub block: Block,
    pub param: &'static str,
    pub name: &'static str,
    pub min: u16,
    pub max: u16,
    /// How the panel shows each value from `min` to `max`.
    pub labels: Vec<String>,
}

impl ParamInfo {
    fn of(block: Block, param: &'static Param) -> Self {
        Self {
            block,
            param: param.id,
            name: param.name,
            min: param.min,
            max: param.max,
            labels: (param.min..=param.max)
                .map(|value| param.format(value))
                .collect(),
        }
    }
}

/// The values the editor knows of the temporary patch, its name and the
/// current patch, whether it was changed, and where their changes go.
struct PatchBoard {
    values: Mutex<Vec<ParamValue>>,
    info: Mutex<Option<PatchInfoView>>,
    /// Whether the patch was changed since it was read, written to a user
    /// slot or saved in the library. Listening to another patch would
    /// replace those changes.
    edited: AtomicBool,
    /// Whether a patch of the library was played through the temporary
    /// patch since it was read, so that it is no longer the patch the synth
    /// shows.
    played: AtomicBool,
    /// The randomizer's steps since the patch was read.
    history: Mutex<History<Step>>,
    /// The pattern editor's steps since the patch was read.
    patterns: Mutex<History<PatternStep>>,
    /// The morph's A and B, once loaded.
    morph: Mutex<Option<Morph>>,
    publish: Box<dyn Fn(&PatchUpdate) + Send + Sync>,
}

impl PatchBoard {
    fn publish(&self, update: PatchUpdate) {
        {
            let mut values = lock(&self.values);
            match &update {
                PatchUpdate::Loaded { values: all } => {
                    values.clone_from(all);
                    self.forget_changes();
                    // Another patch, or the same one read again: the steps
                    // belong to the patch they started from.
                    self.forget_steps();
                }
                PatchUpdate::Info(info) => *lock(&self.info) = Some(info.clone()),
                PatchUpdate::Unreadable => {
                    values.clear();
                    *lock(&self.info) = None;
                    self.forget_changes();
                    self.forget_steps();
                }
                PatchUpdate::Stepped { values: all } => {
                    values.clone_from(all);
                    self.edited.store(true, Ordering::SeqCst);
                }
                PatchUpdate::Changed { values: changed } => {
                    for value in changed {
                        remember(&mut values, *value);
                    }
                    if changed.iter().any(|value| in_patch(value.block)) {
                        self.edited.store(true, Ordering::SeqCst);
                    }
                }
            }
        }
        (self.publish)(&update);
    }

    /// Remembers a value the editor sent itself.
    fn remember(&self, value: ParamValue) {
        remember(&mut lock(&self.values), value);
        if in_patch(value.block) {
            self.edited.store(true, Ordering::SeqCst);
        }
    }

    /// Remembers a name the editor gave the patch itself.
    fn rename(&self, name: &str) {
        if let Some(info) = lock(&self.info).as_mut() {
            info.name = name.to_string();
        }
        self.edited.store(true, Ordering::SeqCst);
    }

    fn clear(&self) {
        lock(&self.values).clear();
        *lock(&self.info) = None;
        self.forget_changes();
        self.forget_steps();
        self.forget_morph();
    }

    /// Empties the histories of the randomizer and the pattern editor. A
    /// morph's move then starts again from the patch the panel shows.
    fn forget_steps(&self) {
        lock(&self.history).clear();
        lock(&self.patterns).clear();
        if let Some(morph) = lock(&self.morph).as_mut() {
            morph.segment = None;
        }
    }

    /// Forgets the morph's A and B.
    fn forget_morph(&self) {
        *lock(&self.morph) = None;
    }

    fn morphing(&self) -> MutexGuard<'_, Option<Morph>> {
        lock(&self.morph)
    }

    fn steps(&self) -> MutexGuard<'_, History<Step>> {
        lock(&self.history)
    }

    fn pattern_steps(&self) -> MutexGuard<'_, History<PatternStep>> {
        lock(&self.patterns)
    }

    /// The patch was read: it is the one the synth chose, unchanged.
    fn forget_changes(&self) {
        self.edited.store(false, Ordering::SeqCst);
        self.played.store(false, Ordering::SeqCst);
    }

    fn edited(&self) -> bool {
        self.edited.load(Ordering::SeqCst)
    }

    /// A user slot or the library holds the patch with its changes now.
    fn mark_saved(&self) {
        self.edited.store(false, Ordering::SeqCst);
    }

    /// A patch of the library was played through the temporary patch.
    fn mark_played(&self) {
        self.played.store(true, Ordering::SeqCst);
    }

    /// The patch the synth chose, which the temporary patch was read from.
    /// `None` after a patch of the library was played through it, or while
    /// the editor does not know.
    fn origin(&self) -> Option<PatchNumber> {
        if self.played.load(Ordering::SeqCst) {
            return None;
        }
        self.info()
            .and_then(|info| info.current)
            .and_then(PatchChoice::patch)
    }

    fn values(&self) -> Vec<ParamValue> {
        lock(&self.values).clone()
    }

    fn info(&self) -> Option<PatchInfoView> {
        lock(&self.info).clone()
    }
}

fn remember(values: &mut Vec<ParamValue>, value: ParamValue) {
    match values
        .iter_mut()
        .find(|known| known.block == value.block && known.param == value.param)
    {
        Some(known) => known.value = value.value,
        None => values.push(value),
    }
}

/// Whether the block is part of the patch, unlike the audio filter and
/// System Common.
fn in_patch(block: Block) -> bool {
    block.patch_block().is_some()
}

/// Where the temporary patch comes from, in words, for the library: the
/// patch the synth chose, if the editor knows it, and whether it was
/// changed since.
fn current_source(origin: Option<PatchNumber>, edited: bool) -> String {
    let origin = origin.map_or_else(
        || "temporary patch".to_string(),
        |number| number.to_string(),
    );
    if edited {
        format!("SH-201, {origin}, edited")
    } else {
        format!("SH-201, {origin}")
    }
}

/// A session, and where it leads.
struct Running {
    target: Target,
    session: Session,
}

/// The app's connection to the SH-201: at most one session at a time.
pub struct Connection {
    /// Held while connecting or disconnecting, so those take turns.
    session: Mutex<Option<Running>>,
    board: Arc<Board>,
    patch: Arc<PatchBoard>,
    /// Held through a randomizer's step, so that steps and their history
    /// take turns.
    stepping: Mutex<()>,
    emulator: EmulatorHandle,
    audio: Arc<Audio>,
}

/// An open way to the synth.
struct Opened {
    transport: Box<dyn MidiTransport + Send>,
    /// Its sound, where the editor carries it.
    synth: Option<Synth>,
}

impl Connection {
    /// `publish_status` gets every status change, `publish_patch` every
    /// update of the temporary patch, and `publish_audio` every update of
    /// the sound.
    pub fn new(
        publish_status: impl Fn(&StatusUpdate) + Send + Sync + 'static,
        publish_patch: impl Fn(&PatchUpdate) + Send + Sync + 'static,
        publish_audio: impl Fn(&AudioUpdate) + Send + Sync + 'static,
    ) -> Self {
        Self {
            session: Mutex::new(None),
            board: Arc::new(Board {
                latest: Mutex::new(StatusUpdate::default()),
                publish: Box::new(publish_status),
            }),
            patch: Arc::new(PatchBoard {
                values: Mutex::new(Vec::new()),
                info: Mutex::new(None),
                edited: AtomicBool::new(false),
                played: AtomicBool::new(false),
                history: Mutex::new(History::default()),
                patterns: Mutex::new(History::default()),
                morph: Mutex::new(None),
                publish: Box::new(publish_patch),
            }),
            stepping: Mutex::new(()),
            emulator: EmulatorHandle::default(),
            audio: Arc::new(Audio::new(publish_audio)),
        }
    }

    /// The synth's sound, which comes and goes with the connection.
    pub fn audio(&self) -> &Audio {
        &self.audio
    }

    /// The ways to reach an SH-201 right now: USB on Windows, the MIDI ports
    /// that have an input and an output with the same name (those with
    /// "SH-201" in their name first), and the emulator when it is enabled.
    pub fn options(&self) -> Vec<ConnectionOption> {
        let mut targets = Vec::new();
        if cfg!(windows) {
            targets.push(Target::Usb);
        }
        if let Ok(names) = MidirTransport::port_names() {
            let mut ports: Vec<&String> = names
                .inputs
                .iter()
                .filter(|name| names.outputs.contains(name) && !name.starts_with(MIDI_THROUGH))
                .collect();
            ports.sort_by_key(|name| !name.contains("SH-201"));
            targets.extend(ports.into_iter().map(|name| Target::Midi(name.clone())));
        }
        if emulator_enabled() {
            targets.push(Target::Emulator);
        }
        targets
            .iter()
            .map(|target| ConnectionOption {
                id: target.id(),
                label: target.label(),
            })
            .collect()
    }

    /// Ends any session, then connects through the option `id` and checks
    /// the identity. When nothing answers, that takes two seconds.
    pub fn connect(&self, id: &str) -> StatusUpdate {
        let mut session = lock(&self.session);
        // The sound first: it shares the open device with the session.
        self.audio.detach();
        if let Some(previous) = session.take() {
            previous.session.stop();
        }
        let Some(target) = Target::from_id(id) else {
            let error = SessionError::Transport(TransportError::PortNotFound(id.to_string()));
            return self.board.set(error.status());
        };
        self.board.set(Status::Connecting {
            connection: target.label(),
        });
        self.patch.clear();
        let board = Arc::clone(&self.board);
        let patch = Arc::clone(&self.patch);
        let audio = Arc::clone(&self.audio);
        let started = self.open(&target).and_then(|Opened { transport, synth }| {
            let session =
                Session::start(transport, target.label(), Timing::default(), move |event| {
                    match event {
                        SessionEvent::Status(status) => {
                            // MIDI ended by itself, so the synth is gone. The
                            // sound lets go of it before anyone connects again.
                            if matches!(status, Status::Failed { .. }) {
                                audio.detach();
                            }
                            board.set(status);
                        }
                        SessionEvent::Patch(values) => {
                            patch.publish(PatchUpdate::Loaded { values })
                        }
                        SessionEvent::PatchInfo(info) => {
                            patch.publish(PatchUpdate::Info(PatchInfoView::of(info)));
                        }
                        SessionEvent::PatchUnreadable => patch.publish(PatchUpdate::Unreadable),
                        SessionEvent::Changed(values) => {
                            patch.publish(PatchUpdate::Changed { values });
                        }
                        SessionEvent::Stepped(values) => {
                            patch.publish(PatchUpdate::Stepped { values });
                        }
                    }
                })?;
            Ok((session, synth))
        });
        match started {
            Ok((started, synth)) => {
                if let Some(synth) = synth {
                    self.audio.attach(synth, target == Target::Emulator);
                    // It may have been unplugged just before that.
                    if matches!(self.board.latest().status, Status::Failed { .. }) {
                        self.audio.detach();
                    }
                }
                *session = Some(Running {
                    target,
                    session: started,
                });
                self.board.latest()
            }
            Err(error) => self.board.set(error.status()),
        }
    }

    /// Ends the session, if any.
    pub fn disconnect(&self) -> StatusUpdate {
        let mut session = lock(&self.session);
        self.audio.detach();
        if let Some(previous) = session.take() {
            previous.session.stop();
        }
        self.patch.forget_steps();
        self.patch.forget_morph();
        self.board.set(Status::Disconnected)
    }

    /// Ends a session over USB, before the undo of the USB setup: Windows
    /// cannot remove a device that the editor holds open. Any other session
    /// stays. Says whether a session ended.
    pub fn end_usb_session(&self) -> bool {
        self.disconnect_from(&Target::Usb)
    }

    /// Ends the session if it leads to `target`, and says whether it did.
    /// The transport is closed once this returns.
    fn disconnect_from(&self, target: &Target) -> bool {
        let mut session = lock(&self.session);
        match session.take_if(|running| running.target == *target) {
            Some(previous) => {
                self.audio.detach();
                previous.session.stop();
                self.patch.forget_steps();
                self.patch.forget_morph();
                self.board.set(Status::Disconnected);
                true
            }
            None => false,
        }
    }

    pub fn status(&self) -> StatusUpdate {
        self.board.latest()
    }

    /// Makes the emulator act as if its cable was pulled.
    pub fn unplug_emulator(&self) {
        self.emulator.unplug();
    }

    /// Makes the emulator leave requests for System Common unanswered, or
    /// answer them again.
    pub fn emulator_ignore_system(&self, ignore: bool) {
        self.emulator.ignore_system_requests(ignore);
    }

    /// Sends a parameter of the temporary patch to the synth. It is refused
    /// when no session runs, the parameter is unknown, or the value is out of
    /// range. It never waits for a connection attempt to finish, because the
    /// frontend calls it on the main thread while a knob is dragged.
    pub fn set_param(&self, block: Block, id: &str, value: u16) -> Result<(), String> {
        let param = params::lookup(block, id)
            .ok_or_else(|| format!("{block:?} has no parameter {id:?}"))?;
        if !self.with_session(|session| session.set(block, param, value))? {
            return Err(format!("{value} does not fit {id}, or the session ended"));
        }
        self.patch.remember(ParamValue {
            block,
            param: param.id,
            value,
        });
        Ok(())
    }

    /// Renames the temporary patch: printable ASCII, at most 12 characters.
    pub fn set_patch_name(&self, name: &str) -> Result<(), String> {
        if !self.with_session(|session| session.set_name(name))? {
            return Err(format!(
                "{name:?} is not a name of at most 12 printable ASCII characters, or the session ended"
            ));
        }
        self.patch.rename(name);
        Ok(())
    }

    /// Chooses a patch on the synth with Bank Select and a Program Change.
    /// The editor then reads it.
    pub fn choose_patch(&self, choice: PatchChoice) -> Result<(), String> {
        let patch = choice
            .patch()
            .ok_or_else(|| format!("there is no patch {choice:?}"))?;
        if self.with_session(|session| session.choose(patch))? {
            Ok(())
        } else {
            Err("the session ended".to_string())
        }
    }

    /// Stores the temporary patch in user slot `bank` (0–3 for A–D),
    /// `number` (1–8), and checks it by reading it back. This takes a few
    /// seconds, so it is called off the main thread.
    pub fn write_patch(&self, bank: u8, number: u8) -> Result<(), String> {
        let slot = user_slot(bank, number)?;
        let answer = self.with_session(|session| session.store(slot))?;
        match answer.recv_timeout(STORE_TIMEOUT) {
            Ok(stored) => {
                stored.map_err(|error| error.to_string())?;
                self.patch.mark_saved();
                self.patch.forget_steps();
                Ok(())
            }
            Err(_) => Err("the SH-201 did not finish the write".to_string()),
        }
    }

    /// Whether the temporary patch was changed since it was read, written
    /// to a user slot or saved in the library. The app learns it from
    /// [`Connection::audition`].
    #[cfg(test)]
    fn patch_edited(&self) -> bool {
        self.patch.edited()
    }

    /// Plays a patch through the temporary patch, which the panel then
    /// shows. A temporary patch with changes is left alone, and the answer
    /// is [`Audition::Changed`], unless `replace_edits` says the owner
    /// agreed to lose them.
    pub fn audition(&self, patch: Patch, replace_edits: bool) -> Result<Audition, String> {
        let answer = self.with_session(|session| {
            (replace_edits || !self.patch.edited()).then(|| session.audition(patch))
        })?;
        let Some(answer) = answer else {
            return Ok(Audition::Changed);
        };
        match answer.recv_timeout(STORE_TIMEOUT) {
            Ok(played) => {
                // Written, so no longer the patch the synth shows.
                self.patch.mark_played();
                played
                    .map(|()| Audition::Played)
                    .map_err(|error| error.to_string())
            }
            Err(_) => Err("the SH-201 did not finish playing the patch".to_string()),
        }
    }

    /// The temporary patch as the synth holds it, read after the queued
    /// writes.
    fn read_current(&self) -> Result<Patch, String> {
        let answer = self.with_session(Session::read_temporary)?;
        match answer.recv_timeout(STORE_TIMEOUT) {
            Ok(read) => read.map_err(|error| error.to_string()),
            Err(_) => Err("the SH-201 did not send the patch".to_string()),
        }
    }

    /// Saves the temporary patch in the library at `folder`, read fresh so
    /// that the library gets what the synth plays. A patch the library has
    /// already is skipped. Either way, the library holds the changes then.
    pub fn save_current(&self, folder: &Path, now: SystemTime) -> Result<library::Added, String> {
        let source = current_source(self.patch.origin(), self.patch.edited());
        let patch = self.read_current()?;
        let new = library::NewPatch {
            patch,
            source,
            tags: Vec::new(),
        };
        let added = library::add(folder, vec![new], now)?;
        self.patch.mark_saved();
        Ok(added)
    }

    /// Reads the chosen user slots, one RQ1 each, and adds their patches to
    /// the library at `folder`. `on_step` hears of each patch read.
    pub fn add_user_patches(
        &self,
        folder: &Path,
        slots: &[UserSlot],
        now: SystemTime,
        on_step: impl Fn(usize, usize),
    ) -> Result<library::Added, String> {
        let chosen = chosen_slots(slots)?;
        if chosen.is_empty() {
            return Err("no user slot was chosen".to_string());
        }
        let progress = self.with_session(|session| session.read_user(chosen))?;
        let patches = follow(&progress, on_step)?
            .into_iter()
            .map(|(slot, patch)| library::NewPatch {
                patch,
                source: format!("SH-201, {}", PatchNumber::from_user(slot)),
                tags: Vec::new(),
            })
            .collect();
        library::add(folder, patches, now)
    }

    /// The name of the patch in user slot `bank`, `number`, read from the
    /// synth; `None` if it did not answer.
    pub fn user_patch_name(&self, bank: u8, number: u8) -> Result<Option<String>, String> {
        let slot = user_slot(bank, number)?;
        let answer = self.with_session(|session| session.read_name(slot))?;
        Ok(answer.recv_timeout(NAME_TIMEOUT).ok().flatten())
    }

    /// The temporary patch's name and the current patch, once read.
    pub fn patch_info(&self) -> Option<PatchInfoView> {
        self.patch.info()
    }

    /// Reads every user patch and saves them as `<name>.syx` in `folder`.
    /// `on_step` hears of each patch read. Returns the file's path.
    pub fn back_up(
        &self,
        folder: &Path,
        name: &str,
        on_step: impl Fn(usize, usize),
    ) -> Result<String, String> {
        let progress = self.with_session(Session::back_up)?;
        let patches = follow(&progress, on_step)?;
        backup::save(folder, name, &patches).map(|path| path.to_string_lossy().into_owned())
    }

    /// The slots of a backup file and the names of their patches, to choose
    /// what to restore.
    pub fn backup_contents(path: &Path) -> Result<Vec<SlotName>, String> {
        Ok(backup::load(path)?
            .iter()
            .map(|(slot, patch)| {
                let number = PatchNumber::from_user(*slot);
                SlotName {
                    bank: number.bank(),
                    number: number.number(),
                    name: patch.name(),
                }
            })
            .collect())
    }

    /// Writes the chosen slots of a backup file to the synth at `pace`, and
    /// reads each back to check it. `on_step` hears of each slot done.
    pub fn restore(
        &self,
        path: &Path,
        slots: &[UserSlot],
        pace: Pace,
        on_step: impl Fn(usize, usize),
    ) -> Result<(), String> {
        let chosen = chosen_slots(slots)?;
        let mut patches = backup::load(path)?;
        patches.retain(|slot, _| chosen.contains(slot));
        if patches.is_empty() {
            return Err("none of the chosen slots is in the backup".to_string());
        }
        let progress = self.with_session(|session| session.restore(patches, pace))?;
        self.patch.forget_steps();
        follow(&progress, on_step)
    }

    /// The sections the randomizer can lock, in the panel's order.
    pub fn random_sections() -> Vec<SectionView> {
        random::sections().iter().map(SectionView::of).collect()
    }

    /// A random patch from `seed`, with the sections in `locked` kept, to
    /// the temporary patch. It is one step for Undo.
    pub fn random_patch(&self, locked: &[String], seed: u64) -> Result<HistoryView, String> {
        let locks = locks(locked)?;
        self.new_step(move |patch| random::random_patch(patch, &locks, &mut Rng::new(seed)))
    }

    /// A variation of the temporary patch from `seed`, by `amount` (1–100
    /// %), with the sections in `locked` kept. It is one step for Undo.
    pub fn vary_patch(
        &self,
        locked: &[String],
        amount: u8,
        seed: u64,
    ) -> Result<HistoryView, String> {
        if !(1..=100).contains(&amount) {
            return Err(format!("the amount must be 1 to 100 %, not {amount}"));
        }
        let locks = locks(locked)?;
        self.new_step(move |patch| random::vary(patch, &locks, amount, &mut Rng::new(seed)))
    }

    /// Writes the patch from before the last step back. The arpeggio
    /// patterns stay as they are: the randomizer never changes them, and the
    /// pattern editor has a history of its own.
    pub fn random_undo(&self) -> Result<HistoryView, String> {
        let _turn = lock(&self.stepping);
        let before = self.patch.steps().to_undo().map(|step| step.before.clone());
        let before = before.ok_or("there is nothing to undo")?;
        self.write_step(move |current| pattern::keep_patterns(before, current))?;
        let mut steps = self.patch.steps();
        steps.undone();
        Ok(steps.view())
    }

    /// Writes the result of the last step undone again, keeping the
    /// arpeggio patterns as they are.
    pub fn random_redo(&self) -> Result<HistoryView, String> {
        let _turn = lock(&self.stepping);
        let after = self.patch.steps().to_redo().map(|step| step.after.clone());
        let after = after.ok_or("there is nothing to redo")?;
        self.write_step(move |current| pattern::keep_patterns(after, current))?;
        let mut steps = self.patch.steps();
        steps.redone();
        Ok(steps.view())
    }

    /// How many steps can be undone and redone.
    pub fn random_history(&self) -> HistoryView {
        self.patch.steps().view()
    }

    /// Sets one value of arpeggio pattern `note` (1–16): its Original Note
    /// for `index` 0, or Step 1 to 32. It goes out through the paced write
    /// queue, as a knob's does. The sets of one `gesture`, a drag from press
    /// to release, make one step for Undo. It never waits for the synth,
    /// because the frontend calls it while a cell is dragged.
    pub fn pattern_set(
        &self,
        note: u8,
        index: u8,
        value: u16,
        gesture: u32,
    ) -> Result<HistoryView, String> {
        let block = PatternNote::new(note)
            .map(Block::Pattern)
            .ok_or_else(|| format!("there is no pattern for note {note}"))?;
        let param = match index {
            0 => Some(core_params::pattern::original_note()),
            step => core_params::pattern::step_param(usize::from(step)),
        }
        .ok_or_else(|| format!("there is no step {index}"))?;
        let before =
            pattern::grid_of(&self.patch.values()).ok_or("the patterns are not known yet")?;
        self.set_param(block, param.id, value)?;
        let after = pattern::grid_of(&self.patch.values()).unwrap_or(before);
        let mut steps = self.patch.pattern_steps();
        let going_on = steps.view().redo == 0
            && steps
                .to_undo()
                .is_some_and(|step| step.gesture == Some(gesture));
        match steps.last_mut() {
            Some(step) if going_on => step.after = after,
            _ if before == after => {}
            _ => steps.push(PatternStep {
                before,
                after,
                gesture: Some(gesture),
            }),
        }
        Ok(steps.view())
    }

    /// A tool of the PATTERN window: it changes the patterns, and End Step
    /// for a starting pattern, and writes the changed blocks as a
    /// randomizer's step does. `seed` makes a random pattern. It is one step
    /// for Undo.
    pub fn pattern_tool(&self, tool: pattern::Tool, seed: u64) -> Result<HistoryView, String> {
        let tool = tool.check()?;
        let _turn = lock(&self.stepping);
        let step = self.write_step(move |current| {
            pattern::with_grid(current, &tool.apply(&Grid::of(current), seed))
        })?;
        let mut steps = self.patch.pattern_steps();
        steps.push(PatternStep {
            before: Grid::of(&step.before),
            after: Grid::of(&step.after),
            gesture: None,
        });
        Ok(steps.view())
    }

    /// Writes the patterns from before the last pattern step back. The rest
    /// of the patch stays as it is.
    pub fn pattern_undo(&self) -> Result<HistoryView, String> {
        let _turn = lock(&self.stepping);
        let before = self.patch.pattern_steps().to_undo().map(|step| step.before);
        let before = before.ok_or("there is nothing to undo")?;
        self.write_step(move |current| pattern::with_grid(current, &before))?;
        let mut steps = self.patch.pattern_steps();
        steps.undone();
        Ok(steps.view())
    }

    /// Writes the patterns of the last pattern step undone again.
    pub fn pattern_redo(&self) -> Result<HistoryView, String> {
        let _turn = lock(&self.stepping);
        let after = self.patch.pattern_steps().to_redo().map(|step| step.after);
        let after = after.ok_or("there is nothing to redo")?;
        self.write_step(move |current| pattern::with_grid(current, &after))?;
        let mut steps = self.patch.pattern_steps();
        steps.redone();
        Ok(steps.view())
    }

    /// How many pattern steps can be undone and redone.
    pub fn pattern_history(&self) -> HistoryView {
        self.patch.pattern_steps().view()
    }

    /// Loads a morph's A and B: the temporary patch, a patch of the library
    /// in `library`, or a user slot read from the synth. Gives their names.
    pub fn morph_begin(
        &self,
        a: &MorphSource,
        b: &MorphSource,
        library: &Path,
    ) -> Result<MorphNames, String> {
        let a = self.morph_source(a, library)?;
        let b = self.morph_source(b, library)?;
        let names = MorphNames {
            a: a.name(),
            b: b.name(),
        };
        *self.patch.morphing() = Some(Morph {
            a,
            b,
            segment: None,
        });
        Ok(names)
    }

    fn morph_source(&self, source: &MorphSource, library: &Path) -> Result<Patch, String> {
        match source {
            MorphSource::Current => self.read_current(),
            MorphSource::Library { id } => library::load(library, id),
            MorphSource::User { bank, number } => {
                let slot = user_slot(*bank, *number)?;
                let progress = self.with_session(|session| session.read_user([slot].into()))?;
                follow(&progress, |_, _| {})?
                    .remove(&slot)
                    .ok_or_else(|| "the user slot was not read".to_string())
            }
        }
    }

    /// Moves the morph's slider to `position` (0–100 %), with the sections
    /// in `locked` kept. Only the parameters that change since the last
    /// position go out, through the paced write queue, as a knob's do; the
    /// panel hears of them. The first move starts from the patch the panel
    /// shows. It never waits for the synth, because the frontend calls it on
    /// the main thread while the slider is dragged.
    pub fn morph_to(&self, position: u8, locked: &[String]) -> Result<(), String> {
        if position > 100 {
            return Err(format!("the position must be 0 to 100 %, not {position}"));
        }
        let locks = locks(locked)?;
        let starting = self
            .patch
            .morphing()
            .as_ref()
            .ok_or("choose A and B first")?
            .segment
            .is_none();
        // Asked without the morph's lock, which a read of the patch takes.
        let mirror = if starting {
            let answer = self.with_session(Session::mirror)?;
            let mirror = answer.recv_timeout(MIRROR_TIMEOUT).ok().flatten();
            Some(mirror.ok_or("the patch is not known yet")?)
        } else {
            None
        };
        let (changed, name) = {
            let mut morphing = self.patch.morphing();
            let morph = morphing.as_mut().ok_or("choose A and B first")?;
            if morph.segment.is_none() {
                // The patch was read again meanwhile: the next move starts.
                let start = mirror.ok_or("the patch changed; move the slider again")?;
                morph.segment = Some(Segment {
                    last: start.clone(),
                    start,
                });
            }
            let segment = morph
                .segment
                .as_mut()
                .ok_or("the patch changed; move the slider again")?;
            let next = random::morph(&segment.start, &morph.a, &morph.b, &locks, position);
            let changed = differences(&segment.last, &next);
            let name = (next.name() != segment.last.name()).then(|| next.name());
            for value in &changed {
                if let Some(param) = params::lookup(value.block, value.param) {
                    self.with_session(|session| session.set(value.block, param, value.value))?;
                }
            }
            if let Some(name) = &name {
                self.with_session(|session| session.set_name(name))?;
            }
            segment.last = next;
            (changed, name)
        };
        if let Some(name) = name {
            self.patch.rename(&name);
        }
        if !changed.is_empty() {
            self.patch.publish(PatchUpdate::Changed { values: changed });
        }
        Ok(())
    }

    /// The slider was let go: the morph since it started to move becomes
    /// one step, once the queued writes have gone out and the patch is read
    /// back. Without a move, nothing happens.
    pub fn morph_end(&self) -> Result<HistoryView, String> {
        let _turn = lock(&self.stepping);
        let start = self
            .patch
            .morphing()
            .as_mut()
            .and_then(|morph| morph.segment.take())
            .map(|segment| segment.start);
        let Some(start) = start else {
            return Ok(self.random_history());
        };
        // Records what the synth holds, knobs turned meanwhile included.
        let step = self.write_step(Patch::clone)?;
        let mut steps = self.patch.steps();
        steps.push(Step {
            before: start,
            after: step.after,
        });
        Ok(steps.view())
    }

    /// Makes a step and records it.
    fn new_step(
        &self,
        change: impl FnOnce(&Patch) -> Patch + Send + 'static,
    ) -> Result<HistoryView, String> {
        let _turn = lock(&self.stepping);
        let step = self.write_step(change)?;
        let mut steps = self.patch.steps();
        steps.push(step);
        Ok(steps.view())
    }

    /// Writes a step to the temporary patch and waits until it is read back.
    fn write_step(
        &self,
        change: impl FnOnce(&Patch) -> Patch + Send + 'static,
    ) -> Result<Step, String> {
        let answer = self.with_session(|session| session.step(change))?;
        match answer.recv_timeout(STORE_TIMEOUT) {
            Ok(step) => step.map_err(|error| error.to_string()),
            Err(_) => Err("the SH-201 did not finish the step".to_string()),
        }
    }

    /// Writes a patch to user slot `bank` (0–3 for A–D), `number` (1–8), and
    /// reads it back to check it, as a restore of one slot does, at the
    /// restore's pace.
    pub fn send_to_slot(&self, patch: Patch, bank: u8, number: u8) -> Result<(), String> {
        let slot = user_slot(bank, number)?;
        let patches = BTreeMap::from([(slot, patch)]);
        let progress = self.with_session(|session| session.restore(patches, Pace::default()))?;
        follow(&progress, |_, _| {})
    }

    /// The same connection, with another emulator, such as a faster one.
    #[cfg(test)]
    fn with_emulator(mut self, emulator: EmulatorHandle) -> Self {
        self.emulator = emulator;
        self
    }

    /// Runs `work` with the session. It never waits for a connection attempt
    /// to finish, because the frontend calls on the main thread.
    fn with_session<T>(&self, work: impl FnOnce(&Session) -> T) -> Result<T, String> {
        let session = match self.session.try_lock() {
            Ok(session) => session,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => return Err("the connection is changing".to_string()),
        };
        let running = session.as_ref().ok_or("not connected")?;
        Ok(work(&running.session))
    }

    /// The values the editor knows of the temporary patch.
    pub fn patch_values(&self) -> Vec<ParamValue> {
        self.patch.values()
    }

    /// Names, ranges and value labels of parameters. Unknown ones are left
    /// out.
    pub fn param_info(keys: &[ParamKey]) -> Vec<ParamInfo> {
        keys.iter()
            .filter_map(|key| {
                params::lookup(key.block, &key.param).map(|param| ParamInfo::of(key.block, param))
            })
            .collect()
    }

    /// Names, ranges and value labels of every parameter of a block, in the
    /// order of its table.
    pub fn block_info(block: Block) -> Vec<ParamInfo> {
        block
            .table()
            .iter()
            .map(|param| ParamInfo::of(block, param))
            .collect()
    }

    /// Moves a control on the emulated panel, for the smoke test.
    pub fn emulator_panel_change(&self, block: Block, id: &str, value: u16) -> Result<(), String> {
        let param = params::lookup(block, id)
            .ok_or_else(|| format!("{block:?} has no parameter {id:?}"))?;
        let out_of_range = || format!("{value} is out of range for {id}");
        match (block, block.patch_block()) {
            (Block::AudioFilter, _) => self
                .emulator
                .audio_filter_change(param, value)
                .then_some(())
                .ok_or_else(out_of_range),
            (Block::System, _) => self
                .emulator
                .system_change(param, value)
                .then_some(())
                .ok_or_else(out_of_range),
            (_, Some(patch_block)) => self
                .emulator
                .panel_change(patch_block, param, value)
                .map_err(|error| error.to_string()),
            (_, None) => Err(format!("{block:?} is not on the emulated panel")),
        }
    }

    /// A value in the emulator's temporary patch, audio filter or System
    /// Common, for the smoke test.
    pub fn emulator_value(&self, block: Block, id: &str) -> Option<u16> {
        let param = params::lookup(block, id)?;
        match (block, block.patch_block()) {
            (Block::AudioFilter, _) => self.emulator.audio_filter().get(param),
            (Block::System, _) => self.emulator.system().get(param),
            (_, Some(patch_block)) => self.emulator.value(patch_block, param),
            (_, None) => None,
        }
    }

    /// Chooses user patch `number` (1–32) on the emulated panel, for the
    /// smoke test.
    pub fn emulator_choose_patch(&self, number: u8) -> Result<(), String> {
        let patch = UserPatch::new(number).ok_or_else(|| format!("no user patch {number}"))?;
        self.emulator.choose_patch(patch);
        Ok(())
    }

    /// The name of user patch `number` (1–32) in the emulator, for the smoke
    /// test.
    pub fn emulator_user_patch_name(&self, number: u8) -> Option<String> {
        let patch = UserPatch::new(number)?;
        Some(self.emulator.patch(PatchSlot::User(patch)).name())
    }

    /// Names user patch `number` (1–32) in the emulator, to set up the smoke
    /// test.
    pub fn emulator_name_user_patch(&self, number: u8, name: &str) -> Result<(), String> {
        let slot = PatchSlot::User(
            UserPatch::new(number).ok_or_else(|| format!("no user patch {number}"))?,
        );
        let mut patch = self.emulator.patch(slot);
        patch.set_name(name).map_err(|error| error.to_string())?;
        self.emulator.set_patch(slot, patch);
        Ok(())
    }

    fn open(&self, target: &Target) -> Result<Opened, SessionError> {
        Ok(match target {
            Target::Usb => open_usb()?,
            Target::Midi(port) => Opened {
                transport: Box::new(MidirTransport::open(port, port)?),
                synth: None,
            },
            Target::Emulator => Opened {
                transport: Box::new(self.emulator.connect()),
                synth: Some(audio::emulated_synth()),
            },
        })
    }
}

/// The SH-201 over WinUSB.
#[cfg(windows)]
fn open_usb() -> Result<Opened, SessionError> {
    match UsbMidiTransport::open_shared() {
        Ok((transport, device)) => Ok(Opened {
            transport: Box::new(transport),
            synth: Some(audio::usb_synth(device)),
        }),
        Err(TransportError::PortNotFound(_)) => Err(usb_not_found()),
        Err(error) => Err(SessionError::Transport(error)),
    }
}

/// Elsewhere the SH-201 is a MIDI port of the system.
#[cfg(not(windows))]
fn open_usb() -> Result<Opened, SessionError> {
    Err(usb_not_found())
}

/// Why no SH-201 was found. Only one that runs WinUSB can be opened, but
/// Windows' PnP API also shows one without a driver or with another one.
#[cfg(windows)]
fn usb_not_found() -> SessionError {
    win_pnp::present_sh201_nodes().map_or(SessionError::UsbNotFound, |nodes| diagnose(&nodes))
}

#[cfg(not(windows))]
fn usb_not_found() -> SessionError {
    SessionError::UsbNotFound
}

/// Sorts what the PnP API reports about the SH-201's nodes into the reason
/// it could not be opened. A node without a driver comes first, because the
/// setup helps there.
#[cfg_attr(not(windows), allow(dead_code))]
fn diagnose(nodes: &[DeviceNode]) -> SessionError {
    if nodes.iter().any(|node| node.driver == Driver::None) {
        return SessionError::UsbNeedsSetup;
    }
    let other_driver = nodes.iter().find_map(|node| match &node.driver {
        Driver::Other(service) => Some(service.clone()),
        Driver::None | Driver::WinUsb => None,
    });
    if let Some(service) = other_driver {
        return SessionError::UsbOtherDriver(service);
    }
    // What is left runs WinUSB.
    nodes
        .iter()
        .find_map(|node| node.problem)
        .map_or(SessionError::UsbNotFound, SessionError::UsbDeviceProblem)
}

/// Follows a backup or a restore to its end, handing each step to `on_step`.
fn follow<T>(
    progress: &Receiver<Progress<Result<T, TransferError>>>,
    on_step: impl Fn(usize, usize),
) -> Result<T, String> {
    loop {
        match progress.recv_timeout(STEP_TIMEOUT) {
            Ok(Progress::Step { done, total }) => on_step(done, total),
            Ok(Progress::Done(outcome)) => return outcome.map_err(|error| error.to_string()),
            Err(RecvTimeoutError::Timeout) => {
                return Err("the SH-201 stopped answering".to_string());
            }
            Err(RecvTimeoutError::Disconnected) => return Err("the connection ended".to_string()),
        }
    }
}

/// The user slot in `bank` (0–3 for A–D) with `number` (1–8).
fn user_slot(bank: u8, number: u8) -> Result<UserPatch, String> {
    PatchNumber::new(Group::User, bank, number)
        .and_then(PatchNumber::user)
        .ok_or_else(|| format!("there is no user patch in bank {bank}, number {number}"))
}

/// The randomizer's locks, from the ids of the locked sections.
fn locks(locked: &[String]) -> Result<random::Locks, String> {
    let sections = random::sections();
    match locked
        .iter()
        .find(|id| !sections.iter().any(|section| section.id == **id))
    {
        Some(unknown) => Err(format!("there is no section {unknown:?}")),
        None => Ok(random::Locks::new(locked.iter().cloned())),
    }
}

/// The values of the randomizer's sections that differ from `before` in
/// `after`.
fn differences(before: &Patch, after: &Patch) -> Vec<ParamValue> {
    random::sections()
        .into_iter()
        .flat_map(|section| section.params)
        .filter_map(|(block, param)| {
            let value = after.get(block, param)?;
            (before.get(block, param) != Some(value)).then_some(())?;
            Block::of(block).map(|block| ParamValue {
                block,
                param: param.id,
                value,
            })
        })
        .collect()
}

/// A new seed for each random step, from the clock.
fn seed() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| {
            // The low 64 bits of the nanoseconds change fastest.
            (since.as_nanos() & u128::from(u64::MAX)) as u64
        })
}

/// The user patches in the chosen slots.
fn chosen_slots(slots: &[UserSlot]) -> Result<BTreeSet<UserPatch>, String> {
    slots
        .iter()
        .map(|slot| user_slot(slot.bank, slot.number))
        .collect()
}

/// The emulator is offered in debug builds, or when `SH201_EMULATOR` is set.
fn emulator_enabled() -> bool {
    cfg!(debug_assertions) || std::env::var_os("SH201_EMULATOR").is_some()
}

/// A lock that survives a panic in another thread: the data stays usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `work` on a thread that may block, so that waiting for the device
/// holds up neither the main thread nor the async runtime.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&Connection) -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || work(&app.state::<Connection>()))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn connection_options(app: AppHandle) -> Result<Vec<ConnectionOption>, String> {
    blocking(app, Connection::options).await
}

#[tauri::command]
pub async fn connect(app: AppHandle, id: String) -> Result<StatusUpdate, String> {
    blocking(app, move |connection| connection.connect(&id)).await
}

#[tauri::command]
pub async fn disconnect(app: AppHandle) -> Result<StatusUpdate, String> {
    blocking(app, Connection::disconnect).await
}

#[tauri::command]
pub fn connection_status(connection: State<'_, Connection>) -> StatusUpdate {
    connection.status()
}

/// For the smoke test: pretend the emulator's cable was pulled.
#[tauri::command]
pub fn unplug_emulator(connection: State<'_, Connection>) {
    connection.unplug_emulator();
}

/// For the smoke test: make the emulator leave requests for System Common
/// unanswered, or answer them again.
#[tauri::command]
pub fn emulator_ignore_system(connection: State<'_, Connection>, ignore: bool) {
    connection.emulator_ignore_system(ignore);
}

/// A knob moved. Called for every step of a drag; the session sends the
/// newest value of each parameter, paced.
#[tauri::command]
pub fn set_param(
    connection: State<'_, Connection>,
    block: Block,
    param: String,
    value: u16,
) -> Result<(), String> {
    connection.set_param(block, &param, value)
}

/// The patch name was edited. Called for every keystroke; the session sends
/// the newest name, paced.
#[tauri::command]
pub fn set_patch_name(connection: State<'_, Connection>, name: String) -> Result<(), String> {
    connection.set_patch_name(&name)
}

/// GROUP, BANK or NUMBER was pressed: choose that patch on the synth.
#[tauri::command]
pub fn choose_patch(connection: State<'_, Connection>, patch: PatchChoice) -> Result<(), String> {
    connection.choose_patch(patch)
}

/// WRITE, after the confirmation: store the temporary patch in a user slot.
#[tauri::command]
pub async fn write_patch(app: AppHandle, bank: u8, number: u8) -> Result<(), String> {
    blocking(app, move |connection| connection.write_patch(bank, number)).await?
}

/// The name of the patch in a user slot, for the WRITE confirmation.
#[tauri::command]
pub async fn user_patch_name(
    app: AppHandle,
    bank: u8,
    number: u8,
) -> Result<Option<String>, String> {
    blocking(app, move |connection| {
        connection.user_patch_name(bank, number)
    })
    .await?
}

#[tauri::command]
pub fn patch_info(connection: State<'_, Connection>) -> Option<PatchInfoView> {
    connection.patch_info()
}

/// The editor's folder of backups, in the user's documents, or the folder
/// that `SH201_BACKUPS_DIR` names, as the smoke test does.
fn backups_folder(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    if let Some(folder) = std::env::var_os("SH201_BACKUPS_DIR") {
        return Ok(folder.into());
    }
    app.path()
        .document_dir()
        .map(|documents| backup::folder(&documents))
        .map_err(|error| error.to_string())
}

/// The backups in the editor's folder, newest first.
#[tauri::command]
pub fn list_backups(app: AppHandle) -> Result<Vec<backup::BackupFile>, String> {
    Ok(backup::list(&backups_folder(&app)?))
}

/// Backs up the 32 user patches as `<name>.syx` in the editor's folder. Each
/// patch read goes out as the [`TRANSFER_EVENT`] event. Returns the path.
#[tauri::command]
pub async fn back_up(app: AppHandle, name: String) -> Result<String, String> {
    let folder = backups_folder(&app)?;
    let steps = app.clone();
    blocking(app, move |connection| {
        connection.back_up(&folder, &name, |done, total| {
            let _ignored = steps.emit(TRANSFER_EVENT, TransferStep { done, total });
        })
    })
    .await?
}

/// The slots of a backup file, with the names of their patches.
#[tauri::command]
pub fn backup_contents(path: String) -> Result<Vec<SlotName>, String> {
    Connection::backup_contents(Path::new(&path))
}

/// Restores the chosen slots of a backup file, `message_gap` and
/// `patch_gap` milliseconds apart. Each slot done goes out as the
/// [`TRANSFER_EVENT`] event.
#[tauri::command]
pub async fn restore(
    app: AppHandle,
    path: String,
    slots: Vec<UserSlot>,
    message_gap: u64,
    patch_gap: u64,
) -> Result<(), String> {
    if !(1..=1000).contains(&message_gap) || !(1..=5000).contains(&patch_gap) {
        return Err(
            "the pauses must be 1 to 1000 ms between messages and 1 to 5000 ms between patches"
                .to_string(),
        );
    }
    let pace = Pace {
        message_gap: Duration::from_millis(message_gap),
        patch_gap: Duration::from_millis(patch_gap),
    };
    let steps = app.clone();
    blocking(app, move |connection| {
        connection.restore(Path::new(&path), &slots, pace, |done, total| {
            let _ignored = steps.emit(TRANSFER_EVENT, TransferStep { done, total });
        })
    })
    .await?
}

/// Opens the editor's folder of backups in the file manager, creating it if
/// need be.
#[tauri::command]
pub fn open_backups_folder(app: AppHandle) -> Result<(), String> {
    open_folder(&backups_folder(&app)?)
}

/// Opens a folder in the file manager, creating it if need be.
fn open_folder(folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    open_with_system(folder)
}

/// Hands a folder to the file manager, or a web address to the browser:
/// through Explorer on Windows, and xdg-open on Linux.
pub(crate) fn open_with_system(target: impl AsRef<OsStr>) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    let mut opener = std::process::Command::new(program)
        .arg(target)
        .spawn()
        .map_err(|error| error.to_string())?;
    // Waited for on a thread of its own, so that it leaves no zombie
    // process on Linux. Explorer's exit code says nothing about success.
    std::thread::spawn(move || {
        let _ignored = opener.wait();
    });
    Ok(())
}

/// The library's folder, in the editor's app data folder, or the folder
/// that `SH201_LIBRARY_DIR` names, as the smoke test does.
fn library_folder(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os("SH201_LIBRARY_DIR") {
        return Ok(folder.into());
    }
    app.path()
        .app_data_dir()
        .map(|data| library::folder(&data))
        .map_err(|error| error.to_string())
}

/// The library's patches by name, and the files it cannot read.
#[tauri::command]
pub fn library_list(app: AppHandle) -> Result<library::Listing, String> {
    Ok(library::list(&library_folder(&app)?))
}

/// Imports `.syx` files and the library's own JSON files. Patches that are
/// in the library already are skipped.
#[tauri::command]
pub async fn library_import(
    app: AppHandle,
    paths: Vec<String>,
) -> Result<library::Imported, String> {
    let folder = library_folder(&app)?;
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        library::import_files(&folder, &paths, SystemTime::now())
    })
    .await
    .map_err(|error| error.to_string())
}

/// Writes a patch to `path`: `.syx` for the temporary patch, or JSON.
#[tauri::command]
pub fn library_export(app: AppHandle, id: String, path: String) -> Result<(), String> {
    library::export(&library_folder(&app)?, &id, Path::new(&path))
}

/// Renames a patch of the library: printable ASCII, at most 12 characters.
#[tauri::command]
pub fn library_rename(app: AppHandle, id: String, name: String) -> Result<library::Entry, String> {
    library::rename(&library_folder(&app)?, &id, &name)
}

/// Gives a patch of the library these tags.
#[tauri::command]
pub fn library_set_tags(
    app: AppHandle,
    id: String,
    tags: Vec<String>,
) -> Result<library::Entry, String> {
    library::set_tags(&library_folder(&app)?, &id, &tags)
}

/// Saves the synth's current patch in the library, read fresh from the
/// synth. A patch the library has already is skipped.
#[tauri::command]
pub async fn library_save_current(app: AppHandle) -> Result<library::Added, String> {
    let folder = library_folder(&app)?;
    blocking(app, move |connection| {
        connection.save_current(&folder, SystemTime::now())
    })
    .await?
}

/// Reads the chosen user slots from the synth into the library. Each patch
/// read goes out as the [`TRANSFER_EVENT`] event.
#[tauri::command]
pub async fn library_read_user_slots(
    app: AppHandle,
    slots: Vec<UserSlot>,
) -> Result<library::Added, String> {
    let folder = library_folder(&app)?;
    let steps = app.clone();
    blocking(app, move |connection| {
        connection.add_user_patches(&folder, &slots, SystemTime::now(), |done, total| {
            let _ignored = steps.emit(TRANSFER_EVENT, TransferStep { done, total });
        })
    })
    .await?
}

/// Plays a patch of the library through the temporary patch. While the
/// temporary patch has changes, it answers `changed` and plays nothing,
/// unless `replace_edits` says the owner agreed to lose them.
#[tauri::command]
pub async fn library_audition(
    app: AppHandle,
    id: String,
    replace_edits: bool,
) -> Result<Audition, String> {
    let patch = library::load(&library_folder(&app)?, &id)?;
    blocking(app, move |connection| {
        connection.audition(patch, replace_edits)
    })
    .await?
}

/// Writes a patch of the library to user slot `bank` (0–3 for A–D),
/// `number` (1–8), and reads it back to check it. The frontend asks first,
/// naming the patch that the slot holds now.
#[tauri::command]
pub async fn library_send(app: AppHandle, id: String, bank: u8, number: u8) -> Result<(), String> {
    let patch = library::load(&library_folder(&app)?, &id)?;
    blocking(app, move |connection| {
        connection.send_to_slot(patch, bank, number)
    })
    .await?
}

/// Moves a patch of the library to its `Deleted` folder.
#[tauri::command]
pub fn library_delete(app: AppHandle, id: String) -> Result<(), String> {
    library::delete(&library_folder(&app)?, &id)
}

/// Opens the library's folder in the file manager.
#[tauri::command]
pub fn open_library_folder(app: AppHandle) -> Result<(), String> {
    open_folder(&library_folder(&app)?)
}

/// The sections the randomizer can lock, with their default locks.
#[tauri::command]
pub fn random_sections() -> Vec<SectionView> {
    Connection::random_sections()
}

/// RANDOM's Random patch: the unlocked sections get random values, which go
/// to the temporary patch.
#[tauri::command]
pub async fn random_patch(app: AppHandle, locked: Vec<String>) -> Result<HistoryView, String> {
    blocking(app, move |connection| {
        connection.random_patch(&locked, seed())
    })
    .await?
}

/// RANDOM's Vary: the unlocked sections move from their values by up to
/// `amount` %, and the result goes to the temporary patch.
#[tauri::command]
pub async fn vary_patch(
    app: AppHandle,
    locked: Vec<String>,
    amount: u8,
) -> Result<HistoryView, String> {
    blocking(app, move |connection| {
        connection.vary_patch(&locked, amount, seed())
    })
    .await?
}

/// Loads the morph's A and B, and gives their names. A user slot is read
/// from the synth first.
#[tauri::command]
pub async fn morph_begin(
    app: AppHandle,
    a: MorphSource,
    b: MorphSource,
) -> Result<MorphNames, String> {
    let folder = library_folder(&app)?;
    blocking(app, move |connection| {
        connection.morph_begin(&a, &b, &folder)
    })
    .await?
}

/// The morph's slider moved. Called for every step of a drag.
#[tauri::command]
pub fn morph_to(
    connection: State<'_, Connection>,
    position: u8,
    locked: Vec<String>,
) -> Result<(), String> {
    connection.morph_to(position, &locked)
}

/// The morph's slider was let go: one step for Undo.
#[tauri::command]
pub async fn morph_end(app: AppHandle) -> Result<HistoryView, String> {
    blocking(app, Connection::morph_end).await?
}

/// RANDOM's Undo.
#[tauri::command]
pub async fn random_undo(app: AppHandle) -> Result<HistoryView, String> {
    blocking(app, Connection::random_undo).await?
}

/// RANDOM's Redo.
#[tauri::command]
pub async fn random_redo(app: AppHandle) -> Result<HistoryView, String> {
    blocking(app, Connection::random_redo).await?
}

/// How many of the randomizer's steps can be undone and redone.
#[tauri::command]
pub fn random_history(connection: State<'_, Connection>) -> HistoryView {
    connection.random_history()
}

/// PATTERN: one cell or Original Note of arpeggio pattern `note` (1–16),
/// `index` 0 for the Original Note or 1–32 for a step. Called for every
/// step of a drag; the sets of one `gesture` are one step for Undo.
#[tauri::command]
pub fn pattern_set(
    connection: State<'_, Connection>,
    note: u8,
    index: u8,
    value: u16,
    gesture: u32,
) -> Result<HistoryView, String> {
    connection.pattern_set(note, index, value, gesture)
}

/// PATTERN's tools: Clear, shift, a starting pattern or a random pattern.
#[tauri::command]
pub async fn pattern_tool(app: AppHandle, tool: pattern::Tool) -> Result<HistoryView, String> {
    blocking(app, move |connection| connection.pattern_tool(tool, seed())).await?
}

/// PATTERN's Undo.
#[tauri::command]
pub async fn pattern_undo(app: AppHandle) -> Result<HistoryView, String> {
    blocking(app, Connection::pattern_undo).await?
}

/// PATTERN's Redo.
#[tauri::command]
pub async fn pattern_redo(app: AppHandle) -> Result<HistoryView, String> {
    blocking(app, Connection::pattern_redo).await?
}

/// How many of the pattern editor's steps can be undone and redone.
#[tauri::command]
pub fn pattern_history(connection: State<'_, Connection>) -> HistoryView {
    connection.pattern_history()
}

/// What the sound does now; its changes go out as events.
#[tauri::command]
pub async fn audio_status(app: AppHandle) -> Result<AudioUpdate, String> {
    blocking(app, |connection| connection.audio().update()).await
}

/// The devices that the synth can play on, and those that can go to it.
#[tauri::command]
pub async fn audio_devices(app: AppHandle) -> Result<DeviceList, String> {
    blocking(app, |connection| connection.audio().devices()).await?
}

/// Turns the synth's sound to the PC on or off. Without a device, it follows
/// Windows' default one.
#[tauri::command]
pub async fn audio_output(
    app: AppHandle,
    on: bool,
    device: Option<DeviceView>,
    spare_ms: u64,
) -> Result<(), String> {
    blocking(app, move |connection| {
        connection.audio().set_output(on, device, spare_ms);
    })
    .await
}

/// The volume on the PC, in dB. Called for every step of a drag.
#[tauri::command]
pub fn audio_level(connection: State<'_, Connection>, db: f32) {
    connection.audio().set_level(db);
}

/// Turns the PC's sound to the synth on or off: what a device brings in, or
/// without one everything except the editor.
#[tauri::command]
pub async fn audio_input(
    app: AppHandle,
    on: bool,
    device: Option<DeviceView>,
    spare_ms: u64,
) -> Result<(), String> {
    blocking(app, move |connection| {
        connection.audio().set_input(on, device, spare_ms);
    })
    .await
}

/// The volume to the synth, in dB. Called for every step of a drag.
#[tauri::command]
pub fn audio_input_level(connection: State<'_, Connection>, db: f32) {
    connection.audio().set_input_level(db);
}

/// Records the synth to `<name>.wav` in the folder of recordings.
#[tauri::command]
pub async fn audio_record(app: AppHandle, name: String) -> Result<(), String> {
    let folder = recordings_folder(&app)?;
    blocking(app, move |connection| {
        connection.audio().record(&folder, &name)
    })
    .await?
}

#[tauri::command]
pub async fn audio_stop_recording(app: AppHandle) -> Result<(), String> {
    blocking(app, |connection| connection.audio().stop_recording()).await
}

/// Opens the folder of recordings in the file manager, creating it if need
/// be.
#[tauri::command]
pub fn open_recordings_folder(app: AppHandle) -> Result<(), String> {
    open_folder(&recordings_folder(&app)?)
}

/// The editor's folder of recordings, in the user's music, or the folder
/// that `SH201_RECORDINGS_DIR` names, as the smoke test does.
fn recordings_folder(app: &AppHandle) -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os("SH201_RECORDINGS_DIR") {
        return Ok(folder.into());
    }
    app.path()
        .audio_dir()
        .map(|music| music.join("SH-201 Editor"))
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn param_info(params: Vec<ParamKey>) -> Vec<ParamInfo> {
    Connection::param_info(&params)
}

#[tauri::command]
pub fn block_info(block: Block) -> Vec<ParamInfo> {
    Connection::block_info(block)
}

#[tauri::command]
pub fn patch_values(connection: State<'_, Connection>) -> Vec<ParamValue> {
    connection.patch_values()
}

/// For the smoke test: move a control on the emulated panel.
#[tauri::command]
pub fn emulator_panel_change(
    connection: State<'_, Connection>,
    block: Block,
    param: String,
    value: u16,
) -> Result<(), String> {
    connection.emulator_panel_change(block, &param, value)
}

/// For the smoke test: choose a user patch on the emulated panel.
#[tauri::command]
pub fn emulator_choose_patch(connection: State<'_, Connection>, number: u8) -> Result<(), String> {
    connection.emulator_choose_patch(number)
}

/// For the smoke test: the name of a user patch in the emulator.
#[tauri::command]
pub fn emulator_user_patch_name(connection: State<'_, Connection>, number: u8) -> Option<String> {
    connection.emulator_user_patch_name(number)
}

/// For the smoke test: name a user patch in the emulator.
#[tauri::command]
pub fn emulator_name_user_patch(
    connection: State<'_, Connection>,
    number: u8,
    name: String,
) -> Result<(), String> {
    connection.emulator_name_user_patch(number, &name)
}

/// For the smoke test: a value in the emulator's temporary patch.
#[tauri::command]
pub fn emulator_value(
    connection: State<'_, Connection>,
    block: Block,
    param: String,
) -> Option<u16> {
    connection.emulator_value(block, &param)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    use super::*;
    use crate::session::Problem;

    /// A connection whose published updates arrive on the returned channel.
    fn connection() -> (Connection, Receiver<StatusUpdate>) {
        let (sender, published) = mpsc::channel();
        let connection = Connection::new(
            move |update| {
                let _ignored = sender.send(update.clone());
            },
            |_| {},
            |_| {},
        );
        (connection, published)
    }

    /// A connection whose patch updates arrive on the returned channel.
    fn live_connection() -> (Connection, Receiver<PatchUpdate>) {
        let (sender, patches) = mpsc::channel();
        let connection = Connection::new(
            |_| {},
            move |update| {
                let _ignored = sender.send(update.clone());
            },
            |_| {},
        );
        (connection, patches)
    }

    fn next_patch_update(patches: &Receiver<PatchUpdate>) -> PatchUpdate {
        patches.recv_timeout(Duration::from_secs(3)).unwrap()
    }

    /// Waits up to three seconds for `condition`.
    fn wait_until(condition: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !condition() {
            assert!(std::time::Instant::now() < deadline, "never happened");
            std::thread::sleep(Duration::from_millis(5));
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
    fn connecting_to_the_emulator_publishes_its_patch() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        let PatchUpdate::Loaded { values } = next_patch_update(&patches) else {
            panic!("the patch was not loaded");
        };
        assert!(values.contains(&upper("filter_cutoff", 0)));
        assert_eq!(connection.patch_values(), values);
    }

    #[test]
    fn a_knob_change_reaches_the_emulator_and_is_remembered() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        next_patch_update(&patches);
        assert_eq!(
            connection.set_param(Block::Upper, "filter_cutoff", 64),
            Ok(())
        );
        wait_until(|| connection.emulator_value(Block::Upper, "filter_cutoff") == Some(64));
        assert!(
            connection
                .patch_values()
                .contains(&upper("filter_cutoff", 64))
        );
    }

    #[test]
    fn a_knob_change_is_refused_without_a_session_or_a_valid_parameter() {
        let (connection, patches) = live_connection();
        assert!(
            connection
                .set_param(Block::Upper, "filter_cutoff", 64)
                .is_err()
        );
        connection.connect(EMULATOR);
        next_patch_update(&patches);
        assert!(connection.set_param(Block::Upper, "nothing", 1).is_err());
        assert!(
            connection
                .set_param(Block::Upper, "filter_env_depth", 0)
                .is_err()
        );
    }

    /// Waits for the patch that a connection reads, and the info after it.
    fn settle(patches: &Receiver<PatchUpdate>) -> PatchInfoView {
        assert!(matches!(
            next_patch_update(patches),
            PatchUpdate::Loaded { .. }
        ));
        match next_patch_update(patches) {
            PatchUpdate::Info(info) => info,
            other => panic!("no info after the patch: {other:?}"),
        }
    }

    #[test]
    fn publishes_the_name_and_the_current_patch_after_the_patch() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        let info = settle(&patches);
        assert_eq!(
            info.current,
            Some(PatchChoice {
                group: PatchGroup::User,
                bank: 0,
                number: 1,
            })
        );
        assert_eq!(connection.patch_info(), Some(info));
    }

    #[test]
    fn renames_the_temporary_patch() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        settle(&patches);
        assert_eq!(connection.set_patch_name("New Name"), Ok(()));
        wait_until(|| {
            connection
                .emulator
                .patch(sh201_core::map::PatchSlot::Temporary)
                .name()
                == "New Name"
        });
        assert_eq!(
            connection.patch_info().map(|info| info.name),
            Some("New Name".to_string())
        );
        assert!(connection.set_patch_name("Ünïcode").is_err());
    }

    #[test]
    fn chooses_only_a_patch_that_exists() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        settle(&patches);
        let choice = |bank, number| PatchChoice {
            group: PatchGroup::Preset,
            bank,
            number,
        };
        assert!(connection.choose_patch(choice(4, 1)).is_err());
        assert_eq!(connection.choose_patch(choice(3, 8)), Ok(()));
    }

    #[test]
    fn writes_the_patch_to_a_user_slot_and_reads_its_name() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        settle(&patches);
        connection
            .set_param(Block::Upper, "filter_cutoff", 77)
            .unwrap();
        connection.set_patch_name("Written").unwrap();
        // USER C-8 is user patch 24.
        assert_eq!(connection.write_patch(2, 8), Ok(()));
        assert_eq!(
            connection.emulator_user_patch_name(24),
            Some("Written".to_string())
        );
        assert_eq!(
            connection.user_patch_name(2, 8),
            Ok(Some("Written".to_string()))
        );
        assert!(connection.write_patch(4, 1).is_err());
    }

    fn named_patch(name: &str) -> Patch {
        let mut patch = Patch::new();
        patch.set_name(name).unwrap();
        patch
    }

    fn temporary_name(connection: &Connection) -> String {
        connection.emulator.patch(PatchSlot::Temporary).name()
    }

    #[test]
    fn asks_before_listening_replaces_changes_to_the_patch() {
        let (connection, patches) = live_connection();
        assert!(connection.audition(named_patch("Listen"), false).is_err());
        connection.connect(EMULATOR);
        settle(&patches);
        // Unchanged since it was read: it plays at once.
        assert_eq!(
            connection.audition(named_patch("Listen"), false),
            Ok(Audition::Played)
        );
        assert_eq!(temporary_name(&connection), "Listen");
        settle(&patches);
        // A knob turned in the editor is a change...
        connection
            .set_param(Block::Upper, "filter_cutoff", 10)
            .unwrap();
        assert!(connection.patch_edited());
        assert_eq!(
            connection.audition(named_patch("Other"), false),
            Ok(Audition::Changed)
        );
        assert_eq!(temporary_name(&connection), "Listen");
        // ...which listening replaces once the owner says so.
        assert_eq!(
            connection.audition(named_patch("Other"), true),
            Ok(Audition::Played)
        );
        assert_eq!(temporary_name(&connection), "Other");
        assert!(!connection.patch_edited());
    }

    #[test]
    fn a_system_setting_is_no_change_to_the_patch_but_its_name_is() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        settle(&patches);
        assert!(!connection.patch_edited());
        connection
            .set_param(Block::System, "tx_program_change", 0)
            .unwrap();
        assert!(!connection.patch_edited());
        connection.set_patch_name("Renamed").unwrap();
        assert!(connection.patch_edited());
    }

    #[test]
    fn a_change_on_the_synth_counts_until_the_patch_is_written() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        settle(&patches);
        connection
            .emulator_panel_change(Block::Upper, "filter_cutoff", 50)
            .unwrap();
        while !matches!(next_patch_update(&patches), PatchUpdate::Changed { .. }) {}
        assert!(connection.patch_edited());
        assert_eq!(connection.write_patch(0, 2), Ok(()));
        assert!(!connection.patch_edited());
    }

    // The randomizer (V2).

    fn no_locks() -> Vec<String> {
        Vec::new()
    }

    fn temporary(connection: &Connection) -> Patch {
        connection.emulator.patch(PatchSlot::Temporary)
    }

    /// A connection to a fast emulator, with its patch read.
    fn random_connection() -> (Connection, Receiver<PatchUpdate>) {
        let (connection, patches) = live_connection();
        let connection =
            connection.with_emulator(EmulatorHandle::with_reply_gap(Duration::from_millis(1)));
        connection.connect(EMULATOR);
        settle(&patches);
        (connection, patches)
    }

    #[test]
    fn offers_the_27_sections_with_their_default_locks() {
        let sections = Connection::random_sections();
        assert_eq!(sections.len(), 27);
        let keyboard = &sections[0];
        assert_eq!(
            (
                keyboard.id.as_str(),
                keyboard.title,
                keyboard.area,
                keyboard.locked
            ),
            ("patch.keyboard", "Keyboard", "patch", true)
        );
        let filter = sections
            .iter()
            .find(|section| section.id == "lower.filter")
            .unwrap();
        assert_eq!((filter.area, filter.locked), ("lower", false));
    }

    #[test]
    fn a_random_patch_reaches_the_temporary_patch_and_stays_edited() {
        let (connection, patches) = live_connection();
        assert!(connection.random_patch(&no_locks(), 1).is_err());
        let connection =
            connection.with_emulator(EmulatorHandle::with_reply_gap(Duration::from_millis(1)));
        connection.connect(EMULATOR);
        settle(&patches);
        let before = temporary(&connection);
        let locks = vec!["upper.filter".to_string()];
        let view = connection.random_patch(&locks, 7).unwrap();
        assert_eq!(view, HistoryView { undo: 1, redo: 0 });
        let expected = random::random_patch(
            &before,
            &random::Locks::new(locks),
            &mut random::Rng::new(7),
        );
        assert_ne!(expected, before);
        assert_eq!(temporary(&connection), expected);
        // The panel follows, and the patch counts as changed.
        let PatchUpdate::Stepped { values } = next_patch_update(&patches) else {
            panic!("no step was published");
        };
        assert_eq!(connection.patch_values(), values);
        assert!(connection.patch_edited());
        assert!(
            connection
                .random_patch(&["nothing".to_string()], 1)
                .is_err()
        );
    }

    #[test]
    fn a_variation_reaches_the_temporary_patch_as_a_step() {
        let (connection, _patches) = random_connection();
        connection.random_patch(&no_locks(), 3).unwrap();
        let before = temporary(&connection);
        let locks = vec!["patch.keyboard".to_string()];
        assert_eq!(
            connection.vary_patch(&locks, 20, 11),
            Ok(HistoryView { undo: 2, redo: 0 })
        );
        let expected = random::vary(
            &before,
            &random::Locks::new(locks.clone()),
            20,
            &mut Rng::new(11),
        );
        assert_eq!(temporary(&connection), expected);
        connection.random_undo().unwrap();
        assert_eq!(temporary(&connection), before);
        assert!(connection.vary_patch(&locks, 0, 1).is_err());
        assert!(connection.vary_patch(&locks, 101, 1).is_err());
    }

    /// Waits up to `seconds` for `condition`: the morph's writes go out one
    /// parameter at a time, 20 ms apart.
    fn wait_long(seconds: u64, condition: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(seconds);
        while !condition() {
            assert!(std::time::Instant::now() < deadline, "never happened");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Adds a patch to a library folder and gives its id.
    fn in_library(folder: &Path, patch: &Patch) -> String {
        let new = library::NewPatch {
            patch: patch.clone(),
            source: "test".to_string(),
            tags: Vec::new(),
        };
        library::add(folder, vec![new], now()).unwrap().added[0]
            .id
            .clone()
    }

    const CUTOFF: &str = "filter_cutoff";

    fn upper_cutoff() -> &'static Param {
        params::lookup(Block::Upper, CUTOFF).unwrap()
    }

    const UPPER: sh201_core::map::PatchBlock =
        sh201_core::map::PatchBlock::Tone(sh201_core::map::Tone::Upper);

    #[test]
    fn morphs_from_a_user_slot_to_a_library_patch_in_one_step() {
        let (connection, _patches) = random_connection();
        let folder = library_scratch("morph");
        let start = temporary(&connection);
        let none = random::Locks::new([]);
        let mut a = random::random_patch(&start, &none, &mut Rng::new(21));
        a.set_name("Slot Five").unwrap();
        connection
            .emulator
            .set_patch(PatchSlot::User(user_slot(0, 5).unwrap()), a.clone());
        let b = random::random_patch(&start, &none, &mut Rng::new(22));
        let id = in_library(&folder, &b);
        assert!(
            connection.morph_to(50, &no_locks()).is_err(),
            "A and B first"
        );
        let names = connection
            .morph_begin(
                &MorphSource::User { bank: 0, number: 5 },
                &MorphSource::Library { id },
                &folder,
            )
            .unwrap();
        assert_eq!(names.a, "Slot Five");
        // Letting go without a move is no step.
        assert_eq!(connection.morph_end(), Ok(HistoryView::default()));
        connection.morph_to(30, &no_locks()).unwrap();
        connection.morph_to(100, &no_locks()).unwrap();
        let expected = random::morph(&start, &a, &b, &none, 100);
        wait_long(15, || temporary(&connection) == expected);
        assert_eq!(connection.morph_end(), Ok(HistoryView { undo: 1, redo: 0 }));
        assert_eq!(temporary(&connection), expected);
        assert!(connection.patch_edited());
        let cutoff = b.get(UPPER, upper_cutoff()).unwrap();
        assert!(connection.patch_values().contains(&upper(CUTOFF, cutoff)));
        connection.random_undo().unwrap();
        assert_eq!(temporary(&connection), start);
    }

    #[test]
    fn the_slider_sends_only_the_parameters_that_change() {
        let (connection, _patches) = random_connection();
        let folder = library_scratch("morph-one");
        let start = temporary(&connection);
        let mut b = start.clone();
        b.set(UPPER, upper_cutoff(), 90).unwrap();
        let id = in_library(&folder, &b);
        connection
            .morph_begin(&MorphSource::Current, &MorphSource::Library { id }, &folder)
            .unwrap();
        let sent = connection.emulator.received();
        connection.morph_to(50, &no_locks()).unwrap();
        wait_until(|| connection.emulator_value(Block::Upper, CUTOFF) == Some(45));
        assert_eq!(connection.emulator.received() - sent, 1, "one DT1");
        // The panel follows.
        assert!(connection.patch_values().contains(&upper(CUTOFF, 45)));
        connection.morph_to(50, &no_locks()).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(connection.emulator.received() - sent, 1, "nothing new");
        assert!(connection.morph_to(101, &no_locks()).is_err());
    }

    #[test]
    fn undo_and_redo_step_through_the_random_patches() {
        let (connection, _patches) = random_connection();
        assert!(connection.random_undo().is_err());
        let mut seen = vec![temporary(&connection)];
        for seed in 1..=3 {
            connection.random_patch(&no_locks(), seed).unwrap();
            seen.push(temporary(&connection));
        }
        assert_eq!(
            connection.random_undo(),
            Ok(HistoryView { undo: 2, redo: 1 })
        );
        assert_eq!(temporary(&connection), seen[2]);
        connection.random_undo().unwrap();
        assert_eq!(temporary(&connection), seen[1]);
        assert_eq!(
            connection.random_redo(),
            Ok(HistoryView { undo: 2, redo: 1 })
        );
        assert_eq!(temporary(&connection), seen[2]);
        // A new step ends what could be redone.
        connection.random_patch(&no_locks(), 9).unwrap();
        assert_eq!(
            connection.random_history(),
            HistoryView { undo: 3, redo: 0 }
        );
        assert!(connection.random_redo().is_err());
    }

    #[test]
    fn undo_returns_to_the_patch_with_the_knobs_turned_before_the_step() {
        let (connection, _patches) = random_connection();
        connection
            .set_param(Block::Upper, "filter_cutoff", 21)
            .unwrap();
        connection.random_patch(&no_locks(), 5).unwrap();
        connection.random_undo().unwrap();
        assert_eq!(
            connection.emulator_value(Block::Upper, "filter_cutoff"),
            Some(21)
        );
    }

    #[test]
    fn choosing_a_patch_writing_listening_and_disconnecting_clear_the_history() {
        let (connection, patches) = random_connection();
        let steps = || HistoryView { undo: 1, redo: 0 };
        let cleared = HistoryView::default();
        // Another patch chosen, here on the synth.
        connection.random_patch(&no_locks(), 1).unwrap();
        connection.emulator_choose_patch(3).unwrap();
        wait_until(|| connection.random_history() == cleared);
        // WRITE.
        assert_eq!(connection.random_patch(&no_locks(), 2), Ok(steps()));
        connection.write_patch(0, 2).unwrap();
        assert_eq!(connection.random_history(), cleared);
        // Listen.
        assert_eq!(connection.random_patch(&no_locks(), 3), Ok(steps()));
        connection.audition(named_patch("Listen"), true).unwrap();
        assert_eq!(connection.random_history(), cleared);
        // Disconnecting.
        assert_eq!(connection.random_patch(&no_locks(), 4), Ok(steps()));
        connection.disconnect();
        assert_eq!(connection.random_history(), cleared);
        drop(patches);
    }

    #[test]
    fn a_restore_clears_the_history() {
        let (connection, _patches) = random_connection();
        let folder = library_scratch("random-restore");
        connection.random_patch(&no_locks(), 1).unwrap();
        let mut patches = BTreeMap::new();
        patches.insert(user_slot(0, 1).unwrap(), named_patch("Restored"));
        std::fs::create_dir_all(&folder).unwrap();
        let path = backup::save(&folder, "random", &patches).unwrap();
        let pace = Pace {
            message_gap: Duration::from_millis(1),
            patch_gap: Duration::from_millis(1),
        };
        connection
            .restore(&path, &[UserSlot { bank: 0, number: 1 }], pace, |_, _| {})
            .unwrap();
        assert_eq!(connection.random_history(), HistoryView::default());
    }

    fn pattern_block(number: u8) -> Block {
        Block::Pattern(sh201_core::map::PatternNote::new(number).unwrap())
    }

    fn up_and_down() -> pattern::Tool {
        pattern::Tool::Start {
            pattern: pattern::StartPattern::UpAndDown,
        }
    }

    #[test]
    fn a_cell_edit_sends_one_dt1_and_a_drag_is_one_step() {
        let (connection, _patches) = random_connection();
        assert_eq!(connection.pattern_history(), HistoryView::default());
        // Once what the connection sends at the start has gone out.
        connection.read_current().unwrap();
        let sent = connection.emulator.received();
        assert_eq!(
            connection.pattern_set(3, 5, 100, 1),
            Ok(HistoryView { undo: 1, redo: 0 })
        );
        wait_until(|| connection.emulator_value(pattern_block(3), "step_05") == Some(100));
        assert_eq!(connection.emulator.received() - sent, 1, "one DT1");
        assert!(connection.patch_edited());
        // The rest of the drag.
        connection.pattern_set(3, 5, 90, 1).unwrap();
        assert_eq!(
            connection.pattern_set(3, 5, 80, 1),
            Ok(HistoryView { undo: 1, redo: 0 })
        );
        // Another gesture: the row's Original Note.
        assert_eq!(
            connection.pattern_set(3, 0, 64, 2),
            Ok(HistoryView { undo: 2, redo: 0 })
        );
        wait_until(|| connection.emulator_value(pattern_block(3), "original_note") == Some(64));
        connection.pattern_undo().unwrap();
        assert_eq!(
            connection.pattern_undo(),
            Ok(HistoryView { undo: 0, redo: 2 })
        );
        assert_eq!(
            connection.emulator_value(pattern_block(3), "step_05"),
            Some(0)
        );
        assert_eq!(
            connection.pattern_redo(),
            Ok(HistoryView { undo: 1, redo: 1 })
        );
        assert_eq!(
            connection.emulator_value(pattern_block(3), "step_05"),
            Some(80)
        );
        assert!(connection.pattern_set(0, 5, 1, 3).is_err(), "no Note 0");
        assert!(connection.pattern_set(3, 33, 1, 3).is_err(), "no Step 33");
        assert!(connection.pattern_set(3, 5, 129, 3).is_err(), "above 128");
    }

    #[test]
    fn a_tool_writes_only_the_changed_pattern_blocks_and_keeps_the_knobs() {
        let (connection, _patches) = random_connection();
        connection.pattern_set(2, 1, 127, 1).unwrap();
        connection.set_param(Block::Upper, CUTOFF, 21).unwrap();
        wait_until(|| connection.emulator_value(Block::Upper, CUTOFF) == Some(21));
        let sent = connection.emulator.received();
        assert_eq!(
            connection.pattern_tool(pattern::Tool::Clear, 1),
            Ok(HistoryView { undo: 2, redo: 0 })
        );
        assert_eq!(
            connection.emulator.received() - sent,
            2,
            "one block, then the read-back"
        );
        assert_eq!(
            connection.emulator_value(pattern_block(2), "step_01"),
            Some(0)
        );
        let before = temporary(&connection);
        connection.pattern_tool(up_and_down(), 1).unwrap();
        let expected = pattern::with_grid(
            &before,
            &up_and_down().apply(&sh201_core::pattern::Grid::of(&before), 1),
        );
        assert_eq!(temporary(&connection), expected);
        assert_eq!(connection.emulator_value(Block::Upper, CUTOFF), Some(21));
        assert_eq!(
            connection.emulator_value(Block::ArpeggioCommon, "end_step"),
            Some(6)
        );
        // The panel follows.
        assert!(connection.patch_values().contains(&ParamValue {
            block: pattern_block(1),
            param: "original_note",
            value: 60,
        }));
        connection.pattern_undo().unwrap();
        assert_eq!(temporary(&connection), before);
        let random = pattern::Tool::Random {
            density: 5,
            pitches: 4,
            scale: pattern::Scale::Major,
            root: 0,
            octaves: 2,
            keep: false,
        };
        assert!(connection.pattern_tool(random, 1).is_err());
    }

    #[test]
    fn the_two_histories_keep_to_their_own_parts_of_the_patch() {
        let (connection, _patches) = random_connection();
        connection.random_patch(&no_locks(), 4).unwrap();
        let random = temporary(&connection);
        connection.pattern_tool(up_and_down(), 1).unwrap();
        let drawn = sh201_core::pattern::Grid::of(&temporary(&connection));
        // A random step's Undo keeps the pattern drawn after it.
        connection.random_undo().unwrap();
        assert_eq!(
            sh201_core::pattern::Grid::of(&temporary(&connection)).rows,
            drawn.rows
        );
        // And its Redo too.
        connection.random_redo().unwrap();
        assert_eq!(
            sh201_core::pattern::Grid::of(&temporary(&connection)).rows,
            drawn.rows
        );
        // A pattern Undo keeps the random values.
        connection.pattern_undo().unwrap();
        assert_eq!(temporary(&connection), random);
    }

    #[test]
    fn the_pattern_history_is_cleared_with_the_randomizers() {
        let (connection, _patches) = random_connection();
        let cleared = HistoryView::default();
        connection.pattern_set(1, 1, 100, 1).unwrap();
        connection.emulator_choose_patch(3).unwrap();
        wait_until(|| connection.pattern_history() == cleared);
        connection.pattern_set(1, 1, 100, 2).unwrap();
        connection.write_patch(0, 2).unwrap();
        assert_eq!(connection.pattern_history(), cleared);
        connection.pattern_tool(pattern::Tool::Clear, 1).unwrap();
        connection.audition(named_patch("Listen"), true).unwrap();
        assert_eq!(connection.pattern_history(), cleared);
        connection.pattern_set(1, 1, 100, 3).unwrap();
        connection.disconnect();
        assert_eq!(connection.pattern_history(), cleared);
    }

    #[test]
    fn the_loaded_update_with_the_patterns_stays_small() {
        let (connection, _patches) = random_connection();
        let values = connection.patch_values();
        let started = std::time::Instant::now();
        let json = serde_json::to_string(&PatchUpdate::Loaded { values }).unwrap();
        let took = started.elapsed();
        assert!(json.len() < 64 * 1024, "{} bytes", json.len());
        assert!(took < Duration::from_millis(50), "{took:?}");
    }

    /// A library folder of a test's own, empty.
    fn library_scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("sh201-commands-{name}-{}", std::process::id()));
        let _gone = std::fs::remove_dir_all(&folder);
        folder
    }

    /// 2026-12-17T20:12:47Z.
    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_797_538_367)
    }

    #[test]
    fn saves_the_current_patch_in_the_library_as_the_synth_holds_it() {
        let (connection, patches) = live_connection();
        let folder = library_scratch("save-current");
        assert!(connection.save_current(&folder, now()).is_err());
        connection.connect(EMULATOR);
        settle(&patches);
        connection
            .set_param(Block::Upper, "filter_cutoff", 33)
            .unwrap();
        connection.set_patch_name("Kept").unwrap();
        let added = connection.save_current(&folder, now()).unwrap();
        let [entry] = added.added.as_slice() else {
            panic!("{added:?}")
        };
        assert_eq!(
            (entry.name.as_str(), entry.source.as_str()),
            ("Kept", "SH-201, USER A-1, edited")
        );
        // The queued writes reached the synth before it was read.
        let saved = library::load(&folder, &entry.id).unwrap();
        assert_eq!(saved, connection.emulator.patch(PatchSlot::Temporary));
        assert_eq!(
            connection.emulator_value(Block::Upper, "filter_cutoff"),
            Some(33)
        );
        // The library has the changes now.
        assert!(!connection.patch_edited());
        let again = connection.save_current(&folder, now()).unwrap();
        assert!(again.added.is_empty());
        assert_eq!(again.skipped, ["Kept"]);
    }

    #[test]
    fn a_patch_played_from_the_library_is_saved_as_the_temporary_patch() {
        let (connection, patches) = live_connection();
        let folder = library_scratch("save-played");
        connection.connect(EMULATOR);
        settle(&patches);
        assert_eq!(
            connection.audition(named_patch("Listen"), false),
            Ok(Audition::Played)
        );
        settle(&patches);
        connection.set_patch_name("Variant").unwrap();
        let added = connection.save_current(&folder, now()).unwrap();
        let sources: Vec<&str> = added
            .added
            .iter()
            .map(|entry| entry.source.as_str())
            .collect();
        assert_eq!(sources, ["SH-201, temporary patch, edited"]);
        // Another patch chosen on the synth is that patch again.
        connection.emulator_choose_patch(3).unwrap();
        settle(&patches);
        let added = connection.save_current(&folder, now()).unwrap();
        let sources: Vec<&str> = added
            .added
            .iter()
            .map(|entry| entry.source.as_str())
            .collect();
        assert_eq!(sources, ["SH-201, USER A-3"]);
    }

    #[test]
    fn reads_the_chosen_user_slots_into_the_library() {
        let (connection, patches) = live_connection();
        let connection =
            connection.with_emulator(EmulatorHandle::with_reply_gap(Duration::from_millis(1)));
        connection.emulator_name_user_patch(9, "Ninth").unwrap();
        connection.emulator_name_user_patch(32, "Last").unwrap();
        let folder = library_scratch("read-slots");
        let slots = [
            UserSlot { bank: 3, number: 8 },
            UserSlot { bank: 1, number: 1 },
        ];
        assert!(
            connection
                .add_user_patches(&folder, &slots, now(), |_, _| {})
                .is_err()
        );
        connection.connect(EMULATOR);
        settle(&patches);
        let steps = Mutex::new(Vec::new());
        let added = connection
            .add_user_patches(&folder, &slots, now(), |done, total| {
                lock(&steps).push((done, total));
            })
            .unwrap();
        assert_eq!(lock(&steps).as_slice(), [(1, 2), (2, 2)]);
        // USER B-1 is user patch 9, USER D-8 is 32.
        let read: Vec<(&str, &str)> = added
            .added
            .iter()
            .map(|entry| (entry.name.as_str(), entry.source.as_str()))
            .collect();
        assert_eq!(
            read,
            [("Ninth", "SH-201, USER B-1"), ("Last", "SH-201, USER D-8")]
        );
        let nowhere = [UserSlot { bank: 4, number: 1 }];
        assert!(
            connection
                .add_user_patches(&folder, &nowhere, now(), |_, _| {})
                .is_err()
        );
        assert!(
            connection
                .add_user_patches(&folder, &[], now(), |_, _| {})
                .is_err()
        );
    }

    #[test]
    fn sends_a_patch_to_a_user_slot_and_checks_it() {
        let (connection, patches) = live_connection();
        let mut patch = sh201_core::patch::Patch::new();
        patch.set_name("From library").unwrap();
        assert!(connection.send_to_slot(patch.clone(), 1, 3).is_err());
        connection.connect(EMULATOR);
        settle(&patches);
        // USER B-3 is user patch 11.
        assert_eq!(connection.send_to_slot(patch.clone(), 1, 3), Ok(()));
        assert_eq!(
            connection.emulator_user_patch_name(11),
            Some("From library".to_string())
        );
        assert!(connection.send_to_slot(patch, 4, 1).is_err());
    }

    #[test]
    fn backs_up_to_a_file_and_restores_only_the_chosen_slots() {
        let (connection, patches) = live_connection();
        let connection =
            connection.with_emulator(EmulatorHandle::with_reply_gap(Duration::from_millis(1)));
        connection.emulator_name_user_patch(5, "Fifth").unwrap();
        connection.connect(EMULATOR);
        settle(&patches);
        let folder = std::env::temp_dir().join(format!("sh201-commands-{}", std::process::id()));
        let _gone = std::fs::remove_dir_all(&folder);
        let steps = Mutex::new(Vec::new());
        let path = connection
            .back_up(&folder, "Test backup", |done, total| {
                lock(&steps).push((done, total));
            })
            .unwrap();
        assert_eq!(lock(&steps).last(), Some(&(32, 32)));
        let contents = Connection::backup_contents(Path::new(&path)).unwrap();
        assert_eq!(contents.len(), 32);
        assert!(contents.contains(&SlotName {
            bank: 0,
            number: 5,
            name: "Fifth".to_string(),
        }));

        connection.emulator_name_user_patch(5, "Changed").unwrap();
        connection
            .emulator_name_user_patch(6, "Also changed")
            .unwrap();
        let fast = Pace {
            message_gap: Duration::from_millis(1),
            patch_gap: Duration::from_millis(1),
        };
        let fifth = UserSlot { bank: 0, number: 5 };
        assert_eq!(
            connection.restore(Path::new(&path), &[fifth], fast, |_, _| {}),
            Ok(())
        );
        assert_eq!(
            connection.emulator_user_patch_name(5),
            Some("Fifth".to_string())
        );
        assert_eq!(
            connection.emulator_user_patch_name(6),
            Some("Also changed".to_string())
        );
        assert!(
            connection
                .restore(Path::new(&path), &[], fast, |_, _| {})
                .is_err()
        );
    }

    #[test]
    fn a_control_moved_on_the_emulator_is_published() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        settle(&patches);
        connection
            .emulator_panel_change(Block::Upper, "filter_resonance", 100)
            .unwrap();
        assert_eq!(
            next_patch_update(&patches),
            PatchUpdate::Changed {
                values: vec![upper("filter_resonance", 100)],
            }
        );
        assert!(
            connection
                .patch_values()
                .contains(&upper("filter_resonance", 100))
        );
    }

    #[test]
    fn describes_a_parameter_with_a_label_for_every_value() {
        let depth = ParamKey {
            block: Block::Upper,
            param: "filter_env_depth".to_string(),
        };
        let info = Connection::param_info(&[depth]);
        assert_eq!(info.len(), 1);
        assert_eq!(info[0].name, "Filter Env Depth");
        assert_eq!((info[0].min, info[0].max), (1, 127));
        assert_eq!(info[0].labels.len(), 127);
        assert_eq!(
            [
                &info[0].labels[0],
                &info[0].labels[63],
                &info[0].labels[126]
            ],
            ["-63", "0", "+63"]
        );
        let unknown = ParamKey {
            block: Block::Upper,
            param: "nothing".to_string(),
        };
        assert!(Connection::param_info(&[unknown]).is_empty());
    }

    #[test]
    fn describes_every_parameter_of_a_block_in_table_order() {
        let upper = Connection::block_info(Block::Upper);
        assert_eq!(upper.len(), 64);
        assert!(upper.iter().all(|info| info.block == Block::Upper));
        assert_eq!(
            (upper[0].param, upper[0].labels.len()),
            ("osc1_waveform", 9)
        );
        assert_eq!(upper[63].param, "mono_solo");
        assert_eq!(Connection::block_info(Block::Lower).len(), 64);
        assert_eq!(Connection::block_info(Block::Common).len(), 19);
        assert_eq!(Connection::block_info(Block::ArpeggioCommon).len(), 7);
        assert_eq!(Connection::block_info(Block::AudioFilter).len(), 2);
        assert_eq!(Connection::block_info(Block::System).len(), 25);
    }

    #[test]
    fn a_system_setting_reaches_the_emulator_and_one_changed_there_is_published() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        next_patch_update(&patches);
        assert_eq!(
            connection.set_param(Block::System, "metronome_level", 6),
            Ok(())
        );
        wait_until(|| connection.emulator_value(Block::System, "metronome_level") == Some(6));
        connection
            .emulator_panel_change(Block::System, "d_beam_sens", 7)
            .unwrap();
        wait_until(|| {
            connection.patch_values().contains(&ParamValue {
                block: Block::System,
                param: "d_beam_sens",
                value: 7,
            })
        });
    }

    #[test]
    fn an_audio_filter_knob_reaches_the_emulator_and_is_remembered() {
        let (connection, patches) = live_connection();
        connection.connect(EMULATOR);
        next_patch_update(&patches);
        assert_eq!(
            connection.set_param(Block::AudioFilter, "resonance", 90),
            Ok(())
        );
        wait_until(|| connection.emulator_value(Block::AudioFilter, "resonance") == Some(90));
        let resonance = ParamValue {
            block: Block::AudioFilter,
            param: "resonance",
            value: 90,
        };
        assert!(connection.patch_values().contains(&resonance));
        connection
            .emulator_panel_change(Block::AudioFilter, "cutoff", 33)
            .unwrap();
        wait_until(|| {
            connection.patch_values().contains(&ParamValue {
                block: Block::AudioFilter,
                param: "cutoff",
                value: 33,
            })
        });
    }

    fn plays(connection: &Connection) -> bool {
        let playback = connection.audio().update().playback;
        matches!(playback, audio::Playback::Playing { .. })
    }

    fn sends(connection: &Connection) -> bool {
        connection.audio().update().input.sending == audio::ToSynth::Sending
    }

    #[test]
    fn the_sound_starts_with_the_connection_and_ends_with_it() {
        let (connection, _published) = connection();
        connection.audio().set_output(true, None, 5);
        connection.audio().set_input(true, None, 5);
        assert!(!plays(&connection) && !sends(&connection));
        connection.connect(EMULATOR);
        wait_until(|| plays(&connection) && sends(&connection));
        // A cable that is pulled, noticed by the session.
        connection.unplug_emulator();
        wait_until(|| matches!(connection.status().status, Status::Failed { .. }));
        assert_eq!(
            connection.audio().update().playback,
            audio::Playback::Off,
            "the sound has let go before the status says so"
        );
        connection.connect(EMULATOR);
        wait_until(|| plays(&connection) && sends(&connection));
        connection.disconnect();
        assert!(!plays(&connection) && !sends(&connection));
        assert_ne!(connection.audio().update().support, audio::Support::Ready);
    }

    #[test]
    fn patches_go_both_ways_while_there_is_sound() {
        let (connection, patches) = live_connection();
        let connection =
            connection.with_emulator(EmulatorHandle::with_reply_gap(Duration::from_millis(1)));
        connection.audio().set_output(true, None, 5);
        connection.audio().set_input(true, None, 5);
        connection.connect(EMULATOR);
        settle(&patches);
        let folder = library_scratch("during-sound");
        connection.audio().record(&folder, "take").unwrap();
        let fast = Pace {
            message_gap: Duration::from_millis(1),
            patch_gap: Duration::from_millis(1),
        };
        let path = connection.back_up(&folder, "Backup", |_, _| {}).unwrap();
        let slots = [UserSlot { bank: 0, number: 5 }];
        assert_eq!(
            connection.restore(Path::new(&path), &slots, fast, |_, _| {}),
            Ok(())
        );
        connection.random_patch(&no_locks(), 1).unwrap();
        connection.random_undo().unwrap();
        connection.pattern_tool(up_and_down(), 1).unwrap();
        assert!(plays(&connection));
        connection.audio().stop_recording();
        let recording = connection.audio().update().recording.unwrap();
        assert_eq!((recording.running, recording.problem), (false, None));
        assert!(recording.seconds > 0.1);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The statuses published since the last call.
    fn statuses(published: &Receiver<StatusUpdate>) -> Vec<Status> {
        published.try_iter().map(|update| update.status).collect()
    }

    fn emulator_connected() -> Status {
        Status::Connected {
            connection: EMULATOR_LABEL.to_string(),
            device_id: 0x10,
            revision: [0x00, 0x03, 0x00, 0x00],
        }
    }

    #[test]
    fn ending_the_usb_session_leaves_another_connection_alone() {
        let (connection, _published) = connection();
        assert!(!connection.end_usb_session());
        connection.connect(EMULATOR);
        // The undo of the USB setup ends only a session over USB.
        assert!(!connection.end_usb_session());
        assert_eq!(connection.status().status, emulator_connected());
        // The same check ends a session that does lead to its target.
        assert!(connection.disconnect_from(&Target::Emulator));
        assert_eq!(connection.status().status, Status::Disconnected);
        assert!(!connection.disconnect_from(&Target::Emulator));
    }

    #[test]
    fn offers_usb_on_windows_only_and_the_emulator_in_debug_builds() {
        let (connection, _) = connection();
        let ids: Vec<String> = connection
            .options()
            .into_iter()
            .map(|option| option.id)
            .collect();
        assert_eq!(ids.contains(&USB.to_string()), cfg!(windows));
        assert!(ids.contains(&EMULATOR.to_string()));
    }

    #[test]
    fn options_lead_back_to_their_targets() {
        for target in [
            Target::Usb,
            Target::Midi("SH-201:SH-201 MIDI 1 20:0".to_string()),
            Target::Emulator,
        ] {
            assert_eq!(Target::from_id(&target.id()), Some(target.clone()));
        }
        assert_eq!(Target::Midi("Port".to_string()).label(), "Port");
        assert_eq!(Target::from_id("nothing"), None);
    }

    #[test]
    fn connecting_to_the_emulator_publishes_each_step() {
        let (connection, published) = connection();
        let update = connection.connect(EMULATOR);
        assert_eq!(
            update,
            StatusUpdate {
                seq: 2,
                status: emulator_connected(),
            }
        );
        assert_eq!(connection.status(), update);
        assert_eq!(
            statuses(&published),
            vec![
                Status::Connecting {
                    connection: EMULATOR_LABEL.to_string(),
                },
                emulator_connected(),
            ]
        );
        assert_eq!(
            connection.disconnect(),
            StatusUpdate {
                seq: 3,
                status: Status::Disconnected,
            }
        );
        assert_eq!(statuses(&published), vec![Status::Disconnected]);
    }

    #[test]
    fn an_unknown_option_is_not_found() {
        let (connection, _) = connection();
        assert!(matches!(
            connection.connect("nothing").status,
            Status::Failed {
                problem: Problem::PortNotFound,
                ..
            }
        ));
    }

    fn sh201_node(driver: Driver, problem: Option<u32>) -> DeviceNode {
        DeviceNode {
            instance_id: r"USB\VID_0582&PID_00AD\8&1B878445&0&2".to_string(),
            present: true,
            hardware_ids: vec![r"USB\VID_0582&PID_00AD".to_string()],
            location: Some("Port_#0002.Hub_#0002".to_string()),
            driver,
            driver_inf: None,
            problem,
        }
    }

    #[test]
    fn no_sh201_node_means_it_is_not_plugged_in() {
        assert_eq!(diagnose(&[]), SessionError::UsbNotFound);
    }

    #[test]
    fn an_sh201_without_a_driver_needs_the_setup() {
        assert_eq!(
            diagnose(&[sh201_node(Driver::None, Some(28))]),
            SessionError::UsbNeedsSetup
        );
    }

    #[test]
    fn an_sh201_with_another_driver_is_named() {
        assert_eq!(
            diagnose(&[sh201_node(Driver::Other("usbaudio".to_string()), None)]),
            SessionError::UsbOtherDriver("usbaudio".to_string())
        );
    }

    #[test]
    fn a_node_without_a_driver_comes_first() {
        let nodes = [
            sh201_node(Driver::Other("usbaudio".to_string()), None),
            sh201_node(Driver::None, Some(28)),
        ];
        assert_eq!(diagnose(&nodes), SessionError::UsbNeedsSetup);
    }

    #[test]
    fn winusb_with_a_problem_reports_the_problem_code() {
        assert_eq!(
            diagnose(&[sh201_node(Driver::WinUsb, Some(10))]),
            SessionError::UsbDeviceProblem(10)
        );
    }

    #[test]
    fn unplugging_the_emulator_is_published_and_a_reconnect_works() {
        let (connection, published) = connection();
        connection.connect(EMULATOR);
        let _connecting_and_connected = statuses(&published);
        connection.unplug_emulator();
        let lost = published.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(
            lost.status,
            Status::Failed {
                problem: Problem::Lost,
                ..
            }
        ));
        assert_eq!(lost.seq, 3);
        assert_eq!(connection.status(), lost);
        assert_eq!(connection.connect(EMULATOR).status, emulator_connected());
    }
}
