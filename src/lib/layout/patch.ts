// The PATCH area (Tasks 22 and 22b), as in the approved mockup
// (docs/design/panel-mockup.html): the patch bar with the name, the patch
// choice and WRITE, and the keyboard.

import { choice, keys, knob, patchBar, section, type Area, type Getter } from "./types";

const mode = (get: Getter) => get("common.keyboard_mode");
const SINGLE = 0;
const SPLIT = 2;

export function patchArea(): Area {
  return {
    id: "patch",
    title: "Patch",
    sub: "name, choice and keyboard",
    rows: [
      {
        sections: [
          section("Patch", "black", [patchBar()]),
          section("Keyboard", "black", [
            // The panel's DUAL/SPLIT button steps through the modes.
            choice("common.keyboard_mode", "Mode", { step: "press" }),
            // LOWER and UPPER choose the tone that plays in SINGLE mode.
            keys("common.keyboard_part", "Part", { order: [1, 0], dim: (get) => mode(get) !== SINGLE }),
            knob("common.split_point", "Split point", { dim: (get) => mode(get) !== SPLIT }),
            knob("common.tone_balance", "Tone balance", { ends: ["LOWER", "UPPER"] }),
            knob("common.level", "Patch level"),
          ]),
        ],
      },
    ],
  };
}
