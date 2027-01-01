# Tasks: SH-201 Editor — V1

Plan: `tasks/plan.md`. Spec: `spec/SPEC.md`. Every task also has to clear the Definition of Done in the plan.

Sizes: XS = 1 file, S = 1–2 files, M = 3–5 files.

---

## Phase 0: Hardware session 1 (read-only)

### Task 1: Hardware session kit
**Description:** Scripts and a checklist that make the first hardware session short and strictly read-only.

**Acceptance criteria:**
- [x] `tools/hw-discovery.ps1` (Windows) reports the following for `VID_0582&PID_00AD`: presence, status, problem code, bound driver and any MIDI/audio endpoints. It saves its output to `captures/`.
- [x] `tools/hw-discovery.sh` (WSL and Linux) runs the following and saves the output to `captures/`:
  - `lsusb -v`, the relevant `dmesg` lines, `/proc/asound/cards`, `aplay -l`, `arecord -l` and `amidi -l`;
  - an identity request;
  - optionally, a backup capture of the 32 user patches (RQ1 only);
  - optionally, a 30-second capture of incoming MIDI while the owner turns panel knobs.
- [x] The scripts send nothing but the identity request and RQ1 messages: no DT1 and no program changes. A check in the script enforces this.
- [x] `docs/hardware-session-1.md` covers:
  - what to gather;
  - how to add a separate Ubuntu 26.04 distro to WSL. The owner's Debian distro is left untouched, and `wsl --shutdown` is never used, because all distros share one kernel;
  - installing usbipd-win (admin), plus how to remove it;
  - the steps per platform, what to send back, and how to undo everything.

