#!/usr/bin/env node
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { generateIconSet } from './icons.mjs';
import { maxPngBytes } from './png.mjs';

const help = '用法：node generate-icons.mjs --source <已选PNG> --out <新目录>\n';
const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

function run(args) {
  const { values } = parseArgs({ args, options: {
    source: { type: 'string' }, out: { type: 'string' }, help: { type: 'boolean' },
  } });
  if (values.help) return help;
  if (!values.source || !values.out) throw new Error(help.trimEnd());
  const source = fs.lstatSync(values.source);
  if (!source.isFile() || source.size > maxPngBytes) throw new Error('母版须为不超过 32 MiB 的普通 PNG 文件');
  const output = path.resolve(values.out);
  if (fs.existsSync(output)) throw new Error('输出目录已存在：' + output);
  const bytes = fs.readFileSync(values.source);
  const files = generateIconSet(bytes);
  fs.mkdirSync(output);
  try {
    for (const [name, image] of files) fs.writeFileSync(path.join(output, name), image, { flag: 'wx' });
  } catch (error) {
    fs.rmSync(output, { recursive: true, force: true });
    throw error;
  }
  return JSON.stringify({
    sourceSha256: sha256(bytes),
    artifacts: [...files].map(([name, image]) => ({ path: path.join(output, name), sha256: sha256(image) })),
  }, null, 2) + '\n';
}

try {
  process.stdout.write(run(process.argv.slice(2)));
} catch (error) {
  process.stderr.write('生成图标失败：' + error.message + '\n');
  process.exitCode = 1;
}
