# Building an SH-201 editor without a driver

An open-source SH-201 editor in Tauri is feasible, and the research does not support building a driver at all. The editor needs only SysEx over MIDI, which the official MIDI Implementation documents in full: Roland RQ1/DT1 messages, model ID `00 00 16`, and an address map covering System, the temporary patch and 32 user patches. A custom Windows kernel or UMDF driver would need an EV certificate and Microsoft Partner Center signing, and the retail result would not reach Windows Update, so it is disproportionate for this project. The one fact that decides the driver question is still missing: **nobody has published the SH-201's USB descriptors** (VID `0582`, PID `00AD`), so class compliance is unconfirmed. Everything else in the plan is built so it survives either answer: a Rust backend on `midir` for MIDI, a protocol core separate from the transport, a hardware-free emulator for tests, and the DIN MIDI jacks as a guaranteed fallback. Prior art is thin: no open SH-201 editor exists, only a small unlicensed Python backup script. The main legal constraints are Roland's no-modification licence on its binaries, which rules out redistributing the community's modified driver, and the AGPL on KnobKraft and JUCE, which limits what code can be copied or linked. The plugin phase is the riskiest part of the roadmap, mainly because DAWs handle plugin-originated SysEx poorly. The report states what is unverified at each point and ends with a task list ordered by how much each task de-risks.

## The driver question hinges on one USB descriptor dump

