//! The commands the frontend calls to connect to the SH-201. Every status
//! change also goes out as the [`STATUS_EVENT`] event, numbered so that the
//! frontend can tell the latest status from one that arrives late.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use midi_transport::{MidiTransport, MidirTransport, TransportError};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use usb_transport::UsbMidiTransport;
use win_pnp::{DeviceNode, Driver};

use crate::emulator::EmulatorTransport;
use crate::session::{Session, SessionError, Status};

/// The event that carries each [`StatusUpdate`] to the frontend.
pub const STATUS_EVENT: &str = "connection-status";

const USB: &str = "usb";
const USB_LABEL: &str = "SH-201 (USB)";
const EMULATOR: &str = "emulator";
const EMULATOR_LABEL: &str = "Emulator (no hardware)";
const MIDI_PREFIX: &str = "midi:";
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

/// The app's connection to the SH-201: at most one session at a time.
pub struct Connection {
    /// Held while connecting or disconnecting, so those take turns.
    session: Mutex<Option<Session>>,
    board: Arc<Board>,
    emulator_unplugged: Arc<AtomicBool>,
}

impl Connection {
    /// `publish` gets every status change.
    pub fn new(publish: impl Fn(&StatusUpdate) + Send + Sync + 'static) -> Self {
        Self {
            session: Mutex::new(None),
            board: Arc::new(Board {
                latest: Mutex::new(StatusUpdate::default()),
                publish: Box::new(publish),
            }),
            emulator_unplugged: Arc::default(),
        }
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
        if let Some(previous) = session.take() {
            previous.stop();
        }
        let Some(target) = Target::from_id(id) else {
            let error = SessionError::Transport(TransportError::PortNotFound(id.to_string()));
            return self.board.set(error.status());
        };
        self.board.set(Status::Connecting {
            connection: target.label(),
        });
        let board = Arc::clone(&self.board);
        let started = self.open(&target).and_then(|transport| {
            Session::start(transport, target.label(), move |status| {
                board.set(status);
            })
        });
        match started {
            Ok(started) => {
                *session = Some(started);
                self.board.latest()
            }
            Err(error) => self.board.set(error.status()),
        }
    }

    /// Ends the session, if any.
    pub fn disconnect(&self) -> StatusUpdate {
        let mut session = lock(&self.session);
        if let Some(previous) = session.take() {
            previous.stop();
        }
        self.board.set(Status::Disconnected)
    }

    pub fn status(&self) -> StatusUpdate {
        self.board.latest()
    }

    /// Makes the emulator act as if its cable was pulled.
    pub fn unplug_emulator(&self) {
        self.emulator_unplugged.store(true, Ordering::Relaxed);
    }

    fn open(&self, target: &Target) -> Result<Box<dyn MidiTransport + Send>, SessionError> {
        Ok(match target {
            Target::Usb => Box::new(UsbMidiTransport::open().map_err(|error| match error {
                TransportError::PortNotFound(_) => usb_not_found(),
                error => SessionError::Transport(error),
            })?),
            Target::Midi(port) => Box::new(MidirTransport::open(port, port)?),
            Target::Emulator => {
                self.emulator_unplugged.store(false, Ordering::Relaxed);
                Box::new(EmulatorTransport::new(Arc::clone(&self.emulator_unplugged)))
            }
        })
    }
}

/// Why nusb found no SH-201. nusb lists only an SH-201 that runs WinUSB,
/// but Windows' PnP API also shows one without a driver or with another one.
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

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    use super::*;
    use crate::session::Problem;

    /// A connection whose published updates arrive on the returned channel.
    fn connection() -> (Connection, Receiver<StatusUpdate>) {
        let (sender, published) = mpsc::channel();
        let connection = Connection::new(move |update| {
            let _ignored = sender.send(update.clone());
        });
        (connection, published)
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
