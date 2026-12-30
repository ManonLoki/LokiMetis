#!/usr/bin/env node
import path from 'node:path';
import fs from 'node:fs';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

/** 所有路径组件必须是普通目录或文件，拒绝符号链接穿透。 */
export function assertRealPath(value, allowMissing = false) {
  const absolute = path.resolve(value);
  const parsed = path.parse(absolute);
  let current = parsed.root;
  for (const segment of absolute.slice(parsed.root.length).split(path.sep).filter(Boolean)) {
    current = path.join(current, segment);
    let metadata;
    try { metadata = fs.lstatSync(current); } catch (error) {
      if (allowMissing && error.code === 'ENOENT') return;
      throw error;
    }
    if (metadata.isSymbolicLink()) throw new Error(`symbolic links are not allowed: ${current}`);
    if (current !== absolute && !metadata.isDirectory()) throw new Error(`ancestor must be a directory: ${current}`);
  }
}

const checks = [
  ['check_project_line_limits.mjs', '--root'],
  ['check_rust_chinese_comments.mjs', '--root'],
  ['check_core_first.mjs', '--workspace-root'],
];

/** 串行汇总三个保留的 Node 工程门禁，返回首个非零状态。 */
export function validateProject(rootValue, run = spawnSync) {
  const root = path.resolve(rootValue);
  assertRealPath(root);
  if (!fs.lstatSync(root).isDirectory()) throw new Error('validation root must be a directory');
  const commands = checks.map(([name, option]) => [
    name === 'check_project_line_limits.mjs' ? path.join(root, 'scripts', name)
      : path.resolve(import.meta.dirname, '../../tools/desktop/checks', name), option,
  ]);
  for (const [command] of commands) {
    assertRealPath(command);
    if (!fs.lstatSync(command).isFile()) throw new Error('validation helper must be a regular file');
  }
  let status = 0;
  for (const [command, option] of commands) {
    const result = run(process.execPath, [command, option, root], { cwd: root, stdio: 'inherit', shell: false });
    if (result.error) throw result.error;
    if (result.status !== 0 && status === 0) status = result.status ?? 1;
  }
  return status;
}

/** 产品入口只接受显式项目根，其他参数继续失败关闭。 */
export function main(args = process.argv.slice(2)) {
  const { values } = parseArgs({ args, options: { root: { type: 'string', default: process.cwd() } } });
  return validateProject(values.root);
}

if (path.resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  try { process.exitCode = main(); }
  catch (error) { process.stderr.write(`Project validation: ${error.message}\n`); process.exitCode = 1; }
}
