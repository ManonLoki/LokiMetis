import { deflateSync, inflateSync } from 'node:zlib';

const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
export const maxPngBytes = 32 * 1024 * 1024;
const maxSide = 4096;
const crcTable = Uint32Array.from({ length: 256 }, (_, index) => {
  let crc = index;
  for (let bit = 0; bit < 8; bit += 1) crc = (crc >>> 1) ^ ((crc & 1) ? 0xedb88320 : 0);
  return crc;
});

function crc32(bytes) {
  let crc = 0xffffffff;
  for (const byte of bytes) crc = (crc >>> 8) ^ crcTable[(crc ^ byte) & 0xff];
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, bytes) {
  const data = Buffer.concat([Buffer.from(type), bytes]);
  const length = Buffer.alloc(4);
  const checksum = Buffer.alloc(4);
  length.writeUInt32BE(bytes.length);
  checksum.writeUInt32BE(crc32(data));
  return Buffer.concat([length, data, checksum]);
}

export function encodePng(size, rgba, color = []) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8;
  header[9] = 6;
  const rowBytes = size * 4;
  const rows = Buffer.alloc(size * (rowBytes + 1));
  for (let y = 0; y < size; y += 1) {
    rgba.copy(rows, y * (rowBytes + 1) + 1, y * rowBytes, (y + 1) * rowBytes);
  }
  return Buffer.concat([signature, chunk('IHDR', header), ...color, chunk('IDAT', deflateSync(rows)),
    chunk('IEND', Buffer.alloc(0))]);
}

function predictor(filter, left, above, diagonal) {
  if (filter === 1) return left;
  if (filter === 2) return above;
  if (filter === 3) return (left + above) >>> 1;
  const estimate = left + above - diagonal;
  const toLeft = Math.abs(estimate - left);
  const toAbove = Math.abs(estimate - above);
  const toDiagonal = Math.abs(estimate - diagonal);
  if (toLeft <= toAbove && toLeft <= toDiagonal) return left;
  return toAbove <= toDiagonal ? above : diagonal;
}

function decodeRows(data, size, channels) {
  const rowBytes = size * channels;
  const stride = rowBytes + 1;
  const rows = inflateSync(Buffer.concat(data), { maxOutputLength: size * stride });
  if (rows.length !== size * stride) throw new Error('PNG 解压长度与像素尺寸不一致');
  const pixels = Buffer.alloc(size * rowBytes);
  for (let y = 0; y < size; y += 1) {
    const filter = rows[y * stride];
    if (filter > 4) throw new Error('PNG 行滤波值无效');
    if (filter === 0) {
      rows.copy(pixels, y * rowBytes, y * stride + 1, (y + 1) * stride);
      continue;
    }
    for (let column = 0; column < rowBytes; column += 1) {
      const index = y * rowBytes + column;
      const left = column >= channels ? pixels[index - channels] : 0;
      const above = y > 0 ? pixels[index - rowBytes] : 0;
      const diagonal = y > 0 && column >= channels ? pixels[index - rowBytes - channels] : 0;
      pixels[index] = (rows[y * stride + column + 1] + predictor(filter, left, above, diagonal)) & 0xff;
    }
  }
  return pixels;
}

function expandRgb(pixels, transparency) {
  const rgba = Buffer.alloc(pixels.length / 3 * 4);
  for (let source = 0, output = 0; source < pixels.length; source += 3, output += 4) {
    rgba[output] = pixels[source];
    rgba[output + 1] = pixels[source + 1];
    rgba[output + 2] = pixels[source + 2];
    rgba[output + 3] = transparency && pixels[source] === transparency[0] &&
      pixels[source + 1] === transparency[1] && pixels[source + 2] === transparency[2] ? 0 : 255;
  }
  return rgba;
}

