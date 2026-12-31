//! The SH-201's sound over USB. It is 24-bit stereo at 44 100 Hz in both
//! directions, in one packet per millisecond (`docs/hardware-findings.md`).
//! On Windows no driver carries it, so this crate does, over Microsoft's
//! WinUSB driver (`spec/SPEC-audio-bridge.md`).
//!
//! - [`format`]: the sizes, the samples, and how many frames a packet holds.
//! - [`Device`], [`IsoIn`] and [`IsoOut`] (Windows): the open SH-201 and its
//!   two streams, with one transfer per packet.
//! - [`MidiIn`] (Windows): MIDI from the same open device, for
//!   `usb-transport`, because the SH-201 can be open only once.
//!
//! Unsafe code is only in the `sys` module, because WinUSB has no safe
//! binding for isochronous transfers (the owner's decision of 2026-12-29).
//! Every unsafe block there holds one operation and says why it is sound.

pub mod error;
pub mod format;
#[cfg(windows)]
#[allow(unsafe_code)]
mod sys;

pub use error::AudioError;
#[cfg(windows)]
pub use sys::device::{Device, PipeInfo};
#[cfg(windows)]
pub use sys::iso::{IsoIn, IsoOut, Received};
#[cfg(windows)]
pub use sys::midi::MidiIn;
#[cfg(windows)]
pub use sys::thread::{ProAudio, stop_on_ctrl_c, stop_requested};
