# Spec: SH-201 Editor — V1

Sources: `reports/SH-201 editor and driver research.md` and `research_notes/`.
Capability map: `spec/capability-map.md`.

## Objective
An open-source, cross-platform editor (Windows 11 + Linux) for the Roland SH-201 that replaces Roland's outdated editor and driver.
Users: SH-201 owners, starting with the project owner. Success: you can connect the synth, control it live, fully back it up and restore it, and manage patches, on both platforms.

**Driver:** there will be no custom driver. The deliverable is a detection and documentation path: if the SH-201 is class-compliant USB-MIDI there is nothing to install (a udev rule on Linux if needed). If it is vendor-specific, the fallback is the DIN MIDI ports with a USB-MIDI interface, and a WinUSB/libusb transport is reconsidered only after the hardware session.

## Language and Git Conventions
All git-facing material is written in English: code, comments, docs, specs, commit messages, issues and pull requests. Conversation with the project owner may be in Dutch.

## Assumptions
1. Roland protocol: manufacturer 0x41, model ID `00 00 16`, RQ1 `11` and DT1 `12`, device ID 0x10, per `SH-201_MI.pdf` v1.00. (To be verified on hardware.)
2. MIDI runs through the Rust backend (`midir` 0.11.x), not Web MIDI, because WebKitGTK probably lacks it.
3. Everything is written clean-room from the Roland PDF. No code from KnobKraft Orm (AGPL), the Python script (unlicensed) or Roland binaries.
4. The Roland driver, installer, editor and the community-modified `.inf` are never bundled or hosted.
5. Licence: MIT or Apache-2.0 (final choice before the first public release).
6. Hardware is not always available: tests run against an emulator, verification happens in separate hardware sessions.

## Tech Stack
- Rust (stable), Tauri 2.13.x, `midir` 0.11.x. Own SysEx codec (no `midly`).
- Frontend: TypeScript + Svelte or Solid, SVG knobs (final choice after prototype, see Open Questions).
- Tests: `cargo test`, Vitest, WebdriverIO (`tauri-driver`, alpha) for smoke tests.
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
src-tauri/                Tauri backend (commands)
src/                      frontend (panel UI)
tools/                    hardware discovery scripts
docs/                     hardware findings, driver guide, protocol notes
spec/ tasks/ research_notes/ reports/
```

## Code Style
Rust: standard `rustfmt`, no `unwrap()` in library code. Parameters live in one data table, not scattered constants:
```rust
Param { name: "Cutoff", addr: [0x10, 0x00, 0x20, 0x07], len: 1, range: 0..=127, cc: Some(74) }
```

## Testing Strategy
- Unit: checksum, address/length arithmetic, parser round trips with fixtures from the Roland PDF.
- Integration: editor backend against `sh201-emulator` over a virtual MIDI port (loopMIDI on Windows, ALSA virtual on Linux).
- Hardware sessions: `tools/hw-discovery` plus a manual checklist. Results go into `docs/hardware-findings.md` and become fixtures.
- Frontend: Vitest for components, WebdriverIO for one smoke path.

## V1 Scope (capabilities)
1. **Connection:** port selection, identity request, connection status, clear errors for "no port found" that point to the driver guide.
2. **Live knobs:** edit all patch parameters (two Tones, Common, Delay, Reverb) via DT1; panel changes are mirrored when the hardware reports them.
3. **Backup/restore:** fetch all 32 user patches (one RQ1 per patch) and restore them as `.syx`, with progress and checksum verification.
4. **Patch library:** save, rename (12 characters), tag, import/export (`.syx`, own JSON), send to a user slot.
5. **UI:** layout modelled on the SH-201 front panel.
6. **Distribution:** NSIS installer and AppImage/deb. Driver documentation and udev rule.

## Boundaries
- Always: run tests before commit; parameters only via the table; SysEx timing configurable; every hardware assumption marked until verified.
- Ask first: new dependencies, changing the licence, writing to user slots outside an explicit restore, changes to the capability map.
- Never: bundle or host Roland binaries or the modified `.inf`; copy AGPL code; overwrite user patches without confirmation; buy a kernel driver or signing certificate without a new decision.

## Success Criteria
- [ ] Checksum and codec tests pass on all examples from the Roland PDF.
- [ ] The emulator answers RQ1 for all 32 user patches and the Temporary Patch per the PDF.
- [ ] Backup of 32 patches followed by restore gives byte-identical data (emulator first, then hardware).
- [ ] Turning a knob in the UI sends the correct DT1 message (tested against the emulator).
- [ ] The app starts, lists MIDI ports and connects on Windows 11 and on a Linux distro (Ubuntu LTS first).
- [ ] `docs/hardware-findings.md` contains USB descriptors, driver status and measurements from the first hardware session.
- [ ] CI builds the installers/AppImage.

## Out of Scope (Deferred)
- Randomizer, arpeggio/sequencer editor, system parameters, vocoder: V2 (vocoder only if hardware analysis shows reachable parameters).
- `.she`/`.shl` import: V2 or later, legally and technically unknown.
- CLAP/VST3 plugin: V3, starting with a spike in two hosts.
- Flatpak, Windows MIDI Services (`winmidi2`): experiments.
- Custom kernel/UMDF driver, code-signing certificate: only after a new decision.
- macOS: not planned.

## Open Questions
1. SH-201 USB descriptors and class compliance (hw-discovery, blocks the transport decision).
2. Reply structure of whole-patch RQ1, commit behaviour of DT1 to user slots, receive timing (hardware).
3. Inconsistencies in the PDF: Bank Select, CC#88, delay feedback range, LFO sync polarity.
4. Whether vocoder parameters exist in SysEx or CC.
5. Frontend framework and knob performance in WebKitGTK (prototype).
6. Windows code signing: cost and feasibility for an individual developer.
7. Read the full Roland licence text: what may be quoted or linked.
