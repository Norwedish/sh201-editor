//! The pipe to the real SH-201, over Microsoft's WinUSB driver
//! (`docs/design/winusb-setup.md`). It shares the open device with the sound,
//! because only one program, and only once, can have the SH-201 open.

use std::sync::Arc;
use std::time::Duration;

use midi_transport::TransportError;
use usb_audio::{AudioError, Device, MidiIn};

use crate::transport::{UsbError, UsbMidiPipe, UsbMidiTransport};

/// The MIDI endpoints of the open SH-201.
pub struct SynthPipe {
    device: Arc<Device>,
    reader: MidiIn,
}

impl SynthPipe {
    /// Starts reading MIDI. It keeps the alternate setting of the MIDI
    /// interface: WinUSB selects alt 0 (bulk IN) when the device opens, and
    /// changing it would lose a packet (hardware session 2).
    pub fn new(device: Arc<Device>) -> Result<Self, TransportError> {
        let reader = MidiIn::start(&device).map_err(open_error)?;
        Ok(Self { device, reader })
    }
}

impl UsbMidiTransport<SynthPipe> {
    /// Opens the first SH-201 found, for MIDI only.
    pub fn open() -> Result<Self, TransportError> {
        Self::open_shared().map(|(transport, _)| transport)
    }

    /// The same, with the open device, for its sound.
    pub fn open_shared() -> Result<(Self, Arc<Device>), TransportError> {
        let device = Arc::new(Device::open().map_err(open_error)?);
        Ok((Self::over(Arc::clone(&device))?, device))
    }

    /// MIDI over an SH-201 that is already open.
    pub fn over(device: Arc<Device>) -> Result<Self, TransportError> {
        Self::new(SynthPipe::new(device)?)
    }
}

impl UsbMidiPipe for SynthPipe {
    fn write(&mut self, data: &[u8]) -> Result<(), UsbError> {
        self.device.write_midi(data).map_err(usb_error)
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, UsbError> {
        self.reader.read(timeout).map_err(usb_error)
    }
}

fn open_error(error: AudioError) -> TransportError {
    match error {
        AudioError::NotFound => TransportError::PortNotFound("SH-201 (USB)".to_string()),
        AudioError::Busy => TransportError::Busy,
        AudioError::Disconnected => TransportError::Disconnected,
        error => TransportError::Open(error.to_string()),
    }
}

fn usb_error(error: AudioError) -> UsbError {
    match error {
        AudioError::Disconnected => UsbError::Disconnected,
        error => UsbError::Other(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usb_transport_can_move_between_threads() {
        fn assert_send<T: Send>() {}
        assert_send::<UsbMidiTransport<SynthPipe>>();
    }

    #[test]
    fn a_vanished_device_is_reported_as_disconnected() {
        assert_eq!(usb_error(AudioError::Disconnected), UsbError::Disconnected);
        let error = AudioError::Windows {
            call: "WinUsb_ReadPipe",
            code: 31,
        };
        assert_eq!(usb_error(error.clone()), UsbError::Other(error.to_string()));
    }

    #[test]
    fn a_missing_and_a_busy_synth_are_told_apart() {
        assert_eq!(
            open_error(AudioError::NotFound),
            TransportError::PortNotFound("SH-201 (USB)".to_string())
        );
        assert_eq!(open_error(AudioError::Busy), TransportError::Busy);
    }
}
