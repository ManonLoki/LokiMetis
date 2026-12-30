/** Managed NSH Mixed applications keep all local Rust modules in the root Cargo workspace. */
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { parseArgs } from 'node:util';
import { pathToFileURL } from 'node:url';
import { assertWorkspaceDependencies, workspaceDependencyKeys } from '../../../bifang-rust-core/scripts/workspace-dependencies.mjs';
import { isNshRuntimeDependency, NSH_CARGO_VERSION, readNshMixedConfig } from './nsh_runtime_policy.mjs';
import { finishRegistration, lifecycleCommand, localPath, readOwnership, reconcileHost, refreshCargoLock,
  trackLocal } from './nsh_module_lifecycle.mjs';

const read = file => fs.readFileSync(file, 'utf8');
const stat = file => fs.lstatSync(file, { throwIfNoEntry: false });
const locked = file => stat(file) ? JSON.parse(read(file)).packages : [];
const official = name => isNshRuntimeDependency({ name });

function options(args) {
  const { values } = parseArgs({ args, options: {
    path: { type: 'string' }, init: { type: 'boolean' }, 'host-dependency': { type: 'boolean' },
    dependency: { type: 'string', multiple: true, default: [] },
    'dev-dependency': { type: 'string', multiple: true, default: [] },
  } });
  const deps = [...new Set(values.dependency)];
  const dev = [...new Set(values['dev-dependency'])];
  if (!localPath.test(values.path) || (dev.length || deps.length) && !values.init ||
      [...deps, ...dev].some(key => !/^[a-zA-Z0-9_-]+$/u.test(key) || key === 'nsh-core')) {
    throw new Error('用法：npm run nsh:add -- --path ext/<crate> [--host-dependency] [--init [--dependency <crate>] [--dev-dependency <crate>]]');
  }
  return { relative: 'ext/' + path.basename(values.path), init: values.init, direct: values['host-dependency'], deps, dev };
}

function newCrate(name, deps, dev) {
  const cargo = ['[package]', 'name = ' + JSON.stringify(name), 'version = "0.1.0"', 'edition.workspace = true',
    'rust-version.workspace = true', 'publish = false', '', '[dependencies]', 'nsh-core.workspace = true',
    ...deps.map(key => key + '.workspace = true')];
  if (dev.length) cargo.push('', '[dev-dependencies]', ...dev.map(key => key + '.workspace = true'));
  return {
    'Cargo.toml': cargo.join('\n') + '\n',
    'src/lib.rs': '//! Native module boundary.\nuse nsh_core::prelude::*;\n\n#[native_module(' +
      JSON.stringify(name) + ')]\nfn native(_registry: &mut Registry) {}\n',
  };
}

function checkFile(file) {
  const entry = stat(file);
  if (entry && (!entry.isFile() || entry.nlink !== 1)) throw new Error('需要普通独立文件：' + file);
  return entry ? read(file) : null;
}

// The official CLI writes the application manifest, configuration and lock. Undo those writes too if Cargo rejects the result.
function transaction(lock, files, action) {
  fs.mkdirSync(lock);
  const before = new Map();
  const created = [];
  try {
    const remember = file => {
      if (!before.has(file)) before.set(file, checkFile(file));
      return before.get(file);
    };
    for (const file of files) remember(file);
    return action((dir, sources) => {
      for (const folder of [path.dirname(dir), dir, path.join(dir, 'src')]) {
        if (stat(folder)?.isDirectory()) continue;
        fs.mkdirSync(folder);
        created.push(folder);
      }
      for (const [relative, text] of Object.entries(sources)) {
        const file = path.join(dir, relative);
        fs.writeFileSync(file, text, { flag: 'wx' });
        before.set(file, null);
      }
    }, remember);
  } catch (error) {
    for (const [file, original] of before) {
      if (checkFile(file) === original) continue;
      if (original === null) fs.unlinkSync(file);
      else fs.writeFileSync(file, original);
    }
    for (const dir of created.reverse()) if (!fs.readdirSync(dir).length) fs.rmdirSync(dir);
    throw error;
  } finally {
    fs.rmdirSync(lock);
  }
}

function register({ member, lockFile, request, env, tools, create, run }) {
  const { relative, init, deps, dev } = request;
  const dir = tools.ordinaryPath(member, relative);
  const file = tools.ordinaryPath(dir, 'Cargo.toml');
  const config = readNshMixedConfig(member);
  const exists = stat(dir);
  if (init && !exists) create(dir, newCrate(path.basename(dir), deps, dev));
  const manifest = checkFile(file);
  if (!manifest) throw new Error('未找到本地 Rust NSHM：' + file + '。新建模块时加 --init');
  const pkg = tools.cargoTables(manifest).find(s => s.header === 'package');
  const name = pkg?.entries.find(x => x.key === 'name')?.value;
  if (typeof name !== 'string' || !/^[A-Za-z0-9_-]+$/u.test(name) || official(name)) {
    throw new Error('本地 NSHM 名称无效或与官方运行时冲突：' + name);
  }
  const previous = config.dependencies?.[name];
  const declared = (table, key) => tools.cargoDeclarations(manifest, table, key).some(r => r.line === key + '.workspace = true');
  if (init && exists && (!previous || !deps.every(key => declared('dependencies', key)) ||
      !dev.every(key => declared('dev-dependencies', key)))) {
    throw new Error('--init 不覆盖已有模块，接入现有 crate 请仅使用 --path');
  }
  if (previous !== undefined) {
    if (typeof previous?.path !== 'string' || path.resolve(member, previous.path) !== dir) {
      throw new Error('nsh.json 已登记了不同来源：' + name);
    }
    if (locked(lockFile).some(pkg => pkg.name === name && pkg.module && pkg.path === previous.path)) return;
  }
  const result = run('nsh', ['add', '--path', relative], {
    cwd: member, env: { ...env, NSH_PREBUILD: '0' }, encoding: 'utf8', timeout: 60_000, windowsHide: true,
  });
  if (result.status !== 0) throw new Error(result.error?.message ?? result.stderr?.trim() ?? 'nsh add 失败');
  const dep = readNshMixedConfig(member).dependencies?.[name];
  if (!dep?.path || path.resolve(member, dep.path) !== dir ||
      !locked(lockFile).some(pkg => pkg.name === name && pkg.module && pkg.path === dep.path)) {
    throw new Error('nsh add 未生成匹配的 Rust NSHM 配置和锁：' + name);
  }
}

