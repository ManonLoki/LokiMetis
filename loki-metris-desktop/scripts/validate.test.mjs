/** 产品验证入口必须接入精确登记，同时保留公共门禁与首次失败退出状态。 */
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { main, validateProject } from './validate.mjs';
import { validateMetadata } from '../../tools/desktop/checks/check_core_first.mjs';

/** 隔离工程只放所需脚本，不运行真实工具或访问用户配置。 */
function fixture() {
  const root = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), 'lokimetris-validation-'));
  fs.mkdirSync(path.join(root, 'scripts'));
  fs.writeFileSync(path.join(root, 'scripts/check_project_line_limits.mjs'), '// fixture\n');
  return root;
}

/** 仅重定向行数入口；其余门禁即使前项失败仍以原参数执行。 */
test('project_validation_preserves_all_checks_and_first_failure', () => {
  const root = fixture();
  try {
    const calls = [];
    const status = validateProject(root, (command, args, options) => {
      calls.push({ command, args, options });
      return { status: calls.length === 1 ? 7 : 2 };
    });
    assert.equal(status, 7);
    assert.deepEqual(calls.map(call => [call.args[0], ...call.args.slice(1)]), [
      [path.join(root, 'scripts/check_project_line_limits.mjs'), '--root', root],
      [path.resolve(import.meta.dirname, '../../tools/desktop/checks/check_rust_chinese_comments.mjs'), '--root', root],
      [path.resolve(import.meta.dirname, '../../tools/desktop/checks/check_core_first.mjs'), '--workspace-root', root],
    ]);
    for (const call of calls) {
      assert.equal(call.command, process.execPath);
      assert.equal(call.options.shell, false);
      assert.equal(call.options.cwd, root);
    }
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});

/** 非法参数不能成为任意检查器路径或 Shell 输入。 */
test('project_validation_rejects_unrecognized_cli_arguments', () => {
  assert.throws(() => main(['--check', 'arbitrary.mjs']), /Unknown option/);
  assert.throws(() => main(['arbitrary.mjs']), /positional/);
});

/** 产品包装器缺失或不是普通文件时，所有门禁都必须在执行前停止。 */
for (const kind of ['missing', 'directory']) {
  test(`project_validation_rejects_${kind}_wrapper_before_any_execution`, () => {
    const root = fixture();
    let calls = 0;
    try {
      const wrapper = path.join(root, 'scripts/check_project_line_limits.mjs');
      fs.unlinkSync(wrapper);
      if (kind === 'directory') fs.mkdirSync(wrapper);
      assert.throws(() => validateProject(root, () => { calls += 1; return { status: 0 }; }), /ENOENT|regular file/);
      assert.equal(calls, 0);
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  });
}

/** 末端脚本和父目录都不能通过链接把执行路径引向未经复核的内容。 */
for (const kind of ['file', 'parent']) {
  test(`project_validation_rejects_${kind}_symlink_before_any_execution`, context => {
    const root = fixture();
    let calls = 0;
    try {
      const original = path.join(root, kind === 'file' ? 'scripts/check_project_line_limits.mjs' : 'scripts');
      const moved = path.join(root, 'moved');
      fs.renameSync(original, moved);
      try { fs.symlinkSync(moved, original, kind === 'file' ? 'file' : 'dir'); }
      catch (error) {
        if (['EPERM', 'ENOSYS'].includes(error.code)) { context.skip('host disallows symbolic links'); return; }
        throw error;
      }
      assert.throws(() => validateProject(root, () => { calls += 1; return { status: 0 }; }), /symbolic links/);
      assert.equal(calls, 0);
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  });
}

/** 所有工作区库都遵守 NSH 单向依赖，即使服务并不从 core 可达。 */
test('only the NSH desktop member owns a UI runtime and it must depend on core', () => {
  const member = (name, dependencies = []) => ({
    name, id: name, manifest_path: path.resolve(name, 'Cargo.toml'), version: '1.2.0',
    targets: [{ kind: ['lib'] }], dependencies,
  });
  const packages = [
    member('app_core'),
    member('app_nsh', [{ name: 'app_core', path: path.resolve('app_core') }, { name: 'nsh-core' }]),
    member('app_service'),
  ];
  const metadata = {
    packages,
    workspace_members: packages.map(pkg => pkg.id),
    metadata: { 'bifang-harness': {
      'project-id': 'app', interfaces: ['nsh'], 'nsh-targets': ['desktop'], 'target-platforms': ['macos'],
    } },
  };
  assert.deepEqual(validateMetadata(metadata), []);
  for (const [mutate, reason] of [
    [m => m.packages[0].dependencies.push({ name: 'nsh-base' }), /app_core.*nsh-base/],
    [m => m.packages[2].dependencies.push({ name: 'app_nsh' }), /app_service.*app_nsh/],
    [m => m.packages[2].dependencies.push({ name: 'nsh-core' }), /app_service.*nsh-core/],
    [m => m.packages[1].dependencies.push({ name: 'winit' }), /app_nsh.*winit/],
    [m => m.packages[1].dependencies[0].optional = true, /直接依赖.*app_core/],
    [m => m.packages[1].dependencies[1].kind = 'dev', /直接依赖 nsh-core/],
    [m => m.packages[1].version = '1.3.0', /版本不一致/],
    [m => m.packages[1].name = 'app_gui', /缺少 NSH 桌面包/],
    [m => m.metadata['bifang-harness'].interfaces.push('cli'), /NSH desktop interface/],
  ]) {
    const changed = structuredClone(metadata);
    mutate(changed);
    assert.match(validateMetadata(changed).join('\n'), reason);
  }
});
