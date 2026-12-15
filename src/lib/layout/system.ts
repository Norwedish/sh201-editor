// The SYSTEM area (Task 22a), as in the approved mockup
// (docs/design/panel-mockup.html): the settings of the whole SH-201, which
// are not stored in a patch. Three of them can cut the editor off, and say
// so on hover; all three change only with a click.

import { choice, dropdown, group, knob, section, stepper, toggle, type Area } from "./types";

/** The clock source whose tempo is the system tempo. */
const SYSTEM_CLOCK = 1;

export function systemArea(): Area {
  return {
    id: "system",
    title: "System",
    sub: "settings of the whole synth, not stored in a patch",
    rows: [
      {
        sections: [
          section("MIDI", "black", [
            stepper("system.rx_tx_channel", "Channel", {
              tip: "The channel the synth listens and sends on. The editor sends its Control Changes on it.",
            }),
            group(
              "Receive",
              toggle("system.rx_program_change", "Prog chg"),
              toggle("system.rx_bank_select", "Bank sel"),
            ),
            group(
              "Transmit",
              toggle("system.tx_program_change", "Prog chg"),
              toggle("system.tx_bank_select", "Bank sel"),
              toggle("system.tx_edit_data", "Edit data", {
                tip: "The editor follows the synth's buttons and menus only while this is on.",
              }),
              toggle("system.tx_active_sensing", "Act sens"),
            ),
            group("Thru", toggle("system.soft_thru", "Soft thru"), toggle("system.midi_usb_thru", "MIDI-USB")),
          ]),
          section("Tune & level", "black", [
            knob("system.master_tune", "Master tune"),
            knob("system.master_key_shift", "Key shift"),
            stepper("system.transpose", "Transpose"),
            stepper("system.octave_shift", "Octave"),
            knob("system.master_level", "Master level"),
          ]),
          section("Clock", "black", [
            choice("system.clock_source", "Source", { step: "none" }),
            knob("system.system_tempo", "System tempo", {
              dim: (get) => get("system.clock_source") !== SYSTEM_CLOCK,
            }),
          ]),
        ],
      },
      {
        sections: [
          section("Keyboard", "black", [
            toggle("system.local_switch", "Local", {
              tip: "Off disconnects the synth's keyboard and controls from its sound, which then answers MIDI only.",
            }),
            toggle("system.remote_keyboard", "Remote kbd"),
            toggle("system.patch_remain", "Patch remain"),
          ]),
          section("Pedal", "black", [
            choice("system.pedal_polarity", "Polarity", { step: "none" }),
            dropdown("system.pedal_assign", "Assign"),
          ]),
          section("D Beam", "black", [stepper("system.d_beam_sens", "Sensitivity")]),
          section("Recorder", "black", [
            toggle("system.recorder_sync_output", "Sync out"),
            choice("system.metronome_mode", "Metronome", { step: "none" }),
            stepper("system.metronome_level", "Level"),
          ]),
        ],
      },
    ],
  };
}