// Include newly added modules before Cargo can resolve their inherited paths, regardless of declaration order.
function inheritedKeys(workspace, rootText, member, config, tools) {
  const files = new Set(tools.workspaceCargoMembers(rootText).map(dir => tools.ordinaryPath(workspace, dir + '/Cargo.toml')));
  for (const dep of Object.values(config.dependencies ?? {})) {
    if (localPath.test(dep?.path)) files.add(tools.ordinaryPath(member, dep.path + '/Cargo.toml'));
  }
  const keys = new Set();
  for (const file of files) {
    if (!stat(file)) continue;
    for (const key of workspaceDependencyKeys(tools.cargoTables(read(file)), { inheritedOnly: true })) keys.add(key);
  }
  return keys;
}

/** All local module operations and checks reconcile the same workspace state under a single lock. */
export async function syncLocalModules({ workspace, project, member, args, env, run = spawnSync,
  operation = args ? 'add' : 'check' }) {
  const request = operation === 'add' && options(args);
  const load = file => import(pathToFileURL(path.join(workspace, '.harness', file)));
  const { ordinaryPath } = await load('lifecycle-io.mjs');
  const tools = { ...await load('workspace-cargo.mjs'), ordinaryPath };
  const rootFile = ordinaryPath(workspace, 'Cargo.toml');
  const cargoLock = ordinaryPath(workspace, 'Cargo.lock');
  const hostFile = ordinaryPath(workspace, path.relative(workspace, path.join(member, 'Cargo.toml')));
  const configFile = ordinaryPath(member, 'nsh.json');
  const lockFile = ordinaryPath(member, 'nsh.lock');
  const stateFile = ordinaryPath(workspace, '.harness/nsh-modules.json');
  const lock = ordinaryPath(workspace, '.harness/workspace-add.lock');
  transaction(lock, [rootFile, hostFile, configFile, lockFile, stateFile, cargoLock], (create, remember) => {
    const state = readOwnership(stateFile);
    const changed = ['update', 'remove'].includes(operation) ? lifecycleCommand({ operation, args,
      config: readNshMixedConfig(member), packages: locked(lockFile), tools, member, remember, run, env, hostFile }) : [];
    if (request) register({ member, lockFile, request, env, tools, create, run });
    const config = readNshMixedConfig(member);
    const packages = locked(lockFile);
    if (!Array.isArray(packages) || (!Object.keys(config.dependencies ?? {}).length && packages.length) || changed.some(name =>
      (operation === 'remove') === Object.hasOwn(config.dependencies ?? {}, name))) {
      throw new Error('nsh ' + operation + ' 结果与请求不一致');
    }
    let rootText = read(rootFile);
    let memberText = reconcileHost({ state, workspace, member, memberText: read(hostFile), config, packages, tools });
    const inherited = inheritedKeys(workspace, rootText, member, config, tools);
    const manifests = [];
    const selected = [];
    for (const [name, dep] of Object.entries(config.dependencies ?? {})) {
      if (!localPath.test(dep?.path)) continue;
      const crate = ordinaryPath(member, dep.path);
      const file = ordinaryPath(crate, 'Cargo.toml');
      const exists = stat(file);
      const resolved = packages.find(pkg => pkg.name === name && pkg.module && pkg.path === dep.path);
      if (!exists && !resolved && !state.bindings.some(b => b.name === name)) continue;
      if (official(name) || !resolved || !exists) {
        throw new Error('请先核对本地 NSHM 来源、模块及 nsh.lock：' + name);
      }
      const crateText = checkFile(file);
      const registry = tools.workspaceRegistry(rootText);
      const additions = new Map();
      for (const key of workspaceDependencyKeys(tools.cargoTables(crateText))) {
        if (registry.has(key) || !official(key)) continue;
        additions.set(key, { version: NSH_CARGO_VERSION });
      }
      // NSH links the locked module independently. Only a Rust caller needs a second, direct dependency.
      const direct = !!request.direct && crate === path.resolve(member, request.relative);
      const plan = tools.planLocalCargoDependency({ root: workspace, member, crate, rootText, memberText, crateText, additions,
        direct, referenced: inherited.has(name) });
      if (plan.name !== name) throw new Error('本地 NSHM 包名与 nsh.json 不符：' + name);
      trackLocal({ state, workspace, crate, tools, beforeRoot: rootText, beforeHost: memberText, additions, ...plan });
      rootText = plan.rootText;
      memberText = plan.memberText;
      manifests.push({ file, text: crateText });
      selected.push({ name, file, version: resolved.version });
    }
    assertWorkspaceDependencies([...manifests, { file: hostFile, text: memberText }]);
    finishRegistration({ workspace, project, env, rootFile, hostFile, stateFile, state, rootText, memberText, selected, tools });
    if (remember(cargoLock) !== null) refreshCargoLock(workspace, env);
    if (operation !== 'check') console.log('NSHM 工作区已同步，当前模块：' + (selected.map(p => p.name).join(', ') || '无'));
  });
}
