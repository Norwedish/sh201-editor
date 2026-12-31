//! USB-MIDI to the SH-201 without a vendor driver. On Windows no driver
//! exposes the SH-201's MIDI port, so the editor talks to the USB interface
//! itself, through Microsoft's WinUSB driver.
//!
//! - [`packet`]: the USB-MIDI 1.0 event packet codec.
//! - [`transport`]: [`UsbMidiTransport`], a `MidiTransport` over a [`UsbMidiPipe`].
//! - `synth_pipe` (Windows): `SynthPipe`, the pipe to the real SH-201.

pub mod packet;
#[cfg(windows)]
pub mod synth_pipe;
pub mod transport;

pub use packet::{PackError, Packet, Unpacker, pack};
#[cfg(windows)]
pub use synth_pipe::SynthPipe;
pub use transport::{UsbError, UsbMidiPipe, UsbMidiTransport};
