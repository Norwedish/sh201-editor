// The PATCH SETTINGS area (Tasks 21 and 22), as in the approved mockup
// (docs/design/panel-mockup.html): the effects with the tones' send depths,
// the audio filter of EXT IN, the arpeggio and the controllers.

import { patternWindow } from "../patternWindow.svelte";
import { action, choice, col, dropdown, group, knob, matrix, section, stepper, toggle, type Area } from "./types";

const SPLIT = 2;

export function settingsArea(): Area {
  return {
    id: "settings",
    title: "Patch settings",
    sub: "effects, ext in, arpeggio and controllers",
    rows: [
      {
        sections: [
          section(
            "Effects",
            "dark",
            [
              group(
                "Delay",
                toggle("common.delay_switch", "FX on"),
                knob("delay.time", "Time"),
                knob("delay.feedback", "Feedback"),
                knob("delay.hf_damp", "HF damp", { small: true }),
                knob("delay.modulation_rate", "Mod rate", { small: true }),
                knob("delay.modulation_depth", "Mod depth", { small: true }),
                knob("upper.delay_depth", "Depth upper"),
                knob("lower.delay_depth", "Depth lower"),
              ),
              group(
                "Reverb",
                toggle("common.reverb_switch", "FX on"),
                knob("reverb.time", "Time"),
                knob("reverb.pre_delay", "Pre delay", { small: true }),
                knob("reverb.size", "Size", { small: true }),
                knob("reverb.high_cut", "High cut", { small: true }),
                knob("reverb.density", "Density", { small: true }),
                knob("reverb.diffusion", "Diffusion", { small: true }),
                knob("reverb.hf_damp_frequency", "HF damp", { small: true }),
                knob("reverb.hf_damp_gain", "HF gain", { small: true }),
                knob("reverb.lf_damp_frequency", "LF damp", { small: true }),
                knob("reverb.lf_damp_gain", "LF gain", { small: true }),
                knob("upper.reverb_depth", "Depth upper"),
                knob("lower.reverb_depth", "Depth lower"),
              ),
            ],
            { stack: true },
          ),
          // The audio filter is not stored in the patch, and the editor
          // cannot read it: it sets the filter when it connects.
          section("Ext in", "maroon", [
            group(
              "Audio filter",
              knob("audioFilter.cutoff", "Cutoff", {
                tip: "Sent as CC 2. The editor cannot read it, so it opens the filter fully when it connects.",
              }),
              knob("audioFilter.resonance", "Resonance", {
                tip: "Sent as CC 4. The editor sets it to 0 when it connects.",
              }),
            ),
          ]),
        ],
      },
      {
        sections: [
          section("Arpeggio", "black", [
            col(
              toggle("common.arpeggio_switch", "Arpeggio", { press: true }),
              toggle("common.arpeggio_hold", "Hold", { press: true }),
            ),
            knob("common.tempo", "Tempo", { tip: "The patch's tempo, also for LFOs in tempo sync." }),
            choice("common.split_arpeggio", "In split", {
              step: "none",
              dim: (get) => get("common.keyboard_mode") !== SPLIT,
            }),
            col(dropdown("arpeggioCommon.grid", "Grid"), dropdown("arpeggioCommon.motif", "Motif")),
            knob("arpeggioCommon.duration", "Duration"),
            stepper("arpeggioCommon.octave_range", "Octave range"),
            knob("arpeggioCommon.accent_rate", "Accent"),
            knob("arpeggioCommon.velocity", "Velocity"),
            knob("arpeggioCommon.end_step", "End step"),
            action("Pattern", () => (patternWindow.open = true), "Edit the arpeggio pattern"),
          ]),
          section("Controllers", "black", [
            matrix(
              "Destination",
              ["common.modulation_destination", "Modulation"],
              ["common.pitch_bend_destination", "Pitch bend"],
              ["common.d_beam_destination", "D Beam"],
              ["common.expression_destination", "Expression"],
            ),
            col(dropdown("common.modulation_assign", "Modulation assign"), dropdown("common.d_beam_assign", "D Beam assign")),
            col(
              choice("common.d_beam_polarity", "D Beam polarity", { step: "none" }),
              toggle("common.active_expression", "Active expression"),
            ),
          ]),
        ],
      },
    ],
  };
}
