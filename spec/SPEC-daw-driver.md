# Spec: DAW driver and MIDI for the DAW — V3

Status: approved by the owner on 2026-12-29. Plan: `tasks/plan.md`, "V3: USB audio on Windows"

Module ids: `daw-driver` (called `usb-audio` before) and `midi-bridge` (`spec/capability-map.md`). Both ship in 0.3.0, after `audio-bridge` (`spec/SPEC-audio-bridge.md`), whose USB part they share. The background is in `docs/asio-research.md`.

## Objective

On Windows 11, a DAW uses the SH-201 over its USB cable alone:
- **Sound:** the DAW records the synth and plays through its outputs, with an ASIO driver of our own.
- **Notes:** the DAW receives what is played on the synth, and can play the synth.

Users: SH-201 owners with a 64-bit DAW on Windows 11. On Linux, ALSA already does both.

### The owner's choices (2026-12-29)

- **Release:** the driver is part of 0.3.0, so all audio comes in one release.
- **One of the two:** either the DAW's driver or the editor has the synth, not both at once.
- **Licence:** GPLv3 for the driver only. Everything else stays `MIT OR Apache-2.0`.
- **MIDI:** part of 0.3.0. Whoever has the synth passes the MIDI on: the driver while a DAW uses it, otherwise the editor.

## The driver

- **In the DAW** it shows as "SH-201 (USB)", with 2 inputs and 2 outputs, 24-bit in 32-bit samples, at 44.1 kHz only. The DAW's project must be at 44.1 kHz too.
- **The clock** is the synth's. Nothing is converted, so a recording equals what the synth sent.
- **Buffer sizes:** 64 to 2048 samples; the preferred size and the margin for sending come from the trial.
- **Its settings window,** opened from the DAW, shows the state and the dropouts, and has the margin for sending and the MIDI port.
- **Errors:** without the synth, or when another program has it, the driver says so in words, and the DAW keeps running. Unplugging the synth gives silence and a message to the DAW, never a crash.

**The price,** which the guide explains: most DAWs use one ASIO driver at a time, so the DAW's whole output then goes to the synth's outputs. With a second audio interface, the editor with a virtual cable or mixer is the better way.

## Who has the synth

- **A DAW starts using the driver while the editor is connected:** the driver asks the editor to let go. The editor disconnects and shows that a DAW has the synth.
- **The editor is busy** with a backup, a restore, a WRITE or a recording: it keeps the synth, and the driver tells the DAW why.
- **The DAW lets go:** the editor connects again by itself, if it was connected before.
- **The editor starts while a DAW has the synth:** it shows that, and connects when the DAW lets go.

While the DAW has the synth, the editor's knobs, patch reads and AUDIO section do not work. Edits in the editor that are not in the synth yet are kept, as they are when the cable is unplugged.

## MIDI for the DAW

- **The way:** a MIDI loopback, a virtual cable between two programs. Windows 11 has one built in (Windows MIDI Services); others work too. The editor or the driver uses one end, the DAW the other.
- **Choosing it:** a MIDI port in the editor's settings, off by default. The driver uses the same choice.
- **What passes:** notes, controllers, pitch bend, aftertouch, program changes and clock with its start, continue and stop, in both directions. SysEx does not, so a DAW cannot overwrite patches by accident.
- **Next to the editor:** a controller from the DAW also moves the knob on the panel, as one from the synth does.
- **Double notes:** when the DAW sends the synth's own notes back, they sound twice. The guide explains LOCAL SWITCH and the DAW's settings; the editor does not change them by itself.

## Project structure

- **`crates/daw-driver/` (new, `GPL-3.0-only`):** the DLL and its settings window. Its licence text is in the crate, and nothing outside it may depend on it.
- **`crates/midi-bridge/` (new):** what passes and what does not, and the two ports. Used by the editor and the driver.
- **`crates/usb-audio/`** (from `audio-bridge`): the USB streams. It knows nothing of the editor's window, so that the driver can use it.
- **`tools/` or an example of the crate:** a small test host that loads the DLL without registering it.
- **The installer** registers the driver and removes it. If a DAW is using it during an update, the installer says so.
- **Documentation:** `docs/setup-windows.md` gets a part about DAWs; the README and the release notes name both licences and Steinberg's trademark.

