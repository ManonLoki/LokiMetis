/** Scoped NSHM changes. Keep the official config/lock writer and Cargo workspace edits in one transaction. */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { parseArgs } from 'node:util';
import { workspaceDependencyUsage } from '../../../bifang-rust-core/scripts/workspace-dependencies.mjs';
import { assertNshCargoRuntime, assertNshWorkspacePin, isNshRuntimeDependency, readNshCargoMetadata } from './nsh_runtime_policy.mjs';

const read = file => fs.readFileSync(file, 'utf8');
const writeChanged = (file, text) => {
  if (read(file) !== text) fs.writeFileSync(file, text);
};
const relative = (root, file) => path.relative(root, file).split(path.sep).join('/');
const namePattern = /^[A-Za-z0-9][A-Za-z0-9_-]*$/u;
export const localPath = /^(?:\.\/)?ext\/[A-Za-z0-9][A-Za-z0-9_-]*\/?$/u;
const localDir = /^[a-z0-9_]+\/[a-z0-9_]+\/ext\/[A-Za-z0-9][A-Za-z0-9_-]*$/u;

export function readOwnership(file) {
  const empty = { version: 1, bindings: [], members: [], dependencies: [] };
  if (!fs.existsSync(file)) return empty;
  const state = JSON.parse(read(file));
  if (state?.version !== 1 || !['bindings', 'members', 'dependencies'].every(key => Array.isArray(state[key])) ||
      state.members.some(dir => !localDir.test(dir)) ||
      state.bindings.some(b => !localDir.test(b.dir) || typeof b.name !== 'string' || !namePattern.test(b.name) ||
        isNshRuntimeDependency(b) || typeof b.line !== 'string') ||
      state.dependencies.some(d => typeof d.name !== 'string' || !namePattern.test(d.name) || typeof d.line !== 'string' ||
        (d.dir ? !localDir.test(d.dir) || isNshRuntimeDependency(d) : !isNshRuntimeDependency(d) || d.name === 'nsh-core'))) {
    throw new Error('NSHM 工作区登记记录无效，已停止同步');
  }
  return state;
}

function saveOwnership(file, state) {
  if (!state.bindings.length && !state.members.length && !state.dependencies.length) {
    if (fs.existsSync(file)) fs.unlinkSync(file);
    return;
  }
  const text = JSON.stringify(state, null, 2) + '\n';
  if (!fs.existsSync(file) || read(file) !== text) fs.writeFileSync(file, text);
}

const belongs = (dir, host) => path.posix.dirname(path.posix.dirname(dir)) === host;

export function lifecycleCommand({ operation, args, config, packages, tools, member, remember, run, env, hostFile }) {
  const update = operation === 'update';
  const { values, positionals } = parseArgs({ args, allowPositionals: true, options: update ? {
    version: { type: 'string' }, dependency: { type: 'string', multiple: true },
    'remove-dependency': { type: 'string', multiple: true }, 'dev-dependency': { type: 'string', multiple: true },
    'remove-dev-dependency': { type: 'string', multiple: true },
  } : {} });
  const entries = Object.entries(config.dependencies ?? {});
  const names = [...new Set(positionals.length || !update ? positionals : entries
    .filter(([name, dep]) => localPath.test(dep?.path) && packages.some(p => p.name === name && p.module))
    .map(([name]) => name))];
  if (!update && !names.length) throw new Error('nsh:remove 需要本地模块包名');
  if (Object.keys(values).length && positionals.length !== 1) throw new Error('调整版本或依赖时请指定一个本地模块');
  if (values['remove-dependency']?.includes('nsh-core')) throw new Error('本地 Rust NSHM 需要 nsh-core');
  if (!names.length) return names;
  for (const name of names) {
    const dep = config.dependencies?.[name];
    if (!namePattern.test(name) || isNshRuntimeDependency({ name }) || !localPath.test(dep?.path) ||
        !packages.some(p => p.name === name && p.module && p.path === dep.path)) {
      throw new Error('不是当前应用锁定的本地 Rust NSHM：' + name);
    }
    const file = tools.ordinaryPath(member, dep.path + '/Cargo.toml');
    const text = remember(file);
    if (text === null && update) throw new Error('找不到本地模块清单：' + name);
    if (text !== null && Object.keys(values).length) {
      const pkg = tools.cargoTables(text).find(t => t.header === 'package');
      if (pkg?.entries.find(e => e.key === 'name')?.value !== name) throw new Error('本地模块名称冲突：' + name);
      writeChanged(file, tools.editLocalCargoPackage(text, { version: values.version,
        add: values.dependency, remove: values['remove-dependency'],
        addDev: values['dev-dependency'], removeDev: values['remove-dev-dependency'] }));
    }
  }
  // Do not let the CLI overwrite inherited entries or raise unrelated runtime pins on a bare update.
  const original = read(hostFile);
  let staged = original;
  let restored = original;
  for (const name of names) {
    for (const { entry, line } of tools.cargoDeclarations(staged, 'dependencies', name)) {
      staged = tools.withoutCargoDeclaration(staged, 'dependencies', name, line);
      // An official add may still be waiting for its first managed check.
      if (!update && matchesPath(entry, member, path.resolve(member, config.dependencies[name].path))) {
        restored = tools.withoutCargoDeclaration(restored, 'dependencies', name, line);
      }
    }
  }
  writeChanged(hostFile, staged);
  const result = run('nsh', [operation, ...names], { cwd: member, env: { ...env, NSH_PREBUILD: '0' },
    encoding: 'utf8', timeout: 60_000, windowsHide: true });
  if (result.status !== 0) throw new Error(result.error?.message ?? result.stderr?.trim() ?? 'nsh ' + operation + ' 失败');
  writeChanged(hostFile, restored);
  return names;
}

