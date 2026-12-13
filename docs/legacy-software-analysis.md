# Legacy Roland software analysis

Date: 2026-12-13

Scope: Roland's "SH-201 Driver Ver.1.0.0 for Windows 8" (64-bit and 32-bit packages, 2012) and the "SH-201 Editor/Librarian" 1.10 installer (2006), both downloaded from Roland's support site by the project owner.

Method: read-only. We read the readme files, the driver INF, Authenticode signature metadata, PE header fields and the installer's file list. Nothing was installed or executed and no code was disassembled. Roland's files are not stored in this repository. Everything below is a factual description in our own words.

## Summary

1. Roland's Windows 8 driver deliberately refuses to install on Windows 8.1, 10 and 11.
2. Forcing it to install breaks its signature, and the driver cannot load while Memory Integrity (HVCI) is on. On top of that, Windows 11 is withdrawing trust from cross-signed kernel drivers like this one (2026). It is a dead end, and this project will not support it.
3. The SH-201 is almost certainly **not** USB class-compliant. Its USB interfaces are vendor-specific, so Windows 11 provides neither MIDI nor audio ports for it without a driver.
4. Its data formats appear to be standard: USB-audio-style streaming descriptors, and standard USB-MIDI 1.0 event packets. A userspace transport (WinUSB/libusb) therefore looks feasible without reverse engineering Roland's driver.
5. On Linux, the generic Roland support in `snd-usb-audio` (kernel 3.11 and later) should handle both audio and MIDI. This still has to be confirmed on hardware.
6. The SH-201 has no vocoder. Neither the MIDI Implementation nor Roland's own editor has one.

## 1. Driver package (Ver.1.0.0 for Windows 8)

### What it is

- One monolithic kernel-streaming (WDM/KS) driver that handles audio, MIDI and a mixer topology for the device.
- Around it: user-mode ASIO driver DLLs (64-bit, plus a 32-bit one for 32-bit hosts), a Control Panel applet for buffer settings, and a co-installer.
- It binds to the **whole** USB device (hardware ID `USB\VID_0582&PID_00AD`, setup class MEDIA), not to individual interfaces.
- It exposes one stereo playback device, one stereo recording device, one MIDI in/out port and an ASIO device, all named after the SH-201. The readme describes 2 audio inputs and 2 outputs.
- Driver settings: audio buffer size, ASIO buffer size, and a "light load" mode that only takes effect after the synth is power-cycled.
- The readme says the driver does not work in virtual machines.

### Why it fails on Windows 10 and 11

