//! Windows' sound devices, through WASAPI in shared mode, so other programs
//! keep their sound.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use usb_audio::ProAudio;
use wasapi::{
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_RESOURCES_INVALIDATED, AUDCLNT_E_SERVICE_NOT_RUNNING,
    AudioCaptureClient, AudioClient, AudioRenderClient, Device, DeviceEnumerator,
    DeviceEventCallbacks, DeviceEventRegistration, Direction, Handle, Role, SampleType, StreamMode,
    TimingMode, WasapiError, WaveFormat,
};

use crate::Frame;
use crate::capturer::Origin;
use crate::devices::{DeviceError, DeviceInfo, Devices, Sink, Sinks, Source, Sources};

/// A device that asks for no sound for this long does not work. Its period is
/// about 10 ms at most.
const NO_EVENT_MS: u32 = 2000;
/// How long a source waits for sound before it looks around.
const NOTHING_PLAYS_MS: u32 = 20;
/// The room for sound that was not taken yet: 100 ms, in hundreds of
/// nanoseconds. It costs no latency.
const SOURCE_BUFFER_HNS: i64 = 1_000_000;
/// ERROR_NOT_FOUND as an HRESULT: there is no default device.
const NOT_FOUND: i32 = 0x8007_0490_u32 as i32;

/// The devices that play. It belongs to the thread that made it, which has
/// "Pro Audio" priority as long as this lives.
pub struct WindowsDevices {
    enumerator: DeviceEnumerator,
    changed: Arc<AtomicBool>,
    _notifications: DeviceEventRegistration,
    _priority: ProAudio,
}

impl WindowsDevices {
    pub fn new() -> Result<Self, DeviceError> {
        start_com()?;
        let priority = ProAudio::start().map_err(|error| DeviceError::Other(error.to_string()))?;
        let enumerator = DeviceEnumerator::new().map_err(device_error)?;
        let changed = Arc::new(AtomicBool::new(false));
        let mut callbacks = DeviceEventCallbacks::new();
        let flag = Arc::clone(&changed);
        callbacks.set_default_device_callback(move |direction, role, _| {
            if matches!((direction, role), (Direction::Render, Role::Console)) {
                flag.store(true, Ordering::Relaxed);
            }
        });
        let flag = Arc::clone(&changed);
        callbacks.set_device_state_callback(move |_, _| flag.store(true, Ordering::Relaxed));
        let notifications = enumerator
            .register_notification_callback(callbacks)
            .map_err(device_error)?;
        Ok(Self {
            enumerator,
            changed,
            _notifications: notifications,
            _priority: priority,
        })
    }
}

/// The devices, for lists to choose from.
pub struct DeviceLists {
    /// Those that play.
    pub sinks: Vec<DeviceInfo>,
    /// The id of the one that Windows plays on by default.
    pub default_id: Option<String>,
    /// Those that bring sound in.
    pub sources: Vec<DeviceInfo>,
}

pub fn list_devices() -> Result<DeviceLists, DeviceError> {
    start_com()?;
    let enumerator = DeviceEnumerator::new().map_err(device_error)?;
    Ok(DeviceLists {
        sinks: list(&enumerator, Direction::Render)?,
        default_id: default_id(&enumerator)?,
        sources: list(&enumerator, Direction::Capture)?,
    })
}

fn default_id(enumerator: &DeviceEnumerator) -> Result<Option<String>, DeviceError> {
    match enumerator.get_default_device(Direction::Render) {
        Ok(device) => device.get_id().map(Some).map_err(device_error),
        Err(WasapiError::Windows(error)) if error.code().0 == NOT_FOUND => Ok(None),
        Err(error) => Err(device_error(error)),
    }
}

/// Windows keeps this per thread, and asking again does no harm.
fn start_com() -> Result<(), DeviceError> {
    // Its successor is in windows-core, which would be one more dependency.
    #[allow(deprecated)]
    let started = wasapi::initialize_mta();
    started
        .ok()
        .map_err(|error| DeviceError::Other(error.to_string()))
}

fn list(
    enumerator: &DeviceEnumerator,
    direction: Direction,
) -> Result<Vec<DeviceInfo>, DeviceError> {
    let devices = enumerator
        .get_device_collection(direction)
        .map_err(device_error)?;
    let count = devices.get_nbr_devices().map_err(device_error)?;
    let info = |device: Device| -> Result<DeviceInfo, WasapiError> {
        Ok(DeviceInfo {
            id: device.get_id()?,
            name: device.get_friendlyname()?,
        })
    };
    // A device that vanishes meanwhile is left out.
    Ok((0..count)
        .filter_map(|index| devices.get_device_at_index(index).and_then(info).ok())
        .collect())
}

impl Devices for WindowsDevices {
    fn list(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        list(&self.enumerator, Direction::Render)
    }

    fn default_id(&self) -> Result<Option<String>, DeviceError> {
        default_id(&self.enumerator)
    }

    fn changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

impl Sinks for WindowsDevices {
    type Sink = WindowsSink;

