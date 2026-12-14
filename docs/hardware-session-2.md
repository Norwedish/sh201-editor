# Hardware session 2: USB on Windows, ALSA on Linux

**Goal:** Task 15 in `tasks/todo.md`:
- **Windows:** bind WinUSB by hand, following the approved design (`docs/design/winusb-setup.md`). Then compare the two USB crates, `nusb` and `rusb`, check exclusive access, and undo the binding.
- **Laptop:** the native Linux discovery and audio test moved from session 1, the `midir` backend over ALSA, and a disconnect test.
- **Both:** the panel checks that are still open: CC 83, the lower-tone CCs, Transmit Edit Data, and the unclear points in Roland's PDF.

**Time:** about 2 hours. Part A and Part B can be done on different days.

**Safety:**
- **Nothing is written to the synth's memory.** The tools send only Identity Requests and RQ1 data requests, which are read requests, and otherwise listen. For the panel checks you change settings on the panel yourself, and the tools only read them. A restore, which does write, is tested later at Checkpoint C, with separate approval.
- **One change on Windows:** Windows' own WinUSB driver is bound to the SH-201 for one USB port, and undone at the end of Part A. Secure Boot and Memory Integrity stay on.
- **Your patch data stays local.** Everything lands in `captures/`, which git ignores.
- **Your Debian WSL distro is never used.** Never run `wsl --shutdown`.

## What you need

- The SH-201, its power supply and the USB cable. Plug it straight into a USB port, not into a hub.
- The laptop with Zorin OS, and headphones or speakers on the SH-201 for the audio test.
- The SH-201 Owner's Manual, for the panel steps.

## Before the session (once)

1. **Windows:** nothing to install. The spike is ready at `captures\session-2-kit\spike.exe`. To rebuild it in WSL:

   ```bash
   cargo build --release -p usb-transport --example spike --target x86_64-pc-windows-gnu
   ```

   That needs `rustup target add x86_64-pc-windows-gnu` and the package `gcc-mingw-w64-x86-64`.
2. **Laptop:** update the repository, install Rust and the build tools, and compile everything once so the session does not wait for it:

   ```bash
   cd sh201-editor && git pull
   sudo apt install build-essential pkg-config libasound2-dev
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   cargo build -p midi-transport --examples --tests
   ```

## Part A: Windows 11 (about 75 minutes, together)

Claude runs the spike commands. Each command prints its results; nothing is sent except the read requests.

1. **Security settings:** check that Secure Boot and Memory Integrity are on. Claude reads both without administrator rights.
2. **Connect** the SH-201 to the PC and switch it on. If it is still attached to WSL, detach it first: `usbipd detach --hardware-id 0582:00ad`. Device Manager shows "SH-201" with a yellow warning: no driver, code 28.
3. **Bind WinUSB by hand** (the manual route of the design):
   1. Device Manager → right-click **SH-201** → **Update driver**.
   2. **Browse my computer for drivers** → **Let me pick from a list of available drivers on my computer**.
   3. Choose **Universal Serial Bus devices** → **Next**.
   4. Choose **WinUsb Device** as manufacturer and model → **Next**.
   5. Windows warns that it cannot verify that the driver is compatible. That is expected → **Yes**.
   6. The SH-201 now appears under "Universal Serial Bus devices", without a warning.

   If "Universal Serial Bus devices" or "WinUsb Device" is missing from the list, stop here and note what the list shows: the design assumes it is there.
4. **Crate comparison** (Claude runs these):

   ```powershell
   $spike = '.\captures\session-2-kit\spike.exe'
   $reference = 'captures\20261213-221434-linux\backup\user-01.syx'
   & $spike list
   foreach ($lib in 'nusb', 'rusb') {
     foreach ($alt in 0, 1) {
       & $spike identity --lib $lib --alt $alt
       & $spike read --lib $lib --alt $alt --patch 1 --compare $reference
     }
   }
   ```

   This records the opening time, the reply times, the packet headers (the CINs the SH-201 sends), and whether patch A-1 is byte-identical to the session 1 backup. Alt 0 reads through the bulk endpoint, alt 1 through the interrupt endpoint that Linux uses. If patch A-1 was edited and saved since session 1, a difference is expected.
