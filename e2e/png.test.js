import { crc32, deflateSync } from "node:zlib";
import { describe, expect, it } from "vitest";
import { cropPng, decodePng, encodePng, stackImages } from "./png.js";

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, crc]);
}

function paeth(left, up, upLeft) {
  const p = left + up - upLeft;
  const pa = Math.abs(p - left);
  const pb = Math.abs(p - up);
  const pc = Math.abs(p - upLeft);
  if (pa <= pb && pa <= pc) return left;
  return pb <= pc ? up : upLeft;
}

/** A PNG of `rows`, each row stored with the filter of the same index in `filters`. */
function encode(width, color, rows, filters) {
  const channels = color === 6 ? 4 : 3;
  const stored = rows.map((row, y) => {
    const previous = y > 0 ? rows[y - 1] : Buffer.alloc(row.length);
    const filtered = Buffer.alloc(row.length);
    for (let i = 0; i < row.length; i++) {
      const left = i >= channels ? row[i - channels] : 0;
      const up = previous[i];
      const upLeft = i >= channels ? previous[i - channels] : 0;
      const predict = [0, left, up, (left + up) >> 1, paeth(left, up, upLeft)][filters[y]];
      filtered[i] = (row[i] - predict) & 0xff;
    }
    return Buffer.concat([Buffer.from([filters[y]]), filtered]);
  });
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(rows.length, 4);
  header[8] = 8;
  header[9] = color;
  return Buffer.concat([
    SIGNATURE,
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(Buffer.concat(stored))),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** Rows of `width` RGBA pixels whose bytes all differ, so that a wrong pixel shows. */
function pattern(width, height) {
  return Array.from({ length: height }, (_, y) =>
    Buffer.from(Array.from({ length: width * 4 }, (_, i) => (y * 53 + i * 31 + ((i * i) % 7)) & 0xff)),
  );
}

describe("decodePng", () => {
  it("undoes each of PNG's five filters", () => {
    const rows = pattern(4, 5);
    const image = decodePng(encode(4, 6, rows, [0, 1, 2, 3, 4]));
    expect(image.width).toBe(4);
    expect(image.height).toBe(5);
    expect(image.rows).toEqual(rows);
  });

  it("reads RGB without alpha too", () => {
    const rows = [Buffer.from([1, 2, 3, 4, 5, 6]), Buffer.from([7, 8, 9, 10, 11, 12])];
    expect(decodePng(encode(2, 2, rows, [1, 4])).rows).toEqual(rows);
  });
});

describe("cropPng", () => {
  const rows = pattern(6, 4);
  const png = encode(6, 6, rows, [4, 2, 1, 3]);

  it("keeps the pixels of the rectangle", () => {
    const cropped = decodePng(cropPng(png, { x: 2, y: 1, width: 3, height: 2 }));
    expect(cropped.width).toBe(3);
    expect(cropped.height).toBe(2);
    expect(cropped.rows).toEqual([rows[1].subarray(8, 20), rows[2].subarray(8, 20)]);
  });

  it("widens a rectangle to whole pixels and keeps it inside the picture", () => {
    const cropped = decodePng(cropPng(png, { x: -3.5, y: 2.5, width: 5, height: 9 }));
    expect(cropped.width).toBe(2);
    expect(cropped.height).toBe(2);
    expect(cropped.rows).toEqual([rows[2].subarray(0, 8), rows[3].subarray(0, 8)]);
  });

  it("writes chunks with the right checksums", () => {
    const cropped = cropPng(png, { x: 0, y: 0, width: 2, height: 2 });
    for (let at = 8; at < cropped.length; ) {
      const length = cropped.readUInt32BE(at);
      const body = cropped.subarray(at + 4, at + 8 + length);
      expect(cropped.readUInt32BE(at + 8 + length)).toBe(crc32(body));
      at += 12 + length;
    }
  });

  it("refuses a rectangle outside the picture", () => {
    expect(() => cropPng(png, { x: 10, y: 0, width: 2, height: 2 })).toThrow("outside the picture");
  });
});

describe("encodePng", () => {
  it("writes a picture that decodePng reads back, in RGB and in RGBA", () => {
    for (const [color, channels] of [
      [2, 3],
      [6, 4],
    ]) {
      const rows = Array.from({ length: 3 }, (_, y) =>
        Buffer.from(Array.from({ length: 4 * channels }, (_, i) => (y * 41 + i * 13 + ((i * i) % 5)) & 0xff)),
      );
      const image = { width: 4, height: 3, color, channels, rows };
      expect(decodePng(encodePng(image))).toEqual(image);
    }
  });
});

describe("stackImages", () => {
  /** The picture of `rows` as decodePng reads it, in RGBA (6) or RGB (2). */
  const image = (rows, color = 6) =>
    decodePng(encode(rows[0].length / (color === 6 ? 4 : 3), color, rows, rows.map(() => 4)));

  it("puts the pictures below each other, in order", () => {
    const rows = pattern(3, 5);
    const stacked = stackImages([image(rows.slice(0, 2)), image(rows.slice(2, 3)), image(rows.slice(3))]);
    expect(stacked.width).toBe(3);
    expect(stacked.height).toBe(5);
    expect(stacked.rows).toEqual(rows);
    expect(decodePng(encodePng(stacked)).rows).toEqual(rows);
  });

  it("refuses pictures that do not fit below each other", () => {
    const rgba = image(pattern(3, 1));
    expect(() => stackImages([rgba, image(pattern(2, 1))])).toThrow("the same width");
    expect(() => stackImages([rgba, image([Buffer.alloc(9)], 2)])).toThrow("the same colour type");
    expect(() => stackImages([])).toThrow("no pictures");
  });
});
