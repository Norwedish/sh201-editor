import { describe, expect, it } from "vitest";
import { ZOOM_LEVELS, parseZoom, stepZoom, zoomCommand } from "./zoom";

describe("ZOOM_LEVELS", () => {
  it("run from 50 % to 300 % in a browser's steps", () => {
    expect(ZOOM_LEVELS).toEqual([0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3]);
  });
});

describe("stepZoom", () => {
  it("goes to the next or the previous level", () => {
    expect(stepZoom(1, 1)).toBe(1.1);
    expect(stepZoom(1.25, -1)).toBe(1.1);
  });

  it("goes from a zoom between levels, as Auto makes it, to the nearest level that way", () => {
    expect(stepZoom(1.989, 1)).toBe(2);
    expect(stepZoom(1.989, -1)).toBe(1.75);
  });

  it("stays at the ends", () => {
    expect(stepZoom(3, 1)).toBe(3);
    expect(stepZoom(0.5, -1)).toBe(0.5);
  });
});

describe("zoomCommand", () => {
  const key = (key: string, more: Partial<KeyboardEvent> = {}) => ({ key, code: "", ctrlKey: true, metaKey: false, ...more });

  it("knows Ctrl +, Ctrl - and Ctrl 0", () => {
    expect(zoomCommand(key("+"))).toBe("larger");
    expect(zoomCommand(key("="))).toBe("larger");
    expect(zoomCommand(key("-"))).toBe("smaller");
    expect(zoomCommand(key("0"))).toBe("auto");
  });

  it("knows the number pad's keys", () => {
    expect(zoomCommand(key("+", { code: "NumpadAdd" }))).toBe("larger");
    expect(zoomCommand(key("-", { code: "NumpadSubtract" }))).toBe("smaller");
  });

  it("ignores the keys without Ctrl, and other keys", () => {
    expect(zoomCommand(key("+", { ctrlKey: false }))).toBeNull();
    expect(zoomCommand(key("a"))).toBeNull();
  });
});

describe("parseZoom", () => {
  it("reads a stored level or Auto", () => {
    expect(parseZoom("1.25")).toBe(1.25);
    expect(parseZoom("auto")).toBe("auto");
  });

  it("falls back to Auto for nothing stored, or for anything that is not a level", () => {
    expect(parseZoom(null)).toBe("auto");
    expect(parseZoom("1.3")).toBe("auto");
    expect(parseZoom("big")).toBe("auto");
  });
});