**Verification:**
- [x] Both scripts run on a machine without the synth and report "device not found" cleanly (Windows: pwsh; WSL: the new Ubuntu 26.04 distro, never the owner's Debian distro).
- [x] The RQ1 checksums produced by the script match the community request file noted in the research.
- [x] `shellcheck tools/hw-discovery.sh` is clean, if shellcheck is available.

**Dependencies:** None
**Files:** `tools/hw-discovery.ps1`, `tools/hw-discovery.sh`, `docs/hardware-session-1.md`
**Scope:** M

### Task 2: Hardware session 1 (with the owner)
**Description:** The owner connects the SH-201, first to Windows 11 (without Roland's driver), then to WSL 2 (the Ubuntu 26.04 distro) through usbipd-win, then to the laptop running Zorin OS. The kit from Task 1 runs on each.

**Acceptance criteria:**
- [x] Raw outputs are stored in `captures/`, which git ignores. The owner's patch data never leaves that folder.
- [x] `docs/hardware-findings.md` records the following. The laptop part (Zorin OS) moved to Task 15 because the laptop was unavailable on 2026-12-13.
  - the interfaces, classes, endpoints, transfer types, audio formats and sample rates;
  - whether the `06 24 F1 02` MIDI descriptor is present;
  - the Windows status without a driver;
  - the Linux binding result for MIDI and for audio, both in WSL and on the laptop (Zorin OS);
  - the identity reply (device ID, firmware revision);
  - if MIDI works: the backup capture statistics (DT1 messages per patch, sizes, checksums, gaps);
  - what the synth sends when panel knobs are turned (CC, DT1 or nothing).

**Verification:**
- [x] The owner confirms the findings document matches what they saw.

**Dependencies:** Task 1
**Files:** `docs/hardware-findings.md`
**Scope:** S (plus the owner's time)

### Task 3: Confirm the USB layout and transport decision (`usb-analysis`)
**Description:** Fold the findings into the spec.

**Acceptance criteria:**
- [x] Spec assumption 2 and the driver/USB decisions are confirmed or revised. If a decision changes, a delta spec is written. (All decisions were confirmed, so no delta spec was needed.)
- [x] Open questions 1 and 6 are closed or re-scoped.
- [x] The answered PDF ambiguities are recorded.

**Verification:**
- [x] The owner reviews the spec diff.

**Dependencies:** Task 2
**Files:** `spec/SPEC.md`, possibly `spec/SPEC-<change>.md`
**Scope:** XS

### Checkpoint A
- [x] The findings are reviewed with the owner, and the spec reflects them.

---

## Phase 1: Core (no hardware)

### Task 4: Workspace skeleton and licence
**Description:** Create the Cargo workspace with the `sh201-core` crate only, plus the licence files and repository hygiene.

**Acceptance criteria:**
- [x] The workspace builds, and `sh201-core` has one passing smoke test.
- [x] `LICENSE-MIT` and `LICENSE-APACHE` are added, and `license = "MIT OR Apache-2.0"` is set in the manifests.
- [x] `.gitattributes` normalises line endings to LF.
- [x] The README's Legal section names the licence.

**Verification:**
- [x] `cargo test --workspace`, `cargo fmt --check` and `cargo clippy --workspace -- -D warnings` pass locally.

**Dependencies:** None
**Files:** `Cargo.toml`, `crates/sh201-core/Cargo.toml`, `crates/sh201-core/src/lib.rs`, `LICENSE-MIT`, `LICENSE-APACHE`, `.gitattributes`, `README.md` (trivial files)
**Scope:** S

### Task 5: CI on Windows and Linux
**Description:** A GitHub Actions workflow that runs fmt, clippy and the tests on `windows-latest` and `ubuntu-latest`.

**Acceptance criteria:**
- [x] The workflow runs on pushes and pull requests and is green on both platforms.

**Verification:**
- [x] The first run on GitHub passes, and a deliberate formatting error fails it. Checked by inspecting the run: the Format step failed on both platforms on a temporary branch, started through `workflow_dispatch`.

**Dependencies:** Task 4
**Files:** `.github/workflows/ci.yml`
**Scope:** XS

### Task 6: SysEx codec
**Description:** The 7-bit address type and arithmetic, the Roland checksum, building and parsing RQ1 and DT1, and the identity request and reply.

**Acceptance criteria:**
- [x] Every SysEx example in the Roland PDF round-trips, as transcribed in the research notes.
- [x] Messages with a bad checksum, the wrong model ID or a truncated length are rejected with typed errors.
- [x] Address arithmetic carries correctly across 7-bit byte boundaries.

**Verification:**
- [x] `cargo test -p sh201-core`: 26 tests pass.
- [x] A local check, not committed and with no owner data in the repository, parsed all 704 DT1 messages from the session 1 backup without errors.

**Dependencies:** Task 4
**Files:** `crates/sh201-core/src/sysex.rs`, `crates/sh201-core/src/address.rs`, tests
**Scope:** S

### Task 7: Address map, parameter-table infrastructure and Patch Common
**Description:** Constants for the address map (system, temporary patch, 32 user patches, block sizes), the `Param` table type, and the Patch Common parameters, including the 12-character patch name.

**Acceptance criteria:**
- [x] The table is self-consistent: no overlapping addresses, everything inside its block, valid ranges.
- [x] Patch names accept only printable ASCII, padded to 12 characters.
- [x] The PDF inconsistencies are marked `HW-UNVERIFIED`.

**Verification:**
- [x] `cargo test -p sh201-core`

**Dependencies:** Task 6
**Files:** `crates/sh201-core/src/map.rs`, `crates/sh201-core/src/params/mod.rs`, `crates/sh201-core/src/params/common.rs`
**Scope:** M

### Task 8: Tone parameters (upper/lower), including EXT IN
**Description:** One tone layout, used at the two tone offsets.

**Acceptance criteria:**
- [x] Every tone parameter in the PDF appears exactly once, checked by a count test.
- [x] Upper and lower resolve to the correct absolute addresses.

**Verification:**
- [x] `cargo test -p sh201-core`

**Dependencies:** Task 7
**Files:** `crates/sh201-core/src/params/tone.rs`
**Scope:** S

### Task 9: Delay, Reverb, Arpeggio Common and the CC map
**Description:** The remaining patch blocks, excluding arpeggio pattern data, which is V2. Also the CC-to-parameter map from the Owner's Manual.

**Acceptance criteria:**
- [x] Count tests pass for each block.
- [x] The CC map has no duplicates other than the documented CC#88 issue, which is marked `HW-UNVERIFIED`. The upper filter envelope decay is mapped to CC 83, as session 1 indicated, so there are no duplicates.

**Verification:**
- [x] `cargo test -p sh201-core`

**Dependencies:** Task 7
**Files:** `crates/sh201-core/src/params/effects.rs`, `crates/sh201-core/src/params/arp.rs`, `crates/sh201-core/src/cc.rs`
**Scope:** M

### Task 10: Patch model and `.syx` import/export
**Description:** Decode and encode a full patch block, read and write `.syx` files, and handle the 32-patch backup format (a sequence of DT1 messages).

**Acceptance criteria:**
- [x] A patch survives decode → encode byte for byte.
- [x] `.syx` round-trips.
- [x] The parser skips foreign messages and reports checksum errors per message.

**Verification:**
- [x] `cargo test -p sh201-core`, with fixtures generated by code, never from the owner's data.
- [x] Local check, not committed: the session 1 backup goes through read → 32 patches → write and comes out byte-identical, with no out-of-range values.

**Dependencies:** Tasks 8, 9
**Files:** `crates/sh201-core/src/patch.rs`, `crates/sh201-core/src/syx.rs`, tests
**Scope:** M

### Task 11: SH-201 emulator
**Description:** A new `sh201-emulator` crate. It holds a memory map (system, temporary patch, 32 user patches) and handles:
- the identity reply;
- RQ1 requests, answered with one DT1 per block and configurable delays. No SH-201 block is larger than 256 bytes, so the packet split of the MIDI Implementation never applies;
- DT1 writes;
- a simulated receive limit.

**Acceptance criteria:**
- [x] RQ1 for all 32 user patches and the temporary patch returns correct data and checksums.
- [x] A DT1 write followed by an RQ1 read returns the written data.
- [x] The identity reply has the documented layout.

**Verification:**
- [x] `cargo test -p sh201-emulator`
- [x] Local check, not committed: with each of the 32 patches from the session 1 backup loaded, the emulator's RQ1 replies are byte-identical to what the hardware sent.

**Dependencies:** Task 7 (address map). Runs alongside Tasks 8–10.
**Files:** `crates/sh201-emulator/Cargo.toml`, `crates/sh201-emulator/src/lib.rs`, tests
**Scope:** M

### Checkpoint B
- [x] Core and emulator are green in CI on Windows and Linux.

---

## Phase 2: Transports

### Task 12: `MidiTransport` trait, loopback and `midir` backend
**Description:** A new `midi-transport` crate.
- **Trait:** list ports, open, send, a stream of incoming complete messages, close.
- **Loopback:** an in-process backend wired to the emulator.
- **`midir` backend:** ALSA on Linux, WinMM for DIN interfaces on Windows.

**Acceptance criteria:**
- [x] A full 32-patch backup and restore over the loopback is byte-identical.
- [x] The `midir` backend lists ports and survives a device disappearing mid-session. In hardware session 2 on the laptop, the virtual-device tests passed, and pulling the SH-201's cable was reported as Disconnected without a crash. The WinMM side compiles in CI.

**Verification:**
- [x] `cargo test -p midi-transport` (loopback) in CI.
- [x] Manual: `cargo test -p midi-transport -- --ignored` passed on native Linux (Zorin OS 18.2, kernel 7.0) on 2026-12-14. WSL cannot run it, because its kernel is built without the ALSA sequencer, and neither can GitHub's runners, whose kernel (7.0 azure) has no sound modules.

**Dependencies:** Task 11
**Files:** `crates/midi-transport/Cargo.toml`, `crates/midi-transport/src/lib.rs`, `crates/midi-transport/src/loopback.rs`, `crates/midi-transport/src/midir_backend.rs`, tests
**Scope:** M

### Task 13: USB-MIDI packet codec
**Description:** A new `usb-transport` crate with pure functions. They pack complete MIDI messages into USB-MIDI 1.0 event packets (cable 0), and turn received packets back into complete messages by reading their bytes as a MIDI stream, as Linux does. This covers SysEx start, continue and end as well as channel and system messages.

**Acceptance criteria:**
- [x] Every Code Index Number case in the USB-MIDI 1.0 specification is covered by tests.
- [x] A 2.7 KB SysEx message round-trips.

**Verification:**
- [x] `cargo test -p usb-transport`

**Dependencies:** Task 4
**Files:** `crates/usb-transport/Cargo.toml`, `crates/usb-transport/src/lib.rs`, `crates/usb-transport/src/packet.rs`
**Scope:** S

### Task 14: WinUSB setup design and security review
**Description:** Decide how the app binds Microsoft's WinUSB driver to the SH-201, and how that is undone. The candidates are a locally signed INF in the libwdi style, a documented Zadig procedure, or another option. Review the trust implications: for example, adding a local certificate and what happens to its private key.

**Acceptance criteria:**
- [x] `docs/design/winusb-setup.md` covers the options, the chosen approach, the undo path, the security analysis and the UX.
- [x] The owner approves it, which the spec requires before implementation.

**Verification:**
- [x] The owner's sign-off is recorded in the document (2026-12-13).

**Dependencies:** Task 3
**Files:** `docs/design/winusb-setup.md`
**Scope:** S

### Task 15: Windows USB spike (hardware session 2)
**Description:** Compare `rusb` and `nusb` for bulk transfers to the SH-201 under WinUSB on Windows 11, with Secure Boot and Memory Integrity on. MIDI is interface 2: bulk OUT `0x03`, and IN `0x84`, which is bulk in alt 0 and interrupt in alt 1. On Windows, following the approved design (`docs/design/winusb-setup.md`):
- bind WinUSB by hand through Device Manager, together with the owner;
- check that the crates open the device without a device interface GUID;
- check whether a second program can open the device at the same time (spec open question 5);
- record which Code Index Numbers the SH-201 sends;
- undo the binding by hand, after which the device is back at problem code 28.

In the same session, on the laptop (Zorin OS):
- run the `midir` backend's ALSA tests, moved here from Task 12: `cargo test -p midi-transport -- --ignored`;
- check the `midir` backend against the real synth;
- run the session 1 laptop part that was moved here: `sudo bash tools/hw-discovery.sh --audio-test`, for native driver binding plus audio playback and recording;
- confirm CC 83 by moving only the filter-envelope decay slider (done on Windows in part A);
- check what "Transmit Edit Data" reports for the waveform buttons (done on Windows in part A).

**Acceptance criteria:**
- [x] An identity request and a single-patch RQ1 succeed over USB on Windows. In part A, on 2026-12-14, all 32 user patches were read.
- [x] The crate choice is recorded in the spec: `nusb`, chosen by the owner.
- [x] The Linux ALSA backup works. In part B, all 32 patches were read through midir, byte-identical to the amidi backup.

**Verification:**
- [x] Session notes are added to `docs/hardware-findings.md`, for parts A and B.

**Dependencies:** Tasks 3, 13 and 14, with the binding done by the approved method.
**Files:** `crates/usb-transport/examples/spike.rs`, `crates/midi-transport/examples/midi_check.rs`, `docs/hardware-session-2.md` (the session kit, ready), `docs/hardware-findings.md`, `spec/SPEC.md`
**Scope:** M

### Task 16: `UsbMidiTransport` over nusb
**Description:** A `MidiTransport` implementation built on the codec from Task 13 and `nusb`, the crate chosen in Task 15. It handles hot-plug and reconnect, and maps errors to user-facing messages. Requirements from hardware session 2 (`docs/hardware-findings.md`):
- **Alternate setting:** stay on alt 0 (bulk IN) and never change it. A change loses the next IN packet.
- **Connect:** read and discard what the synth queued (up to 64 events). The identity request, sent again if the reply is incomplete, belongs to the device session of Task 19.
- **Open:** keep the device open for the whole session, since no other program can open it then. Report "in use by another program" clearly.
- **Incoming events:** expect one event per USB packet, and interleaved channel messages between SysEx replies.

**Acceptance criteria:**
- [x] Unit tests pass against a mock USB layer:
  - 10 transport tests;
  - an emulator behind a pipe that answers one event per transfer, with which a 32-patch backup and restore stays byte-identical, also while notes and Clock arrive in between.
- [x] On hardware (Windows), a full backup and restore is byte-identical: `usb_check backup --compare <backup folder>`, then `usb_check restore --from <backup folder>` with the owner's approval, then the backup again. 32 of 32 identical (hardware session 2, part C).

**Verification:**
- [x] `cargo test -p usb-transport` in CI.
- [x] Manual hardware check at Checkpoint C (`docs/hardware-findings.md`, session 2, part C).

**Dependencies:** Tasks 12 and 15
**Files:** `crates/usb-transport/src/transport.rs`, `crates/usb-transport/src/nusb_pipe.rs`, `crates/usb-transport/src/lib.rs`, `crates/usb-transport/tests/backup_restore.rs`, `crates/usb-transport/examples/usb_check.rs`
**Scope:** M

### Task 17: WinUSB setup helper with undo
**Description:** Implement the design approved in Task 14 (`docs/design/winusb-setup.md`): a small console helper, `sh201-usb-setup.exe`, that selects Windows' own WinUSB driver for SH-201 device nodes without a driver, and removes that binding again with `--undo`. The editor starts it through a UAC prompt.

**Acceptance criteria:**
- [x] On the dev machine: install → the device works → undo → the device is back to having no driver. The install went through the editor's button and a UAC prompt; the device then passed an identity check and a 32-patch backup and restore; after the undo it was back at code 28.
- [x] It never asks the user to lower any security setting. It asks only for administrator rights, through UAC.
- [x] It acts only on the SH-201's exact hardware ID and never replaces an existing driver (pure functions with tests, see the status below).

**Verification:**
- [x] A manual run on Windows 11 Pro with Secure Boot and Memory Integrity on, in hardware session 2, part C (`docs/hardware-findings.md`).

**Unsafe code (the owner's decision of 2026-12-14):** the SetupAPI and Configuration Manager calls need `unsafe`. It is allowed in one module of one crate, `crates/win-pnp`, and nowhere else. Every unsafe block there holds one call and says why it is sound, enforced by `clippy::undocumented_unsafe_blocks` and `clippy::multiple_unsafe_ops_per_block`. The helper and the app use only its safe functions.

**Status (2026-12-14):** the helper is written: `sh201-usb-setup` (setup), `--undo` and `--check` (read-only), with exit codes for the editor. The decisions are pure functions with tests: only the exact hardware ID, never replace a driver, and undo only a binding from Windows' own `winusb.inf` (not one made with Zadig). Checked on the owner's PC without administrator rights:
- the SetupAPI sequence finds "WinUsb Device" (`C:\Windows\INF\winusb.inf`, section `WINUSB`) for the SH-201's node, which has no setup class (the `winusb_driver` example);
- `--help`, `--check` and the exit code for a wrong argument.

**The editor's side:** when the SH-201 has no driver, the connection panel offers **Set up USB access**. The editor starts the helper next to its own program through `ShellExecuteExW` with the `runas` verb, which shows the UAC prompt (the owner's choice of 2026-12-14; the call lives in win-pnp's unsafe module). It waits for the helper, reads its exit code, and connects over USB when the setup worked. Checked on the owner's PC: a Windows build of the editor (cross-compiled in WSL with MinGW) starts and shows the panel, and a missing program fails without a prompt or an error dialog. Not there yet: the design's **Use a MIDI interface instead** and **More about this** buttons (the latter needs the setup guide of Task 27), and the undo in the editor's settings.

The setup and the undo themselves were tested with the owner in hardware session 2, part C. **Use a MIDI interface instead** came on 2026-12-19: it chooses the first MIDI port and names it, and the user connects (`e2e/specs/no-usb-driver.e2e.js`). **More about this** came with Task 27, the undo in the editor's settings with Task 26a, and installing the helper next to the editor with Task 26.

**Dependencies:** Tasks 14 and 16
**Files:** `crates/win-pnp/src/sys/setupapi.rs`, `crates/win-pnp/src/sys/cfgmgr.rs`, `crates/usb-setup/src/main.rs`, `crates/usb-setup/src/plan.rs`, `crates/usb-setup/src/run.rs`
**Scope:** M

### Checkpoint C
- [x] Backup and restore pass over the loopback (CI), over ALSA on Linux, and over WinUSB on Windows (hardware). Both hardware runs, in hardware session 2, part C, stayed byte-identical (32 of 32), with the owner's approval for each write.

---

## Phase 3: Editor app

### Task 18: Tauri skeleton and frontend prototype
**Description:** A Tauri 2 app shell. Prototype a knob component in Svelte and in Solid, and measure dragging performance with 100 knobs in WebView2 (Windows) and WebKitGTK (Linux).

**Acceptance criteria:**
- [x] The app launches on both platforms.
- [x] The measurements and the framework decision are recorded in the spec: Svelte 5, chosen by the owner on 2026-12-14 (Open Question 9).

**Verification:**
- [x] Linux: `npm run tauri dev` and a release build in WSL (WSLg). Windows: a release build from the "Prototype build" workflow, run on the owner's PC. That PC has no Rust toolchain, so `npm run tauri dev` there waits until one is installed.
- [x] A performance note with numbers: spec, Open Question 9.

**Dependencies:** Task 4
**Files:** `src-tauri/*`, `src/*`, `package.json` (generated scaffold), `spec/SPEC.md`
**Scope:** M

### Task 19: Connection flow
**Description:**
- **UI:** device and port selection, connection status, and errors that link to the setup guide.
- **Backend:** the device-session state machine on top of `MidiTransport`, sending the identity request on connect. It sends the request once more if the reply is incomplete, because over USB the first packet after an alternate-setting change can be lost (hardware session 2).
- **Windows:** find a connected SH-201 without a driver through the PnP API, because `nusb` does not list it, and point to the WinUSB setup. "In use by another program" (`TransportError::Busy`) gets its own message.

**Acceptance criteria:**
- [x] The app connects to the emulator (debug builds, through a real-time emulator transport) and shows the identity.
- [x] Disconnects are handled without a crash.

**Verification:**
- [x] A WebdriverIO smoke test against the emulator: connect, a simulated unplug, and a reconnect. It runs on Linux in CI and saves screenshots as an artifact.

**Status:** done. The link to the setup guide came with Task 27, whose check on Windows the owner skipped on 2026-12-18 (see there).
- **Driverless SH-201 on Windows:** when nusb finds no SH-201, the app asks Windows' PnP API through `crates/win-pnp`, and tells apart "not plugged in", "no driver yet" (the WinUSB setup), "another driver" (left alone) and "WinUSB with a problem code". Verified with the SH-201 on the owner's Windows PC in hardware session 2, part C: "no driver yet" before the setup, then a USB connection with the identity after it.
- **Link to the setup guide (Task 27):** every connection problem offers **More about this**, which opens this platform's guide on GitHub at the problem's section. The editor hands the fixed URL to the system's browser, through `explorer` or `xdg-open`, with no new dependency.

**Dependencies:** Tasks 12 and 18. The USB transport is plugged in when Task 16 is ready. Approved by the owner on 2026-12-14: `serde`, Vitest, and for the smoke test WebdriverIO, `tauri-driver` and WebKitWebDriver, with the smoke test running on Linux in CI first. The owner chose to do hardware session 2 before this task.
**Files:** `src-tauri/src/session.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/emulator.rs`, `src/lib/Connection.svelte`, `src/lib/connection.ts`, `e2e/*`
**Scope:** M

### Task 20: Live-editing vertical slice (five knobs)
**Description:** Knob → DT1, coalesced during drags. Incoming changes update the UI, and the temporary patch is read on connect.

**Acceptance criteria:**
- [x] Moving each of the five knobs produces the correct DT1 messages, as recorded by the emulator.
- [x] Incoming parameter changes update the knobs.

**Verification:**
- [x] An integration test against the emulator, plus the smoke test.

**Status (2026-12-14):**
- **The five knobs:** the upper tone's Filter Cutoff, Filter Resonance, Filter Env Depth (shown −63…+63), AMP Level and AMP Overdrive Drive. The first four have a CC number. The synth reports the last one with a DT1 (Transmit Edit Data), so both incoming paths are covered.
- **The session thread:**
  - **On connect:** it reads the temporary patch with one RQ1.
  - **Writes:** it sends the editor's changes as single-parameter DT1s, at most one every 20 ms. A parameter that changes again before its turn sends only its newest value. A drag of 100 steps sent fewer than 20 writes and ended on the last value.
  - **Incoming:** it applies CCs and DT1s from the synth to its copy of the patch and reports them.
  - **Another patch:** after a Program Change, or a patch number in System Common, it reads the patch again.
- **Timing:** it is configurable (`session::Timing`).
- **Polling:** to keep up with the session's 10 ms polling, a midir receive that times out now checks the port list at most every 500 ms.
- **The emulator:** it can now act out a panel change (a CC, or a DT1 for a parameter without a CC) and a patch choice. The smoke test uses this through dev commands.
- **Checked on the hardware (laptop, over ALSA; hardware session 2, part D):**
  - the SH-201 answers an RQ1 for the temporary patch like one for a user patch: 22 blocks in 534 ms;
  - it took 64 of 64 single-parameter DT1s at gaps of 20, 10, 5 and 2 ms, so the 20 ms gap is safe with room to spare;
  - a panel knob sends its position as the CC value, which the SH-201 maps onto the parameter's range. The mapping was measured for the four kinds of range that have CCs and is kept in `sh201_core::cc`; the editor and the emulator both use it.
- **Checked with the editor itself, on Windows over WinUSB (part E):** setup, patch read, knobs in both directions with the 20 ms gap, and a patch change on the synth.
- **HW-UNVERIFIED:**
  - write gaps below 20 ms over WinUSB;
  - that OSC2's and the lower tone's parameters map their CCs like the measured upper-tone ones with the same range.

**Dependencies:** Tasks 10 and 19
**Files:** `src-tauri/src/params.rs`, `src-tauri/src/session.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/emulator.rs`, `crates/sh201-emulator/src/lib.rs`, `src/lib/knob.ts`, `src/lib/params.ts`, `src/lib/Knob.svelte`, `src/lib/Panel.svelte`, `e2e/specs/live-editing.e2e.js`
**Scope:** M

### Task 21: Front panel, tone sections
**Description:** The UPPER and LOWER areas of the approved design (`docs/design/panel.md`, mockup `docs/design/panel-mockup.html`), replacing the five knobs of Task 20.
- **Each tone's sections:** OSC 1 and OSC 2, PITCH ENV, MIX/MOD, FILTER and AMP with their envelopes, VOICE, LFO 1 and LFO 2.
- **The controls the other areas reuse:**
  - the knob and the slider;
  - the synth's two kinds of buttons;
  - the choice capsule and the rotary selector;
  - the stepper.
- **The window:** it opens maximized.
- **The tones' delay and reverb depths:** they go into EFFECTS, as in the design. This task places those four knobs there; Task 22 completes the section.

**Acceptance criteria:**
- [x] Every parameter of both tone tables has exactly one control (64 + 64).
- [x] No Roland bitmaps, logos or typefaces are used.
- [x] Every control has an accessible name and works with the keyboard.

**Verification:**
- [x] A smoke test that every parameter of both tone tables has exactly one control. It asks the backend for the tables, so it cannot drift from them.
- [x] Unit tests for the controls' logic: the lit part of a knob's scale, slider positions, the selector's angles, and stepping through options.
- [x] The owner's visual check against the mockup, on Windows with the SH-201.

**Status (2026-12-15): done.**
- **Built:**
  - the UPPER and LOWER areas of the approved design. Each tone shows 62 of its parameters itself; the send depths of both tones are in EFFECTS;
  - the controls: the silver knob with a scale that lights red, the envelope slider, the two kinds of buttons, the choice capsule with its step button, the rotary selector and the stepper;
  - keyboard use: the arrow keys, Page Up and Down, Home and End. A double-click sets a knob or slider with a centre to 0.
- **Not yet built:** the dropdown and the row of press buttons per option, as for PART. Task 22 is the first to need them.
- **Display:** AMP Pan reads L64…C…R63, and the LFO destinations read as the panel prints them.
- **Window and zoom:** the window opens maximized. The zoom was decided by the owner during the visual check:
  - **Auto:** enlarges the whole page, top bar included, until the panel fills the window, up to 200 %;
  - **Fixed:** from 50 % to 300 % in a browser's steps, with the top bar's buttons or Ctrl +, Ctrl - and Ctrl 0;
  - **Remembered:** the editor starts with the last choice.
- **Checked by tests:**
  - **Vitest:** the scale, the slider, the selector, stepping, the layout's coverage and dim rules, and the zoom;
  - **Smoke test:**
    - every parameter of both tone tables has exactly one control;
    - each kind of control changes the emulator's patch;
    - the zoom works in a wide and in a narrow window, with the buttons and with the keys.
- **Checked by the owner on Windows with the SH-201 (2026-12-15):** the panel matched the mockup, and everything worked in both directions.
  - **From the editor:** knobs, buttons, the WAVE selector and the filter types changed the sound.
  - **From the synth:** knobs, sliders and the WAVE buttons moved the editor's controls, with UPPER and with LOWER chosen.
  - **Zoom:** Auto and the fixed steps looked good.
- **HW-UNVERIFIED:** that the lower tone's KEY FOLLOW, PITCH and DETUNE map their CCs like the upper tone's. The owner turned other lower-tone controls only.

**Dependencies:** Task 20
**Files:** `src/lib/controls/*`, `src/lib/sections/*`, `src/lib/layout/*`, `src-tauri/src/commands.rs`, `src-tauri/tauri.conf.json`, `e2e/specs/*`
**Scope:** L. It was M before the design was approved: the design has more kinds of controls.

### Task 22: Front panel, patch and patch settings
**Description:** The PATCH and PATCH SETTINGS areas of the design, with the two controls they are the first to need: the dropdown, and a row of press buttons per option. The arpeggio pattern editor is V2.
- **KEYBOARD:** mode, part, split point, tone balance and patch level.
- **EFFECTS:** delay and reverb with all their parameters, and the tones' send depths.
- **EXT IN:** the audio filter's cutoff and resonance, sent as CC 2 and CC 4 because they have no address.
- **ARPEGGIO:** switch, hold, patch tempo, split arpeggio and Arpeggio Common.
- **CONTROLLERS:** the four destinations, the modulation and D Beam assigns, D Beam polarity and active expression.
- **Display labels:** the ones in the design, where the Owner's Manual prints a value more readably than the tables do. Examples: grid 1/16, motif UP (L), pan L64…R63.

**Status:** done. The owner checked it on Windows with the SH-201 on 2026-12-15: everything worked ("alles werkt fantastisch").
- **After the check:** the owner noticed that text could be selected as on a web page. At their request the editor now behaves as an app:
  - no text selection, except in text fields;
  - no right-click menu;
  - on Windows, no browser shortcut keys (`browserAcceleratorKeys: false`).

  The smoke test checks the first two on Linux. On Windows the owner checked all three, and that the zoom keys still work (2026-12-15).
- **Areas:**
  - PATCH: the KEYBOARD section. The name, the patch choice and WRITE follow in Task 22b.
  - PATCH SETTINGS: the effects with the tones' send depths, EXT IN, the arpeggio and the controllers.
- **New controls:**
  - the dropdown;
  - a row of press buttons per option, for PART;
  - a matrix of choices, for the controllers' destinations.

  The pattern editor's button is shown but disabled (V2).
- **Display:** as the Owner's Manual prints them:
  - arpeggio grid 1/4 to 1/24;
  - duration 30% to FUL;
  - motif UP (L) to PHRASE.
- **EXT IN:** `sh201_core::audio_filter` holds the two parameters and their CCs.
  - **Sending:** the editor sends the knobs as CC 2 and CC 4 on MIDI channel 1.
  - **On connecting:** it sets cutoff 127 and resonance 0. The owner chose this on 2026-12-15, because the editor cannot read the filter.
  - **Patch changes:** choosing another patch leaves the filter as it is.
  - **From the synth:** the synth sends CC 2 and CC 4 when its AUDIO FILTER knobs turn, and the editor's knobs follow them. The owner saw this on the hardware.
- **Labels:** a word wider than 74 px, as RESONANCE is in Linux's fallback fonts, widens its control instead of running into the next one.

**Acceptance criteria:**
- [x] Every Common, Delay, Reverb and Arpeggio Common parameter has exactly one control.
- [x] The audio filter's knobs send CC 2 and CC 4.

**Verification:**
- [x] The coverage smoke test of Task 21, extended to these blocks and the audio filter.
- [x] A test against the emulator that the audio filter's knobs send their CCs, and that the editor sets the filter on connecting.
- [x] The owner's visual check, on Windows with the SH-201 (2026-12-15).

**Dependencies:** Task 21
**Files:** `src/lib/controls/*`, `src/lib/sections/*`, `src/lib/layout/*`, `crates/sh201-core/src/params/*`, `crates/sh201-core/src/audio_filter.rs`, `crates/sh201-emulator/src/lib.rs`, `src-tauri/src/*`, `e2e/specs/*`
**Scope:** M

### Task 22a: System settings
**Description:** The SYSTEM area: the 25 settings of System Common (`01 00 00 00`, 33 bytes). Moved from V2 by the owner on 2026-12-15.
- **The settings:**
  - MIDI channel, the receive, transmit and thru switches (among them Transmit Edit Data);
  - master tune, key shift, transpose, octave shift and master level;
  - clock source and system tempo;
  - local switch, remote keyboard and patch remain;
  - pedal polarity and assign, D Beam sensitivity, and the recorder's sync output and metronome.
- **Core:** a parameter table for System Common in `sh201-core`, checked like the patch tables.
- **Emulator:** a system block that answers RQ1 and takes DT1.
- **Session:** it reads System Common on connect, writes changes as single-parameter DT1s, and applies incoming ones.
- **MIDI channel:** the audio filter's CCs go out on the synth's own channel (Patch Rx/Tx Channel, offset `00 03`), or on channel 1 until System Common is read.

**Status:** done. The owner checked it on Windows with the SH-201 on 2026-12-15: "alles werkt zoals het moet". See `docs/hardware-findings.md`.
- **Core:** `params::system`:
  - the table of the 25 settings, named and shown as the Owner's Manual's parameter list prints them;
  - Master Tune in Hz, 415.30 to 466.16;
  - `SystemCommon`, which holds the block.

  Bytes 0–2, the current patch, are left to Task 22b.
- **Emulator:**
  - its System Common starts with every setting at its minimum;
  - a setting changed in its menus goes out as a DT1;
  - it listens and sends on its own Rx/Tx Channel.
- **Session:**
  - **On connecting:** it reads System Common before the patch, waiting at most 1 second. Then it sets the audio filter on the synth's own channel.
  - **Writing and following:** a change goes out as a DT1 to System Common, and one from the synth comes back in.
- **Unknown settings:** if the synth does not send System Common, the system controls stay disabled. A control whose value is unknown is disabled everywhere.
- **SYSTEM area:**
  - MIDI, TUNE & LEVEL, CLOCK, KEYBOARD, PEDAL, D BEAM and RECORDER, as in the mockup;
  - SYSTEM TEMPO is dimmed unless the clock source is SYSTEM;
  - the channel, Edit data and Local say on hover that they can cut the editor off.
- **Confirmed on the hardware:**
  - the SH-201 answers an RQ1 for System Common;
  - it takes a DT1 to System Common, the metronome level included. Roland's own editor could not edit that setting, the Owner's Manual says;
  - Transmit Edit Data sends system settings.
- **Master Tune, after the owner's remark during the check:** 440.00 Hz is the centre of its scale. A double-click sets it, and a drag holds there for 12 pixels.

**Acceptance criteria:**
- [x] Every system setting has exactly one control, and its value is read from the synth on connect.
- [x] A change is written as a DT1, and the emulator's system block holds it afterwards.

**Verification:**
- [x] Table self-consistency tests, integration tests against the emulator, and the coverage smoke test.
- [x] On the hardware (2026-12-15), with the owner making each write:
  - the SH-201 answers an RQ1 for System Common;
  - it takes a DT1 to the D Beam sensitivity and to the metronome level, both set back afterwards.

**Notes:** some settings can cut the editor off. Their tooltips say so, and none of them changes without a click.
- **Local Switch off:** silences the synth's own keyboard.
- **The MIDI channel:** changes the channel the synth listens on.
- **Transmit Edit Data off:** stops the editor from following the synth's buttons.

**Dependencies:** Task 21
**Files:** `crates/sh201-core/src/params/system.rs`, `crates/sh201-emulator/src/lib.rs`, `src-tauri/src/*`, `src/lib/layout/system.ts`, `src/lib/sections/*`, `src/lib/controls/Matrix.svelte`, `e2e/specs/system.e2e.js`
**Scope:** M

### Task 22b: Patch bar: name, patch choice and WRITE
**Description:** Added by the owner on 2026-12-15.
- **Name:** the patch name, 12 characters, written as DT1s.
- **Current patch and choice:** GROUP, BANK and NUMBER choose a patch on the synth with Bank Select and a Program Change, after which the editor reads it.
- **WRITE:** it stores the edited temporary patch in a USER slot, after a confirmation that names the slot and the patch it replaces.
- **Code shared with Task 23:** the per-patch write path. Whichever task comes first builds it.
- **The owner's choices (2026-12-15):**
  - **Choosing:** with Bank Select and a Program Change, as planned. The owner's synth has Receive Program Change and Bank Select off, so the patch keys are disabled with a warning while either is off.
  - **Unsaved edits:** choosing another patch while the temporary patch is EDITED asks for a confirmation first.
  - **WRITE's target:** the confirmation has its own choice of USER bank and number, set to the current slot at first, and names the patch it replaces.
- **Facts:**
  - **Bank Select and Program Change (hardware session 2):** CC 0 = 87, CC 32 = 0 for USER or 64 for PRESET, and Program Change 0–31 for A-1 to D-8.
  - **Presets:** they have no address of their own, so they are read through the temporary patch.

**Status:** done. The owner checked it on Windows with the SH-201 on 2026-12-16; see `docs/hardware-findings.md`.
- **Core:**
  - `program::PatchNumber`: a patch the synth can choose, with its Bank Select and Program Change;
  - `SystemCommon`'s current patch, which starts at USER A-1.
- **Emulator:** takes Bank Select and Program Change on its channel, only with its receive switches on. A patch chosen on its panel also sends the DT1 of the patch number.
- **Session:** the editor's requests are commands to the session thread:
  - **Renaming:** a DT1 of the 12-character name.
  - **Choosing:** Bank Select and a Program Change, after which the session reads System Common and the patch again.
  - **WRITE:** sends the queued changes, reads the temporary patch as the synth holds it, and writes its 22 blocks to the USER slot 40 ms apart. Then it reads the slot back to check it.
  - **Name of a USER slot:** read with an RQ1 of its Common block.
  - **After each read of the patch:** the session reports the name and the current patch.
- **Patch bar:**
  - the name, the current patch with EDITED, GROUP, BANK and NUMBER, and WRITE;
  - with the receive switches off, the patch keys are disabled under a warning;
  - choosing while EDITED asks first;
  - the WRITE dialog chooses its USER slot, names the patch it replaces, and shows the outcome.

**Acceptance criteria:**
- [x] Choosing a patch makes the emulator switch, and the editor reads the new patch.
- [x] WRITE cannot start without a confirmation. Afterwards the user slot holds the edited patch (emulator).
- [x] Preset patches cannot be overwritten: WRITE can only choose a USER slot.

**Verification:**
- [x] Integration tests against the emulator, and the smoke test.
- [x] On the hardware (2026-12-16), the owner making each write:
  - **Choosing:** the synth switched from PRESET D-8 to USER D-4, and the editor read the new patch.
  - **WRITE:** the patch was written twice to USER D-4 and checked by reading the slot back. The owner kept the changed OSC pitches in the slot on purpose.

**Dependencies:** Task 21
**Files:** `crates/sh201-core/src/program.rs`, `crates/sh201-core/src/params/system.rs`, `crates/sh201-emulator/src/lib.rs`, `src-tauri/src/*`, `src/lib/patchBar.ts`, `src/lib/patchState.svelte.ts`, `src/lib/sections/{PatchBar,WriteDialog,Dialog}.svelte`, `e2e/specs/patch-bar.e2e.js`
**Scope:** M

### Task 23: Backup and restore
**Description:** Back up all 32 patches with progress and save them as `.syx`. Restore asks for an explicit confirmation before overwriting, uses configurable timing, and verifies the result by reading it back.
- **The owner's choices (2026-12-16):**
  - a BACKUP button in the top bar opens a window;
  - backups go to a fixed folder, `Documents\SH-201 Editor\Backups`, as one `.syx` each;
  - a restore takes one from that folder's list, or any `.syx` through an Open dialog. That brings in `tauri-plugin-dialog`, which the owner approved;
  - a restore writes all 32 user patches, or only the ticked slots.

**Status:** done. The owner checked the backup on the hardware on 2026-12-16, and the restore on 2026-12-17, on Windows and on Linux.
- **Core:** `patch::user_patches_to_syx` and `user_patches_from_syx`.
  - A backup is one `.syx` of the 22 DT1s of each user patch.
  - Reading one refuses anything that is not a whole user patch, so a restore writes nothing unexpected. The backups of the CLI tools read the same way.
- **Session:**
  - A backup reads the 32 user patches, one RQ1 each.
  - A restore writes the chosen patches at a pace (40 ms between messages and 250 ms between patches at first) and reads each back. It stops at the first slot that does not check out.
  - Both report each step. WRITE shares their way of writing a slot.
- **Backend:**
  - `backup.rs` keeps the folder, lists it newest first, and saves without ever overwriting a file.
  - The commands are `list_backups`, `back_up`, `backup_contents`, `restore` and `open_backups_folder`, with the `transfer-step` event.
  - The smoke test sets `SH201_BACKUPS_DIR` to a temporary folder.
- **BACKUP window:**
  - Back up now, with a progress bar, and Open folder;
  - the list of backups, the newest chosen at first, and Other file… (`tauri-plugin-dialog`);
  - a check box per slot, named with the backup's patch, all ticked at first, with All and None;
  - the two pauses;
  - Restore N patches…, which asks for a confirmation that names the slots.

**Acceptance criteria:**
- [x] Against the emulator, backup → restore → backup is byte-identical (a session test).
- [x] Restore cannot start without confirmation.

**Verification:**
- [x] Integration tests against the emulator, and the smoke test.
- [x] **Backup on the hardware (2026-12-16):** 32 user patches in about 17 s. 26 slots were byte-identical to the backup of 2026-12-14, and the owner had saved the other six since. See `docs/hardware-findings.md`.
- [x] **Restore on the hardware (2026-12-17), made by the owner through the editor:**
  - **What was restored:** first USER A-1 alone, then all 32, on Windows over WinUSB and on the laptop over ALSA.
  - **Check:** each time the editor reported every slot read back as written.
  - **Not done:** a backup straight after it for a byte comparison of the whole set.

**Dependencies:** Tasks 10 and 19
**Files:** `crates/sh201-core/src/patch.rs`, `src-tauri/src/{backup,session,commands,lib}.rs`, `src/lib/{Backup.svelte,backup.ts}`, `src/lib/sections/Dialog.svelte`, `e2e/specs/backup.e2e.js`
**Scope:** M

### Checkpoint D
- [x] Connect, edit every patch and system parameter live, choose and write a patch, and back up and restore, end to end against the emulator on both platforms. Done on 2026-12-19, in part through the hardware (the owner's choice):
  - **Linux:** the smoke test does all of it against the emulator, in CI on every push.
  - **Windows:** the owner did all of it with the SH-201 itself, which goes further than the emulator: live editing of the patch and the system settings on 2026-12-15 (Tasks 21, 22 and 22a, after Task 20's five knobs in hardware session 2), choosing a patch and WRITE on 2026-12-16 (Task 22b), the backup on 2026-12-16 and the restore over WinUSB on 2026-12-17 (Task 23).

---

## Phase 4: Patch library

### Task 24: Library storage and model
**Description:** JSON files in the app data directory, with names, tags and source metadata. Import and export as `.syx` and JSON. The owner's choices of 2026-12-17 are in `docs/design/library.md`:
- one JSON file per patch;
- identical patches are skipped on import;
- deleting moves the file to `Library/Deleted`;
- a `.syx` export addresses the temporary patch;
- `serde_json` is approved as a direct dependency.

**Status:** done (2026-12-17).
- **Core:** `Patch::from_bytes` refuses bytes above 7F, as SysEx cannot carry them. `patches_from_syx` reads the patches of a `.syx` file for any slot, and `Patch::to_syx` writes one for any slot.
- **`library.rs`:**
  - Each patch is one JSON file in `<app data>/Library`, named by its hex id. The file holds the 1240 bytes as hex, the tags, the source in words, and when it was added, in UTC.
  - Adding skips a patch the library already has, byte for byte.
  - Renaming changes the name in the patch data.
  - Each tag is kept once, whatever its case.
  - Deleting moves the file to `Library/Deleted`, named after the patch.
  - Import takes `.syx` files for any slot and the library's own JSON, each file on its own.
  - Export writes `.syx` for the temporary patch, or the JSON.
  - Files that cannot be read are listed with the reason.

**Acceptance criteria:**
- [x] Round trips through JSON and `.syx` work.
- [x] Corrupt files are reported, not silently dropped.

**Verification:**
- [x] `cargo test`: 17 tests of `library.rs`, plus the core's.

**Dependencies:** Task 10
**Files:** `src-tauri/src/library.rs`, `crates/sh201-core/src/patch.rs`, tests
**Scope:** S

### Task 25: Library UI
**Description:** A list with tag filtering and search, and rename limited to 12 ASCII characters. You can audition a patch through the temporary patch, send it to a user slot (with confirmation), and import or export. The owner's choices of 2026-12-17 (`docs/design/library.md`):
- **Window:** a LIBRARY button in the top bar opens the library's window.
- **Adding:** save the current patch, import `.syx` or JSON, or read chosen user slots from the synth.
- **Listening:** the editor asks first when the patch on the synth was changed since it was read.
- **Tags:** free, with the tags in use as suggestions and filters.

**Status:** done (2026-12-18). The owner skipped the check on the hardware and approved the push, so listening through the temporary patch stays HW-UNVERIFIED.
- **Session:**
  - It reads the temporary patch fresh, after the queued writes, for saving.
  - To listen, it writes a patch to the temporary patch at the store's pace (40 ms), then reads it back, which the panel follows.
  - It reads chosen user slots; a backup is all 32.
- **Edited flag:**
  - The backend sets it when the editor changes a parameter of the patch or its name, and when the synth reports a change.
  - A read of the patch, WRITE and saving to the library clear it.
  - While it is set, listening answers `changed` and plays nothing.
- **Source of a saved patch:**
  - It names the slot the synth chose, such as "SH-201, USER A-1", with ", edited" if the patch changed since.
  - After a library patch was played through it, the source is "SH-201, temporary patch".
- **Commands:** `library_list`, `library_import`, `library_export`, `library_rename`, `library_set_tags`, `library_save_current`, `library_read_user_slots` (with `transfer-step`), `library_audition`, `library_send`, `library_delete` and `open_library_folder`. The smoke test sets `SH201_LIBRARY_DIR`.
- **LIBRARY window** (button before BACKUP):
  - search and tag filters, and the list;
  - for the chosen patch: rename, tags with suggestions, source and date, Listen, Send to user slot…, Export… and Delete…;
  - Save current patch, Read user slots…, Import files… and Open folder.
  - The question before listening offers Cancel, Save then listen, and Listen.
  - The Export dialog needs `dialog:allow-save`.

**Acceptance criteria:**
- [x] Every action works against the emulator. Import and export go through native dialogs; the backend's tests cover them.
- [x] Sending to a user slot requires confirmation.
- [x] Listening asks first when the current patch was changed.

**Verification:**
- [x] A smoke test: `e2e/specs/library.e2e.js`, 8 tests.
- [x] ~~A manual check by the owner on the hardware.~~ Closed without a test: skipped by the owner on 2026-12-18 and accepted on 2026-12-19 (Task 28). HW-UNVERIFIED: that the SH-201 takes a whole patch written to its temporary patch, and plays it. `docs/hardware-session-3.md`, step A5, can try it.

**Dependencies:** Tasks 23 and 24
**Files:** `src/lib/{Library.svelte,library.ts}`, `src-tauri/src/{commands,session}.rs`, `e2e/specs/library.e2e.js`
**Scope:** M

---

## Phase 5: Packaging, docs, acceptance

### Task 26: Packaging in CI
**Description:** Tauri bundles for Windows (NSIS) and Linux (AppImage, deb), built on tags and attached to a draft GitHub release.
- **The owner's choices (2026-12-16):**
  - **Offering the setup:** `sh201-usb-setup.exe --check` exits with 7 when an SH-201 without a driver is plugged in, and the installer asks only then, with Yes as the default.
  - **Offering the undo:** the uninstaller asks, with Yes as the default. Silent, passive and update runs never set up or undo anything.
  - **Linux:** the AppImage and the deb are built on Ubuntu 24.04, so they run on 24.04 and newer, such as Zorin OS 18.
  - **Releasing:**
    - A tag `v*` builds the three files and attaches them to a draft release, which the owner publishes.
    - Started by hand, the workflow only keeps them as workflow artifacts, to test them before tagging.
    - It uses GitHub's own `gh`, not a new third-party action.

**Status:** done (2026-12-19): the tag `v0.1.0` built the first release. See `docs/releasing.md`.
- **First test build (2026-12-16, run 49915290501):**
  - **Windows:** the installer built in 6 minutes, 2.3 MB.
  - **Linux:** the AppImage (82 MB) and the deb (3.7 MB) built in 5 minutes.
  - **Release:** the draft-release job was skipped, as it should be without a tag.
- **The owner's checks (2026-12-17), with the files of that test build:**
  - **Windows:** the installer worked in all three steps: installing, uninstalling with the undo, and installing again with the setup question. See `docs/hardware-findings.md`.
  - **Linux:** the deb installed on the laptop and worked with the SH-201.
  - **Left:** the AppImage on the laptop.
- **Helper:** `--check` exits with 7 when an SH-201 without a driver is plugged in.
- **Windows:**
  - NSIS only, installed per machine;
  - `sh201-usb-setup.exe` next to the editor, as an external binary from `src-tauri/tauri.installer.conf.json`;
  - `src-tauri/windows/hooks.nsh` offers the setup and the undo.
- **Linux:** an AppImage and a deb, built on Ubuntu 24.04. Both build locally in WSL too.
- **Workflow:** `.github/workflows/release.yml`, with `tools/check-version.sh` for the tag. CI checks on every push that the three versions agree.

**Acceptance criteria:**
- [x] A tag produces installable artifacts for both platforms: `v0.1.0` on 2026-12-19 (run 50532257547), with `SHA256SUMS` and build attestations.
- [x] The Windows installer installs per machine, so only administrators can change the WinUSB helper. It offers the WinUSB setup when the SH-201 is connected, and the uninstaller offers the undo (`docs/design/winusb-setup.md`).

**Verification:**
- [x] Install the NSIS build on Windows 11 (2026-12-17).
- [x] Install the deb on the laptop, with Zorin OS (2026-12-17).
- [x] ~~Run the AppImage on the laptop.~~ Closed without a test: the owner accepted it on 2026-12-19 (Task 28). The guide's "Not tested on hardware yet" note stays.

**Dependencies:** Task 19
**Files:** `.github/workflows/release.yml`, `src-tauri/tauri.conf.json`
**Scope:** S

### Task 26a: Undo the USB setup in the editor
**Description:** Added by the owner on 2026-12-17. It builds the design's "Settings → USB access → Undo the USB setup" (`docs/design/winusb-setup.md`), which Task 17 left open.
- **The owner's choice (2026-12-17):** a SETTINGS button in the top bar opens the editor's settings, with a USB access section. It appears only on Windows: Linux needs no setup.
- **USB access:** it lists the USB ports where the setup made the SH-201 use WinUSB, read without administrator rights. It also names ports where another tool, such as Zadig, bound WinUSB; the undo leaves those alone.
- **Undo the USB setup…:** after a confirmation, the editor ends a connection over USB, because Windows cannot remove a device that is held open. Then it runs `sh201-usb-setup.exe --undo` through a UAC prompt, and shows the outcome.

**Status:** done. The owner checked it on Windows on 2026-12-17 (`docs/hardware-findings.md`).
- **Backend:**
  - `usb_access` sorts every SH-201 node Windows knows with the undo's own rule (`undo_step`).
  - `undo_usb_setup` ends only a session over USB, then runs the helper with `--undo`.
  - `Connection` remembers where its session leads.
- **SETTINGS:**
  - The window lists the ports, such as "port 2 of hub 2, plugged in now", and names those of other tools.
  - Undo the USB setup… asks first, and shows the outcome. A failed undo points to Device Manager.
- **Texts:** the setup's advice in the connection panel, the installer's setup question and the release notes say where to undo it. The installer's text comes with the next test build.

**Acceptance criteria:**
- [x] The undo cannot start without a confirmation.
- [x] A connection over USB ends before the undo; any other connection stays. Tested with the emulator, both in a unit test and in the smoke test.
- [x] After the undo, connecting over USB offers the setup again.

**Verification:**
- [x] Unit tests for the ports, the outcomes, and ending only a session over USB.
- [x] The smoke test on Linux, where no settings appear.
- [x] On Windows, the owner on 2026-12-17: undo in the editor → the SH-201 has no driver → set up again from the connection panel → connected.

**Dependencies:** Tasks 17 and 26
**Files:** `src-tauri/src/{setup,commands,lib}.rs`, `src/lib/{Settings.svelte,usbAccess.ts}`, `src/App.svelte`, `e2e/specs/app-shell.e2e.js`
**Scope:** S

### Task 27: Setup guides and README
**Description:**
- `docs/setup-windows.md`: WinUSB setup and undo (the helper, plus Microsoft's Device Manager route by hand), the DIN fallback, and SmartScreen.
- `docs/setup-linux.md`: no driver needed, a udev rule if one is needed, and troubleshooting.
- The README links to both.
- **The owner's choices (2026-12-18):**
  - **Pictures:** of the editor, made against the emulator with a made-up patch name, as PNG in `docs/images/`. Windows' own dialogs stay text.
  - **README:** a picture of the whole editor at the top, and the status the owner wrote.
  - **More about this:** built now, for every connection problem. It opens this platform's guide on GitHub at the matching section, and a test checks that every section exists.
  - **Untested parts:** a short note where they appear.
  - **Smart App Control:** the fact, and where to turn it off. Recent versions of Windows 11 can turn it on again.
  - **No administrator rights:** the setup's advice no longer suggests Device Manager as a way around them, as it needs them too.
- **The owner's choices (2026-12-19), after reading it:**
  - **README:** the picture shows the whole editor as one picture, every part below the other.
  - **Width:** every row of the panel on one line, so that AMP stands beside FILTER.

**Status:** done (2026-12-19). The owner read it on GitHub, on the branch `review/task-27`: "alles klopt", apart from the README's picture. That picture now shows the whole editor, and the owner approved it ("OK").
- **Guides:**
  - `docs/setup-windows.md`: installing, with SmartScreen and Smart App Control; the USB setup and what its failures mean; the setup by hand in Device Manager; the undo in the editor, when uninstalling and by hand; Zadig; a MIDI interface; and a section for every connection problem.
  - `docs/setup-linux.md`: the deb and the AppImage; connecting, and why no udev rule is needed; a MIDI interface; and the problems, including an empty window and an AppImage that does not start.
  - **Not tested on hardware yet:** DIN MIDI on both systems, the AppImage, and the advice for an empty window.
- **More about this** (`src-tauri/src/guide.rs`, `src/lib/Connection.svelte`):
  - `open_guide` hands the guide's URL to the system's browser, through `explorer` or `xdg-open`, with no new dependency. Only fixed URLs reach it.
  - Its tests read both guides' headings the way GitHub makes anchors of them.
- **Pictures:** `npm run screenshots` (`e2e/docs-screenshots.js`) makes them on Linux, against the emulator.
  - It stages the states of Windows and Linux that the emulator cannot show, by answering a few commands itself.
  - WebKitGTK's pictures of single elements come out black for some elements, so `e2e/png.js` cuts them out of a picture of the whole window.
  - For the README's picture of the whole editor, the window is as wide as the panel's widest row, at 100%. The script scrolls through the page and stacks strips of the window, without the scroll bar and the debug build's footer.
- **README:** the status, Getting started with both guides, the approach with Linux confirmed on hardware, the layout as it is, and `npm run screenshots`. The release notes link to both guides.
- **Afterwards:** Task 17's **Use a MIDI interface instead** came on 2026-12-19 (see there).

**Acceptance criteria:**
- [x] Someone new can follow each guide without help, as checked by the owner (2026-12-19).

**Verification:**
- [x] Owner review of the guides, on the branch `review/task-27` (2026-12-19).
- [x] The owner's check of the README's picture of the whole editor (2026-12-19).
- [x] ~~On Windows, **More about this** opens the guide at the problem's section.~~ Closed without a test: skipped by the owner on 2026-12-18 and accepted on 2026-12-19 (Task 28). HW-UNVERIFIED: that Explorer passes the part after `#` on to the browser. `docs/hardware-session-3.md`, step A7, can try it.

**Dependencies:** Tasks 3 and 17
**Files:** `docs/setup-windows.md`, `docs/setup-linux.md`, `docs/images/*`, `README.md`, `docs/release-notes.md`, `src-tauri/src/guide.rs`, `src/lib/{Connection.svelte,connection.ts}`, `e2e/{docs-screenshots,png}.js`
**Scope:** S

### Task 28: V1 acceptance (hardware session 3)
**Description:** Run every success criterion in the spec on Windows 11 (Secure Boot and Memory Integrity on) and on the laptop (Zorin OS). DIN MIDI is tested on hardware only if an interface is available.

**Plan:** `docs/hardware-session-3.md` (2026-12-19). The owner's choices: a test build of the release workflow, checks through the editor only, and no DIN MIDI test, because no interface is available.

**Status:** done (2026-12-19), without the session. The owner accepted V1 on the strength of the earlier checks ("Vink maar af als succesvol"). Every success criterion was already met by CI and the hardware checks of sessions 1 and 2 and of Tasks 20–26a. The leftovers below were accepted without a hardware test, so their `HW-UNVERIFIED` markers and the guides' notes stay. See `docs/hardware-findings.md`, "2026-12-19: V1 acceptance".

**Left from earlier tasks:**
- Listening through the temporary patch (Task 25).
- The AppImage on the laptop (Task 26).
- **More about this** on Windows: whether the browser gets the part after `#` (Task 27).
- The rest of `grep HW-UNVERIFIED`.
- The guides' "Not tested on hardware yet" notes go once their part is tested.

**Acceptance criteria:**
- [x] Every success criterion is checked off, or recorded with its reason. DIN MIDI on hardware waits for an interface, as the criterion allows.

**Verification:**
- [x] A results table in `docs/hardware-findings.md`, plus the owner's sign-off (2026-12-19).

**Dependencies:** Tasks 1–27
**Files:** `docs/hardware-findings.md`
**Scope:** S

### Checkpoint E: V1 complete
- [x] All acceptance criteria are met, CI is green, and the owner approves the first release. Done on 2026-12-19: the tag `v0.1.0` built the draft release (run 50532257547), its files matched `SHA256SUMS` and the installer's attestation, and the owner published it.
- [x] The e2e flake of 2026-12-19 is found, or has not come back. It has not come back: after the two failures, nine full local runs in a row passed (four that day, then five more before V1 was closed), and CI never had it. If it does come back, the screenshot and the page's state show what happened. Two of six full local runs failed, each time in a different test: six front panel tests once, and once the click on **Use a MIDI interface instead** showed no message. Neither failure came back when the spec ran alone, not even under full CPU load. A failed test now leaves `e2e/screenshots/failed-<test>.png` and the page's state in the log. A wait in `stage()` until the top bar stops moving was tried and left out, because nothing showed that it helped (the owner's choice).
- [x] Code signing (spec, Open Question 10): after Task 28 and before the first tag, the options are researched and the owner decides (the owner's choice of 2026-12-18). Done on 2026-12-19 (`docs/design/code-signing.md`): V1 ships unsigned, with `SHA256SUMS` and build attestations in the release workflow.
- [x] ~~After the first release: apply to SignPath Foundation for free code signing.~~ Dropped by the owner on 2026-12-19: the releases stay unsigned, with checksums and build attestations. SignPath stays the first option if users ask for signing (`docs/design/code-signing.md`).

---

## Phase 6: Randomizer (V2)

Spec: `spec/SPEC-randomizer.md`, approved on 2026-12-21. Plan: `tasks/plan.md`, "V2: Randomizer".

### Task 29: Core: the generator, the sections and a random patch
**Description:** `crates/sh201-core/src/random.rs`: a seeded SplitMix64 generator; the 27 sections of the panel, each with its parameters and a default lock (Keyboard, Arpeggio and Controllers locked); the usable bounds as one table; and `random_patch(patch, locks, rng)`, which gives every parameter of an unlocked section a random value within its bounds.

**Status:** done (2026-12-21).
- **Sections:** 27, as on the panel. The send depths belong to Delay and Reverb, and the patch tempo to Arpeggio, as the panel groups them.
- **Bounds:** 21, a first proposal for the owner to try (Task 35). Among them: no EXT-IN waveform, which is silent without a signal; pitch within an octave; AMP level and patch level from 80; amp sustain from 40; cutoff 35–115; delay feedback 0 to about +80 %.

**Acceptance criteria:**
- [x] Every parameter of the patch except the name belongs to exactly one section; the arpeggio patterns belong to none.
- [x] Over 10,000 seeds: every value is in its parameter's range and within its bound, and locked sections, the name and the patterns are unchanged.
- [x] The same seed gives the same patch.

**Verification:**
- [x] `cargo test -p sh201-core random`: 10 tests.

**Dependencies:** none
**Files:** `crates/sh201-core/src/random.rs`, `crates/sh201-core/src/lib.rs`
**Scope:** M

### Task 30: Backend: a random patch to the temporary patch, with Undo and Redo
**Description:** A session command that writes only the blocks differing from the mirror to the temporary patch, at the store's pace, and reads it back; the patch stays EDITED. In `commands.rs`: the history of (before, after), at most 50 steps, cleared by choosing a patch, WRITE, a restore, Listen and disconnecting; the commands `random_sections`, `random_patch`, `random_undo` and `random_redo`.

**Status:** done (2026-12-21).
- **Session:** `Session::step(change)` makes the new patch from the mirror after the queued writes, so knobs turned before a step belong to the patch before it (spec). The read-back goes out as `SessionEvent::Stepped`, and to the frontend as `PatchUpdate::Stepped`, which keeps the patch EDITED.
- **History:** `src-tauri/src/history.rs`, at most 50 steps. An undo or redo is recorded only once the synth holds it. A read of the patch (another patch chosen, on the editor or the synth, or Listen), WRITE, a restore and disconnecting clear it.
- **Commands:** `random_sections`, `random_patch`, `random_undo`, `random_redo` and `random_history`.
- **The read-back check** is the one Listen uses (`holds`), so a mismatch is an error. The emulator always holds what it gets, so this path has no test of its own.

**Acceptance criteria:**
- [x] Against the emulator, a random patch writes only the changed blocks, and the emulator's temporary patch equals the result afterwards.
- [x] Undo and Redo restore the patches before and after a step, through 50 steps (the 50-step limit in the history's unit tests).
- [x] Each of the clearing actions empties the history. A read-back that differs is reported as an error, not as success.

**Verification:**
- [x] `cargo test -p sh201-editor`: 13 new tests (5 history, 2 session, 6 commands).

**Dependencies:** Task 29
**Files:** `src-tauri/src/session.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`
**Scope:** M

### Task 31: The RANDOM window: a random patch, the locks, Undo and Redo
**Description:** A RANDOM button in the top bar, after BACKUP, opens a window over the panel: the locks grouped by area, with All and None, Random patch, Undo and Redo. It is disabled without a connection.

**Status:** done (2026-12-21). The owner tried it against the emulator and approved Checkpoint F1.
- **The window:** a modal window, as LIBRARY and BACKUP are. The 27 locks are grouped as Patch, Patch settings, Upper and Lower, with All, None and Defaults. The locks last while the editor runs.
- **The panel:** it treats the step's read-back (`stepped`) as a read, and marks the patch EDITED.

**Acceptance criteria:**
- [x] The locks show the sections from `random_sections`, with the defaults ticked.
- [x] Random patch changes the panel; Undo brings the earlier values back, and Redo the random ones.
- [x] Undo and Redo are disabled when there is nothing to undo or redo.

**Verification:**
- [x] Vitest for `random.ts`: 6 tests. `e2e/specs/randomizer.e2e.js` against the emulator: 4 tests.
- [x] The owner tries it (Checkpoint F1).

**Dependencies:** Task 30
**Files:** `src/lib/Random.svelte`, `src/lib/random.ts`, `src/App.svelte`, `e2e/specs/randomizer.e2e.js`
**Scope:** M

### Checkpoint F1
- [x] A random patch with locks, Undo and Redo works end to end against the emulator. The owner tries it and approves the push. Done on 2026-12-21.

### Task 32: Variation with an amount
**Description:** `vary(patch, locks, amount, rng)` in the core, the command `vary_patch`, and in the window an amount slider (1–100 %) and a Vary button.

**Status:** done (2026-12-21).
- **Values with steps:** they move by up to the amount's share of the whole range, at least one step.
- **Choices and switches:** they change with a chance of half the amount, to another value within the bounds.
- **Out of bounds:** a value that starts outside its usable bounds is brought inside them.
- **The window:** Vary, with a slider of 1–100 % that starts at 20 %.

**Acceptance criteria:**
- [x] At 1 % values hardly move; at larger amounts they move further on average (seeded tests). Choices change with a chance of half the amount.
- [x] Results stay within the usable bounds; locked sections, the name and the patterns are unchanged.
- [x] Vary is a step for Undo and Redo.

**Verification:**
- [x] `cargo test -p sh201-core random`: 5 new tests. `cargo test -p sh201-editor`: 1 new test. The smoke test: 1 new test.

**Dependencies:** Task 31
**Files:** `crates/sh201-core/src/random.rs`, `src-tauri/src/commands.rs`, `src/lib/Random.svelte`, `src/lib/random.ts`, `e2e/specs/randomizer.e2e.js`
**Scope:** M

### Task 33: Core: the morph
**Description:** `morph(current, a, b, locks, position)`: values with steps go in a straight line from A's raw value to B's, rounded; choices and switches take A's value below 50 % and B's from 50 %; locked sections keep the current patch's values; the name is A's.

**Status:** done (2026-12-21). The position is a whole percentage, 0–100, as the slider gives it. The arpeggio patterns keep the current patch's, as they never change.

**Acceptance criteria:**
- [x] At 0 % the result is A and at 100 % it is B, apart from locked sections.
- [x] Values with steps lie between A's and B's; choices jump at 50 %.

**Verification:**
- [x] `cargo test -p sh201-core random`: 3 new tests, every position from 0 to 100.

**Dependencies:** Task 29
**Files:** `crates/sh201-core/src/random.rs`
**Scope:** S

### Task 34: Morph in the window, with its sources and a live slider
**Description:** In the window, A and B each from the current patch, the library or a user slot (read from the synth first). Moving the slider sends only the changed parameters through the write queue; letting go records one step and reads the patch back.

**Status:** done (2026-12-21).
- **Commands:** `morph_begin` loads A and B (`current`, `library` or `user`, read from the synth first). `morph_to` sends the parameters that changed since the last position through the write queue, and tells the panel as `changed`. `morph_end` makes the move since the slider started one step, from what the synth holds.
- **The start of a move:** the first move after letting go starts from the patch the panel shows, through the new `Session::mirror`, which answers without a message to the synth. Locked sections keep that patch's values.
- **The window:** lists for A and B (Current patch, USER A-1 to D-8, and the library), Load A and B, and the slider. While the slider is dragged, only the newest position waits to go out.

**Acceptance criteria:**
- [x] Every kind of source works against the emulator.
- [x] While the slider moves, only single-parameter DT1s go out, paced as a knob's; letting go makes one Undo step.
- [x] The morph slider is disabled until A and B are chosen.

**Verification:**
- [x] `cargo test -p sh201-editor`: 3 new tests (1 session, 2 commands). Vitest: 2 new tests. The smoke test: 1 new test.

**Dependencies:** Tasks 32 and 33
**Files:** `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/lib/Random.svelte`, `src/lib/random.ts`, `e2e/specs/randomizer.e2e.js`
**Scope:** M

### Checkpoint F2
- [x] All four ways work against the emulator, and CI is green. Locally green on 2026-12-21 (Rust 378, Vitest 126, e2e 11 of 11); the owner tried it and approved the push.

### Task 35: The owner's check on the SH-201, and tuning the bounds
**Description:** With a Windows build, the owner makes random patches, varies them, undoes and morphs, while listening (spec, Open Question 1). It writes only to the temporary patch. Then the bounds are adjusted where the owner finds them too strict or too loose.

**Status:** done (2026-12-21). The owner: "alles werkte zoals het moest, het mengde goed wanneer ik dat wilde de random stand is prima voor wat het moet doen."

**Acceptance criteria:**
- [x] The SH-201 plays the random patches and the read-back matches, or the fallback to single-parameter DT1s is built. It plays them; no fallback is needed.
- [x] The owner is content with the bounds, or the changes they asked for are made. Content; the bounds stay.

**Verification:**
- [x] The results in `docs/hardware-findings.md`; the HW-UNVERIFIED marker about blocks to the temporary patch goes or stays accordingly. It went from `Session::step`. Listen's marker in `docs/design/library.md` now covers only the 16 pattern blocks.

**Dependencies:** Checkpoint F2
**Files:** `docs/hardware-findings.md`, `crates/sh201-core/src/random.rs`, `docs/design/library.md`
**Scope:** S

### Checkpoint F: Randomizer complete
- [x] Every success criterion of `spec/SPEC-randomizer.md` is met, CI is green, and the owner approves the release. Done on 2026-12-21. The owner chose to release the randomizer together with the arpeggio pattern editor, once V2 is complete, so there is no release yet.

## Phase 7: Arpeggio pattern editor (V2)

Spec: `spec/SPEC-arp-seq-editor.md`, approved on 2026-12-21. Plan: `tasks/plan.md`, "V2: Arpeggio pattern editor".

### Task 36: Core: the pattern parameters and what a step means
**Description:** `crates/sh201-core/src/params/pattern.rs`: the 33 parameters of a pattern block (`original_note`, `step_01` to `step_32`, two nibbles each, 0–128), with Original Note shown as a note name or OFF. `Cell` (`Rest`, `On(velocity)`, `Tie`) with its raw values, marked HW-UNVERIFIED where the spec says so. `params::table` returns the table for every pattern block. The randomizer leaves the pattern parameters out of its sections.

**Status:** done (2026-12-21).
- **Shown as:** two new displays, `NoteOrOff` for Original Note and `Step` (REST, the velocity, TIE) for a step.
- **The randomizer:** its sections never held the patterns; only its tests' list of every parameter now leaves them out.
- **`out_of_range`** now also checks the patterns' values, up to 128. Only tests call it.

**Acceptance criteria:**
- [x] The table covers the 66 bytes exactly once (`check_table`), and 128 is stored as `08 00`.
- [x] 0 reads as Rest, 1–127 as On with that velocity, 128 as Tie, and back; Original Note 60 shows C4 and 128 OFF.
- [x] `Patch::new`, `out_of_range`, `.syx` import and the randomizer's tests still pass; the randomizer's sections hold no pattern parameter, and its 10,000-seed test still finds the patterns unchanged.

**Verification:**
- [x] `cargo test -p sh201-core`: 6 new tests (5 pattern, 1 random); the workspace has 384.

**Dependencies:** none
**Files:** `crates/sh201-core/src/params/pattern.rs`, `crates/sh201-core/src/params/mod.rs`, `crates/sh201-core/src/random.rs`
**Scope:** S

### Task 37: Core: the grid and its tools
**Description:** `crates/sh201-core/src/pattern.rs`: a `Grid` of 16 rows (Original Note and 32 cells) and End Step, read from and written into a `Patch`. Pure functions: clear, shift left and right (wrapping within steps 1–32), the four starting patterns, the random pattern (density, pitches, seed), whether a cell may be a Tie, the note an OFF row gets when a cell in it is turned on, and the room an Original Note has between the rows in use below and above it.

**Status:** done (2026-12-21).
- **Octave bass:** Note 2 gets C5, an octave above Note 1, instead of E4; the spec now says so.
- **Empty** turns every row OFF; Clear keeps the Original Notes.
- **Shift** keeps a Tie after its note, also when that brings it round to Step 1, so that left then right gives the grid back.
- **Ties in a random pattern** only take the place of a Rest after an On, so the share of On cells stays the density asked for.
- **A value above 128,** which the SH-201 does not send, reads as Rest or OFF.

**Acceptance criteria:**
- [x] Clear gives every cell Rest and keeps the Original Notes and End Step. Shifting left then right gives the grid back.
- [x] Each starting pattern gives the grid in the spec: its cells, its Original Notes (C4, E4, G4, C5, the rest OFF; C4 and C5 for octave bass) and its End Step; Empty keeps End Step.
- [x] A random pattern with a fixed seed is the same each time, stays within End Step and the chosen rows, has no Tie after a Rest, has velocities of 40–127, and over 1,000 seeds its share of On cells is within 5 points of the density asked for.
- [x] A cell may be a Tie only after an On or a Tie in the same row; an OFF row's first note is a semitone above the row in use below it, or C4.
- [x] Writing a grid into a patch changes only the pattern blocks and End Step.

**Verification:**
- [x] `cargo test -p sh201-core pattern`: 14 new tests; the workspace has 398.

**Dependencies:** Task 36
**Files:** `crates/sh201-core/src/pattern.rs`, `crates/sh201-core/src/lib.rs`
**Scope:** M

### Task 38: Backend: the patterns as parameters, the pattern history and its commands
**Description:** `Block::Pattern(PatternNote)`, named `pattern1` to `pattern16` for the frontend, so the mirror, `loaded`, `stepped`, `changed`, `set_param` and `differences` carry the patterns. In `PatchBoard`, a second history of (before, after) grids, at most 50, cleared where the randomizer's is. Commands:
- `pattern_set(note, index, value, gesture)`: a cell or an Original Note through `Session::set`; sets with the same gesture make one step;
- `pattern_tool`: clear, shift, a starting pattern or a random pattern, through `Session::step`, changing only the patterns and End Step of the current mirror;
- `pattern_undo`, `pattern_redo` and `pattern_history`.

The randomizer's Undo and Redo keep the current patterns.

**Status:** done (2026-12-21).
- **Names:** `Block` is (de)serialized by hand now, with the same names as before plus `pattern1` to `pattern16`. `Block::ALL` became `Block::all()`.
- **`src-tauri/src/pattern.rs` (new):** the tools as the frontend names them (`{kind: "start", pattern: "upAndDown"}`, `{kind: "random", density, pitches}` and so on), `PatternStep`, and the grid of the values the editor knows, so `pattern_set` never waits for the synth.
- **`History::last_mut`:** a drag adds to its own step, as long as nothing was undone since.
- **A `loaded` update** now has 724 values instead of 196: 36.7 KB of JSON, made in 1.4 ms in a debug build. The panel's side is measured in Task 39.

**Acceptance criteria:**
- [x] Against the emulator, `pattern_set` sends one DT1 of two bytes to the right address, and a drag of many sets with one gesture is one step.
- [x] A tool writes only the changed pattern blocks (and Arpeggio Common for End Step), and the emulator's temporary patch equals the result afterwards; a knob turned before the tool keeps its value.
- [x] Undo and Redo restore the grid; choosing another patch, WRITE, a restore, Listen and disconnecting clear the history. A restore clears it through the same `forget_steps` as the randomizer's, which its own test covers.
- [x] A random step's Undo keeps pattern edits made after it, and a pattern Undo keeps the random step's other values.
- [x] The time to publish a `loaded` update with the patterns is measured and noted; if the panel is visibly slower, the fallback in the plan is used.

**Verification:**
- [x] `cargo test -p sh201-editor`: 14 new tests (3 params, 5 pattern, 1 history, 5 commands); the workspace has 412.

**Dependencies:** Task 37
**Files:** `src-tauri/src/params.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/history.rs`
**Scope:** M

### Task 39: The PATTERN window: the grid, editing cells, and the keyboard
**Description:** `src/lib/Pattern.svelte` and `src/lib/pattern.ts`. The PATTERN button in the Arpeggio section (`src/lib/layout/settings.ts`) opens a modal window, disabled without a connection. The grid of 16 rows × 32 steps, Note 16 at the top, with steps after End Step dimmed. Each row's head shows its number and Original Note (a note name or OFF, changeable within its room); OFF rows are shaded. A click, a Shift-click and a drag edit a cell as the spec says, and so do the arrow keys, Space, Page Up and Down, + and −, and T. The grid has a roving focus, and every cell an accessible name. An End Step stepper. The grid follows the panel's values, so it shows changes from the synth and from Undo.

**Status:** done (2026-12-21). The owner tried it and approved Checkpoint G1.
- **Where:** the panel shows the window, as it holds the values; the PATTERN button sets `patternWindow.open`. The window shows its own edits at once, through the panel's new `show`, and the backend's answers keep it right.
- **Sending:** edits wait in a queue in which a value that changes again keeps only its newest, so a drag sends its newest velocity, as a knob does.
- **The grid** is worked out only while the window is open, so a knob dragged in the panel does not redraw 512 cells.
- **The Original Note's list** offers OFF and the notes within the row's room, and the row's own note if the synth sent one out of order.
- **Dialog** got a `full` size, up to 1040 px wide.
- **Not written first:** the Vitest tests were written together with `pattern.ts`, not before it.

**Acceptance criteria:**
- [x] The grid shows the temporary patch's 16 patterns as read.
- [x] A click turns a cell On at 100 or back to Rest; a drag changes the velocity and shows it; Shift-click makes a Tie only where one may go.
- [x] Turning on a cell in an OFF row gives the row its note first.
- [x] The keyboard alone can reach and edit every cell; each cell's name reads like "Note 3, step 5, On, velocity 100".

**Verification:**
- [x] Vitest for `pattern.ts`: 18 tests, a click, a Shift-click and a drag on each kind of cell, where a Tie may go, the keyboard's moves, and the accessible names; `patchBar.test.ts` counts the patterns as part of the patch. Vitest has 144.
- [x] `e2e/specs/pattern.e2e.js`: 7 tests, End Step, a click, the keyboard, a Shift-click, a drag and an Original Note, each held by the emulator. The whole suite: 12 specs green.
- [x] The owner tries it (Checkpoint G1).

**Dependencies:** Task 38
**Files:** `src/lib/Pattern.svelte`, `src/lib/pattern.ts`, `src/lib/pattern.test.ts`, `src/lib/layout/settings.ts`, `src/App.svelte`, `e2e/specs/pattern.e2e.js`
**Scope:** M

### Checkpoint G1
- [x] Cells can be edited with the mouse and the keyboard against the emulator. The owner tries it and approves the push. Done on 2026-12-21.

### Task 40: The window's tools: Clear, shift, starting patterns, random pattern, Undo and Redo
**Description:** In the window: Clear, shift left and right, a list of the four starting patterns, Random pattern with a density slider (10–100 %) and a pitches stepper (1–16), and Undo and Redo, disabled when there is nothing to undo or redo. Each tool shows that it is busy while it writes.

**Status:** done (2026-12-21).
- **The window:** Clear, ◀ Shift and Shift ▶; a list of the starting patterns with "Start from it"; Random pattern with its density (10–100 %, 50 % at first) and its number of notes (1–16, 4 at first); Undo, Redo and the number of steps to undo.
- **Taking turns:** a tool, Undo and Redo wait until the cell edits on their way are out. While one runs, the grid, the tools and Close wait.

**Acceptance criteria:**
- [x] Each tool changes the grid as the core says, and the emulator holds the result.
- [x] Each is one step for Undo and Redo; Undo brings the grid and End Step back. The 50-step limit is the history's own, tested in `history.rs`.
- [x] Undo and Redo are disabled when there is nothing to undo or redo, and the history is empty after another patch is chosen.

**Verification:**
- [x] Vitest for the tools' controls: 3 new tests; Vitest has 147. `e2e/specs/pattern.e2e.js`: 3 new tests, a starting pattern with Undo and Redo, a shift, Clear and a random pattern, and the history forgotten; the whole suite green.

**Dependencies:** Task 39
**Files:** `src/lib/Pattern.svelte`, `src/lib/pattern.ts`, `src/lib/pattern.test.ts`, `e2e/specs/pattern.e2e.js`
**Scope:** M

### Task 40b: A piano keyboard instead of the Original Note lists
**Description:** The owner's request while trying Checkpoint G2: a piano that scrolls on the left of the grid, instead of choosing each row's note from a list. The grid becomes a piano roll of 128 pitches; the editor lays out the synth's 16 rows itself (spec, "From pitches to the synth's rows").

**Status:** done (2026-12-29). The owner tried it and approved Checkpoint G2.
- **Laying out the rows** is `setCell` in `pattern.ts`. Up to two values go live as before; more go as one step through the new tool `{kind: "edits", edits}`, which refuses edits outside the grid.
- **The queue** keeps the order of all edits and only replaces a drag's last velocity, as rows may move in between.
- **`PatternRow.svelte` (new):** one component per key, so only the rows that change are drawn again.
- **A random pattern** gave rows with the same Original Note the same pitch, as in a blank patch of the emulator; now each gets a pitch of its own.

**Acceptance criteria:**
- [x] The piano shows every MIDI note, scrolls, and opens at the pattern's notes or at C4.
- [x] A click next to a key adds or removes the note, and the rows in the emulator stay in rising order; a 17th pitch is refused.
- [x] Adding or removing a pitch is one step for Undo, and leaves the other pitches' steps as they were.
- [x] The keyboard alone can reach and edit every cell; each cell's name reads like "E4, step 5, On, velocity 100".

**Verification:**
- [x] Vitest: 25 tests in `pattern.test.ts`. Rust: 2 new tests for the edits and 1 for the random pattern. `e2e/specs/pattern.e2e.js`: 10 tests, among them a pitch that comes between two others and goes again.

**Dependencies:** Task 40
**Files:** `src/lib/pattern.ts`, `src/lib/pattern.test.ts`, `src/lib/Pattern.svelte`, `src/lib/PatternRow.svelte`, `src-tauri/src/pattern.rs`, `crates/sh201-core/src/pattern.rs`, `e2e/specs/pattern.e2e.js`
**Scope:** M

### Task 40c: Random pitches from a scale
**Description:** The owner noticed that Random pattern changed the steps but kept the pitches. It now chooses the pitches too: from a scale with a root, over 1 to 4 octaves, or the pitches that play now with "keep my notes" (spec, "Random pattern").

**Status:** done (2026-12-29). The owner tried it and approved Checkpoint G2.
- **In the core:** `Recipe` and `Scale` in `pattern.rs`. `room` and `first_note` are gone, as nothing used them any more. This replaces Task 40b's change to the random pattern.
- **In the window:** the root (C), the scale (minor pentatonic), octaves (2) and "keep my notes" (off), with their first values.

**Acceptance criteria:**
- [x] The pitches are new each time, within the scale and the range, in rising order, with the lowest root among them.
- [x] "Keep my notes" keeps every pitch that plays, and only the steps change.
- [x] Values outside their ranges are refused by the backend.

**Verification:**
- [x] Rust: 4 new tests in the core, and the backend's tests for the new values. Vitest: the tool's test covers them. `e2e/specs/pattern.e2e.js`: 1 new test, D major with 6 notes, and the same notes kept.

**Dependencies:** Task 40b
**Files:** `crates/sh201-core/src/pattern.rs`, `src-tauri/src/pattern.rs`, `src/lib/pattern.ts`, `src/lib/Pattern.svelte`, `e2e/specs/pattern.e2e.js`
**Scope:** S

### Checkpoint G2
- [x] Everything works against the emulator, and CI is green. The owner tries it and approves the push. Approved on 2026-12-29, with the piano keyboard and the random pitches.

### Task 41: The owner's check on the SH-201
**Description:** With a Windows build, the owner opens PATTERN on a patch with an arpeggio style, lets the arpeggiator run (Hold), and listens while editing cells, setting a Tie, changing a velocity and an Original Note, and applying a starting pattern and Undo (spec, Open Questions 1 and 2). It writes only to the temporary patch. Then the README and the user docs name the pattern editor.

**Status:** done (2026-12-29). The owner found all seven steps good; see `docs/hardware-findings.md`. The setup guides do not describe the windows of the editor, so only the README names it.

**Acceptance criteria:**
- [x] The SH-201 plays single-cell changes at once, or the fallback (whole blocks) is built.
- [x] Rest, On, Tie, other velocities and Original Note sound as the spec says, or the meanings change after asking the owner.
- [x] The results are in `docs/hardware-findings.md`, and the HW-UNVERIFIED markers go or stay accordingly, also Listen's in `docs/design/library.md`.

**Verification:**
- [x] The owner's report.

**Dependencies:** Checkpoint G2
**Files:** `docs/hardware-findings.md`, `docs/design/library.md`, `crates/sh201-core/src/params/pattern.rs`, `README.md`
**Scope:** S

### Checkpoint G: V2 complete
- [x] Every success criterion of `spec/SPEC-arp-seq-editor.md` is met, CI is green, and the owner decides on the V2 release (version 0.2.0). Done on 2026-12-29: the owner approved the release after a test installer (run 52617473069). The tag `v0.2.0` built the files (run 52619319983), they matched `SHA256SUMS` and their attestations, and the release was published.

## Phase 8: The audio trial (V3)

Specs: `spec/SPEC-audio-bridge.md` and `spec/SPEC-daw-driver.md`, approved on 2026-12-29. Plan: `tasks/plan.md`, "V3: USB audio on Windows". Tasks 44 and later are worked out further at the checkpoint before them, because the trial can change them.

### Task 42: The trial program: the sound over WinUSB
**Description:** `crates/usb-audio` (new): the packets, the samples, and a `sys` module over WinUSB's isochronous functions, with a program `examples/trial.rs` that opens the SH-201 itself. Its commands:
- `info`: the interfaces, the endpoints and their sizes, without starting a stream;
- `receive`: sound from the synth into a WAV file;
- `send`: a tone of 440 Hz at −20 dBFS to the synth, faded in and out, only with `--yes-send`;
- `both`: receive, and send as many samples as arrive, with silence or the tone;
- `--midi`: meanwhile reads the temporary patch every few seconds, and compares it with the first reading.

**Status:** built on 2026-12-29, not yet tried on the SH-201.
- **Files:** the streams are in `src/sys/iso.rs`; the program's rules and its tone are tested on every platform.
- **`--busy`** was added: it keeps every processor at work, for Task 43.
- **Where the tone is found again:** `receive` and `both` report the level of 440 Hz in the synth's sound, which answers whether the PC's sound comes back.

Each reports the packets, their lengths, the missing and late ones, the longest wait, and the measured sample rate.

**Acceptance criteria:**
- [x] A test of the packets' lengths: 441 samples per 10 packets, without drift over a simulated day.
- [x] 24-bit samples go to and from bytes unchanged, also the smallest and the largest.
- [x] The offset in a packet's result is counted from its own transfer, and a result outside the buffer is refused.
- [x] Without `--yes-send`, nothing but silence can reach the synth's outputs.
- [ ] Every end, also Ctrl+C and an unplugged synth, stops the streams and sets both interfaces back to alternate setting 0.

**Verification:**
- [x] `cargo test -p usb-audio`: 15 new tests; the workspace has 431. The Windows build and its Clippy pass.

**Dependencies:** none. The owner approved `windows-sys` and unsafe code in `usb-audio` on 2026-12-29
**Files:** `crates/usb-audio/`, `Cargo.toml`
**Scope:** M

### Task 43: The trial on the SH-201, with the owner
**Description:** On the owner's PC, with the editor closed: `info`, a minute of `receive` while the owner plays, then, after the owner's approval at that moment and with the volume down, a minute of `send` and of `both --midi`. `both` is repeated with 2, 3, 4, 6 and 8 ms waiting to be sent, and once while the PC is busy. The owner asked for runs of a minute (2026-12-31); one longer run with silence, unattended, looks for rare dropouts.

**Acceptance criteria:**
- [x] The four questions of `spec/SPEC-audio-bridge.md` have an answer, also whether the PC's sound comes back, with a patch with and without EXT IN.
- [x] The smallest margin for sending without dropouts is known, from the short runs and the longer one.
- [x] Afterwards the editor connects as before.
- [x] The results are in `docs/hardware-findings.md`, without the owner's recordings or patch names.

**Verification:**
- [x] The program's reports, the WAV file, and what the owner hears.

**Dependencies:** Task 42
**Files:** `docs/hardware-findings.md`, both specs
**Scope:** S

### Checkpoint H1
- [x] The owner decides how MIDI and audio share the connection, and whether both directions go on. Done on 2026-12-31: a WinUSB layer of our own. Both directions work, so both go on.

## Phase 9: The audio bridge (V3)

### Task 44: One connection for MIDI and audio
**Description:** V1's USB transport and the sound use one open SH-201, through the WinUSB layer of the trial (the owner's choice, 2026-12-31). `NusbPipe` is the only part of V1 that uses `nusb`; a pipe over the new layer takes its place, and `nusb` goes once nothing uses it.

What the trial taught:
- MIDI needs several reads waiting, or a thread with a high priority: with one read at normal priority, a busy PC lost packets.
- Selecting an alternate setting can fail with "busy" (Windows error 170) while MIDI is in use, so it is asked again.

**Acceptance criteria:**
- [x] V1's transport tests pass unchanged.
- [x] On the synth, a backup and a restore give identical data, with and without sound.
- [x] The owner's check of the editor: it connects, edits live, and reports it when the cable is pulled out.

**Dependencies:** Checkpoint H1
**Scope:** M

### Task 45: The streams, and sound from the emulator
**Description:** The trial's streams become a part the editor and the driver can use: start, stop, counters, and carrying on after a dropout. The emulator gives a test tone with a clock that can run fast or slow.

**Acceptance criteria:**
- [x] With a simulated device: missing packets become silence of the same length, a late thread is caught up, and unplugging ends the stream with an error.

**Dependencies:** Task 44
**Scope:** M

### Task 46: The converter that follows two clocks
**Description:** `crates/audio-bridge` (new): the buffer between two clocks, the converter that follows their difference, and the buffer that grows after a dropout. `rubato` and a small converter of our own are compared first, for noise, latency and time.

Compared on 2026-12-31, from 44.1 to 48 kHz at 100 ppm off, in blocks of 44 frames, on the owner's PC in WSL. Level and noise are in dB against the sine:

| Converter | Noise, 1 to 15 kHz | Level at 18 kHz | Level at 20 kHz | Delay | Time per second of sound |
|---|---|---|---|---|---|
| `rubato` 5.2, 64 points, cubic | -139 | -10.9 | -44.8 | 0.7 ms | 2.1 ms |
| `rubato` 5.2, 128 points, cubic | -137 | 0.0 | -10.3 | 1.4 ms | 2.4 ms |
| Our own, 64 points, linear | -105 | 0.0 | 0.0 | 0.75 ms | 2.5 ms |
| Our own, 128 points, linear | -111 | 0.0 | 0.0 | 1.5 ms | 4.3 ms |

`rubato` chose its own cutoff here, which can be set higher. The owner chose `rubato`. With 64 points, the Blackman-Harris window and a cutoff of 0.97, it is within 0.3 dB up to 20 kHz, with the noise below -110 dB and a delay of 0.7 ms. Without its FFT part it brings seven packages, itself included, all under MIT, Apache-2.0 or 0BSD.

**Acceptance criteria:**
- [x] The simulated clocks of the spec: up to 200 ppm off for a simulated hour, without an empty or overfull buffer, and a sine that stays within the noise limit set here: -95 dB in parts of 10 ms, and a pitch within 30 millionths.

**Dependencies:** Task 45, the owner's choice of the converter
**Scope:** M

### Task 47: The PC's sound devices, and synth to PC
**Description:** The list of devices, Windows' default device and its changes, the shortest period, and the sound from the synth to the device.

**Acceptance criteria:**
- [x] With simulated devices: choosing, a missing device, a new default device, and a device that goes away.
- [x] On the owner's PC: the synth is heard, and the latency is measured: 10.6 ms up to and including the device's buffer.

**Dependencies:** Task 46, the owner's choice of the library
**Scope:** M

### Task 48: Recording to WAV
**Description:** The recording as the spec describes it, on a thread of its own.

**Acceptance criteria:**
- [x] A recording of the emulator reads back sample for sample; a file cut off at any moment is playable; past 4 GB it goes on in a next file without a gap; a full disk ends it with a message.

**Dependencies:** Task 45
**Scope:** S

### Task 49: Mock-ups of the AUDIO section
**Description:** Two or three places and shapes for the section, in the panel's style, as pictures.

**Acceptance criteria:**
- [x] The owner chooses one, and `docs/design/panel.md` describes it: an area under PATCH, and a strip under the top bar while that area is out of view.

**Dependencies:** none
**Scope:** S

### Task 50: The AUDIO section: TO PC and REC
**Description:** The backend's commands, settings and meters, and the section with TO PC, REC and the status.

**Acceptance criteria:**
- [x] The smoke test with the emulator: on, the meter moves, record, stop, and a file is there.
- [x] The choice is remembered, and the sound starts with the connection. The keyboard reaches everything, with accessible names.
- [x] Backup, restore, RANDOM and PATTERN pass their tests during sound.

**Dependencies:** Tasks 47, 48 and 49
**Scope:** M

### Checkpoint H2
- [x] The synth plays through the PC and is recorded, on the owner's synth. The owner tried it and approved the push on 2027-01-01.

### Task 51: PC to synth, and the rules against feedback
**Description:** The sound of an input device, or of everything except the editor, to the synth, and TO SYNTH in the section. At first the list held the output devices; the owner changed it on 2027-01-01.

**Acceptance criteria:**
- [x] Every refused pair of devices in the spec is refused, also when the default device changes.
- [x] When nothing plays, the synth gets silence without a dropout.
- [x] The owner heard it on the synth, and approved the push on 2027-01-01.

**Dependencies:** Checkpoint H2
**Scope:** M

### Task 52: The owner's check of the audio bridge, and its guide
**Description:** Longer use of the editor with sound in both directions, the latency, and `docs/setup-windows.md`.

**Acceptance criteria:**
- [x] The results are in `docs/hardware-findings.md`, and the owner approved the guide on 2027-01-01.

**Dependencies:** Task 51
**Scope:** S

### Checkpoint H: Audio bridge complete
- [x] Every success criterion of `spec/SPEC-audio-bridge.md` is met.

## Phase 10: MIDI for the DAW (V3)

### Task 53: What passes, and Windows' own loopback
**Description:** First a check on the owner's PC that `midir` sees Windows' built-in loopback. Then `crates/midi-bridge` (new) with the rules for what passes.

**Acceptance criteria:**
- [x] The check's answer is in the spec, with how a user switches the loopback on.
- [x] Notes, controllers, pitch bend, aftertouch, program changes and clock pass in both directions; SysEx does not.

**Dependencies:** none
**Scope:** S

### Task 54: MIDI for the DAW in the editor
**Description:** The port in the settings, and passing MIDI while the editor has the synth.

**Acceptance criteria:**
- [ ] The clock passes too, which both transports leave out until now.
- [ ] With the emulator: a note from the port reaches the synth and the other way round, a controller also moves the knob, and a backup is not disturbed.

**Dependencies:** Tasks 44 and 53
**Scope:** M

## Phase 11: The DAW driver (V3)

### Task 55: The driver loads: the interface with the DAW, and a test host
**Description:** `crates/daw-driver` (new, GPL-3.0-only): the DLL with the interface written out in Rust, and a test host that loads it without registering it.

**Acceptance criteria:**
- [ ] The host loads it, asks its name, channels, sample rate and buffer sizes, and unloads it, a hundred times, in CI.
- [ ] The layout of every shared structure is checked when compiling. An error inside never leaves the DLL.

**Dependencies:** Task 45
**Scope:** M

### Task 56: The driver plays and records
**Description:** The buffers, starting and stopping, the positions and latencies, and unplugging.

**Acceptance criteria:**
- [ ] What the host records equals what the emulator sent, and what it plays equals what the emulator got, at every buffer size.

**Dependencies:** Task 55
**Scope:** M

### Task 57: The synth passes between the editor and the DAW
**Description:** The rules of the spec under "Who has the synth", in both programs.

**Acceptance criteria:**
- [ ] A test of every case: the editor idle, the editor busy, the DAW letting go, the DAW crashing, and the editor starting later.

**Dependencies:** Tasks 50 and 56
**Scope:** M

### Task 58: MIDI and the settings window in the driver
**Description:** `midi-bridge` in the driver, and its window with the state, the dropouts, the margin and the MIDI port.

**Acceptance criteria:**
- [ ] The host gets notes from the emulator and sends them, during sound. The window opens and closes without a dropout.

**Dependencies:** Tasks 54 and 57
**Scope:** M

### Task 59: The driver in the installer
**Description:** Registering, updating and removing the driver, and both licences in the installer.

**Acceptance criteria:**
- [ ] Installing, updating while a DAW runs, and removing, each tried on Windows, leave no registration that does not work.

**Dependencies:** Task 56
**Scope:** S

### Task 60: The owner's check with two programs, and the guide
**Description:** Adobe Audition for the sound, and a DAW with MIDI that the owner chooses first, as Audition has no MIDI. Then the part about DAWs in `docs/setup-windows.md`, with how Windows' MIDI loopback is made and kept after a restart. The owner chose REAPER for the MIDI on 2027-01-01.

**Acceptance criteria:**
- [ ] The driver's success criteria in `spec/SPEC-daw-driver.md`, with the results in `docs/hardware-findings.md`.

**Dependencies:** Tasks 58 and 59
**Scope:** S

### Checkpoint I: V3 complete
- [ ] Every success criterion of both specs is met, CI is green, and the owner decides on the release of 0.3.0.
