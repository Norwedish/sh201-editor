//! Windows' PnP calls: the Configuration Manager (`cfgmgr32.dll`) and
//! SetupAPI (`setupapi.dll`, `newdev.dll`). This module holds the only
//! unsafe code in the workspace. Each unsafe block makes one call, with
//! pointers to memory that the calling function owns and that outlives the
//! call.

pub mod cfgmgr;
pub mod setupapi;

/// A NUL-terminated UTF-16 copy of `text`, for the W functions.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
