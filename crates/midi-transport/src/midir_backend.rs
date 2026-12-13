//! The operating system's MIDI ports through midir: ALSA on Linux, WinMM on Windows.

use std::fmt;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

use crate::assembler::Assembler;
use crate::{MidiTransport, TransportError};

const CLIENT_NAME: &str = "SH-201 Editor";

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

    /// When nothing arrives in time, this checks the port list, so an
    /// unplugged device is reported as [`TransportError::Disconnected`].
    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
        match self.incoming.recv_timeout(timeout) {
            Ok(message) => Ok(Some(message)),
            Err(RecvTimeoutError::Timeout) if self.is_present()? => Ok(None),
            Err(_) => Err(TransportError::Disconnected),
        }
    }
}
