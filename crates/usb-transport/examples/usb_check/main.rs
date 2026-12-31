//! Hardware check of the USB transport (Tasks 16 and 44). `identity`,
//! `backup` and `monitor` only read: they send an Identity Request or RQ1
//! data requests, and listen. `restore` writes the 32 user patches from a
//! backup folder, and `check-files` checks such a folder without the synth.
//! It needs Windows, with WinUSB for the SH-201 (`docs/design/winusb-setup.md`).
//!
//! ```text
//! usb_check identity
//! usb_check backup      [--compare DIR] [--to NEW-DIR]
//! usb_check monitor     [--seconds N]
//! usb_check check-files --from DIR
//! usb_check restore     --from DIR [--gap-ms N]
//! ```
//!
//! A backup folder holds `user-01.syx` to `user-32.syx`. With `--sound`, the
//! sound of the SH-201 runs meanwhile over the same connection: what it sends
//! is thrown away, and it gets silence.

#[cfg(windows)]
mod check;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    check::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("usb_check needs Windows; elsewhere, use midi_check of midi-transport");
}
