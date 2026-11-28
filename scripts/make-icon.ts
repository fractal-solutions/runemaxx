/**
 * Renders app/assets/maxx-icon.png and maxx-icon.ico without native image deps.
 * A small 5x7 monospace alphabet keeps the wordmark exact at taskbar sizes.
 * Run with `bun run icon`.
 */
import { mkdirSync, writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';
import { fileURLToPath } from 'node:url';

const SIZE = 256;
const BG = [0x0b, 0x0d, 0x10];
const BORDER = [0x2a, 0x35, 0x44];
const BLUE = [0x8e, 0xc5, 0xff];
const WHITE = [0xff, 0xff, 0xff];
type RGB = readonly [number, number, number];

const GLYPHS: Record<string, string[]> = {
  M: ['10001', '11011', '10101', '10101', '10001', '10001', '10001'],
  a: ['00000', '01110', '00001', '01111', '10001', '10011', '01101'],
  x: ['00000', '00000', '10001', '01010', '00100', '01010', '10001'],
};

const pixels = new Uint8Array(SIZE * SIZE * 4);

function put(x: number, y: number, color: RGB, alpha = 255): void {
  if (x < 0 || y < 0 || x >= SIZE || y >= SIZE) return;
  const i = (y * SIZE + x) * 4;
  pixels[i] = color[0];
  pixels[i + 1] = color[1];
  pixels[i + 2] = color[2];
  pixels[i + 3] = alpha;
}

function fill(x: number, y: number, w: number, h: number, color: RGB): void {
  for (let row = Math.round(y); row < Math.round(y + h); row += 1) {
    for (let col = Math.round(x); col < Math.round(x + w); col += 1) put(col, row, color);
  }
}

function inRounded(x: number, y: number, inset: number, radius: number): boolean {
  const left = inset;
  const top = inset;
  const right = SIZE - 1 - inset;
  const bottom = SIZE - 1 - inset;
  if (x < left || y < top || x > right || y > bottom) return false;
  const cx = Math.min(Math.max(x, left + radius), right - radius);
  const cy = Math.min(Math.max(y, top + radius), bottom - radius);
  const dx = x - cx;
  const dy = y - cy;
  return dx * dx + dy * dy <= radius * radius;
}

function text(word: string, left: number, top: number, scale: number, color: RGB): number {
  let x = left;
  for (const char of word) {
    const glyph = GLYPHS[char];
    if (!glyph) throw new Error(`No glyph for ${char}`);
    for (let row = 0; row < 7; row += 1) {
      for (let col = 0; col < 5; col += 1) {
        if (glyph[row][col] === '1') fill(x + col * scale, top + row * scale, scale, scale, color);
      }
    }
    x += 6 * scale;
  }
  return x - scale;
}

// Dark rounded tile with a hairline edge — flat, no gradients or glow.
for (let y = 0; y < SIZE; y += 1) {
  for (let x = 0; x < SIZE; x += 1) {
    if (inRounded(x, y, 0, 52)) put(x, y, inRounded(x, y, 3, 49) ? BG : BORDER);
  }
}

text('M', 95, 38, 13, BLUE); // 65x91 monogram
const wordWidth = 4 * 6 * 7 - 7;
text('Maxx', Math.round((SIZE - wordWidth) / 2), 150, 7, WHITE);
fill(58, 214, 140, 5, BLUE);

const CRC_TABLE = new Uint32Array(256);
for (let n = 0; n < 256; n += 1) {
  let c = n;
  for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  CRC_TABLE[n] = c >>> 0;
}
function crc32(bytes: Uint8Array): number {
  let c = 0xffffffff;
  for (const byte of bytes) c = CRC_TABLE[(c ^ byte) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type: string, data: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + data.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length);
  for (let i = 0; i < 4; i += 1) out[4 + i] = type.charCodeAt(i);
  out.set(data, 8);
  view.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
  return out;
}
function concat(parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

const header = new Uint8Array(13);
const headerView = new DataView(header.buffer);
headerView.setUint32(0, SIZE);
headerView.setUint32(4, SIZE);
header[8] = 8; // bit depth
header[9] = 6; // RGBA
// compression, filter, interlace stay 0.

const raw = new Uint8Array(SIZE * (1 + SIZE * 4));
for (let y = 0; y < SIZE; y += 1) {
  const row = y * (1 + SIZE * 4);
  raw[row] = 0; // filter: none
  raw.set(pixels.subarray(y * SIZE * 4, (y + 1) * SIZE * 4), row + 1);
}

const png = concat([
  new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk('IHDR', header),
  chunk('IDAT', deflateSync(raw)),
  chunk('IEND', new Uint8Array()),
]);

const assets = fileURLToPath(new URL('../app/assets/', import.meta.url));
mkdirSync(assets, { recursive: true });

const pngPath = fileURLToPath(new URL('../app/assets/maxx-icon.png', import.meta.url));
writeFileSync(pngPath, png);

// ICO directory entry 0 points at the same PNG payload (supported since Vista).
// This gives the compiled Windows agent an Explorer/taskbar icon without a converter.
const ico = new Uint8Array(6 + 16 + png.length);
const icoView = new DataView(ico.buffer);
icoView.setUint16(0, 0, true); // reserved
icoView.setUint16(2, 1, true); // icon type
icoView.setUint16(4, 1, true); // one image
ico[6] = 0; // 256 px
ico[7] = 0;
ico[8] = 0; // 256 colors
ico[9] = 0; // reserved
icoView.setUint16(10, 1, true); // planes
icoView.setUint16(12, 32, true); // bits per pixel
icoView.setUint32(14, png.length, true);
icoView.setUint32(18, 22, true); // image offset
ico.set(png, 22);

const icoPath = fileURLToPath(new URL('../app/assets/maxx-icon.ico', import.meta.url));
writeFileSync(icoPath, ico);
console.log(`[icon] wrote ${pngPath} (${SIZE}x${SIZE}, ${png.length} bytes)`);
console.log(`[icon] wrote ${icoPath} (${ico.length} bytes)`);
