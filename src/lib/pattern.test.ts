import { describe, expect, it } from "vitest";
import {
  applied,
  cellName,
  click,
  dragged,
  enqueue,
  gridOf,
  isBlack,
  keyEdits,
  kindOf,
  mayTie,
  moved,
  noteName,
  OFF,
  patternKey,
  randomTool,
  REST,
  rollOf,
  sendsAsBlocks,
  shiftClick,
  START_PATTERNS,
  startTool,
  stepsText,
  TIE,
  velocity,
  type Edit,
  type Grid,
} from "./pattern";

const C3 = 48;
const D3 = 50;
const E3 = 52;
const G3 = 55;
const C4 = 60;

function blank(note = OFF): Grid {
  return { rows: Array.from({ length: 16 }, () => ({ note, cells: Array<number>(32).fill(REST) })), endStep: 16 };
}

/** C3 On 127 then Tie, E3 On 90 at step 5, G3 On 64 at step 9; End Step 16. */
function sample(): Grid {
  const grid = blank();
  [C3, E3, G3].forEach((note, row) => (grid.rows[row].note = note));
  grid.rows[0].cells[0] = 127;
  grid.rows[0].cells[1] = TIE;
  grid.rows[1].cells[4] = 90;
  grid.rows[2].cells[8] = 64;
  return grid;
}

const notesOf = (grid: Grid) => grid.rows.map((row) => row.note).filter((note) => note !== OFF);

/** The grid after edits that must not be refused. */
function after(grid: Grid, edits: Edit[] | "full"): Grid {
  if (edits === "full") throw new Error("refused");
  return applied(grid, edits);
}

describe("the values", () => {
  it("read 0 as Rest, 1 to 127 as On and 128 as Tie, as the core does", () => {
    expect([0, 1, 127, 128].map(kindOf)).toEqual(["rest", "on", "on", "tie"]);
  });

  it("name the pattern parameters as the backend does", () => {
    expect(patternKey(3, 0)).toBe("pattern3.original_note");
    expect(patternKey(3, 5)).toBe("pattern3.step_05");
    expect(patternKey(16, 32)).toBe("pattern16.step_32");
  });

  it("make the grid from the panel's values", () => {
    expect(gridOf(() => undefined)).toBeNull();
    const values = new Map([
      [patternKey(1, 0), 60],
      [patternKey(3, 5), 100],
      ["arpeggioCommon.end_step", 12],
    ]);
    const grid = gridOf((key) => values.get(key));
    expect(grid?.rows[0].note).toBe(60);
    expect(grid?.rows[1].note).toBe(OFF);
    expect(grid?.rows[2].cells[4]).toBe(100);
    expect(grid?.endStep).toBe(12);
  });
});

describe("the piano", () => {
  it("names its keys, and knows the black ones", () => {
    expect([0, 60, 61, 127].map(noteName)).toEqual(["C-1", "C4", "C#4", "G9"]);
    const octave = Array.from({ length: 12 }, (_, key) => isBlack(C4 + key));
    expect(octave.map((black) => (black ? "b" : "w")).join("")).toBe("wbwbwwbwbwbw");
  });

  it("shows each pitch that plays, and no row that is OFF or has only Rests", () => {
    const grid = sample();
    grid.rows[5].note = 70;
    grid.rows[6].cells[0] = 100;
    expect([...rollOf(grid).keys()]).toEqual([C3, E3, G3]);
    expect(rollOf(grid).get(E3)?.[4]).toBe(90);
  });

  it("shows two rows with the same pitch as one", () => {
    const grid = sample();
    grid.rows[1].note = C3;
    const cells = rollOf(grid).get(C3);
    expect([cells?.[0], cells?.[4]]).toEqual([127, 90]);
  });
});

