# Spec: SH-201 Editor — V1

Sources: `reports/SH-201 editor and driver research.md`, `research_notes/`, `docs/legacy-software-analysis.md` and `docs/hardware-findings.md`.
Capability map: `spec/capability-map.md`.

## Objective
An open-source, cross-platform editor (Windows 11 + Linux) for the Roland SH-201 that replaces Roland's outdated editor and driver.

Users: SH-201 owners, starting with the project owner.

Success: on both platforms you can connect the synth over USB, control it live, fully back it up and restore it, and manage patches. This works without Roland's driver and without lowering Windows security settings.

## Driver and USB strategy

### Findings
Details are in `docs/legacy-software-analysis.md`.
- **Roland's driver is not usable.** The last version (for Windows 8) refuses to install on Windows 8.1 and later. It is not compatible with Memory Integrity, and it falls under Microsoft's 2026 withdrawal of trust for cross-signed kernel drivers.
- **The SH-201 is not USB class-compliant** (confirmed in hardware session 1). Its device and interface classes are vendor-specific, and it has no AudioControl interface. Inside those interfaces it uses standard USB Audio Class 1 format descriptors and standard USB-MIDI 1.0 event packets. Windows 11 shows it as one unknown device with no driver.
- **Linux supports it.** Since kernel 3.11, generic Roland support in `snd-usb-audio` binds all three interfaces and creates the MIDI port and the playback and capture devices. Confirmed on kernel 6.18 in WSL 2, and natively on Zorin OS 18.2 with kernel 7.0 in session 2, where MIDI, playback and recording all worked without any setup.

### Decisions
1. **Linux:** no driver. The app uses ALSA MIDI through `midir`, and audio works natively through ALSA/PipeWire. The deliverable is documentation. Session 2 showed that no udev rule is needed.
2. **Windows MIDI (V1):** a userspace USB transport. Microsoft's own WinUSB driver is bound to the SH-201 once per USB port, and the app then talks USB-MIDI to it through `nusb`. How it is bound and undone: `docs/design/winusb-setup.md`. This works with Secure Boot and Memory Integrity on. DIN MIDI through any USB-MIDI interface remains a fallback, through `midir`.
3. **Windows audio (V3):** everything runs in user mode over WinUSB isochronous transfers.
   - **First, an audio bridge inside the editor:** the synth's sound goes to the PC's sound card, and PC audio goes to the synth's outputs.
   - **Then, a user-mode ASIO driver for DAWs.**
   - **No kernel driver.** A system-wide (WASAPI) driver would need WHCP certification with HLK test results and an EV certificate, which the project rules out.
4. **Verify first:** the hardware session confirms each step before it is built.

## Language and Git Conventions
All git-facing material is written in English: code, comments, docs, specs, commit messages, issues and pull requests. Conversation with the project owner may be in Dutch.

## Assumptions
1. **Roland protocol:** as documented in `SH-201_MI.pdf` v1.00. Manufacturer 0x41, model ID `00 00 16`, RQ1 `11` and DT1 `12`, device ID 0x10. The identity reply and whole-patch RQ1 were confirmed in session 1. DT1 writes are still to be verified.
2. **USB layout:** confirmed in session 1 (`docs/hardware-findings.md`). The device runs at USB 1.1 full speed.
   - Interfaces 0 and 1 are audio streaming: 24-bit stereo at 44.1 kHz, isochronous OUT `0x01` (adaptive) and IN `0x82` (asynchronous).
   - Interface 2 is MIDI, with Roland's `F1 02` descriptor (1 input, 1 output port), bulk OUT `0x03` and IN `0x84`.
3. **MIDI path:** on Linux, ALSA through `midir`. On Windows, `nusb` over WinUSB, or `midir` for DIN interfaces. Not Web MIDI.
4. **Clean-room sources:** the only protocol sources are Roland's public MIDI Implementation PDF and the public USB-MIDI and USB Audio specifications. We take no code or data from:
   - Roland's driver or editor, including the editor's XML definition file;
   - KnobKraft Orm (AGPL);
   - the unlicensed Python script.
5. **No Roland files in the repo:** they are never bundled, hosted or committed. `vendor-private/` is git-ignored.
6. **Licence:** `MIT OR Apache-2.0` (dual, the Rust convention), added with the first code. The ASIO component may need a different licence (see Open Questions).
7. **Hardware access:** the hardware is not always available. Tests run against an emulator, and verification happens in separate hardware sessions.

