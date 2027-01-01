# Implementation Plan: SH-201 Editor — V1

Source spec: `spec/SPEC.md` (V1) and `spec/capability-map.md`
Tasks: `tasks/todo.md`

## Overview

V1 delivers a Tauri desktop app for Windows 11 and Linux. It connects to the SH-201 in three ways:
- over USB on Linux, through ALSA;
- over USB on Windows, through WinUSB and `nusb`;
- through DIN MIDI on both platforms.

The app edits all patch parameters live, backs up and restores the 32 user patches, and manages a patch library.

Work starts on two tracks at once:
- **Hardware track:** a short, read-only hardware session that confirms the USB layout before any transport code is written.
- **Core track:** the protocol core and the emulator, built from the Roland PDF, which needs no hardware.

## Architecture decisions

- **Rust workspace.** Crates are added when their task starts, not as empty stubs up front:
  - `sh201-core` has no I/O: SysEx codec, address map, parameter table, patch model, `.syx`;
  - `sh201-emulator`;
  - `midi-transport` holds the `MidiTransport` trait, an in-process loopback and the `midir` backend;
  - `usb-transport` holds the USB-MIDI packet codec and the USB backend (`nusb` over WinUSB).
- **One transport contract.** Every backend delivers complete MIDI messages to the core, with SysEx already reassembled. The loopback backend lets every flow run against the emulator in CI, without hardware or virtual MIDI drivers.
- **USB-MIDI packetization** (4-byte event packets) is built as pure functions in `usb-transport`. It is fully unit-testable on any OS.
- **Parameters are data.** There is one table, transcribed from Roland's PDF by hand. It is checked by self-consistency tests: no overlapping addresses, everything within the block size, valid ranges.
- **Hardware assumptions are marked in code.** Each one gets a `HW-UNVERIFIED:` comment until a hardware session confirms it. `grep HW-UNVERIFIED` lists what is still open.
- **The Tauri backend owns one device session,** a connection state machine. The frontend sends parameter changes and receives updates as events. DT1 messages are coalesced while a knob is being dragged.
- **Original artwork only.** The UI follows the SH-201 panel layout, but it uses no Roland bitmaps or logos.
- **Licence:** `MIT OR Apache-2.0`, added with the first code (Task 4).

## Definition of Done (every task)

- The task's acceptance criteria are met and verified at runtime: by tests, against the emulator, or on hardware when the task says so.
- New behaviour is covered by tests. `cargo fmt --check`, `cargo clippy -- -D warnings` and the tests pass in CI on Windows and Linux.
- Hardware assumptions are marked `HW-UNVERIFIED` until confirmed.
- Nothing from Roland, none of the owner's patch data and no AGPL code is committed.
- The spec and docs are updated whenever behaviour or decisions change. Everything in git is in English.
- The owner reviews anything that changes system state (WinUSB) or user-facing behaviour before it is pushed.

## Task List

### Phase 0: Hardware session 1 (read-only)
- [x] Task 1: Hardware session kit (scripts and checklist)
- [x] Task 2: Hardware session 1, with the owner (laptop part moved to Task 15)
- [x] Task 3: Confirm the USB layout and transport decision

### Checkpoint A
- [x] `docs/hardware-findings.md` reviewed with the owner. The spec is updated, or a delta spec is written if a decision changes.

### Phase 1: Core (no hardware, runs in parallel with Phase 0)
- [x] Task 4: Workspace skeleton and licence
- [x] Task 5: CI on Windows and Linux
- [x] Task 6: SysEx codec
- [x] Task 7: Address map, parameter-table infrastructure and Patch Common
- [x] Task 8: Tone parameters (upper/lower), including EXT IN
- [x] Task 9: Delay, Reverb, Arpeggio Common and the CC map
- [x] Task 10: Patch model and `.syx` import/export
- [x] Task 11: SH-201 emulator

### Checkpoint B
- [x] Core and emulator tests pass in CI on both platforms.

### Phase 2: Transports
- [x] Task 12: `MidiTransport` trait, loopback and `midir` backend (the ALSA tests passed natively in hardware session 2)
- [x] Task 13: USB-MIDI packet codec
- [x] Task 14: WinUSB setup design and security review (approved by the owner on 2026-12-13)
- [x] Task 15: Windows USB spike (hardware session 2, done on 2026-12-14; USB crate: nusb)
- [x] Task 16: `UsbMidiTransport` over nusb
- [x] Task 17: WinUSB setup helper with undo

