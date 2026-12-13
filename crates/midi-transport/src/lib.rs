//! Sending and receiving complete MIDI messages to and from the SH-201.

use std::fmt;
use std::time::Duration;

mod assembler;
pub mod loopback;
pub mod midir_backend;

pub use loopback::{Device, Loopback};
pub use midir_backend::{MidirTransport, PortNames};

/// Why a transport failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// Opening the MIDI system or a port failed.
    Open(String),
    /// No port with this name.
    PortNotFound(String),
    /// A message could not be sent.
    Send(String),
    /// The connection is gone, for example because the device was unplugged.
    Disconnected,
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(reason) => write!(f, "could not open MIDI: {reason}"),
            Self::PortNotFound(name) => write!(f, "no MIDI port named {name:?}"),
            Self::Send(reason) => write!(f, "could not send: {reason}"),
            Self::Disconnected => write!(f, "the MIDI connection is gone"),
        }
    }
}

impl std::error::Error for TransportError {}

/// A connection that carries complete MIDI messages: channel messages, and
/// SysEx from F0 to F7. Dropping it closes the connection.
pub trait MidiTransport {
    /// Sends one complete MIDI message.
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError>;

    /// Waits up to `timeout` for the next complete message. `Ok(None)` when
    /// nothing arrived in time, [`TransportError::Disconnected`] when the
    /// device is gone.
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError>;
}