## Tech Stack
- Rust (stable), Tauri 2.13.x, `midir` 0.11.x (ALSA; WinMM for DIN interfaces). Own SysEx codec.
- USB on Windows: `nusb` 0.2 over Microsoft's WinUSB, chosen by the owner on 2026-12-14 after the Task 15 spike. Isochronous transfers for the V3 audio work are still open (Open Question 7).
- Frontend: TypeScript + Svelte 5 + Vite, with SVG knobs. Chosen by the owner on 2026-12-14 after the Task 18 prototype (see Open Question 9).
- Tests: `cargo test`, Vitest, and WebdriverIO (`tauri-driver`, alpha) for smoke tests.
- CI: GitHub Actions (windows-latest, ubuntu-latest).

## Commands
```
Build core:     cargo build -p sh201-core
Test core:      cargo test -p sh201-core -p sh201-emulator
Lint:           cargo clippy --workspace -- -D warnings ; cargo fmt --check
Dev app:        npm run tauri dev
Build app:      npm run tauri build
Frontend test:  npm test
Hardware tools: pwsh tools/hw-discovery.ps1   |  bash tools/hw-discovery.sh
```

## Project Structure
```
crates/sh201-core/        SysEx codec, parameter table, patch model
crates/sh201-emulator/    virtual SH-201 for tests
crates/midi-transport/    MidiTransport trait + midir implementation
crates/usb-transport/     userspace USB-MIDI over WinUSB with nusb (Windows)
crates/win-pnp/           the SH-201's device nodes through Windows' PnP API (the only unsafe code)
crates/usb-setup/         sh201-usb-setup.exe: the WinUSB setup helper and its undo
src-tauri/                Tauri backend (commands)
src/                      frontend (panel UI)
tools/                    hardware discovery scripts
docs/                     analyses, hardware findings, setup guides
spec/ tasks/ research_notes/ reports/
```

## Code Style
Rust: standard `rustfmt`, no `unwrap()` in library code. No `unsafe` code, except in one module of `crates/win-pnp`, which calls Windows' PnP API and starts the setup helper through a UAC prompt: there every unsafe block holds one operation and says why it is sound, enforced by Clippy (the owner's decisions of 2026-12-14). Parameters live in one data table, not scattered constants:
```rust
Param { name: "Cutoff", addr: [0x10, 0x00, 0x20, 0x07], len: 1, range: 0..=127, cc: Some(74) }
```

## Testing Strategy
- **Unit:** checksum, address and length arithmetic, and parser round trips with fixtures from the Roland PDF.
- **Integration:** the editor backend against `sh201-emulator`, through an in-process loopback transport in CI and over virtual MIDI ports for manual checks.
- **Hardware sessions:**
  - **Windows:** a check of which driver, if any, binds without Roland's driver. Optionally a USBTreeView descriptor dump.
  - **WSL 2 + usbipd-win,** in a separate Ubuntu 26.04 distro:
    - `lsusb -v -d 0582:00ad`;
    - load `snd-usb-audio`;
    - a MIDI identity request with `amidi`.

    The owner's Debian distro is not used. All WSL 2 distros share one kernel, so `wsl --shutdown` is never run: it would also stop the owner's Debian project. WSL is not used for judging audio quality.
  - **Native Linux:** the owner's laptop running Zorin OS (Ubuntu-based), with read-only commands only. A full test without drivers:
    - `aplay -l`, `arecord -l` and `amidi -l`;
    - a MIDI round trip;
    - audio playback and recording.
  - Results go into `docs/hardware-findings.md`. Facts such as descriptors and timing become test fixtures. The owner's patch data does not.
- **Frontend:** Vitest for components, and WebdriverIO for one smoke path.

## V1 Scope (capabilities)
1. **Connection:** device and port selection, identity request and connection status. Clear errors point to the setup guide. Transports:
   - USB on Linux (ALSA);
   - USB on Windows (WinUSB);
   - DIN MIDI on both platforms.
2. **WinUSB setup (Windows):** a guided installation of Microsoft's WinUSB driver for the SH-201, once per USB port, with a documented way to undo it. The design and security review are in `docs/design/winusb-setup.md`, approved by the owner.
3. **Live knobs:**
   - **Patch:** edit all patch parameters via DT1. That covers the two tones (upper/lower), Common, Delay, Reverb and Arpeggio Common. EXT IN's audio filter is reached only through its two CCs, because it has no address. The editor cannot read it, so it sets the filter fully open on every connection (the owner's choice, 2026-12-15).
   - **System:** the system settings (System Common) too, moved from V2 by the owner on 2026-12-15.
   - **Mirroring:** panel changes are mirrored when the hardware reports them. With default settings the SH-201 reports only parameters that have a CC number, so the editor can also refresh everything by reading the temporary patch again (RQ1).