describe("a click", () => {
  it("on a pitch that plays changes only that cell", () => {
    expect(click(sample(), { pitch: E3, step: 0 })).toEqual([{ note: 2, index: 1, value: 100 }]);
    expect(click(sample(), { pitch: C3, step: 1 })).toEqual([{ note: 1, index: 2, value: REST }]);
  });

  it("on a pitch above the others takes the next free row, sent live", () => {
    const edits = click(sample(), { pitch: C4, step: 2 });
    expect(edits).toEqual([
      { note: 4, index: 0, value: C4 },
      { note: 4, index: 3, value: 100 },
    ]);
    expect(sendsAsBlocks(edits as Edit[])).toBe(false);
  });

  it("on a pitch between others moves the rows above it up, in one go", () => {
    const grid = sample();
    const edits = click(grid, { pitch: D3, step: 2 });
    const next = after(grid, edits);
    expect(notesOf(next)).toEqual([C3, D3, E3, G3]);
    expect(rollOf(next).get(D3)?.[2]).toBe(100);
    for (const pitch of [C3, E3, G3]) expect(rollOf(next).get(pitch)).toEqual(rollOf(grid).get(pitch));
    expect(sendsAsBlocks(edits as Edit[])).toBe(true);
  });

  it("that takes a pitch's last note frees its row, and the rows above close up", () => {
    const next = after(sample(), click(sample(), { pitch: E3, step: 4 }));
    expect(notesOf(next)).toEqual([C3, G3]);
    expect(rollOf(next).get(G3)?.[8]).toBe(64);
  });

  it("drops rows without notes, such as those of a blank patch or after Clear", () => {
    const next = after(blank(0), click(blank(0), { pitch: C4, step: 0 }));
    expect(notesOf(next)).toEqual([C4]);
  });

  it("refuses a 17th pitch, but not a note on one of the 16", () => {
    const grid = blank();
    grid.rows.forEach((row, index) => {
      row.note = 40 + index;
      row.cells[0] = 100;
    });
    expect(click(grid, { pitch: 80, step: 0 })).toBe("full");
    expect(click(grid, { pitch: 40, step: 3 })).toEqual([{ note: 1, index: 4, value: 100 }]);
  });

  it("undoes itself: a pitch added and taken away leaves the grid as it was", () => {
    const grid = sample();
    const added = after(grid, click(grid, { pitch: D3, step: 2 }));
    expect(after(added, click(added, { pitch: D3, step: 2 }))).toEqual(grid);
  });
});

describe("a Tie", () => {
  it("may follow only an On or a Tie of its pitch, and never be Step 1", () => {
    const grid = sample();
    expect([0, 1, 2, 3].map((step) => mayTie(grid, { pitch: C3, step }))).toEqual([false, true, true, false]);
    expect(mayTie(grid, { pitch: C4, step: 3 })).toBe(false);
  });

  it("comes with a Shift-click where it may go, and a Shift-click on it makes it Rest", () => {
    const grid = sample();
    expect(shiftClick(grid, { pitch: C3, step: 2 })).toEqual([{ note: 1, index: 3, value: TIE }]);
    expect(shiftClick(grid, { pitch: C3, step: 1 })).toEqual([{ note: 1, index: 2, value: REST }]);
    expect(shiftClick(grid, { pitch: C3, step: 5 })).toEqual([]);
  });
});

describe("a drag", () => {
  it("changes an On cell's velocity, up for louder, within 1 to 127", () => {
    expect(dragged(100, -20)).toBe(110);
    expect(dragged(100, 30)).toBe(85);
    expect(dragged(100, -500)).toBe(127);
    expect(dragged(100, 500)).toBe(1);
  });

  it("only changes On cells", () => {
    const grid = sample();
    expect(velocity(grid, { pitch: E3, step: 4 }, 64)).toEqual([{ note: 2, index: 5, value: 64 }]);
    expect(velocity(grid, { pitch: E3, step: 4 }, 90)).toEqual([]);
    expect(velocity(grid, { pitch: C3, step: 1 }, 64)).toEqual([]);
    expect(velocity(grid, { pitch: C4, step: 5 }, 64)).toEqual([]);
  });
});

describe("the queue", () => {
  const task = (value: number, gesture: number, index = 5) => ({ edits: [{ note: 2, index, value }], gesture });

  it("sends only the newest velocity of a drag", () => {
    expect(enqueue([task(0, 1, 1), task(80, 2)], task(70, 2))).toEqual([task(0, 1, 1), task(70, 2)]);
  });

  it("keeps the order of everything else, as rows may have moved in between", () => {
    const moving = { edits: [task(1, 3).edits[0], task(2, 3, 6).edits[0], task(3, 3, 7).edits[0]], gesture: 3 };
    expect(enqueue([task(80, 2), moving], task(70, 2))).toHaveLength(3);
    expect(enqueue([task(80, 1)], task(70, 2))).toHaveLength(2);
  });
});

