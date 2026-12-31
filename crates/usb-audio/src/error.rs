//! Why the sound over USB failed.

use std::fmt;

/// Windows' codes for a device that is gone: ERROR_FILE_NOT_FOUND,
/// ERROR_BAD_COMMAND, ERROR_NO_SUCH_DEVICE and ERROR_DEVICE_NOT_CONNECTED.
const GONE: [u32; 4] = [2, 22, 433, 1167];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// No SH-201 with the WinUSB driver is plugged in.
    NotFound,
    /// Another program has the SH-201 open.
    Busy,
    /// The SH-201 is gone, for example because it was unplugged.
    Disconnected,
    /// The synth sends no sound any more, though it is not gone.
    Stalled,
    /// The packet is empty, too long, or not a whole number of frames.
    BadPacket(usize),
    /// A Windows call failed, with its error code.
    Windows { call: &'static str, code: u32 },
}

impl AudioError {
    /// The error of a failed call to WinUSB on an open device.
    pub fn from_code(call: &'static str, code: u32) -> Self {
        if GONE.contains(&code) {
            Self::Disconnected
        } else {
            Self::Windows { call, code }
        }
    }
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "no SH-201 with the WinUSB driver is plugged in"),
            Self::Busy => write!(f, "another program has the SH-201 open"),
            Self::Disconnected => write!(f, "the SH-201 is gone"),
            Self::Stalled => write!(f, "no sound arrives from the SH-201 any more"),
            Self::BadPacket(bytes) => write!(f, "{bytes} bytes do not make a packet"),
            Self::Windows { call, code } => write!(f, "{call} failed with Windows error {code}"),
        }
    }
}

impl std::error::Error for AudioError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vanished_device_is_told_apart_from_other_failures() {
        assert_eq!(
            AudioError::from_code("WinUsb_ReadIsochPipeAsap", 1167),
            AudioError::Disconnected
        );
        assert_eq!(
            AudioError::from_code("WinUsb_ReadIsochPipeAsap", 87),
            AudioError::Windows {
                call: "WinUsb_ReadIsochPipeAsap",
                code: 87
            }
        );
    }
}
