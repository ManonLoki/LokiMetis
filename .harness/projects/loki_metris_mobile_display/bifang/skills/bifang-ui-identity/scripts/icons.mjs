import { createHash } from 'node:crypto';
import { lstatSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { decodeMaster, encodePng, maxPngBytes, resizeRgba } from './png.mjs';

export const logoCandidateIds = Object.freeze(['candidate-1', 'candidate-2', 'candidate-3']);
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

function icns(png) {
  const header = Buffer.alloc(16);
  header.write('icns');
  header.writeUInt32BE(header.length + png.length, 4);
  header.write('ic08', 8);
  header.writeUInt32BE(8 + png.length, 12);
  return Buffer.concat([header, png]);
}

function ico(png) {
  const header = Buffer.alloc(22);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(1, 4);
  header.writeUInt16LE(1, 10);
  header.writeUInt16LE(32, 12);
  header.writeUInt32LE(png.length, 14);
  header.writeUInt32LE(header.length, 18);
  return Buffer.concat([header, png]);
}

export function generateIconSet(source) {
  return iconSet(source, decodeMaster(source));
}

function iconSet(source, image, smallest = visiblePreview(image)) {
  const png = size => encodePng(size, resizeRgba(image, size), image.color);
  const native = png(256);
  return new Map([
    ['logo-master.png', source],
    ['logo.png', png(512)],
    ['favicon.png', png(64)],
    ['icon.png', png(1024)],
    ['32x32.png', encodePng(32, smallest, image.color)],
    ['icon.icns', icns(native)],
    ['icon.ico', ico(native)],
  ]);
}

function visiblePreview(image) {
  const pixels = Buffer.from(resizeRgba(image, 32));
  if (!pixels.some((value, index) => index % 4 === 3 && value !== 0)) {
    throw new Error('母版缩小到 32 像素后没有可见像素');
  }
  for (let offset = 0; offset < pixels.length; offset += 4) {
    if (!pixels[offset + 3]) pixels.fill(0, offset, offset + 3);
  }
  return pixels;
}

export function prepareLogoSelection(request, logoCandidates, logoMaster) {
  const base = path.dirname(path.resolve(request));
  const master = path.resolve(base, logoMaster);
  const entries = logoCandidateIds.map(id => [id, path.resolve(base, logoCandidates[id])]);
  const selection = entries.find(([, file]) => file === master);
  if (!selection) throw new Error('logoMaster 须为用户选中的三个 Logo 候选之一');

  const appearances = new Set();
  const candidates = {};
  let icons;
  for (const [id, file] of entries) {
    try {
      const entry = lstatSync(file, { throwIfNoEntry: false });
      if (!entry?.isFile() || entry.size > maxPngBytes) throw new Error('须为不超过 32 MiB 的普通 PNG 文件');
      const bytes = readFileSync(file);
      const image = decodeMaster(bytes);
      const preview = visiblePreview(image);
      const appearance = sha256(preview);
      if (appearances.has(appearance)) throw new Error('三个候选需要有不同的可见图案');
      appearances.add(appearance);
      candidates[id] = sha256(bytes);
      if (id === selection[0]) icons = iconSet(bytes, image, preview);
    } catch (error) {
      throw new Error('Logo 候选 ' + id + ' 无效：' + error.message, { cause: error });
    }
  }
  return { icons, receipt: { master: '.harness/identity/logo-master.png', sha256: candidates[selection[0]],
    selectedCandidate: selection[0], candidates } };
}
