//! Carries the SH-201's sound to the PC's sound devices and back
//! (`spec/SPEC-audio-bridge.md`).
//!
//! - [`ring`]: frames from one thread to another, without waiting.
//! - [`follow`]: the converter between two clocks that never run equally fast.
//! - [`samples`]: the SH-201's 24-bit samples to the converter's and back.

pub mod follow;
pub mod ring;
pub mod samples;

pub use follow::{BridgeError, Counters, Follower, Settings, bridge};
pub use ring::{Reader, Writer};

/// One frame: a left and a right sample, from -1 to 1.
pub type Frame = [f32; 2];
