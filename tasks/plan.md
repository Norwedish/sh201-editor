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
- USB crate: decided in Task 15. The owner chose `nusb` on 2026-12-14. Isochronous transfers for V3 are still open.
- WinUSB installation method: decided in Task 14 and approved by the owner on 2026-12-13. Windows' own WinUSB driver is selected by a small helper (`docs/design/winusb-setup.md`).
