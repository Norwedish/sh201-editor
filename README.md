# SH-201 Editor

An open-source, cross-platform editor for the **Roland SH-201** synthesizer, for **Windows 11** and **Linux**.

Roland's original editor (last supported on Windows XP/2000 and Mac OS 10.6) and USB driver (last supported on Windows 8) no longer work on current systems. This project aims to replace them.

![The whole SH-201 Editor, connected to the SH-201 over USB, with its parts below each other: the top bar; PATCH, with the name, the patch choice, WRITE and the keyboard; PATCH SETTINGS, with the effects, EXT IN, the arpeggio and the controllers; the UPPER and LOWER tones, each with its oscillators, pitch envelope, mix, filter, amp, voice and LFOs; and SYSTEM.](docs/images/editor.png)

> **Status: V2 is released** as [version 0.2.0](https://github.com/Norwedish/sh201-editor/releases/tag/v0.2.0), with the randomizer and the arpeggio pattern editor. V1 was tested on a real SH-201 on Windows 11 and on Linux, and V2's new parts on Windows 11. Not tested on hardware yet: a MIDI interface instead of USB, and the AppImage.

## Getting started

Download the editor from the [releases page](https://github.com/Norwedish/sh201-editor/releases), then follow the guide for your system:
- **[Windows 11](docs/setup-windows.md):** installing, and the USB setup, once for every USB port.
- **[Linux](docs/setup-linux.md):** installing. The SH-201 needs no driver and no setup.

## New in V2

The PATTERN window, where you draw a patch's arpeggio pattern on a piano roll:

![The PATTERN window: a piano keyboard on the left, with a grid of 32 steps next to its keys. The starting pattern Up and down plays C4, E4, G4, C5, G4 and E4 on steps 1 to 6. Above the grid are End step, Clear, Shift, the starting patterns, and Random pattern with its density, notes, scale and octaves.](docs/images/pattern.png)

The RANDOM window, for a random patch, a variation or a morph:

![The RANDOM window: a lock for each section of the panel, the buttons Random patch and Vary with its amount, Undo and Redo, and Morph between two patches, A and B, with a slider.](docs/images/random.png)

## Goals
- Connect to the SH-201 over USB (or DIN MIDI) on Windows 11 and Linux, without Roland's driver.
- Edit all sound parameters and system settings live, with a UI in the style of the SH-201's front panel that shows every parameter, including the ones the synth hides in button combinations.
- Choose patches on the synth and store edited ones in a user slot.
- Back up and restore all 32 user patches.
- Manage a patch library (`.syx` and JSON import/export).
- Find new sounds with the randomizer: a random patch, a variation of the current one, or a morph between two patches, with locks per panel section and Undo.
- Draw a patch's arpeggio pattern on a piano roll while it plays, or start from a ready-made or random one.
- Later: USB audio on Windows (an audio bridge in the editor, and an ASIO driver), and a plugin.

## The driver question

The SH-201's USB port carries both audio and MIDI. Roland's last driver (for Windows 8) deliberately refuses to install on newer Windows. It is not compatible with Memory Integrity, and Windows 11 is withdrawing trust from drivers signed the way it is. The details are in [`docs/legacy-software-analysis.md`](docs/legacy-software-analysis.md).

The approach:

- **Linux:** the kernel's generic Roland support handles both MIDI and audio, without a driver or any setup. Confirmed on hardware.
- **Windows 11, MIDI:** the editor talks to the SH-201 over USB itself, through Microsoft's own WinUSB driver. There is no kernel driver of our own, and Secure Boot and Memory Integrity stay on. The editor sets this up once for every USB port; see the [Windows guide](docs/setup-windows.md). DIN MIDI through any USB-MIDI interface also works.
- **Windows 11, audio (V3):** first an audio bridge in the editor, so you hear the synth through the PC's sound card and can play PC audio through the synth. With it comes a user-mode ASIO driver, and MIDI, for DAWs. A system-wide kernel audio driver is not planned, because it would need Microsoft certification and a paid EV certificate.

See [`spec/SPEC.md`](spec/SPEC.md).

## Roadmap

| Version | Scope |
|---|---|
| V1 | Connection (USB on Linux and Windows, DIN MIDI), live editing of every patch parameter and system setting, patch choice and WRITE, backup/restore, patch library, Windows and Linux packaging |
| V2 | Randomizer, arpeggio pattern editor |
| V3 | USB audio on Windows: an audio bridge in the editor (synth ↔ PC sound card), and a user-mode ASIO driver with MIDI for DAWs |
| V4 | CLAP/VST3 plugin |

## Stack

Rust core (SysEx codec, parameter table, patch model), `midir` for ALSA and DIN MIDI, Microsoft's WinUSB for USB on Windows, and a [Tauri](https://tauri.app/) v2 app with a TypeScript and Svelte 5 front end. A software emulator of the SH-201 allows testing without hardware.

## Repository layout

| Path | Contents |
|---|---|
| `crates/` | Rust crates: `sh201-core` (protocol core, parameter tables, patch model, `.syx`), `sh201-emulator` (a software SH-201 for tests), `midi-bridge` (which MIDI passes between the synth and a DAW; in the making for 0.3.0), `midi-transport` (the `MidiTransport` trait, a loopback for tests and the `midir` backend), `usb-transport` (the USB-MIDI packet codec and the USB-MIDI transport over WinUSB), `usb-audio` (the open SH-201 over WinUSB, with its sound and MIDI endpoints; has unsafe code in one module), `audio-bridge` (the SH-201's sound to the PC's sound devices, and recording it; in the making for 0.3.0), `win-pnp` (the SH-201's device nodes through Windows' PnP API, also without a driver, the WinUSB installation, and starting the setup helper through a UAC prompt; has unsafe code in one module too) and `usb-setup` (`sh201-usb-setup.exe`, the WinUSB setup helper with its undo) |
| `src-tauri/` | The Tauri app (Rust side): the connection session, live editing, choosing and writing patches, backup and restore, the patch library, the steps and histories of the randomizer and the pattern editor, the USB setup, and the Windows installer's hooks |
| `src/`, `index.html`, `prototype/` | The frontend (Svelte 5): the front panel with every parameter, the PATTERN window, the top bar with the connection, LIBRARY, BACKUP, RANDOM and SETTINGS, and the knob prototype of Task 18 |
| `e2e/` | The WebdriverIO smoke test, and the script that makes the pictures of the guides |
| `spec/` | V1 specification and capability map |
| `tasks/` | Implementation plan and task list |
| `tools/` | Read-only hardware discovery scripts for the hardware sessions |
| `docs/` | The setup guides, analyses, design documents (`docs/design/`), hardware-session checklists and findings, and the release process |
| `reports/` | Research report |
| `research_notes/` | Raw research notes behind the report |

## Building

You need stable Rust and Node.js 22 or later.
- **Linux:** `midir` needs the ALSA headers, and Tauri needs WebKitGTK and a few other libraries. On Debian or Ubuntu:

  ```bash
  sudo apt install build-essential pkg-config libasound2-dev libwebkit2gtk-4.1-dev \
    libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  ```
- **Windows:** the Rust MSVC toolchain. WebView2 is part of Windows 11.

Then:

```bash
npm ci                  # frontend packages
npm test                # frontend tests
cargo test --workspace  # Rust crates
npm run tauri dev       # the app
```

The ALSA tests of the `midir` backend need the ALSA sequencer of a native Linux system. WSL 2 and CI runners do not have it, so these tests are skipped by default. Run them with `cargo test -p midi-transport -- --ignored`.

Debug builds also offer a software SH-201, the emulator, so the app can be tried without hardware; a release build offers it when `SH201_EMULATOR` is set. The smoke test drives a debug build against the emulator through WebDriver. It needs [`tauri-driver`](https://v2.tauri.app/develop/tests/webdriver/) and, on Linux, WebKitWebDriver (the Debian/Ubuntu package `webkitgtk-webdriver`, called `webkit2gtk-driver` on older releases):

```bash
cargo install --locked tauri-driver
xvfb-run -a npm run e2e   # without xvfb-run when a display is available
```

The pictures in the guides and in this README show the editor on Windows. There, `npm run screenshots:windows -- <path of sh201-editor.exe>` makes them, with only Node.js and a release build. It drives the editor with the emulator, stages the states that the emulator cannot show, and saves the pictures in `docs/images/`. The Linux guide's picture comes from `npm run screenshots`, on Linux, with the smoke test's tools. For the picture of the whole editor, it scrolls through the page and stacks strips of the window.

Debug builds link to the knob prototype of Task 18: 100 knobs in Svelte 5. To measure it, start a release build with `SH201_BENCH=auto`. The benchmark then runs on its own and prints its results:

```bash
npx tauri build --no-bundle
SH201_BENCH=auto target/release/sh201-editor
```

## Legal

This project is clean-room. It is written from Roland's public MIDI Implementation document and the public USB-MIDI and USB Audio specifications. It does not contain, bundle or host Roland's drivers, installers or editor software. It is not affiliated with or endorsed by Roland Corporation. "Roland" and "SH-201" are trademarks of their respective owners.

## Licence

Licensed under either of the [Apache License, Version 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in this project, as defined in the Apache-2.0 license, is dual licensed as above, without any additional terms or conditions.

## Contributing

Ideas and hardware test reports are welcome: please [open an issue](https://github.com/Norwedish/sh201-editor/issues). Please write issues, commits and pull requests in English.
