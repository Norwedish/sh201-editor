//! What the helper decides, apart from the Windows calls: the action asked
//! for, what to do with each SH-201 device node, and the exit code.

use win_pnp::{DeviceNode, Driver};

/// What the helper was asked to do. It takes no other input: it finds the
/// SH-201's device nodes itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Install WinUSB on each SH-201 without a driver that is plugged in.
    Setup,
    /// Uninstall each SH-201 device node that runs WinUSB from Windows'
    /// own `winusb.inf`, also nodes of other USB ports.
    Undo,
    /// Say what the setup would do, and change nothing.
    Check,
    Help,
}

impl Action {
    /// The action from the command line arguments, without the program name.
    pub fn from_args(args: &[String]) -> Result<Self, String> {
        match args {
            [] => Ok(Self::Setup),
            [one] => match one.as_str() {
                "--undo" => Ok(Self::Undo),
                "--check" => Ok(Self::Check),
                "--help" | "-h" | "/?" => Ok(Self::Help),
                other => Err(format!("unknown argument {other:?}")),
            },
            _ => Err("give at most one of --undo, --check and --help".to_string()),
        }
    }
}

/// What the setup does with one SH-201 device node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupStep {
    Install,
    /// It runs WinUSB already.
    AlreadySetUp,
    /// It runs this other driver, which the setup never replaces.
    OtherDriver(String),
    /// It is not plugged in, or its hardware ID is not exactly the SH-201's.
    Skip,
}

pub fn setup_step(node: &DeviceNode) -> SetupStep {
    if !node.present || !node.has_sh201_hardware_id() {
        return SetupStep::Skip;
    }
    match &node.driver {
        Driver::None => SetupStep::Install,
        Driver::WinUsb => SetupStep::AlreadySetUp,
        Driver::Other(service) => SetupStep::OtherDriver(service.clone()),
    }
}

/// What the undo does with one SH-201 device node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoStep {
    Uninstall,
    /// WinUSB from another INF, such as one that Zadig made. Its driver
    /// package would bring it back, so it is undone with that tool instead.
    OtherBinding(String),
    Nothing,
}

pub fn undo_step(node: &DeviceNode) -> UndoStep {
    if !node.has_sh201_hardware_id() {
        return UndoStep::Nothing;
    }
    if node.is_our_winusb_binding() {
        return UndoStep::Uninstall;
    }
    match &node.driver {
        Driver::WinUsb => UndoStep::OtherBinding(
            node.driver_inf
                .clone()
                .unwrap_or_else(|| "an unknown INF".to_string()),
        ),
        Driver::None | Driver::Other(_) => UndoStep::Nothing,
    }
}

/// `text` with a capital first letter, for a message that starts with a
/// node's name, such as "the SH-201 at Port_#0002.Hub_#0002".
pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// How a run ended, from best to worst. When there are several SH-201
/// nodes, the worst outcome decides the exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    Done,
    /// Only from `--check`: an SH-201 without a driver is plugged in, so the
    /// setup has work to do. The installer offers the setup only then.
    SetupNeeded,
    /// Done, but Windows needs a restart to finish.
    NeedsRestart,
    /// No SH-201 is plugged in.
    NotFound,
    /// An SH-201 runs another driver, which was left alone.
    OtherDriver,
    /// Windows refused: the helper needs administrator rights.
    NeedsAdmin,
    Failed,
    /// The command line was wrong.
    Usage,
}

impl Outcome {
    /// Every outcome, from best to worst.
    pub const ALL: [Self; 8] = [
        Self::Done,
        Self::SetupNeeded,
        Self::NeedsRestart,
        Self::NotFound,
        Self::OtherDriver,
        Self::NeedsAdmin,
        Self::Failed,
        Self::Usage,
    ];

    /// The process exit code, which the editor reads.
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Done => 0,
            Self::Usage => 1,
            Self::NeedsRestart => 2,
            Self::NotFound => 3,
            Self::OtherDriver => 4,
            Self::NeedsAdmin => 5,
            Self::Failed => 6,
            Self::SetupNeeded => 7,
        }
    }

    /// The outcome behind one of the helper's exit codes, as Windows reports
    /// the code of a finished process.
    pub fn from_exit_code(code: u32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|outcome| u32::from(outcome.exit_code()) == code)
    }
}

#[cfg(test)]
mod tests {
    use win_pnp::{DeviceNode, Driver};

    use super::*;

    fn node(driver: Driver, driver_inf: Option<&str>) -> DeviceNode {
        DeviceNode {
            instance_id: r"USB\VID_0582&PID_00AD\8&1B878445&0&2".to_string(),
            present: true,
            hardware_ids: vec![
                r"USB\VID_0582&PID_00AD&REV_0100".to_string(),
                r"USB\VID_0582&PID_00AD".to_string(),
            ],
            location: Some("Port_#0002.Hub_#0002".to_string()),
            driver,
            driver_inf: driver_inf.map(str::to_string),
            problem: None,
        }
    }

