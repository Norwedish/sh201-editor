//! USB-MIDI to the SH-201 without a vendor driver. On Windows no driver
//! exposes the SH-201's MIDI port, so the editor talks to the USB interface
//! itself, through WinUSB and libusb.
//!
//! So far this crate holds the USB-MIDI 1.0 event packet codec.

pub mod packet;

pub use packet::{PackError, Packet, Unpacker, pack};
