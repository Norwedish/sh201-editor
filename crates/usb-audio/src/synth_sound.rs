//! The two streams of the real SH-201 (Windows).

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::error::AudioError;
use crate::stream::{Received, SoundPipe};
use crate::sys::device::Device;
use crate::sys::iso::{IsoIn, IsoOut};
use crate::sys::thread::ProAudio;

const TO_SYNTH: u8 = 0;
const FROM_SYNTH: u8 = 1;
/// Packets waiting to be received. They cost no latency.
const IN_SLOTS: usize = 16;
/// Room for packets on their way to the synth, more than any margin.
const OUT_SLOTS: usize = 64;

/// The sound of an open SH-201, for [`crate::stream::Running::start`]. It
/// belongs to the thread that opened it, which has "Pro Audio" priority as
/// long as this lives.
pub struct SynthSound {
    input: IsoIn,
    output: IsoOut,
    started: Instant,
    /// After the streams, as fields are dropped in this order.
    _quiet: Quiet,
    _priority: ProAudio,
}

impl SynthSound {
    pub fn open(device: &Arc<Device>) -> Result<Self, AudioError> {
        let priority = ProAudio::start()?;
        let quiet = Quiet(Arc::clone(device));
        device.set_alternate(TO_SYNTH, 1)?;
        device.set_alternate(FROM_SYNTH, 1)?;
        Ok(Self {
            output: IsoOut::new(device, OUT_SLOTS)?,
            input: IsoIn::start(device, IN_SLOTS)?,
            started: Instant::now(),
            _quiet: quiet,
            _priority: priority,
        })
    }
}

/// Sets the sound's interfaces back to silence.
struct Quiet(Arc<Device>);

impl Drop for Quiet {
    fn drop(&mut self) {
        for interface in [TO_SYNTH, FROM_SYNTH] {
            // It fails when the synth is gone, and then it is silent too.
            let _ = self.0.set_alternate(interface, 0);
        }
    }
}

impl SoundPipe for SynthSound {
    fn receive(
        &mut self,
        sound: &mut Vec<u8>,
        timeout: Duration,
    ) -> Result<Option<Received>, AudioError> {
        self.input.receive(sound, timeout)
    }

    fn waiting(&mut self) -> Result<usize, AudioError> {
        self.output.waiting()
    }

    fn send(&mut self, packet: &[u8], go_on: bool) -> Result<(), AudioError> {
        self.output.send(packet, go_on)
    }

    fn failed(&self) -> u64 {
        self.output.failed()
    }

    fn now(&self) -> Duration {
        self.started.elapsed()
    }
}
