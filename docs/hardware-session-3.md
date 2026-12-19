# Hardware session 3: V1 acceptance

> **Not held.** On 2026-12-19 the owner accepted V1 on the strength of the earlier checks. The results and what stays unverified are in `docs/hardware-findings.md`, "2026-12-19: V1 acceptance". This plan stays for when someone tests the leftovers.

**Goal:** Task 28 in `tasks/todo.md`: check the spec's success criteria with the files that users get, and close what earlier tasks left for this session.
- **Windows (Part A):** the installer, USB through WinUSB, a backup and restore that must stay byte-identical across a power cycle, listening to a library patch, the lower tone's and OSC 2's knobs, and **More about this**.
- **Laptop (Part B):** the AppImage, USB through ALSA, and a backup that must match Windows'.

**The owner's choices (2026-12-19):**
- **The build:** a test build of the release workflow, so the session tests what a release gives users.
- **Through the editor only:** no new measurements with the CLI tools. Write gaps below 20 ms over WinUSB stay unmeasured, because 20 ms works.
- **DIN MIDI:** no interface is available, so its hardware test stays open, as the spec allows.

**Time:** about 75 minutes on Windows and 30 minutes on the laptop. The parts can be done on different days.

**Safety:**
- **Writes:** step A4 restores your own backup to the 32 user slots, and step A5 writes one patch to the temporary patch. Each write starts from the editor, after its own confirmation, and Claude asks for your approval first.
- **Windows:** the installer changes nothing about USB, because the SH-201's port already runs WinUSB. Secure Boot and Memory Integrity stay on.
- **Your patch data stays local:** backups stay in `Documents\SH-201 Editor\Backups` and on the laptop. Only their checksums are compared, never their contents.
- **WSL:** your Debian WSL distro is never used. Never run `wsl --shutdown`.

## What you need

- The SH-201, its power supply and the USB cable, plugged straight into a USB port.
- Headphones or speakers on the SH-201, for step A5.
- The laptop with Zorin OS, for Part B.
- The SH-201 Owner's Manual, for choosing the lower tone and OSC 2 on the panel (step A6).

## Before the session (Claude)

