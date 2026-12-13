# Hardware session 1: discovery (read-only)

**Goal:** find out how Windows 11 and Linux see the SH-201 over USB, so the transport design rests on facts instead of assumptions (Task 2 in `tasks/todo.md`).

**Time:** about an hour.

**Safety:**
- **Nothing is written to the synth.** The scripts send only a MIDI Identity Request and Roland RQ1 data requests, which are read requests. A built-in guard refuses every other message. You can check the guard yourself with `bash tools/hw-discovery.sh --self-test`.
- **Your patch backup stays local.** It lands in `captures/`, which git ignores. Do not share that folder publicly.
- **Your Debian WSL distro is never used.** All WSL 2 distros share one kernel, so never run `wsl --shutdown` during this session: it would also stop your Debian project.

## What you need

- The SH-201 and its power supply.
- A USB cable from the computer to the SH-201's USB port. The SH-201 end is type B, the "printer cable" kind. Plug it straight into the computer, not into a hub. If it misbehaves on a USB 3 port, try a USB 2 port.
- Headphones or speakers on the SH-201's output, for the audio test.
- The laptop with Zorin OS.
- No MIDI interface or DIN cables.

## Before the session (once)

1. **Windows:** install usbipd-win from a terminal **run as administrator**:

   ```powershell
   winget install --interactive --exact dorssel.usbipd-win
   ```

   Restart Windows if the installer asks for it.
2. **WSL:** you need a separate `Ubuntu-26.04` distro with usbutils and alsa-utils. Skip this step if it is already set up.

   ```powershell
   wsl --install -d Ubuntu-26.04
   wsl -d Ubuntu-26.04 -u root -e apt-get install -y usbutils alsa-utils
   ```
3. **Laptop:** get the repository and check the tools.

   ```bash
   git clone https://github.com/Norwedish/sh201-editor.git
   cd sh201-editor
   bash tools/hw-discovery.sh --self-test
   lsusb --version && amidi --version
   ```

   If `git`, `lsusb` or `amidi` is missing, install it with `sudo apt install git usbutils alsa-utils`.

## Part A: Windows 11 (5 minutes)

1. Connect the SH-201 and switch it on. Windows will not find a driver, and that is expected. Do not install Roland's driver.
2. In the project folder, run:

   ```powershell
   pwsh tools/hw-discovery.ps1
   ```

3. The report is saved in `captures/<date>-windows/`.

## Part B: WSL 2 (15 minutes)

1. Open a terminal with `wsl -d Ubuntu-26.04` and leave it open. That keeps WSL running.
2. In a terminal **run as administrator**, find the SH-201 and share it. Note the BUSID of the device with VID:PID `0582:00ad`.

   ```powershell
   usbipd list
   usbipd bind --busid <BUSID>
   ```

3. In a normal terminal, attach it to the Ubuntu distro. Always name the distro: without the name, usbipd may use your default distro, which is Debian.

   ```powershell
   usbipd attach --wsl Ubuntu-26.04 --busid <BUSID>
   ```

4. In the project folder, run the script in Ubuntu as root:

   ```powershell
   wsl -d Ubuntu-26.04 -u root -e bash tools/hw-discovery.sh --load-module --backup --panel-capture 30
   ```

   When the panel capture starts, spend 30 seconds turning a few knobs, moving a slider and pressing some buttons.
5. Give the synth back to Windows:

   ```powershell
   usbipd detach --busid <BUSID>
   ```

   Then, from the administrator terminal:

   ```powershell
   usbipd unbind --busid <BUSID>
   ```

The capture is saved in `captures/<date>-linux/` in the project folder.

## Part C: laptop with Zorin OS (20–30 minutes)

1. Connect the SH-201 to the laptop and switch it on.
2. In the repository folder, run:

   ```bash
   sudo bash tools/hw-discovery.sh --backup --panel-capture 30 --audio-test
   ```

3. Follow the prompts. Turn the SH-201's volume down before the test tone plays.
4. Copy the newest `captures/<date>-linux/` folder to the `captures/` folder of the project on your PC, using a USB stick, a network share or a cloud folder. It contains your patch backup, so keep it private.

## Undo

- **Windows:** run `usbipd unbind --busid <BUSID>` as administrator. If you no longer want usbipd-win, remove it with `winget uninstall dorssel.usbipd-win`.
- **WSL:** nothing to undo. Your Debian distro was not used.
- **Laptop:** nothing was changed, unless you installed git, usbutils or alsa-utils.

## Afterwards

The captures are turned into `docs/hardware-findings.md`, and the spec is updated (Task 3).
