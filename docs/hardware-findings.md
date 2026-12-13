# Hardware findings

Facts measured on a real SH-201. Raw captures stay in the git-ignored `captures/` folder; this document holds only the conclusions.

## Session 1 — 2026-12-13 (discovery, read-only)

**Setup**
- Windows 11 Pro 25H2 (build 26200) with Secure Boot and Memory Integrity on, and no Roland driver installed.
- WSL 2 with a separate Ubuntu 26.04.1 LTS distro (kernel 6.18.58.1-microsoft-standard-WSL2). The SH-201 was attached through usbipd-win (USB/IP).
- The native Linux test on the laptop (Zorin OS) was not done and moves to session 2.
- Tools: `tools/hw-discovery.ps1` and `tools/hw-discovery.sh`. Only Identity Requests and RQ1 data requests were sent. Nothing was written to the synth.

### Windows 11 without a driver
- Windows shows **one** device node, `USB\VID_0582&PID_00AD`, named "SH-201", with status Error and problem code 28 (no driver installed). There are no child nodes per interface: the device class is vendor-specific, so Windows does not load its composite-device driver.
- Hardware IDs: `USB\VID_0582&PID_00AD&REV_0100` and `USB\VID_0582&PID_00AD`.
- Compatible IDs: `USB\COMPAT_VID_0582&Class_FF&SubClass_02&Prot_02` down to `USB\Class_FF`.
- There is no MIDI port and no audio endpoint for the SH-201.

### USB descriptors

**Device**

| Field | Value |
|---|---|
| USB version and speed | 1.1 (`bcdUSB` 1.10), full speed, 12 Mbit/s |
| Device class | `FF/00/FF` (vendor-specific) |
| Control endpoint packet size | 8 bytes |
| VID:PID and release | `0582:00AD`, `bcdDevice` 1.00 |
| Strings | Manufacturer "Roland", product "SH-201", no serial number |
| Configuration | 1 configuration, 3 interfaces, 161 bytes in total |

**Interfaces**

| Interface | Alt | Class/Sub/Proto | Endpoints | Purpose |
|---|---|---|---|---|
| 0 | 0 | `FF/02/02` | none | Audio to the synth, idle |
| 0 | 1 | `FF/02/02` | `0x01` OUT, isochronous, adaptive, 288 bytes, every 1 ms | Audio to the synth (playback) |
| 1 | 0 | `FF/02/01` | none | Audio from the synth, idle |
| 1 | 1 | `FF/02/01` | `0x82` IN, isochronous, asynchronous, 288 bytes, every 1 ms | Audio from the synth (recording) |
| 2 | 0 | `FF/03/00` | `0x03` OUT bulk, 32 bytes; `0x84` IN bulk, 32 bytes | MIDI |
| 2 | 1 | `FF/03/00` | `0x03` OUT bulk, 32 bytes; `0x84` IN interrupt, 32 bytes, every 1 ms | MIDI (the setting Linux uses) |

**Class-specific descriptors.** The interfaces are vendor-specific, but they carry standard formats:
- **Interfaces 0 and 1, alt 1:** a USB Audio Class 1 `AS_GENERAL` descriptor (PCM) and a `FORMAT_TYPE` I descriptor: 2 channels, 3-byte subframes, 24-bit resolution, and a single sample rate of 44 100 Hz.
- **Interface 2, alt 0:** Roland's descriptor `06 24 F1 02 01 01`, meaning 1 MIDI input port and 1 MIDI output port.
- **No AudioControl interface.** Without one, Windows' built-in USB audio driver cannot drive the streaming interfaces, even with a custom INF.

### Linux (WSL 2, kernel 6.18)
- `snd-usb-audio` binds all three interfaces through the kernel's generic Roland support. No SH-201-specific kernel entry is needed. In WSL the module had to be loaded with `modprobe`.
- ALSA creates card "SH201" with:
  - one playback and one capture PCM device ("USB Audio");
  - one MIDI port, "SH-201 MIDI 1".
- The WSL kernel has no `/proc/asound`, so the discovery tool now finds the card through sysfs.
- Found later, during Task 12: the WSL kernel is built without the ALSA sequencer (`CONFIG_SND_SEQUENCER` is not set). Raw MIDI, which `amidi` uses, works. Programs that use the sequencer, such as `midir`, see no ports in WSL.
- Audio playback and recording were not tested, because USB/IP is not representative for audio. That test moves to native Linux in session 2.

