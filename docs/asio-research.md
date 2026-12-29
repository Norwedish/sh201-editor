# Research: an ASIO driver for the SH-201

Date: 2026-12-29. Desk research, before the audio trial on the SH-201 (`spec/SPEC-audio-bridge.md`). Nothing here has been tried on the SH-201 itself, unless it says so.

## Conclusion

- **It can be done** in user mode over WinUSB, without a kernel driver. Others have done it for comparable devices, one of them a Roland/EDIROL synth with almost the same USB layout.
- **It shares most of its USB work with the audio bridge.** So the bridge's USB part should be designed for both from the start, whenever the driver itself is released.
- **Recommended shape:** the editor keeps the USB connection, and the driver is a small DLL in the DAW that gets the sound from the editor through shared memory.
- **Recommended licence:** GPLv3 for that DLL only. The rest stays `MIT OR Apache-2.0`.
- **What it does not solve:** ASIO carries no MIDI. A DAW still cannot play the synth's notes over USB without something extra.

## What the owner decided (2026-12-29)

- **Release:** the driver is part of 0.3.0.
- **Shape A:** either the editor or the DAW has the synth. That differs from the recommendation, and costs editing sounds while the DAW uses the synth. It gives the lowest latency, and shape B stays possible later.
- **Licence:** GPLv3 for the driver only.
- **MIDI:** through a loopback, in 0.3.0. The driver passes it on while the DAW has the synth, and the editor otherwise.

The spec is `spec/SPEC-daw-driver.md`.

## What others have built

