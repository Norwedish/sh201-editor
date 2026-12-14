//! The operating system's MIDI ports through midir: ALSA on Linux, WinMM on Windows.

use std::fmt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

use crate::assembler::Assembler;
use crate::{MidiTransport, TransportError};

const CLIENT_NAME: &str = "SH-201 Editor";
/// How often a receive that times out checks the port list. Every check
/// opens the system's MIDI client anew, so a caller that polls often must
/// not check each time.
const PRESENCE_CHECK_INTERVAL: Duration = Duration::from_millis(500);

/// The MIDI port names the operating system offers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PortNames {
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

/// A connection to an input and an output port of the operating system.
pub struct MidirTransport {
    output: MidiOutputConnection,
    _input: MidiInputConnection<()>,
    incoming: Receiver<Vec<u8>>,
    input_name: String,
    output_name: String,
    /// When `receive` last checked the port list.
    last_presence_check: Option<Instant>,
}

impl MidirTransport {
    /// The names of the MIDI input and output ports the operating system offers.
    pub fn port_names() -> Result<PortNames, TransportError> {
        let input = MidiInput::new(CLIENT_NAME).map_err(open_error)?;
        let output = MidiOutput::new(CLIENT_NAME).map_err(open_error)?;
        Ok(PortNames {
            inputs: input
                .ports()
                .iter()
                .filter_map(|port| input.port_name(port).ok())
                .collect(),
            outputs: output
                .ports()
                .iter()
                .filter_map(|port| output.port_name(port).ok())
                .collect(),
        })
    }

    /// Opens the input and output port with these names. Clock and Active
    /// Sensing messages are filtered out; the SH-201 sends Active Sensing
    /// about every 250 ms.
    pub fn open(input_name: &str, output_name: &str) -> Result<Self, TransportError> {
        let mut input = MidiInput::new(CLIENT_NAME).map_err(open_error)?;
        input.ignore(Ignore::TimeAndActiveSense);
        let input_port = input
            .ports()
            .into_iter()
            .find(|port| input.port_name(port).is_ok_and(|name| name == input_name))
            .ok_or_else(|| TransportError::PortNotFound(input_name.to_string()))?;
        let output = MidiOutput::new(CLIENT_NAME).map_err(open_error)?;
        let output_port = output
            .ports()
            .into_iter()
            .find(|port| output.port_name(port).is_ok_and(|name| name == output_name))
            .ok_or_else(|| TransportError::PortNotFound(output_name.to_string()))?;

        let (sender, incoming) = mpsc::channel();
        let mut assembler = Assembler::default();
        let input_connection = input
            .connect(
                &input_port,
                "SH-201 Editor input",
                move |_timestamp, piece, _| {
                    for message in assembler.push(piece) {
                        // Sending fails only after the transport was dropped.
                        let _ignored = sender.send(message);
                    }
                },
                (),
            )
            .map_err(open_error)?;
        let output_connection = output
            .connect(&output_port, "SH-201 Editor output")
            .map_err(open_error)?;
        Ok(Self {
            output: output_connection,
            _input: input_connection,
            incoming,
            input_name: input_name.to_string(),
            output_name: output_name.to_string(),
            last_presence_check: None,
        })
    }

    /// Whether the operating system still offers both ports. An unplugged
    /// device disappears from the port list. ALSA drops messages sent to a
    /// port that is gone without reporting an error, so the port list is how
    /// to notice. A device unplugged and plugged back in between two checks
    /// can return under the same name, but the connection to it is lost:
    /// reopen the ports when requests keep timing out.
    pub fn is_present(&self) -> Result<bool, TransportError> {
        let names = Self::port_names()?;
        Ok(names.inputs.contains(&self.input_name) && names.outputs.contains(&self.output_name))
    }
}

fn open_error(error: impl fmt::Display) -> TransportError {
    TransportError::Open(error.to_string())
}

impl MidiTransport for MidirTransport {
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError> {
        match self.output.send(message) {
            Ok(()) => Ok(()),
            Err(_) if !self.is_present()? => Err(TransportError::Disconnected),
            Err(error) => Err(TransportError::Send(error.to_string())),
        }
    }

    /// When nothing arrives in time, this checks the port list, at most
    /// every half second, so an unplugged device is reported as
    /// [`TransportError::Disconnected`].
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
        match self.incoming.recv_timeout(timeout) {
            Ok(message) => Ok(Some(message)),
            Err(RecvTimeoutError::Timeout) => {
                let now = Instant::now();
                if !presence_check_due(self.last_presence_check, now) {
                    return Ok(None);
                }
                self.last_presence_check = Some(now);
                if self.is_present()? {
                    Ok(None)
                } else {
                    Err(TransportError::Disconnected)
                }
            }
            Err(RecvTimeoutError::Disconnected) => Err(TransportError::Disconnected),
        }
    }
}

/// Whether a receive that timed out should check the port list again.
fn presence_check_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|at| now.duration_since(at) >= PRESENCE_CHECK_INTERVAL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_list_is_checked_at_most_every_half_second() {
        let now = Instant::now();
        assert!(presence_check_due(None, now));
        assert!(!presence_check_due(Some(now), now));
        let earlier = now.checked_sub(Duration::from_millis(600)).unwrap();
        assert!(presence_check_due(Some(earlier), now));
    }
}
