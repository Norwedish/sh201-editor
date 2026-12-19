# WinUSB setup on Windows: design and security review

**Status:** approved by the owner on 2026-12-13 (Task 14). The spec requires this approval for any change to how WinUSB is installed or removed. The decisions are listed under [Sign-off](#sign-off).

## The problem

On Windows 11 nothing drives the SH-201. Session 1 found one device node, `USB\VID_0582&PID_00AD`, with problem code 28: no driver installed ([hardware findings](../hardware-findings.md)). Roland's own driver is not an option ([legacy software analysis](../legacy-software-analysis.md)). To reach the synth from user mode, a function driver has to be bound to that device node. The spec chose Microsoft's WinUSB. This document decides how WinUSB gets bound, how that is undone, and what it costs in trust.

The spec's limits apply:
- no kernel driver of our own;
- never ask users to turn off Secure Boot, Memory Integrity, driver signature enforcement or the kernel trust policy;
- a guided setup with a documented undo.

## Facts that shape the design

- **One device node.** The SH-201's device class is vendor-specific, so Windows does not split it into a node per interface. WinUSB on that one node covers all three interfaces: MIDI now, audio later.
- **No serial number.** Windows identifies the synth partly by the USB port it is plugged into. The same SH-201 on another port, or behind a hub, is a new device node without a driver. Microsoft's manual procedure says as much: "If you change the physical port, you must repeat" it.
- **Windows will never pick WinUSB on its own.** Windows installs WinUSB automatically only for devices whose firmware reports Microsoft OS descriptors. The SH-201's firmware does not, and it cannot be changed.
- **Windows ships a generic "WinUsb Device" driver.** It lives in Windows' own `winusb.inf`, and Device Manager can install it on any USB device by hand: Update driver → Browse my computer → Let me pick → Universal Serial Bus devices → WinUsb Device ([Microsoft: WinUSB installation](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/winusb-installation)). The SetupAPI function `DiInstallDevice` does the same from a program: it installs "a specific driver on a specific device" ([Microsoft: DiInstallDevice](https://learn.microsoft.com/en-us/windows/win32/api/newdev/nf-newdev-diinstalldevice)).
- **The USB libraries need nothing more.** Microsoft notes that this manual route adds no device interface GUID, which programs that call the WinUSB API directly need. nusb and libusb do not need it for a device that is not composite: both open it through the standard USB device interface, `GUID_DEVINTERFACE_USB_DEVICE`. Sources: nusb's `get_winusb_device_path` in [`enumeration.rs`](https://github.com/kevinmehall/nusb/blob/main/src/platform/windows_winusb/enumeration.rs), and libusb's device pass in [`windows_winusb.c`](https://github.com/libusb/libusb/blob/master/libusb/os/windows_winusb.c). Confirmed in hardware session 2: both opened the SH-201 without one.
- **WinUSB gives one program the device at a time.** WinUSB devices are exclusive ([OSR forum](https://community.osr.com/t/multiple-app-device-access-limitations-using-winusb-dll/27705)). Confirmed in hardware session 2: a second program gets Windows error 5, "Access denied".
- **A USB library cannot see the SH-201 before the setup.** nusb lists only devices that have a driver (session 2). The editor and the helper therefore look for the SH-201 through Windows' PnP API, which also shows devices without a driver.

## Options

| | Option | What changes on the PC | Verdict |
|---|---|---|---|
| A | **Windows' own WinUSB driver, selected for the SH-201.** This is Device Manager's "Let me pick" route, done by a small helper program, with the manual route as a fallback | The SH-201's device node gets WinUSB. Nothing else changes | **Chosen** |
| B | A locally signed INF in the style of libwdi/Zadig. It generates an INF and a catalog and signs them with a new self-made certificate. That certificate goes into the machine's Trusted Root Certification Authorities and Trusted Publishers stores. The private key is destroyed after signing ([libwdi FAQ](https://github.com/pbatard/libwdi/wiki/FAQ)) | A driver package in the driver store, plus two certificates in machine-wide trust stores for every installation | Rejected, see the security comparison. The setup guide does not recommend it |
| C | Our own INF, attestation-signed by Microsoft | A driver package in the driver store. It installs without warnings and could set a device interface GUID | Deferred: needs an EV code-signing certificate and a Partner Center hardware account, which cost money every year. Worth reconsidering if the project gets the means |
| D | Microsoft OS descriptors | Nothing | Not possible: they must come from the device's firmware |
| E | UsbDk, a USB filter driver for libusb | A system-wide filter driver | Rejected: libusb discourages it because of stability problems ([libusb on Windows](https://github.com/libusb/libusb/wiki/Windows)) |
| F | Roland's Windows 8 driver, or a kernel driver of our own | A kernel driver | Ruled out by the spec |

## The chosen approach (A)

### Setup

A small helper program, `sh201-usb-setup.exe`, does the work. It is a separate console program, not the editor in another mode, so the code that runs with administrator rights stays small. The editor starts it with a UAC prompt. The helper:

1. Looks for present device nodes with exactly the hardware ID `USB\VID_0582&PID_00AD`. It finds them itself, and does not take device paths from the editor.
2. Leaves any node alone that already has a driver. If that driver is WinUSB, there is nothing to do. **It never replaces a driver.**
3. Selects the "WinUsb Device" driver from Windows' own `winusb.inf` for that node, and installs it with `DiInstallDevice`. That is the same operation as the manual route.
4. Checks that the node now runs WinUSB without a problem code, and reports the result to the editor.

It copies no files, creates no certificates and touches no other device. HW-UNVERIFIED: the exact SetupAPI sequence is tested when the helper is built (Task 17).

### Undo

`sh201-usb-setup.exe --undo` (also through a UAC prompt):

1. Finds every SH-201 device node that runs WinUSB, including nodes for ports the synth is not plugged into right now.
2. Uninstalls each node, then asks Windows to scan for hardware. A connected SH-201 comes back without a driver (code 28), as before the setup, because no driver in Windows lists it. In hardware session 2 this needed a second scan, or plugging the cable in again. Windows did not bind WinUSB again.

WinUSB itself is part of Windows and stays. Nothing else has to be removed. The Windows uninstaller of the editor offers to run the undo.

Manual undo, for the setup guide:
1. Device Manager → View → Show hidden devices.
2. Under "Universal Serial Bus devices", right-click every "SH-201" → Uninstall device. If the dialog offers to remove the driver, leave that unticked: WinUSB belongs to Windows.
3. Action → Scan for hardware changes. If the SH-201 does not appear under "Other devices", scan again or plug the cable in again.

### Manual fallback

If the helper cannot do the setup, for example because a company policy blocks device installation, the setup guide describes Microsoft's Device Manager route. The result is the same. Windows then warns that it "cannot verify that this driver is compatible with your hardware". That warning is expected: Windows' generic WinUSB entry does not list the SH-201 by name. Hardware session 2 uses this manual route, so the approach is tested before the helper exists.

### A binding made with Zadig

The setup guide does not recommend Zadig. It only notes that the editor also works with a WinUSB binding someone already made with Zadig. The editor's undo does not remove such a binding: Zadig's driver package stays in the driver store, and Windows would install it again. A Zadig binding is undone with Zadig's own steps.

## Security review

### What changes, compared with libwdi/Zadig (B)

| | A: Windows' WinUSB, selected | B: locally signed INF |
|---|---|---|
| Certificates | none | two per installation, in Trusted Root and Trusted Publishers |
| Driver store | unchanged | a new driver package per installation |
| Kernel code | Microsoft's WinUSB, kept up to date by Windows Update | the same WinUSB |
| Secure Boot, Memory Integrity, signature enforcement | stay on | stay on |
| Undo | uninstall the device node | uninstall the device node, delete the driver package, and remove both certificates |

With B, the trust in libwdi's certificates rests on the private key really being destroyed. A key that leaked during an installation could sign software that this PC then trusts machine-wide. libwdi handles that carefully, but A has no such risk at all, and its undo is simpler.

### Administrator rights

- They are needed once per USB port, through a UAC prompt. Only the helper runs elevated. It takes no input other than the action, works only on the SH-201's exact hardware ID, and never replaces a driver.
- The helper must be installed where only administrators can write, such as Program Files. Otherwise other software running as the user could swap it before the user approves the UAC prompt. The editor is therefore installed per machine.
- An unsigned helper shows "Unknown publisher" in the UAC prompt. Code signing is a packaging question, outside this design.

### Exposure after the setup

- **Other programs:** any program running as a user can open the SH-201 through WinUSB while the editor does not have it open. It could send MIDI and SysEx to it, such as overwriting patches. Every MIDI device with a normal driver is equally exposed. Nobody gains administrator rights or access to the kernel.
- **A device that imitates the SH-201:** a USB device with the same IDs, on a port that was set up, would get WinUSB. WinUSB is a generic driver without device-specific code, so that gains the device nothing.

### Residual risks

- A future Windows driver that lists the SH-201 could replace WinUSB. None exists. The editor checks the binding at every start and offers the setup again when needed.
- Company PCs can forbid device installation. The editor then points to the manual route and the DIN MIDI fallback.

## User experience

1. At start, the editor looks for the SH-201 without administrator rights:
   - **Not connected:** "Connect the SH-201 by USB and switch it on."
   - **Connected with WinUSB:** it connects.
   - **Connected without a driver:** the setup screen opens: "Windows has no driver for the SH-201. The editor can let Windows use its own USB driver for it (WinUSB, part of Windows). Windows asks for administrator permission once for every USB port you use. Secure Boot and your other security settings stay on. You can undo this in Settings." The buttons are **Set up USB access**, **Use a MIDI interface instead** and **More about this**. **Use a MIDI interface instead** chooses the first MIDI port in the list and names it, or says how to connect an interface when the list has none; the user then connects (the owner's choice, 2026-12-19).
   - **Connected with another driver:** the editor leaves it alone and explains why.
2. After the UAC prompt the setup takes a few seconds. Then the editor connects.
3. On a new USB port the same screen appears, explaining that Windows treats every port as a new device.
4. Settings → USB access → **Undo the USB setup**, through a UAC prompt.
5. **The installer** runs with administrator rights anyway. If the SH-201 is connected during installation, the installer offers the setup right away, which saves a UAC prompt.
   - **When:** only if `sh201-usb-setup.exe --check` exits with 7, which means an SH-201 without a driver is plugged in. An SH-201 that already runs WinUSB brings no question.
   - **The question:** Yes is the default. With Yes the installer runs the helper and shows the outcome.
   - **The uninstaller:** it asks whether to undo the setup too, with Yes as the default. A reinstall also runs the old uninstaller, so the question names that case: choose No when installing the editor again.
   - **Unattended runs:** silent (`/S`), passive (`/P`) and update runs never set up or undo anything.
6. **Effect on other programs:** with WinUSB the SH-201 is not a MIDI port that other programs, such as a DAW, can see. While the editor is connected, it has the synth to itself. Making the SH-201 available to other programs is not part of V1.

## Verification

- **Task 15 (hardware session 2), done on 2026-12-14:**
  - [x] set up by hand with the Device Manager route;
  - [x] nusb and rusb open the device without a device interface GUID;
  - [x] a second program cannot open it at the same time;
  - [x] identity requests and reads of all 32 user patches;
  - [x] undo by hand, after which the synth is back at code 28.
- [x] **Task 17 (helper):** setup → the synth works → undo → no driver again, on Windows 11 with Secure Boot and Memory Integrity on.
  - [x] 2026-12-14, read-only, on the owner's PC: the SH-201's node has no setup class while it has no driver. `SetupDiBuildDriverInfoList` with `SPDIT_CLASSDRIVER`, `DI_ENUMSINGLEINF` (only `C:\Windows\INF\winusb.inf`) and `DI_FLAGSEX_ALLOWEXCLUDEDDRVS` then lists "WinUsb Device" with install section `WINUSB`. The helper picks that entry by its section and INF path, because the description is translated, and hands it to `DiInstallDevice`.
  - [x] 2026-12-14, hardware session 2, part C: setup through the editor's button and a UAC prompt → the synth works (identity, and a 32-patch backup and restore that stay byte-identical) → undo through a UAC prompt → code 28 again after a single scan. Windows 11 Pro with Secure Boot and Memory Integrity on.
- [x] **Task 26 (installer):** on 2026-12-17 the owner installed, uninstalled with the undo, and installed again with the setup question, on Windows 11.
- [x] **Task 26a (the editor's undo):** on 2026-12-17 the owner went through Settings → USB access → Undo the USB setup → the SH-201 had no driver → set it up again from the connection panel → connected, on Windows 11.

## Sign-off

- [x] Approved by the owner on 2026-12-13, with these decisions:
  - **Approach:** A. Windows' own WinUSB driver is selected for the SH-201 by a small helper, without certificates, with an undo in the editor and a manual one.
  - **When the setup is offered:** by the installer, when the SH-201 is connected during installation, and by the editor otherwise or on a new USB port.
  - **Zadig:** the setup guide does not recommend it. It only says that an existing WinUSB binding made with Zadig also works.
  - **Hardware session 2:** the binding is made by hand through Device Manager on the owner's Windows PC, together with the owner, and undone afterwards.
- [x] The installer's part, chosen by the owner on 2026-12-16 (Task 26):
  - **Offering the setup:** `--check` got exit code 7 for "a setup is needed", and the installer asks only then. The setup and the undo themselves did not change.
  - **Offering the undo:** the uninstaller asks, with Yes as the default.
  - **Unattended runs:** silent, passive and update runs never set up or undo anything.
- [x] The editor's undo, chosen by the owner on 2026-12-17 (Task 26a):
  - **Where:** a SETTINGS button in the top bar opens the editor's settings, with USB access. It appears only on Windows.
  - **Before the undo:** a confirmation. The editor ends a connection over USB first, because Windows cannot remove a device that is held open.