    fn open(&self, id: &str) -> Result<WindowsSink, DeviceError> {
        let device = self.enumerator.get_device(id).map_err(device_error)?;
        WindowsSink::open(&device).map_err(device_error)
    }
}

impl Sources for WindowsDevices {
    type Source = WindowsSource;

    fn list_sources(&self) -> Result<Vec<DeviceInfo>, DeviceError> {
        list(&self.enumerator, Direction::Capture)
    }

    fn open_source(&self, origin: &Origin) -> Result<WindowsSource, DeviceError> {
        let opened = match origin {
            Origin::Everything => WindowsSource::everything_else(),
            Origin::Device(device) => self
                .enumerator
                .get_device(&device.id)
                .and_then(|device| WindowsSource::of_device(&device)),
        };
        opened.map_err(device_error)
    }
}

/// An input, or what the PC plays through WASAPI's loopback.
pub struct WindowsSource {
    client: AudioClient,
    capture: AudioCaptureClient,
    event: Handle,
    rate: u32,
    bytes: Vec<u8>,
    frames: Vec<Frame>,
    /// The most frames that came at once.
    largest: usize,
}

impl WindowsSource {
    /// Everything except what this program and those it started play.
    fn everything_else() -> Result<Self, WasapiError> {
        let client =
            AudioClient::new_application_loopback_client(std::process::id(), false).join()?;
        Self::open(client, usb_audio::format::SAMPLE_RATE)
    }

    fn of_device(device: &Device) -> Result<Self, WasapiError> {
        let client = device.get_iaudioclient()?;
        let rate = client.get_mixformat()?.get_samplespersec();
        Self::open(client, rate)
    }

    fn open(mut client: AudioClient, rate: u32) -> Result<Self, WasapiError> {
        // Windows makes two channels of one or more.
        let format = WaveFormat::new(32, 32, SampleType::Float, rate as usize, 2, None);
        let mode = StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: SOURCE_BUFFER_HNS,
        };
        client.initialize_client(&format, Direction::Capture, mode, None)?;
        let event = client.set_get_eventhandle()?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        Ok(Self {
            client,
            capture,
            event,
            rate,
            bytes: Vec::new(),
            frames: Vec::new(),
            largest: 0,
        })
    }

    fn read(&mut self, take: &mut dyn FnMut(&[Frame])) -> Result<(), WasapiError> {
        while let Some(count @ 1..) = self.capture.get_next_packet_size()? {
            let count = count as usize;
            self.bytes.resize(count * size_of::<Frame>(), 0);
            let (count, _) = self.capture.read_from_device(&mut self.bytes)?;
            let count = count as usize;
            self.largest = self.largest.max(count);
            let samples = self.bytes.as_chunks::<4>().0.as_chunks::<2>().0;
            self.frames.clear();
            let frames = samples.iter().take(count);
            self.frames
                .extend(frames.map(|frame| frame.map(f32::from_le_bytes)));
            take(&self.frames);
        }
        Ok(())
    }
}

impl Source for WindowsSource {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn latency(&self) -> Duration {
        // Until anything came, Windows' usual period.
        let frames = if self.largest == 0 {
            self.rate as usize / 100
        } else {
            self.largest
        };
        Duration::from_secs_f64(frames as f64 / 2.0 / f64::from(self.rate))
    }

    fn next(&mut self, take: &mut dyn FnMut(&[Frame])) -> Result<(), DeviceError> {
        match self.event.wait_for_event(NOTHING_PLAYS_MS) {
            // Asked also without an event, to notice a device that is gone.
            Ok(()) | Err(WasapiError::EventTimeout) => self.read(take).map_err(device_error),
            Err(error) => Err(device_error(error)),
        }
    }
}

impl Drop for WindowsSource {
    fn drop(&mut self) {
        // Fails when the device is gone.
        let _ = self.client.stop_stream();
    }
}

/// An open device that plays.
pub struct WindowsSink {
    client: AudioClient,
    render: AudioRenderClient,
    event: Handle,
    rate: u32,
    channels: usize,
    /// The frames the device's buffer holds, and how many it takes at a time.
    buffer: usize,
    period: usize,
    started: bool,
    frames: Vec<Frame>,
    bytes: Vec<u8>,
    latency: Duration,
}

impl WindowsSink {
    fn open(device: &Device) -> Result<Self, WasapiError> {
        let (client, format, period) = match open_short(device) {
            Ok(opened) => opened,
            // An older driver, or a format of its own.
            Err(_) => open_plain(device)?,
        };
        let event = client.set_get_eventhandle()?;
        let buffer = client.get_buffer_size()? as usize;
        Ok(Self {
            render: client.get_audiorenderclient()?,
            client,
            event,
            rate: format.get_samplespersec(),
            channels: usize::from(format.get_nchannels()),
            buffer,
            period,
            started: false,
            frames: vec![[0.0; 2]; buffer],
            bytes: Vec::with_capacity(buffer * format.get_blockalign() as usize),
            latency: Duration::ZERO,
        })
    }

    /// The frames of the device's buffer, and of one period.
    pub fn sizes(&self) -> (usize, usize) {
        (self.buffer, self.period)
    }

