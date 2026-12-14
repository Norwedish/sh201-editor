//! USB-MIDI to the SH-201 without a vendor driver. On Windows no driver
//! exposes the SH-201's MIDI port, so the editor talks to the USB interface
//! itself, through Microsoft's WinUSB driver and `nusb`.
//!
//! - [`packet`]: the USB-MIDI 1.0 event packet codec.
//! - [`transport`]: [`UsbMidiTransport`], a `MidiTransport` over a [`UsbMidiPipe`].
//! - [`nusb_pipe`]: [`NusbPipe`], the pipe to the real SH-201.

pub mod nusb_pipe;
pub mod packet;
pub mod transport;

pub use nusb_pipe::NusbPipe;
pub use packet::{PackError, Packet, Unpacker, pack};
pub use transport::{UsbError, UsbMidiPipe, UsbMidiTransport};
