//! Protocol core for the Roland SH-201.
//!
//! This crate has no I/O. It turns SH-201 parameters into Roland SysEx
//! messages and back, based on Roland's public MIDI Implementation (v1.00).

/// Roland model ID of the SH-201, as used in RQ1 and DT1 SysEx messages.
pub const MODEL_ID: [u8; 3] = [0x00, 0x00, 0x16];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_id_is_valid_sysex_data() {
        assert!(MODEL_ID.iter().all(|byte| byte & 0x80 == 0));
    }
}
