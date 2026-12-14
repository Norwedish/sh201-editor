//! The pipe to the real SH-201, through `nusb`. On Windows this needs
//! Microsoft's WinUSB driver bound to the device (`docs/design/winusb-setup.md`).

use std::io::{self, Read, Write};
use std::time::Duration;

use midi_transport::TransportError;
use nusb::MaybeFuture;
use nusb::io::{EndpointRead, EndpointWrite};
use nusb::transfer::{Bulk, In, Out};

use crate::transport::{UsbError, UsbMidiPipe, UsbMidiTransport};

const ROLAND: u16 = 0x0582;
const SH201: u16 = 0x00AD;
const MIDI_INTERFACE: u8 = 2;
const MIDI_OUT: u8 = 0x03;
const MIDI_IN: u8 = 0x84;
/// Packet size of both MIDI endpoints (hardware session 1).
const MAX_PACKET: usize = 32;
/// IN transfers kept waiting, so the host keeps asking the SH-201 for data
/// between reads and its 64-event buffer does not fill up.
const READ_TRANSFERS: usize = 8;
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

/// The bulk endpoints of the SH-201's MIDI interface (interface 2).
pub struct NusbPipe {
    _interface: nusb::Interface,
    writer: EndpointWrite<Bulk>,
    reader: EndpointRead<Bulk>,
}

impl NusbPipe {
    /// Opens the MIDI interface of the first SH-201 found. It keeps the
    /// alternate setting: WinUSB selects alt 0 (bulk IN) when the interface
    /// opens, and changing it would lose a packet (hardware session 2).
    pub fn open() -> Result<Self, TransportError> {
        let info = nusb::list_devices()
            .wait()
            .map_err(open_error)?
            .find(|info| info.vendor_id() == ROLAND && info.product_id() == SH201)
            .ok_or_else(|| TransportError::PortNotFound("SH-201 (USB)".to_string()))?;
        let device = info.open().wait().map_err(open_error)?;
        let interface = device
            .claim_interface(MIDI_INTERFACE)
            .wait()
            .map_err(open_error)?;
        let writer = interface
            .endpoint::<Bulk, Out>(MIDI_OUT)
            .map_err(open_error)?
            .writer(MAX_PACKET)
            .with_write_timeout(WRITE_TIMEOUT);
        let reader = interface
            .endpoint::<Bulk, In>(MIDI_IN)
            .map_err(open_error)?
            .reader(MAX_PACKET)
            .with_num_transfers(READ_TRANSFERS);
        Ok(Self {
            _interface: interface,
            writer,
            reader,
        })
    }
}

impl UsbMidiTransport<NusbPipe> {
    /// Opens the SH-201 over USB: [`NusbPipe::open`], then
    /// [`UsbMidiTransport::new`].
    pub fn open() -> Result<Self, TransportError> {
        Self::new(NusbPipe::open()?)
    }
}

impl UsbMidiPipe for NusbPipe {
    fn write(&mut self, data: &[u8]) -> Result<(), UsbError> {
        self.writer
            .write_all(data)
            .and_then(|()| self.writer.flush())
            .map_err(usb_error)
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, UsbError> {
        self.reader.set_read_timeout(timeout);
        let mut buffer = [0; MAX_PACKET];
        match self.reader.read(&mut buffer) {
            Ok(count) => Ok(Some(buffer[..count].to_vec())),
            Err(error) if error.kind() == io::ErrorKind::TimedOut => Ok(None),
            Err(error) => Err(usb_error(error)),
        }
    }
}

/// On Windows, a device that another program has open answers "access
/// denied" (hardware session 2), so that counts as busy.
fn open_error(error: nusb::Error) -> TransportError {
    match error.kind() {
        nusb::ErrorKind::Busy | nusb::ErrorKind::PermissionDenied => TransportError::Busy,
        nusb::ErrorKind::Disconnected => TransportError::Disconnected,
        _ => TransportError::Open(error.to_string()),
    }
}

/// nusb reports a transfer to a device that is gone as ConnectionAborted.
fn usb_error(error: io::Error) -> UsbError {
    if error.kind() == io::ErrorKind::ConnectionAborted {
        UsbError::Disconnected
    } else {
        UsbError::Other(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usb_transport_can_move_between_threads() {
        fn assert_send<T: Send>() {}
        assert_send::<UsbMidiTransport<NusbPipe>>();
    }

    #[test]
    fn a_vanished_device_is_reported_as_disconnected() {
        let error = io::Error::new(io::ErrorKind::ConnectionAborted, "gone");
        assert_eq!(usb_error(error), UsbError::Disconnected);
        let error = io::Error::other("stall");
        assert_eq!(usb_error(error), UsbError::Other("stall".to_string()));
    }
}