    #[test]
    fn reads_the_action() {
        assert_eq!(Action::from_args(&[]), Ok(Action::Setup));
        assert_eq!(Action::from_args(&["--undo".into()]), Ok(Action::Undo));
        assert_eq!(Action::from_args(&["--check".into()]), Ok(Action::Check));
        assert_eq!(Action::from_args(&["--help".into()]), Ok(Action::Help));
        assert!(Action::from_args(&["--undo".into(), "--check".into()]).is_err());
        assert!(Action::from_args(&[r"USB\VID_0582&PID_00AD\1".into()]).is_err());
    }

    #[test]
    fn installs_only_on_an_sh201_without_a_driver() {
        assert_eq!(setup_step(&node(Driver::None, None)), SetupStep::Install);
    }

    #[test]
    fn never_replaces_a_driver() {
        assert_eq!(
            setup_step(&node(Driver::WinUsb, Some("winusb.inf"))),
            SetupStep::AlreadySetUp
        );
        assert_eq!(
            setup_step(&node(
                Driver::Other("usbaudio".to_string()),
                Some("oem3.inf")
            )),
            SetupStep::OtherDriver("usbaudio".to_string())
        );
    }

    #[test]
    fn skips_a_node_without_the_exact_hardware_id_or_not_plugged_in() {
        let mut interface = node(Driver::None, None);
        interface.hardware_ids = vec![r"USB\VID_0582&PID_00AD&MI_02".to_string()];
        assert_eq!(setup_step(&interface), SetupStep::Skip);
        let mut unplugged = node(Driver::None, None);
        unplugged.present = false;
        assert_eq!(setup_step(&unplugged), SetupStep::Skip);
    }

    #[test]
    fn undoes_only_its_own_binding() {
        assert_eq!(
            undo_step(&node(Driver::WinUsb, Some("winusb.inf"))),
            UndoStep::Uninstall
        );
        let mut unplugged = node(Driver::WinUsb, Some("winusb.inf"));
        unplugged.present = false;
        assert_eq!(undo_step(&unplugged), UndoStep::Uninstall);
        assert_eq!(
            undo_step(&node(Driver::WinUsb, Some("oem12.inf"))),
            UndoStep::OtherBinding("oem12.inf".to_string())
        );
        assert_eq!(undo_step(&node(Driver::None, None)), UndoStep::Nothing);
        assert_eq!(
            undo_step(&node(Driver::Other("usbaudio".to_string()), None)),
            UndoStep::Nothing
        );
        let mut interface = node(Driver::WinUsb, Some("winusb.inf"));
        interface.hardware_ids = vec![r"USB\VID_0582&PID_00AD&MI_02".to_string()];
        assert_eq!(undo_step(&interface), UndoStep::Nothing);
    }

    #[test]
    fn the_worst_outcome_decides_the_exit_code() {
        assert_eq!(Outcome::Done.max(Outcome::Failed), Outcome::Failed);
        assert_eq!(
            Outcome::NeedsRestart.max(Outcome::Done),
            Outcome::NeedsRestart
        );
        assert_eq!(
            Outcome::OtherDriver.max(Outcome::NeedsAdmin),
            Outcome::NeedsAdmin
        );
        assert_eq!(
            Outcome::ALL.map(Outcome::exit_code),
            [0, 7, 2, 3, 4, 5, 6, 1]
        );
    }

    #[test]
    fn a_check_that_finds_an_sh201_without_a_driver_exits_with_7() {
        // The installer offers the setup only then (Task 26).
        assert_eq!(Outcome::SetupNeeded.exit_code(), 7);
        assert_eq!(Outcome::from_exit_code(7), Some(Outcome::SetupNeeded));
        // With another SH-201 already set up, a setup is still needed.
        assert_eq!(
            Outcome::Done.max(Outcome::SetupNeeded),
            Outcome::SetupNeeded
        );
        // A problem with another SH-201 counts for more.
        assert_eq!(
            Outcome::SetupNeeded.max(Outcome::OtherDriver),
            Outcome::OtherDriver
        );
    }

    #[test]
    fn starts_a_sentence_with_a_capital() {
        assert_eq!(
            sentence("the SH-201 at Port_#0002"),
            "The SH-201 at Port_#0002"
        );
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn reads_an_exit_code_back() {
        for outcome in Outcome::ALL {
            assert_eq!(
                Outcome::from_exit_code(u32::from(outcome.exit_code())),
                Some(outcome)
            );
        }
        assert_eq!(Outcome::from_exit_code(99), None);
    }
}
