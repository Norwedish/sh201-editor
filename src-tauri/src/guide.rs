//! The setup guides (Task 27): "More about this", next to a connection
//! problem, opens the guide of this platform at the problem's section. The
//! guides' headings are the editor's own messages.

use crate::commands::open_with_system;
use crate::session::Problem;

/// Where the guides are: the docs of the main branch on GitHub.
const GUIDES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs/");

/// "More about this": opens the guide of this platform in the browser, at
/// the section about `problem`. HW-UNVERIFIED: that Explorer passes the part
/// after `#` on to the browser, on Windows.
#[tauri::command]
pub fn open_guide(problem: Problem) -> Result<(), String> {
    open_with_system(guide_url(problem, cfg!(windows)))
}

/// The guide's web address for `problem`, on Windows or on Linux.
pub fn guide_url(problem: Problem, windows: bool) -> String {
    let (file, section) = if windows {
        ("setup-windows.md", windows_section(problem))
    } else {
        ("setup-linux.md", linux_section(problem))
    };
    format!("{GUIDES}{file}#{section}")
}

/// The section of `docs/setup-windows.md`. A missing driver goes straight
/// to the steps of the setup.
fn windows_section(problem: Problem) -> &'static str {
    match problem {
        Problem::PortNotFound => "the-midi-port-is-not-there",
        Problem::UsbNotFound => "no-sh-201-found-on-usb",
        Problem::NeedsSetup => "set-up-usb-access",
        Problem::OtherDriver => "the-sh-201-uses-another-driver",
        Problem::Busy => "another-program-is-using-the-sh-201",
        Problem::NoReply => "the-sh-201-did-not-answer",
        Problem::NotAnSh201 => "this-is-not-an-sh-201",
        Problem::Lost => "the-connection-was-lost",
        Problem::Other => "something-went-wrong",
    }
}

/// The section of `docs/setup-linux.md`. Linux offers no USB option, so
/// the problems of USB never come up there.
fn linux_section(problem: Problem) -> &'static str {
    match problem {
        Problem::PortNotFound => "the-midi-port-is-not-there",
        Problem::NoReply => "the-sh-201-did-not-answer",
        Problem::NotAnSh201 => "this-is-not-an-sh-201",
        Problem::Lost => "the-connection-was-lost",
        Problem::Other => "something-went-wrong",
        Problem::UsbNotFound | Problem::NeedsSetup | Problem::OtherDriver | Problem::Busy => {
            "troubleshooting"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOWS_GUIDE: &str = include_str!("../../docs/setup-windows.md");
    const LINUX_GUIDE: &str = include_str!("../../docs/setup-linux.md");
    const GUIDES: &str = "https://github.com/Norwedish/sh201-editor/blob/main/docs/";

    const PROBLEMS: [Problem; 9] = [
        Problem::PortNotFound,
        Problem::UsbNotFound,
        Problem::NeedsSetup,
        Problem::OtherDriver,
        Problem::Busy,
        Problem::NoReply,
        Problem::NotAnSh201,
        Problem::Lost,
        Problem::Other,
    ];

    /// The anchors GitHub gives the headings of a Markdown file: lower case,
    /// without punctuation, with a hyphen for each space. Lines in code
    /// blocks are no headings.
    fn anchors(markdown: &str) -> Vec<String> {
        let mut in_code = false;
        let mut anchors = Vec::new();
        for line in markdown.lines() {
            if line.starts_with("```") {
                in_code = !in_code;
                continue;
            }
            let title = line.trim_start_matches('#');
            if in_code || title.len() == line.len() || !title.starts_with(' ') {
                continue;
            }
            anchors.push(
                title
                    .trim()
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
                    .map(|c| if c == ' ' { '-' } else { c })
                    .collect(),
            );
        }
        anchors
    }

    /// The section that the guide's address `url` of `file` points to.
    fn section<'a>(url: &'a str, file: &str) -> &'a str {
        url.strip_prefix(GUIDES)
            .and_then(|rest| rest.strip_prefix(file))
            .and_then(|rest| rest.strip_prefix('#'))
            .unwrap_or_else(|| panic!("{url} is not a section of {file} on GitHub"))
    }

    #[test]
    fn anchors_are_made_as_on_github() {
        let markdown = "# Title\n## Without USB: a MIDI interface\n```bash\n# not a heading\n```\n\
                        ### The SH-201 uses another driver\n#hashtag\ntext";
        assert_eq!(
            anchors(markdown),
            [
                "title",
                "without-usb-a-midi-interface",
                "the-sh-201-uses-another-driver"
            ]
        );
    }

    #[test]
    fn every_problem_opens_a_section_of_the_windows_guide() {
        let headings = anchors(WINDOWS_GUIDE);
        for problem in PROBLEMS {
            let url = guide_url(problem, true);
            let anchor = section(&url, "setup-windows.md");
            assert!(
                headings.iter().any(|heading| heading == anchor),
                "{problem:?}: docs/setup-windows.md has no heading for #{anchor}"
            );
        }
    }

    #[test]
    fn every_problem_opens_a_section_of_the_linux_guide() {
        let headings = anchors(LINUX_GUIDE);
        for problem in PROBLEMS {
            let url = guide_url(problem, false);
            let anchor = section(&url, "setup-linux.md");
            assert!(
                headings.iter().any(|heading| heading == anchor),
                "{problem:?}: docs/setup-linux.md has no heading for #{anchor}"
            );
        }
    }

    #[test]
    fn the_missing_driver_opens_the_steps_of_the_setup() {
        assert_eq!(
            guide_url(Problem::NeedsSetup, true),
            format!("{GUIDES}setup-windows.md#set-up-usb-access")
        );
    }

    #[test]
    fn each_message_opens_its_own_section() {
        assert_eq!(
            guide_url(Problem::Busy, true),
            format!("{GUIDES}setup-windows.md#another-program-is-using-the-sh-201")
        );
        assert_eq!(
            guide_url(Problem::NoReply, false),
            format!("{GUIDES}setup-linux.md#the-sh-201-did-not-answer")
        );
    }

    /// Linux offers no USB option, so its guide has no sections for them.
    #[test]
    fn problems_of_usb_open_the_troubleshooting_on_linux() {
        for problem in [
            Problem::UsbNotFound,
            Problem::NeedsSetup,
            Problem::OtherDriver,
            Problem::Busy,
        ] {
            assert_eq!(
                guide_url(problem, false),
                format!("{GUIDES}setup-linux.md#troubleshooting")
            );
        }
    }

    #[test]
    fn the_frontend_names_the_problems_as_the_status_does() {
        for problem in PROBLEMS {
            let name = serde_json::to_string(&problem).expect("a problem serializes");
            let back: Problem = serde_json::from_str(&name).expect("a problem deserializes");
            assert_eq!(back, problem);
        }
        let problem: Problem = serde_json::from_str("\"needsSetup\"").expect("camelCase");
        assert_eq!(problem, Problem::NeedsSetup);
    }
}
