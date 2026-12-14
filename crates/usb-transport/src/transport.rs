//! The USB-MIDI transport: complete MIDI messages over the SH-201's MIDI
//! interface, on top of a [`UsbMidiPipe`]. It follows what hardware session 2
//! found (`docs/hardware-findings.md`):
//!
//! - it never changes the alternate setting, because the SH-201 loses the
//!   next IN packet when it changes;
//! - on opening, it discards what the SH-201 queued while nobody was reading
//!   (up to 64 events);
//! - it expects one event per USB packet, but also copes with packets split
//!   across transfers and with several packets in one transfer.

use std::collections::VecDeque;
use std::fmt;
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, TransportError};

use crate::packet::{Unpacker, pack};

/// How long the line must stay quiet before the discard on opening ends.
const DISCARD_QUIET: Duration = Duration::from_millis(30);
/// The most transfers the discard on opening reads. The SH-201 queues up to
/// 64 events, one per transfer; more means someone is playing right now.
const MAX_DISCARDED_TRANSFERS: usize = 256;

/// Why the USB side failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsbError {
    /// The device is gone, for example because it was unplugged.
    Disconnected,
    /// Any other failure, with a description.
    Other(String),
}

impl fmt::Display for UsbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disconnected => write!(f, "the USB device is gone"),
            Self::Other(reason) => write!(f, "{reason}"),
        }
    }
}

impl std::error::Error for UsbError {}

/// The USB side of the transport: the bulk endpoints of the SH-201's MIDI
/// interface.
pub trait UsbMidiPipe {
    /// Writes one transfer to the OUT endpoint.
    fn write(&mut self, data: &[u8]) -> Result<(), UsbError>;

    /// The data of the next IN transfer, or `None` when nothing arrives
    /// within `timeout`.
    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, UsbError>;
}

/// A [`MidiTransport`] over a [`UsbMidiPipe`]. Clock, MTC quarter frames and
/// Active Sensing are filtered, as in the midir backend. After
/// [`TransportError::Disconnected`], drop the transport and open a new one
/// once the device is back.
pub struct UsbMidiTransport<P> {
    pipe: P,
    unpacker: Unpacker,
    /// Bytes of a packet whose rest has not arrived yet.
    partial: Vec<u8>,
    incoming: VecDeque<Vec<u8>>,
}

impl<P: UsbMidiPipe> UsbMidiTransport<P> {
    /// Wraps an open pipe and discards what the SH-201 queued while nobody
    /// was reading.
    pub fn new(pipe: P) -> Result<Self, TransportError> {
        let mut transport = Self {
            pipe,
            unpacker: Unpacker::default(),
            partial: Vec::new(),
            incoming: VecDeque::new(),
        };
        for _ in 0..MAX_DISCARDED_TRANSFERS {
            if transport
                .pipe
                .read(DISCARD_QUIET)
                .map_err(receive_error)?
                .is_none()
            {
                break;
            }
        }
        Ok(transport)
    }

    /// The pipe underneath.
    pub fn pipe_mut(&mut self) -> &mut P {
        &mut self.pipe
    }

    fn take(&mut self, bytes: &[u8]) {
        self.partial.extend_from_slice(bytes);
        let whole = self.partial.len() / 4 * 4;
        let messages = self.unpacker.push_transfer(&self.partial[..whole]);
        self.partial.drain(..whole);
        self.incoming
            .extend(messages.into_iter().filter(|message| !is_filtered(message)));
    }
}

impl<P: UsbMidiPipe> MidiTransport for UsbMidiTransport<P> {
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError> {
        let packets = pack(message).map_err(|error| TransportError::Send(error.to_string()))?;
        self.pipe.write(packets.as_flattened()).map_err(send_error)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, TransportError> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(message) = self.incoming.pop_front() {
                return Ok(Some(message));
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            match self.pipe.read(remaining).map_err(receive_error)? {
                Some(bytes) => self.take(&bytes),
                None => return Ok(None),
            }
            // A stream of filtered messages must not keep this waiting forever.
            if self.incoming.is_empty() && Instant::now() >= deadline {
                return Ok(None);
            }
        }
    }
}

/// Clock, MTC quarter frames and Active Sensing.
fn is_filtered(message: &[u8]) -> bool {
    matches!(message, [0xF8] | [0xFE] | [0xF1, _])
}

fn send_error(error: UsbError) -> TransportError {
    match error {
        UsbError::Disconnected => TransportError::Disconnected,
        UsbError::Other(reason) => TransportError::Send(reason),
    }
}

