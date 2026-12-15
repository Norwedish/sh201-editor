import { describe, expect, it } from "vitest";
import { SHAPE_MARKS, WAVE_MARKS } from "./marks";

describe("the selectors' marks", () => {
  it("have one mark per waveform and per LFO shape", () => {
    expect(WAVE_MARKS).toHaveLength(9);
    expect(SHAPE_MARKS).toHaveLength(7);
  });

  it("print words where the panel does", () => {
    expect(WAVE_MARKS.slice(5)).toEqual([
      { words: ["NOISE"] },
      { words: ["FB OSC"] },
      { words: ["SUPER", "SAW"] },
      { boxed: "EXT IN" },
    ]);
    expect(SHAPE_MARKS[6]).toEqual({ words: ["RANDOM"] });
  });
});
