# The editor's panel: design

**Status:** approved by the owner on 2026-12-15, after three rounds of mockups (Task 21). The approved mockup is [`panel-mockup.html`](panel-mockup.html): open it in a browser. It is self-contained, its values are made up, and it sends nothing. It covers Tasks 21, 22, 22a and 22b.

## How it looks

The editor follows the design language of the SH-201 itself. A first mockup in the style of Roland's old SH-201 Editor did not appeal to the owner, who found its colours dull.

- **Case and sections:**
  - a black case;
  - white sections with bold black lettering, a rule after each title and a cut top-right corner;
  - dark sections for the pitch envelope, the filter and amp envelopes and the LFOs;
  - maroon for EXT IN;
  - red lights and red accents, and the panel's signal-flow arrows between OSC, MIX/MOD, FILTER and AMP.
- **Original artwork only:** no Roland bitmaps, logos or typefaces. Labels use a condensed system font (Bahnschrift SemiCondensed on Windows).
  - A control's label wraps at 74 px. A single word that is wider, as RESONANCE is in Linux's wider fallback fonts, widens the control instead.
- **Knobs:** silver, with a two-tone top and a black line, inside a printed scale of 21 ticks.
  - The scale lights red from its start, or from its centre for ± parameters, up to the value.
  - Its ends carry MIN and MAX, − and +, or what the panel prints there (OSC 1 and OSC 2, SLOW and FAST, L and R).
- **Sliders:** for the envelopes, with a dark track, a chrome cap and a red fill.
- **Two kinds of buttons, as on the synth:**
  - **Small buttons** whose whole face lights red while their function is on: WIDE, OVERDRIVE, TEMPO SYNC, KEY TRIG, FX ON, ACTIVE EXPRESSION and the system switches. Unlit small buttons step through options.
  - **Larger black buttons** with a stripe in their upper part that lights red: patch choice, WRITE, PORTAMENTO, ARPEGGIO, HOLD, OCTAVE DOWN and UP, and LOWER and UPPER.
- **Choices:** a column of white dots in a black capsule, with the chosen one red.
  - The option names can be clicked.
  - A button beside the capsule steps to the next option, as on the panel.
- **WAVE and SHAPE:** rotary selectors.
  - Each is a black plate with a ring of dots and two buttons that step back and forth.
  - The waveforms sit around the plate as icons, or as words where the panel prints words: NOISE, FB OSC, SUPER SAW, EXT IN and RANDOM.
- **Other controls:**
  - dropdowns for long lists (D Beam assign, motif, grid, modulation assign, pedal assign);
  - steppers for small ranges;
  - a matrix for the four controller destinations.
- **Values:** every control shows its value in a small red display.

## What it shows

- **Everything:** every parameter of the patch and of the system has its own control. That includes the ones the synth reaches only through button combinations, or not at all.
  - Those are smaller, and they sit in the section they belong to: PAN in AMP, FADE and NOTE in the LFO.
  - A test checks that every table parameter has exactly one control.
- **Unknown values:** a control whose value the editor does not know is disabled. That happens to the system settings if the synth does not send System Common.
- **Dimmed controls:** a control without effect in the current settings is dimmed but stays usable. For example:
  - PW/FEEDBACK, except with PW-SQU, FB OSC or SUPER SAW;
  - RATE while TEMPO SYNC is on, and NOTE while it is off;
  - DRIVE while OVERDRIVE is off;
  - SPLIT POINT outside SPLIT mode.
