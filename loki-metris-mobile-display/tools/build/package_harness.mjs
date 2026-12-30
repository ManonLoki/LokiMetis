// Harness 收集顶层制品，原生包装器仍负责平台检查、移动端组装及签名。
import { execFileSync } from 'node:child_process';
import { lstatSync, readdirSync, renameSync } from 'node:fs';
import { isAbsolute, join, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../..');
const extensions = {
  macos: '.app', windows: '.zip', linux: '.tar.gz',
  android: '.apk', ios: '.app', 'ios-simulator': '.app',
};

export function packageForHarness(target, output, { withWatch = false, run = execFileSync } = {}) {
  if (!Object.hasOwn(extensions, target)) throw new Error('未知打包目标 ' + target);
  if (!output || !isAbsolute(output) || !lstatSync(output, { throwIfNoEntry: false })?.isDirectory()
      || readdirSync(output).length) {
    throw new Error('BIFANG_BUILD_OUTPUT 必须指向 Harness 创建的空目录');
  }

  const platform = target === 'ios-simulator' ? 'ios' : target;
  const args = ['-B', 'tools/build/package_app.py', '--target', platform, '--out', output];
  if (target === 'ios') args.push('--ios-device');
  if (platform === 'ios' && withWatch) args.push('--with-watch');
  run(process.platform === 'win32' ? 'python' : 'python3', args, {
    cwd: root, stdio: 'inherit', env: { ...process.env, PYTHONUTF8: '1' },
  });

  const stage = join(output, target === 'ios' ? 'ios-device' : platform);
  if (!lstatSync(stage).isDirectory()) throw new Error('打包结果目录无效 ' + stage);
  const extension = extensions[target];
  const files = readdirSync(stage, { withFileTypes: true }).filter(entry =>
    entry.name.endsWith(extension) && (extension === '.app' ? entry.isDirectory() : entry.isFile()));
  if (files.length !== 1) throw new Error('需要且仅允许一个 ' + extension + ' 制品');
  const name = files[0].name;
  const destination = join(output, name);
  if (lstatSync(destination, { throwIfNoEntry: false })) throw new Error('拒绝覆盖已有制品 ' + name);
  renameSync(join(stage, name), destination);
}

if (import.meta.main) {
  packageForHarness(process.argv[2], process.env.BIFANG_BUILD_OUTPUT, {
    withWatch: process.env.LOKI_WITH_WATCH === '1',
  });
}
