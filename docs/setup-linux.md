# Setting up the SH-201 Editor on Linux

This guide takes you from the download to a working connection with the SH-201.

On Linux the SH-201 needs no driver and no setup. The kernel's own USB audio and MIDI support, `snd-usb-audio`, takes care of it as soon as you plug it in.

**You need:**
- a PC with x86-64 Linux: Ubuntu 24.04 or newer, or a distribution based on it, such as Linux Mint 22 or Zorin OS 18;
- the SH-201 and a USB cable, or a USB MIDI interface with two MIDI cables ([without USB](#without-usb-a-midi-interface)).

## Install the editor

Download one of the two files from the [releases page](https://github.com/Norwedish/sh201-editor/releases).

**The deb package**, for Ubuntu and the distributions based on it. In a terminal, in the folder with the download:

```bash
sudo apt install ./sh201-editor_<version>_amd64.deb
```

Start the editor from the app menu, **SH-201 Editor**, or with `sh201-editor`. To remove it: `sudo apt remove sh-201-editor`.

**The AppImage**, which needs no installation:

> Not tested on hardware yet.

```bash
chmod +x sh201-editor_<version>_amd64.AppImage
./sh201-editor_<version>_amd64.AppImage
```

If it does not start, see [The AppImage does not start](#the-appimage-does-not-start).

## Connect

1. Connect the SH-201 by USB and switch it on.
2. In the editor, choose the SH-201's MIDI port in the list at the top. It is called something like **SH-201:SH-201 MIDI 1 20:0**; the numbers at the end can differ. If you plugged the SH-201 in after starting the editor, choose **Refresh** first.
3. Choose **Connect**. The editor says "Connected to", followed by the port's name.

   ![The connection bar says "Connected to SH-201:SH-201 MIDI 1 20:0".](images/linux-connected.png)

No udev rule is needed: the editor reaches the SH-201 through ALSA, Linux's sound system, and your desktop session gives you access to it.

### Without USB: a MIDI interface

The editor also reaches the SH-201 through MIDI cables, with a USB MIDI interface that Linux supports.

> Not tested on hardware yet.

1. Connect the interface's MIDI OUT to the SH-201's MIDI IN, and the SH-201's MIDI OUT to the interface's MIDI IN. The editor needs both cables, because it reads the patches and settings from the synth.
2. In the editor, choose the interface's port in the list, then **Connect**.

## Good to know

- **Audio:** Linux also offers the SH-201 as a sound card, named SH-201. The editor itself does not handle audio.
- **Choosing patches:** the synth follows a patch chosen in the editor only while its Receive Program Change and Receive Bank Select are on. The editor says so when they are off. Turn both on in the editor's SYSTEM area, under MIDI, Receive.
- **Following the synth:** the editor follows the synth's buttons and menus only while the synth's Transmit Edit Data is on: SYSTEM, MIDI, Transmit, Edit data.

## Troubleshooting

Most headings below are the editor's own messages. **More about this**, next to a message in the editor, opens this guide at its section.

### The SH-201 is not in the list

1. Choose **Refresh**.
2. Check that Linux sees the SH-201. In a terminal, `lsusb` should list `ID 0582:00ad Roland Corp. SH-201`. If it does not, check the cable and that the synth is switched on, or try another USB port.
3. Check that ALSA has its MIDI port: `aconnect -l` should list a client `SH-201` with the port `SH-201 MIDI 1`. If `lsusb` lists the SH-201 but ALSA does not, run `sudo modprobe snd-usb-audio`, then plug the SH-201 in again. `sudo dmesg` shows what the kernel said when it was plugged in.
4. Outside a desktop session, for example over SSH, your account needs to be in the `audio` group: run `sudo usermod -aG audio $USER`, then log in again.

### The MIDI port is not there

The port went away after the list was made, for example because the SH-201 was unplugged. Choose **Refresh**, then the port, then **Connect**.

### The SH-201 did not answer

The port opened, but nothing answered the editor.
- Check that the SH-201's port is chosen, not another device's, and that the SH-201 is switched on.
- With MIDI cables, both cables are needed: one to the SH-201's MIDI IN and one from its MIDI OUT.

### This is not an SH-201

Something answered on that port, but it is another instrument. Choose another port.

### The connection was lost

The SH-201 was unplugged or switched off. Plug it in again, choose **Refresh**, then the port, then **Connect**.

### Something went wrong

- Choose **Connect** again.
- If it keeps failing, unplug the SH-201, plug it in again and restart the editor.
- If nothing helps, please [open an issue](https://github.com/Norwedish/sh201-editor/issues) with the detail that the editor shows under the message. A screenshot is fine.

### The window stays empty

> Not tested with this editor.

With some graphics drivers, such as NVIDIA's, WebKitGTK, which draws the editor's window, can leave it empty. Start the editor like this:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 sh201-editor
```

### The AppImage does not start

> Not tested on hardware yet.

The AppImage needs FUSE to start, but not the older `libfuse2`. If it says "No suitable fusermount binary found", install FUSE with `sudo apt install fuse3`. Or start it without FUSE:

```bash
./sh201-editor_<version>_amd64.AppImage --appimage-extract-and-run
```
