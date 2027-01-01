# Setting up the SH-201 Editor on Windows 11

This guide takes you from the download to a working connection with the SH-201.

Windows 11 has no driver for the SH-201, and Roland's last driver no longer installs. The editor therefore lets Windows use its own USB driver for the synth: WinUSB, which is part of Windows. Secure Boot, Memory Integrity and your other security settings stay on. The design and its security review are in [`design/winusb-setup.md`](design/winusb-setup.md).

**You need:**
- a PC with Windows 11 (x64);
- the SH-201 and a USB cable, or a USB MIDI interface with two MIDI cables ([without USB](#without-usb-a-midi-interface));
- administrator rights on the PC: once to install the editor, and once for every USB port you plug the SH-201 into.

## Install the editor

1. Download `sh201-editor_<version>_x64-setup.exe` from the [releases page](https://github.com/Norwedish/sh201-editor/releases).
   - Your browser may warn that the file "isn't commonly downloaded". In Microsoft Edge, open the **…** menu next to the download, then choose **Keep** → **Show more** → **Keep anyway**.
2. Open the file.
   - The installer is not code-signed, so Windows may say "Windows protected your PC". Choose **More info**, then **Run anyway**.
   - If Windows says that Smart App Control blocked it, see [Smart App Control blocks the installer](#smart-app-control-blocks-the-installer).
3. Windows asks whether this app from an unknown publisher may make changes to your device. Choose **Yes**. The editor is installed for all users, which needs administrator permission.
4. Follow the installer.
5. If the SH-201 is connected and switched on, and Windows has no driver for it, the installer asks "Set up USB access now?". Choose **Yes**, and the installer does the [USB setup](#set-up-usb-access) for that USB port.

Start the editor from the Start menu: **SH-201 Editor**.

To update the editor, run the installer of the new version. If it asks whether to also remove the USB setup, choose **No**.

## Set up USB access

Until it is set up, Windows sees the SH-201 as a device without a driver. The setup tells Windows to use WinUSB for it. It installs nothing else: no Roland driver, no driver package and no certificates.

Windows keeps the setup for each USB port. On another USB port, or behind another USB hub, Windows sees a new device, and the editor offers the setup there once more.

1. Connect the SH-201 by USB and switch it on.
2. In the editor, choose **SH-201 (USB)** in the list at the top, then **Connect**.
3. The editor says "The SH-201 has no USB driver yet". Choose **Set up USB access**.

   ![The connection bar says "The SH-201 has no USB driver yet", next to the buttons Set up USB access, Use a MIDI interface instead and More about this.](images/windows-needs-setup.png)

4. Windows asks whether `sh201-usb-setup.exe` may make changes to your device. Choose **Yes**. This small program comes with the editor and does the setup. It is not code-signed either, so Windows names an unknown publisher.
5. After a few seconds the editor says "USB access is set up." and connects.

   ![The connection bar says "Connected to SH-201 (USB)" and "USB access is set up."](images/windows-connected.png)

If the editor says that Windows needs a restart, restart Windows and connect again.

### If the setup does not work

The editor says what went wrong:
- **"Nothing was changed: the setup needs your permission in Windows' prompt."** You chose **No** in Windows' prompt. Choose **Set up USB access** again, then **Yes**.
- **"The setup did not get administrator rights."** Your account has no administrator rights, or a policy of the PC blocks installing devices. Someone with administrator rights can set it up, in the editor or [in Device Manager](#set-it-up-by-hand-in-device-manager). A [MIDI interface](#without-usb-a-midi-interface) also works.
- **"The setup found no SH-201."** Check that it is plugged in and switched on, then try again.
- **"The SH-201 has another driver now, so the setup left it alone."** See [The SH-201 uses another driver](#the-sh-201-uses-another-driver).
- **"The setup helper, sh201-usb-setup.exe, is missing from the editor's folder."** Install the editor again.
- **"The setup did not work."** Set it up [in Device Manager](#set-it-up-by-hand-in-device-manager), or use a [MIDI interface](#without-usb-a-midi-interface).

### Set it up by hand in Device Manager

Device Manager can make the same setup by hand. This is [Microsoft's own route](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/winusb-installation), and it also needs administrator rights.

1. Connect the SH-201 by USB and switch it on.
2. Right-click the Start button and choose **Device Manager**.
3. Under **Other devices**, right-click **SH-201** and choose **Update driver**.
4. Choose **Browse my computer for drivers**, then **Let me pick from a list of available drivers on my computer**.
5. Choose **Universal Serial Bus devices**, then **Next**.
6. Choose **WinUsb Device** as both the manufacturer and the model, then **Next**.
7. Windows warns that it cannot verify that this driver is compatible with your hardware. That is expected: Windows' general WinUSB driver does not name the SH-201. Choose **Yes**.
8. The SH-201 now appears under **Universal Serial Bus devices**, without a warning. Connect in the editor.

## Undo the USB setup

The undo leaves the SH-201 without a driver on this PC, as it was before the setup. WinUSB itself is part of Windows and stays.

**In the editor:**
1. Choose **SETTINGS** at the top. Under **USB access**, the editor lists the USB ports it set up.

   ![The editor's settings: under USB access, Windows uses WinUSB for the SH-201 on port 3 of hub 1. The buttons are Close and Undo the USB setup.](images/windows-usb-access.png)

2. Choose **Undo the USB setup…**, then **Undo**. If the editor is connected over USB, it disconnects first.
3. Windows asks for administrator permission. Choose **Yes**.

**When you uninstall the editor:** in Windows' **Settings** → **Apps** → **Installed apps**, open the **…** menu of **SH-201 Editor** and choose **Uninstall**. The uninstaller asks "Also remove the USB setup for the SH-201?". Choose **Yes**, or **No** if you are going to install the editor again.

**By hand, in Device Manager:**
1. Choose **View** → **Show hidden devices**.
2. Under **Universal Serial Bus devices**, right-click every **SH-201** and choose **Uninstall device**. If the dialog offers to remove the driver as well, leave that unticked: WinUSB belongs to Windows.
3. Choose **Action** → **Scan for hardware changes**. The SH-201 is back under **Other devices**, without a driver. If it does not appear, scan again or plug the cable in again.

### A setup made with Zadig

The editor also works when the SH-201 got WinUSB from Zadig. This guide does not recommend Zadig: it installs a driver package of its own and adds certificates to Windows' trusted stores, and the editor's setup needs neither.

The editor's undo leaves a Zadig setup alone, and SETTINGS names its ports. To undo it, uninstall the SH-201 in Device Manager as above, but this time tick the box that removes the driver, so that Windows does not install Zadig's driver package again ([Zadig's FAQ](https://github.com/pbatard/libwdi/wiki/FAQ#help-zadig-replaced-the-driver-for-the-wrong-device-how-do-i-restore-it)).

## Without USB: a MIDI interface

The editor also reaches the SH-201 through MIDI cables, with a USB MIDI interface that Windows supports. That needs no USB setup.

> Not tested on hardware yet.

1. Connect the interface's MIDI OUT to the SH-201's MIDI IN, and the SH-201's MIDI OUT to the interface's MIDI IN. The editor needs both cables, because it reads the patches and settings from the synth.
2. In the editor, choose the interface's port in the list, then **Connect**.

The list shows a MIDI port when its input and output have the same name, as with most interfaces. When the editor says "The SH-201 has no USB driver yet", **Use a MIDI interface instead** chooses the first MIDI port in the list and names it.

## Sound over USB

> New in version 0.3.0.

Over USB, the editor also carries the SH-201's sound, in both directions. That needs no other driver and no extra setup, but it does need the USB connection: the editor carries no sound over a MIDI interface.

![The editor's AUDIO area. TO PC plays on Windows' default device, TO SYNTH sends everything except the editor, and RECORD shows a running recording.](images/windows-audio.png)

The controls are in the **AUDIO** area. When you scroll it out of view, the same controls appear in a strip under the top bar. Both directions are off at first. After that the editor remembers what was on, and the sound starts when you connect.

At the top right of the area is the delay of each direction. After a dropout the editor lets a little more sound wait, so that number can go up.

### Hear the synth on the PC

1. Turn the PC's volume down and choose **Connect**.
2. Under **TO PC**, choose where to play under **PLAY ON**. "Windows' default device" follows the choice you make in Windows.
3. Press **ON** and play. **LEVEL** sets the volume on the PC; the VOLUME knob on the synth does not change it.

### Record the synth

Press **REC** to start, and again to stop. The editor saves a WAV file, 24-bit at 44.1 kHz, in the folder **SH-201 Editor** in your Music folder; **OPEN FOLDER** opens it.

A recording holds what the synth sends, whatever LEVEL says, also while TO PC is off.

### Play the PC's sound on the synth

1. Turn the synth's volume down.
2. Under **TO SYNTH**, choose the sound under **SOUND FROM**:
   - **Everything except the editor:** all that the PC plays.
   - **An input of the PC:** a microphone, a line input, or what comes out of a virtual cable or mixer.
3. Press **ON**. The **PC** meter shows what goes to the synth, before **LEVEL**. LEVEL starts at -12 dB, as the PC's sound is often much louder than the synth's.

With **EXT IN** as an oscillator's wave, the PC's sound becomes part of the synth's sound too, and so of a recording.

If the editor says that Windows' privacy settings keep programs from the inputs, open Windows' **Settings** > **Privacy & security** > **Microphone**, and turn on **Let desktop apps access your microphone**.

### Record the synth in a DAW

A virtual cable or mixer, such as VB-CABLE or Voicemeeter, brings the sound to a DAW:
1. Under **TO PC**, choose the cable's playback side under **PLAY ON**, for example "CABLE Input".
2. In the DAW, record from the cable's other side, for example "CABLE Output".

### When you hear the synth twice

Then the synth's sound goes back to the synth through the PC. The editor does not let you choose both ends of the same virtual cable when their names show that they belong together, and "Everything except the editor" leaves out what the editor plays itself. But it cannot see what a virtual mixer or a DAW does with the sound, so it warns when that may happen. To prevent it:
- take the synth out of the mix that goes to the input you chose under TO SYNTH;
- with "Everything except the editor", turn off the DAW's monitoring of the synth, or choose an input instead.

With EXT IN as an oscillator's wave, such a loop can become loud. Turn **TO SYNTH** off first when that happens.

## Good to know

- **Other programs:** over USB, the SH-201 is not a MIDI port, so a DAW or another MIDI program cannot use its MIDI; only the editor can. To play the SH-201 from a DAW, connect it through a MIDI interface. Its sound does reach a DAW: see [Record the synth in a DAW](#record-the-synth-in-a-daw).
- **Choosing patches:** the synth follows a patch chosen in the editor only while its Receive Program Change and Receive Bank Select are on. The editor says so when they are off. Turn both on in the editor's SYSTEM area, under MIDI, Receive.
- **Following the synth:** the editor follows the synth's buttons and menus only while the synth's Transmit Edit Data is on: SYSTEM, MIDI, Transmit, Edit data.

## Troubleshooting

The headings below are the editor's own messages. **More about this**, next to a message in the editor, opens this guide at its section.

### Smart App Control blocks the installer

Smart App Control is a security feature of Windows 11. It blocks programs that Microsoft's cloud service cannot vouch for and that are not code-signed. The editor is not code-signed, so Smart App Control blocks its installer, and it cannot make an exception for one program ([Microsoft's FAQ](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions)).

The editor then only installs with Smart App Control turned off: open **Windows Security** → **App & browser control** → **Smart App Control settings**, and choose **Off**. That choice is yours to make, as it lowers the PC's protection against unknown programs. Recent versions of Windows 11 can turn Smart App Control on again in the same place; older versions need a fresh installation of Windows for that.

### No SH-201 found on USB

Windows sees no SH-201 on any USB port. Check that the USB cable is in at both ends and that the SH-201 is switched on, then choose **Connect** again. If that does not help, try another USB cable or port.

### The SH-201 has no USB driver yet

The SH-201 needs the [USB setup](#set-up-usb-access) on this USB port. Or choose **Use a MIDI interface instead**, to connect through a [MIDI interface](#without-usb-a-midi-interface).

### The SH-201 uses another driver

Windows runs another driver for the SH-201, so the editor cannot reach it over USB. The editor never replaces a driver.
- If the SH-201 appears as a MIDI port in the editor's list, choose that port.
- Device Manager names the driver: right-click **SH-201** → **Properties** → **Driver** → **Driver Details**.
- If you installed that driver yourself and no longer need it, uninstall it: in Device Manager, right-click **SH-201** → **Uninstall device**, tick the box that removes the driver, and choose **Uninstall**. Plug the SH-201 in again, and the editor offers the USB setup.

### Another program is using the SH-201

Over USB, only one program at a time can use the SH-201. Close the other program, such as a second window of the editor, then choose **Connect** again.

### The MIDI port is not there

The port went away after the list was made, for example because the MIDI interface was unplugged. Choose **Refresh**, then the port, then **Connect**.

### The SH-201 did not answer

The connection opened, but nothing answered the editor.
- Check that the right connection is chosen and that the SH-201 is switched on.
- With MIDI cables, both cables are needed: one to the SH-201's MIDI IN and one from its MIDI OUT.

### This is not an SH-201

Something answered on that connection, but it is another instrument. Choose another connection.

### The connection was lost

The SH-201 was unplugged or switched off. Connect it again. On another USB port, the editor first offers the USB setup there.

### Something went wrong

- Choose **Connect** again.
- If it keeps failing, unplug the SH-201, plug it in again and restart the editor. If the detail under the message names a problem code from Windows, restarting Windows can help too.
- If nothing helps, please [open an issue](https://github.com/Norwedish/sh201-editor/issues) with the detail that the editor shows under the message. A screenshot is fine.