4. **Backup/restore:** fetch all 32 user patches (one RQ1 per patch) and restore them as `.syx`, with progress and checksum verification.
5. **Patch library:** save, rename (12 characters), tag, import/export (`.syx`, own JSON), and send a patch to a user slot. The design and the owner's choices of 2026-12-17 are in `docs/design/library.md`.
6. **UI:** the layout and design language of the SH-201 front panel, with every parameter visible: `docs/design/panel.md`, approved by the owner on 2026-12-15.
   - **Patch bar:** choose a patch on the synth, and with WRITE store the edited patch in a USER slot after a confirmation. Added by the owner on 2026-12-15.
7. **Distribution:** NSIS installer and AppImage/deb, with setup documentation for both platforms.

## Boundaries
- **Always:**
  - run tests before every commit;
  - define parameters only through the table;
  - keep SysEx timing configurable;
  - mark every hardware assumption until it is verified.
- **Ask first:**
  - adding dependencies;
  - changing the licence;
  - writing to user slots outside an explicit restore;
  - changing the capability map;
  - changing how WinUSB is installed or removed.
- **Never:**
  - bundle, host or commit Roland files;
  - commit the owner's patch data: backups stay in the git-ignored `captures/` folder, and tests use generated data;
  - use Roland's binaries or XML definition file as a source;
  - copy AGPL code;
  - overwrite user patches without confirmation;
  - ask users to disable Secure Boot, Memory Integrity, driver signature enforcement or the kernel trust policy;
  - buy a certificate without a new decision.

## Success Criteria
All met on 2026-12-19 (Task 28; the evidence is in `docs/hardware-findings.md`, "2026-12-19: V1 acceptance").

- [x] Checksum and codec tests pass on all examples from the Roland PDF.
- [x] The emulator answers RQ1 for all 32 user patches and the Temporary Patch, as the PDF describes.
- [x] Backing up 32 patches and then restoring them gives byte-identical data, first on the emulator and then on hardware.
- [x] Turning a knob in the UI sends the correct DT1 message (tested against the emulator).
- [x] On Windows 11 with Secure Boot and Memory Integrity on, the app connects to the SH-201 over USB through WinUSB.
- [x] On Linux (Ubuntu LTS and derivatives such as Zorin OS first), the SH-201 appears without extra drivers and the app connects over USB.
- [x] DIN MIDI through a USB-MIDI interface is covered by automated tests on both platforms. The hardware test is pending until an interface is available.
- [x] `docs/hardware-findings.md` contains the descriptor dump, the driver status and the measurements from the first hardware session.
- [x] CI builds the installers and the AppImage.

## Out of Scope (Deferred)
- Randomizer and arpeggio pattern editor: V2. The system settings moved to V1 on 2026-12-15.
- Exposing the SH-201's USB MIDI to other Windows apps, for example through a Windows MIDI Services virtual device: a V2 idea, still to be verified.
- Audio bridge in the editor on Windows: V3, before ASIO.
  - **Synth → PC:** the SH-201's USB audio (24-bit, 44.1 kHz) plays on the PC's sound card through WASAPI.
  - **PC → synth:** what the PC plays is captured with WASAPI loopback and sent to the SH-201's outputs.
  - **Clock handling:** includes resampling and clock-drift correction. Expect roughly 30–50 ms of latency.
  - **Limits:** it works only while the editor runs, and other apps do not see the SH-201 as a sound card.
  - **Libraries:** likely `cpal` for WASAPI and `rubato` for resampling. WASAPI loopback capture is not yet in a released `cpal` version.
- USB audio on Windows as a user-mode ASIO driver: V3, after the audio bridge. It includes a shared device service, so the editor and a DAW can use the synth at the same time.
- Making the SH-201 appear as a sound card to other Windows apps through a third-party virtual audio cable: an idea for after V3.
- CLAP/VST3 plugin: V4, starting with a spike in two hosts.
- `.she`/`.shl` import: V2 or later, because both the legal position and the formats are unknown.
- Flatpak and a Windows MIDI Services (`winmidi2`) backend: experiments.
- **Not planned:**
  - a Windows kernel audio driver, which would need WHCP certification with HLK test results and an EV certificate;
  - using or patching Roland's driver;
  - a vocoder, because the SH-201 has none;
  - macOS.