- **Labels:** where the Owner's Manual prints a value more readably than the parameter tables do, the tables' display strings change to match. Examples: grid 1/16 instead of 16_, motif UP (L) instead of UP/L, pan L64…C…R63, and master tune in Hz.
- **EXT IN:** of the audio filter, only cutoff and resonance can be reached from outside, as CC 2 and CC 4. They have no address in the synth's memory, so the editor cannot read them.
  - **On every connection** the editor sets the audio filter fully open: cutoff 127, resonance 0. Then the editor and the synth agree. The owner chose this on 2026-12-15, over showing the knobs as unknown.
  - Choosing another patch leaves the audio filter as it is, because it is not stored in the patch.
  - INPUT VOL, CENTER CANCEL, TYPE, SLOPE and FILTER ON stay on the synth.
  - The synth sends CC 2 and CC 4 when its AUDIO FILTER knobs turn, and the editor's knobs follow them (seen on the hardware on 2026-12-15).
- **Not in V1:** the arpeggio pattern editor, which is V2. Its button is shown but disabled.

## Layout

- **One long page.** Jump links in the top bar lead to its parts, which run from top to bottom:
  1. **PATCH:**
     - name, current patch, GROUP, BANK and NUMBER, and WRITE;
     - keyboard mode and part, split point, tone balance and patch level.
  2. **PATCH SETTINGS:**
     - effects, with the tones' send depths;
     - the EXT IN audio filter;
     - the arpeggio, with the patch tempo;
     - the controllers.
  3. **UPPER**, then **LOWER:** both tones at once, one under the other.
     - **First row:** OSC 1 and OSC 2, PITCH ENV, MIX/MOD, FILTER with its envelope, and AMP with its envelope.
     - **Second row:** VOICE, LFO 1 and LFO 2.
  4. **SYSTEM:** the settings of the whole synth, which are not stored in a patch.
- **Side by side:** OSC 1 and OSC 2 have their own controls, and so do LFO 1 and LFO 2. The synth shares one set between each pair.
- **Width:** at the page's own size, each row fits 1433 px, the width of a maximized window on a 1920 px screen at 125 % scaling. Narrower windows wrap sections onto the next line. A section grows to at most 1.6 times its natural width.
- **Zoom:** it applies to the whole page, top bar included.
  - **Auto,** the default: in a window wider than the panel's widest row, the page is enlarged until the panel fills the width, up to 200 %.
  - **Fixed:** from 50 % to 300 % in a browser's steps (50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250 and 300 %). It is chosen with the top bar's − and +, or with Ctrl + and Ctrl −; AUTO or Ctrl 0 goes back to Auto.
  - **Remembered:** the editor starts with the last choice.
- **Window:** it opens maximized.
- **Handling:**
  - drag knobs and sliders up and down;
  - double-click a knob or slider with a centre to set it to 0;
  - use the arrow keys, Page Up and Down, Home and End.
- **An app, not a web page:**
  - text cannot be selected, except in text fields;
  - a right click opens no menu;
  - on Windows, the browser's shortcut keys are off, such as F5 and Ctrl+R (reload), Ctrl+F (find) and Ctrl+P (print). The zoom keys are the editor's own and keep working.

## Patch choice and WRITE

- **Choosing a patch:** GROUP, BANK and NUMBER send Bank Select and a Program Change, and the editor then reads the patch.
  - **Receive switches:** the synth follows only while its Receive Program Change and Receive Bank Select are on. When they are off, the patch keys are disabled, and a warning says where to turn them on (SYSTEM, MIDI, Receive).
  - **Unsaved edits:** when the temporary patch is EDITED, choosing another patch asks first whether to discard the changes.
- **WRITE:** it stores the edited temporary patch in a USER slot, but only after a confirmation that names the slot and the patch it replaces. Preset patches cannot be overwritten.
  - **Target:** the confirmation has its own choice of USER bank and number, set to the current slot at first. It shows the name of the patch that the write would replace.

## Backup and restore

The owner's choices of 2026-12-16, for Task 23. The approved mockup has no design for them.

- **Where:** a BACKUP button in the top bar opens a window with Backup, the list of backups, Restore and a progress bar.
- **Files:**
  - **Backup:** it saves the 32 user patches as one `.syx` in a fixed folder, `Documents\SH-201 Editor\Backups`, with the date and time in the name. A button opens the folder.
  - **Restore:** it takes a backup from the list of that folder, or any other `.syx` through an Open dialog (`tauri-plugin-dialog`).
