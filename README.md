# SH-201 Editor

An open-source, cross-platform editor for the **Roland SH-201** synthesizer, for **Windows 11** and **Linux**.

Roland's original editor (last supported on Windows XP/2000 and Mac OS 10.6) and USB driver (last supported on Windows 8) no longer work on current systems. This project aims to replace them.

> **Status: planning.** No code yet. The research is done and the V1 specification is written. Nothing here is usable yet.

## Goals

- Connect to the SH-201 over USB (or DIN MIDI) on Windows 11 and Linux, without Roland's driver.
- Edit all sound parameters live, with a UI modelled on the SH-201 front panel.
- Back up and restore all 32 user patches.
- Manage a patch library (`.syx` and JSON import/export).
- Later: randomizer, arpeggio pattern editor, system settings, USB audio on Windows (ASIO), and a plugin.

## The driver question

The SH-201's USB port carries both audio and MIDI. Roland's last driver (for Windows 8) deliberately refuses to install on newer Windows. It is not compatible with Memory Integrity, and Windows 11 is withdrawing trust from drivers signed the way it is. The details are in [`docs/legacy-software-analysis.md`](docs/legacy-software-analysis.md).

The plan:

- **Linux:** the kernel's generic Roland support should handle both MIDI and audio without any driver. This still has to be confirmed on hardware.
- **Windows 11, MIDI:** the editor talks to the SH-201 over USB itself, through Microsoft's own WinUSB driver and libusb. There is no kernel driver of our own, and Secure Boot and Memory Integrity stay on. DIN MIDI through any USB-MIDI interface also works.
- **Windows 11, audio:** a user-mode ASIO driver for DAWs (V3). A system-wide kernel audio driver is not planned, because it would need Microsoft certification and a paid EV certificate.

See [`spec/SPEC.md`](spec/SPEC.md).

## Roadmap

| Version | Scope |
|---|---|
| V1 | Connection (USB on Linux and Windows, DIN MIDI), live knobs, backup/restore, patch library, Windows and Linux packaging |
| V2 | Randomizer, arpeggio pattern editor, system settings |
| V3 | USB audio on Windows as a user-mode ASIO driver |
| V4 | CLAP/VST3 plugin |

## Planned stack

Rust core (SysEx codec, parameter table, patch model), `midir` for ALSA and DIN MIDI, libusb over WinUSB for USB on Windows, and a [Tauri](https://tauri.app/) v2 app with a TypeScript front end. A software emulator of the SH-201 allows testing without hardware.

## Repository layout

| Path | Contents |
|---|---|
| `spec/` | V1 specification and capability map |
| `docs/` | Analyses and, later, hardware findings and setup guides |
| `reports/` | Research report |
| `research_notes/` | Raw research notes behind the report |

## Legal

This project is clean-room. It is written from Roland's public MIDI Implementation document and the public USB-MIDI and USB Audio specifications. It does not contain, bundle or host Roland's drivers, installers or editor software. It is not affiliated with or endorsed by Roland Corporation. "Roland" and "SH-201" are trademarks of their respective owners.

The software licence (MIT or Apache-2.0) will be chosen before the first release. Until then, no licence file is present.

## Contributing

Ideas and hardware test reports are welcome once the first code lands. Please write issues, commits and pull requests in English.
