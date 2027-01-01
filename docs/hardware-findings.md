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
- Native Linux on the laptop (Zorin OS): driver binding, audio playback and recording. Answered in session 2, part B.
- The CC 83 confirmation and the behaviour with Transmit Edit Data on: answered in session 2, part A.
- Restore behaviour: DT1 write timing, and whether a DT1 to a user slot is stored without pressing WRITE. This writes to the synth and needs the owner's explicit approval. Moved on to Checkpoint C, where restore is tested on hardware; session 2 only reads.
- The remaining PDF ambiguities, all answered in session 2, part A:
  - Bank Select and Program Change numbering;
  - the delay feedback display;
  - the LFO tempo sync polarity;
  - the D Beam Assign order;
  - whether the lower-tone CC numbers 102–119 work, since the MIDI Implementation chart does not list them.

## Session 2 — 2026-12-14, part A: Windows over WinUSB

**Setup:**
- **PC:** the owner's, Windows 11 Pro 25H2 (build 26200). Secure Boot and Memory Integrity were on; both were read from the system before the session.
- **Connection:** the SH-201 was on USB port `Port_#0002.Hub_#0002` (device instance `USB\VID_0582&PID_00AD\8&1B878445&0&2`).
- **Tools:** the spike (`crates/usb-transport/examples/spike.rs`) compared nusb 0.2.9 and rusb 0.9.4.

The logs stay local, in `captures/session-2/`.

### Binding WinUSB by hand, following the approved design
- **Compatible IDs without a driver:** `USB\COMPAT_VID_0582&Class_FF&SubClass_02&Prot_02` and its shorter forms, and `USB\Class_FF&SubClass_02&Prot_02` and its shorter forms. There is no `USB\MS_COMP_WINUSB`, so Windows never picks WinUSB on its own.
- **The manual route:** Device Manager's "Let me pick" route offered "Universal Serial Bus devices → WinUsb Device", as the design assumed. Afterwards the device had:
  - service `WINUSB`;
  - `winusb.inf` from Microsoft, version 10.0.26100.9818;
  - class USBDevice;
  - no problem code and no DeviceInterfaceGUIDs.
- **Opening:** nusb and rusb both opened the device without a DeviceInterfaceGUID.
- **Detection:** nusb does not list the SH-201 while it has no driver. The editor and the setup helper have to find a driverless SH-201 through Windows' PnP API.
- **Undo:** uninstalling the device in Device Manager removed its node. The SH-201 came back without a driver (code 28) after a second hardware scan or after the cable was plugged in again. Windows did not bind WinUSB again.

### MIDI over USB
- **Identity and patches:** the identity reply arrives after 7 ms. A whole-patch RQ1 returns 22 DT1 messages: the first after about 21 ms, then about one every 24 ms, so about 530 ms in total.
- **All 32 user patches:** all arrived complete. 31 are byte-identical to the session 1 backup. Patch D-3 differs in one parameter (upper MIX/MOD balance), which the owner had changed and saved since session 1. With the spike started once per patch, the 32 patches took 19.7 s.
- **One event per USB packet:** the SH-201 sends every 4-byte USB-MIDI event in a USB packet of its own. A patch takes 521 packets.
- **Code Index Numbers:** SysEx uses 0x4 and ends with 0x5, 0x6 or 0x7. Channel messages use 0x8, 0x9, 0xB and 0xC. Note Off arrives as status 8n, not as Note On with velocity 0.
- **Exclusive access:** while one program has the SH-201 open, a second cannot open it at all. Windows reports error 5, "Access denied", whichever crate either program uses.
- **The device buffers events:** while no program reads, the SH-201 keeps up to 64 events, or 65 counting the one in the USB endpoint. It sends them as soon as reading starts. Further events are lost, but the output does not stall after an overflow.
- **Changing the alternate setting loses one packet:**
  - Right after the MIDI interface switches between alt 0 (bulk IN) and alt 1 (interrupt IN), the first IN packet is lost when the device's data toggle does not match.
  - This happened 40 times out of 40 when switching every time, and 0 times out of 40 without a switch.
  - The SH-201 apparently does not reset its data toggle on SET_INTERFACE, while Windows does.
  - WinUSB also appears to select alt 0 when the interface is opened.
- **No Active Sensing:** System Common has Transmit Active Sensing off (offset 0x16), so none arrives.

### The panel
- **CC 83** is the upper filter-envelope decay. Moving only that slider sent CC 83 alone, 0–127 on channel 1. The Owner's Manual's CC 88 is a misprint.
- **Lower-tone CCs:** with the lower tone selected for editing, these controls sent CC 102, 104, 106, 110 and 114, as the Owner's Manual says:
  - filter cutoff;
  - resonance;
  - filter-envelope decay;
  - amp-envelope attack;
  - LFO1 rate.

  The other lower-tone numbers were not tried.