### MIDI protocol
- **Identity:** the request `F0 7E 7F 06 01 F7` gets the reply `F0 7E 10 06 02 41 16 02 00 00 00 03 00 00 F7`. That is device ID `10`, family code `16 02`, family number `00 00` and software revision `00 03 00 00`, exactly as the MIDI Implementation documents.
- **Whole-patch request:** one RQ1 per patch (address `20 nn 00 00`, size `00 00 15 42`) returns **22 DT1 messages**, one per parameter block: Common, two Tones, Delay, Reverb, Arpeggio Common and 16 arpeggio patterns.
  - That is 1526 bytes per patch: 1240 data bytes plus 22 × 13 bytes of framing.
  - The gaps between blocks in the address map are not transmitted.
- **Full read:** all 32 user patches were read. That is 704 DT1 messages and 48 832 bytes, with no checksum errors. The 12-character patch name at the start of every Common block decodes correctly.
- **Speed:** a patch takes about 0.6 s, including USB/IP overhead. This is approximate.

### The backup against the parameter tables
This check ran later, during Task 10, on the session 1 backup. It was a local run, and the data stays out of the repository.
- **Round trip:** reading the backup, building the 32 patches and writing them back gives a file that is byte-for-byte identical to the original.
- **Ranges:** every stored value of every parameter in the Common, Tone, Delay, Reverb and Arpeggio Common tables lies inside its documented range.
- **LFO tempo sync:** 60 of the 64 tones store 0. The MIDI Implementation prints this switch as "ON, OFF" (0 = ON), but the backup fits 0 = OFF much better. The tables use 0 = OFF until session 2 confirms it.

### Panel behaviour
In a 30-second capture the owner moved filter cutoff and resonance, filter-envelope sliders and LFO knobs, pressed waveform buttons and played notes. The system settings were unchanged.
- **Knobs and sliders send Control Change messages on channel 1:**
  - CC 74 (filter cutoff);
  - CC 71 (resonance);
  - CC 82 (filter envelope attack);
  - CC 83 (see below);
  - CC 19 (LFO1 depth 2, according to the Owner's Manual).

  Playing the keyboard sends Note On/Off on channel 1.
- **Waveform buttons sent nothing, and no SysEx arrived at all.** With these settings, panel edits of parameters that have no CC number are not reported. The Owner's Manual says the "Transmit Edit Data" system setting reports them, which still has to be verified.
- **CC 83** is not in the Owner's Manual's CC table. It came from a filter-envelope slider, alongside CC 82 (attack), and the sustain and release numbers (28, 29) never appeared. This strongly suggests that CC 83 is the upper filter envelope **decay**, and that the manual's CC 88 for that parameter is a misprint. This still has to be confirmed by moving only the decay slider.

### Consequences
- **Spec:** the USB layout assumption is confirmed.
- **Windows:** WinUSB goes on the whole device. libusb then claims interface 2 for MIDI, and later interfaces 0 and 1 for audio. All three share one device binding.
- **USB audio (V3: audio bridge, then ASIO):** 24-bit stereo at 44.1 kHz in both directions. Playback is adaptive, so no feedback endpoint is needed, and recording is asynchronous.
- **Editor:** it can mirror CC-mapped parameters live. Other parameters are refreshed by reading the temporary patch again (RQ1), or reported through Transmit Edit Data once that is verified.
- **Initialisation:** Linux needed no vendor-specific initialisation for MIDI.

### Moved to session 2
- Native Linux on the laptop (Zorin OS): driver binding, audio playback and recording.
- The CC 83 confirmation (move only the filter-envelope decay slider) and the behaviour with Transmit Edit Data on.
- Restore behaviour: DT1 write timing, and whether a DT1 to a user slot is stored without pressing WRITE. This writes to the synth and needs the owner's explicit approval. Moved on to Checkpoint C, where restore is tested on hardware; session 2 only reads.
- The remaining PDF ambiguities:
  - Bank Select and Program Change numbering;
  - the delay feedback display;
  - the LFO tempo sync polarity;
  - the D Beam Assign order;
  - whether the lower-tone CC numbers 102–119 work, since the MIDI Implementation chart does not list them.
