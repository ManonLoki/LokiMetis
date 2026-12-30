import { spawnSync } from 'node:child_process';

// 先验证 CLI 与 Rust 依赖，再由既有套件串行运行各端测试。
function run(command, args) {
  const result = spawnSync(command, args, {
    stdio: 'inherit',
    env: { ...process.env, PYTHONUTF8: '1', PYTHONDONTWRITEBYTECODE: '1' },
  });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status ?? 1);
}

run(process.execPath, ['../.harness/projects/loki_metris_mobile_display/bifang/skills/desktop-add-nsh-adapter/assets/runtime/check_nsh_toolchain.mjs']);
run(process.platform === 'win32' ? 'python' : 'python3', ['tools/test.py', ...process.argv.slice(2)]);