- **Restore:** it writes all 32 user patches, or only the slots that are ticked. It asks for a confirmation first, paces its messages and reads each slot back.
- **As built:**
  - **Names:** a backup is called after its local date and time, such as `SH-201 backup 2026-12-16 21-50-03.syx`, so the list shows the newest first. The editor never overwrites a file.
  - **Slots:** one check box per user slot, named with the patch that the backup holds for it, all ticked at first, with All and None. A slot that the file does not hold is greyed out.
  - **Pace:** the pause between messages (40 ms at first) and between patches (250 ms) can be changed in the window, from 1 to 1000 ms and 1 to 5000 ms.
  - **Stopping:** a restore stops at the first slot that does not read back as written, and says which one.

## Sound and recording

The owner's choice of 2026-12-31, from three mock-ups (Task 49). `spec/SPEC-audio-bridge.md` says what the controls do.

- **The AUDIO area:** between PATCH and PATCH SETTINGS, with three sections: TO PC, TO SYNTH and, in maroon, RECORD.
  - **TO PC and TO SYNTH:** a larger black button for on and off, a dropdown for the device, a LEVEL knob, and a stereo meter of red lights from -60 to 0 dB.
  - **RECORD:** the REC button, the elapsed time in a red display, and a button that opens the folder.
  - **Status:** one line at the right of the area's title. What is wrong with TO SYNTH, or may go wrong, is under its list of sources.
  - **Devices that would make a loop** stay in the lists, but cannot be chosen, and the list says why.
- **The strip:** the same controls on one line under the top bar.
  - It shows only while the AUDIO area is out of view, so there is always exactly one of the two.
  - It lies over the page, so nothing on the panel moves when it appears.
  - It stays on one line: in a narrower window it leaves out the levels' numbers, and then the meters. Its status has only the latencies.
- **The meter of TO PC,** labelled SYNTH, shows what the synth sends, before LEVEL, because a recording gets the same. That of TO SYNTH, labelled PC, shows what goes to the synth, also before LEVEL.
- **The level of TO SYNTH** starts at -12 dB the first time, because the PC's sound is often much louder than the synth's.
- **The keyboard:** a control that gets the focus under the top bar or the strip is scrolled into view.
- **Without sound:** where the AUDIO area is absent, as on Linux, the strip is too.

## The owner's decisions

On 2026-12-14 and 2026-12-15, while reviewing the mockups:

- **Tones:** both are shown at once, one under the other, rather than one at a time with UPPER and LOWER buttons.
- **Pairs:** OSC 1 and 2, and LFO 1 and 2, sit side by side.
- **Parameters without a control on the synth:** they are small, in their own section.
- **Style:** the synth's, with more red, and the synth's two kinds of buttons and its knobs.
- **Page order:** PATCH SETTINGS above the tones.
- **Window:** maximized.
- **Zoom,** after the visual check of Task 21:
  - Auto fills a wide window, the top bar included;
  - a fixed zoom can be chosen with buttons and keys, in fixed steps from 50 % to 300 %, and is remembered.
- **EXT IN,** while Task 22 was built: the editor sets the audio filter fully open on every connection, rather than showing its knobs as unknown.
- **An app, not a web page,** after the visual check of Task 22: no text selection, no right-click menu and no browser shortcut keys.
- **Master Tune,** during the hardware check of Task 22a: its centre is always 440.00 Hz.
- **Patch bar,** before Task 22b:
  - patches are chosen with Bank Select and a Program Change, with a warning when the synth's receive switches are off;
  - a confirmation before unsaved edits are discarded;
  - WRITE chooses its own target slot.
- **Scope:**
  - the system settings move from V2 to V1;
  - a patch bar with patch choice and WRITE joins V1;
  - the arpeggio pattern editor stays V2.
