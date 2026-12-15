// The PATCH SETTINGS area. Task 21 places the tones' send depths in EFFECTS,
// as the approved design has them; Task 22 adds the rest of the area.

import { group, knob, section, type Area } from "./types";

export function settingsArea(): Area {
  return {
    id: "settings",
    title: "Patch settings",
    sub: "effects",
    rows: [
      {
        sections: [
          section(
            "Effects",
            "dark",
            [
              group("Delay", knob("upper.delay_depth", "Depth upper"), knob("lower.delay_depth", "Depth lower")),
              group("Reverb", knob("upper.reverb_depth", "Depth upper"), knob("lower.reverb_depth", "Depth lower")),
            ],
          ),
        ],
      },
    ],
  };
}
