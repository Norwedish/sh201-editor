//! Roland SysEx messages used by the SH-201: RQ1 (data request), DT1 (data
//! set) and the universal Identity Request and Reply.
//!
//! Source: Roland SH-201 MIDI Implementation v1.00.

use std::fmt;

use crate::address::{Address, NotSevenBit, decode_u28, encode_u28};

/// Roland's manufacturer ID.
pub const ROLAND_ID: u8 = 0x41;
/// The SH-201's model ID in RQ1 and DT1 messages.
pub const MODEL_ID: [u8; 3] = [0x00, 0x00, 0x16];
/// The identity family code the SH-201 reports.
pub const SH201_FAMILY: [u8; 2] = [0x16, 0x02];

const SYSEX_START: u8 = 0xF0;
const SYSEX_END: u8 = 0xF7;
const COMMAND_RQ1: u8 = 0x11;
const COMMAND_DT1: u8 = 0x12;
const UNIVERSAL_NON_REALTIME: u8 = 0x7E;
const GENERAL_INFORMATION: u8 = 0x06;
const IDENTITY_REQUEST: u8 = 0x01;
const IDENTITY_REPLY: u8 = 0x02;

/// A SysEx device ID (0x00–0x7F). The SH-201 answers on 0x10 unless its
/// device ID setting was changed; 0x7F addresses every device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeviceId(u8);

impl DeviceId {
    /// The SH-201's factory device ID.
    pub const DEFAULT: Self = Self(0x10);
    /// Addresses every device.
    pub const BROADCAST: Self = Self(0x7F);

    /// Builds a device ID, or `None` if it does not fit in 7 bits.
    pub fn new(id: u8) -> Option<Self> {
        (id <= 0x7F).then_some(Self(id))
    }

    /// The raw device ID byte.
    pub const fn value(self) -> u8 {
        self.0
    }
}

/// The Roland checksum over the address and data (or size) bytes: the value
/// that makes the sum of those bytes and the checksum a multiple of 128.
pub fn checksum(bytes: &[u8]) -> u8 {
    let sum: u32 = bytes.iter().map(|&byte| u32::from(byte)).sum();
    ((128 - sum % 128) % 128) as u8
}

/// Why a message could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildError {
    /// A data byte does not fit in 7 bits.
    NotSevenBit(u8),
    /// The size does not fit in four 7-bit bytes.
    SizeTooLarge(u32),
    /// A DT1 message needs at least one data byte.
    EmptyData,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSevenBit(byte) => write!(f, "data byte {byte:#04X} does not fit in 7 bits"),
            Self::SizeTooLarge(size) => write!(f, "size {size} does not fit in 28 bits"),
            Self::EmptyData => write!(f, "a DT1 message needs at least one data byte"),
        }
    }
}

impl std::error::Error for BuildError {}

/// RQ1: asks the synth to send `size` bytes starting at `address`. The SH-201
/// answers with one DT1 message per parameter block inside that range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataRequest {
    device: DeviceId,
    address: Address,
    size: [u8; 4],
}

impl DataRequest {
    /// Builds a request for `size` bytes, counted as a plain number.
    pub fn new(device: DeviceId, address: Address, size: u32) -> Result<Self, BuildError> {
        let encoded = encode_u28(size).ok_or(BuildError::SizeTooLarge(size))?;
        Ok(Self {
            device,
            address,
            size: encoded,
        })
    }

    pub const fn device(&self) -> DeviceId {
        self.device
    }

    pub const fn address(&self) -> Address {
        self.address
    }

    /// The requested size as a plain number.
    pub fn size(&self) -> u32 {
        decode_u28(self.size)
    }

    /// The complete SysEx message, F0 to F7.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut payload = self.address.bytes().to_vec();
        payload.extend_from_slice(&self.size);
        roland_message(self.device, COMMAND_RQ1, &payload)
    }
}

/// DT1: sets the data starting at `address`. The SH-201 also sends DT1 to
/// answer an RQ1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSet {
    device: DeviceId,
    address: Address,
    data: Vec<u8>,
}

