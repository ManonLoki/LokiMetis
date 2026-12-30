/** 从下游根验证 Cargo 与 CLI，并用系统 Cargo 目录执行 NSH 开发入口。 */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { prepareCargoBuild } from './cargo_device_config.mjs';
import { findNshWorkspaceMember, prepareNshWorkspaceInputs } from './nsh_workspace_inputs.mjs';
import {
  assertNshCargoRuntime, assertNshDefaultCargoBuildTarget, checkNshCli,
  assertNshNativeDevelopmentTarget, assertNshWorkspacePin, nshCargoEnvironment, nshIosEnvironment,
  nshCargoManifest, readNshCargoMetadata, readNshMixedConfig,
} from './nsh_runtime_policy.mjs';

async function main() {
  const args = process.argv.slice(2);
  const separator = args.indexOf('--');
  const selectors = separator < 0 ? args : args.slice(0, separator);
  const command = separator < 0 ? null : args.slice(separator + 1);
  if (selectors.length > 1 || (command && !['build', 'check', 'run', 'test', 'package', 'add', 'update', 'remove'].includes(command[0]))) {
    throw new Error('use [native target] -- <build|check|run|test|package|add|update|remove> to run NSH');
  }
  const root = fs.realpathSync(process.cwd());
  if (command?.[0] === 'package') {
    const workspace = findNshWorkspaceMember(root);
    if (workspace || process.env.BIFANG_WORKSPACE_INPUTS !== undefined) {
      const targetIndex = command.indexOf('--target');
      prepareNshWorkspaceInputs({
        sourceWorkspace: workspace?.workspace ?? path.dirname(root),
        member: workspace?.member.id ?? path.basename(root),
        target: targetIndex > 0 ? command[targetIndex + 1] : selectors[0],
      });
    }
  }
  const manifest = nshCargoManifest(root).file;
  assertNshWorkspacePin(fs.readFileSync(manifest, 'utf8'));
  const cargoRoot = path.dirname(manifest);
  const layout = findNshWorkspaceMember(root);
  // Reconcile before Cargo reads newly inherited dependencies or duplicate lines written by the official CLI.
  const changing = ['update', 'remove'].includes(command?.[0]);
  if (changing && (!layout || layout.workspace !== cargoRoot)) throw new Error('本地模块变更需要受管的 Cargo Workspace 成员');
  if (changing || (command?.[0] === 'check' && layout && layout.workspace === cargoRoot && command[1] === path.basename(root))) {
    const member = path.join(root, path.basename(root));
    const config = readNshMixedConfig(member);
    if (changing || Object.values(config.dependencies ?? {}).some(dep => typeof dep?.path === 'string') ||
        fs.existsSync(path.join(cargoRoot, '.harness/nsh-modules.json'))) {
      checkNshCli(root);
      const { syncLocalModules } = await import('./nsh_local_modules.mjs');
      await syncLocalModules({ workspace: cargoRoot, project: root, member, env: process.env,
        operation: command[0], args: changing ? command.slice(1) : undefined });
      if (changing) return;
    }
  }
  const cargo = prepareCargoBuild({ projectRoot: cargoRoot, manifestPath: manifest, buildDirectory: root });
  const metadata = readNshCargoMetadata(root, { environment: cargo.environment });
  const app = assertNshCargoRuntime(root, metadata);
  const member = path.dirname(app.manifest_path);
  const build = member === root ? cargo : prepareCargoBuild({
    projectRoot: cargoRoot, manifestPath: app.manifest_path, buildDirectory: member,
  });
  const env = nshCargoEnvironment(build.targetDirectory, build.environment);
  assertNshDefaultCargoBuildTarget(member, env);
  readNshMixedConfig(member);
  const [nativeTarget] = selectors;
  if (nativeTarget) assertNshNativeDevelopmentTarget(metadata.metadata['bifang-harness'], nativeTarget);
  if (!command && !process.env.CARGO_TARGET_DIR) {
    throw new Error('use this helper followed by -- and the NSH command to forward the configured system Cargo directory');
  }
  checkNshCli(root, { env });
  if (command?.[0] === 'add') {
    if (!layout || layout.workspace !== cargoRoot) throw new Error('nsh:add 需要受管的 Cargo Workspace 成员');
    const { syncLocalModules } = await import('./nsh_local_modules.mjs');
    await syncLocalModules({ workspace: cargoRoot, project: root, member, env, args: command.slice(1) });
  } else if (command) {
    const cwd = command[0] === 'package' ? member : root;
    const execution = spawnSync('nsh', command, { cwd, env: nshIosEnvironment(command, env), stdio: 'inherit' });
    if (execution.error) throw execution.error;
    process.exitCode = execution.status ?? 1;
  }
}

try {
  await main();
} catch (error) {
  process.stderr.write(`NSH: ${error.message}\n`);
  process.exitCode = 1;
}
