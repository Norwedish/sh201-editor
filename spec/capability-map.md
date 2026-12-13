# Capability Map: SH-201 Editor

| Module id | Responsibility | Depends on | Version |
|---|---|---|---|
| hw-discovery | Scripts and docs: USB descriptors, driver status, MIDI ports, identity request, backup capture. Produces `docs/hardware-findings.md` | - | V1 |
| sh201-core | Rust crate: SysEx codec (RQ1/DT1, checksum), data-driven parameter table, patch model, `.syx` import/export, CC mapping | hw-discovery (verification) | V1 |
| sh201-emulator | Software SH-201 that answers RQ1/DT1 per the Roland PDF. For tests without hardware | sh201-core | V1 |
| midi-transport | `MidiTransport` trait + `midir` implementation (WinMM, ALSA), port selection, SysEx timing | sh201-core | V1 |
| editor-app | Tauri v2 app with front-panel UI, live knobs, backup/restore | midi-transport, sh201-core | V1 |
| patch-library | Storage, naming, tags, import/export (`.syx`, JSON) | sh201-core, editor-app | V1 |
| packaging | NSIS (Windows), AppImage/deb (Linux), GitHub Actions CI, driver documentation, udev rule | editor-app | V1 |
| randomizer | Patch generator/morph on top of the parameter table | sh201-core, editor-app | V2 |
| arp-seq-editor | Arpeggio patterns (66 bytes/pattern), step sequencer | sh201-core, editor-app | V2 |
| vocoder-system | Vocoder and system parameters. Vocoder only if hw-discovery finds reachable parameters | hw-discovery, editor-app | V2 |
| plugin | CLAP plugin (VST3 possibly via wrapper) that opens the MIDI port itself | sh201-core, midi-transport | V3 |

V1 build order: hw-discovery (parallel with sh201-core) -> sh201-emulator -> midi-transport -> editor-app -> patch-library -> packaging

Dependencies point one way only. There are no cycles.