### Checkpoint C
- [x] Backup and restore pass over the loopback (CI), over ALSA on Linux, and over WinUSB on Windows (hardware). The hardware runs were in hardware session 2, part C (2026-12-14).

### Phase 3: Editor app
- [x] Task 18: Tauri skeleton and frontend prototype (Svelte vs Solid, knob performance)
- [x] Task 19: Connection flow (the link to the setup guide came with Task 27)
- [x] Task 20: Live-editing vertical slice (five knobs end to end; checked on the hardware over ALSA and WinUSB in hardware session 2, parts D and E)
- [x] Task 21: Front panel, tone sections (design approved on 2026-12-15: `docs/design/panel.md`; checked by the owner on Windows with the SH-201)
- [x] Task 22: Front panel, patch and patch settings (keyboard, effects, EXT IN, arpeggio common, controllers)
- [x] Task 22a: System settings (moved from V2 on 2026-12-15)
- [x] Task 22b: Patch bar: name, patch choice and WRITE (added on 2026-12-15)
- [x] Task 23: Backup and restore (checked on the hardware on Windows and on Linux)

### Checkpoint D
- [x] Connect, edit every patch and system parameter live, choose and write a patch, and back up and restore, end to end against the emulator on both platforms. Done on 2026-12-19, in part through the hardware: on Linux the smoke test does it against the emulator (CI), and on Windows the owner did it with the SH-201 itself (Tasks 20–23, with 22a and 22b), which goes further than the emulator (the owner's choice).

### Phase 4: Patch library
- [x] Task 24: Library storage and model
- [x] Task 25: Library UI (listening through the temporary patch stays HW-UNVERIFIED, for Task 28)

### Phase 5: Packaging, docs, acceptance
- [x] Task 26: Packaging in CI (NSIS, AppImage, deb; v0.1.0 was built by a tag, and the AppImage was accepted without a hardware test)
- [x] Task 27: Setup guides and README (More about this on Windows stays HW-UNVERIFIED, for Task 28)
- [x] Task 28: V1 acceptance (accepted by the owner on 2026-12-19 on the strength of the earlier checks; session 3 was not held)

### Checkpoint E: V1 complete
- [x] All spec success criteria are met. The owner approves the first release. Done on 2026-12-19: the owner published v0.1.0.

## V2: Randomizer

Source spec: `spec/SPEC-randomizer.md` (approved on 2026-12-21). Module id `randomizer` in `spec/capability-map.md`. The arpeggio pattern editor (`arp-seq-editor`) has its own spec and plan: see "V2: Arpeggio pattern editor" below.

### Overview

A RANDOM window makes a random patch, varies the current one, or morphs between two patches, with locks per panel section. The result goes to the temporary patch, and Undo and Redo step through the randomizer's results.

### Architecture decisions

- **Pure functions in `sh201-core`** (`random.rs`): the seeded generator (SplitMix64, no new dependency), the 27 sections and their parameters, the usable bounds as one table, and `random_patch`, `vary` and `morph`. Each takes a `Patch` and returns a new one, so every rule is a unit test with a fixed seed.
- **The sections live in Rust,** and the RANDOM window gets them from a command, so the frontend does not define them a second time. A test checks that every parameter of the patch, except the name, belongs to exactly one section. The section titles match the panel's.
- **Starting point:** a step starts from the patch the panel shows, which is the session's mirror of the temporary patch. With Transmit Edit Data on, that includes the changes made on the synth.
- **Writing a step:** a new session command writes only the blocks that differ from the mirror, at the store's pace (40 ms), then reads the temporary patch back, as Listen does.
  - **The read-back** keeps the panel truthful. It also answers the hardware question: a mismatch means the SH-201 did not take the blocks, and the editor says so.
  - **The patch stays marked EDITED** after a step, unlike after Listen.
- **The morph slider** sends only the parameters that changed since its last position, through V1's paced write queue (`Session::set`). When the slider is let go, the editor records the step and reads the patch back.
- **History:** a list of (before, after) patches in the backend's connection state, at most 50 entries. Choosing another patch, WRITE, a restore, Listen and disconnecting clear it.
- **Fallback (Open Question 1):** if blocks to the temporary patch fail on the hardware, a step is written as single-parameter DT1s through the write queue instead. That is one function to swap, and it is tried only if the hardware check fails.

### Task list (details in `tasks/todo.md`)

#### Phase 6: Randomizer
- [x] Task 29: Core: the generator, the sections and a random patch
- [x] Task 30: Backend: a random patch to the temporary patch, with Undo and Redo
- [x] Task 31: The RANDOM window: a random patch, the locks, Undo and Redo

#### Checkpoint F1
- [x] A random patch with locks, Undo and Redo works end to end against the emulator. The owner tries it.

- [x] Task 32: Variation with an amount
- [x] Task 33: Core: the morph
- [x] Task 34: Morph in the window, with its sources and a live slider

#### Checkpoint F2
- [x] All four ways work against the emulator, and CI is green.

- [x] Task 35: The owner's check on the SH-201, and tuning the bounds

#### Checkpoint F: Randomizer complete
- [x] Every success criterion of `spec/SPEC-randomizer.md` is met, and the owner approves the release. Done on 2026-12-21; the release waits until V2 is complete (the owner's choice).

### Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| The SH-201 does not take blocks written to the temporary patch | High | The read-back shows it at once. Fallback: single-parameter DT1s, which were verified (about 3 s per random patch) |
| Random patches sound bad or silent | Medium | The usable bounds, in one table; the owner tries them and asks for changes (Task 35) |
| The sections in Rust drift from the panel's layout | Low | One definition in Rust, which the window gets from a command; a test checks that every parameter belongs to exactly one section |
| A step takes long: about 0.25 s to write, 0.5 s to read back | Low | Fine for a button press. The morph slider writes only changed parameters, and reads back only when let go |

## V2: Arpeggio pattern editor

Source spec: `spec/SPEC-arp-seq-editor.md` (approved on 2026-12-21). Module id `arp-seq-editor` in `spec/capability-map.md`. V2 is released once this is done (the owner's choice at Checkpoint F).

### Overview

The PATTERN button in the panel's Arpeggio section opens a window with the patch's pattern: 32 steps for up to 16 pitches, shown as a piano roll. Cells are edited live, cell by cell; Clear, shift, four starting patterns and a random pattern change many cells at once. Each edit is one step in a history of its own.

### Architecture decisions

- **The patterns become ordinary parameters.** `params::table` returns the 33 parameters of `params/pattern.rs` for every pattern block. The backend's `Block` gets `Pattern(PatternNote)`, named `pattern1` to `pattern16` for the frontend. So the existing paths carry them without new code: the mirror and `loaded`, `stepped` and `changed`, the write queue (`Session::set`), and `differences`. The panel ignores blocks it does not show.
- **The meanings live in one place in Rust:** `Cell` in `params/pattern.rs` (0 Rest, 1–127 On, 128 Tie; Original Note 128 OFF). The frontend's `pattern.ts` has the same three numbers as named constants, and a test in each language checks the same examples, so a change after the hardware check is made in both at once.
- **Pure grid functions in `sh201-core`** (`pattern.rs`): a `Grid` of the 16 rows and End Step, read from and written into a `Patch`; clear, shift, the starting patterns, the random pattern, and the rules for Ties and for an Original Note's room between its neighbours.
- **A cell edit** goes through `Session::set`, as a knob does. The command `pattern_set` takes a gesture number: sets with the same number, a drag from press to release, make one step for Undo.
- **A tool, Undo and Redo** go through the randomizer's `Session::step`, which writes only the changed blocks and reads the patch back. The change takes the current mirror and replaces only the patterns and End Step, so knobs turned meanwhile stay.
- **The pattern history** is a second `History` in `PatchBoard`, of (before, after) grids, at most 50. It is cleared where the randomizer's is.
- **The two histories keep apart.** The randomizer's Undo and Redo keep the current patterns, as its steps never change them; the pattern history's steps change only the patterns and End Step.

### Task list (details in `tasks/todo.md`)

#### Phase 7: Arpeggio pattern editor
- [x] Task 36: Core: the pattern parameters and what a step means
- [x] Task 37: Core: the grid and its tools
- [x] Task 38: Backend: the patterns as parameters, the pattern history and its commands
- [x] Task 39: The PATTERN window: the grid, editing cells, and the keyboard

#### Checkpoint G1
- [x] Cells can be edited with the mouse and the keyboard against the emulator. The owner tries it. Done on 2026-12-21.

- [x] Task 40: The window's tools: Clear, shift, starting patterns, random pattern, Undo and Redo
- [x] Task 40b: A piano keyboard instead of the Original Note lists (the owner's request)
- [x] Task 40c: Random pitches from a scale (the owner's request)

#### Checkpoint G2
- [x] Everything works against the emulator, and CI is green. The owner tries it. Done on 2026-12-29.

- [x] Task 41: The owner's check on the SH-201

#### Checkpoint G: V2 complete
- [x] Every success criterion of `spec/SPEC-arp-seq-editor.md` is met, CI is green, and the owner decides on the V2 release. Done on 2026-12-29: v0.2.0 is published.

### Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| The SH-201 does not take single DT1s inside a pattern block | Medium | Seen at once in the hardware check. Fallback: a cell change writes its whole block through `Session::step` (spec, Open Question 2) |
| 128 is not Tie, or the rows need no order | Medium | The meanings sit in `Cell` and two constants in `pattern.ts`; after asking the owner, they change there |
| 528 more values in every `loaded` and `stepped` update slow the panel | Low | Measure in Task 38. If it shows, the panel skips the pattern blocks and the window asks for the grid itself |
| Pattern edits and random steps undo each other's changes | Low | The two histories touch separate parts of the patch (decision above), with a test each way |

## V3: USB audio on Windows

Source specs: `spec/SPEC-audio-bridge.md` and `spec/SPEC-daw-driver.md` (both approved on 2026-12-29). Background: `docs/asio-research.md`. All of it is released together as 0.3.0.

### Overview

The editor carries the SH-201's sound to the PC and back, and records it. A DAW gets the synth through a driver of its own, and MIDI through a loopback. A trial on the owner's synth comes first, because everything rests on it.

### Architecture decisions

- **One crate for the sound over USB,** `crates/usb-audio`, which knows nothing of the editor. The trial, the editor and the driver use the same code.
- **One transfer per packet, in both directions.** For sending it is the only way to vary the packet's length over WinUSB; for receiving it gives the lowest latency (`docs/asio-research.md`).
- **The trial opens the SH-201 itself,** through a thin layer over WinUSB, and also reads MIDI through it. So it also tries out the first of the three ways to share the connection. V1's transport stays untouched until the owner chooses at Checkpoint H1.
- **Unsafe code** only in `crates/usb-audio/src/sys/`, and later in a `sys` module of `crates/daw-driver`, under the rules of `crates/win-pnp`.
- **The sound's threads** take no locks and no memory while they run. They share samples through ring buffers, and counters through atomics.
- **Everything but the last step to Windows is testable without it:** the USB device, the sound devices and the DAW each sit behind a trait or a test host.

### Dependencies

| Crate | For | Decision |
|---|---|---|
| `windows-sys` | WinUSB and the thread's priority, in `usb-audio` | Already in the build; approved by the owner on 2026-12-29 |
| `wasapi` or `cpal` | The PC's sound devices | Asked before Task 47 |
| `rubato`, or our own | Converting sample rates | Asked before Task 46, with a measurement of both |

### Task list (details in `tasks/todo.md`)

#### Phase 8: The trial
- [x] Task 42: The trial program: the sound over WinUSB
- [x] Task 43: The trial on the SH-201, with the owner

#### Checkpoint H1
- [x] The four questions of the spec are answered. The owner decides how MIDI and audio share the connection, and whether both directions go on.

#### Phase 9: The audio bridge
- [x] Task 44: One connection for MIDI and audio
- [x] Task 45: The streams, and sound from the emulator
- [x] Task 46: The converter that follows two clocks
- [x] Task 47: The PC's sound devices, and synth to PC
- [x] Task 48: Recording to WAV
- [x] Task 49: Mock-ups of the AUDIO section
- [x] Task 50: The AUDIO section: TO PC and REC

#### Checkpoint H2
- [x] The synth plays through the PC and is recorded, on the owner's synth. The owner tried it on 2027-01-01.

- [x] Task 51: PC to synth, and the rules against feedback
- [x] Task 52: The owner's check of the audio bridge, and its guide

#### Checkpoint H: Audio bridge complete
- [x] Every success criterion of `spec/SPEC-audio-bridge.md` is met.

#### Phase 10: MIDI for the DAW
- [ ] Task 53: What passes, and Windows' own loopback
- [ ] Task 54: MIDI for the DAW in the editor

#### Phase 11: The DAW driver
- [ ] Task 55: The driver loads: the interface with the DAW, and a test host
- [ ] Task 56: The driver plays and records
- [ ] Task 57: The synth passes between the editor and the DAW
- [ ] Task 58: MIDI and the settings window in the driver
- [ ] Task 59: The driver in the installer
- [ ] Task 60: The owner's check with two programs, and the guide

#### Checkpoint I: V3 complete
- [ ] Every success criterion of both specs is met, CI is green, and the owner decides on the release of 0.3.0.

### Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Sending packets of 264 and 270 bytes does not work on the SH-201 | High | The trial comes first. It works on two similar devices. If it fails, synth to PC and recording go on, and the owner decides about the rest |
| Changing V1's connection breaks MIDI, backup or restore | High | Only after Checkpoint H1, in a task of its own, with V1's tests and a backup and restore on the synth |
| Dropouts while the PC is busy | High | A deep queue for receiving, a margin for sending that the trial measures, a thread with Windows' "Pro Audio" priority, and counters that show every dropout |
| An error in the driver takes the DAW down | High | Errors are caught inside the DLL; the test host loads, starts and stops it a hundred times in CI |
| 0.3.0 grows large | Medium | Each phase ends in something that works on its own, so the owner can still decide to release earlier |
| The synth's sound goes back to the synth | Medium | The rules of the spec, tested as pairs of devices; the volume down before the first try |

## Hardware sessions

The owner's time with the synth is limited, so the work needing hardware is batched into three sessions. Everything else runs against the emulator.

| Session | Task | Purpose | Platforms |
|---|---|---|---|
| 1 (done 2026-12-13) | 2 | Read-only discovery: descriptors, driver binding, identity, backup capture, panel-change capture | Windows 11, WSL 2 (a separate Ubuntu 26.04 distro + usbipd-win). The laptop part moved to session 2 |
| 2 (done 2026-12-14) | 15, 16, 17 | USB-MIDI over WinUSB on Windows, and the `midir` backend over ALSA on Linux. Also the native Linux discovery and audio test moved from session 1, plus the CC 83 and Transmit Edit Data checks. Part C: the setup helper with its undo, and the backup and restore of Checkpoint C over WinUSB and over ALSA | Windows 11, laptop with Zorin OS |
| 3 | 28 | Full V1 acceptance run | Windows 11 (Secure Boot and Memory Integrity on), laptop with Zorin OS |

The owner's Debian WSL distro is never used. All WSL 2 distros share one kernel and one virtual machine, so the sessions never run `wsl --shutdown`: it would also stop the owner's Debian project.

## Parallelization

- Phase 0 (needs the owner) and Phase 1 (no hardware) run in parallel.
- Task 13 (USB-MIDI codec) and Task 18 (frontend prototype) only depend on Task 4 and can run alongside the core tasks.
- Tasks 21 and 22 are independent of each other once Task 20 is done.

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Session 1 contradicts the kernel-history assumptions, for example the MIDI interface is not standard | High | Task 3 re-plans the transport before any transport code exists. A libusb path can also serve Linux |
| WinUSB installation is awkward or raises security concerns | High | Design and review done (Task 14, `docs/design/winusb-setup.md`). Fallback: Microsoft's documented Device Manager route |
| USB bulk/SysEx timing quirks on Windows | Medium | The spike (Task 15) found them: a lost packet after an alternate-setting change, and a 64-event device buffer. Task 16 handles them; configurable timing and emulator tests with simulated delays remain |
| Hardware is rarely available | Medium | Emulator first, three batched sessions, scripts that keep sessions short |
| Inconsistencies in the Roland PDF lead to wrong values | Medium | `HW-UNVERIFIED` markers, with checks scheduled in the sessions |
| Knob performance in WebKitGTK | Medium | Prototype measurement (Task 18) before committing to a framework |
| No DIN interface available for testing | Low | The DIN path is covered by tests. A hardware test is pending until an interface is available |
| The unsigned installer triggers SmartScreen | Low/Medium | Explained in the setup guide. The releases stay unsigned, with checksums and build attestations (the owner's choice; `docs/design/code-signing.md`) |

## Open Questions

- Code signing for the user-mode installer: decided on 2026-12-19 (`docs/design/code-signing.md`). The releases stay unsigned, with checksums and build attestations. SignPath Foundation stays the first option if users ask for signing.
- Frontend framework: decided in Task 18.
- USB crate: decided in Task 15. The owner chose `nusb` on 2026-12-14. For V3 a WinUSB layer of our own takes its place (the owner's choice, 2026-12-31).
- WinUSB installation method: decided in Task 14 and approved by the owner on 2026-12-13. Windows' own WinUSB driver is selected by a small helper (`docs/design/winusb-setup.md`).
