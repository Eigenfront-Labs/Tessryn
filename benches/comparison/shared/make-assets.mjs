#!/usr/bin/env node
// Writes the four stress-test images (the same pixels as tessryn-spike's
// `stress::test_images`) as PNG files into each comparison app.
//
//   node benches/comparison/shared/make-assets.mjs

import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const M = (1n << 64n) - 1n;

/** splitmix64's finaliser, as in stress.rs. */
export function mix(x) {
  let z = (x + 0x9e3779b97f4a7c15n) & M;
  z = ((z ^ (z >> 30n)) * 0xbf58476d1ce4e5b9n) & M;
  z = ((z ^ (z >> 27n)) * 0x94d049bb133111ebn) & M;
  return z ^ (z >> 31n);
}

function image(n, f) {
  const px = new Uint8Array(n * n * 4);
  for (let i = 0; i < n * n; i++) px.set(f(i % n, Math.floor(i / n)), i * 4);
  return { n, px };
}

export function testImages() {
  return [
    image(64, (x, y) => ((Math.floor(x / 8) + Math.floor(y / 8)) % 2 === 0 ? [20, 24, 40, 255] : [232, 180, 60, 255])),
    image(128, (x, y) => [(x * 2) & 255, (y * 2) & 255, 160, 255]),
    image(96, (x, y) => {
      const dx = x - 48, dy = y - 48;
      const d = Math.fround(Math.sqrt(Math.fround(dx * dx + dy * dy)));
      if (d > 47) return [0, 0, 0, 0];
      return Math.floor(d / 6) % 2 === 0 ? [46, 125, 118, 255] : [250, 246, 240, 200];
    }),
    image(32, (x, y) => {
      const v = Number(mix((BigInt(x) << 8n) | BigInt(y)) >> 56n);
      return [v, 255 - v, v >> 1, 255];
    }),
  ];
}

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = crcTable[(c ^ b) & 255] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const out = Buffer.alloc(12 + data.length);
  out.writeUInt32BE(data.length, 0);
  out.write(type, 4, "ascii");
  data.copy(out, 8);
  out.writeUInt32BE(crc(out.subarray(4, 8 + data.length)), 8 + data.length);
  return out;
}

/** An RGBA8 PNG (not premultiplied, as PNG stores it). */
export function png({ n, px }) {
  const raw = Buffer.alloc(n * (n * 4 + 1));
  for (let y = 0; y < n; y++) Buffer.from(px.subarray(y * n * 4, (y + 1) * n * 4)).copy(raw, y * (n * 4 + 1) + 1);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(n, 0);
  ihdr.writeUInt32BE(n, 4);
  ihdr.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const targets = ["../flutter/assets", "../react-native/assets", "../expo/assets/stress"].map((d) => join(here, d));
  testImages().forEach((img, i) => {
    for (const dir of targets) {
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, `test-${i}.png`), png(img));
    }
  });
  console.log(targets.join("\n"));
}
