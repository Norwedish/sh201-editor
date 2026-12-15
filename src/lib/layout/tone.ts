// The UPPER and LOWER areas (Task 21), as in the approved mockup
// (docs/design/panel-mockup.html). The tones' send depths are in EFFECTS.

import {
  action,
  choice,
  col,
  group,
  knob,
  row,
  section,
  selector,
  slider,
  stepper,
  toggle,
  type Area,
  type Getter,
  type Item,
  type Section,
} from "./types";

export type ToneBlock = "upper" | "lower";

/** PW-SQU, FB-OSC and SUPER-SAW: the waveforms that PW/FEEDBACK shapes. */
const SHAPED_BY_PW = [2, 6, 7];

function osc(tone: ToneBlock, n: 1 | 2): Item {
  const key = (id: string) => `${tone}.osc${n}_${id}`;
  const osc1Pitch = `${tone}.osc1_coarse_tune`;
  // OSC 2's INTERVAL buttons set its pitch relative to OSC 1's.
  const interval: Item[] =
    n === 2
      ? [
          action("-OCT", (get, set) => set(key("coarse_tune"), (get(osc1Pitch) ?? 64) - 12), "OSC 2 one octave below OSC 1"),
          action("5TH", (get, set) => set(key("coarse_tune"), (get(osc1Pitch) ?? 64) + 7), "OSC 2 a fifth above OSC 1"),
        ]
      : [];
  return group(
    `OSC ${n}`,
    selector(key("waveform"), "wave", "WAVE"),
    col(toggle(key("pitch_wide"), "Wide"), ...interval),
    knob(key("coarse_tune"), "Pitch"),
    knob(key("fine_tune"), "Detune"),
    // A zero-width space lets a wide font break the label after the slash.
    knob(key("pulse_width"), "PW/​Feedback", {
      dim: (get) => !SHAPED_BY_PW.includes(get(key("waveform")) ?? 0),
    }),
  );
}

function lfo(tone: ToneBlock, n: 1 | 2): Section {
  const key = (id: string) => `${tone}.lfo${n}_${id}`;
  const synced = (get: Getter) => get(key("tempo_sync")) === 1;
  return section(`LFO ${n}`, "dark", [
    selector(key("shape"), "shape", "SHAPE"),
    col(toggle(key("tempo_sync"), "Tempo sync"), toggle(key("key_trigger"), "Key trig", { small: true })),
    col(
      knob(key("rate"), "Rate", { ends: ["SLOW", "FAST"], dim: synced }),
      row(
        knob(key("sync_note"), "Note", { small: true, dim: (get) => !synced(get) }),
        knob(key("fade_time"), "Fade", { small: true }),
      ),
    ),
    group("Destination 1", col(choice(key("destination_1"), undefined, { rows: 4 }), knob(key("depth_1"), "Depth"))),
    group("Destination 2", col(choice(key("destination_2"), undefined, { rows: 4 }), knob(key("depth_2"), "Depth"))),
  ]);
}

export function toneArea(tone: ToneBlock): Area {
  const key = (id: string) => `${tone}.${id}`;
  return {
    id: tone,
    title: tone === "upper" ? "Upper" : "Lower",
    sub: "tone",
    lamp: true,
    rows: [
      {
        arrows: true,
        sections: [
          section("OSC 1 / OSC 2", "white", [osc(tone, 1), osc(tone, 2)], { stack: true }),
          section("Pitch env", "dark", [
            group("Time", slider(key("pitch_env_attack"), "A"), slider(key("pitch_env_decay"), "D")),
            group("Depth", slider(key("osc1_pitch_env_depth"), "OSC 1"), slider(key("osc2_pitch_env_depth"), "OSC 2")),
          ]),
          section(
            "Mix/Mod",
            "white",
            [
              choice(key("mix_mod_type"), "Type"),
              knob(key("mix_mod_balance"), "Balance", { ends: ["OSC 1", "OSC 2"] }),
              // The panel lists CUT, FLAT, BOOST.
              choice(key("mix_mod_low_freq"), "Low freq", { order: [2, 0, 1] }),
            ],
            { stack: true },
          ),
          section(
            "Filter",
            "white",
            [
              // The panel lists LPF, HPF, BPF, BYPASS.
              choice(key("filter_type"), "Type", { order: [1, 2, 3, 0] }),
              choice(key("filter_slope"), "Slope"),
              knob(key("filter_cutoff"), "Cutoff"),
              knob(key("filter_resonance"), "Resonance"),
              knob(key("filter_keyfollow"), "Key follow"),
            ],
            {
              under: section("Filter env", "dark", [
                slider(key("filter_env_attack"), "A"),
                slider(key("filter_env_decay"), "D"),
                slider(key("filter_env_sustain"), "S"),
                slider(key("filter_env_release"), "R"),
                slider(key("filter_env_depth"), "Depth"),
                knob(key("filter_velocity_sens"), "Velo sens", { small: true }),
              ]),
            },
          ),
          section(
            "Amp",
            "white",
            [
              knob(key("amp_level"), "Level"),
              col(
                toggle(key("amp_overdrive"), "Overdrive"),
                knob(key("amp_overdrive_drive"), "Drive", { small: true, dim: (get) => get(key("amp_overdrive")) !== 1 }),
              ),
              knob(key("amp_pan"), "Pan", { small: true, ends: ["L", "R"] }),
            ],
            {
              under: section("Amp env", "dark", [
                slider(key("amp_env_attack"), "A"),
                slider(key("amp_env_decay"), "D"),
                slider(key("amp_env_sustain"), "S"),
                slider(key("amp_env_release"), "R"),
                knob(key("amp_velocity_sens"), "Velo sens", { small: true }),
              ]),
            },
          ),
        ],
      },
      {
        sections: [
          section(
            "Voice",
            "black",
            [
              // The panel lists POLY, then SOLO, then SOLO+LEGATO.
              row(stepper(key("octave_shift"), "Octave", { press: true }), choice(key("mono_solo"), "Solo", { order: [0, 2, 1], step: "press" })),
              row(
                toggle(key("portamento"), "Portamento", { press: true }),
                knob(key("portamento_time"), "Time", { small: true, dim: (get) => get(key("portamento")) !== 1 }),
                knob(key("pitch_bend_range"), "Bend range", { small: true }),
              ),
            ],
            { stack: true },
          ),
          lfo(tone, 1),
          lfo(tone, 2),
        ],
      },
    ],
  };
}
