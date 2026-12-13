//! The midir backend against the operating system's MIDI ports.

use midi_transport::MidirTransport;

#[test]
fn midir_transport_can_move_between_threads() {
    fn assert_send<T: Send>() {}
    assert_send::<MidirTransport>();
}

/// These tests need the ALSA sequencer (`/dev/snd/seq`), which native Linux
/// has. The WSL 2 kernel is built without it, and the kernel of GitHub's
/// Linux runners has no sound modules at all, so they run by hand on native
/// Linux: `cargo test -p midi-transport -- --ignored`.
#[cfg(target_os = "linux")]
mod alsa {
    use std::error::Error;
    use std::time::Duration;

    use midi_transport::{MidiTransport, MidirTransport, TransportError};
    use midir::os::unix::{VirtualInput, VirtualOutput};
    use midir::{MidiInput, MidiInputConnection, MidiOutput};

    type TestResult<T = ()> = Result<T, Box<dyn Error>>;

    const IDENTITY_REQUEST: [u8; 6] = [0xF0, 0x7E, 0x7F, 0x06, 0x01, 0xF7];

    /// A virtual MIDI device that echoes every message back. Dropping it
    /// removes its ports, as unplugging a USB device does.
    fn echo_device(name: &str) -> TestResult<MidiInputConnection<()>> {
        let mut output = MidiOutput::new(name)?.create_virtual(name)?;
        let input = MidiInput::new(name)?.create_virtual(
            name,
            move |_timestamp, message, _| {
                let _ignored = output.send(message);
            },
            (),
        )?;
        Ok(input)
    }

    /// Opens the transport on the ports of the device called `name`.
    fn open(name: &str) -> TestResult<MidirTransport> {
        let names = MidirTransport::port_names()?;
        let input = names
            .inputs
            .iter()
            .find(|port| port.contains(name))
            .ok_or("the device's input port is not listed")?;
        let output = names
            .outputs
            .iter()
            .find(|port| port.contains(name))
            .ok_or("the device's output port is not listed")?;
        Ok(MidirTransport::open(input, output)?)
    }

    #[test]
    #[ignore = "needs the ALSA sequencer (/dev/snd/seq)"]
    fn sysex_round_trips_through_a_listed_device() -> TestResult {
        let _device = echo_device("Echo A")?;
        let mut transport = open("Echo A")?;
        transport.send(&IDENTITY_REQUEST)?;
        assert_eq!(
            transport.receive(Duration::from_secs(1))?,
            Some(IDENTITY_REQUEST.to_vec())
        );
        assert!(transport.is_present()?);
        Ok(())
    }

    #[test]
    #[ignore = "needs the ALSA sequencer (/dev/snd/seq)"]
    fn a_device_that_disappears_is_reported() -> TestResult {
        let device = echo_device("Echo B")?;
        let mut transport = open("Echo B")?;
        drop(device);
        assert!(!transport.is_present()?);
        // ALSA drops a message to a port that is gone without an error.
        assert!(matches!(
            transport.send(&IDENTITY_REQUEST),
            Ok(()) | Err(TransportError::Disconnected)
        ));
        assert_eq!(
            transport.receive(Duration::from_millis(100)),
            Err(TransportError::Disconnected)
        );
        Ok(())
    }
}
