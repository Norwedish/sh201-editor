import { describe, expect, it } from "vitest";
import { MOST_ZOOM, fitScale } from "./fit";

describe("fitScale", () => {
  it("leaves the panel at its own size when the window is not wider than it", () => {
    expect(fitScale(1200, 1430)).toBe(1);
    expect(fitScale(1430, 1430)).toBe(1);
  });

  it("enlarges the panel until it fills a wider window", () => {
    expect(fitScale(2145, 1430)).toBeCloseTo(1.5);
  });

  it("enlarges it no further than the limit", () => {
    expect(fitScale(5000, 1430)).toBe(MOST_ZOOM);
  });
});
