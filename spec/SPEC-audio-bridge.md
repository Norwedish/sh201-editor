# Spec: Audio bridge — V3

Status: approved by the owner on 2026-12-29. Plan: `tasks/plan.md`, "V3: USB audio on Windows"

Module id: `audio-bridge` (`spec/capability-map.md`). It builds on V1 (`spec/SPEC.md`) and V2, and inherits their tech stack, commands, code style, testing strategy and boundaries. This spec names only what it adds or changes.

## Objective

On Windows 11 the SH-201's USB port carries sound in both directions, but no driver makes it a sound card. This module lets the editor carry that sound itself:
- **Synth → PC:** the SH-201 plays on a sound device of the PC. A virtual cable or mixer counts as one, so a DAW can record the synth through it.
- **PC → synth:** what the PC plays comes out of the SH-201's outputs.
- **Recording:** a button records the synth to a WAV file, without a DAW.

Users: SH-201 owners on Windows 11 with the synth connected over USB. On Linux the synth already is a sound card, so nothing changes there.

### The owner's choices (2026-12-29)

- **Uses:** all of these: hearing the synth through the PC, recording in a DAW, recording in the editor, and PC sound through the synth.
- **First release, 0.3.0:** both directions at once.
- **DAW:** through a virtual cable or mixer such as Voicemeeter, and through an ASIO driver of our own. The driver is part of 0.3.0 too, and has its own spec: `spec/SPEC-daw-driver.md`.
- **Latency:** as low as possible.
- **PC sound to send:** "everything except the editor", plus a list of the PC's input devices. At first this was a list of the output devices; the owner changed it on 2027-01-01, because a virtual mixer such as Voicemeeter gives its sound at its inputs.
- **Starting:** off the first time. After that the editor remembers the choice, and starts the sound as soon as the synth is connected.
- **Recording:** only the synth, as 24-bit WAV at 44.1 kHz, unconverted.
- **Place:** a section of its own on the panel, in the panel's style.

## What is known, and what is not

**Known** (`docs/hardware-findings.md`):
- **Format:** 24-bit stereo at 44 100 Hz in both directions, one packet of at most 288 bytes per millisecond.
- **From the synth:** interface 1, alternate setting 1, endpoint `0x82`, asynchronous: the synth's clock sets the pace.
- **To the synth:** interface 0, alternate setting 1, endpoint `0x01`, adaptive: the synth follows the pace of what it gets.
- **On Linux,** both directions sounded clean. Linux couples them: it sends as many samples as it receives.
- **The VOLUME knob** does not change the level over USB.
- **Exclusive access:** only one program at a time can open the SH-201, so MIDI and audio must share one connection.

**Not known; the trial below answers these:**
1. **HW-UNVERIFIED: short packets to the synth.** At 44.1 kHz a packet carries 44 or 45 samples (264 or 270 bytes), but WinUSB fills every packet of a transfer to 288 bytes, except the last. Transfers of one packet each should therefore work. Drivers for the EDIROL SD-90 and the Behringer UM2 do it this way (`docs/asio-research.md`), so the risk is small, but Microsoft's documentation advises full packets.
2. **HW-UNVERIFIED: a gap-free stream** from Windows at such short transfers, also while the PC is busy.
3. **HW-UNVERIFIED: whether PC sound sent to the synth comes back** in the sound from the synth. The Owner's Manual (p. 55) says it does not, unless the patch uses EXT IN as an oscillator's wave. The editor then has to say that a recording contains it too.
4. **HW-UNVERIFIED: MIDI next to audio** on one connection: knobs, patch reads and backups keep working while sound streams.

## The trial comes first

Before anything of the editor is built, a small program on the owner's PC answers the four questions, in this order:
1. **Receive** for a minute and save a WAV file; count the packets that are missing or late.
2. **Send** a quiet test tone, −20 dBFS, for a minute. This plays through the synth, so it runs only with the owner's approval at that moment, with the volume turned down first. It is repeated with less waiting to be sent, to find the smallest margin without dropouts; the driver needs that number too.
3. **Both at once,** with MIDI reads in between.
4. **A longer run** of ten minutes or more with silence, for which nobody has to play or listen: a minute is too short to find a rare dropout. The owner chose the short runs on 2026-12-31.

**If sending does not work** in short packets, synth → PC and recording go on, and the owner decides what 0.3.0 becomes. This spec is then revised before the plan continues.