- **The INF blocks newer Windows on purpose.** Its manufacturer section has a models section for Windows 8 (NT 6.2), and a separate models section for NT 6.3 that is empty and commented as not supported. Windows uses the models section with the highest version that is not higher than the running OS ([INF Manufacturer section](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/inf-manufacturer-section)). On Windows 8.1 (6.3), 10 and 11 (10.0) that is the empty section, so the package matches no device. The installer's own configuration also lists only Windows 8 x64.
- **Editing the INF breaks the signature.** The catalog file covers the INF, so any edit invalidates Roland's signature. Forum users who did this had to enable test-signing mode and turn Secure Boot off.
- **The driver is not compatible with Memory Integrity.** Its kernel binary uses a section alignment of 0x80 and has an INIT section that is both writable and executable. Memory Integrity requires a section alignment that is a multiple of 0x1000 and no writable-and-executable sections ([HVCI-compatible code](https://learn.microsoft.com/en-us/windows-hardware/drivers/driversecurity/implement-hvci-compatible-code)). Memory Integrity is on by default on many new Windows 11 devices ([Microsoft](https://learn.microsoft.com/en-us/windows/security/hardware-security/enable-virtualization-based-protection-of-code-integrity)).
- **The signature is on its way out too.** Roland signed the catalog in 2012 with a VeriSign Class 3 code-signing certificate (SHA-1), under the old cross-signing program. It is not WHQL-signed.
  - Microsoft long allowed such drivers if the end-entity certificate was issued before 29 July 2015 ([kernel-mode code signing policy](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-)).
  - That exception is being withdrawn. From the April 2026 update, Windows 11 24H2, 25H2 and 26H1 evaluate a new kernel trust policy. By default it lets only WHCP-certified kernel drivers load, plus an allow list of widely used cross-signed drivers. Future versions enforce it ([Microsoft Windows IT Pro blog](https://techcommunity.microsoft.com/blog/windows-itpro-blog/advancing-windows-driver-security-removing-trust-for-the-cross-signed-driver-pro/4504818), [The Windows Driver Policy](https://support.microsoft.com/en-US/Windows/Hardware/Drivers/the-windows-driver-policy)).

**Conclusion:** running Roland's driver on Windows 11 would require all of the following:
- modifying Roland's files, which Roland's terms prohibit;
- turning Secure Boot off and enabling test signing;
- turning Memory Integrity off;
- on current Windows 11, also disabling the new kernel trust policy.

This project will not support, document step by step, or distribute any of that.

## 2. USB layout, from Linux kernel history

- **2007:** commit [87823090a8bd](https://github.com/torvalds/linux/commit/87823090a8bd373f34bdb6f1d5cdc5f2f4da4905), "add Roland SH-201 support", added an explicit quirk for `0582:00ad`:
  - interfaces 0 and 1: treated as standard audio streaming interfaces (`QUIRK_AUDIO_STANDARD_INTERFACE`);
  - interface 2: MIDI with fixed endpoints, 1 input and 1 output cable (`QUIRK_MIDI_FIXED_ENDPOINT`).
- Those quirk types are used when an interface carries standard USB-audio or USB-MIDI data but is not marked as an audio-class interface. That is why the class drivers in Windows do not bind to the device.
- **2013:** commit [8e5ced83dd1c](https://github.com/torvalds/linux/commit/8e5ced83dd1c3090c96c4e0614703f0f2a5ba2f4), "remove superfluous Roland quirks", removed the SH-201 entry because the generic Roland quirks can now handle the vendor-specific descriptors. The first release without the entry is Linux 3.11.
- **Since then** the SH-201 falls under the generic rule for Roland devices with vendor-specific interfaces, and the kernel autodetects each interface ([quirks-table.h](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h), [quirks.c](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks.c)):
  - **Audio:** needs an alternate setting with an isochronous endpoint plus USB Audio Class 1 format descriptors.
  - **MIDI:** needs either Roland's class-specific descriptor `06 24 F1 02 <inputs> <outputs>` or standard MIDIStreaming descriptors. MIDI data then uses standard USB-MIDI 1.0 four-byte event packets ([midi.c](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/midi.c)).
- **Not confirmed:** no published SH-201 descriptor dump or user report shows that this autodetection actually works for the SH-201.

## 3. Editor/Librarian 1.10

- The installer is a self-extracting LHA archive that contains an InstallShield setup for "SH-201 Editor" 1.10.0002.
- Components: a stand-alone editor, a librarian, a VST plug-in version of the editor, a small helper executable, HTML manuals, an XML editor definition file, and panel bitmaps.
- Requirements: Windows 2000/XP for the stand-alone editor and the librarian, Windows XP for the plug-in. The plug-in was tested in SONAR 5 and Cubase SX3.
- It talks plain MIDI. Over USB you select the SH-201 MIDI port that Roland's driver provides. Alternatively you can use a MIDI interface connected to both the synth's MIDI IN and MIDI OUT. Roland recommends Local Off when routing through a DAW.
- The stand-alone and plug-in versions cannot run at the same time.
- The panels, judging by the bitmap names, are:
  - a main panel with the two tones (upper and lower);
  - oscillator, filter and LFO panels per tone;
  - patch common and delay;
  - arpeggio, a step grid with velocity and style editing;
  - system common and tempo.

  There is no vocoder panel.
- Libraries are stored as `.shl`. An artist library of 32 patches, which Roland also distributed on its website, ships with the installer.
- **Clean-room note:** we did not open the XML definition file, the executables or the `.shl` file, and we will not use them as a source. Roland's public MIDI Implementation PDF remains the only protocol source.

## 4. Licence terms found

Both readmes say that all files are copyrighted by Roland and that alteration, modification, duplication, distribution and reproduction are prohibited. We found no EULA text in the editor's MSI tables, and no explicit clause about analysis or reverse engineering in either package.

This project's approach:
- read for facts only;
- describe them in our own words;
- never commit or redistribute Roland files (`vendor-private/` is git-ignored).

## 5. Consequences for this project

- **Windows 11:** USB gives neither MIDI nor audio without a driver. The options are:
  - DIN MIDI through a USB-MIDI interface, which works today;
  - a userspace USB transport through Microsoft's WinUSB driver, which is compatible with Secure Boot and Memory Integrity, using libusb. libusb supports isochronous transfers on WinUSB from v1.0.23, and v1.0.26 fixed a Windows isochronous regression ([libusb ChangeLog](https://raw.githubusercontent.com/libusb/libusb/master/ChangeLog)).
- **Windows audio:** a user-mode ASIO driver over WinUSB needs no kernel driver and no Microsoft signing, but it serves ASIO hosts only. System-wide audio (WASAPI) would need our own kernel driver. Under the 2026 kernel trust policy that means WHCP certification with HLK test results, plus an EV code-signing certificate. The project chose the ASIO route (see `spec/SPEC.md`).
- **Linux:** verify that audio and MIDI appear without any driver (`aplay -l`, `arecord -l`, `amidi -l`).
  - Part of this can be done from Windows. WSL 2 with usbipd-win can attach the SH-201 to the WSL kernel, which builds `snd-usb-audio` as a module ([connect USB devices](https://learn.microsoft.com/en-us/windows/wsl/connect-usb), [WSL kernel config](https://raw.githubusercontent.com/microsoft/WSL2-Linux-Kernel/linux-msft-wsl-6.6.y/arch/x86/configs/config-wsl)).
  - Audio over USB/IP is not representative, so the real audio test runs on a native Linux machine.
- **Hardware session, highest priority:** a full descriptor dump (`lsusb -v -d 0582:00ad` or USBTreeView). It should confirm:
  - the vendor-specific interface class;
  - the presence of the `F1 02` descriptor;
  - the endpoint addresses and transfer types;
  - the audio formats and sample rates.

## Open questions

- How WinUSB is installed for a device without Microsoft OS descriptors: a locally signed INF, in the style of Zadig/libwdi, needs a design and a security review.
- Whether more than one process can use the device at the same time over WinUSB. If not, the editor and an ASIO driver need a shared background process that owns the device.
- Steinberg ASIO SDK licence terms versus this project's MIT/Apache-2.0 licence.
- Whether the device needs any vendor-specific initialisation. Linux suggests it does not, but this is unconfirmed.