describe("the keyboard", () => {
  it("moves with the arrows, high notes at the top, and stays on the piano", () => {
    expect(moved({ pitch: 0, step: 0 }, "ArrowUp")).toEqual({ pitch: 1, step: 0 });
    expect(moved({ pitch: 0, step: 0 }, "ArrowDown")).toEqual({ pitch: 0, step: 0 });
    expect(moved({ pitch: 127, step: 31 }, "ArrowUp")).toEqual({ pitch: 127, step: 31 });
    expect(moved({ pitch: 127, step: 31 }, "ArrowRight")).toEqual({ pitch: 127, step: 31 });
    expect(moved({ pitch: 60, step: 9 }, "ArrowLeft")).toEqual({ pitch: 60, step: 8 });
    expect(moved({ pitch: 60, step: 9 }, "Home")).toEqual({ pitch: 60, step: 0 });
    expect(moved({ pitch: 60, step: 9 }, "End")).toEqual({ pitch: 60, step: 31 });
    expect(moved({ pitch: 60, step: 9 }, "x")).toBeNull();
  });

  it("edits with Space, T, Page Up and Down, and + and −", () => {
    const grid = sample();
    const on = { pitch: E3, step: 4 };
    expect(keyEdits(grid, { pitch: E3, step: 0 }, " ")).toEqual(click(grid, { pitch: E3, step: 0 }));
    expect(keyEdits(grid, { pitch: C3, step: 2 }, "t")).toEqual([{ note: 1, index: 3, value: TIE }]);
    expect(keyEdits(grid, on, "PageUp")).toEqual([{ note: 2, index: 5, value: 100 }]);
    expect(keyEdits(grid, on, "PageDown")).toEqual([{ note: 2, index: 5, value: 80 }]);
    expect(keyEdits(grid, on, "+")).toEqual([{ note: 2, index: 5, value: 91 }]);
    expect(keyEdits(grid, on, "-")).toEqual([{ note: 2, index: 5, value: 89 }]);
    expect(keyEdits(grid, on, "ArrowUp")).toBeNull();
  });
});

describe("the tools", () => {
  it("offer the four starting patterns by name", () => {
    expect(START_PATTERNS.map((start) => start.label)).toEqual(["Up and down", "Chord stabs", "Octave bass", "Empty"]);
    expect(startTool("octaveBass")).toEqual({ kind: "start", pattern: "octaveBass" });
  });

  it("make a random pattern within its ranges", () => {
    const recipe = { density: 40, pitches: 4, scale: "minor", root: 9, octaves: 2, keep: true } as const;
    expect(randomTool(recipe)).toEqual({ kind: "random", ...recipe });
    expect(randomTool({ ...recipe, density: 5, pitches: 0, octaves: 0 })).toEqual({
      kind: "random",
      ...recipe,
      density: 10,
      pitches: 1,
      octaves: 1,
    });
    expect(randomTool({ ...recipe, density: 120, pitches: 20.4, octaves: 9 })).toEqual({
      kind: "random",
      ...recipe,
      density: 100,
      pitches: 16,
      octaves: 4,
    });
  });

  it("say how many steps can be undone", () => {
    expect(stepsText({ undo: 0, redo: 0 })).toBe("0 steps to undo");
    expect(stepsText({ undo: 1, redo: 2 })).toBe("1 step to undo");
    expect(stepsText({ undo: 50, redo: 0 })).toBe("50 steps to undo");
  });
});

describe("the cells' names", () => {
  it("say the pitch, the step and what it plays", () => {
    expect(cellName({ pitch: E3, step: 4 }, 90, 16)).toBe("E3, step 5, On, velocity 90");
    expect(cellName({ pitch: C3, step: 1 }, TIE, 16)).toBe("C3, step 2, Tie");
    expect(cellName({ pitch: G3, step: 16 }, REST, 16)).toBe("G3, step 17, Rest, after End Step");
  });
});
