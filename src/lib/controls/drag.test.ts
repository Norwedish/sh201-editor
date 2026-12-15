import { describe, expect, it } from "vitest";
import { clamp, dragValue, keyStep } from "./drag";

describe("clamp", () => {
  it("rounds and keeps a value inside the range", () => {
    expect(clamp(4.6, 0, 8)).toBe(5);
    expect(clamp(-3, 1, 127)).toBe(1);
    expect(clamp(200, 0, 127)).toBe(127);
  });
});

describe("dragValue", () => {
  it("moves through 0-127 at about two pixels a step, upwards", () => {
    expect(dragValue(64, 100, 80, 0, 127)).toBe(74);
    expect(dragValue(64, 100, 120, 0, 127)).toBe(54);
  });

  it("needs more pixels per step for a small range", () => {
    expect(dragValue(0, 100, 80, 0, 8)).toBe(1);
    expect(dragValue(0, 100, 0, 0, 8)).toBe(3);
  });

  it("stops at the ends of the range", () => {
    expect(dragValue(120, 500, 0, 0, 127)).toBe(127);
    expect(dragValue(10, 0, 500, 1, 127)).toBe(1);
  });

  it("can take another distance for the whole range, as a slider's track", () => {
    // A 100-pixel track: halfway up is half the range.
    expect(dragValue(0, 100, 50, 0, 127, 100)).toBe(64);
  });

  describe("on a range finer than a pixel a step, as Master Tune's 24-2024", () => {
    const tune = (start: number, pixels: number) => dragValue(start, 500, 500 - pixels, 24, 2024, undefined, 1024);
    /** The pixels, from 150 below the start to 150 above, that give the centre. */
    const held = (start: number) =>
      Array.from({ length: 301 }, (_, index) => index - 150).filter((pixels) => tune(start, pixels) === 1024);

    it("holds at the centre for a few pixels, from above and from below", () => {
      expect(held(1300).length).toBeGreaterThanOrEqual(10);
      expect(held(800).length).toBeGreaterThanOrEqual(10);
      // Leaving the centre, and going back to it.
      expect(held(1024)).toContain(0);
      expect(tune(1024, 30)).toBeGreaterThan(1024);
      expect(tune(1024, -30)).toBeLessThan(1024);
    });

    it("stays where it is before the pointer moves, and still reaches the ends", () => {
      expect(tune(1300, 0)).toBe(1300);
      expect(tune(800, 0)).toBe(800);
      expect(tune(1024, 400)).toBe(2024);
      expect(tune(1024, -400)).toBe(24);
    });
  });

  it("does not hold at the centre of a range that has a pixel a step or more", () => {
    // Pan: raw 0-127, centre 64.
    expect(dragValue(64, 100, 98, 0, 127, undefined, 64)).toBe(65);
  });
});

describe("keyStep", () => {
  it("steps by one with the arrow keys", () => {
    expect(keyStep("ArrowUp", 10, 0, 127)).toBe(11);
    expect(keyStep("ArrowRight", 10, 0, 127)).toBe(11);
    expect(keyStep("ArrowDown", 10, 0, 127)).toBe(9);
    expect(keyStep("ArrowLeft", 10, 0, 127)).toBe(9);
  });

  it("steps by a tenth of the range with Page Up and Page Down", () => {
    expect(keyStep("PageUp", 10, 0, 127)).toBe(23);
    expect(keyStep("PageDown", 10, 0, 127)).toBe(0);
    expect(keyStep("PageUp", 0, 0, 8)).toBe(1);
  });

  it("jumps to the ends with Home and End", () => {
    expect(keyStep("Home", 50, 1, 127)).toBe(1);
    expect(keyStep("End", 50, 1, 127)).toBe(127);
  });

  it("ignores other keys", () => {
    expect(keyStep("a", 50, 0, 127)).toBeNull();
  });
});

