// Generates the Mudu app icon source PNG (1024x1024, RGBA).
// Dark teal rounded square, sage open book, cream crescent moon — the 暮读
// (dusk reading) brand. Drawn at 4x supersampling for clean edges.
import { deflateSync } from "node:zlib";
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

const SIZE = 1024;
const SS = 4;
const BG = [30, 43, 41]; // #1e2b29
const BOOK = [185, 211, 183]; // #b9d3b7
const MOON = [249, 250, 247]; // #f9faf7

const scale = (points) => points.map(([x, y]) => [x * SS, y * SS]);
const leftPage = scale([
  [150, 430], [495, 405], [495, 690], [150, 715],
]);
const rightPage = scale([
  [874, 430], [529, 405], [529, 690], [874, 715],
]);
const moon = { cx: 640 * SS, cy: 242 * SS, r: 78 * SS };
const moonCut = { cx: 676 * SS, cy: 242 * SS, r: 78 * SS };

function inRoundedRect(x, y) {
  const x0 = 64 * SS, y0 = 64 * SS, x1 = 960 * SS, y1 = 960 * SS, r = 200 * SS;
  if (x < x0 || x > x1 || y < y0 || y > y1) return false;
  const cx = Math.min(Math.max(x, x0 + r), x1 - r);
  const cy = Math.min(Math.max(y, y0 + r), y1 - r);
  const dx = x - cx, dy = y - cy;
  return dx * dx + dy * dy <= r * r;
}

function inPolygon(px, py, poly) {
  let sign = 0;
  for (let i = 0; i < poly.length; i++) {
    const [ax, ay] = poly[i];
    const [bx, by] = poly[(i + 1) % poly.length];
    const cross = (bx - ax) * (py - ay) - (by - ay) * (px - ax);
    if (cross !== 0) {
      const side = cross > 0 ? 1 : -1;
      if (sign === 0) sign = side;
      else if (side !== sign) return false;
    }
  }
  return true;
}

function inCircle(px, py, circle) {
  const dx = px - circle.cx, dy = py - circle.cy;
  return dx * dx + dy * dy <= circle.r * circle.r;
}

function sampleColor(x, y) {
  if (!inRoundedRect(x, y)) return null;
  if (inPolygon(x, y, leftPage) || inPolygon(x, y, rightPage)) return BOOK;
  // The cutter removes the moon's right side, leaving a crescent.
  if (inCircle(x, y, moonCut)) return BG;
  if (inCircle(x, y, moon)) return MOON;
  return BG;
}

const pixels = Buffer.alloc(SIZE * SIZE * 4);
for (let py = 0; py < SIZE; py++) {
  for (let px = 0; px < SIZE; px++) {
    let r = 0, g = 0, b = 0, covered = 0;
    for (let sy = 0; sy < SS; sy++) {
      for (let sx = 0; sx < SS; sx++) {
        const color = sampleColor(px * SS + sx, py * SS + sy);
        if (color) {
          r += color[0]; g += color[1]; b += color[2];
          covered++;
        }
      }
    }
    const offset = (py * SIZE + px) * 4;
    pixels[offset] = covered ? Math.round(r / covered) : 0;
    pixels[offset + 1] = covered ? Math.round(g / covered) : 0;
    pixels[offset + 2] = covered ? Math.round(b / covered) : 0;
    pixels[offset + 3] = Math.round((covered / (SS * SS)) * 255);
  }
}

const CRC_TABLE = new Int32Array(256);
for (let n = 0; n < 256; n++) {
  let value = n;
  for (let bit = 0; bit < 8; bit++) {
    value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  }
  CRC_TABLE[n] = value;
}

function crc32(buffer) {
  let crc = -1;
  for (const byte of buffer) {
    crc = CRC_TABLE[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ -1) >>> 0;
}

function chunk(type, data) {
  const header = Buffer.alloc(4);
  header.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const checksum = Buffer.alloc(4);
  checksum.writeUInt32BE(crc32(body));
  return Buffer.concat([header, body, checksum]);
}

const stride = SIZE * 4 + 1;
const raw = Buffer.alloc(SIZE * stride);
for (let y = 0; y < SIZE; y++) {
  raw[y * stride] = 0; // filter: none
  pixels.copy(raw, y * stride + 1, y * SIZE * 4, (y + 1) * SIZE * 4);
}

const png = Buffer.concat([
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
  chunk("IHDR", (() => {
    const header = Buffer.alloc(13);
    header.writeUInt32BE(SIZE, 0);
    header.writeUInt32BE(SIZE, 4);
    header[8] = 8; // bit depth
    header[9] = 6; // color type RGBA
    header[10] = 0; header[11] = 0; header[12] = 0;
    return header;
  })()),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);

const here = dirname(fileURLToPath(import.meta.url));
const target = join(here, "icon-source.png");
writeFileSync(target, png);
console.log(`written ${target} (${png.length} bytes)`);
