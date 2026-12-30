import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { packageForHarness } from '../../../tools/build/package_harness.mjs';

function outputDirectory(t) {
  const output = mkdtempSync(join(tmpdir(), 'loki harness '));
  t.after(() => rmSync(output, { recursive: true, force: true }));
  return output;
}

for (const [target, directory, product, flags] of [
  ['macos', 'macos', '诡秘神谕.app', []],
  ['windows', 'windows', '诡秘神谕.zip', []],
  ['linux', 'linux', '诡秘神谕.tar.gz', []],
  ['android', 'android', '诡秘神谕.apk', []],
  ['ios', 'ios-device', '诡秘神谕.app', ['--ios-device', '--with-watch']],
  ['ios-simulator', 'ios', '诡秘神谕.app', []],
]) {
  test('交付 ' + target + ' 的原生制品，隔离映射和归档', t => {
    const output = outputDirectory(t);
    packageForHarness(target, output, {
      withWatch: target === 'ios',
      run(python, args, { env }) {
        assert.equal(python, process.platform === 'win32' ? 'python' : 'python3');
        assert.equal(env.PYTHONUTF8, '1');
        const platform = target.startsWith('ios') ? 'ios' : target;
        assert.deepEqual(args, ['-B', 'tools/build/package_app.py', '--target', platform, '--out', output, ...flags]);
        const stage = join(output, directory);
        mkdirSync(stage);
        mkdirSync(join(stage, 'NSHCompanion.xcarchive'));
        writeFileSync(join(stage, 'source.map'), 'private');
        if (product.endsWith('.app')) mkdirSync(join(stage, product));
        else writeFileSync(join(stage, product), 'fixture');
      },
    });
    assert.deepEqual(readdirSync(output).sort(), [directory, product].sort());
  });
}

test('拒绝未知目标、缺失或非空的输出目录', t => {
  const output = outputDirectory(t);
  const options = { run: () => assert.fail('不应调用打包器') };
  assert.throws(() => packageForHarness('watch', output, options), /未知打包目标/);
  assert.throws(() => packageForHarness('ios', undefined, options), /BIFANG_BUILD_OUTPUT/);
  writeFileSync(join(output, 'old.apk'), 'existing');
  assert.throws(() => packageForHarness('android', output, options), /BIFANG_BUILD_OUTPUT/);
});

test('打包失败、产物缺失或不唯一时拒绝交付', t => {
  const output = outputDirectory(t);
  assert.throws(() => packageForHarness('linux', output, {
    run() { throw new Error('failed'); },
  }), /failed/);
  for (const count of [0, 2]) {
    const out = outputDirectory(t);
    assert.throws(() => packageForHarness('android', out, {
      run() {
        mkdirSync(join(out, 'android'));
        for (let i = 0; i < count; ++i) writeFileSync(join(out, 'android', i + '.apk'), 'fixture');
      },
    }), /一个 .apk 制品/);
    assert.deepEqual(readdirSync(out), ['android']);
  }
});