function matchesPath({ value }, member, location) {
  return typeof value?.path === 'string' && path.resolve(member, value.path) === location &&
    Object.keys(value).every(k => ['path', 'features', 'default-features'].includes(k));
}

/** Reconcile raw CLI output too. Only discard a regenerated path if it describes the same local crate. */
export function reconcileHost({ state, workspace, member, memberText, config, packages, tools }) {
  const host = relative(workspace, member);
  state.bindings = state.bindings.filter(binding => {
    const { name, dir, line } = binding;
    if (!belongs(dir, host)) return true;
    const dep = config.dependencies?.[name];
    const location = path.resolve(workspace, dir);
    if (dep !== undefined && (!localPath.test(dep?.path) || path.resolve(member, dep.path) !== location)) {
      throw new Error('本地 NSHM 来源变化，请先移除原模块：' + name);
    }
    const present = dep !== undefined || packages.some(p => p.name === name && p.module && p.path &&
      path.resolve(member, p.path) === location);
    const rows = tools.cargoDeclarations(memberText, 'dependencies', name);
    if (line && rows.length && !rows.some(row => row.line === line)) throw new Error('受管依赖已被修改：' + name);
    if (!present && line && rows.length) {
      memberText = tools.withoutCargoDeclaration(memberText, 'dependencies', name, line);
    }
    return present;
  });
  for (const [name, dep] of Object.entries(config.dependencies ?? {})) {
    if (!localPath.test(dep?.path)) continue;
    const rows = tools.cargoDeclarations(memberText, 'dependencies', name);
    if (rows.length !== 2 || !rows.some(({ entry }) => entry.value?.workspace === true ||
        (entry.path[1] === 'workspace' && entry.value === true))) continue;
    const duplicate = rows.find(row => matchesPath(row.entry, member, path.resolve(member, dep.path)));
    if (duplicate) memberText = tools.withoutCargoDeclaration(memberText, 'dependencies', name, duplicate.line);
  }
  return memberText;
}

export function trackLocal({ state, workspace, crate, name, tools, beforeRoot, beforeHost, rootText, memberText, additions }) {
  const dir = relative(workspace, crate);
  if (!tools.workspaceCargoMembers(beforeRoot).includes(dir) && !state.members.includes(dir)) state.members.push(dir);
  const prior = tools.workspaceRegistry(beforeRoot);
  for (const key of [name, ...additions.keys()]) {
    if (prior.has(key)) continue;
    const [row] = tools.cargoDeclarations(rootText, 'workspace.dependencies', key);
    if (!row) continue;
    state.dependencies.push({ name: key, line: row.line, ...(key === name ? { dir } : {}) });
  }
  const binding = state.bindings.find(b => b.name === name && b.dir === dir);
  const [row] = tools.cargoDeclarations(memberText, 'dependencies', name);
  const created = row && !tools.cargoDeclarations(beforeHost, 'dependencies', name).some(r => r.line === row.line);
  if (!binding) state.bindings.push({ name, dir, line: created ? row.line : '' });
  else if (created) binding.line = row.line;
}

/** Remove detached members on a trial basis. Cargo still reports crates reachable from any workspace member. */
export function finishRegistration({ workspace, project, env, rootFile, hostFile, stateFile, state, rootText,
  memberText, selected, tools }) {
  const detached = new Set(state.members.filter(dir => !state.bindings.some(b => b.dir === dir)));
  const trial = tools.withoutWorkspaceMembers(rootText, detached);
  const metadata = () => readNshCargoMetadata(project, { environment: env });
  assertNshWorkspacePin(rootText);
  writeChanged(hostFile, memberText);
  writeChanged(rootFile, trial);
  const { keys, directories } = workspaceDependencyUsage(metadata());
  for (const dir of detached) if (directories.has(path.resolve(workspace, dir))) detached.delete(dir);
  rootText = tools.withoutWorkspaceMembers(rootText, detached);
  state.members = state.members.filter(dir => !detached.has(dir));
  state.dependencies = state.dependencies.filter(({ name, line }) => {
    const rows = tools.cargoDeclarations(rootText, 'workspace.dependencies', name);
    if (!rows.length) return false;
    if (rows.length !== 1 || rows[0].line !== line) throw new Error('工作区依赖已被修改：' + name);
    if (keys.has(name)) return true;
    rootText = tools.withoutCargoDeclaration(rootText, 'workspace.dependencies', name, line);
    return false;
  });
  writeChanged(rootFile, rootText);
  const final = metadata();
  const app = assertNshCargoRuntime(project, final);
  for (const { name, file, version } of selected) {
    if (!final.packages.some(p => p.name === name && p.manifest_path === file && p.version === version &&
        final.workspace_members.includes(p.id)) ||
        app.dependencies.some(d => (d.rename ?? d.name) === name && d.path !== path.dirname(file))) {
      throw new Error('Cargo 未正确解析本地 NSHM 或锁定版本不符：' + name);
    }
  }
  saveOwnership(stateFile, state);
}

/** Cargo metadata --no-deps does not refresh an existing lock. Let Cargo resolve it without a blanket upgrade. */
export function refreshCargoLock(workspace, env) {
  const result = spawnSync('cargo', ['tree', '--workspace', '--depth', '0'], {
    cwd: workspace, env, encoding: 'utf8', timeout: 120_000, windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'],
  });
  if (result.status !== 0) throw new Error('Cargo.lock 同步失败：' + (result.error?.message ?? result.stderr.trim()));
}