- **Transmit switches:** these are System Common 0x11, 0x14 and 0x15. On the panel (Owner's Manual p. 69): hold CANCEL and press TAP, press PRESET and then BANK C, and press NUMBER 5–7. The owner turned on Transmit Edit Data, Program Change and Bank Select, and keeps them on.
- **Transmit Edit Data:** editing a parameter without a CC number on the panel sends a DT1 for that one parameter of the temporary patch. Examples are the OSC1 waveform (Tone offset 0x00) and the LFO1 shape (0x27). Parameters with a CC number still send only the CC.
- **Patch selection:** it sends CC 0 = 87, then CC 32 = 0 for USER or 64 for PRESET, then Program Change 0–31 for A-1 to D-8. With Transmit Edit Data on, a DT1 to System Common 0x00–0x02 (bank MSB, bank LSB, program) follows 5 ms later.
- **LFO tempo sync:** lighting the TEMPO SYNC button sent 1, and turning it off sent 0. So 1 means ON; the MIDI Implementation prints the values in the wrong order.
- **Delay feedback:** on the panel you hold FX ON and turn TIME. That sets raw values 49–98, which the tables read as 0 to +98 %, in steps of 2 around 49. Negative values cannot be set from the panel.
- **D Beam assign:** assigning filter cutoff, resonance and LFO1 rate stored 7, 8 and 17. That matches the order of the 37 targets in the tables. D Beam polarity stayed 0 (normal).

### Consequences
- **Design:** the approved WinUSB setup works as designed, including the undo.
- **USB crate:** nusb, chosen by the owner. Both crates behaved the same. nusb is pure Rust, is maintained, and opens in 2–6 ms instead of 20–23 ms. It does not support isochronous transfers yet, which the V3 audio work needs.
- **Transport (Task 16):**
  - stay on alt 0 and never change the alternate setting;
  - on connect, read and discard what the synth queued, then send the identity request;
  - send the identity request again if the reply is incomplete;
  - keep the device open for the whole session, since nothing else can open it.
- **Editor:** recommend Transmit Edit Data on, and mirror the DT1 edits and patch changes it reports.

## Session 2 — 2026-12-14, part B: the laptop (native Linux)

**Setup:** the owner's laptop with Zorin OS 18.2 (based on Ubuntu 24.04) and kernel 7.0.0-44, reached over SSH. The SH-201 was plugged straight into a USB port.

### Driver binding
- **No setup needed:** the kernel bound `snd-usb-audio` by itself.
  - **ALSA card:** card 1, "SH201" ("Roland SH-201 at usb-0000:00:14.0-5, full speed").
  - **MIDI ports:** raw MIDI port `hw:1,0,0`, "SH-201 MIDI 1", and sequencer client 20 with port "SH-201 MIDI 1".
  - **Kernel log:** "Quirk or no altset; falling back to MIDI 1.0".
- **ALSA sequencer:** present (`/dev/snd/seq`), unlike in WSL 2.
- **Access:** the owner's account had access to MIDI and audio through the desktop session's device permissions. It is not in the `audio` group, and no udev rule was needed.

### MIDI
- **ALSA tests of the midir backend (Task 12):** both pass. SysEx round-trips through a virtual device that the port list shows, and removing that device is reported as Disconnected.
- **Backup:**
  - `tools/hw-discovery.sh --backup` (amidi) read all 32 user patches: 704 DT1 messages, no checksum errors.
  - `midi_check backup` read them through midir in 17.1 s. All arrived complete, and all are byte-identical to the amidi backup.
- **Unplugging:** with `midi_check monitor` running, the owner played notes and then pulled the USB cable. The transport reported Disconnected 2.5 s after the last note and ended normally.
- **Port name:** midir names the port `SH-201:SH-201 MIDI 1 20:0`, including the sequencer client and port numbers.

### Audio
- **Formats:**
  - **Playback:** interface 0 alt 1, 24-bit (S24_3LE) stereo at 44 100 Hz, adaptive, in packets of up to 288 bytes.
  - **Recording:** interface 1 alt 1, same format, asynchronous.
  - **Coupling:** the kernel runs recording in implicit-feedback mode and lists playback endpoint 0x01 as its sync endpoint, so the two streams are coupled.
- **Playback:** a 440 Hz test tone at −20 dBFS played cleanly, first on the left and then on the right.
- **Recording:** 20 s of the owner's playing arrived with peaks around −11 dBFS and an RMS level around −25 dBFS on both channels. Played back through the SH-201, it sounded clean.
- **Volume:** the VOLUME knob does not change the USB audio level (Owner's Manual p. 55).

### Consequences
- **Linux:** needs no driver, no setup and no udev rule, for MIDI or audio. The Linux setup guide (Task 27) can say so.
- **Tasks:** Task 12 and Task 15 are complete.
- **V3 audio bridge:** the Windows bridge has to handle the same coupling between recording and playback that Linux uses (implicit feedback). This is still to be worked out.

## Session 2 — 2026-12-14, part C: the setup helper, and the restores on Windows and Linux

**Setup:**
- **Windows:** the owner's Windows 11 Pro PC (build 26200), with Secure Boot on and Memory Integrity on and running. The SH-201 was on the same USB port as in part A (`Port_#0002.Hub_#0002`), without a driver since the undo of part A (code 28). The editor, `sh201-usb-setup.exe` and `usb_check` were cross-compiled in WSL with MinGW.
- **Linux:** afterwards, the SH-201 moved to the laptop of part B, for the restore over ALSA.

### The setup helper and the editor
- **Before the setup:** connecting over USB showed "The SH-201 has no USB driver yet", from the PnP check (problem code 28).
- **Setup:**
  - **Start:** "Set up USB access" started `sh201-usb-setup.exe` through a UAC prompt. The helper is unsigned, so the prompt names no publisher.
  - **Result:** after the owner approved, the node ran WinUSB from `winusb.inf` without a problem code.
  - **Connection:** the editor connected at once. Identity: `F0 7E 10 06 02 41 16 02 00 00 00 03 00 00 F7`, device ID 17.
- **Driver selection:**
  - **The list:** the node has no setup class while it has no driver. Its class driver list, built from `winusb.inf` alone with excluded drivers allowed, offers "WinUsb Device" (install section `WINUSB`).
  - **The install:** `DiInstallDevice` installed that driver.
- **Undo:** `sh201-usb-setup --undo`, through a UAC prompt, uninstalled the node and scanned for hardware once. The SH-201 was back without a driver (code 28) at once. The manual undo in part A had needed a second scan or plugging in again.
- **Device IDs:** Windows spells the same instance ID differently in its two device lists.
  - **All nodes:** lower case, `8&1b878445&0&2`.
  - **Present nodes:** upper case, `8&1B878445&0&2`.
  - **The code:** it compares them without regard to case.

### Backup and restore over WinUSB (Checkpoint C)
- **Backup:** `usb_check backup` read all 32 user patches in 17.1 s. All were complete, and all were byte-identical to the Linux backup from part B.
- **Restore:**
  - **Approval:** the owner approved the write first.
  - **What was written:** `usb_check restore` wrote the same backup: 704 DT1 messages, with 40 ms after each message and 250 ms after each patch, in 38.5 s.
  - **Check:** the backup afterwards was byte-identical again, 32 of 32.
- **Opening:** `UsbMidiTransport::open` took 32 to 34 ms, including the device list.
- **A first restore attempt:** it was cut short by the session's own PowerShell pipeline. `Select-Object -First` stopped reading the tool's output, so the log ended after the first patch. A backup straight after it was still 32 of 32 identical, because the restore writes the data that is already there. The restore was then repeated with full logging.

### Backup and restore over ALSA (the laptop)
- **Port:** the kernel bound `snd-usb-audio` again by itself, and midir found `SH-201:SH-201 MIDI 1 20:0`.
- **Backup:** `midi_check backup` read all 32 user patches in 17.1 s. All were complete and byte-identical to the backup from part B.
- **Restore:**
  - **Approval:** the owner approved the write first.
  - **What was written:** `midi_check restore` wrote that backup with the same pauses as on Windows, in 36.3 s.
  - **Check:** the backup afterwards was byte-identical again, 32 of 32.

### Consequences
- **Tasks:**
  - Task 16 and Task 17 are complete.
  - Task 19's "no driver yet" message is verified.
- **Checkpoint C:** it passes over the loopback (CI), over ALSA on Linux and over WinUSB on Windows.
- **Restore timing:** 40 ms after each message is safe over both transports. Shorter gaps were not tried.

## Session 2 — 2026-12-14, part D: live editing on the laptop

**Setup:** the laptop of part B, over ALSA, with `midi_check` (Task 20). The SH-201 held the patch the owner had chosen.

- **The temporary patch:** `midi_check temporary` read it with one RQ1, as the editor does when it connects: 22 blocks in 534 ms, like a user patch. The five knobs of the editor stood at Cutoff 51, Resonance 60, Env Depth +11, AMP Level 100 and Drive 100.
- **Single-parameter DT1s:** the owner approved `midi_check burst`.
  - **What it did:** it wrote each of the 64 upper-tone parameters one step away, read the temporary patch back, and wrote the original patch back after each round.
  - **Result:** all 64 writes arrived at gaps of 20, 10, 5 and 2 ms. At 2 ms, the 64 writes took 138 ms.
  - **Afterwards:** the temporary patch was exactly as before.
- **Consequence:** the editor's 20 ms between parameter writes is safe over ALSA with room to spare. Over WinUSB the same rates are not measured yet, so the 20 ms stays.
- **Panel knobs (`midi_check monitor`):** with the upper tone chosen, the owner turned KEY FOLLOW and ENV DEPTH from one end to the other.
  - **CC values:** both sent CC values across the whole 0–127, CC 30 and CC 81, although KEY FOLLOW's raw range is 44–84 and ENV DEPTH's is 1–127.
  - **The CC value is not the raw value:** it is the knob position, which the SH-201 maps onto the parameter's range.
- **Other messages in the same run:**
  - **Choosing the upper tone:** a single-parameter DT1 to Common 0x12, "Keyboard Part" (Transmit Edit Data).
  - **Choosing a patch:** Bank Select 87/0, a Program Change, and a DT1 to System Common 0x00–0x02 with bank and program (`57 00 02` for user patch 3).
- **The mapping (`midi_check ccmap`):**
  - **Method:** with the owner's approval, it sent every CC value of four upper-tone parameters to the synth, read the tone block back after each, and wrote the original patch back. The temporary patch was exactly as before afterwards.
  - **ENV DEPTH (raw 1–127):** CC 0 and 1 give 1; from 2 on, the raw value is the CC value.
  - **KEY FOLLOW (raw 44–84):** three CC values per step, with a wider middle step: CC 61–67 gives 64 (0).
  - **OSC1 Coarse Tune (raw 28–100) and Fine Tune (raw 14–114):** steps of one or two CC values, symmetric around CC 64, which falls in a middle step of three values. No simple formula gives every measured step, so the editor keeps the measured steps as tables (`sh201_core::cc`).
- **HW-UNVERIFIED:** that OSC2's and the lower tone's parameters with the same ranges use the same steps.

## Session 2 — 2026-12-14, part E: the editor with the SH-201 on Windows

**Setup:** the owner's Windows PC, the SH-201 back on `Port_#0002.Hub_#0002` without a driver, and a Windows build of the editor at `bfffb62`.

- **USB setup:** "Set up USB access" installed WinUSB again through a UAC prompt, and the editor connected.
- **Patch read:** the five knobs showed the temporary patch at once.
- **Editor to synth:** the owner dragged the knobs while playing, and the sound followed. The editor's 20 ms between parameter writes worked over WinUSB too.
- **Synth to editor:** turning CUTOFF, RESONANCE and ENV DEPTH on the synth moved the editor's knobs. ENV DEPTH in its middle position showed 0, so the CC mapping of part D holds.
- **Patch change:** choosing another patch on the synth made the editor read it again. The knobs showed 51, 60, +11, 100 and 100, the values `midi_check temporary` had read from that patch in part D.
- **AMP Level:**
  - **What the owner saw:** some jumps, which they put down to the synth's ageing, dirty potentiometers.
  - **Why the editor shows them:** it shows what the synth sends and sends nothing back for incoming values, so the jumps are the synth's own values.
  - **Another possible cause:** a first touch of a knob also replaces the stored value with the potentiometer's position.
- **WinUSB:** it stayed bound after the test.

## 2026-12-15: the PATCH and PATCH SETTINGS areas on Windows (Task 22)

**Setup:** the owner's Windows PC, the SH-201 over WinUSB, and a Windows build of the editor at `3c9a8be`.

- **Both directions:** every control of the two areas worked, from the editor and from the synth.
- **EXT IN:** turning AUDIO FILTER CUTOFF and RESONANCE on the synth moved the editor's knobs. So the SH-201 sends CC 2 and CC 4 for them, as the MIDI Implementation chart says.

## 2026-12-15: the system settings on Windows (Task 22a)

**Setup:** the owner's Windows PC, the SH-201 over WinUSB, and Windows builds of the editor at `22ae577` and `3435194`. The owner made every write through the editor, and set each setting back afterwards.

- **RQ1 of System Common:** the SH-201 answers it with one DT1 of the whole block. The SYSTEM area showed the synth's own settings, among them Channel 1, Transmit Edit Data and MIDI-USB Thru on, the metronome on REC-ONLY at level 5, and the D Beam sensitivity at 8.
- **DT1 to System Common:**
  - **Sent:** a new D Beam sensitivity and a new metronome level.
  - **Read back:** after a reconnect, the editor read the new values from the synth.
  - **Note:** the Owner's Manual says that Roland's own editor cannot edit the recorder's settings, yet the SH-201 takes the metronome level by DT1.
- **Master Tune:** a DT1 changes the tuning at once. A drag could not land on 440.00 Hz again, which led to the centre and detent of commit `3435194`.
- **Transmit Edit Data:** CANCEL with OCT UP on the synth changed TRANSPOSE, and the editor followed. So the SH-201 sends system settings too.
- **The app on Windows:**
  - no text selection;
  - a right click opens no menu;
  - F5, Ctrl+R, Ctrl+F and Ctrl+P do nothing;
  - the editor's zoom keys still work.

## 2026-12-16: the patch bar on Windows (Task 22b)

**Setup:** the owner's Windows PC, the SH-201 over WinUSB, and a Windows build of the editor at `8cb30cb`.

- **At the start:** the synth was on PRESET D-8, "INIT PATCH", with Receive Program Change and Bank Select off. The patch keys were disabled under the warning.
- **Choosing:** with both receive switches turned on in SYSTEM, the editor chose USER D-4 with Bank Select and a Program Change. The synth switched, and the editor read the new patch and showed its name. The owner turned the switches off again afterwards.
- **Unsaved edits:** the confirmation came when another patch was chosen while the patch was EDITED.
- **WRITE:**
  - **Dialog:** it named the slot, USER D-4, and the patch it would replace.
  - **Write:** two writes to USER D-4 stored the temporary patch, each checked by reading the slot back. The 22 DT1s went out 40 ms apart.
  - **Content:** the owner had changed the upper tone's OSC pitches, and kept them in the slot on purpose.
- **Not checked on its own:** renaming. The name's DT1 goes to the temporary patch like every other parameter.

## 2026-12-16: backup in the editor on Windows (Task 23)

**Setup:** the owner's Windows PC, the SH-201 over WinUSB, and a Windows build of the editor at `7a06599`.

- **Backup:**
  - **Time:** Back up now read the 32 user patches in about 17 s, as fast as the CLI tools (17.1 s in session 2).
  - **File:** `SH-201 backup 2026-12-16 22-27-55.syx` in `Documents\SH-201 Editor\Backups`, which the editor created. It held 704 DT1 messages and 48,832 bytes, with the same size and layout as the CLI tools' `all-user-patches.syx`.
- **Against the backup of 2026-12-14 17:44 (`captures/20261214-174458-linux`):**
  - **Identical:** 26 of 32 slots, byte for byte.
  - **Different:** A-4, A-7, B-8, D-4, D-6 and D-8. The owner confirmed saving all six since then. D-4 holds the OSC pitches of Task 22b.
- **The window:**
  - **Progress:** the bar ran to 32 of 32, then "Saved as" named the file.
  - **Open folder:** it opened the folder in Explorer.
  - **Other file…:** it opened the Windows Open dialog. The backup of 2026-12-14 listed its 32 slots with their names.
- **Monitor:** PrintWindow often missed the modal window and caught WebView2 halfway through a frame. The owner's own view was correct.
- **Not checked yet:** a restore from the editor. The owner chose to do it later.

## 2026-12-17: the installers, and restores from the editor (Tasks 23 and 26)

**Setup:**
- **Files:** the first test build of the release workflow (run 49915290501, at `52b8bc9`).
- **Windows:** the owner's PC, with the SH-201 over WinUSB.
- **Linux:** the laptop, with Zorin OS 18.2.

The owner ran the checks alone and reported the results.

- **The Windows installer:**
  - **A, installing:** it installed for all users after a UAC prompt. It asked nothing about USB, as the SH-201's port already ran WinUSB, and the editor connected.
  - **B, uninstalling:** the uninstaller offered the undo. With Yes, it removed the setup.
  - **C, installing again:** the installer offered the setup, as the SH-201 had no driver again. With Yes, the helper set up WinUSB, and the editor connected.
  - **Afterwards:** the owner uninstalled the editor again. On 2026-12-17 the SH-201's node at Port_#0002.Hub_#0002 still ran WinUSB from `winusb.inf`, so that uninstall kept the setup.
- **The deb on the laptop:** it installed with apt, and the editor worked with the SH-201 over ALSA. The AppImage was not tried.
- **Restores from the editor:**
  - **What was restored:** first USER A-1 alone, then all 32, on Windows and on the laptop.
  - **Check:** each time the editor reported every slot read back as written. The read-back compares the whole patch.
  - **Not done:** on Windows no backup followed, so there is no byte comparison of the whole set.

## 2026-12-17: the editor's undo of the USB setup on Windows (Task 26a)

**Setup:**
- **PC:** the owner's, with the SH-201 at Port_#0002.Hub_#0002, running WinUSB from `winusb.inf`.
- **Editor:** a test build at `357d0f2`, with `sh201-usb-setup.exe` next to it.
- **Record:** the monitor captured the editor's window. Windows' own logs give the times: `C:\Windows\INF\setupapi.dev.log` and Kernel-PnP/Configuration.

- **The undo:**
  - The editor was connected over USB. SETTINGS listed "port 2 of hub 2, plugged in now", and the undo asked for a confirmation first.
  - After the confirmation the editor showed "Not connected" before the UAC prompt appeared, so it ended the session over USB first.
  - `setupapi.dev.log`: `DiUninstallDevice` of `USB\VID_0582&PID_00AD\8&1B878445&0&2` at 21:07:21, with SUCCESS. Kernel-PnP then logged the node as deleted (event 420) and as configured again without a driver (event 400, Driver Name null).
  - The window then said that the setup was undone, and "The SH-201 has no USB setup on this PC."
- **Setting it up again:**
  - Connect gave "The SH-201 has no USB driver yet", with Set up USB access and the new line "You can undo it later in Settings."
  - The first UAC prompt was declined. The editor said "Nothing was changed: the setup needs your permission in Windows' prompt."
  - With Yes, `DiInstallDevice` ran at 21:12:47, with SUCCESS, in 0.5 s. The editor connected and said "USB access is set up."
  - Afterwards the node ran WinUSB from `winusb.inf` again, plugged in and without a problem.
- **Side notes:**
  - The first Connect, at 21:06, said "No SH-201 found on USB". That was right: the synth was still off.
  - The monitor saw `sh201-usb-setup.exe` running once more, at 21:06:12, for under 2 s. `setupapi.dev.log` has no device action at that time, and the editor showed no outcome, so neither of the editor's two buttons started it. What started it is not known.
  - The setup took 0.5 s, less than the monitor's 2-second check, so the monitor missed that run.

## 2026-12-19: V1 acceptance (Task 28)

**Decision:** the owner accepted V1 on the strength of the checks above ("Vink maar af als succesvol"). Hardware session 3 (`docs/hardware-session-3.md`) was not held.

### The success criteria

| Criterion (`spec/SPEC.md`) | Result | Evidence |
|---|---|---|
| Checksum and codec tests pass on all examples from the Roland PDF | Met | CI, on Windows and Linux, on every push |
| The emulator answers RQ1 for all 32 user patches and the temporary patch | Met | CI, on every push |
| Backup then restore is byte-identical, on the emulator and on hardware | Met | Emulator: CI. Hardware: 32 of 32 byte-identical after a restore over WinUSB and over ALSA (session 2, part C). Through the editor: every slot read back as written, on Windows and on Linux (2026-12-17) |
| A knob in the UI sends the correct DT1 (emulator) | Met | CI: the session tests and the smoke test |
| Windows 11 with Secure Boot and Memory Integrity on connects over WinUSB | Met | Session 2, parts A, C and E; the installer of 2026-12-17 |
| Linux connects over USB without extra drivers | Met | Session 2, part B, on Zorin OS; the deb of 2026-12-17 |
| DIN MIDI: automated tests on both platforms; hardware when an interface is available | Met, hardware pending | The loopback and midir tests in CI on Windows and Linux. No interface is available (the owner, 2026-12-19) |
| This document has session 1's dump, driver status and measurements | Met | Session 1 |
| CI builds the installers and the AppImage | Met | The release workflow's test builds of 2026-12-16 (run 49915290501) and 2026-12-19 (run 50529577540, at `83996de`): the installer (2.3 MB), the AppImage (78.5 MB) and the deb (3.7 MB), with the draft release skipped, as it should be without a tag |

### Accepted without a hardware test

The owner accepted these without trying them on the hardware. Their `HW-UNVERIFIED` markers and the guides' notes stay until someone does.
- **The AppImage** on the laptop (Task 26). The deb was tested.
- **Listening** to a library patch through the temporary patch (Task 25).
- **More about this** on Windows: whether the browser gets the part after `#` (Task 27).
- **The lower tone's** KEY FOLLOW, PITCH and DETUNE CCs, and OSC 2's and the lower tone's CC steps.
- **Write gaps** below 20 ms over WinUSB, and the SH-201's receive limit.
- **DIN MIDI** on hardware.

## 2026-12-21: The randomizer on the SH-201 (Task 35)

**Setup:** the owner's Windows 11 PC, the SH-201 over WinUSB, and the release build at `aaf3687`, without the emulator. The owner chose a patch on the synth, then used the RANDOM window while playing. Only the temporary patch was written.

**What was tried:** Random patch several times, Undo and Redo, Vary at 20 and 60 %, and a morph from the current patch to a user slot, dragged slowly while a note was held, then let go.

**Result:** "alles werkte zoals het moest": everything worked as it should.
- **Block writes:** the SH-201 takes whole blocks written to its temporary patch and plays them. The steps wrote Common, the tones, Delay, Reverb and Arpeggio Common at 40 ms, and no read-back reported a difference. This answers Open Question 1 of `spec/SPEC-randomizer.md`, so the single-parameter fallback is not needed.
- **Undo and Redo:** they brought the earlier and the later sounds back.
- **The morph:** the sound followed the slider, through single DT1s 20 ms apart, and letting go made a step without an error. The owner: "het mengde goed wanneer ik dat wilde".
- **The usable bounds:** the owner is content with the first proposal ("de random stand is prima voor wat het moet doen"), so `random::BOUNDS` stays as it is.

**Still open then:** the 16 arpeggio pattern blocks written to the temporary patch, which Listen writes and the randomizer never does. Answered on 2026-12-29, below.

## 2026-12-21: An arpeggio style, read from the SH-201

**What:** for the pattern editor's spec (`spec/SPEC-arp-seq-editor.md`), the owner chose one of their user patches with an arpeggio style on the synth and saved it in the editor's library. Its 16 pattern blocks were read from that file. Nothing was written to the synth. The patch's name and data stay out of git.

**Found:**
- **Original Note:** 7 rows are in use, and their Original Notes rise from Note 1 upward. All 7 are MIDI note numbers between 40 and 75. The 9 rows not in use, Notes 8 to 16, hold 128.
- **Steps:** only the values 0 and 127 occur. The rows in use have between 1 and 11 steps at 127 within the first 16 steps, and End Step is 16.
- **The arpeggio settings:** motif PHRASE, grid 1/16, Accent 100.

**What it means:**
- **Original Note:** 128 is OFF, a row not in use, and 0–127 is the row's note. With PHRASE, the rows' notes measured from the lowest row's are the phrase's intervals, as the Owner's Manual describes (p. 66–67).
- **Steps:** 0 is Rest, and 127 is On.

**Still open then:** that 128 is Tie, that other velocities play as such, and whether the rows must keep their order. The first two were answered on 2026-12-29, below.

## 2026-12-29: The pattern editor on the SH-201 (Task 41)

**Setup:** the owner's Windows 11 PC, the SH-201, and the release build at `5d14fb3`, without the emulator. The arpeggiator ran with HOLD and the motif PHRASE while the owner edited the pattern in the PATTERN window. Only the temporary patch was written.

**What was tried,** all while the pattern played:
1. the starting pattern Up and down;
2. a note taken away and put back;
3. a new pitch between two others, which moves the rows above it;
4. a note's velocity dragged from the lowest to the highest;
5. a Tie on step 2 after a note on step 1;
6. Undo, a few times;
7. the motif UP (L) with three keys held.

**Result:** all seven good. The owner heard the changes as they should be ("eigenlijk hoorde je de veranderingen zoals het zou moeten").
- **Single DT1s** inside a pattern block are taken, and played at once.
- **Whole pattern blocks** written to the temporary patch are taken and played, and no read-back reported a difference.
- **The values:** 128 is Tie, and velocities other than 127 play as such. With PHRASE, the pitches play as intervals from the key pressed.
- **The motif:** with UP (L), the SH-201 plays the held keys instead of the pattern's pitches.

**Not tried:** rows whose Original Notes do not rise, which the editor never writes; and Listen itself, whose 22 blocks are now all of a kind that the SH-201 has taken in its temporary patch.

## 2026-12-31: The audio trial over WinUSB on Windows (Task 43)

With `trial` from `crates/usb-audio`, on the owner's PC with the editor closed. One transfer per packet, 16 waiting to be received.

### Step 1: receiving

- **Endpoints:** WinUSB reports 288 bytes per millisecond for both `0x01` and `0x82`, isochronous, as the descriptors say.
- **Without a gap:** three runs of 10, 45 and 3 seconds while the owner played. Not one packet was bad or missing, and none was read late. The run of 45 seconds was meant to take ten minutes; it was stopped early at the owner's request.
- **Packets:** only 264 and 270 bytes, about nine to one, as 44.1 kHz asks.
- **The longest wait** between two packets was 1.4 ms (the runs of 10 and 3 seconds).
- **The clock:** 44 102 Hz by the PC's clock, 51 to 52 ppm fast. The converter has to follow that.
- **The level:** peaks up to -16 dBFS in these runs.
- **Alternate setting 1** of the MIDI interface has the interrupt endpoint, as Linux showed.

### Step 2: sending

- **Short packets reach the synth.** A tone of 440 Hz at -20 dBFS for a minute, in packets of 264 and 270 bytes with 4 waiting: all 60,000 were sent on time, and the owner heard an even, clean tone.

### Step 3: both at once, with MIDI

Six runs of a minute with the tone, sending as many frames as arrived, and reading the temporary patch every 5 seconds over the same connection:

| Waiting to be sent | Bad packets, both ways | Ran dry | Fewest waiting | Patch readings the same |
|---|---|---|---|---|
| 8 ms | 0 | 0 | 7 | 12 of 12 |
| 6 ms | 0 | 0 | 5 | 12 of 12 |
| 4 ms | 0 | 0 | 3 | 12 of 12 |
| 3 ms | 0 | 0 | 2 | 12 of 12 |
| 2 ms | 0 | 0 | 1 | 12 of 12 |
| 4 ms, every processor busy | 0 | 0 | 2 | 10 of 12, 2 incomplete |

- **The PC's sound does not come back** in the synth's sound with the patch of that moment: 440 Hz was at -129 dBFS while the synth was silent. With EXT IN it does; see below.
- **Silence** from the synth is at about -80 dBFS.
- **Reading a patch** takes 0.53 s during sound, as it does without.
- **MIDI on a busy PC:** the trial reads one MIDI packet at a time. On a thread of normal priority it then lost packets, and in two more runs without sending only 4 of 24 readings were the same. With the "Pro Audio" priority, 24 of 24 were. So whatever reads MIDI next to the sound needs that priority, or several reads waiting, as V1's transport has. That transport has not been tried on a busy PC.
- **"Busy":** once, selecting alternate setting 1 of interface 0 failed with Windows error 170 while another thread was starting to read MIDI. The trial now asks again for up to half a second. It helped in the longer run below: the second try worked, after 4 ms.

### With EXT IN as an oscillator's wave

A run of a minute with the tone, 4 ms waiting, OSC 1 on EXT IN, and the owner holding a key:

- **The PC's sound comes back,** as the Owner's Manual says: 440 Hz at -32 dBFS in the synth's sound, against -129 dBFS without EXT IN. So a recording then holds the PC's sound too, and a DAW that plays its own input back would make a loop.
- **No gaps:** no bad packets either way, and the stream to the synth never ran dry.
- **MIDI:** 12 complete readings, one of them different from the first. The owner had moved a control near the end, which explains it.

### Step 4: ten minutes with silence

Both ways at once, with 2 ms waiting to be sent, and reading the temporary patch every 5 seconds:

- **From the synth:** 600,005 packets, none bad or read late; the longest wait was 1.7 ms.
- **To the synth:** 600,007 packets, and the stream never ran dry. **One packet was reported as failed.** Its cause and its moment were not recorded. It would be a gap of at most 1 ms.
- **MIDI:** 120 of 120 readings the same.
- **The margin:** 2 ms holds, with one failed packet in ten minutes. Whether a larger margin prevents that is not known, because the longer run was done with 2 ms only.

### MIDI over the WinUSB layer of our own (Task 44)

MIDI now goes over the same open SH-201 as the sound, without `nusb`. Tested with `usb_check` on Windows; "with sound" means that the synth's sound was received and as much silence was sent meanwhile:

- **Opening** takes 30 ms, the discard of old MIDI included.
- **Backup:** 32 of 32 patches complete in 17.1 s, and the same with and without sound.
- **Restore:** the same 32 patches written back twice, once with sound, in 38.5 s each. Read back afterwards, 32 of 32 were identical both times.
- **Sound meanwhile:** 72,729 packets over three runs, none bad, and the stream to the synth never ran dry.
- **The editor** (the owner's check): it connects, edits live in both directions, and reports it when the cable is pulled out. With the cable back in, **Connect** works again. Unplugging while the sound runs: see below.

### The streams of Task 45

Tested with `usb_check --sound`, which receives the synth's sound and sends silence with 4 ms waiting:

- **While reading the 32 patches** (17 s): every packet good both ways, none lost, never ran dry, and 32 of 32 patches identical.
- **Unplugging:** the first transfers that fail end with Windows error 31, not with one of the codes for a device that is gone. So after a failed MIDI transfer the editor looks whether Windows still lists the SH-201. In the second try, MIDI reported Disconnected, and the sound ended by itself with the same reason, after 3 bad packets from the synth and 8 to it.

### The synth through the PC (Task 47)

A minute with `listen play`, to Windows' default device, a virtual mixer, while the owner played:

- **Nothing went wrong:** 60,000 packets from the synth, none bad, no dropout, and never too much waiting.
- **Latency: 10.6 ms** from the USB port up to and including the sound device's buffer, with 3 ms spare. It is calculated from what waited in the buffers. What the virtual mixer and the sound card add after that is not in it.
- **The owner heard** a clean sound, and felt no delay between key and sound.
- **HW-UNVERIFIED:** the latency on a real sound card, without a virtual mixer.

### The AUDIO area in the editor (Checkpoint H2, 2027-01-01)

The owner tried the editor's AUDIO area and strip on the synth:

- **The owner heard** a clean sound, and approved the area and the strip as they are.
- **The recording** of 88.5 s is a valid 24-bit, 44.1 kHz WAV file with sound in it, its peak at about -8 dBFS.
- **Played back,** the recording had no faults that the owner could hear.
- **After a restart of the editor,** the sound starts by itself once the synth is connected.

### The PC's sound to the synth (Task 51, 2027-01-01)

- **The owner heard** music from the PC on the synth, clean, also with TO PC on at the same time.
- **The sources were output devices at first,** through WASAPI's loopback. With a virtual mixer nearly all of those are silent: its sound is at its inputs. So TO SYNTH now lists the input devices.
- **Measured with an emulated synth:** about 18 to 26 ms from Windows' mixer to the packet for the synth, without the 4 ms of packets before it. Windows gives this sound 10 ms at a time.
- **Dropouts:** none from "everything except the editor" and from most inputs in 3 to 5 s. The inputs of one virtual mixer had one to four in the first 3 s, while the waiting sound grew from 3 to at most 11 ms.
- **Longer use:** the owner then used the editor for a longer time with TO PC and TO SYNTH both on, and heard no dropout.
