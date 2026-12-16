import { describe, expect, it } from "vitest";
import { backupName } from "./backup";

describe("backupName", () => {
  it("names a backup by the local date and time, so that the newest sorts first", () => {
    expect(backupName(new Date(2026, 11, 6, 9, 5, 3))).toBe("SH-201 backup 2026-12-06 09-05-03");
    expect(backupName(new Date(2026, 11, 16, 21, 50, 59))).toBe("SH-201 backup 2026-12-16 21-50-59");
  });
});