impl DataSet {
    /// Builds a DT1 message. Every data byte must fit in 7 bits.
    pub fn new(device: DeviceId, address: Address, data: Vec<u8>) -> Result<Self, BuildError> {
        if data.is_empty() {
            return Err(BuildError::EmptyData);
        }
        if let Some(&byte) = data.iter().find(|&&byte| byte > 0x7F) {
            return Err(BuildError::NotSevenBit(byte));
        }
        Ok(Self {
            device,
            address,
            data,
        })
    }

    /// Builds a DT1 message from data the crate already holds as valid
    /// 7-bit bytes, such as a block of a patch.
    pub(crate) fn from_valid_parts(device: DeviceId, address: Address, data: Vec<u8>) -> Self {
        debug_assert!(!data.is_empty() && data.iter().all(|&byte| byte <= 0x7F));
        Self {
            device,
            address,
            data,
        }
    }

    pub const fn device(&self) -> DeviceId {
        self.device
    }

    pub const fn address(&self) -> Address {
        self.address
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The complete SysEx message, F0 to F7.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut payload = self.address.bytes().to_vec();
        payload.extend_from_slice(&self.data);
        roland_message(self.device, COMMAND_DT1, &payload)
    }
}

fn roland_message(device: DeviceId, command: u8, payload: &[u8]) -> Vec<u8> {
    let mut message = Vec::with_capacity(payload.len() + 9);
    message.extend_from_slice(&[SYSEX_START, ROLAND_ID, device.value()]);
    message.extend_from_slice(&MODEL_ID);
    message.push(command);
    message.extend_from_slice(payload);
    message.push(checksum(payload));
    message.push(SYSEX_END);
    message
}

/// The universal Identity Request, F0 7E dev 06 01 F7.
pub fn identity_request(device: DeviceId) -> [u8; 6] {
    [
        SYSEX_START,
        UNIVERSAL_NON_REALTIME,
        device.value(),
        GENERAL_INFORMATION,
        IDENTITY_REQUEST,
        SYSEX_END,
    ]
}

/// The universal Identity Reply. All fields must fit in 7 bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentityReply {
    pub device: DeviceId,
    pub manufacturer: u8,
    pub family: [u8; 2],
    pub family_number: [u8; 2],
    pub revision: [u8; 4],
}

impl IdentityReply {
    /// True when the reply comes from an SH-201 (Roland, family 16 02).
    pub fn is_sh201(&self) -> bool {
        self.manufacturer == ROLAND_ID && self.family == SH201_FAMILY
    }

    /// The complete SysEx message, F0 to F7.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut message = vec![
            SYSEX_START,
            UNIVERSAL_NON_REALTIME,
            self.device.value(),
            GENERAL_INFORMATION,
            IDENTITY_REPLY,
            self.manufacturer,
        ];
        message.extend_from_slice(&self.family);
        message.extend_from_slice(&self.family_number);
        message.extend_from_slice(&self.revision);
        message.push(SYSEX_END);
        message
    }
}

/// A parsed SH-201 SysEx message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    DataRequest(DataRequest),
    DataSet(DataSet),
    IdentityRequest(DeviceId),
    IdentityReply(IdentityReply),
}

impl Message {
    /// The complete SysEx message, F0 to F7.
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::DataRequest(request) => request.to_bytes(),
            Self::DataSet(set) => set.to_bytes(),
            Self::IdentityRequest(device) => identity_request(*device).to_vec(),
            Self::IdentityReply(reply) => reply.to_bytes(),
        }
    }
}

