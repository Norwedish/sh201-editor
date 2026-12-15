import { describe, expect, it } from "vitest";
import { patchArea } from "./patch";
import { settingsArea } from "./settings";
import { systemArea } from "./system";
import { toneArea } from "./tone";
import { actions, controlKeys, controls, type Area, type Control } from "./types";

function control(area: Area, key: string): Control {
  const found = controls(area).find((candidate) => candidate.key === key);
  if (!found) throw new Error(`no control for ${key}`);
  return found;
}

/** Whether a control is dimmed with these values; the rest are 0. */
function dimmed(area: Area, key: string, values: Record<string, number>): boolean {
  return control(area, key).dim?.((other) => values[other] ?? 0) ?? false;
}

describe("toneArea", () => {
  it("gives every control a key of its tone, once", () => {
    const keys = controlKeys(toneArea("upper"));
    expect(new Set(keys).size).toBe(keys.length);
    expect(keys.every((key) => key.startsWith("upper."))).toBe(true);
    // 64 parameters, of which EFFECTS shows the two send depths.
    expect(keys).toHaveLength(62);
  });

  it("lays out the lower tone like the upper one", () => {
    const upper = controlKeys(toneArea("upper")).map((key) => key.replace("upper.", "lower."));
    expect(controlKeys(toneArea("lower"))).toEqual(upper);
  });

  it("leaves the tones' send depths to EFFECTS, which shows both tones'", () => {
    const sends = controlKeys(settingsArea()).filter((key) => key.startsWith("upper.") || key.startsWith("lower."));
    expect(sends.sort()).toEqual(
      ["lower.delay_depth", "lower.reverb_depth", "upper.delay_depth", "upper.reverb_depth"],
    );
    for (const tone of ["upper", "lower"] as const) {
      const all = [...controlKeys(toneArea(tone)), ...sends.filter((key) => key.startsWith(`${tone}.`))];
      expect(new Set(all).size).toBe(64);
    }
  });

  it("puts the parameters without a control on the synth in small controls", () => {
    const small = controls(toneArea("upper"))
      .filter((candidate) => candidate.small)
      .map((candidate) => candidate.key.replace("upper.", ""));
    expect(small.sort()).toEqual([
      "amp_overdrive_drive",
      "amp_pan",
      "amp_velocity_sens",
      "filter_velocity_sens",
      "lfo1_fade_time",
      "lfo1_key_trigger",
      "lfo1_sync_note",
      "lfo2_fade_time",
      "lfo2_key_trigger",
      "lfo2_sync_note",
      "pitch_bend_range",
      "portamento_time",
    ]);
  });
});

describe("the patch areas", () => {
  const keys = [...controlKeys(patchArea()), ...controlKeys(settingsArea())];

  it("give every parameter of Common, Delay, Reverb, Arpeggio Common and the audio filter one control", () => {
    expect(new Set(keys).size).toBe(keys.length);
    const count = (block: string) => keys.filter((key) => key.startsWith(`${block}.`)).length;
    expect(count("common")).toBe(19);
    expect(count("delay")).toBe(5);
    expect(count("reverb")).toBe(10);
    expect(count("arpeggioCommon")).toBe(7);
    expect(count("audioFilter")).toBe(2);
  });

  it("dim the keyboard part outside SINGLE, and the split point and split arpeggio outside SPLIT", () => {
    const both = { ...patchArea(), rows: [...patchArea().rows, ...settingsArea().rows] };
    const mode = (value: number) => ({ "common.keyboard_mode": value });
    expect(dimmed(both, "common.keyboard_part", mode(0))).toBe(false);
    expect(dimmed(both, "common.keyboard_part", mode(1))).toBe(true);
    expect(dimmed(both, "common.split_point", mode(2))).toBe(false);
    expect(dimmed(both, "common.split_point", mode(0))).toBe(true);
    expect(dimmed(both, "common.split_arpeggio", mode(2))).toBe(false);
    expect(dimmed(both, "common.split_arpeggio", mode(1))).toBe(true);
  });
});

describe("the system area", () => {
  const area = systemArea();
  const keys = controlKeys(area);

  it("gives every system setting one control", () => {
    expect(new Set(keys).size).toBe(keys.length);
    expect(keys.every((key) => key.startsWith("system."))).toBe(true);
    expect(keys).toHaveLength(25);
  });

  it("dims the system tempo unless the clock source is SYSTEM", () => {
    expect(dimmed(area, "system.system_tempo", { "system.clock_source": 1 })).toBe(false);
    expect(dimmed(area, "system.system_tempo", { "system.clock_source": 0 })).toBe(true);
  });

  it("says on hover which settings can cut the editor off", () => {
    for (const key of ["system.rx_tx_channel", "system.tx_edit_data", "system.local_switch"]) {
      expect(controls(area).find((control) => control.key === key)?.tip).toBeTruthy();
    }
  });
});

describe("dimmed controls", () => {
  const upper = toneArea("upper");

  it("dims PW/FEEDBACK unless the waveform is PW-SQU, FB-OSC or SUPER-SAW", () => {
    expect(dimmed(upper, "upper.osc1_pulse_width", { "upper.osc1_waveform": 0 })).toBe(true);
    for (const waveform of [2, 6, 7]) {
      expect(dimmed(upper, "upper.osc1_pulse_width", { "upper.osc1_waveform": waveform })).toBe(false);
    }
    expect(dimmed(upper, "upper.osc2_pulse_width", { "upper.osc2_waveform": 6 })).toBe(false);
  });

  it("dims RATE in tempo sync, and NOTE without it", () => {
    const synced = { "upper.lfo2_tempo_sync": 1 };
    expect(dimmed(upper, "upper.lfo2_rate", synced)).toBe(true);
    expect(dimmed(upper, "upper.lfo2_sync_note", synced)).toBe(false);
    expect(dimmed(upper, "upper.lfo2_rate", {})).toBe(false);
    expect(dimmed(upper, "upper.lfo2_sync_note", {})).toBe(true);
  });

  it("dims DRIVE without overdrive, and the portamento time without portamento", () => {
    expect(dimmed(upper, "upper.amp_overdrive_drive", {})).toBe(true);
    expect(dimmed(upper, "upper.amp_overdrive_drive", { "upper.amp_overdrive": 1 })).toBe(false);
    expect(dimmed(upper, "upper.portamento_time", {})).toBe(true);
    expect(dimmed(upper, "upper.portamento_time", { "upper.portamento": 1 })).toBe(false);
  });
});

describe("the INTERVAL buttons", () => {
  function press(label: string, osc1: number): number | undefined {
    const action = actions(toneArea("lower")).find((candidate) => candidate.label === label);
    if (!action) throw new Error(`no ${label} button`);
    let written: number | undefined;
    action.run(
      (key) => (key === "lower.osc1_coarse_tune" ? osc1 : undefined),
      (key, value) => {
        if (key === "lower.osc2_coarse_tune") written = value;
      },
    );
    return written;
  }

  it("put OSC 2 an octave below OSC 1", () => {
    expect(press("-OCT", 64)).toBe(52);
  });

  it("put OSC 2 a fifth above OSC 1", () => {
    expect(press("5TH", 64)).toBe(71);
  });
});
