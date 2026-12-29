//! The audio trial on the SH-201 (Tasks 42 and 43). It answers the open
//! questions of `spec/SPEC-audio-bridge.md` before anything is built on them:
//! whether short packets reach the synth, whether both streams run without
//! gaps, whether the PC's sound comes back, and whether MIDI keeps working.
//! It needs Windows, the WinUSB driver, and the editor closed.
//!
//! ```text
//! trial info
//! trial receive [--seconds N] [--wav FILE] [--midi] [--busy]
//! trial send    --yes-send [--seconds N] [--margin MS] [--midi] [--busy]
//! trial both    [--tone --yes-send] [--seconds N] [--margin MS] [--wav FILE] [--midi] [--busy]
//! ```
//!
//! - `info` only asks WinUSB for the endpoints.
//! - `send` plays a tone of 440 Hz at -20 dBFS on the synth's outputs.
//! - `both` sends as many frames as arrive: silence, or the tone with
//!   `--tone`.
//! - `--yes-send` says that the owner agrees to hear the tone. Without it,
//!   only silence can go to the synth.
//! - `--margin` is how many packets of 1 ms wait to be sent.
//! - `--midi` reads the temporary patch every few seconds meanwhile. It only
//!   reads.
//! - `--busy` keeps every processor of the PC at work meanwhile.

// Elsewhere only the tests of these modules use them.
#![cfg_attr(not(windows), allow(dead_code))]

mod options;
#[cfg(windows)]
mod run;
mod signal;

use std::process::ExitCode;

fn main() -> ExitCode {
    let result = options::Options::parse(std::env::args().skip(1))
        .map_err(Into::into)
        .and_then(run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

type TrialResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
fn run(options: options::Options) -> TrialResult {
    run::run(&options)
}

#[cfg(not(windows))]
fn run(_options: options::Options) -> TrialResult {
    Err("the trial needs Windows; on Linux the kernel carries the sound".into())
}