export function decodeMaster(bytes) {
  if (bytes.length > maxPngBytes || !bytes.subarray(0, signature.length).equals(signature)) {
    throw new Error('母版须为不超过 32 MiB 的 PNG');
  }
  let size;
  let channels;
  let transparency;
  const data = [];
  const color = [];
  for (let offset = signature.length; offset + 12 <= bytes.length;) {
    const length = bytes.readUInt32BE(offset);
    const end = offset + 8 + length;
    if (end + 4 > bytes.length || bytes.readUInt32BE(end) !== crc32(bytes.subarray(offset + 4, end))) {
      throw new Error('PNG 数据块不完整或校验失败');
    }
    const type = bytes.toString('ascii', offset + 4, offset + 8);
    const payload = bytes.subarray(offset + 8, end);
    if (offset === signature.length) {
      if (type !== 'IHDR' || length !== 13) throw new Error('PNG 缺少有效的 IHDR');
      size = payload.readUInt32BE(0);
      if (size < 1 || size > maxSide || payload.readUInt32BE(4) !== size || payload[8] !== 8 ||
          ![2, 6].includes(payload[9]) || payload[10] || payload[11] || payload[12]) {
        throw new Error('母版须为边长不超过 4096 像素的正方形 8 位 RGB/RGBA 非交错 PNG');
      }
      channels = payload[9] === 6 ? 4 : 3;
    } else if (type === 'IDAT') {
      data.push(payload);
    } else if (type === 'IEND') {
      if (length || end + 4 !== bytes.length || !data.length) break;
      const pixels = decodeRows(data, size, channels);
      return { size, rgba: channels === 4 ? pixels : expandRgb(pixels, transparency), color };
    } else if (type === 'tRNS' && channels === 3 && length === 6 && !data.length) {
      transparency = [payload.readUInt16BE(0), payload.readUInt16BE(2), payload.readUInt16BE(4)];
    } else if (['cHRM', 'gAMA', 'iCCP', 'sRGB'].includes(type) && !data.length) {
      color.push(bytes.subarray(offset, end + 4));
    } else if (type === 'acTL' || type === 'tRNS' || (/^[A-Z]/u.test(type) && type !== 'PLTE')) {
      throw new Error('母版包含不支持的 PNG 数据块：' + type);
    }
    offset = end + 4;
  }
  throw new Error('PNG 缺少完整的图像数据或结束块');
}

/** 按覆盖面积缩放预乘 Alpha，保留透明边缘的原色。 */
export function resizeRgba(image, size) {
  if (size === image.size) return image.rgba;
  const result = Buffer.alloc(size * size * 4);
  const scale = image.size / size;
  for (let y = 0; y < size; y += 1) {
    const top = y * scale;
    const bottom = Math.min((y + 1) * scale, image.size);
    for (let x = 0; x < size; x += 1) {
      const left = x * scale;
      const right = Math.min((x + 1) * scale, image.size);
      let alpha = 0;
      let red = 0;
      let green = 0;
      let blue = 0;
      for (let sy = Math.floor(top); sy < bottom; sy += 1) {
        const vertical = Math.min(sy + 1, bottom) - Math.max(sy, top);
        for (let sx = Math.floor(left); sx < right; sx += 1) {
          const horizontal = Math.min(sx + 1, right) - Math.max(sx, left);
          const offset = (sy * image.size + sx) * 4;
          const weight = vertical * horizontal * image.rgba[offset + 3];
          alpha += weight;
          red += weight * image.rgba[offset];
          green += weight * image.rgba[offset + 1];
          blue += weight * image.rgba[offset + 2];
        }
      }
      const offset = (y * size + x) * 4;
      result[offset + 3] = Math.round(Math.min(255, alpha / (scale * scale)));
      if (result[offset + 3] === 0) continue;
      result[offset] = Math.round(red / alpha);
      result[offset + 1] = Math.round(green / alpha);
      result[offset + 2] = Math.round(blue / alpha);
    }
  }
  return result;
}