    fn write(&mut self, fill: &mut dyn FnMut(&mut [Frame])) -> Result<(), WasapiError> {
        let queued = self.client.get_current_padding()? as usize;
        let count = self.buffer.saturating_sub(queued);
        if count == 0 {
            return Ok(());
        }
        let frames = &mut self.frames[..count];
        fill(frames);
        self.bytes.clear();
        for frame in frames {
            for channel in 0..self.channels {
                // Left and right come first; further speakers stay silent.
                let sample = frame.get(channel).copied().unwrap_or(0.0);
                self.bytes.extend_from_slice(&sample.to_le_bytes());
            }
        }
        self.render.write_to_device(&self.bytes, None)?;
        let wait = queued as f64 + count as f64 / 2.0;
        self.latency = Duration::from_secs_f64(wait / f64::from(self.rate));
        Ok(())
    }
}

/// The device's own format, at the shortest period it allows.
fn open_short(device: &Device) -> Result<(AudioClient, WaveFormat, usize), WasapiError> {
    let mut client = device.get_iaudioclient()?;
    let format = client.get_mixformat()?;
    if format.get_subformat()? != SampleType::Float || format.get_bitspersample() != 32 {
        return Err(WasapiError::UnsupportedFormat);
    }
    let period = client.get_shared_mode_engine_period(&format)?.min;
    client.initialize_shared_audio_stream(&format, TimingMode::Events, period)?;
    Ok((client, format, period as usize))
}

/// The device's usual period, with Windows converting the format.
fn open_plain(device: &Device) -> Result<(AudioClient, WaveFormat, usize), WasapiError> {
    let mut client = device.get_iaudioclient()?;
    let rate = client.get_mixformat()?.get_samplespersec();
    let format = WaveFormat::new(32, 32, SampleType::Float, rate as usize, 2, None);
    let (period, _) = client.get_device_period()?;
    let mode = StreamMode::EventsShared {
        autoconvert: true,
        buffer_duration_hns: period,
    };
    client.initialize_client(&format, Direction::Render, mode, None)?;
    // In hundreds of nanoseconds.
    let period = period as f64 * f64::from(rate) / 1e7;
    Ok((client, format, period.round() as usize))
}

impl Sink for WindowsSink {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn latency(&self) -> Duration {
        self.latency
    }

    fn next(&mut self, fill: &mut dyn FnMut(&mut [Frame])) -> Result<(), DeviceError> {
        if self.started {
            self.event
                .wait_for_event(NO_EVENT_MS)
                .map_err(device_error)?;
            return self.write(fill).map_err(device_error);
        }
        // The buffer has to hold something when it starts.
        self.write(fill).map_err(device_error)?;
        self.client.start_stream().map_err(device_error)?;
        self.started = true;
        Ok(())
    }
}

impl Drop for WindowsSink {
    fn drop(&mut self) {
        // Fails when the device is gone, and then it is silent too.
        let _ = self.client.stop_stream();
    }
}

/// AUDCLNT_E_DEVICE_IN_USE: a program uses it in exclusive mode.
const DEVICE_IN_USE: wasapi::HRESULT = wasapi::HRESULT(0x8889_000A_u32 as i32);

/// E_ACCESSDENIED: inputs fall under the privacy settings of the microphone.
const ACCESS_DENIED: wasapi::HRESULT = wasapi::HRESULT(0x8007_0005_u32 as i32);

fn device_error(error: WasapiError) -> DeviceError {
    const GONE: [wasapi::HRESULT; 3] = [
        AUDCLNT_E_DEVICE_INVALIDATED,
        AUDCLNT_E_RESOURCES_INVALIDATED,
        AUDCLNT_E_SERVICE_NOT_RUNNING,
    ];
    match error {
        WasapiError::Windows(error) if GONE.contains(&error.code()) => DeviceError::Gone,
        WasapiError::EventTimeout => {
            DeviceError::Other("the sound device asks for no sound".to_string())
        }
        WasapiError::Windows(error) if error.code() == DEVICE_IN_USE => {
            DeviceError::Other("another program has this device to itself".to_string())
        }
        WasapiError::Windows(error) if error.code() == ACCESS_DENIED => DeviceError::Other(
            "Windows' privacy settings keep programs from the microphone and other inputs"
                .to_string(),
        ),
        error => DeviceError::Other(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_that_is_gone_is_told_apart_from_other_failures() {
        let gone = wasapi::WindowsError::from(AUDCLNT_E_DEVICE_INVALIDATED);
        assert_eq!(device_error(gone.into()), DeviceError::Gone);
        let taken = wasapi::WindowsError::from(DEVICE_IN_USE);
        let told = device_error(taken.into()).to_string();
        assert!(told.contains("another program"), "{told}");
        let other = device_error(WasapiError::UnsupportedFormat);
        assert!(matches!(other, DeviceError::Other(_)));
    }

    #[test]
    fn listing_the_devices_does_not_fail_without_any() {
        // A build machine may have none, or no sound service at all.
        if let Ok(DeviceLists { sinks: devices, .. }) = list_devices() {
            assert!(devices.iter().all(|device| !device.id.is_empty()));
        }
    }
}