The trial also decides how MIDI and audio share the connection, which needs the owner's approval, because it touches V1's transport. The driver for DAWs uses the same part, without the editor:
- **A WinUSB layer of our own** for the SH-201 on Windows, for MIDI and audio, in place of `nusb`. The owner chose this on 2026-12-31, after the trial.
- **`nusb` with isochronous transfers,** once released. An API for them was proposed in December 2026 (its pull request #263), without a date.
- **A copy of `nusb`** in the repository with the few functions added.

## Behaviour

### The AUDIO section

A section on the panel with:
- **TO PC:** a power button, a list of the PC's output devices with "Windows' default device" first, a level knob and a stereo meter.
- **TO SYNTH:** a power button, a list of sources, a level knob and a stereo meter.
- **REC:** a button that lights while it records, the elapsed time, and a way to open the folder of the recordings.
- **Status:** one line, such as "Playing, 12 ms", "Off", or what went wrong and what to do.

**Where on the panel:** an area between PATCH and PATCH SETTINGS. While it is out of view, a strip under the top bar shows the same controls (`docs/design/panel.md`). The owner chose this from mock-ups on 2026-12-31.

**When it shows:** on Windows with a USB connection. With a MIDI interface it is disabled and says why. On Linux it is absent.

### Synth → PC

- **The way of the sound:** packets from the synth, converted to the device's sample rate, to the device through WASAPI in shared mode, so other programs keep their sound.
- **Two clocks:** the synth and the sound device never run at exactly the same speed. The converter follows the difference slowly, so that no click and no audible change of pitch occurs, for hours.
- **The default device:** when the user changes Windows' default device, the sound follows.

### PC → synth

- **An input device:** the editor takes what it brings in, from a microphone, a line input, or the end of a virtual cable or mixer.
- **Everything except the editor:** Windows' process loopback, which leaves out the editor's own sound.
- **The pace:** the editor sends as many samples as it receives from the synth, as Linux does. So the stream from the synth also runs when TO PC is off.
- **Silence:** when nothing plays, the synth gets silence, not a stalled stream.

### No feedback

The synth's own sound must not go back to the synth:
- TO SYNTH cannot take its sound from a virtual cable that TO PC plays into, and the other way round. The list shows why. The names of the cable's two ends tell that they belong together.
- When Windows' default device changes into the other end of the source, TO SYNTH stops and says so.
- **A virtual mixer can still make a loop** that the editor cannot see: it plays the synth's sound again as a sound of its own, which "everything except the editor" then takes along. The same goes for what a mixer sends to its inputs. The editor warns when that source, or a virtual input, is chosen while TO PC plays on a virtual device it recognises by its name, and the guide explains it.

### Latency

- **As low as the PC allows:** the editor asks the device for its shortest period, and starts with small buffers.
- **It grows only when needed:** after a dropout the buffer grows by a step, up to a limit, and the status shows the new latency. The next start begins from the last stable size.
- **Target:** at most 20 ms from the USB port to the sound device, on a device that offers short periods. A virtual cable, a mixer or Bluetooth adds its own. The trial and the measurement on the owner's PC decide whether the target holds; it replaces the 30–50 ms estimated in `spec/SPEC.md`.

### Recording

- **What:** exactly the samples the synth sends, before conversion and before the level knob: 24-bit stereo WAV at 44.1 kHz. It works with TO PC off.
- **Where:** the folder `SH-201 Editor` in the user's Music folder, named after the date and time. A recording never overwrites a file.
- **Missing packets** become silence of the same length, so the timing stays right, and the editor says how many there were.
- **Safe endings:** unplugging the synth, closing the editor or a full disk leaves a playable file with what was recorded until then. After a crash, at most the last few seconds are lost.
- **The limit:** a WAV file holds 4 GB, about 4.5 hours. Then the recording goes on in a next file, without a gap.

### Starting, stopping and errors

- **Remembered:** the power buttons, devices and levels, not a recording. A remembered device that is missing is named, and the sound does not go to another device by itself.
- **Unplugging the synth** stops the sound cleanly, and it starts again after reconnecting.
- **MIDI goes first:** if audio fails, the editor keeps working without it.
- **Backup, restore, Listen and RANDOM** keep working during sound.

## Project structure

- **`crates/usb-audio/` (new):** the packets of 44 or 45 samples, 24-bit samples, the stream to and from the synth, and the trial program as an example.
- **`crates/audio-bridge/` (new):** the buffers, the converter that follows two clocks, the levels and meters, the WAV writer, the choice of devices and the feedback rules. The sound devices sit behind a trait, so tests need none.
- **`src-tauri/`:** the commands, the settings, and the meters as events.
- **`src/lib/`:** the AUDIO section.
- **`crates/sh201-emulator/`:** sound from the emulator, a test tone with a clock that can run fast or slow, so the section works and is tested without the synth.
- **`docs/setup-windows.md`:** hearing, recording, a DAW through a virtual cable, and avoiding loops.

## Dependencies and unsafe code

Each needs the owner's approval, in the plan, after its licence and upkeep are checked:
- **WASAPI:** the `wasapi` crate, 0.29. The owner chose it on 2026-12-31 over `cpal`: it offers the shortest periods and "everything except the editor", so neither needs unsafe code of our own.
- **Converting sample rates:** `rubato` 5.2, without its FFT part. The owner chose it on 2026-12-31, after the comparison in Task 46.
- **Unsafe code:** WinUSB's isochronous functions, and perhaps process loopback, need it. The rule stays: one `sys` module per crate that needs it, one operation per unsafe block, with the reason why it is sound. Until now only `crates/win-pnp` had one.

## Testing strategy

- **Unit:**
  - the packets hold 441 samples per 10 ms, without drift over a day;
  - 24-bit samples go to and from the converter's format unchanged;
  - WAV files have the right header, also when cut off, and read back sample for sample;
  - the feedback rules allow and refuse the right pairs.
- **The converter, with simulated clocks:**
  - a clock up to 200 ppm off, for a simulated hour, gives no empty and no overfull buffer;
  - a sine stays a sine, within a noise limit that the plan sets;
  - after a dropout the buffer grows a step and the stream recovers.
- **Integration, with the emulator:** start, stop, unplug, reconnect, change of device, and recording while patches are read.
- **Smoke test:** the section with the emulator: on, meter moves, record, stop, and a file is there.
- **On the owner's PC and synth:** the trial, the latency, an hour of sound in both directions with the editor in use, and a recording into a DAW through a virtual cable.

## Boundaries

As before, plus:
- **Always:** audio code that runs in the sound's own thread never waits for the disk, the screen or a lock that others hold for long.
- **Ask first:** sending any sound to the owner's synth; every new dependency; replacing or copying `nusb`; a new crate with unsafe code.
- **Never:** a kernel driver, or changes to other programs' sound settings.

## Success criteria

- [ ] The trial answers the four questions, and the results are in `docs/hardware-findings.md`.
- [ ] The synth plays on a chosen device of the PC for an hour without an audible dropout, with the editor in use.
- [ ] PC sound plays from the synth's outputs for an hour without an audible dropout, from an input device and from "everything except the editor".
- [ ] The latency from USB to the device is measured, and is at most 20 ms on a device with short periods.
- [ ] A recording equals what the synth sent, sample for sample, tested with the emulator, and plays in a DAW.
- [ ] A DAW records the synth through a virtual cable.
- [ ] The synth's sound cannot be sent back to the synth by a choice in the editor.
- [ ] Unplugging, reconnecting and a missing device end in a clear status, never in a crash or a broken recording.
- [ ] MIDI, backup, restore, RANDOM and PATTERN work during sound.
- [ ] The tests above pass in CI, and the section works with the keyboard and has accessible names.

## Out of scope (deferred)

- **The SH-201 as a sound card for all programs:** needs a kernel driver, which the project rules out. A virtual cable does it.
- **Recording PC sound,** or synth and PC together.
- **Patch names in the recordings' names,** cutting or editing recordings, and MP3 or FLAC.
- **Audio on Linux:** the system already does it.

## Changes to the capability map (made on 2026-12-29)

- `audio-bridge` gains recording the synth to WAV, and depends on `editor-app` too.
- `usb-audio` becomes `daw-driver`: its name is too close to the new crate `crates/usb-audio`, and "ASIO" may not be in a product's name. It loses the shared device service, because either the editor or the DAW has the synth.
- `midi-bridge` is new: MIDI between the synth and a DAW, in the editor and in the driver.
- The V3 build order becomes audio-bridge -> midi-bridge -> daw-driver, all in 0.3.0.

## Open questions

1. The four questions under "What is known, and what is not".
2. How MIDI and audio share the connection: answered on 2026-12-31. A WinUSB layer of our own.
3. The place of the AUDIO section: answered on 2026-12-31. An area under PATCH, and a strip while that is out of view.
