//! Protocol core for the Roland SH-201.
//!
//! This crate has no I/O. It turns SH-201 parameters into Roland SysEx
//! messages and back, based on Roland's public MIDI Implementation (v1.00).

pub mod address;
pub mod audio_filter;
pub mod cc;
pub mod map;
pub mod params;
pub mod patch;
pub mod pattern;
pub mod program;
pub mod random;
pub mod sysex;
pub mod syx;

pub use address::Address;
pub use sysex::{DeviceId, Message};