fn receive_error(error: UsbError) -> TransportError {
    match error {
        UsbError::Disconnected => TransportError::Disconnected,
        UsbError::Other(reason) => TransportError::Receive(reason),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    const MS: Duration = Duration::from_millis(1);
    const IDENTITY_REQUEST: [u8; 6] = [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7];
    const IDENTITY_REPLY: [u8; 15] = [
        0xF0, 0x7E, 0x10, 0x06, 0x02, 0x41, 0x16, 0x02, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0xF7,
    ];

    /// A pipe with scripted reads that records what is written.
    #[derive(Default)]
    struct Script {
        reads: VecDeque<Result<Vec<u8>, UsbError>>,
        written: Vec<Vec<u8>>,
        write_error: Option<UsbError>,
        /// When set, every read returns this transfer: a synth that never stops sending.
        endless: Option<Vec<u8>>,
        read_count: usize,
    }

    impl Script {
        fn with_reads(reads: impl IntoIterator<Item = Vec<u8>>) -> Self {
            Self {
                reads: reads.into_iter().map(Ok).collect(),
                ..Self::default()
            }
        }
    }

    impl UsbMidiPipe for Script {
        fn write(&mut self, data: &[u8]) -> Result<(), UsbError> {
            if let Some(error) = &self.write_error {
                return Err(error.clone());
            }
            self.written.push(data.to_vec());
            Ok(())
        }

        fn read(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, UsbError> {
            self.read_count += 1;
            if let Some(transfer) = &self.endless {
                return Ok(Some(transfer.clone()));
            }
            self.reads.pop_front().transpose()
        }
    }

    /// The transfers the SH-201 sends for a message: one packet each.
    fn transfers(message: &[u8]) -> Vec<Vec<u8>> {
        crate::pack(message)
            .unwrap()
            .into_iter()
            .map(|packet| packet.to_vec())
            .collect()
    }

    /// A transport whose discard on opening found nothing.
    fn open(reads: impl IntoIterator<Item = Vec<u8>>) -> UsbMidiTransport<Script> {
        UsbMidiTransport::new(Script::default())
            .map(|mut transport| {
                transport.pipe_mut().reads = reads.into_iter().map(Ok).collect();
                transport
            })
            .unwrap()
    }

    #[test]
    fn send_packs_the_message_into_one_transfer() {
        let mut transport = open([]);
        transport.send(&IDENTITY_REQUEST).unwrap();
        assert_eq!(
            transport.pipe_mut().written,
            vec![vec![0x04, 0xF0, 0x7E, 0x7F, 0x07, 0x06, 0x01, 0xF7]]
        );
    }

    #[test]
    fn a_message_that_cannot_be_packed_is_a_send_error() {
        let mut transport = open([]);
        assert!(matches!(
            transport.send(&[0x3C, 0x64]),
            Err(TransportError::Send(_))
        ));
    }

    #[test]
    fn receive_joins_one_packet_per_transfer_into_a_message() {
        let mut transport = open(transfers(&IDENTITY_REPLY));
        assert_eq!(
            transport.receive(100 * MS).unwrap(),
            Some(IDENTITY_REPLY.to_vec())
        );
    }

    #[test]
    fn receive_copes_with_split_and_combined_packets() {
        let bytes: Vec<u8> = transfers(&IDENTITY_REPLY).concat();
        let note_on = [0x09, 0x90, 0x3C, 0x64];
        let mut reads = vec![bytes[..6].to_vec(), bytes[6..].to_vec()];
        reads.push([note_on, note_on].concat());
        let mut transport = open(reads);
        assert_eq!(
            transport.receive(100 * MS).unwrap(),
            Some(IDENTITY_REPLY.to_vec())
        );
        assert_eq!(
            transport.receive(100 * MS).unwrap(),
            Some(vec![0x90, 0x3C, 0x64])
        );
        assert_eq!(
            transport.receive(100 * MS).unwrap(),
            Some(vec![0x90, 0x3C, 0x64])
        );
    }

    #[test]
    fn receive_returns_none_when_nothing_arrives() {
        let mut transport = open([]);
        assert_eq!(transport.receive(10 * MS).unwrap(), None);
    }

    #[test]
    fn clock_mtc_and_active_sensing_are_filtered() {
        let mut reads = transfers(&[0xF8]);
        reads.extend(transfers(&[0xFE]));
        reads.extend(transfers(&[0xF1, 0x05]));
        reads.extend(transfers(&[0xB0, 0x4A, 0x40]));
        let mut transport = open(reads);
        assert_eq!(
            transport.receive(100 * MS).unwrap(),
            Some(vec![0xB0, 0x4A, 0x40])
        );
    }

    #[test]
    fn opening_discards_what_the_synth_queued() {
        let mut queued = transfers(&[0x90, 0x3C, 0x64]);
        queued.extend(transfers(&[0x80, 0x3C, 0x40]));
        let mut transport = UsbMidiTransport::new(Script::with_reads(queued)).unwrap();
        transport.pipe_mut().reads = transfers(&IDENTITY_REPLY).into_iter().map(Ok).collect();
        assert_eq!(
            transport.receive(100 * MS).unwrap(),
            Some(IDENTITY_REPLY.to_vec())
        );
    }

    #[test]
    fn the_discard_ends_even_while_the_synth_keeps_sending() {
        let playing = Script {
            endless: Some(vec![0x09, 0x90, 0x3C, 0x64]),
            ..Script::default()
        };
        let mut transport = UsbMidiTransport::new(playing).unwrap();
        assert!(transport.pipe_mut().read_count <= MAX_DISCARDED_TRANSFERS + 1);
    }

    #[test]
    fn a_disconnected_device_is_reported() {
        let mut transport = open([]);
        transport.pipe_mut().reads = VecDeque::from([Err(UsbError::Disconnected)]);
        assert_eq!(
            transport.receive(100 * MS),
            Err(TransportError::Disconnected)
        );
        transport.pipe_mut().write_error = Some(UsbError::Disconnected);
        assert_eq!(
            transport.send(&IDENTITY_REQUEST),
            Err(TransportError::Disconnected)
        );
    }

    #[test]
    fn other_usb_errors_keep_their_description() {
        let mut transport = open([]);
        transport.pipe_mut().write_error = Some(UsbError::Other("stalled".to_string()));
        assert_eq!(
            transport.send(&IDENTITY_REQUEST),
            Err(TransportError::Send("stalled".to_string()))
        );
    }
}