1. **Test build:** start the release workflow on `main` (`gh workflow run release.yml`), wait for it, and download both artifacts into `captures\session-3-kit\`:
   - `sh201-editor_<version>_x64-setup.exe`;
   - `sh201-editor_<version>_amd64.AppImage` and `sh201-editor_<version>_amd64.deb`.

   This also checks the success criterion "CI builds the installers and the AppImage".
2. **Laptop:** if it is reachable over SSH again, copy the AppImage to `~/Downloads`. If not, you copy it in step B1.

## Part A: Windows 11 (about 75 minutes, together)

1. **Security settings:** Claude reads Secure Boot and Memory Integrity without administrator rights. Both must be on.
2. **Install:** run the installer from `captures\session-3-kit`.
   - SmartScreen warns, because the files are not signed: **More info** → **Run anyway**.
   - It installs after a UAC prompt. It asks nothing about USB, as the SH-201's port already runs WinUSB.
3. **Connect:** start **SH-201 Editor** from the Start menu, choose **SH-201 (USB)** and **Connect**. The editor says "Connected" and shows the synth's current patch.
4. **Backup, restore, power cycle, backup:**
   1. **BACKUP** → **Back up now**. Note the file name ("backup 1").
   2. Choose backup 1 in the list, keep all 32 slots ticked, and **Restore 32 patches…**. After Claude's question and your approval, confirm. Every slot must read back as written.
   3. Switch the SH-201 off, wait five seconds, and switch it on. The editor reports the lost connection; choose **Connect** again.
   4. **Back up now** again ("backup 2").
   5. Claude compares the two files' checksums. They must be the same: the restore wrote back exactly what was there, and the synth kept it when switched off.
5. **Listening through the temporary patch:**
   1. On the synth, choose a user patch that sounds clearly different from the next one. **LIBRARY** → **Save current patch**.
   2. On the synth, choose another patch.
   3. In the library, choose the saved patch → **Listen**. After Claude's question and your approval, the editor writes it to the temporary patch.
   4. Play a few notes. The synth must sound like the saved patch, and the panel must show its name and values. The synth's display still shows the other patch's slot.
   5. Choose a patch on the synth again, to leave the temporary patch. No user slot changes. You can delete the library entry afterwards, or keep it.
6. **The lower tone's and OSC 2's knobs:** watch the editor while you turn the knobs on the synth.
   1. Make the lower tone the one the panel edits (see the Owner's Manual). Turn **KEY FOLLOW**, **PITCH** and **DETUNE** from one end to the other and back to the middle. The editor's LOWER controls must follow, reach both ends, and show 0 in the middle.
   2. Choose OSC 2 of the upper tone, and do the same with **PITCH** and **DETUNE**.
   3. Choose the patch on the synth again to undo the changes, or keep them, as you like.
7. **More about this:**
   1. Unplug the SH-201's USB cable, and choose **Connect**. The editor says "No SH-201 found on USB", with **More about this**.
   2. Choose **More about this**. The browser must open `setup-windows.md` on GitHub, scrolled to the section "No SH-201 found on USB".
   3. Plug the cable in again and connect.
8. **Keep or remove:** keep the editor installed, or uninstall it. If you uninstall it, answer **No** to the undo question to keep WinUSB for the next time.

## Part B: laptop with Zorin OS (about 30 minutes, on your own)

1. **The AppImage:** copy it from `captures\session-3-kit` to the laptop, for example with a USB stick, unless Claude already did.
2. **Start it** in a terminal, in its folder:

   ```bash
   chmod +x sh201-editor_*_amd64.AppImage
   ./sh201-editor_*_amd64.AppImage
   ```

   If it does not start, or its window stays empty, note the exact message. Then try the advice in `docs/setup-linux.md` ("The AppImage does not start" and the empty window).
3. **Connect:** choose the SH-201's MIDI port, such as **SH-201:SH-201 MIDI 1 20:0**, and **Connect**.
4. **Live editing:** turn a few knobs in the editor while playing, and a few on the synth. Both directions must work.
5. **Backup:** **BACKUP** → **Back up now**. Then, in a terminal:

   ```bash
   sha256sum ~/Documents/"SH-201 Editor"/Backups/*.syx
   ```

   Send Claude the line of the new file, or a photo of it. It must match the checksum of backup 2 from step A4, if no patch was changed in between.
6. **Report:** for each step, "ok" or what happened, with the exact text of any message.

## The success criteria

What the session adds to each criterion of `spec/SPEC.md`. The results table in `docs/hardware-findings.md` gets one row per criterion afterwards.

| Criterion | Checked before | This session |
|---|---|---|
| Checksum and codec tests on all examples from the Roland PDF | CI, on every push | — |
| The emulator answers RQ1 for the 32 user patches and the temporary patch | CI, on every push | — |
| Backup and restore are byte-identical, on the emulator and on hardware | Emulator: CI. Hardware: the CLI tools over WinUSB and ALSA (session 2, part C) | Through the editor, across a power cycle (A4), and Linux's backup against Windows' (B5) |
| A knob in the UI sends the correct DT1 (emulator) | CI, on every push | — |
| Windows 11 with Secure Boot and Memory Integrity on connects over WinUSB | Session 2, and the installer of 2026-12-17 | With the test build (A1–A3) |
| Linux (Zorin OS) connects over USB without extra drivers | The deb on 2026-12-17 | With the AppImage (B2–B3) |
| DIN MIDI: automated tests on both platforms; hardware when an interface is available | The loopback and midir tests in CI | Stays open: no interface (the owner, 2026-12-19) |
| `docs/hardware-findings.md` has session 1's dump, driver status and measurements | Session 1 | — |
| CI builds the installers and the AppImage | The test build of 2026-12-16 | The test build of this session |

## Left from earlier tasks

| What | Where it is marked | This session |
|---|---|---|
| Listening through the temporary patch (Task 25) | `docs/design/library.md` | A5 |
| The AppImage on the laptop (Task 26) | `tasks/todo.md`, `docs/setup-linux.md` | B2 |
| **More about this** on Windows: does the browser get the part after `#`? (Task 27) | `src-tauri/src/guide.rs` | A7 |
| The lower tone's KEY FOLLOW, PITCH and DETUNE CCs | `crates/sh201-core/src/cc.rs` | A6 |
| OSC 2's and the lower tone's CC steps, like the upper tone's | `crates/sh201-core/src/cc.rs`, `docs/hardware-findings.md` | A6, by eye: both ends and 0 in the middle |
| Whether a DT1 to a user slot is stored at once, without WRITE | `crates/sh201-emulator/src/lib.rs` | A4. The WRITE of 2026-12-16 already suggests it: the backup that evening held the new USER D-4 |
| Write gaps below 20 ms over WinUSB | `src-tauri/src/session.rs` | Stays open (the owner's choice) |
| The SH-201's receive limit | `crates/sh201-emulator/src/lib.rs`, `crates/midi-transport/tests/backup_restore.rs` | Stays open: the restores' 40 ms works |
| DIN MIDI on hardware | `docs/setup-windows.md`, `docs/setup-linux.md` | Stays open: no interface |

Already answered, so only its marker goes afterwards: the SetupAPI sequence of the WinUSB setup (`docs/design/winusb-setup.md`), tested with the helper in session 2, part C.

## Afterwards

- **Results:** the results table and the findings go into `docs/hardware-findings.md`, with the owner's sign-off.
- **Markers:** the `HW-UNVERIFIED` markers that the session answers go, and so do the guides' "Not tested on hardware yet" notes for the AppImage.
- **Tasks:** Task 28 is ticked off when every criterion is checked off or recorded with its reason. Then come the code signing research and the first release (Checkpoint E).
