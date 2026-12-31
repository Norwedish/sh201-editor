# Capability Map: SH-201 Editor

| Module id | Responsibility | Depends on | Version |
|---|---|---|---|
| hw-discovery | Scripts, a checklist and docs for hardware sessions on Windows, WSL 2 (usbipd-win) and native Linux. Covers the descriptor dump, bound drivers, MIDI ports, an identity request and a backup capture. Produces `docs/hardware-findings.md` | - | V1 |
| usb-analysis | Turns the descriptor dump into a confirmed USB layout (interfaces, endpoints, formats) and confirms the transport decision. Starts from `docs/legacy-software-analysis.md` | hw-discovery | V1 |
| sh201-core | Rust crate: SysEx codec (RQ1/DT1, checksum), data-driven parameter table, patch model, `.syx` import/export, CC mapping | hw-discovery (verification) | V1 |
| sh201-emulator | Software SH-201 that answers RQ1/DT1 as the Roland PDF describes, for tests without hardware | sh201-core | V1 |
| midi-transport | `MidiTransport` trait and the `midir` implementation (ALSA on Linux, WinMM for DIN interfaces on Windows), port selection, SysEx timing | sh201-core | V1 |
| usb-transport | Windows: userspace USB-MIDI over Microsoft's WinUSB driver, plus the guided WinUSB setup, needed once per USB port | usb-analysis, midi-transport | V1 |
| editor-app | Tauri v2 app with a front-panel UI, live knobs, patch choice and WRITE, and backup/restore | midi-transport, usb-transport, sh201-core | V1 |
| patch-library | Storage, naming, tags, import/export (`.syx`, JSON) | sh201-core, editor-app | V1 |
| packaging | NSIS (Windows), AppImage/deb (Linux), GitHub Actions CI, setup docs for both platforms (WinUSB setup on Windows, a udev rule on Linux if needed) | editor-app | V1 |
| randomizer | Patch generator/morph on top of the parameter table | sh201-core, editor-app | V2 |
| arp-seq-editor | Arpeggio pattern editor (66 bytes per pattern, step grid with velocity) | sh201-core, editor-app | V2 |
| system-settings | System parameters (System Common). Replaces `vocoder-system`, because the SH-201 has no vocoder | sh201-core, editor-app | V1 |
| audio-bridge | Windows, inside the editor. In one direction, the SH-201's USB audio goes to the PC's sound card. In the other, what the PC plays (WASAPI loopback) goes to the SH-201's outputs. Both use WinUSB isochronous transfers, with resampling and clock-drift correction. It also records the synth to a WAV file. It runs only while the editor runs. Linux: not needed, since ALSA handles audio natively | usb-analysis, usb-transport, editor-app | V3 (first) |
| midi-bridge | Windows: MIDI between the synth and a DAW through a MIDI loopback, in the editor or in the DAW driver, whichever has the synth. Linux: not needed, since ALSA already shares the port | midi-transport, usb-transport, editor-app | V3 |
| daw-driver | Windows: a user-mode ASIO driver for DAWs (GPLv3), reusing the isochronous streaming of `audio-bridge` and the MIDI of `midi-bridge`. Either the editor or the DAW has the synth, and it passes between them. Linux: documentation only. No kernel driver | audio-bridge, midi-bridge | V3 |
| plugin | CLAP plugin (VST3 possibly through a wrapper) that opens the device itself | sh201-core, midi-transport | V4 |

V1 build order: hw-discovery -> usb-analysis (parallel with sh201-core) -> sh201-emulator -> midi-transport -> usb-transport -> editor-app (with system-settings) -> patch-library -> packaging

V3 build order: audio-bridge -> midi-bridge -> daw-driver, released together as 0.3.0

Dependencies point one way only. There are no cycles.

Change log:
- `vocoder-system` was renamed to `system-settings` before any module spec existed.
- `usb-transport` moved from V2 to V1, and `usb-audio` was narrowed to user-mode ASIO.
- `audio-bridge` was added at the start of V3, before `usb-audio` (2026-12-13).
- `usb-audio` became `daw-driver`, without the shared device service; `midi-bridge` was added; and `audio-bridge` gained recording to WAV: the owner's decisions for V3 (2026-12-29, `spec/SPEC-audio-bridge.md` and `spec/SPEC-daw-driver.md`).
- `usb-transport` used `nusb` instead of libusb in V1 and V2 (the owner's choice after hardware session 2). Since V3 it uses a WinUSB layer of our own, which it shares with the sound (the owner's choice, 2026-12-31). The WinUSB setup is needed once per USB port, because the SH-201 has no serial number (2026-12-14).
- `system-settings` moved from V2 to V1, and `editor-app` gained patch choice and WRITE: the owner's decisions while reviewing the panel mockups (2026-12-15, `docs/design/panel.md`).
