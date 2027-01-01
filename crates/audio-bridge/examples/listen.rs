//! Plays the SH-201 on a sound device of the PC (Task 47). It needs Windows,
//! and the editor closed.
//!
//! ```text
//! listen list
//! listen play [--device N] [--seconds N] [--spare MS] [--emulator]
//! listen hear [--device N] [--seconds N]
//! ```
//!
//! `list` numbers the devices. Without `--device`, `play` follows Windows'
//! default device. With `--emulator` it plays the emulator's test tone, so it
//! needs no synth. The synth only gets silence.
//!
//! `hear` takes an input's sound, or without `--device` everything that the PC
//! plays, for an emulated synth, and only tells how it arrives and how loud it
//! is. It keeps nothing.

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match windows::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("listen needs Windows; on Linux the SH-201 is a sound card already");
}

#[cfg(windows)]
mod windows {
    use std::error::Error;
    use std::sync::Arc;
    use std::thread;
    use std::time::{Duration, Instant};

    use audio_bridge::capturer::{Capturer, Origin};
    use audio_bridge::player::{Choice, Player, Setup};
    use audio_bridge::samples::frames_from_bytes;
    use audio_bridge::sound::{Input, Sound, Synth};
    use audio_bridge::windows::{WindowsDevices, list_devices};
    use audio_bridge::{Writer, ring};
    use sh201_emulator::sound::EmulatedSound;
    use usb_audio::{Device, Running, SynthSound, stop_on_ctrl_c, stop_requested};

    /// Milliseconds of silence waiting to be sent to the synth.
    const MARGIN: usize = 4;
    const REPORT_EVERY: Duration = Duration::from_secs(5);

    pub fn run() -> Result<(), Box<dyn Error>> {
        const USAGE: &str =
            "usage: listen list | play|hear [--device N] [--seconds N] [--spare MS] [--emulator]";
        let mut args = std::env::args().skip(1);
        let command = args.next().ok_or(USAGE)?;
        let lists = list_devices()?;
        if command == "list" {
            for (title, devices) in [("play", &lists.sinks), ("hear", &lists.sources)] {
                println!("{title}:");
                for (number, device) in devices.iter().enumerate() {
                    println!("{number}: {}", device.name);
                }
            }
            return Ok(());
        }
        if command != "play" && command != "hear" {
            return Err(USAGE.into());
        }
        let devices = if command == "hear" {
            &lists.sources
        } else {
            &lists.sinks
        };
        let (mut choice, mut seconds, mut spare) = (Choice::Default, 60, 3);
        let mut emulator = false;
        while let Some(flag) = args.next() {
            if flag == "--emulator" {
                emulator = true;
                continue;
            }
            let value: u64 = args.next().ok_or(USAGE)?.parse()?;
            match flag.as_str() {
                "--device" => {
                    let device = devices.get(value as usize).ok_or("no such device")?;
                    choice = Choice::Device(device.clone());
                }
                "--seconds" => seconds = value,
                "--spare" => spare = value,
                _ => return Err(USAGE.into()),
            }
        }
        stop_on_ctrl_c()?;
        if command == "hear" {
            return hear(&choice, seconds);
        }
        let epoch = Instant::now();
        let (writer, reader) = ring(1 << 14);
        let synth = start(emulator, writer, epoch)?;
        let setup = Setup {
            choice,
            epoch,
            spare: Duration::from_millis(spare),
        };
        let player = Player::start(setup, reader, WindowsDevices::new)?;
        let mut next_report = epoch + Duration::from_secs(1);
        while epoch.elapsed().as_secs() < seconds && synth.is_running() && !stop_requested() {
            thread::sleep(Duration::from_millis(50));
            if Instant::now() >= next_report {
                next_report += REPORT_EVERY;
                let status = player.status();
                println!(
                    "{:4} s  {:?}  latency {:.1} ms, spare {:.0} ms, {:?}",
                    epoch.elapsed().as_secs(),
                    status.state,
                    status.latency.as_secs_f64() * 1000.0,
                    status.spare.as_secs_f64() * 1000.0,
                    status.counters
                );
            }
        }
        println!("from the synth: {:?}", synth.counters());
        drop(player);
        Ok(synth.stop()?)
    }

    fn hear(choice: &Choice, seconds: u64) -> Result<(), Box<dyn Error>> {
        let origin = match choice {
            Choice::Default => Origin::Everything,
            Choice::Device(device) => Origin::Device(device.clone()),
        };
        let mut sound = Sound::default();
        sound.attach(Synth {
            stream: Box::new(|on_packet| {
                Running::start(MARGIN, || Ok(EmulatedSound::in_real_time(0)), on_packet)
            }),
            player: Box::new(|setup, reader| Player::start(setup, reader, WindowsDevices::new)),
            capturer: Box::new(|setup| Capturer::start(setup, WindowsDevices::new)),
        });
        sound.set_input(Input {
            on: true,
            origin,
            spare: Duration::from_millis(3),
        });
        for _ in 0..seconds {
            if stop_requested() {
                break;
            }
            thread::sleep(Duration::from_secs(1));
            let view = sound.view().input;
            let peak = view.peaks[0].max(view.peaks[1]);
            println!(
                "{:?}, latency {:.1} ms, spare {} ms, {} dropouts, peak {:.1} dB",
                view.state,
                view.latency.as_secs_f64() * 1000.0,
                view.spare.as_millis(),
                view.dropouts,
                20.0 * peak.log10()
            );
        }
        Ok(())
    }

    fn start(
        emulator: bool,
        mut writer: Writer,
        epoch: Instant,
    ) -> Result<Running, Box<dyn Error>> {
        let sound = move |from: &[u8], _: &mut [u8]| {
            writer.write(frames_from_bytes(from), epoch.elapsed());
        };
        if emulator {
            return Ok(Running::start(
                MARGIN,
                || Ok(EmulatedSound::in_real_time(0)),
                sound,
            )?);
        }
        let device = Arc::new(Device::open()?);
        Ok(Running::start(
            MARGIN,
            move || SynthSound::open(&device),
            sound,
        )?)
    }
}
