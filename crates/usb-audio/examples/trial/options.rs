//! What the trial is asked to do.

use std::path::PathBuf;

const USAGE: &str = "usage: trial info | receive | send | both \
                     [--tone] [--yes-send] [--seconds N] [--margin MS] [--wav FILE] \
                     [--midi] [--busy]";
/// More than this cannot wait to be sent; see `run::OUT_SLOTS`.
const MAX_MARGIN: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Info,
    Receive,
    Send,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub command: Command,
    /// Whether the synth gets the tone. Only true with `--yes-send`.
    pub tone: bool,
    pub seconds: u64,
    /// The packets of 1 ms that wait to be sent.
    pub margin: usize,
    pub wav: Option<PathBuf>,
    pub midi: bool,
    pub busy: bool,
}

impl Options {
    pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let command = match args.next().as_deref() {
            Some("info") => Command::Info,
            Some("receive") => Command::Receive,
            Some("send") => Command::Send,
            Some("both") => Command::Both,
            _ => return Err(USAGE.to_string()),
        };
        let mut options = Self {
            command,
            tone: command == Command::Send,
            seconds: 10,
            margin: 4,
            wav: None,
            midi: false,
            busy: false,
        };
        let mut yes_send = false;
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or(format!("{flag} needs a value"));
            match flag.as_str() {
                "--tone" => options.tone = true,
                "--yes-send" => yes_send = true,
                "--seconds" => options.seconds = number(&flag, &value()?)?,
                "--margin" => options.margin = number(&flag, &value()?)?,
                "--wav" => options.wav = Some(value()?.into()),
                "--midi" => options.midi = true,
                "--busy" => options.busy = true,
                _ => return Err(format!("unknown option: {flag}\n{USAGE}")),
            }
        }
        if options.tone && !yes_send {
            return Err(
                "the tone plays on the synth's outputs: turn the volume down, \
                        and add --yes-send"
                    .to_string(),
            );
        }
        if options.tone && command == Command::Receive {
            return Err("receive sends nothing; use both".to_string());
        }
        if !(1..=MAX_MARGIN).contains(&options.margin) {
            return Err(format!("--margin goes from 1 to {MAX_MARGIN}"));
        }
        Ok(options)
    }
}

fn number<T: std::str::FromStr>(flag: &str, value: &str) -> Result<T, String> {
    value
        .parse()
        .map_err(|_| format!("{flag} needs a number, not {value}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Options, String> {
        Options::parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn the_tone_needs_the_owners_yes() {
        assert!(parse("send").is_err());
        assert!(parse("both --tone").is_err());
        assert!(parse("send --yes-send").unwrap().tone);
        assert!(parse("both --tone --yes-send").unwrap().tone);
    }

    #[test]
    fn without_asking_for_the_tone_both_sends_silence() {
        assert!(!parse("both").unwrap().tone);
        assert!(!parse("both --yes-send").unwrap().tone);
        assert!(!parse("receive --yes-send").unwrap().tone);
    }

    #[test]
    fn the_options_are_read() {
        let options = parse("both --seconds 600 --margin 3 --wav a.wav --midi --busy").unwrap();
        assert_eq!(options.seconds, 600);
        assert_eq!(options.margin, 3);
        assert_eq!(options.wav, Some(PathBuf::from("a.wav")));
        assert!(options.midi && options.busy);
    }

    #[test]
    fn mistakes_are_refused() {
        for line in [
            "",
            "play",
            "both --margin 0",
            "both --margin 33",
            "both --seconds",
            "both --seconds ten",
            "both --loud",
            "receive --tone --yes-send",
        ] {
            assert!(parse(line).is_err(), "{line}");
        }
    }
}
