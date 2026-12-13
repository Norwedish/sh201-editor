# Roland SH-201 official driver and editor software

Research date: 2026-12-13. Documentation research only. No Roland binaries were downloaded or run.

## 1. What official drivers and editor exist, where are they, which versions, which OS support?

### Takeaway
Roland still hosts SH-201 downloads on its support page. The newest driver is v1.0.0 for Windows 8, and the newest Mac driver is v1.00 for OS X 10.8. The editor/librarian (v1.10) is only offered for Windows XP/2000 and Mac OS 10.6 and earlier. Roland's own knowledge base says nothing newer than Windows 8 / OS X 10.8 was ever released.

### Cited Findings
- Official download page (global): [Roland Support SH-201, Updates & Drivers](https://www.roland.com/global/support/by_product/sh-201/updates_drivers). It lists the following items:
  - SH-201 Sounds: Bass Collection and Pads & Atmospheres (patch downloads)
  - SH-201 Driver v1.0.0 for Windows 8. Its notice says that if SmartScreen appears, click "More info" and then "Run anyway".
  - SH-201 Driver v1.0.0 for Windows 7 32-bit
  - SH-201 Driver v1.0.0 for Windows 7 64-bit
  - SH-201 Driver v1.0.0 for Windows Vista 32-bit. This page says it "also supports ASIO".
  - SH-201 Driver v1.00 for Mac OS 10.8
  - SH-201 Driver v1.00 for Mac OS 10.7
  - SH-201 Driver v1.00 for Mac OS 10.6
  - SH-201 Driver v1.11 for Mac OS 10.5 and earlier
  - SH-201 Editor v1.10 for Mac OS 10.6 and earlier ("latest version of the SH-201 Editor / Librarian", includes patches by Jean-Michel Jarre, Jordan Rudess, Richard Barbieri and Hisashi Saito)
  - SH-201 Editor v1.10 for Windows XP/2000 (same description)
  - SH-201 Windows USB Driver v1.01 for Windows XP or 2000
- The same content is mirrored on the [US support page](https://www.roland.com/us/support/by_product/sh-201) and the [product page](https://www.roland.com/global/products/sh-201). I found no Windows editor build for Vista, 7, 8 or later on any of these pages.
- Roland knowledge base article, updated 2024-06-04: "the last USB drivers released for the SH-201 supported Windows 8 and Mac OSX 10.8 (Mountain Lion). If you are using a later version system, you will need to use [a separate Audio/MIDI interface]". It suggests MIDI In/Out and the audio outputs to an external interface as the alternative. — [Roland KB: SH-201 Connecting to a Computer](https://support.roland.com/hc/en-us/articles/204678499-SH-201-Connecting-to-a-Computer)
- The same article says to check on a PC that the SH-201 shows up in Device Manager under "Sound, video, and game controllers". On a Mac it should show up in Audio MIDI Setup. — same source
- Product specs: the connector is labelled "USB Connector (AUDIO/MIDI)". The box contained a CD-ROM with "USB Driver, Editor, Librarian". The editor is described as a VSTi: "A VSTi software editor is included, which allows SH-201 sounds to be manipulated from within a VSTi-compatible host software sequencer". — [Roland product page](https://www.roland.com/global/products/sh-201)
- The synth was produced from June 2006 to March 2010, and the SH-01 Gaia succeeded it. — [Wikipedia](https://en.wikipedia.org/wiki/Roland_SH-201)
- A Logic Pro Help thread says there was no driver for OS X 10.9 — [Logic Pro Help](https://www.logicprohelp.com/forums/topic/90346-os-x-109-mavericks-w-roland-sh-201). I only saw the search snippet, not the full thread.

### Inferences
- The newest Windows driver is the "Windows 8" package, so the last officially supported Windows version is 8 (8.0 or 8.1 is not specified). Windows 10 and 11 are not officially supported.
- The editor/librarian was never updated past v1.10, and it only has XP/2000 (Windows) and Mac OS 10.6 and earlier builds. It is unclear whether it runs on Vista or 7. The Roland page lists no editor for those, but the driver page does.
- Roland suggests an external MIDI interface as a workaround, which implies the USB port is not usable with Roland's own tools on current OSes.

### Gaps
- I did not verify the file names, file sizes, release dates or readme contents of each download. The Roland pages show only a licence agreement before the download, and I did not download anything.
- It is not stated whether the editor's VSTi is 32-bit only. The v1.10 XP/2000 package would make that very likely, but I found no source saying so. Treat it as unverified.
- I did not read the Roland KB articles "General: How do I install the driver on Windows10/11?" and "General: Windows 10/11 Drivers are not installed automatically". They appear as related links on the SH-201 article.

## 2. USB IDs, descriptors and class compliance

### Takeaway
The SH-201 is USB VID 0x0582 (Roland) and PID 0x00AD. Roland's own pages say the USB port carries both MIDI and audio, and Roland ships its own driver. I found no source confirming whether the device is USB-MIDI class-compliant, and no descriptor dump.

### Cited Findings
- USB ID: 0582:00AD, "SH-201" by Roland Corp. The Windows hardware ID is `USB\VID_0582&PID_00AD`. — [Manuals+ USB database](https://manuals.plus/devices/usb/0582/device/00ad); also listed at [the-sz.com](https://the-sz.com/products/usbid/index.php?v=0x0582) and [DeviceHunt](https://devicehunt.com/view/type/usb/vendor/0582?page=2)
- The Manuals+ page lists the device in the Linux `snd_usb_audio` module aliases as `usb:v0582p00add*dc*dsc*dp*ic*isc*ip*in*`. — [Manuals+](https://manuals.plus/devices/usb/0582/device/00ad)
- Roland says "Both MIDI and audio can be routed through the USB port" and calls the connector "USB Connector (AUDIO/MIDI)". — [Roland product page](https://www.roland.com/global/products/sh-201)
- Wikipedia says the SH-201 "acts as a USB audio interface". This is a secondary source. — [Wikipedia](https://en.wikipedia.org/wiki/Roland_SH-201)
- An Apple Community post says the SH-201 does both audio and MIDI over USB and shows up in Audio MIDI Setup on a Mac. — [Apple Community](https://discussions.apple.com/thread/2178371?page=2)

### Inferences
- The device exposes at least MIDI and audio over a single USB connection, so it is a composite or audio-class device and not MIDI-only.
- A device-specific `snd_usb_audio` alias suggests Linux has a matching entry for this ID, possibly a quirk. It would be a generic alias if the device were purely class-compliant. This is weak evidence. I did not read the kernel source (`sound/usb/quirks-table.h`), so I cannot say whether the SH-201 is class-compliant.
- Roland shipped a Vista driver with ASIO support and an XP driver. That suggests the device does not rely on Windows' built-in MIDI class driver, but this is not proof.
- Forum users using an SH-201 on a Windows 10 install with only a modified .inf file (see section 3) suggests the hardware works fine once any driver binds to it. It does not prove class compliance.

### Gaps
- The USB descriptors (bDeviceClass, interfaces, MIDI streaming or audio control) are not published in anything I found. A `lsusb -v` dump, a linux-hardware.org probe or the SH-201 owner's manual's technical section would settle it.
- I did not search the Linux kernel source or ALSA docs directly for an SH-201 quirk entry.
- I did not confirm audio specs (sample rates, bit depth, channel count).

## 3. Why the old driver and editor fail on Windows 10 and 11, and the workarounds

### Takeaway
Roland's Windows 8 driver stopped working or installing for users after Windows 10. Users report the cause as driver signing. A user modified the .inf and installed it with test signing, and had to redo that after major Windows updates. Roland has not published a fix or an official reason.

### Cited Findings
- On 2015-10-13 a user reported that the Win 8 driver did not work after upgrading from Windows 7 x64 to 10. — [Roland Clan, "Windows 10"](https://www.rolandclan.com/forum/t/50897-windows-10)
- A user suggested running Windows XP or 7 in a VMware VM. He noted the VST editor would not work inside a DAW this way, but the standalone editor and librarian would. — same thread
- A user wrote in 2016 that he wanted to reverse engineer the drivers and release open-source versions. — same thread
- The user `korakios` posted a modified driver, "Sh-201_Win10_drivers.zip", with 32-bit and 64-bit folders (the attachment is now "file not available"). He said Windows would not install it by default "because I modded the inf files". The procedure was:
  - run `bcdedit -set loadoptions DISABLE_INTEGRITY_CHECKS` and `bcdedit -set TESTSIGNING ON`
  - reboot
  - in Device Manager, pick the unknown SH-201 device and choose Update driver, "Have disk"
  - ignore the warnings, install, then revert the bcdedit settings and reboot

  He said audio and MIDI both worked. — same thread
- Another user said he had to disable UEFI Secure Boot for `TESTSIGNING ON` to work. — same thread
- korakios said "after every major [update] of windows 10 the driver is disabled but it's easy to redo the steps". A second user confirmed the driver was gone after a Windows update in December 2017. — same thread
- In 2018 a user reported on Windows 10 that driver installation, output and MIDI worked, but the audio input was distorted "like a ring modulator". — same thread
- korakios tried ASIO4ALL, which needed a 64-sample buffer and was not stable. He said he could live with about 96 samples of latency using the SH-201's own ASIO panel, which has a "lowest latency" tick box. — same thread
- Several tutorial videos, which I did not watch in full, say to install the Windows 8 drivers on Windows 10 following a procedure. The search snippets say to "uninstall and repeat the procedure" after Windows updates and to paste lines into an .inf (the snippet mentions "RDIF1065"). — [YouTube: Installing Roland SH-201 drivers on Windows 10](https://www.youtube.com/watch?v=LOpLmlB3244); [YouTube: Sync SH-201 arpeggiator](https://www.youtube.com/watch?v=_qlMqZEqkCU)
- A Facebook group post says the Win8 driver can be installed in compatibility mode on Windows 11, "although it may..." (truncated). — [Facebook group](https://www.facebook.com/groups/889238101217667/posts/2951329858341804)
- Workarounds that avoid the Roland driver:
  - SysEx librarian over the MIDI DIN ports ([Gearspace thread](https://gearspace.com/threads/need-to-backup-my-sh-201-software-too-old-computer-too-new.1081701), which I could only see as a snippet because the page returned 403, and the [KVR video](https://www.kvraudio.com/video/up-downloading-patchbanks-from-roland-sh-201-on-any-windows-mac-systems-now-solved-with-sysex-dump-22358))
  - Gaia Tool (suggested in a thread about the SH-01 Gaia) — [Vintage Synth Explorer forum](https://forum.vintagesynth.com/viewtopic.php?t=82373)
  - an old XP laptop kept off the network — same thread
  - a Web MIDI patch library app (see section 5) — [Facebook post](https://www.facebook.com/groups/889238101217667/posts/2359043424237120)
- Spectrasonics' Omnisphere 3 hardware guide says Windows users should consult its article about using SysEx on Windows, and Mac users should use the standard MIDI jacks. — [Spectrasonics](https://support.spectrasonics.net/manual/Omnisphere3HW/3/en/topic/setting-up-the-sh-201)

### Inferences
- The forum evidence points to the Windows driver signing requirement (and later Windows 10 changes) as the cause, not a hardware fault. The working fix was an .inf edit plus test signing. The re-disabling after feature updates is also consistent with a signing or attestation problem. No source states the cause outright, so this is an inference.
- The Windows 8 driver may be 32-bit and 64-bit (the modified package had both folders), so bitness alone does not explain the failure. I did not see a Roland statement on this.
- The editor is a 32-bit era VSTi or standalone, and for 64-bit DAWs it would need to be bridged. This is not verified (see section 1 gaps).
- The audio input distortion reported on Windows 10 suggests the Roland audio driver has format or bit-depth problems. This is a single report.
- Windows 11 specifically: I found only the Facebook snippet. I found no detailed Windows 11 source and no confirmation that the test-signing procedure still works on Windows 11 with Secure Boot or HVCI (memory integrity) enabled.

### Gaps
- I found no official Roland statement on why the driver fails on Windows 10/11.
- I did not verify the YouTube video content (the page returned no transcript) and the Facebook post is truncated.
- Hosting or distributing the modified .inf package may conflict with Roland's licence terms, which forbid modification and redistribution. See the licence text on the [Roland download page](https://www.roland.com/global/support/by_product/sh-201/updates_drivers/b93ba0f9-8d33-48b4-9319-c33a843faa22/). This is relevant to any project plan.

## 4. Does the Roland driver add anything beyond a class MIDI driver?

### Takeaway
It provides at least an ASIO audio driver (Vista package) and the audio and MIDI ports the editor uses. I found no documentation on extra MIDI ports or latency figures.

### Cited Findings
- The Vista driver "also supports ASIO (Steinberg Audio Stream I/O Interface)". — [Roland downloads](https://www.roland.com/global/support/by_product/sh-201/updates_drivers)
- Users describe an "sh201 asio panel" with a "lowest latency" option, and they ran about 96 samples with it. — [Roland Clan](https://www.rolandclan.com/forum/t/50897-windows-10)
- Users report audio and MIDI working through USB after installing the modified driver. — same thread
- An old tutorial claims that after driver installation "all software MIDI and USB functionality will be as specified in the SH-201 documentation". It is a YouTube snippet. — [YouTube](https://www.youtube.com/watch?v=_qlMqZEqkCU)

### Inferences
- The driver is a vendor audio driver (ASIO, WDM) with MIDI ports. Whether the MIDI part is custom or standard is unknown.

### Gaps
- No source on the number of MIDI ports exposed (for example, one port for both playing and editor SysEx, or separate ports), on latency, or on the driver's internal structure. The SH-201 owner's manual and MIDI Implementation chart were not read.

## 5. The editor's architecture, and what it uses

### Takeaway
The editor is a VSTi plug-in plus a standalone librarian. It talks to the synth with standard Roland SysEx over MIDI, and SysEx works without the USB driver over the DIN MIDI ports.

### Cited Findings
- The editor is described as a "VSTi software editor" that runs inside a VSTi-compatible host, and the box included "Editor, Librarian". — [Roland product page](https://www.roland.com/global/products/sh-201)
- The Roland KB says the SH-201 integrates "with music software applications as well as the Roland editor application" over USB, or via a separate MIDI interface with the same functionality. — [Roland KB](https://support.roland.com/hc/en-us/articles/204678499-SH-201-Connecting-to-a-Computer)
- Forum users say patches can be backed up and restored with a generic SysEx librarian, and no onboard dump command exists, so a "dump request" has to be sent from the computer. — [Vintage Synth Explorer forum](https://forum.vintagesynth.com/viewtopic.php?t=82373)
- A poster there wrote SH-201 SysEx uses model ID 0x16, and the SH-01 Gaia uses 0x41. He posted an SH-201 request `F0 41 7F 00 00 16 11 10 00 00 00 00 00 09 58 0F F7`, and asked others to verify it, so it is unverified. — same thread
- A community developer converted SH-201 library `.shl` files to pure SysEx and wrote a Web MIDI API patch librarian web app (beta). He reads patch data with PowerShell. — [Facebook post](https://www.facebook.com/groups/889238101217667/posts/2359043424237120)
- Another user says a SysEx method "works on any Windows and Mac systems", with no USB and no driver. — [YouTube](https://www.youtube.com/watch?v=a3SwAV-MMvI)
- The Roland product page also says the arpeggiator patterns are "Full programmable with PC editor software". — [Roland product page](https://www.roland.com/global/products/sh-201)

### Inferences
- The editor and librarian only need MIDI SysEx, so an editor that talks to the DIN MIDI ports or to any MIDI port the OS provides should work without the Roland driver. The existing community tools back this up.
- The framework the official editor was built on (e.g. its UI toolkit) is unknown. Roland's other editors of that era were often VST wrappers, but I found no source for that, so I am not claiming it.

### Gaps
- No MIDI Implementation chart or SysEx address map was read. The `.shl` format and the Roland Developer documentation were not read either.
- No information on the editor's internals, such as the toolkit or whether VST and standalone share a core.
- Gaia Tool (grauw.nl) is mentioned for the SH-01, not the SH-201, and it is unconfirmed whether it supports the SH-201. The thread's moderator thought it "looks good" but said he does not own an SH-201.