/// Why bytes could not be parsed as an SH-201 SysEx message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// The bytes do not start with F0 and end with F7.
    NotSysEx,
    /// A byte between F0 and F7 does not fit in 7 bits.
    NotSevenBit(u8),
    /// The message is shorter than its type requires.
    Truncated,
    /// A Roland message for another model.
    WrongModel([u8; 3]),
    /// The checksum does not match the address and data.
    BadChecksum { expected: u8, found: u8 },
    /// Valid SysEx, but not one of the messages this crate handles.
    Unsupported,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSysEx => write!(f, "not a SysEx message (F0 ... F7)"),
            Self::NotSevenBit(byte) => write!(f, "byte {byte:#04X} does not fit in 7 bits"),
            Self::Truncated => write!(f, "message is too short"),
            Self::WrongModel([a, b, c]) => {
                write!(
                    f,
                    "message is for model {a:02X} {b:02X} {c:02X}, not the SH-201"
                )
            }
            Self::BadChecksum { expected, found } => {
                write!(f, "checksum is {found:#04X}, expected {expected:#04X}")
            }
            Self::Unsupported => write!(f, "unsupported SysEx message"),
        }
    }
}

impl std::error::Error for ParseError {}

impl From<NotSevenBit> for ParseError {
    fn from(error: NotSevenBit) -> Self {
        Self::NotSevenBit(error.0)
    }
}

/// Parses one complete SysEx message, F0 to F7.
pub fn parse(bytes: &[u8]) -> Result<Message, ParseError> {
    let [SYSEX_START, body @ .., SYSEX_END] = bytes else {
        return Err(ParseError::NotSysEx);
    };
    if let Some(&byte) = body.iter().find(|&&byte| byte > 0x7F) {
        return Err(ParseError::NotSevenBit(byte));
    }
    match body.first() {
        Some(&ROLAND_ID) => parse_roland(body),
        Some(&UNIVERSAL_NON_REALTIME) => parse_identity(body),
        _ => Err(ParseError::Unsupported),
    }
}

/// `body` is everything between F0 and F7: 41 dev model×3 command payload checksum.
fn parse_roland(body: &[u8]) -> Result<Message, ParseError> {
    let [_, device, m0, m1, m2, command, rest @ ..] = body else {
        return Err(ParseError::Truncated);
    };
    let model = [*m0, *m1, *m2];
    if model != MODEL_ID {
        return Err(ParseError::WrongModel(model));
    }
    let device = DeviceId(*device);
    let [payload @ .., found] = rest else {
        return Err(ParseError::Truncated);
    };
    match *command {
        COMMAND_RQ1 => {
            let [a0, a1, a2, a3, s0, s1, s2, s3] = payload else {
                return Err(if payload.len() < 8 {
                    ParseError::Truncated
                } else {
                    ParseError::Unsupported
                });
            };
            verify_checksum(payload, *found)?;
            Ok(Message::DataRequest(DataRequest {
                device,
                address: Address::new([*a0, *a1, *a2, *a3])?,
                size: [*s0, *s1, *s2, *s3],
            }))
        }
        COMMAND_DT1 => {
            let [a0, a1, a2, a3, data @ ..] = payload else {
                return Err(ParseError::Truncated);
            };
            if data.is_empty() {
                return Err(ParseError::Truncated);
            }
            verify_checksum(payload, *found)?;
            Ok(Message::DataSet(DataSet {
                device,
                address: Address::new([*a0, *a1, *a2, *a3])?,
                data: data.to_vec(),
            }))
        }
        _ => Err(ParseError::Unsupported),
    }
}

fn verify_checksum(payload: &[u8], found: u8) -> Result<(), ParseError> {
    let expected = checksum(payload);
    if expected == found {
        Ok(())
    } else {
        Err(ParseError::BadChecksum { expected, found })
    }
}

