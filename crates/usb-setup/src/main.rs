//! `sh201-usb-setup.exe` lets Windows use its own WinUSB driver for an
//! SH-201 that has no driver, and undoes that with `--undo`. It needs
//! administrator rights; the editor starts it through a UAC prompt. See
//! `docs/design/winusb-setup.md`.

#[cfg(windows)]
mod run;

use usb_setup::plan::{Action, Outcome};

const HELP: &str = "\
sh201-usb-setup lets Windows use its own USB driver, WinUSB, for the Roland
SH-201, so that the SH-201 Editor can reach it over USB. It needs
administrator rights.

  sh201-usb-setup          set up each SH-201 that is plugged in without a driver
  sh201-usb-setup --undo   remove the setup again, also for other USB ports
  sh201-usb-setup --check  say what the setup would do, and change nothing

Windows treats every USB port as a new device, so the setup is needed once
for each port. It never replaces a driver and touches no other device.

Exit codes: 0 done, 1 wrong arguments, 2 done but Windows needs a restart,
3 no SH-201 plugged in, 4 an SH-201 has another driver (left alone),
5 administrator rights needed, 6 failed, 7 (--check only) an SH-201 without
a driver is plugged in, so the setup has work to do.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match Action::from_args(&args) {
        Ok(Action::Help) => {
            println!("{HELP}");
            Outcome::Done
        }
        Ok(action) => perform(action),
        Err(problem) => {
            eprintln!("{problem}\n\n{HELP}");
            Outcome::Usage
        }
    };
    std::process::exit(i32::from(outcome.exit_code()));
}

#[cfg(windows)]
fn perform(action: Action) -> Outcome {
    run::perform(action)
}

#[cfg(not(windows))]
fn perform(_action: Action) -> Outcome {
    eprintln!("sh201-usb-setup is for Windows. On Linux the SH-201 needs no setup.");
    Outcome::Failed
}
