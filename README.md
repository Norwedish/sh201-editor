# SH-201 Editor

An open-source, cross-platform editor for the **Roland SH-201** synthesizer, for **Windows 11** and **Linux**.

Roland's original editor (last supported on Windows XP/2000 and Mac OS 10.6) and USB driver (last supported on Windows 8) no longer work on current systems. This project aims to replace them.

> **Status: planning.** No code yet. The research is done and the V1 specification is written. Nothing here is usable yet.

## Goals

- Connect to the SH-201 over USB (or DIN MIDI) on Windows 11 and Linux.
- Edit all sound parameters live, with a UI modelled on the SH-201 front panel.
- Back up and restore all 32 user patches.
- Manage a patch library (`.syx` and JSON import/export).
- Later: randomizer, arpeggio and step-sequencer editor, system settings, vocoder (if reachable over MIDI), and a plugin.

## The driver question

We do **not** plan to write a custom driver. The first task is to measure whether the SH-201 is USB class-compliant. If it is, Windows 11 and Linux handle it with built-in drivers and the deliverable is documentation (plus a udev rule on Linux). If it is not, the fallback is the DIN MIDI ports with a USB-MIDI interface. See [`spec/SPEC.md`](spec/SPEC.md).

## Roadmap

| Version | Scope |
|---|---|
| V1 | Connection, live knobs, backup/restore, patch library, Windows and Linux packaging |
| V2 | Randomizer, arpeggio/sequencer editor, system parameters, vocoder (if possible) |
| V3 | CLAP/VST3 plugin |

## Planned stack

Rust core (SysEx codec, parameter table, patch model), `midir` for MIDI, and a [Tauri](https://tauri.app/) v2 app with a TypeScript front end. A software emulator of the SH-201 allows testing without hardware.

## Repository layout

| Path | Contents |
|---|---|
| `spec/` | V1 specification and capability map |
| `reports/` | Research report |
| `research_notes/` | Raw research notes behind the report |

## Legal

This project is clean-room. It is written from Roland's public MIDI Implementation document and does not contain, bundle or host Roland's drivers, installers or editor software. It is not affiliated with or endorsed by Roland Corporation. "Roland" and "SH-201" are trademarks of their respective owners.

The software licence (MIT or Apache-2.0) will be chosen before the first release. Until then, no licence file is present.

## Contributing

Ideas and hardware test reports are welcome once the first code lands. Please write issues, commits and pull requests in English.