/// `body` is everything between F0 and F7: 7E dev 06 01, or 7E dev 06 02 followed by the identity.
fn parse_identity(body: &[u8]) -> Result<Message, ParseError> {
    match body {
        [_, device, GENERAL_INFORMATION, IDENTITY_REQUEST] => {
            Ok(Message::IdentityRequest(DeviceId(*device)))
        }
        [
            _,
            device,
            GENERAL_INFORMATION,
            IDENTITY_REPLY,
            manufacturer,
            f0,
            f1,
            n0,
            n1,
            r0,
            r1,
            r2,
            r3,
        ] => Ok(Message::IdentityReply(IdentityReply {
            device: DeviceId(*device),
            manufacturer: *manufacturer,
            family: [*f0, *f1],
            family_number: [*n0, *n1],
            revision: [*r0, *r1, *r2, *r3],
        })),
        [_, _, GENERAL_INFORMATION, IDENTITY_REPLY, rest @ ..] if rest.len() < 9 => {
            Err(ParseError::Truncated)
        }
        _ if body.len() < 4 => Err(ParseError::Truncated),
        _ => Err(ParseError::Unsupported),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses "F0 41 10 ..." into bytes.
    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect()
    }

    fn address(bytes: [u8; 4]) -> Address {
        Address::new(bytes).unwrap()
    }

    // --- RQ1 ---------------------------------------------------------------

    #[test]
    fn rq1_for_the_temporary_patch_matches_the_midi_implementation() {
        let request =
            DataRequest::new(DeviceId::DEFAULT, address([0x10, 0x00, 0x00, 0x00]), 2754).unwrap();
        assert_eq!(
            request.to_bytes(),
            hex("F0 41 10 00 00 16 11 10 00 00 00 00 00 15 42 19 F7")
        );
    }

    #[test]
    fn rq1_for_user_patch_32_matches_the_community_bank_dump() {
        let request =
            DataRequest::new(DeviceId::DEFAULT, address([0x20, 0x1F, 0x00, 0x00]), 2754).unwrap();
        assert_eq!(
            request.to_bytes(),
            hex("F0 41 10 00 00 16 11 20 1F 00 00 00 00 15 42 6A F7")
        );
    }

    #[test]
    fn rq1_for_a_delay_block_matches_the_midi_implementation() {
        let request =
            DataRequest::new(DeviceId::DEFAULT, address([0x20, 0x02, 0x03, 0x00]), 5).unwrap();
        assert_eq!(
            request.to_bytes(),
            hex("F0 41 10 00 00 16 11 20 02 03 00 00 00 00 05 56 F7")
        );
    }

    #[test]
    fn rq1_round_trips_through_parse() {
        let request =
            DataRequest::new(DeviceId::DEFAULT, address([0x20, 0x00, 0x00, 0x00]), 0x21).unwrap();
        assert_eq!(
            parse(&request.to_bytes()),
            Ok(Message::DataRequest(request))
        );
    }

    #[test]
    fn rq1_rejects_sizes_beyond_28_bits() {
        assert_eq!(
            DataRequest::new(DeviceId::DEFAULT, address([0x10, 0, 0, 0]), 1 << 28),
            Err(BuildError::SizeTooLarge(1 << 28))
        );
    }

    // --- DT1 ---------------------------------------------------------------

    #[test]
    fn dt1_example_from_the_midi_implementation_is_built_exactly() {
        let set = DataSet::new(
            DeviceId::DEFAULT,
            address([0x10, 0x00, 0x04, 0x02]),
            vec![0x00],
        )
        .unwrap();
        assert_eq!(
            set.to_bytes(),
            hex("F0 41 10 00 00 16 12 10 00 04 02 00 6A F7")
        );
    }

    #[test]
    fn dt1_example_from_the_midi_implementation_is_parsed() {
        let expected = DataSet::new(
            DeviceId::DEFAULT,
            address([0x10, 0x00, 0x04, 0x02]),
            vec![0x00],
        )
        .unwrap();
        assert_eq!(
            parse(&hex("F0 41 10 00 00 16 12 10 00 04 02 00 6A F7")),
            Ok(Message::DataSet(expected))
        );
    }

    #[test]
    fn dt1_rejects_data_that_does_not_fit_in_7_bits() {
        assert_eq!(
            DataSet::new(
                DeviceId::DEFAULT,
                address([0x10, 0, 0, 0]),
                vec![0x01, 0x80]
            ),
            Err(BuildError::NotSevenBit(0x80))
        );
    }

    #[test]
    fn dt1_needs_at_least_one_data_byte() {
        assert_eq!(
            DataSet::new(DeviceId::DEFAULT, address([0x10, 0, 0, 0]), Vec::new()),
            Err(BuildError::EmptyData)
        );
    }

    // --- Identity ----------------------------------------------------------

    #[test]
    fn device_id_must_fit_in_7_bits() {
        assert_eq!(DeviceId::new(0x11).map(DeviceId::value), Some(0x11));
        assert_eq!(DeviceId::new(0x80), None);
    }

    #[test]
    fn identity_request_to_every_device() {
        assert_eq!(
            identity_request(DeviceId::BROADCAST).to_vec(),
            hex("F0 7E 7F 06 01 F7")
        );
        assert_eq!(
            parse(&hex("F0 7E 7F 06 01 F7")),
            Ok(Message::IdentityRequest(DeviceId::BROADCAST))
        );
    }

    #[test]
    fn identity_reply_from_hardware_session_1_is_parsed() {
        let bytes = hex("F0 7E 10 06 02 41 16 02 00 00 00 03 00 00 F7");
        let Ok(Message::IdentityReply(reply)) = parse(&bytes) else {
            panic!("not an identity reply");
        };
        assert_eq!(reply.device, DeviceId::DEFAULT);
        assert_eq!(reply.manufacturer, ROLAND_ID);
        assert_eq!(reply.family, [0x16, 0x02]);
        assert_eq!(reply.family_number, [0x00, 0x00]);
        assert_eq!(reply.revision, [0x00, 0x03, 0x00, 0x00]);
        assert!(reply.is_sh201());
        assert_eq!(reply.to_bytes(), bytes);
    }

    // --- Parse errors --------------------------------------------------------

    #[test]
    fn parse_rejects_a_bad_checksum() {
        assert_eq!(
            parse(&hex("F0 41 10 00 00 16 12 10 00 04 02 00 6B F7")),
            Err(ParseError::BadChecksum {
                expected: 0x6A,
                found: 0x6B
            })
        );
    }

    #[test]
    fn parse_rejects_another_roland_model() {
        // Same framing with the GAIA SH-01 model ID.
        assert_eq!(
            parse(&hex("F0 41 10 00 00 41 12 10 00 04 02 00 6A F7")),
            Err(ParseError::WrongModel([0x00, 0x00, 0x41]))
        );
    }

    #[test]
    fn parse_rejects_a_truncated_rq1() {
        assert_eq!(
            parse(&hex("F0 41 10 00 00 16 11 10 00 00 00 00 15 42 19 F7")),
            Err(ParseError::Truncated)
        );
    }

    #[test]
    fn parse_rejects_bytes_without_sysex_framing() {
        assert_eq!(
            parse(&hex("F0 41 10 00 00 16 12")),
            Err(ParseError::NotSysEx)
        );
        assert_eq!(parse(&[]), Err(ParseError::NotSysEx));
    }

    #[test]
    fn parse_rejects_bytes_that_do_not_fit_in_7_bits() {
        assert_eq!(
            parse(&hex("F0 41 10 00 00 16 12 10 00 04 02 80 6A F7")),
            Err(ParseError::NotSevenBit(0x80))
        );
    }

    #[test]
    fn parse_reports_other_manufacturers_as_unsupported() {
        assert_eq!(
            parse(&hex("F0 43 10 4C 00 00 7E 00 F7")),
            Err(ParseError::Unsupported)
        );
    }

    // --- Checksum ------------------------------------------------------------

    #[test]
    fn checksum_makes_the_7_bit_sum_zero() {
        for value in 0..=0x7F_u8 {
            let bytes = [0x20, 0x1F, 0x00, 0x7F, value];
            let sum: u32 =
                bytes.iter().map(|&b| u32::from(b)).sum::<u32>() + u32::from(checksum(&bytes));
            assert_eq!(sum % 128, 0, "data byte {value:#04x}");
        }
    }
}