**Roland's last SH-201 drivers target Windows 8 and Mac OS X 10.8.** The download page lists Windows XP/2000, Vista, 7 and 8 drivers, and the Vista driver "also supports ASIO" ([Roland downloads](https://www.roland.com/global/support/by_product/sh-201/updates_drivers)). Roland's knowledge base, updated 2024-06-04, tells users on later systems to use a separate audio/MIDI interface ([Roland KB](https://support.roland.com/hc/en-us/articles/204678499-SH-201-Connecting-to-a-Computer)). The official editor (v1.10) exists only for Windows XP/2000 and Mac OS 10.6 and earlier. Roland's own compatibility notices mark the plug-in editor "Cannot work" on 64-bit Windows 8 ([Roland news 12102601](https://proav.roland.com/de/support/support_news/12102601), seen via a search summary).

Forum evidence points to driver signing as the reason the Windows 8 driver fails on Windows 10. A user posted a driver with edited `.inf` files, installed with `bcdedit` test-signing and integrity checks off. Audio and MIDI then worked, but the driver was disabled again after major Windows updates. Another user had to disable Secure Boot, and a third reported distorted audio input ([Roland Clan thread](https://www.rolandclan.com/forum/t/50897-windows-10)). Nothing was found that confirms the Windows 8 package runs on Windows 11 with Secure Boot or memory integrity on. The only Windows 11 claim is a truncated Facebook snippet about compatibility mode ([Facebook group](https://www.facebook.com/groups/889238101217667/posts/2951329858341804)).

Class compliance is the open question. Windows 11 ships two class drivers, `usbaudio.sys` and the new `USBMidi2-ACX` from Windows MIDI Services, and Microsoft states that class-compliant devices need no third-party driver. A device that needs a vendor driver cannot use either ([Microsoft MIDI docs](https://microsoft.github.io/MIDI/kb/how-to-switch-between-class-drivers/)). The SH-201 carries MIDI and audio over one USB port ([Roland product page](https://www.roland.com/global/products/sh-201)) and shipped with a vendor driver including ASIO. That is consistent with vendor-specific interfaces, but it is not proof, because Roland also shipped drivers for class-compliant devices. On Linux the evidence is mixed. A 2007 kernel commit added "Roland SH-201 support" ([Linux commit 87823090](https://android-kvm.googlesource.com/linux/+/87823090a8bd373f34bdb6f1d5cdc5f2f4da4905)). The current `quirks-table.h` no longer contains the string "SH-201", but it has a catch-all for vendor-specific Roland devices (VID `0x0582`, `QUIRK_AUTODETECT`) ([quirks-table.h](https://raw.githubusercontent.com/torvalds/linux/master/sound/usb/quirks-table.h)). A USB ID database lists a `snd_usb_audio` module alias for `0582:00AD` ([Manuals+](https://manuals.plus/devices/usb/0582/device/00ad)). The most likely Linux outcome is that `snd-usb-audio` binds and exposes an ALSA MIDI port with no custom driver, but no user report confirms it.

**Signing options.** Attestation signing requires an EV code-signing certificate and a registered Hardware Developer Program account, and attestation-signed drivers aimed at retail are not distributed through Windows Update ([Microsoft Learn](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation)). Test-signing mode works for development only. The practical ladder is therefore:

1. Do nothing if the SH-201 is class-compliant.
2. Otherwise, if the SH-201 uses vendor-specific interfaces, give the editor its own USB transport (libusb on Linux, WinUSB on Windows), which needs no kernel code. Whether a WinUSB-only INF package needs a signed catalog on Windows 11 was not verified.
3. In every case, document the DIN-MIDI fallback.

Writing a SysEx path over vendor-specific USB endpoints would also require reverse engineering the transport, since no protocol documentation or libusb project for the SH-201 exists. That makes the DIN path the safe default rather than a last resort.

## The SysEx protocol is documented, with fixable gaps

I read the official MIDI Implementation (v1.00, 2006-03-01) ([Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)). It uses standard Roland framing: `F0 41 <dev> 00 00 16 <cmd> <addr×4> <data|size×4> <sum> F7`, with RQ1 = `11` and DT1 = `12`. The checksum is (128 − (sum of address and data bytes mod 128)) mod 128. The note author verified the PDF's worked examples, for instance the temp-patch request `F0 41 10 00 00 16 11 10 00 00 00 00 00 15 42 19 F7`. The address map has three top-level blocks: System at `01 00 00 00`, the Temporary Patch (edit buffer) at `10 00 00 00`, and User Patches 001–032 at `20 nn 00 00`. A patch holds Common (33 B), two Tones (64 B each), Delay, Reverb, Arpeggio Common and 16 arpeggio patterns of 32 steps (66 B each). Multi-byte values use a nibble convention (for example Master Tune as four nibbles, tempo as three), and DT1 data above 256 bytes is chunked at about 20 ms intervals.

The coverage maps neatly onto the requested feature set. Live knobs can use about 80 documented control changes (Owner's Manual p.72, [Roland OM](https://cdn.roland.com/assets/media/pdf/SH-201_OM.pdf)), but waveform, filter type and slope, LFO shapes and destinations, effect detail, the patch name, system settings and all arpeggio data are **SysEx-only**. No NRPN or RPN is documented. The sensible design is to use DT1 for everything as the single source of truth and use CC only as optional input from the hardware. Backup is 32 RQ1 messages and restore is replaying the returned DT1 messages. A community file of exactly those 32 requests exists, and the KVR tutorial confirms the method works over DIN MIDI with generic tools ([KVR](https://www.kvraudio.com/video/up-downloading-patchbanks-from-roland-sh-201-on-any-windows-mac-systems-now-solved-with-sysex-dump-22358)). The Python `mido` docs use an SH-201 request as a sample ([mido docs](https://mido.readthedocs.io/en/stable/about_midi.html)).

The gaps are concrete and mostly testable on hardware:

- **Vocoder:** the requested feature set includes vocoder settings, but the address map I read contains no vocoder block. It has an audio filter and an EXT-IN oscillator waveform. Where vocoder parameters live, if anywhere in SysEx, is unresolved.
- **Document errors:** device ID ranges conflict (`10H–17H, 7FH` versus `00H–17H`). A stray GS-style template appears. The Delay Feedback range reads 0–98 but is printed ±98%. CC#88 appears twice in the Owner's Manual table. The LFO tempo-sync polarity is printed as "ON, OFF".
- **Bank numbering:** Bank Select numbering mixes decimal and hex, so MSB 87 with LSB 0 or 32 is the likely mapping, unverified.
- **Replies and writes:** how many DT1 messages come back for a whole-patch RQ1 is unknown. The GAIA SH-01 sends one per block, 25 for its temp patch ([Grauw blog](https://www.grauw.nl/blog/entry/707/)), so about 22 are expected here. Whether a DT1 to a user address commits immediately, the firmware's receive limits, and the meaning of arpeggio step value 128 are also undocumented.
- **Out of reach:** presets are not addressable and must be read through the edit buffer after a Program Change. Recorder phrases and songs are not in the map.

The GAIA SH-01 uses the same framework (model ID `00 00 41`, same top-level layout, 64 user patches). Its tables cannot be reused, but its engine pattern and Grauw's Apache-2.0 Gaia Tool are the closest architectural reference ([Gaia Tool](https://grauw.nl/projects/gaia-tool/)).

## Prior art is thin, and two licences constrain reuse

The field is nearly empty. The only third-party SH-201 tool found is `r-b-g-b/SH201Librarian`, a basic Python backup/restore script on `mido` with 9 commits and no licence file ([GitHub](https://github.com/r-b-g-b/SH201Librarian)). It should be treated as all-rights-reserved: read it to cross-check behaviour, but do not copy it. A community Web MIDI librarian beta and `.shl`-to-SysEx converter exist only as a Facebook post ([Facebook](https://www.facebook.com/groups/889238101217667/posts/2359043424237120)). Patch Base lists the SH-201 only as "considering" ([Patch Base](https://coffeeshopped.com/patch-base/editor/roland/sh-201)). The official editor's file formats are `.she` (single patch) and `.shl` (library), both undocumented ([KVR](https://www.kvraudio.com/product/soundset-vol-3-for-roland-sh-201-by-rcssound)). Commercial soundsets use them, so import support would unlock existing libraries. Plain `.syx` should be the primary interchange format.

| Project | Licence | Relevance and constraint |
|---|---|---|
| Gaia Tool (grauw) | Apache-2.0 | Closest analogue (Java, arpeggio editor, library). Reuse is permitted with attribution ([Gaia Tool](https://grauw.nl/projects/gaia-tool/)). |
| Edisyn | Apache-2.0 (fork page) | Roland D-110 and JV-80/880 only; has randomize, morph and undo ideas ([Edisyn](https://github.com/jungle-bits/edisyn)). |
| KnobKraft Orm | AGPL-3.0 | No SH-201 adaptation; a librarian, not a parameter editor ([KnobKraft](https://github.com/christofmuc/KnobKraft-orm)). |
| CtrlrX / Ctrlr | Mixed (BSD-3 / GPL-2+ per CtrlrX; LGPLv3 for v4 on SourceForge) | Panel tool; sources conflict, so the licence varies by version ([CtrlrX](https://github.com/damiensellier/CtrlrX)). |
| JUCE 9.0.7 | AGPLv3 or commercial | Matters only for a C++ plugin route ([JUCE](https://github.com/juce-framework/JUCE/blob/master/LICENSE.md)). |

**Roland's licence.** The note records that Roland's download page puts a licence agreement in front of each download and that it forbids modification and redistribution. The agreement text itself was not read, so the exact clauses are unconfirmed ([licence page](https://www.roland.com/global/support/by_product/sh-201/updates_drivers/b93ba0f9-8d33-48b4-9319-c33a843faa22/)). The consequence is already clear: do not host or bundle Roland's driver, installer or editor, and do not host the community's modified-`.inf` package. Link to Roland's pages and document the procedure instead. The published MIDI Implementation PDF is a document, not software, and the research found no restriction on implementing the protocol it describes. Whether Roland's EULA restricts reverse engineering of the editor binaries also remains unconfirmed. Capturing the editor's MIDI traffic on the wire is a less exposed way to resolve the protocol gaps than decompiling the editor.

**AGPL contamination.** KnobKraft is AGPL-3.0, so copying or linking its code into a differently licensed project is problematic. Reading it for ideas is fine. JUCE under AGPLv3 would impose the same on a JUCE-based plugin unless a commercial licence is bought. The JUCE 8 tiers were free up to US$20,000 revenue or funding, but the JUCE 9 terms were not checked ([JUCE 8 announcement](https://forum.juce.com/t/juce-8-is-available-now/61809)). The recommendation is to pick the project licence deliberately and early, write the protocol tables from the Roland PDF, and use permissively licensed references (Gaia Tool, Edisyn) for ideas only.

## A Rust-core Tauri app with a mockable MIDI layer

**Stack and verified versions** (queried 2026-12-13):

| Item | Version | Source |
|---|---|---|
| `tauri` crate | 2.13.1 | [crates.io](https://crates.io/api/v1/crates/tauri) |
| `tauri-action` | action-v1.0.0 (2026-06-29) | [GitHub](https://api.github.com/repos/tauri-apps/tauri-action/releases/latest) |
| `midir` | 0.11.2 (2026-11-25) | [crates.io](https://crates.io/api/v1/crates/midir) |
| `tauri-plugin-midi` | 0.3.1 (2026-10-21) | [crates.io](https://crates.io/api/v1/crates/tauri-plugin-midi) |
| WebKitGTK | 2.54 series (2026-09-16) | [webkitgtk.org](https://webkitgtk.org/2026/09/16/webkitgtk-2.54-highlights.html) |
| VST3 SDK | 3.8.0 (2025-10-20), MIT | [VST3 portal](https://steinbergmedia.github.io/vst3_dev_portal/pages/Versions/Version+3.8.0.html) |

**MIDI belongs in the Rust backend.** Tauri uses WebKitGTK on Linux ([Tauri webview versions](https://v2.tauri.app/reference/webview-versions)). WebKit's Web MIDI bug is still open (status NEW) ([WebKit 107250](https://bugs.webkit.org/show_bug.cgi?id=107250)), so Web MIDI is probably absent on Linux and must be checked with `'requestMIDIAccess' in navigator`. Whether WebView2 exposes it is unverified. A single `midir` backend behind Tauri commands gives identical behaviour on both systems. `tauri-plugin-midi` is small, 0.x and about 7.7k downloads, so a custom command layer is the better choice for a SysEx-heavy app. `midir` has ALSA and WinMM backends, optional `winrt`, and an optional `winmidi2` feature for Windows MIDI Services. `winmidi2` needs Windows 11 25H2+, a 64-bit app, and a shipped `Windows.Devices.Midi2.dll` ([midir README](https://raw.githubusercontent.com/Boddlnagg/midir/master/README.md)). Default to WinMM and keep `winmidi2` opt-in. `midir` does not notify on port changes, so the app must poll off the UI thread and store port names, not positions. Virtual ports are unsupported on Windows. `MidiInput` is `Send` but not `Sync` ([docs.rs](https://docs.rs/midir/latest/midir/struct.MidiInput.html)), which supports one owner thread talking to Tauri commands over channels.

**Layering.** The architecture is:

1. A pure-Rust `sh201-core` crate holding the parameter table, nibble codec, checksum, RQ1/DT1 builder and parser, SysEx reassembly (F0 to F7) and patch model.
2. A `MidiTransport` trait with real (`midir`) and mock implementations.
3. A device session layer with a queue, pacing of at least 20 ms between DT1 messages, timeouts and retries.
4. Tauri commands and events.
5. The front-panel UI.

The core crate is what a later plugin reuses.

**Frontend.** No sources were gathered on knob libraries or SVG performance on WebKitGTK. Tauri supports Vite and SvelteKit configurations ([Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)). A Svelte or Solid SVG panel with one parameter store, drag updates coalesced to roughly 60 Hz and a separate SysEx rate limit is a reasonable default, but treat it as unmeasured. The Tauri docs mention `WEBKIT_DISABLE_COMPOSITING_MODE=1` for Linux graphics issues ([Tauri Linux graphics](https://v2.tauri.app/develop/debug/linux-graphics)).

**Library and formats.** Support `.syx` export and import (bit-exact), a native JSON patch format that includes the raw SysEx as base64, and `.she`/`.shl` import once decoded. A folder of JSON files is the simplest start, with SQLite as a later search index only if needed. This is a design suggestion, not a researched result.

**Testing without hardware.** Three layers fit the architecture. Rust unit tests cover the codec against fixtures built from the PDF's worked examples (checksums `0x19`, `0x09`, `0x3F`, `0x56`, `0x6A`, `0x6F`). A software SH-201 emulator behind the mock transport answers RQ1 with DT1 and ignores invalid requests, which is the documented behaviour. Hardware-in-the-loop runs happen only with the device present, kept as a short manual checklist. Tauri recommends WebdriverIO with `@wdio/tauri-service` for end to end tests, and it offers a browser mode with mocked `invoke()` ([Tauri WebDriver](https://v2.tauri.app/develop/tests/webdriver/)). `tauri-driver` tag 3.0.0-alpha.2 appeared 2026-12-13, so expect churn ([GitHub releases](https://api.github.com/repos/tauri-apps/tauri/releases/latest)). loopMIDI and `snd-virmidi` are unverified options for virtual ports, and the latter probably is not available on hosted CI runners. The emulator is only as accurate as the assumptions in it, so every emulator behaviour that is a guess must be marked and later checked against hardware.

## Distribution and the plugin phase carry the real schedule risk

**Packaging.** Tauri builds MSI and NSIS on Windows and deb, rpm and AppImage on Linux. Linux builds need `libwebkit2gtk-4.1-dev` and related packages ([Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)). Unsigned Windows builds draw SmartScreen warnings, and Smart App Control can block unsigned apps outright. EV certificates no longer give instant reputation, and Tauri documents Azure Artifact Signing and custom `signCommand` options ([Tauri Windows signing](https://v2.tauri.app/distribute/sign/windows/)). Cost and eligibility for an individual open-source developer were not researched. MSI builds depend on the VBSCRIPT optional feature that Microsoft is deprecating, which favours NSIS. For Flatpak, Tauri's guide has no MIDI permission, and Flatpak documents `--socket=pulseaudio` as covering MIDI and ALSA devices, with `--device=all` as a broad fallback ([Tauri Flatpak](https://v2.tauri.app/distribute/flatpak/), [Flatpak permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html)). A Chromium report shows ALSA sequencer enumeration failing inside Flatpak despite those permissions ([Chromium issue](https://issues.chromium.org/issues/533891244)). Lead with AppImage and deb, and treat Flatpak as an experiment. Untested items include PipeWire bridging, the `audio` group and udev rules, and AppImage behaviour on older distributions.

**Plugin phase.** VST3 has no dedicated SysEx event, only a `DataEvent` of type `kMidiSysEx`. JUCE's wrapper behaviour has changed over time, including how F0 and F7 are handled ([JUCE forum](https://forum.juce.com/t/some-info-re-sending-out-midi-system-exclusive-messages-from-a-vst3/38662)). One Cubase user reports that VSTi SysEx input is no longer accepted and that they have never seen a VST3 plugin rely on SysEx ([Steinberg forum](https://forums.steinberg.net/t/sending-sysex-to-a-vsti-how/945419)). That is a single opinion, but it matches Ableton filtering SysEx in the Cycling '74 thread ([Cycling '74](https://cycling74.com/forums/sending-midi-hex-messages)). CLAP has a native `CLAP_EVENT_MIDI_SYSEX`, but buffers are valid only for the `process` call ([clap events.h](https://github.com/free-audio/clap/blob/main/include/clap/events.h)), and `clap-wrapper` maps it to VST3 data events ([clap-wrapper](https://github.com/free-audio/clap-wrapper/releases)). The safest design is a plugin that opens the SH-201's MIDI port itself, from a non-realtime thread, or a thin plugin that talks to the standalone app. Routing through the DAW's MIDI output is the fragile path. The official editor was itself a VSTi, so users expect one, but the Linux and Windows DAW matrix has not been tested.

Framework options are constrained by licensing. nih-plug is ISC but in maintenance mode, is not on crates.io, and its VST3 bindings are GPLv3, so a VST3 build carries GPLv3 obligations. A community fork exists at codeberg.org/BillyDM/nih-plug ([nih-plug README](https://raw.githubusercontent.com/robbert-vdh/nih-plug/master/README.md)). The route with the fewest licence problems is CLAP via nih-plug. JUCE or a new MIT-licensed VST3 binding would be needed for VST3 without GPL, and the latter was not verified to exist. Because the SH-201 documentation already lists the official editor as a plug-in that cannot work on 64-bit Windows 8, any plug-in the project ships will have to be 64-bit and validated in at least two hosts.

## Conclusion

The research shifts the project's risk away from the driver and onto verification. The protocol is documented well enough to write the full editor from the PDF, and Roland's own backup path (DIN MIDI SysEx) already works on any OS. So the product is a protocol and UI project, with a driver deliverable of a documented compatibility procedure, and a transport fallback only if the descriptor dump shows vendor-specific interfaces. The vocoder requirement is the one feature the sources do not back: the MIDI map shows no vocoder block, so that scope item needs hardware inspection before it appears in a spec.

The second insight is that licensing, not engineering, limits reuse. Everything that could be copied is either unlicensed (the Python script), AGPL (KnobKraft, JUCE) or restricted (Roland's binaries). A clean-room core written from Roland's own PDF, with Apache-2.0 projects as references, is both the legally safest and the technically best-documented route. The plugin phase should be planned as a separate bet, with CLAP first and an explicit decision on how it reaches the hardware.

## Inputs for the plan

### Decisions to take now
1. **No custom driver.** The deliverable is documentation, a udev rule if needed, and a transport abstraction. Reopen only if the descriptor dump shows vendor-specific interfaces and the MIDI path cannot be made to work on Windows 11.
2. **MIDI in Rust (`midir` 0.11.2, WinMM default) behind a `MidiTransport` trait**, with custom Tauri commands rather than `tauri-plugin-midi` or Web MIDI.
3. **Clean-room `sh201-core` crate** written from the Roland PDF, data-driven parameter table, no code copied from KnobKraft or the Python script.
4. **Never bundle or host Roland binaries or the modified `.inf`.** Link to Roland and document.
5. **Choose the project licence early** (permissive versus copyleft), because it constrains the plugin framework choice.
6. **DT1 as the single write path; CC as optional live input.** `.syx` as the interchange format.
7. **Distribution order:** NSIS and AppImage/deb first; Flatpak and `winmidi2` as experiments.

### Risks, ranked by impact
1. USB class compliance unknown, with a possible vendor-specific transport.
2. Hardware behaviour unverified: reply structure, timing, write semantics, receive limits.
3. Vocoder and recorder/phrase data possibly unreachable through the documented map.
4. Plugin SysEx handling in hosts, plus the VST3 GPL and JUCE AGPL licence exposure.
5. Windows signing and SmartScreen friction; cost not researched.
6. Linux packaging (Flatpak ALSA, PipeWire, WebKitGTK rendering).
7. `.she`/`.shl` formats unknown; the legal status of analysing the official editor is unconfirmed.

### First tasks to de-risk
1. Plug the SH-201 into Windows 11 and a Linux machine. Capture USBTreeView and `lsusb -v -d 0582:00ad` output, the bound driver in Device Manager, and `amidi -l` and `dmesg`. Note which port names appear.
2. Send the Identity Request over USB and over a DIN interface and compare. Confirm the device ID and software revision (documented as `00 03 00 00`).
3. Run the 32-request backup file and record the full reply stream with timestamps. Count DT1 messages per RQ1, check the checksums, and measure the gaps.
4. Test restore: replay DT1 at 20 ms, 10 ms and 5 ms to find the receive limit, and check whether DT1 to `20 nn …` commits without the panel WRITE.
5. Resolve the document ambiguities on hardware: Bank Select values, CC#88, delay feedback range, LFO sync polarity, arpeggio step value 128, and whether panel edits are reported as DT1 with Transmit Edit Data on.
6. Read the full Roland licence text and EULA, and decide what may be quoted or linked.
7. Check whether any vocoder parameters exist in SysEx, using a panel-change diff against captured DT1 traffic.
8. Compare a saved `.she` file with a captured dump, and the same for `.shl`.
9. Build the vertical slice: core crate with fixtures, mock device, one `midir` session, a UI with five knobs. Run it on Windows 11 and Linux.
10. Spike the plugin: a CLAP plugin that opens the hardware port itself, tested in two hosts, before committing to the plugin roadmap.
11. Measure WebKitGTK SVG knob performance and test `navigator.requestMIDIAccess` on the target Linux distributions.

### Ranked open questions and unverified items
1. SH-201 USB descriptors and class compliance (not published anywhere found).
2. Whether Roland's Windows 8 driver installs on Windows 11 and under what conditions.
3. Vocoder parameters and their SysEx location, if any.
4. Whole-patch RQ1 reply structure, write commit behaviour, receive timing limits.
5. Exact Roland licence wording on modification, redistribution and reverse engineering.
6. Linux: whether `snd-usb-audio` binds, and what the 2007 quirk did.
7. Bank Select/Program mapping and the other PDF inconsistencies listed above.
8. `.she`/`.shl` internals, recorder phrases and the 32 arpeggio "pattern templates".
9. Windows signing costs for an individual developer in 2026, and WinUSB INF catalog requirements.
10. Plugin SysEx behaviour across hosts; viability of a non-GPL Rust VST3 binding; JUCE 9 licence terms.
11. Flatpak MIDI permissions, PipeWire behaviour and AppImage portability.
12. Tauri-side items: Web MIDI under WebView2, minimum WebKitGTK version, `tauri-driver` alpha stability.
13. Gearspace, Reddit, Muffwiggler and Roland Clan sweeps were not completed, so undiscovered prior art or reverse-engineering notes may exist.
