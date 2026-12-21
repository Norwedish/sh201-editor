import { describe, expect, it } from "vitest";
import {
  applied,
  cellName,
  click,
  dragged,
  enqueue,
  firstNote,
  gridOf,
  keyEdits,
  kindOf,
  mayTie,
  moved,
  noteChoices,
  noteName,
  OFF,
  patternKey,
  randomTool,
  REST,
  room,
  shiftClick,
  START_PATTERNS,
  startTool,
  stepsText,
  TIE,
  velocity,
  type Grid,
} from "./pattern";

/** Notes 1 to 3 in use (C3, E3, G3): Note 1 On 127 then Tie, Note 2 On 90 at step 5; End Step 16. */
function sample(): Grid {
  const rows = Array.from({ length: 16 }, () => ({ note: OFF, cells: Array<number>(32).fill(REST) }));
  [48, 52, 55].forEach((note, row) => (rows[row].note = note));
  rows[0].cells[0] = 127;
  rows[0].cells[1] = TIE;
  rows[1].cells[4] = 90;
  return { rows, endStep: 16 };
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

  it("show an Original Note as a note name or OFF", () => {
    expect(noteName(60)).toBe("C4");
    expect(noteName(0)).toBe("C-1");
    expect(noteName(61)).toBe("C#4");
    expect(noteName(OFF)).toBe("OFF");
  });

  it("offer each row OFF and the notes between its neighbours in use", () => {
    const grid = sample();
    expect(noteChoices(grid, 1)).toEqual([OFF, 49, 50, 51, 52, 53, 54]);
    expect(noteChoices(grid, 3)[1]).toBe(56);
    expect(noteChoices(grid, 3).at(-1)).toBe(127);
    // A note the synth sent out of order stays in its own list.
    const disordered = applied(grid, [{ note: 2, index: 0, value: 40 }]);
    expect(noteChoices(disordered, 1)).toContain(40);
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

describe("a click", () => {
  it("turns a Rest On at velocity 100", () => {
    expect(click(sample(), { row: 1, step: 0 })).toEqual([{ note: 2, index: 1, value: 100 }]);
  });

  it("turns an On or a Tie back to Rest", () => {
    expect(click(sample(), { row: 0, step: 0 })).toEqual([{ note: 1, index: 1, value: REST }]);
    expect(click(sample(), { row: 0, step: 1 })).toEqual([{ note: 1, index: 2, value: REST }]);
  });

  it("gives an OFF row its note first: a semitone above the row in use below it", () => {
    expect(click(sample(), { row: 5, step: 2 })).toEqual([
      { note: 6, index: 0, value: 56 },
      { note: 6, index: 3, value: 100 },
    ]);
  });

  it("gives the lowest row C4 when no row is in use", () => {
    const blank = applied(sample(), [1, 2, 3].map((note) => ({ note, index: 0, value: OFF })));
    expect(firstNote(blank, 0)).toBe(60);
  });

  it("does nothing in an OFF row without room for a note", () => {
    const tight = applied(sample(), [{ note: 3, index: 0, value: 49 }]);
    // Note 2 is OFF between C3 (48) and C#3 (49).
    const squeezed = applied(tight, [{ note: 2, index: 0, value: OFF }]);
    expect(room(squeezed, 1)).toBeNull();
    expect(click(squeezed, { row: 1, step: 7 })).toEqual([]);
  });
});

describe("a Tie", () => {
  it("may follow only an On or a Tie in its row, and never be Step 1", () => {
    const grid = sample();
    expect(mayTie(grid, { row: 0, step: 0 })).toBe(false);
    expect(mayTie(grid, { row: 0, step: 1 })).toBe(true);
    expect(mayTie(grid, { row: 0, step: 2 })).toBe(true);
    expect(mayTie(grid, { row: 0, step: 3 })).toBe(false);
  });

  it("comes with a Shift-click where it may go, and a Shift-click on it makes it Rest", () => {
    const grid = sample();
    expect(shiftClick(grid, { row: 0, step: 2 })).toEqual([{ note: 1, index: 3, value: TIE }]);
    expect(shiftClick(grid, { row: 0, step: 1 })).toEqual([{ note: 1, index: 2, value: REST }]);
    expect(shiftClick(grid, { row: 0, step: 5 })).toEqual([]);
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
    expect(velocity(grid, { row: 1, step: 4 }, 64)).toEqual([{ note: 2, index: 5, value: 64 }]);
    expect(velocity(grid, { row: 1, step: 4 }, 90)).toEqual([]);
    expect(velocity(grid, { row: 0, step: 1 }, 64)).toEqual([]);
    expect(velocity(grid, { row: 0, step: 5 }, 64)).toEqual([]);
  });

  it("sends only its newest velocity while one waits", () => {
    const first = { edit: { note: 2, index: 5, value: 80 }, gesture: 1 };
    const other = { edit: { note: 1, index: 1, value: 0 }, gesture: 1 };
    const newer = { edit: { note: 2, index: 5, value: 70 }, gesture: 1 };
    expect(enqueue(enqueue([first], other), newer)).toEqual([newer, other]);
  });
});

describe("the keyboard", () => {
  it("moves with the arrows, Note 16 at the top, and stays inside the grid", () => {
    expect(moved({ row: 0, step: 0 }, "ArrowUp")).toEqual({ row: 1, step: 0 });
    expect(moved({ row: 0, step: 0 }, "ArrowDown")).toEqual({ row: 0, step: 0 });
    expect(moved({ row: 15, step: 31 }, "ArrowRight")).toEqual({ row: 15, step: 31 });
    expect(moved({ row: 3, step: 9 }, "ArrowLeft")).toEqual({ row: 3, step: 8 });
    expect(moved({ row: 3, step: 9 }, "Home")).toEqual({ row: 3, step: 0 });
    expect(moved({ row: 3, step: 9 }, "End")).toEqual({ row: 3, step: 31 });
    expect(moved({ row: 3, step: 9 }, "x")).toBeNull();
  });

  it("edits with Space, T, Page Up and Down, and + and −", () => {
    const grid = sample();
    const on = { row: 1, step: 4 };
    expect(keyEdits(grid, { row: 1, step: 0 }, " ")).toEqual(click(grid, { row: 1, step: 0 }));
    expect(keyEdits(grid, { row: 0, step: 2 }, "t")).toEqual([{ note: 1, index: 3, value: TIE }]);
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
    expect(randomTool(40, 4)).toEqual({ kind: "random", density: 40, pitches: 4 });
    expect(randomTool(5, 0)).toEqual({ kind: "random", density: 10, pitches: 1 });
    expect(randomTool(120, 20.4)).toEqual({ kind: "random", density: 100, pitches: 16 });
  });

  it("say how many steps can be undone", () => {
    expect(stepsText({ undo: 0, redo: 0 })).toBe("0 steps to undo");
    expect(stepsText({ undo: 1, redo: 2 })).toBe("1 step to undo");
    expect(stepsText({ undo: 50, redo: 0 })).toBe("50 steps to undo");
  });
});

describe("the cells' names", () => {
  it("say the note, the step and what it plays", () => {
    const grid = sample();
    expect(cellName(grid, { row: 1, step: 4 })).toBe("Note 2, step 5, On, velocity 90");
    expect(cellName(grid, { row: 0, step: 1 })).toBe("Note 1, step 2, Tie");
    expect(cellName(grid, { row: 2, step: 0 })).toBe("Note 3, step 1, Rest");
    expect(cellName(grid, { row: 2, step: 16 })).toBe("Note 3, step 17, Rest, after End Step");
  });
});
