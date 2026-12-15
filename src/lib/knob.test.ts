import { describe, expect, it } from "vitest";
import { angle, clamp, dragValue, keyStep } from "./knob";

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

describe("angle", () => {
  it("turns from -135 to +135 degrees over the range", () => {
    expect(angle(1, 1, 127)).toBe(-135);
    expect(angle(127, 1, 127)).toBe(135);
    expect(angle(64, 1, 127)).toBe(0);
  });
});
