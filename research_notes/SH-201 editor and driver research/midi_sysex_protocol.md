# Roland SH-201 MIDI implementation and SysEx protocol

Method note: I downloaded the official PDF (`SH-201_MI.pdf`, 9 pages, "Date: March 1, 2006, Version 1.00") and extracted its text locally. The tables below are transcribed from that extraction. Addresses and sizes are 7-bit-per-byte hex, as in the PDF. Where the PDF text is garbled or self-contradictory I say so.

## 1. Is the official MIDI Implementation document available, and what is its structure (IDs, RQ1/DT1, address map, checksum)?

### Takeaway
Yes. Roland still hosts the official "SH-201 MIDI Implementation" (v1.00, 2006-03-01) as a free PDF. It is a standard Roland RQ1/DT1 protocol: manufacturer 0x41, model ID `00 00 16`, device ID 0x10–0x17, one 4-byte address space, and the usual Roland checksum. The full address map is documented for system, temporary patch and 32 user patches.

### Cited Findings
- Official PDF: https://static.roland.com/assets/media/pdf/SH-201_MI.pdf (Roland product page links the same doc under "MIDI Implementation"). Mirrors: https://www.deepsonic.ch/deep/docs_manuals/roland_sh-201_midi_implementation.pdf, http://www.synth-db.com/Synths/Roland/SH-201/SH-201%20MIDI%20Chart.pdf, https://soundprogramming.net/synthesizers/roland/roland-sh-201 — [Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf); [Roland product page](https://www.roland.com/global/products/sh-201). The product page lists the SH-201 as "Discontinued". Roland still serves the Owner's Manual (https://cdn.roland.com/assets/media/pdf/SH-201_OM.pdf), an Addendum and the MIDI Implementation.
- Message framing (transcribed from p.2–3 of the PDF): `F0 41 <dev> 00 00 16 <cmd> <addr×4> <data…|size×4> <sum> F7`. Model ID = `00 00 16`. RQ1 = `11`, DT1 = `12`. — [Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Device ID: RQ1 section says dev = 10H–17H or 7FH. The DT1 section says 00H–17H, 7FH (inconsistent within the doc). The Identity Request section says dev: 10H–17H, 7FH. All worked examples use device ID 0x10 (written "17" in decimal). — [Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- RQ1 = `F0 41 dev 00 00 16 11 aa bb cc dd ss tt uu vv sum F7`. Per the PDF, requests must use "a fixed starting address and size" taken from the Parameter Address Map. If the address or size is not valid, "nothing is transmitted" (no error reply). — [Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- DT1 = `F0 41 dev 00 00 16 12 aa bb cc dd <data…> sum F7`. Data larger than 256 bytes is split into packets of ≤256 bytes sent roughly 20 ms apart. — [Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- The PDF also contains a second DT1 template with model ID byte `42H` ("GS"), a 3-byte address and device ID 10–1F. This looks like copy-paste from a GS-family document. It does not appear in the address map, so ignore it. — [Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Checksum: sum the address bytes and the data bytes (or size bytes for RQ1), take the remainder mod 128, then checksum = (128 − remainder) mod 128. Equivalently, the low 7 bits of the total including the checksum are 0. Worked example from the PDF: DT1 setting Temporary Patch Reverb Size to 1 is `F0 41 10 00 00 16 12 10 00 04 02 00 6A F7`. — [Roland PDF p.7](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Worked RQ1 example, full temporary patch (PDF p.8): `F0 41 10 00 00 16 11 10 00 00 00 00 00 15 42 19 F7`. The size `00 00 15 42` is address 10 00 15 42 minus 10 00 00 00. I re-checked the checksum: for the temp patch 0x10+0x15+0x42 = 103 → 128−103 = 25 = 0x19 (matches). For user patch 001 (address byte 0x20) the same size gives 32+21+66 = 119 → 9 = 0x09. — [Roland PDF p.8](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Another RQ1 example (PDF p.8): Delay block of user patch 003 is `F0 41 10 00 00 16 11 20 02 03 00 00 00 00 05 56 F7`. The PDF's arithmetic line has typos ("PATCH MFX", "02H+02H"), but the final message is correct. — [Roland PDF p.8](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Identity: Request `F0 7E <dev> 06 01 F7`. Reply `F0 7E dev 06 02 41 16 02 00 00 00 03 00 00 F7` (family code `16 02`, family number `00 00`, software revision `00 03 00 00`). — [Roland PDF](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Universal Realtime SysEx received: Master Volume (7F 7F 04 01 ll mm; ll ignored → SYSTEM Master Level), Master Fine Tuning (7F 7F 04 03 ll mm; range −100…+99.9 cents), Master Coarse Tuning (7F 7F 04 04 ll mm; mm 28–40–58H = −24…+24 semitones, ll ignored). — [Roland PDF p.2](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- The unit only transmits Universal Non-realtime (Identity Reply) and DT1 SysEx. It transmits Active Sensing (FEH) about every 250 ms unless disabled. When it receives Active Sensing it treats a gap over 420 ms as a disconnect and turns notes off. — [Roland PDF p.2,4](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)

#### Top-level address map (PDF p.4)
| Start address | Block |
|---|---|
| `01 00 00 00` | System |
| `10 00 00 00` | Temporary Patch (the edit buffer) |
| `20 00 00 00` … `20 1F 00 00` | User Patch 001 … 032 (second byte = patch index 0–31) |

Source: [Roland PDF p.4](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf). Presets (read-only) are not in the address map.

#### Patch block offsets (added to the temp/user base)
| Offset | Block | Size (7-bit hex) |
|---|---|---|
| `00 00 00` | Patch Common | `00 00 00 21` (33 B) |
| `00 01 00` | Patch Tone 1 (Upper) | `00 00 00 40` (64 B) |
| `00 02 00` | Patch Tone 2 (Lower) | `00 00 00 40` (64 B) |
| `00 03 00` | Patch Delay | `00 00 00 05` |
| `00 04 00` | Patch Reverb | `00 00 00 0A` |
| `00 05 00` | Patch Arpeggio Common | `00 00 00 08` |
| `00 06 00` … `00 15 00` | Patch Arpeggio Pattern, Note 1 … Note 16 | `00 00 00 42` each (66 B) |

Source: [Roland PDF p.4–6](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf). The PDF's own example requests the whole patch with size `00 00 15 42`, ending at the last pattern.

#### System Common (base `01 00 00 00`, total size `00 00 00 21`)
| Offset | Size | Parameter | Range / values |
|---|---|---|---|
| 00 00 | 1 | Patch Bank Select MSB (CC0) | 0–127 |
| 00 01 | 1 | Patch Bank Select LSB (CC32) | 0–127 |
| 00 02 | 1 | Patch Program Number (PC) | 0–127 |
| 00 03 | 1 | Patch Rx/Tx Channel | 0–15 (= ch 1–16) |
| 00 04 | 1 | Patch Remain | 0–1 OFF/ON |
| 00 05 | 4 nibbles (#) | Master Tune | 24–2024 (= −100.0…+100.0 cent; 1024 = 0) |
| 00 09 | 1 | Master Key Shift | 40–88 (= −24…+24) |
| 00 0A | 1 | Master Level | 0–127 |
| 00 0B | 1 | System Clock Source | 0–3: PATCH, SYSTEM, MIDI, USB |
| 00 0C | 3 nibbles (#) | System Tempo | 5–300 BPM |
| 00 0F | 1 | Receive Program Change | OFF/ON |
| 00 10 | 1 | Receive Bank Select | OFF/ON |
| 00 11 | 1 | Transmit Edit Data | OFF/ON |
| 00 12 | 1 | Soft Through | OFF/ON |
| 00 13 | 1 | MIDI–USB Thru | OFF/ON |
| 00 14 | 1 | Transmit Program Change | OFF/ON |
| 00 15 | 1 | Transmit Bank Select | OFF/ON |
| 00 16 | 1 | Transmit Active Sensing | OFF/ON |
| 00 17 | 1 | Octave Shift | 61–67 (−3…+3) |
| 00 18 | 1 | Transpose Value | 59–70 (−5…+6) |
| 00 19 | 1 | Local Switch | OFF/ON |
| 00 1A | 1 | Remote Keyboard Switch | OFF/ON |
| 00 1B | 1 | Pedal Polarity | 0 STANDARD, 1 REVERSE |
| 00 1C | 1 | Pedal Assign | 0–7: HOLD, MODULATION, VOLUME, BALANCE, PAN, EXPRESSION, START/STOP, ARP-SW |
| 00 1D | 1 | D Beam Sens | 1–8 |
| 00 1E | 1 | Recorder Sync Output | OFF/ON |
| 00 1F | 1 | Recorder Metronome Mode | 0–3: OFF, REC-ONLY, REC&PLAY, ALWAYS |
| 00 20 | 1 | Recorder Metronome Level | 0–7 |

Source: [Roland PDF p.4](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf). "(#)" marks multi-byte values transmitted as nibbles. In the PDF's own words, "ABH" is divided into "0AH and 0BH" in that order. Master Tune is 4 nibbles (value = a·4096 + b·256 + c·16 + d). Tempo is 3 nibbles.

#### Patch Common (size `00 00 00 21`, 33 B)
| Offset | Parameter | Range / values |
|---|---|---|
| 00 00 – 00 0B | Patch Name chars 1–12 | 32–127 ASCII (12 chars) |
| 00 0C | Patch Level | 0–127 |
| 00 0D | Tone Balance | 1–127 (−63 LOWER … +63 UPPER) |
| 00 0E | Patch Tempo (# 3 nibbles, 00 0E–00 10) | 5–300 BPM |
| 00 11 | Keyboard Mode | 0 SINGLE, 1 DUAL, 2 SPLIT |
| 00 12 | Keyboard Part (single mode) | 0 UPPER, 1 LOWER |
| 00 13 | Split Point | 21–108 (A0–C8) |
| 00 14 | Split Arpeggio | 0 UPPER, 1 LOWER, 2 BOTH |
| 00 15 | Modulation Destination | 0 UPPER, 1 LOWER, 2 BOTH |
| 00 16 | D Beam Destination | same |
| 00 17 | Pitch Bend Destination | same |
| 00 18 | Expression Destination | same |
| 00 19 | Active Expression Switch | OFF/ON |
| 00 1A | Arpeggio Switch | OFF/ON |
| 00 1B | Arpeggio Hold | OFF/ON |
| 00 1C | Delay Switch | OFF/ON |
| 00 1D | Reverb Switch | OFF/ON |
| 00 1E | Modulation Assign | 0–7: OSC1&OSC2, OSC1, OSC2, PW1, PW2, FILTER, AMP, AUDIO-FILTER |
| 00 1F | D Beam Assign | 0–36 (list of 37 targets: OSC1-PITCH, OSC1-DETUNE, OSC1-PW, OSC2-PITCH, OSC2-DETUNE, OSC2-PW, MIX/MOD-BALANCE, FILTER-CUTOFF, FILTER-RESONANCE, FILTER-CUTOFF-KEYFOLLOW, AMP-LEVEL, AUDIO-FILTER-CUTOFF, AUDIO-FILTER-RESONANCE, PITCH-ENV-A, PITCH-ENV-D, OSC1-PITCH-ENV-DEPTH, OSC2-PITCH-ENV-DEPTH, LFO1-RATE, LFO1-DEPTH1, LFO1-DEPTH2, LFO2-RATE, LFO2-DEPTH1, LFO2-DEPTH2, FILTER-ENV-A/D/S/R, FILTER-ENV-DEPTH, AMP-ENV-A/D/S/R, EFFECTS-DELAY-TIME, EFFECTS-DELAY-DEPTH, EFFECTS-REVERB-TIME, EFFECTS-REVERB-DEPTH, BENDER) |
| 00 20 | D Beam Polarity | 0 NORMAL, 1 REVERSE |

Source: [Roland PDF p.5](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf). The PDF lists 12 name bytes and the "00 0E" tempo nibbles with the base address and sub-offsets shown only for the first nibble. Offsets 00 0F and 00 10 are the other two nibbles (inferred from the "#" convention). The D Beam list order is as printed, and the printed order would need verifying against a real dump.

#### Patch Tone (Upper `00 01 00`, Lower `00 02 00`; size `00 00 00 40`, 64 B)
| Offset | Parameter | Range / values |
|---|---|---|
| 00 | OSC1 Waveform | 0–8: SAW, SQU, PW-SQU, TRI, SINE, NOISE, FB-OSC, SUPER-SAW, EXT-IN |
| 01 | OSC1 Pitch Wide Switch | OFF/ON |
| 02 | OSC1 Coarse Tune | 28–100 (−36…+36) |
| 03 | OSC1 Fine Tune | 14–114 (−50…+50) |
| 04 | OSC1 Pulse Width | 0–127 |
| 05 | OSC1 Pitch Env Depth | 1–127 (−63…+63) |
| 06–0B | OSC2 (same layout as 00–05) | waveform, wide switch, coarse, fine, PW, pitch env depth |
| 0C | Pitch Env Attack Time | 0–127 |
| 0D | Pitch Env Decay | 0–127 |
| 0E | MIX/MOD Type | 0 MIX, 1 SYNC, 2 RING |
| 0F | MIX/MOD Balance | 1–127 (−63…+63) |
| 10 | MIX/MOD Low Freq | 0 FLAT, 1 BOOST, 2 CUT |
| 11 | FILTER Type | 0 BYPASS, 1 LPF, 2 HPF, 3 BPF |
| 12 | FILTER Slope | 0 = −12 dB, 1 = −24 dB |
| 13 | FILTER Cutoff | 0–127 |
| 14 | FILTER Cutoff Keyfollow | 44–84 (−200…+200) |
| 15 | FILTER Cutoff Velocity Sens | 1–127 (−63…+63) |
| 16 | FILTER Resonance | 0–127 |
| 17–1A | FILTER Env A, D, S, R | 0–127 |
| 1B | FILTER Env Depth | 1–127 (−63…+63) |
| 1C | AMP Overdrive Switch | OFF/ON |
| 1D | AMP Overdrive Drive | 0–127 |
| 1E | AMP Level | 0–127 |
| 1F | AMP Level Velocity Sens | 1–127 (−63…+63) |
| 20 | AMP Pan | 0–127 (L64…63R) |
| 21–24 | AMP Env A, D, S, R | 0–127 |
| 25 | Delay Depth (per tone) | 0–127 |
| 26 | Reverb Depth (per tone) | 0–127 |
| 27 | LFO1 Shape | 0–6: TRI, SIN, SAW, SQR, TRP, S&H, RND |
| 28 | LFO1 Rate | 0–127 |
| 29 | LFO1 Tempo Sync Switch | 0–1 (PDF prints "ON, OFF" in that order — check polarity) |
| 2A | LFO1 Tempo Sync Note | 0–19: 16,12,8,4,2,1,3/4,2/3,1/2,3/8,1/3,1/4,3/16,1/6,1/8,3/32,1/12,1/16,1/24,1/32 |
| 2B | LFO1 Fade Time | 0–127 |
| 2C | LFO1 Key Trigger | OFF/ON |
| 2D | LFO1 Destination 1 | 0–3: PITCH1, PW1, FILTER, AUDIO-FILTER |
| 2E | LFO1 Depth 1 | 1–127 (−63…+63) |
| 2F | LFO1 Destination 2 | 0–2: PITCH2, PW2, AMP |
| 30 | LFO1 Depth 2 | 1–127 (−63…+63) |
| 31–3A | LFO2 (same layout as 27–30) | shape, rate, sync sw, sync note, fade, key trig, dest 1, depth 1, dest 2, depth 2 |
| 3B | Pitch Bend Range | 0–24 |
| 3C | Octave Shift | 61–67 (−3…+3) |
| 3D | Portamento Switch | OFF/ON |
| 3E | Portamento Time | 0–127 |
| 3F | Mono/Solo Select | 0 POLY, 1 SOLO+LEGATO, 2 SOLO |

Source: [Roland PDF p.5](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf). The PDF text says OSC "SAW, SQU, PW-SQU, TRI, SINE, NOISE, FB-OSC, SUPER-SAW, EXT-IN" for range 0–8.

#### Patch Delay (size 5), Patch Reverb (size 0x0A)
| Block | Offset | Parameter | Range |
|---|---|---|---|
| Delay | 00 | Time | 0–127 |
| Delay | 01 | Feedback | 0–98 (printed −98…+98 %; likely 0–98 raw — check) |
| Delay | 02 | HF Damp | 0–17: 200,250,315,400,500,630,800,1000,1250,1600,2000,2500,3150,4000,5000,6300,8000,BYPASS Hz |
| Delay | 03 | Modulation Rate | 0–127 |
| Delay | 04 | Modulation Depth | 0–127 |
| Reverb | 00 | Time | 0–127 |
| Reverb | 01 | Pre Delay | 0–125 (0.0–100 ms) |
| Reverb | 02 | Size | 0–7 (shown as 1–8) |
| Reverb | 03 | High Cut | 0–20: 160…12500 Hz, BYPASS |
| Reverb | 04 | Density | 0–127 |
| Reverb | 05 | Diffusion | 0–127 |
| Reverb | 06 | LF Damp Frequency | 0–19: 50…4000 Hz |
| Reverb | 07 | LF Damp Gain | 0–36 (−36…0 dB) |
| Reverb | 08 | HF Damp Frequency | 0–5: 4000…12500 Hz |
| Reverb | 09 | HF Damp Gain | 0–36 (−36…0 dB) |

Source: [Roland PDF p.6](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf). The Delay Feedback range "0–98" vs "−98…+98 [%]" is an inconsistency in the PDF (a raw 0–98 range cannot encode a signed display range directly). Test against hardware.

#### Patch Arpeggio Common (size 8) and Pattern (size 0x42)
| Block | Offset | Parameter | Range / values |
|---|---|---|---|
| Arp Common | 00 | Grid | 0–8: 04_, 08_, 08L, 08H, 08t, 16_, 16L, 16H, 16t |
| Arp Common | 01 | Duration | 0–9: 30,40,50,60,70,80,90,100,120,FUL |
| Arp Common | 02 | Motif | 0–11: UP/L, UP/L&H, UP/_, DOWN/L, DOWN/L&H, DOWN/_, UP&DOWN/L, UP&DOWN/L&H, UP&DOWN/_, RANDOM/L, RANDOM/_, PHRASE |
| Arp Common | 03 | Octave Range | 61–67 (−3…+3) |
| Arp Common | 04 | Accent Rate | 0–100 |
| Arp Common | 05 | Velocity | 0–127 (0 = REAL) |
| Arp Common | 06 (# 2 nibbles, 06–07) | End Step | 1–32 |
| Arp Pattern (×16) | 00 (# 2 nibbles) | Original Note | 0–128 |
| Arp Pattern (×16) | 02, 04, … 40 (# 2 nibbles each) | Step 1…32 Data | 0–128 |

Source: [Roland PDF p.6](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf). Nibbled value = a·16 + b. 33 two-byte values = 66 bytes = 0x42, which matches the stated size. The meaning of value 128 (probably "rest/tie") is not explained in the PDF.

### Inferences
- A parser can reuse the Roland block pattern (base + offset, fixed-size block requests). Per-parameter DT1 writes to base `10 00 00 00` change the live sound (the Max forum example `F0 41 10 00 00 16 12 10 00 01 00 00 6F F7` is Upper Tone OSC1 Waveform = 0 via DT1, with checksum 0x6F, matching my calculation: 0x10+0x01 = 17 → 111). This is my reading of an editor-captured message. — [Cycling '74 thread](https://cycling74.com/forums/sending-midi-hex-messages)
- Preset patches cannot be addressed directly through SysEx. The editor must read presets through the temp patch after sending Bank Select/Program Change (inferred from the missing preset base in the map).
- Data content per patch: 33+64+64+5+10+8+16×66 = 1240 bytes, but because blocks start at 128-aligned offsets, the address span is 0x1542 (2754). Whether the device fills gaps in a single RQ1 response (it sends separate DT1 per block, as the GAIA does) is not stated for the SH-201 and needs a hardware test.

### Gaps
- The PDF does not give the data size of the "gaps" inside a whole-patch RQ1 response and does not say how many DT1 messages come back.
- Phrases (Owner's Manual p.24), the recorder song data and the 32 arpeggio "pattern template" presets are not in the address map. See section 4.
- The Roland MIDI Implementation text has typos (device ID ranges, GS model ID block, "PATCH MFX"). A reference implementation should be validated against real hardware dumps.

## 2. Which parameters are controllable by CC/NRPN versus SysEx only?

### Takeaway
No NRPN or RPN is documented anywhere in the SH-201 materials. The panel parameters that matter for live control are exposed by about 80 control changes (the Owner's Manual p.72 table), and everything else — waveform, filter type/slope, LFO shapes/destinations, arpeggio pattern, effects detail, patch name, system settings — needs SysEx DT1.

### Cited Findings
- The MIDI Implementation Chart in the PDF lists no NRPN or RPN, and the text mentions neither. "Control Change" is given by ranges, with a note that function per controller is in the Owner's Manual p.72. — [Roland PDF p.9](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Standard channel messages received: Bank Select (CC0/CC32), Modulation (CC1), Volume (CC7), Pan (CC10), Expression (CC11), Hold (CC64), Sostenuto (CC66), Program Change 0–127, Pitch Bend, All Sound Off (120), Reset All Controllers (121), All Notes Off (123), Omni Off/On (124/125). CC number to parameter assignments for the 8 "Patch Control Source" slots are mentioned but the matrix parameters are not in the SysEx map. — [Roland PDF p.1](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- The Owner's Manual p.72 "Control change message list" (used by SH-201 Editor and external MIDI devices) is below. — [Owner's Manual](https://cdn.roland.com/assets/media/pdf/SH-201_OM.pdf); same text mirrored at [synth-db](http://www.synth-db.com/Synths/Roland/SH-201/Roland-SH-201%20OM.pdf)

| Group | Parameter | UPPER CC | LOWER CC |
|---|---|---|---|
| Part | Bank Select MSB / LSB | 0 / 32 | (same) |
| Part | Modulation, Level, Pan, Expression | 1, 7, 10, 11 | (same) |
| Part | Hold, Sostenuto | 64, 66 | (same) |
| Part | Pitch (D Beam Pitch Mode), Portamento Control | 69, 84 | (same) |
| OSC1 | Pitch / Detune / PW / Pitch Env Depth | 20 / 76 / 3 / 24 | 78 / 79 / 80 / 70 |
| OSC2 | Pitch / Detune / PW / Pitch Env Depth | 21 / 77 / 95 / 25 | 85 / 86 / 87 / 88 |
| Pitch Env | A / D | 26 / 27 | 89 / 90 |
| MIX/MOD | Balance | 8 | 9 |
| Filter | Cutoff / Key Follow / Resonance | 74 / 30 / 71 | 102 / 103 / 104 |
| Filter Env | A / D / S / R / Depth | 82 / 88 / 28 / 29 / 81 | 105 / 106 / 107 / 108 / 109 |
| Amp | Level | 14 | 15 |
| Amp Env | A / D / S / R | 73 / 75 / 31 / 72 | 110 / 111 / 112 / 113 |
| Delay / Reverb Depth | | 93 / 91 | 94 / 92 |
| LFO1 | Rate / Depth1 / Depth2 | 16 / 18 / 19 | 114 / 115 / 116 |
| LFO2 | Rate / Depth1 / Depth2 | 17 / 22 / 23 | 117 / 118 / 119 |
| Effects (global) | Delay Time / Reverb Time | 12 / 13 | |
| Audio Filter (global) | Cutoff / Resonance | 2 / 4 | |

- CC#88 appears twice in the printed table (UPPER Filter Env D and LOWER OSC2 Pitch Env Depth). One of them is probably a misprint; flagged below.
- With the system parameter TRANSMIT EDIT DATA = ON, panel edits of parameters not in the CC table are also reported to the editor. The manual does not say how (see inference). — [Owner's Manual p.72](https://cdn.roland.com/assets/media/pdf/SH-201_OM.pdf)
- The system "Receive Bank Select/Program Change" and "Transmit Bank Select/Program Change" switches exist at System offsets 0F/10 and 14/15. — [Roland PDF p.4](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)

### Parameter groups: CC vs SysEx-only (summary)
| Group | CC | SysEx only |
|---|---|---|
| Oscillators | pitch, detune, PW, pitch env depth | waveform, wide switch, fine/coarse as exact values, pitch env A/D (CC exists), MIX/MOD type, low-freq mode |
| Filter | cutoff, key follow, resonance, env | type (BYPASS/LPF/HPF/BPF), slope, velocity sens |
| Amp | level, env | overdrive switch/drive, pan, velocity sens |
| LFO | rate, depth 1/2 | shape, tempo sync (switch/note), fade, key trigger, destinations |
| Effects | delay depth/time, reverb depth/time | delay feedback, HF damp, mod rate/depth, all reverb detail |
| Arpeggiator | none | grid, duration, motif, octave, accent, velocity, end step, 16 patterns × 32 steps |
| Keyboard/Split/D Beam/Mod destinations | none | all of Patch Common |
| Portamento/Mono/Bend range | CC84 (portamento control) | switch, time, mono mode, bend range |
| System | none | all of System Common |
| Vocoder, step sequencer | not on this instrument as far as the sources show | n/a |

### Inferences
- A live-control editor can use CCs for the knob-like parameters and DT1 for the rest. A complete editor should use DT1 for everything (single source of truth) and use CCs only as optional inputs from the hardware.
- Because the CC table is per-tone (UPPER vs LOWER use different CC numbers), the hardware's CC output for panel knobs probably follows the current selected tone. This is not stated.
- The unpublished way the unit reports non-CC panel changes with TRANSMIT EDIT DATA = ON is most likely DT1 messages to the temp patch address (this matches the GAIA, which sends non-CC controls as SysEx — [Grauw blog comment](https://www.grauw.nl/blog/entry/645/)). Unverified for SH-201.

### Gaps
- No NRPN/RPN documentation found. I did not find third-party evidence that the SH-201 uses any NRPN.
- The "Patch Control Source 1–8 / Matrix Ctrl" parameters named in the Receive section have no corresponding entries in the address map (the sentence looks copied from another Roland doc).
- The exact CC#88 duplicate and CC range semantics (for example, which CC values map to which parameter value, and 14-bit handling) are not clarified.

## 3. Patch names, banks, patch storage and pattern/arpeggio data

### Takeaway
Patch names are 12 ASCII characters at Patch Common offset 00 00–00 0B. There are 32 user patches (A-1…D-8) at `20 nn 00 00` and 32 read-only presets; each patch contains two tones, delay, reverb, an arpeggio block and 16 arpeggio patterns of 32 steps.

### Cited Findings
- Patch memory: Preset 32 + User 32. — [Roland product spec](https://www.roland.com/global/products/sh-201); [Owner's Manual](https://cdn.roland.com/assets/media/pdf/SH-201_OM.pdf)
- Patch name: 12 bytes, each 32–127 (ASCII table in the PDF covers 32–125). — [Roland PDF p.5, p.8](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- User patch addresses `20 00 00 00` (001) to `20 1F 00 00` (032). Patch numbers map to A-1…D-8. — [Roland PDF p.4](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Bank Select / Program Change mapping (Receive): bank MSB 87, LSB 0 = PRESET A-1…D-8, LSB 20 = USER A-1…D-8 (program 001–032). The Transmit section prints "87 00H – 87 20H (bank.17281, bank.17313)". The Owner's Manual patch list shows presets as "Bank Select MSB 87, LSB 64, Program 1–32". — [Roland PDF p.1,3](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf); [Owner's Manual patch list](https://www.deepsonic.ch/deep/docs_manuals/roland_sh-201_manual.pdf)
- Arpeggio: 16 patterns per patch (Note 1…16). Each has "Original Note" plus 32 step values (0–128), nibbled in 2 bytes each. Common block gives grid, duration, motif, octave range, accent, velocity and End Step (1–32). — [Roland PDF p.6](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- The Roland product page says the arpeggiator has "Pattern template: 32" and is "fully programmable with PC editor software". — [Roland product page](https://www.roland.com/us/products/sh-201?lang=en-US)
- Factory Reset restores "user patches and phrases (p. 24) and arpeggio settings (p. 66)". — [Owner's Manual](https://cdn.roland.com/assets/media/pdf/SH-201_OM.pdf)

### Inferences
- The conflict between "LSB 0 / 20 / 64" is probably a mix of decimal and hex notation. 0x20 = 32 (user), 0x00 = preset in hex; the PDF's "087" and "020" are likely decimal MSB 87 and hex LSB 20 (hex 0x57 = 87). The "87 00H" transmit text uses hex but 0x87 is not a valid 7-bit data byte. A tester should verify by watching what the unit transmits on patch select (MSB 87, LSB 0 or 32 is my best guess).
- The 32 arp "pattern template" in the spec sheet vs 16 pattern notes per patch suggests that the 16 patterns are the PHRASE motif data stored in each patch, while the 32 templates are the user/preset arpeggio phrase selection in the front panel. Unverified.
- Because the arpeggio data is part of each patch (stored in the 0x1542 span), a full patch backup already includes all arpeggio data.

### Gaps
- Where the recorder "phrases" (Owner's Manual p.24) and recorded songs are stored, and whether they are reachable by SysEx at all, is not documented.
- No source says what the value 128 in arpeggio steps means.
- Preset patch data cannot be read directly via SysEx per the documented map.

## 4. Bulk dump / restore: procedure, timing, size, handshake, quirks

### Takeaway
There is no special bulk-dump command. A full bank backup is 32 RQ1 messages (one per user patch, size `00 00 15 42`), and restoring is replaying the returned DT1 messages (about 20 ms apart). No handshake or ACK exists in the protocol.

### Cited Findings
- Community SysEx file "Roland_SH-201_user_bank_full_dump_sysex_command.syx" (544 bytes) is 32 consecutive RQ1 messages of the form `F0 41 10 00 00 16 11 20 nn 00 00 00 00 15 42 <sum> F7` with nn = 00…1F. I downloaded it and decoded it; checksums match the algorithm (for example nn=00 → 0x09, nn=1F → 0x6A). — [KVR video/tutorial](https://www.kvraudio.com/video/up-downloading-patchbanks-from-roland-sh-201-on-any-windows-mac-systems-now-solved-with-sysex-dump-22358) (file link on that page: http://rcssound.com/data/Roland_SH-201_user_bank_full_dump_sysex_command.syx)
- The same KVR tutorial says that, with this command file and a generic SysEx tool (MIDI-OX on Windows, SysEx Librarian on macOS), loading and saving user banks over DIN MIDI works, because Roland's editor/driver no longer installs on modern Windows/macOS. — [KVR](https://www.kvraudio.com/video/up-downloading-patchbanks-from-roland-sh-201-on-any-windows-mac-systems-now-solved-with-sysex-dump-22358)
- The mido documentation uses an SH-201 RQ1 as its sample: `F0 41 10 00 00 16 11 20 00 00 00 00 00 00 21 3F F7` (user patch 001, Patch Common, size 0x21). I verified the checksum (0x20+0x21 = 65 → 63 = 0x3F). — [mido docs](https://mido.readthedocs.io/en/stable/about_midi.html)
- DT1 responses over 256 bytes are chunked into ≤256-byte packets sent at about 20 ms intervals (PDF). Incoming DT1 to the unit: Roland's text says RQ1/DT1 "will be set automatically" (accepted automatically). — [Roland PDF p.2–3](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- "Requests must be made with fixed starting address and size" taken from the map; an invalid request gets no reply. — [Roland PDF p.2](https://static.roland.com/assets/media/pdf/SH-201_MI.pdf)
- Windows USB driver for the SH-201 is only offered for Windows XP/2000 (v1.01). Editor v1.10 is offered for Windows XP/2000 and Mac OS 10.6 and earlier. The editor ships custom patches by Jean-Michel Jarre, Jordan Rudess, Richard Barbieri and Hisashi Saito. — [Roland product page](https://www.roland.com/us/products/sh-201?lang=en-US)
- A user on the Cycling '74 forum reports that the Roland editor exposes some functions only via SysEx and that Windows 10 does not support the USB driver. They note Ableton Live filters SysEx. — [Cycling '74 forum](https://cycling74.com/forums/sending-midi-hex-messages)

### Recommended procedure (my synthesis from the cited sources)
1. Send Identity Request (`F0 7E 7F 06 01 F7`) to detect the unit and learn the device ID (reply carries dev).
2. Backup: for n in 0..31 send RQ1 `20 nn 00 00`, size `00 00 15 42`; collect the DT1 reply messages (one per block, per the GAIA analogy) until a quiet gap of about 100+ ms.
3. Restore: re-send each DT1, 20 ms or more apart, with recomputed checksums, to `20 nn 00 00 + block offset`.
4. Apply to the edit buffer: write to `10 00 00 00 + offset`. To commit to a user slot, either write directly to `20 nn …` (as above) or use the panel WRITE function (no SysEx "write" command is documented).

### Inferences
- The 20 ms packet interval is a transmit-side behaviour. A safe sender should wait at least 20 ms between DT1 packets and allow the unit time to finish before the next request, but no firmware limits (receive buffer size, time per user patch write) are documented. Must be measured.
- Because one RQ1 covers the whole 0x1542 span, the SH-201 probably replies with one DT1 per defined block (common, tone1, tone2, delay, reverb, arp common, 16 patterns = 22 messages) — the same behaviour Grauw reports for the GAIA SH-01 (25 messages for the temp patch). — [Grauw blog](https://www.grauw.nl/blog/entry/707/) (analogy only)
- The DT1 unit presumably stores written data to the user patch immediately (no separate commit), but this is unverified.

### Gaps
- No documentation of firmware versions or differences. The only version info is the Identity Reply software revision `00 03 00 00` (likely v1.03 or similar — unverified), and the PDF is v1.00 dated 2006.
- No timing or buffer limits for incoming DT1 (how fast the unit accepts packets), and no information on whether the unit transmits a dump unprompted from the panel.
- I did not find the Roland Editor's Readme_E.txt content (could list quirks); it ships inside the editor download, which I did not fetch.
- Whether a single RQ1 for the whole patch actually works on hardware (the PDF's own Example 3 says it does) versus the common dumps being per-block was not verified on real hardware.

## 5. Undocumented findings by the community (reverse engineering notes)

### Takeaway
I found no reverse-engineering projects for the SH-201 beyond the bank-dump workaround and a few forum posts. The official document is already complete enough that little needed to be reverse engineered.

### Cited Findings
- KVR tutorial by RCSSound: full user-bank dump via a prepared RQ1 file and MIDI-OX/SysEx Librarian (see section 4). — [KVR](https://www.kvraudio.com/video/up-downloading-patchbanks-from-roland-sh-201-on-any-windows-mac-systems-now-solved-with-sysex-dump-22358)
- Cycling '74 forum thread: the user captured the Roland editor's SysEx (`F0 41 10 00 00 16 12 10 00 01 00 00 6F F7`) and asked how to send it; replies suggest `sxformat`/`midiout` and warn that Ableton Live filters SysEx. — [Cycling '74 forum](https://cycling74.com/forums/sending-midi-hex-messages)
- Patch Base (Coffeeshopped) lists the SH-201 only as a synth it is "considering" adding, with a vote link; so no commercial third-party editor appears to exist. — [Patch Base](https://coffeeshopped.com/patch-base/editor/roland/sh-201)
- No GitHub repository for an SH-201 editor surfaced in my searches (search terms: "SH-201 sysex editor github", "SH-201 NRPN CC list control change editor reverse engineered sysex patch size"). midi.guide has a GAIA SH-01 CSV, but I did not find an SH-201 entry in what I looked at.

### Inferences
- The gaps listed in sections 1–4 (CC#88 duplicate, bank select numbering, phrase data) are the places where hardware experimentation with a captured official-editor session (MIDI monitor on the USB or DIN port) would produce real undocumented knowledge.

### Gaps
- Gearspace, Reddit and Roland Clan forum threads were not read directly. Search results did not surface relevant SH-201 protocol discussions, so this may be an incomplete sweep.
- The Roland Editor/Librarian itself (the VSTi, v1.10) was not analysed. It is the best reference for "phrase" and arpeggio template handling.

## 6. Shared protocol with related Roland synths (GAIA SH-01, JUNO-Gi, etc.)

### Takeaway
The SH-201 shares the Roland DT1/RQ1 framework and the same top-level address layout with the GAIA SH-01 (`01…` System, `10…` Temporary Patch, `20…` User Patches), but different model IDs. The GAIA's documents and tools are the best protocol reference.

### Cited Findings
- GAIA SH-01 model ID is `00 00 41` (SH-201 is `00 00 16`). Address map: System `01 00 00 00`, Temporary Patch `10 00 00 00`, User Patches A-1…H-8 `20 00 00 00`…`20 3F 00 00` (64 user patches vs 32 on the SH-201). Patch blocks: Common, Tone 1–3, Distortion, Flanger, Delay, Reverb, Arpeggio Common, 16 Arp Patterns. Same checksum, 256-byte/20 ms packet rule, and "#" nibble convention. — [SH-01 MIDI Implementation (Roland)](https://static.roland.com/assets/media/pdf/SH-01_MI.pdf) (as quoted by [sysexdb](https://www.sysexdb.com/roland/sh-01-gaia) and [aadl.org copy](https://aadl.org/files/catalog_guides/1501112_midiimplimentation.pdf))
- GAIA System Common has the same style of parameters (Bank Select/Program, Master Level, Master Tune as 4 nibbles, Clock Source PATCH/SYSTEM/MIDI/USB, System Tempo as nibbles, Pedal Polarity/Assign, D Beam Sens, Rx/Tx Channel). — [aadl.org copy of SH-01 MIDI Imp.](https://aadl.org/files/catalog_guides/1501112_midiimplimentation.pdf)
- Grauw's GAIA notes: a whole-patch RQ1 gets back "25 sysex messages (one for each parameter block)", and the response format equals the accepted input format, so recorded dumps can be replayed to restore state. Because only around 100 CCs exist, the GAIA sends some controls (for example ADSR) as SysEx. Grauw published an open-source GAIA tool. — [Grauw blog 707](https://www.grauw.nl/blog/entry/707/); [Grauw blog 645](https://www.grauw.nl/blog/entry/645/); source at https://github.com/grauw/gaia-tool (linked from the blog; not opened by me)
- sysexdb notes for the GAIA: suggested delay between messages 20 ms; with the "extra edit mode" envelope sliders send SysEx instead of CCs. — [sysexdb GAIA](https://www.sysexdb.com/roland/sh-01-gaia)
- midi.guide has a GAIA SH-01 CC table with only 7 entries. — [midi.guide](https://midi.guide/d/roland/gaia-sh-01)
- I did not look at the JUNO-Gi implementation. Other generic Roland references appeared in search (SoundPalette for SC-55/GS), but they use different model IDs and address layouts.

### Inferences
- A generic "Roland DT1/RQ1 engine" (address arithmetic, 7-bit sizes, checksum, nibble fields, 256-byte chunking) can serve the SH-201 and the GAIA with different tables.
- The SH-201 and GAIA were designed by the same team around the same framework; the SH-201's Patch Common/Tone layout is not the same as the GAIA's, so tables cannot be reused, only the engine.

### Gaps
- JUNO-Gi and other Roland models were not checked. The question about firmware differences between SH-201 units remains unanswered.
- I did not read the GAIA's full parameter tables or the Grauw code to check what reverse engineering tricks they contain.
