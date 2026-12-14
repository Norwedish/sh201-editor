//! The device session: it checks that a transport leads to an SH-201, then
//! watches the connection in a thread until it ends.

use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, TransportError};
use serde::Serialize;
use sh201_core::sysex::{DeviceId, IdentityReply, Message, identity_request, parse};

/// How long to wait for the identity reply.
const IDENTITY_TIMEOUT: Duration = Duration::from_secs(1);
/// Identity requests before giving up. Over USB the first packet after an
/// alternate-setting change can be lost (hardware session 2), so a second
/// request is worth it.
const IDENTITY_ATTEMPTS: usize = 2;
/// How often the watching thread checks whether it should stop.
const WATCH_INTERVAL: Duration = Duration::from_millis(100);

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

/// A connected session: a thread that owns the transport and reports when
/// the connection ends.
pub struct Session {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    /// Identifies the device behind `transport`, reports it as connected,
    /// then watches the connection in a thread. `report` gets the connected
    /// status, and later how the connection ended if it ends on its own.
    pub fn start(
        mut transport: Box<dyn MidiTransport + Send>,
        connection: String,
        report: impl Fn(Status) + Send + 'static,
    ) -> Result<Self, SessionError> {
        let reply = identify(transport.as_mut())?;
        // Reported before the thread starts, so a connection lost right away
        // is reported after it, not before.
        report(Status::Connected {
            connection,
            device_id: reply.device.value(),
            revision: reply.revision,
        });
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::spawn(move || watch(transport, &stopped, &report));
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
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
        drop(self.stop.take());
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

fn watch(
    mut transport: Box<dyn MidiTransport + Send>,
    stopped: &Receiver<()>,
    report: &impl Fn(Status),
) {
    while matches!(stopped.try_recv(), Err(TryRecvError::Empty)) {
        // Incoming messages are for live editing (Task 20); for now only the
        // end of the connection matters.
        if let Err(error) = transport.receive(WATCH_INTERVAL) {
            report(SessionError::Transport(error).status());
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;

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

    fn connected() -> Status {
        Status::Connected {
            connection: "Test".to_string(),
            device_id: 0x10,
            revision: [0x00, 0x03, 0x00, 0x00],
        }
    }

    /// Starts a session and returns the statuses it reports.
    fn start(transport: Script) -> (Result<Session, SessionError>, Arc<Mutex<Vec<Status>>>) {
        let reports = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&reports);
        let session = Session::start(Box::new(transport), "Test".to_string(), move |status| {
            if let Ok(mut reports) = recorded.lock() {
                reports.push(status);
            }
        });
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
        let (session, reports) = start(transport);
        session.unwrap().join();
        assert_eq!(
            *reports.lock().unwrap(),
            vec![
                connected(),
                Status::Failed {
                    problem: Problem::Lost,
                    detail: TransportError::Disconnected.to_string(),
                }
            ]
        );
    }

    #[test]
    fn stopping_a_session_reports_nothing_more() {
        let (session, reports) = start(Script::new([Some(REPLY.to_vec())]));
        session.unwrap().stop();
        assert_eq!(*reports.lock().unwrap(), vec![connected()]);
    }

    #[test]
    fn a_failed_identification_reports_nothing() {
        let (session, reports) = start(Script::new([None, None]));
        assert!(matches!(session, Err(SessionError::NoReply)));
        assert!(reports.lock().unwrap().is_empty());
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
