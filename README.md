# SH-201 Editor

An open-source, cross-platform editor for the **Roland SH-201** synthesizer, for **Windows 11** and **Linux**.

Roland's original editor (last supported on Windows XP/2000 and Mac OS 10.6) and USB driver (last supported on Windows 8) no longer work on current systems. This project aims to replace them.

> **Status: early development.** The research, specification and plan are done, and the first code is being written. Nothing here is usable yet.

## Goals

- Connect to the SH-201 over USB (or DIN MIDI) on Windows 11 and Linux, without Roland's driver.
- Edit all sound parameters and system settings live, with a UI in the style of the SH-201's front panel that shows every parameter, including the ones the synth hides in button combinations.
- Choose patches on the synth and store edited ones in a user slot.
- Back up and restore all 32 user patches.
- Manage a patch library (`.syx` and JSON import/export).
- Later: randomizer, arpeggio pattern editor, USB audio on Windows (an audio bridge in the editor, then ASIO), and a plugin.

## The driver question

The SH-201's USB port carries both audio and MIDI. Roland's last driver (for Windows 8) deliberately refuses to install on newer Windows. It is not compatible with Memory Integrity, and Windows 11 is withdrawing trust from drivers signed the way it is. The details are in [`docs/legacy-software-analysis.md`](docs/legacy-software-analysis.md).

The plan:

- **Linux:** the kernel's generic Roland support should handle both MIDI and audio without any driver. This still has to be confirmed on hardware.
- **Windows 11, MIDI:** the editor talks to the SH-201 over USB itself, through Microsoft's own WinUSB driver and the `nusb` library. There is no kernel driver of our own, and Secure Boot and Memory Integrity stay on. DIN MIDI through any USB-MIDI interface also works.
- **Windows 11, audio (V3):** first an audio bridge in the editor, so you hear the synth through the PC's sound card and can play PC audio through the synth. Then a user-mode ASIO driver for DAWs. A system-wide kernel audio driver is not planned, because it would need Microsoft certification and a paid EV certificate.

See [`spec/SPEC.md`](spec/SPEC.md).

## Roadmap

| Version | Scope |
|---|---|
| V1 | Connection (USB on Linux and Windows, DIN MIDI), live editing of every patch parameter and system setting, patch choice and WRITE, backup/restore, patch library, Windows and Linux packaging |
| V2 | Randomizer, arpeggio pattern editor |
| V3 | USB audio on Windows: an audio bridge in the editor (synth ↔ PC sound card), then a user-mode ASIO driver |
| V4 | CLAP/VST3 plugin |

## Planned stack

Rust core (SysEx codec, parameter table, patch model), `midir` for ALSA and DIN MIDI, `nusb` over WinUSB for USB on Windows, and a [Tauri](https://tauri.app/) v2 app with a TypeScript and Svelte 5 front end. A software emulator of the SH-201 allows testing without hardware.

## Repository layout

| Path | Contents |
|---|---|
| `crates/` | Rust crates: `sh201-core` (protocol core, parameter tables, patch model, `.syx`), `sh201-emulator` (a software SH-201 for tests), `midi-transport` (the `MidiTransport` trait, a loopback for tests and the `midir` backend), `usb-transport` (the USB-MIDI packet codec and the USB-MIDI transport over WinUSB with `nusb`), `win-pnp` (the SH-201's device nodes through Windows' PnP API, also without a driver, the WinUSB installation, and starting the setup helper through a UAC prompt; the only crate with unsafe code) and `usb-setup` (`sh201-usb-setup.exe`, the WinUSB setup helper with its undo) |
| `src-tauri/` | The Tauri app (Rust side): the connection session, live editing of the temporary patch, and their commands |
| `src/`, `index.html`, `prototype/` | The frontend (Svelte 5): the connection panel, the knobs, and the knob prototype of Task 18 |
| `e2e/` | The WebdriverIO smoke test |
| `spec/` | V1 specification and capability map |
| `tasks/` | Implementation plan and task list |
| `tools/` | Read-only hardware discovery scripts for the hardware sessions |
| `docs/` | Analyses, design documents (`docs/design/`), hardware-session checklists and findings, and later setup guides |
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

For now the app shows the connection panel and five knobs of the upper tone, which edit the synth's current patch live and follow changes made on the synth. Debug builds also offer a software SH-201, the emulator, so the app can be tried without hardware; a release build offers it when `SH201_EMULATOR` is set. The smoke test drives a debug build against the emulator through WebDriver. It needs [`tauri-driver`](https://v2.tauri.app/develop/tests/webdriver/) and, on Linux, WebKitWebDriver (the Debian/Ubuntu package `webkitgtk-webdriver`, called `webkit2gtk-driver` on older releases):

```bash
cargo install --locked tauri-driver
xvfb-run -a npm run e2e   # without xvfb-run when a display is available
```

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

Ideas and hardware test reports are welcome once the first code lands. Please write issues, commits and pull requests in English.
