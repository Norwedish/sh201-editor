//! Carries the SH-201's sound to the PC's sound devices and back
//! (`spec/SPEC-audio-bridge.md`).
//!
//! - [`ring`]: frames from one thread to another, without waiting.
//! - [`follow`]: the converter between two clocks that never run equally fast.
//! - [`devices`]: the PC's sound devices, behind traits.
//! - [`player`]: the synth's sound to one of them.
//! - [`sound`]: the stream, the player and the recording as a whole.
//! - `windows` (Windows): the real devices, through WASAPI.
//! - [`capturer`]: what the PC plays, for the synth.
//! - [`recorder`]: the synth's sound to WAV files.
//! - [`samples`]: the SH-201's 24-bit samples to the converter's and back.

pub mod capturer;
pub mod devices;
pub mod follow;
pub mod player;
pub mod recorder;
pub mod ring;
pub mod samples;
pub mod sound;
#[cfg(windows)]
pub mod windows;

pub use follow::{BridgeError, Converter, Counters, Follower, Settings, bridge};
pub use ring::{Reader, Writer, ring};

/// One frame: a left and a right sample, from -1 to 1.
pub type Frame = [f32; 2];