5. **Exclusive access:** in one terminal `& $spike hold --seconds 20`, and within those 20 seconds `& $spike identity` in a second terminal. Note the error the second one reports.
6. **Panel checks** (about 30 minutes):
   - **CC 83:** run `& $spike monitor --seconds 20` and move only the upper tone's filter-envelope decay slider. The output names every CC.
   - **Lower-tone CCs:** make the lower tone the one the panel edits (see the Owner's Manual), run `& $spike monitor --seconds 30`, and turn the filter cutoff, resonance and a few other knobs. The manual says CC 102–119; the output shows what the SH-201 really sends.
   - **Transmit Edit Data:** run `& $spike system` and note offset `0x11`. Turn Transmit Edit Data on in the system settings and run `& $spike system` again to confirm. Then run `& $spike monitor --seconds 30` and press the waveform buttons and change a few settings that have no CC. Afterwards, set Transmit Edit Data back the way you want it.
   - **Patch selection:** run `& $spike monitor --seconds 30` and select a few user and preset patches on the panel. If the SH-201 sends Bank Select and Program Change, this shows their numbering.
   - **Unclear points in the PDF:** for each item, run `& $spike temporary`, change one thing on the panel, run it again, and note what the display shows. Claude compares the raw values:
     - LFO tempo sync: switch it on for one LFO;
     - delay feedback: set a few values that the display shows, such as −50, 0 and +50;
     - D Beam assign: select three or four targets, in panel order.
7. **Undo the binding by hand:**
   1. Device Manager → **View** → **Show hidden devices**.
   2. Under "Universal Serial Bus devices", right-click every **SH-201** → **Uninstall device**. If the dialog offers to remove the driver, leave that unticked: WinUSB belongs to Windows.
   3. **Action** → **Scan for hardware changes**. The SH-201 is back with the yellow warning, code 28. If it does not appear, scan again or plug the cable in again. Claude checks this.

## Part B: laptop with Zorin OS (about 30 minutes, on your own)

Add `2>&1 | tee -a captures/session-2-laptop.txt` to each command, so the output is saved.

1. Connect the SH-201 to the laptop and switch it on.
2. **Discovery, backup and audio test** (moved from session 1). Turn the SH-201's volume down before the test tone plays:

   ```bash
   sudo bash tools/hw-discovery.sh --backup --audio-test
   ```

3. **The `midir` backend:**

   ```bash
   cargo test -p midi-transport -- --ignored
   cargo run -p midi-transport --example midi_check -- ports
   cargo run -p midi-transport --example midi_check -- backup --compare captures/<newest>-linux/backup
   ```

   The last command reads all 32 patches through `midir` and compares them with the backup that step 2 just made with `amidi`.
4. **Disconnect test:** run the command below and unplug the SH-201's USB cable while it listens. It must report "Disconnected" instead of crashing.

   ```bash
   cargo run -p midi-transport --example midi_check -- monitor --seconds 60
   ```

5. Copy the newest `captures/<date>-linux/` folder and `captures/session-2-laptop.txt` to the `captures/` folder on your PC, using a USB stick, a network share or a cloud folder. They contain your patch backup, so keep them private.

## Undo

- **Windows:** Part A step 7 undoes the WinUSB binding. The kit in `captures\session-2-kit` can be deleted.
- **Laptop:** nothing changes, except Rust and the packages installed before the session. `rustup self uninstall` removes Rust.

## Afterwards

The results go into `docs/hardware-findings.md`. The crate choice goes into the spec, the parameter tables are corrected where needed, and Task 15 is ticked off.