"ASIO" is a trademark of Steinberg and may not be in a product's name, so no crate, file or driver name contains it.

## Testing strategy

- **Unit:** the layout of every structure shared with the DAW, checked when compiling; samples in and out unchanged; which MIDI messages pass; the rules for who has the synth.
- **In CI:** the test host with the emulator: load, start, change the buffer size, stop, unload, a hundred times, and a recording that equals what the emulator sent.
- **On the owner's PC:** Adobe Audition, and a 64-bit DAW with MIDI that the owner chooses before that check, as Audition has no MIDI: record, play back, change the buffer size, close the program while playing, and unplug the synth.

## Boundaries

As in `spec/SPEC-audio-bridge.md`, plus:
- **Always:** an error in the driver is caught inside the DLL and never reaches the DAW as a crash.
- **Ask first:** a new dependency; registering the driver on the owner's PC; passing SysEx.
- **Never:** code from other GPL or LGPL drivers in the crates under MIT/Apache-2.0; files of Steinberg's SDK outside `crates/daw-driver`.

## Success criteria

- [ ] Two 64-bit programs with ASIO, one of them a DAW with MIDI, record the synth and play through it for an hour without an audible dropout.
- [ ] The latency is measured, with the smallest buffer size that gave no dropouts in ten minutes.
- [ ] A recording through the driver equals what the emulator sent, sample for sample.
- [ ] A DAW plays the synth, and records what is played on it, over the USB cable alone, with the driver and with the editor.
- [ ] The synth goes from the editor to the DAW and back without a restart or replugging.
- [ ] Unplugging the synth never crashes the DAW.
- [ ] Installing, updating and removing leave no registration behind that does not work.

## Out of scope (deferred)

- **The editor and a DAW's driver at the same time.** The choice of "one of the two" can grow into this later, if the editor then passes the sound on.
- **32-bit DAWs,** and Windows on ARM.
- **More than one DAW** at a time.
- **A virtual MIDI device of our own** through Microsoft's newer SDK, which would make the loopback unnecessary.

## Open questions

1. **HW-UNVERIFIED:** the smallest stable buffer size and margin on the SH-201. The trial answers it.
2. Whether `midir`, which the editor already uses, sees Windows' built-in loopback: answered on 2027-01-01, on the owner's PC with Windows 11 26H2. It does:
   - **The loopback is part of Windows,** but a PC has none until one is made: with the MIDI service running, WinMM, which `midir` uses, offered no such port.
   - **Making one** takes Microsoft's [MIDI Loopback Setup](https://microsoft.github.io/MIDI/tools/midiloopbacksetup), one of the Windows MIDI Services Tools. Those are a preview to download until Microsoft releases them in 2027. The pair they make by default is "Default App Loopback (A)" and "(B)": what goes into one comes out of the other. It stays after a restart, without the tool.
   - **Through `midir`:** both ends are an input and an output port. Notes, controllers, pitch bend, both kinds of aftertouch, program changes, SysEx, and the clock with its start, continue and stop arrived unchanged. All but the clock messages, which were only sent from A to B, were tried in both directions. Each took less than 0.3 ms. A thousand controllers in a row arrived complete and in order. Nothing came back to the sender.
   - **The editor uses one end and the DAW the other,** as the spec already says.
   - **Keeping it after a restart:** made with `midi loopback create --save-to-config`, the pair was not saved, and no configuration file was found on that PC. What a user has to do for that is still to be found out for the guide.
   - **The clock:** both of the editor's transports leave Clock out of what they receive. Task 54 has to let it pass.
3. The settings window: a small window of its own, or a page of the editor. Decided in the plan.
