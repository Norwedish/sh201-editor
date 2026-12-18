// Reads, cuts, stacks and writes PNGs, for the pictures of the guides and
// the README (Task 27), with Node's own zlib.
// - WebKitGTK's pictures of single elements come out black for some
//   elements, such as the top bar, while a picture of the whole window is
//   right; so the script cuts an element out of the window's picture.
// - WebKit pictures only what the window shows, so the picture of the whole
//   editor is stacked from strips of the window.
// It reads what WebKit's screenshots are: 8-bit RGB or RGBA, not
// interlaced. It writes every row without a filter: for the editor's
// picture, that made a smaller file than any of PNG's filters.

import { crc32, deflateSync, inflateSync } from "node:zlib";

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const NO_FILTER = Buffer.from([0]);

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

/** The picture in `png`: its size, colour type, and rows of pixels without their filters. */
export function decodePng(png) {
  if (!png.subarray(0, 8).equals(SIGNATURE)) throw new Error("not a PNG");
  let header;
  const data = [];
  for (let at = 8; at < png.length; ) {
    const length = png.readUInt32BE(at);
    const type = png.toString("ascii", at + 4, at + 8);
    const body = png.subarray(at + 8, at + 8 + length);
    if (type === "IHDR") {
      header = {
        width: body.readUInt32BE(0),
        height: body.readUInt32BE(4),
        depth: body[8],
        color: body[9],
        interlace: body[12],
      };
    } else if (type === "IDAT") {
      data.push(body);
    }
    at += 12 + length;
  }
  const { width, height, depth, color, interlace } = header;
  if (depth !== 8 || interlace !== 0 || (color !== 2 && color !== 6)) {
    throw new Error(`a PNG this cannot read: depth ${depth}, color type ${color}, interlace ${interlace}`);
  }
  const channels = color === 6 ? 4 : 3;
  const stride = width * channels;
  const raw = inflateSync(Buffer.concat(data));
  const rows = [];
  let previous = Buffer.alloc(stride);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const row = Buffer.from(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    for (let i = 0; i < stride; i++) {
      const left = i >= channels ? row[i - channels] : 0;
      const up = previous[i];
      const upLeft = i >= channels ? previous[i - channels] : 0;
      const add = [0, left, up, (left + up) >> 1, paeth(left, up, upLeft)][filter];
      if (add === undefined) throw new Error(`unknown PNG filter ${filter}`);
      row[i] = (row[i] + add) & 0xff;
    }
    rows.push(row);
    previous = row;
  }
  return { width, height, color, channels, rows };
}

/** A PNG of the picture, 8-bit, with its rows unfiltered. */
export function encodePng({ width, color, rows }) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(width, 0);
  header.writeUInt32BE(rows.length, 4);
  header[8] = 8;
  header[9] = color;
  const data = Buffer.concat(rows.flatMap((row) => [NO_FILTER, row]));
  return Buffer.concat([
    SIGNATURE,
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(data, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

/** The part of the picture in the rectangle, in whole pixels and inside the picture. */
export function cropImage(image, { x, y, width, height }) {
  const left = Math.max(0, Math.floor(x));
  const top = Math.max(0, Math.floor(y));
  const right = Math.min(image.width, Math.ceil(x + width));
  const bottom = Math.min(image.height, Math.ceil(y + height));
  if (right <= left || bottom <= top) throw new Error("the rectangle is outside the picture");
  const rows = image.rows.slice(top, bottom).map((row) => row.subarray(left * image.channels, right * image.channels));
  return { width: right - left, height: bottom - top, color: image.color, channels: image.channels, rows };
}

/** The pictures below each other, the first at the top. */
export function stackImages(images) {
  if (images.length === 0) throw new Error("no pictures to stack");
  const [first] = images;
  for (const image of images) {
    if (image.width !== first.width) throw new Error("stacked pictures need the same width");
    if (image.color !== first.color) throw new Error("stacked pictures need the same colour type");
  }
  const rows = images.flatMap((image) => image.rows);
  return { width: first.width, height: rows.length, color: first.color, channels: first.channels, rows };
}

/** The part of `png` in the rectangle, as a PNG. */
export function cropPng(png, rectangle) {
  return encodePng(cropImage(decodePng(png), rectangle));
}
