# USB-MIDI handling for the Roland SH-201 on Windows 11 and Linux: is a custom driver needed?

Scope note: I did not find the SH-201's USB descriptors (VID/PID, interface classes) in any source. Whether the SH-201 is class-compliant is therefore unconfirmed. It has to be checked on real hardware (see Q1 and Q5). No driver binaries were downloaded or run.

## Q1. Windows 11: built-in class drivers, Windows MIDI Services, and how to tell what the SH-201 is

### Takeaway
Windows 11 has two built-in class drivers for class-compliant USB MIDI: the old `usbaudio.sys` and the new `USBMidi2-ACX`, which ships with Windows MIDI Services. Microsoft says class-compliant devices need no third-party driver. Roland shipped vendor drivers for the SH-201 only up to Windows 8, and no Windows 10/11 driver exists. That suggests the SH-201 may not be class-compliant. The descriptors must be inspected to know.

### Cited Findings
- Windows has two drivers that can run a class-compliant USB MIDI device. USBMidi2-ACX is new with Windows MIDI Services and handles MIDI 1.0 and 2.0. `usbaudio.sys` ("USB Audio Device") is the older MIDI 1.0 driver, kept because the new driver isn't compatible with every device. — [MS MIDI: How to switch between MIDI class drivers](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/)
- The same page says that if a device needs a driver from its manufacturer, neither of the two class drivers will work for it. — [MS MIDI: switch class drivers](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/)
- In Device Manager, the manufacturer shows "Microsoft" when the new driver is in use and "(Generic USB Audio)" when the old one is in use. — [MS MIDI: switch class drivers](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/)
- The same page warns that a Plug and Play bug can put the old driver back after a Windows update. It also describes an "API mode" setting that restricts a device to the older driver. — [MS MIDI: switch class drivers](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/)
- A web-search summary of Microsoft's Windows MIDI Services blog (posts from 2025 to February 2026) says:
  - Existing MIDI 1.0 devices are not moved to the new driver by default.
  - Microsoft's guidance is that class-compliant USB MIDI devices don't need a third-party driver.
  - The new stack is fully multi-client.
  - I read this only via a search summary, not the posts themselves. — [Windows MIDI Services rollout, known issues and workarounds (Feb 2026)](https://devblogs.microsoft.com/windows-music-dev/windows-midi-services-rollout-known-issues-and-workarounds)
- Older APIs remain: WinMM MIDI 1.0 and WinRT MIDI 1.0 are listed by Microsoft as "Older APIs". The new stack adds a WinRT API reference. — [MS MIDI site](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/)
- Roland's SH-201 downloads page lists drivers only for Windows XP/2000 (v1.01), Vista, 7 (32- and 64-bit) and 8, plus Mac OS 10.5 to 10.8. There is no Windows 10 or 11 entry. The Vista driver "also supports ASIO". — [Roland SH-201 Updates & Drivers](https://www.roland.com/us/support/by_product/sh-201/updates_drivers/)
- Roland's article says the last USB drivers for the SH-201 supported Windows 8 and Mac OS X 10.8. For later systems it recommends a separate audio/MIDI interface "if there is not a USB driver available". — [Roland: SH-201 Connecting to a Computer](https://support.roland.com/hc/en-us/articles/204678499-SH-201-Connecting-to-a-Computer)
- Roland's generic Windows 10/11 article says drivers install automatically via Windows Update for supported products. It also says products with a driver-mode setting must be switched to "VENDOR" or have the Advanced Driver switch on. It doesn't list the SH-201. — [Roland: How do I install the driver on Windows10/11?](https://support.roland.com/hc/en-us/articles/360052807251-General-How-do-I-install-the-driver-on-Windows10-11)

### Inferences
- A vendor driver was needed for the SH-201, and it also did ASIO audio. That points to a device that exposes vendor-specific interfaces rather than standard USB Audio and MIDI Streaming. This is a hypothesis, not a finding. The same Roland-style driver existed for some class-compliant devices too.
- If the SH-201 is vendor-specific, neither Windows class driver will bind to it on Windows 11. The practical choices are then:
  - the old Roland driver, whose Windows 8 build may or may not run on Windows 11 (untested, and I can't determine it from sources);
  - a WinUSB-based userspace solution;
  - a hardware MIDI interface via the DIN ports.
- Windows MIDI Services doesn't change this. It builds on class-compliant devices and offers no path for vendor-specific protocols.
- How to check which case applies:
  - On Windows, open USBTreeView or USB Device Tree Viewer and check the interface classes. Class 0x01 with subclass 0x03 (MIDIStreaming) means class-compliant. Class 0xFF means vendor-specific.
  - In Device Manager, check the Hardware Ids (VID_0582&PID_xxxx) and which driver is bound.
  - On Linux, run `lsusb -v -d 0582:` and look at `bInterfaceClass` and `bInterfaceSubClass`.
  - I did not fetch documentation for USBTreeView or `lsusb`. These recommendations come from general knowledge.

### Gaps
- The SH-201's VID/PID and descriptors. A search found no lsusb output, linux-hardware.org entry or forum post. Roland's vendor ID is 0x0582, but the SH-201 PID was not found.
- Whether the Windows 8 Roland driver installs and works on Windows 11. I found no source.
- The full text of the Microsoft blog posts (only a search summary was seen), and the exact 2026 status of the default driver assignment.
- Forum reports on SH-201 behaviour with Windows 10/11 were not found.

## Q2. Windows driver signing: requirements, cost and effort, and alternatives

### Takeaway
Shipping a custom kernel-mode or UMDF driver for Windows 11 effectively requires Microsoft signing through the Partner Center. Attestation signing needs an EV code-signing certificate. Attestation-signed drivers are not distributed via Windows Update for retail. For a hobbyist SH-201 editor, a kernel driver is disproportionate. A WinUSB-based approach with an INF or a libusb-style userspace library avoids a custom kernel driver.

### Cited Findings
- Attestation signing requires an EV code-signing certificate. The Hardware Developer Program must be registered, and the CAB file you submit must be signed with the EV certificate. — [Microsoft Learn: Attestation sign Windows drivers (updated 2026-04-14)](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation)
- Attestation-signed drivers that target retail audiences aren't published on Windows Update. Attestation continues to be supported for testing scenarios (CoDev, test registry key). — [Microsoft Learn: Attestation signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation)
- Microsoft re-signs the driver with its own certificate and replaces the submitted catalog file. — [Microsoft Learn: Attestation signing](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation)
- A search summary says the retail route is WHCP (Windows Hardware Compatibility Program), and that Microsoft lists EV certificate authorities such as DigiCert, GlobalSign, Sectigo and SSL.com. I did not fetch the code-signing-reqs page itself. — [Microsoft Learn: Driver code signing requirements](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs)
- A search summary says that for non-attestation submissions Microsoft strongly recommends an EV certificate but allows an Authenticode certificate registered to the Partner Center account. It describes attestation as strictly requiring EV. This is the one wrinkle in the signing requirements, and I did not verify it against the page itself. — [Microsoft Learn: Driver code signing requirements](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-reqs)
- Microsoft's Windows MIDI Services documentation states plainly that class-compliant devices need no third-party driver. That makes a custom signed driver unnecessary for class-compliant hardware. — [MS MIDI](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/)

### Inferences
- The cost and effort of a signed kernel or UMDF driver for an individual open-source developer:
  - EV certificate: recurring annual cost, typically a few hundred USD (typical market range, not verified in this research);
  - Partner Center account and identity verification;
  - CAB creation, submission and re-signing on each driver change;
  - no Windows Update distribution for retail via attestation.
- A WinUSB INF is a plausible alternative. A WinUSB INF using the inbox `WinUSB.sys` doesn't carry its own kernel binary, but unsigned INF-only packages still need a signed catalog on current Windows. I did not verify this in a source. Zadig and libusb are the common route for hobbyists, and they ask users to install a driver (the user sees warnings).
- Using the vendor-specific protocol through WinUSB from the editor app (libusb or WinUSB API) avoids writing any kernel code.
- Test-signing mode is only suitable for development, because it requires users to enable it and shows a watermark. I did not fetch a source for this.

### Gaps
- Current EV certificate prices, and whether any cheaper or hobbyist-friendly signing route exists in 2026 (e.g. cloud signing services).
- Whether Microsoft changed the EV or individual-developer requirements in 2025/2026 beyond the pages above.
- The exact INF and catalog-signing requirements for a WinUSB-only package on Windows 11.

## Q3. Linux: snd-usb-audio MIDI support, the quirk table, and the SH-201

### Takeaway
Linux's `snd-usb-audio` handles class-compliant USB-MIDI natively. The kernel has had a Roland SH-201 commit since 2007, and the current quirks table also contains a catch-all for vendor-specific Roland devices (VID 0x0582), so a custom Linux driver is very likely not needed. The SH-201 PID and the current quirk status are not confirmed.

### Cited Findings
- A kernel commit titled "[ALSA] usb-audio: add Roland SH-201 support" ("Add quirks to detect the Roland SH-201") is by Carlo Beccaria, committed by Jaroslav Kysela. The commit timestamps decode to July 2007. The commit body was returned base64-encoded and I decoded it. — [Linux commit 87823090 (android-kvm mirror)](https://android-kvm.googlesource.com/linux/+/87823090a8bd373f34bdb6f1d5cdc5f2f4da4905)
- The current `sound/usb/quirks-table.h` has no string "SH-201". I grepped the full file as of the fetch. — [quirks-table.h on GitHub (master)](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h)
- The file contains a catch-all for recent vendor-specific Roland devices:
  - It matches vendor 0x0582 with `bInterfaceClass = USB_CLASS_VENDOR_SPEC`.
  - It uses `QUIRK_AUTODETECT` with `ifnum = QUIRK_ANY_INTERFACE`.
  - The comment reads "this catches most recent vendor-specific Roland devices".
  — [quirks-table.h](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h)
- Many Roland/Edirol devices have explicit entries using `QUIRK_DATA_MIDI_FIXED_ENDPOINT`, `QUIRK_DATA_STANDARD_MIDI` or `QUIRK_DATA_COMPOSITE`. Many of these are described as "Advanced Driver" modes with a different ID in standard mode. — [quirks-table.h](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h)
- The file's header says "In a perfect world, this file would be empty." — [quirks-table.h](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h)
- Linux kernel documentation covers USB MIDI 2.0 and the ALSA sequencer. The pages found don't mention the SH-201. — [kernel.org: MIDI 2.0 on Linux](https://docs.kernel.org/6.12/sound/designs/midi-2.0.html)

### Inferences
- Either the 2007 quirk was later removed or folded into generic handling (e.g. the SH-201 is class-compliant or caught by the vendor-specific autodetect), or it was renamed. I did not read the diff, so what the 2007 commit actually added is unknown.
- If the SH-201 exposes vendor-specific interfaces, `QUIRK_AUTODETECT` may let `snd-usb-audio` find standard-looking MIDI/audio descriptors inside them. If it exposes class-compliant MIDIStreaming, no quirk is needed. Either way the likely outcome is a working ALSA rawmidi/seq port with no custom kernel driver. I can't confirm it without real lsusb output or a user report.
- Typical Linux pitfalls for an editor app (general knowledge, not sourced here):
  - udev permissions on `/dev/snd/midiC*D*`, normally handled by the `audio` group or logind;
  - ALSA rawmidi vs sequencer ports;
  - SysEx size limits;
  - PipeWire or JACK MIDI bridging.
- To check on Linux: `lsusb -d 0582:`, `lsusb -v -d 0582:xxxx`, `amidi -l`, `aconnect -l`, and `dmesg` after plugging in.

### Gaps
- The SH-201's PID, and any linux-hardware.org or ALSA wiki entry. None found.
- The actual diff of commit 87823090, and what happened to that quirk later.
- Whether `QUIRK_AUTODETECT` really yields working MIDI on the SH-201. No user report found.
- ALSA wiki, PipeWire and udev specifics were not researched in detail.

## Q4. If the SH-201 is not class-compliant: what a userspace driver looks like

### Takeaway
If descriptors show vendor-specific interfaces and the Linux autodetect fails, the usual driver-free pattern is a userspace library over libusb, with WinUSB as the Windows backend. No SH-201-specific example was found, and I did not research the protocol.

### Cited Findings
- The kernel table includes vendor-protocol quirks for devices that are not class-compliant:
  - `QUIRK_MIDI_FIXED_ENDPOINT`, used for many Roland devices;
  - `QUIRK_MIDI_MIDIMAN`, `QUIRK_MIDI_EMAGIC` and `QUIRK_MIDI_FTDI`, used for non-standard MIDI on other vendors' devices.
  These show that in-kernel handling of non-standard MIDI is an established pattern for such devices. — [quirks-table.h](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h)
- Some Roland devices are handled by dedicated drivers (the UA-101/UA-1000 family, via `QUIRK_NODEV_INTERFACE`, which defers to the separate `snd-usb-ua101` driver). — [quirks-table.h](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h)
- Roland's Windows driver for the SH-201 supported both audio (ASIO) and MIDI, which implies the device carries audio and MIDI over USB. — [Roland SH-201 Updates & Drivers](https://www.roland.com/us/support/by_product/sh-201/updates_drivers/)

### Inferences
- If the SH-201 isn't class-compliant, the usual approach is to open the device with libusb (Linux, macOS) or WinUSB (Windows), claim the interface and exchange MIDI bytes over bulk endpoints. The editor application (not a driver) would carry this code.
- The SH-201 editor's SysEx traffic could alternatively go through a physical DIN-MIDI interface, as Roland recommends. That avoids all USB-level work.
- I found no public libusb project for the SH-201 specifically. Other known examples (e.g. reverse-engineered vendor-protocol drivers for other devices) were not researched.

### Gaps
- No SH-201 vendor protocol documentation or reverse-engineering project found.
- No cited concrete open-source libusb MIDI example. Not searched further.

## Q5. Practical recommendation: the minimum "driver" deliverable

### Takeaway
Start by doing nothing. First capture the SH-201's USB descriptors on Windows and Linux. Depending on the result, the deliverable is either documentation only (class-compliant, or Linux autodetect works), or documentation plus a udev rule and a WinUSB path. A signed kernel driver should not be built.

### Cited Findings
- Roland itself documents the fallback of using a separate audio/MIDI interface with the SH-201's MIDI and audio jacks. — [Roland: SH-201 Connecting to a Computer](https://support.roland.com/hc/en-us/articles/204678499-SH-201-Connecting-to-a-Computer)
- Microsoft says class-compliant MIDI devices need no third-party driver, and that Windows MIDI Services supports them multi-client. — [MS MIDI](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/); [Windows MIDI Services blog, Feb 2026](https://devblogs.microsoft.com/windows-music-dev/windows-midi-services-rollout-known-issues-and-workarounds)
- Attestation signing needs an EV certificate, and the result isn't distributed through Windows Update for retail. — [Microsoft Learn](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation)

### Inferences
- Decision tree (my recommendation, not a sourced fact):
  1. Plug in the SH-201 on Windows 11 and check Device Manager, USBTreeView and `lsusb -v`.
  2. If the interface is class 0x01/0x03 (MIDIStreaming): the deliverable is nothing but documentation. Use WinMM or Windows MIDI Services on Windows and ALSA rawmidi on Linux from the editor.
  3. If the interface is vendor-specific on Windows and nothing binds: document the DIN-MIDI interface fallback, and optionally the Roland Windows 8 driver (not verified to work on 11). A WinUSB path is the next step. Avoid a custom signed driver.
  4. On Linux: if `snd-usb-audio` binds, the deliverable is documentation and possibly a udev rule. If it doesn't, a libusb path with a udev rule granting access to the VID/PID is the minimum.
- A custom kernel or UMDF driver is not justified. The EV certificate and Partner Center overhead are large for an individual developer, and the editor needs only to move SysEx bytes.

### Gaps
- The SH-201 descriptor data that decides which branch applies. This should be captured before any design decision.
- Whether the SH-201 even exposes MIDI over USB the same way in all firmware versions.