## Open Questions
1. **Descriptor dump:** answered in session 1 (`docs/hardware-findings.md`).
2. **Hardware behaviour:** the reply structure of a whole-patch RQ1 is answered: 22 DT1 messages, one per block, about 24 ms apart (session 2). Still open: how DT1 to user slots is committed, and the receive timing for a restore. Both are checked at Checkpoint C.
3. **PDF inconsistencies:** answered in hardware session 2 (`docs/hardware-findings.md`).
   - **Bank Select:** MSB 87, then LSB 0 for USER or LSB 64 for PRESET, then Program Change 0–31 for A-1 to D-8.
   - **Delay feedback:** raw 0–98 is −98…+98 % in steps of 2; the panel sets raw 49–98, which is 0…+98 %.
   - **LFO sync polarity:** 1 = ON. The PDF prints the values in the wrong order.
   - **D Beam Assign order:** as printed, confirmed at three points.
   - **Lower-tone CC numbers:** 102, 104, 106, 110 and 114 confirmed; the others were not tried.

   CC 83, not the manual's CC 88, is the upper filter-envelope decay.
4. **WinUSB installation:** answered in Task 14 and approved by the owner on 2026-12-13. Windows' own WinUSB driver is selected for the SH-201 by a small helper, the same way Device Manager does it by hand. There are no certificates and no INF of our own. Details are in `docs/design/winusb-setup.md`.
5. **Shared access:** answered in hardware session 2. Over WinUSB only one program at a time can open the device, so the shared device service is a V3 prerequisite.
6. **Initialisation:** answered. Linux needed no vendor-specific start-up sequence for MIDI.
7. **USB crate:** answered for V1. The owner chose `nusb` on 2026-12-14, after the Task 15 spike in which `nusb` and `rusb` behaved the same. `nusb` is pure Rust under MIT/Apache, is maintained, and opens in 2–6 ms instead of 20–23 ms. Still open for V3: isochronous transfers, which `nusb` 0.2.9 lacks (its issue #47). The options are `nusb` once it has them, or a small layer over WinUSB's own isochronous functions.
8. **ASIO SDK licence:** GPLv3 for the ASIO component, or Steinberg's proprietary licence.
9. **Frontend:** answered in Task 18. The owner chose Svelte 5 on 2026-12-14.
   - **The test:** the same panel of 100 SVG knobs was built in Svelte 5.61 and in Solid 1.9.21. It was measured as a release build for 5 seconds per scenario. "Update" is the mean time to change the knobs and update the DOM in one frame. The frame budget at 60 Hz is 16.7 ms.

     | Scenario | WebKitGTK 2.52 (WSLg, software rendering) | WebView2 158 (Windows 11, 125 % scaling) |
     |---|---|---|
     | Drag one knob | Svelte 62 fps, update 0.32 ms; Solid 62 fps, 0.16 ms | Svelte 60 fps, 0.16 ms; Solid 60 fps, 0.11 ms |
     | 10 knobs per frame | Svelte 60 fps, 0.45 ms; Solid 60 fps, 0.20 ms | Svelte 60 fps, 0.28 ms; Solid 60 fps, 0.15 ms |
     | All 100 knobs per frame | Svelte 59 fps, 1.61 ms, one 87 ms frame; Solid 60 fps, 1.05 ms | Svelte 60 fps, 1.09 ms; Solid 60 fps, 0.69 ms |

   - **Why Svelte:** both hold 60 fps on both webviews, with less than 2 ms of the frame budget used. Solid's faster updates therefore make no visible difference. Svelte 5 has stable tooling for Vite 8 today. Solid 2.0's Vite plugin is still a pre-release, so Solid would mean starting on 1.9 and migrating later.
   - **Bundle sizes:** Svelte 43 kB (17 kB gzipped), Solid 14 kB (6 kB gzipped). Both are negligible for a desktop app.
   - **Open:** WebKitGTK ran with software rendering in WSLg. The laptop with Zorin OS uses its GPU and is expected to be faster. The benchmark stays in the app (`SH201_BENCH=auto`) to catch regressions once the real panel exists.
10. **Installer signing:** cost and options for signing the user-mode installer against SmartScreen warnings, for an open-source project. Answered on 2026-12-19 in `docs/design/code-signing.md`. The owner's decision: V1 ships unsigned, with `SHA256SUMS` and GitHub build attestations, and after the first release the project applies to SignPath Foundation for free signing.
11. **Panel mirroring:** answered in hardware session 2.
    - **Parameters without a CC number:** with "Transmit Edit Data" on, the panel sends a single-parameter DT1 to the temporary patch, for example for the waveform buttons.
    - **Parameters with a CC number:** these still send only the CC.
    - **Patch selection:** sends Bank Select and Program Change, followed by a DT1 to System Common 0x00–0x02.
    - **Recommendation:** the editor recommends turning it on. The owner keeps it on.
12. **Audio bridge (V3):**
    - the real latency, and the clock-drift correction between the synth's 44.1 kHz clock and the PC's sound card;
    - the library for WASAPI loopback capture: the unreleased `cpal` API, or the `wasapi` crate.
