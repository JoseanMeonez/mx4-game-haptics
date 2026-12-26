import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const outDir = join(here, "..", "src-tauri", "icons");
mkdirSync(outDir, { recursive: true });

function crc32(buf) {
  let c = 0xffffffff;
  for (const byte of buf) {
    c ^= byte;
    for (let k = 0; k < 8; k += 1) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const typeBuf = Buffer.from(type, "ascii");
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crc]);
}

function renderIconRgba(size) {
  const pixels = Buffer.alloc(size * size * 4);
  const center = (size - 1) / 2;
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const dx = (x - center) / (size / 2);
      const dy = (y - center) / (size / 2);
      const dist = Math.hypot(dx, dy);
      const idx = (y * size + x) * 4;
      const inOuterRing = Math.abs(dist - 0.72) < 0.08;
      const inInnerRing = Math.abs(dist - 0.44) < 0.08;
      const inCore = dist < 0.18;
      const isRoundedBox = Math.max(Math.abs(dx), Math.abs(dy)) < 0.94;
      if (!isRoundedBox) {
        continue;
      }
      if (inCore || inOuterRing || inInnerRing) {
        pixels[idx] = 0xff;
        pixels[idx + 1] = inCore ? 0xb4 : 0x8a;
        pixels[idx + 2] = inCore ? 0x5c : 0x2a;
        pixels[idx + 3] = 0xff;
      } else {
        pixels[idx] = 0x11;
        pixels[idx + 1] = 0x14;
        pixels[idx + 2] = 0x19;
        pixels[idx + 3] = 0xff;
      }
    }
  }
  return pixels;
}

function encodePng(size) {
  const rgba = renderIconRgba(size);
  const stride = size * 4;
  const raw = Buffer.alloc((stride + 1) * size);
  for (let y = 0; y < size; y += 1) {
    const srcStart = y * stride;
    const dstStart = y * (stride + 1);
    raw[dstStart] = 0;
    rgba.copy(raw, dstStart + 1, srcStart, srcStart + stride);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const sig = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  return Buffer.concat([
    sig,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", deflateSync(raw, { level: 9 })),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function encodeIco(png32) {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(1, 4);
  const entry = Buffer.alloc(16);
  entry[0] = 32;
  entry[1] = 32;
  entry.writeUInt16LE(1, 4);
  entry.writeUInt16LE(32, 6);
  entry.writeUInt32LE(png32.length, 8);
  entry.writeUInt32LE(header.length + entry.length, 12);
  return Buffer.concat([header, entry, png32]);
}

const png32 = encodePng(32);
const png128 = encodePng(128);
writeFileSync(join(outDir, "32x32.png"), png32);
writeFileSync(join(outDir, "128x128.png"), png128);
writeFileSync(join(outDir, "icon.ico"), encodeIco(png32));
console.log("Generated 32x32.png, 128x128.png, icon.ico");
