//! The actions, carried out with Windows' PnP API through win-pnp.

use usb_setup::plan::{Action, Outcome, SetupStep, UndoStep, sentence, setup_step, undo_step};
use win_pnp::{DeviceNode, Driver, PnpError};

pub fn perform(action: Action) -> Outcome {
    match action {
        Action::Setup => setup(),
        Action::Undo => undo(),
        Action::Check => check(),
        Action::Help => Outcome::Done,
    }
}

fn setup() -> Outcome {
    let nodes = match plugged_in() {
        Ok(nodes) => nodes,
        Err(outcome) => return outcome,
    };
    nodes.iter().map(set_up).max().unwrap_or(Outcome::NotFound)
}

fn set_up(node: &DeviceNode) -> Outcome {
    let name = name(node);
    match setup_step(node) {
        SetupStep::Install => install(node, &name),
        SetupStep::AlreadySetUp => already_set_up(node, &name),
        SetupStep::OtherDriver(service) => {
            println!(
                "{} runs the driver {service:?}. The setup leaves it alone.",
                sentence(&name)
            );
            Outcome::OtherDriver
        }
        SetupStep::Skip => Outcome::Done,
    }
}

fn install(node: &DeviceNode, name: &str) -> Outcome {
    println!("Setting up {name}...");
    let done = match win_pnp::install_winusb(&node.instance_id) {
        Ok(done) => done,
        Err(error) => return refused_or_failed("installing WinUSB", &error),
    };
    if done.needs_restart {
        println!("Done. Windows needs a restart to finish.");
        return Outcome::NeedsRestart;
    }
    // Check the result as Windows reports it now.
    let now = match win_pnp::present_sh201_nodes() {
        Ok(nodes) => nodes
            .into_iter()
            .find(|other| other.instance_id.eq_ignore_ascii_case(&node.instance_id)),
        Err(error) => return failed("checking the result", &error),
    };
    match now {
        Some(now) if now.driver == Driver::WinUsb && now.problem.is_none() => {
            println!("Done: {name} now runs WinUSB.");
            Outcome::Done
        }
        Some(now) => {
            eprintln!(
                "After the setup, {name} runs {:?} with problem code {:?}.",
                now.driver, now.problem
            );
            Outcome::Failed
        }
        None => {
            eprintln!(
                "{} went away during the setup. Plug it in again and repeat it.",
                sentence(name)
            );
            Outcome::Failed
        }
    }
}

fn already_set_up(node: &DeviceNode, name: &str) -> Outcome {
    match node.problem {
        None => {
            println!("{} is set up already: it runs WinUSB.", sentence(name));
            Outcome::Done
        }
        Some(problem) => {
            eprintln!(
                "{} runs WinUSB, but Windows reports problem code {problem}.",
                sentence(name)
            );
            Outcome::Failed
        }
    }
}

fn undo() -> Outcome {
    let nodes = match win_pnp::all_sh201_nodes() {
        Ok(nodes) => nodes,
        Err(error) => return failed("reading Windows' device list", &error),
    };
    let mut outcome = Outcome::Done;
    let mut removed = 0;
    for node in &nodes {
        let name = name(node);
        match undo_step(node) {
            UndoStep::Uninstall => match win_pnp::uninstall_device(&node.instance_id) {
                Ok(done) => {
                    removed += 1;
                    println!("Removed the setup of {name}.");
                    if done.needs_restart {
                        outcome = outcome.max(Outcome::NeedsRestart);
                    }
                }
                Err(error) => {
                    let result = refused_or_failed("removing the setup", &error);
                    if result == Outcome::NeedsAdmin {
                        return result;
                    }
                    outcome = outcome.max(result);
                }
            },
            UndoStep::OtherBinding(inf) => println!(
                "{} runs WinUSB through {inf}, which another tool such as Zadig \
                 installed. Undo that with the same tool.",
                sentence(&name)
            ),
            UndoStep::Nothing => {}
        }
    }
    if removed == 0 {
        println!("There is no setup to undo.");
        return outcome;
    }
    // A connected SH-201 comes back without a driver, as before the setup.
    match win_pnp::scan_for_hardware_changes() {
        Ok(()) => println!(
            "Windows scanned for hardware. If the SH-201 does not appear under \
             \"Other devices\" in Device Manager, scan again there or plug it in again."
        ),
        Err(error) => eprintln!(
            "Scanning for hardware failed ({error}). Plug the SH-201 in again, or use \
             \"Scan for hardware changes\" in Device Manager."
        ),
    }
    if outcome == Outcome::NeedsRestart {
        println!("Windows needs a restart to finish.");
    }
    outcome
}

fn check() -> Outcome {
    let nodes = match plugged_in() {
        Ok(nodes) => nodes,
        Err(outcome) => return outcome,
    };
    let mut outcome = Outcome::Done;
    for node in &nodes {
        let name = name(node);
        let result = match setup_step(node) {
            SetupStep::Install => match win_pnp::winusb_driver(&node.instance_id) {
                Ok(driver) => {
                    println!(
                        "{} has no driver. The setup would install \"{}\" from {}.",
                        sentence(&name),
                        driver.description,
                        driver.inf_file
                    );
                    Outcome::SetupNeeded
                }
                Err(error) => failed("finding Windows' WinUSB driver", &error),
            },
            SetupStep::AlreadySetUp => already_set_up(node, &name),
            SetupStep::OtherDriver(service) => {
                println!(
                    "{} runs the driver {service:?}. The setup would leave it alone.",
                    sentence(&name)
                );
                Outcome::OtherDriver
            }
            SetupStep::Skip => Outcome::Done,
        };
        outcome = outcome.max(result);
    }
    outcome
}

/// The SH-201 nodes that are plugged in, or the outcome when there are none.
fn plugged_in() -> Result<Vec<DeviceNode>, Outcome> {
    match win_pnp::present_sh201_nodes() {
        Ok(nodes) if nodes.is_empty() => {
            println!("No SH-201 is plugged in. Connect it by USB, switch it on, and try again.");
            Err(Outcome::NotFound)
        }
        Ok(nodes) => Ok(nodes),
        Err(error) => Err(failed("reading Windows' device list", &error)),
    }
}

/// How the helper names a node: by the USB port, which tells the nodes of
/// one SH-201 apart.
fn name(node: &DeviceNode) -> String {
    match &node.location {
        Some(location) => format!("the SH-201 at {location}"),
        None => format!("the SH-201 {}", node.instance_id),
    }
}

fn refused_or_failed(what: &str, error: &PnpError) -> Outcome {
    if error.is_access_denied() {
        eprintln!(
            "Windows refused: {what} needs administrator rights. The editor asks for them \
             with a UAC prompt; from a command prompt, run this as administrator."
        );
        Outcome::NeedsAdmin
    } else {
        failed(what, error)
    }
}

fn failed(what: &str, error: &PnpError) -> Outcome {
    eprintln!("{what} failed: {error}");
    Outcome::Failed
}