| Project | Device | What it shows for us |
|---|---|---|
| [NazEtner/sd90](https://github.com/NazEtner/sd90) (Rust, GPL-3.0) | EDIROL SD-90, full speed, three vendor interfaces: playback, recording, MIDI | An ASIO driver over WinUSB in Rust. Sends packets of 282, 288 or 294 bytes where 320 is the maximum |
| [AruEsse/um2asio](https://github.com/AruEsse/um2asio) (C++, MIT) | Behringer UM2, full speed, 48 kHz | Reports ten minutes without an error at 48 samples, with 2 ms in and 5 ms out |
| [Youpo/openEMUdriver](https://github.com/Youpo/openEMUdriver) (LGPL-2.1+) | E-MU 0404 USB | One transfer per USB frame, reported to work at 44.1 kHz too |
| [devfrp/ua101-rs](https://github.com/devfrp/ua101-rs) (Rust, MIT/Apache-2.0) | Roland/EDIROL UA-101, **high speed** | Gave up WinUSB for UsbDk, a third-party kernel driver, because WinUSB cannot vary the packets within a transfer |

These are the projects' own claims. For the GPL and LGPL projects only the documentation was read, not the code, and it should stay that way unless our own component takes the same licence.

**Why the UA-101's problem is not ours:** it needs a packet every 0.125 ms, and WinUSB's transfers cover whole milliseconds, so one transfer always holds eight packets. The SH-201 is a full-speed device with one packet per millisecond, so one transfer can hold exactly one packet, of any length.

## What this means for the audio trial

- **Sending:** one transfer per packet, 1000 a second. `WinUsb_WriteIsochPipeAsap` takes no packet lengths and cuts a longer buffer at the endpoint's maximum. This way of sending is proven on the SD-90 and the UM2, so the risk for the SH-201 is now small, but not gone.
- **The pace:** send as many samples as the last packet from the synth held. The SD-90 and UM2 drivers do this, and so does Linux for the SH-201.
- **Receiving:** also one packet per transfer, with about 16 waiting. A long queue here costs no latency, because each packet is delivered when it arrives.
- **The margin for sending** is what costs latency. The UM2 needed 4 ms; at 3 ms it had one dropout in ten minutes. The trial should try 2, 3, 4, 6 and 8 ms.
- **Two traps:** the offset in a packet's result counts from the start of its transfer, not of the buffer. And the two interfaces must be switched on one after the other, not at the same time.

## Does the PC's sound come back in the recording?

The SH-201's Owner's Manual (p. 55) draws it:
- **Normally not.** Sound from the PC goes to the OUTPUT jacks, not back to USB.
- **With EXT IN as an oscillator's wave,** it does: the PC's sound goes through the synth, and the result goes to both the OUTPUT jacks and USB. That is a feature, for filtering a track with the synth, but a DAW that plays its own input back would then make a loop.
- **The INPUT jacks** are always part of the sound over USB.

Still **HW-UNVERIFIED**; the trial checks it.

## What an ASIO driver is

- **A DLL that the DAW loads into its own process,** as a COM object, with about twenty functions. A crash in it takes the DAW down.
- **Installing:** registered under `HKEY_LOCAL_MACHINE\SOFTWARE\ASIO`, which needs administrator rights. Our installer already has them, because it installs for all users. No signature from Microsoft is needed.
- **64-bit only** at first. A 32-bit DAW needs a DLL of its own, built and tested apart.
- **Updating** the DLL fails while a DAW uses it, so the installer has to handle that.
- **Sample rate:** 44.1 kHz only, so the DAW's project must be 44.1 kHz too.
- **No conversion:** the synth's clock sets the pace of the DAW. The sound is recorded bit for bit, unlike through a virtual cable.

**The price of using it:** most DAWs use one ASIO driver at a time. With ours chosen, the DAW's whole output goes to the SH-201's OUTPUT jacks, and a second audio interface cannot be used next to it. Someone who listens through the PC or records more devices is better off with the audio bridge and a virtual cable or mixer.

## Who holds the USB connection

Only one program can open the SH-201 over WinUSB, and the editor needs it for MIDI.

| Shape | For | Against |
|---|---|---|
| A. The DLL opens the SH-201 itself | Least work, lowest latency | The editor cannot connect while the DAW runs, and the other way round |
| **B. The editor holds it, and the DLL gets the sound through shared memory (recommended)** | Editor and DAW work together. Little extra work once the bridge exists. V1's MIDI stays as it is | The editor must run. One more thread switch, so slightly more latency |
| C. A background process holds it, for the editor and the DLL | Cleanest: the DAW works without the editor's window | Most work. MIDI moves out of the editor, so V1's tested connection changes. One more process to install, update and repair |

B can become C later, if the USB and audio part stays a crate that knows nothing of the window. In B, the driver can start the editor when a DAW selects it.

**One source at a time:** while a DAW plays to the synth, the editor's TO SYNTH is off, and it says why. TO PC and REC keep working next to the DAW.

## Latency

**HW-UNVERIFIED,** estimated from the UM2 driver at the same packet rate: about 3 ms in and 6 to 8 ms out at a 64-sample buffer in shape A, and a little more in shape B. The audio bridge aims at 20 ms or less, with a virtual cable's own latency on top.

## MIDI for the DAW

Over WinUSB the SH-201 is not a MIDI port for other programs. So a DAW can record what the owner plays on the synth, but it cannot play the synth itself, unless one of these is used:
- **A MIDI interface** on the synth's MIDI jacks. This works today, but then the editor's MIDI must stay on USB for sound to work.
- **A MIDI loopback.** Windows 11 has had them built in since 2026 (Windows MIDI Services), and older tools do the same. The editor would pass notes between the synth and one side of it, and the DAW uses the other side. No driver of our own is needed.
- **A virtual MIDI device** made by the editor through Windows MIDI Services. Neater, but it needs Microsoft's newer SDK.

The second is small compared with the ASIO driver, and useful with a virtual cable too. It is outside V3's audio modules, so it needs the owner's decision.

## Licence and name

This is a reading of Steinberg's texts, not legal advice.
- **The ASIO SDK** is available under GPLv3 or Steinberg's own free licence. The latter needs an agreement signed by Steinberg, in the owner's full legal name and with an address, before anything is published. It also forbids passing the SDK on.
- **Without the SDK:** several projects describe the interface themselves and publish under MIT. Steinberg's FAQ says its terms apply to closed-source programs that use the SDK "or ASIO interface technology", so this is a grey area.
- **Recommended:** the DLL under GPLv3, in a crate of its own. GPLv3 allows our MIT/Apache-2.0 crates inside it. The editor is a separate program that shares only memory with it, and keeps its licence.
- **The name:** "ASIO" may not be part of a product's name. The driver would show as "SH-201 (USB)", and the module and crate are better called `daw-driver` than `asio-driver`. The documentation has to say: "ASIO is a registered trademark of Steinberg Media Technologies GmbH."

## Testing

- **In CI, without the SH-201 or a DAW:** a small test host loads the DLL without registering it, with the emulator as the source of sound. The SD-90 and UM2 projects both have such a host.
- **By hand:** at least two DAWs. The SD-90 project found that one DAW refuses a driver without outputs while another accepts it.

## Sources

- [Steinberg: ASIO under GPLv3](https://www.steinberg.net/developers/asiosdk-open/) and [the FAQ about its own licence](https://forums.steinberg.net/t/asio-sdk-proprietary-licensing-faq/1044024)
- [Microsoft: WinUsb_WriteIsochPipeAsap](https://learn.microsoft.com/en-us/windows/win32/api/winusb/nf-winusb-winusb_writeisochpipeasap)
- [Microsoft: Windows MIDI Services in Windows 11](https://blogs.windows.com/windowsexperience/2026/02/17/making-music-with-midi-just-got-a-real-boost-in-windows-11)
- SH-201 Owner's Manual, pp. 54–55
