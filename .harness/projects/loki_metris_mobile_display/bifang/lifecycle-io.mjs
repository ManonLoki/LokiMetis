import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { pathToFileURL } from 'node:url';

/** 按 UTF-16 码位比较，排序结果不随运行环境的区域设置变化。 */
export function byCodeUnit(left, right) {
  return left < right ? -1 : left > right ? 1 : 0;
}

export const jsonBytes = value => Buffer.from(JSON.stringify(value, null, 2) + '\n');
export const sha256 = value => createHash('sha256').update(value).digest('hex');
export const digest = value => sha256(jsonBytes(value));
export const rustAdapterBindingsName = 'rust-adapters.json';

/** Append a Markdown block after one blank line, keeping the text's own line endings. */
export function appendBlock(content, text, newline = content.match(/\r?\n/u)?.[0] ?? '\n') {
  const separator = !content || content.endsWith(newline.repeat(2)) ? '' :
    content.endsWith(newline) ? newline : newline.repeat(2);
  return content + separator + text.trimEnd().replace(/\r?\n/gu, newline) + newline;
}

export function relativeInside(root, file) {
  const relative = path.relative(root, file);
  return relative !== '..' && !relative.startsWith('..' + path.sep) && !path.isAbsolute(relative);
}

export function ordinaryPath(root, relative) {
  const file = path.resolve(root, relative);
  if (!relativeInside(root, file)) throw new Error('超出项目根目录：' + relative);
  const parts = path.relative(root, file).split(path.sep).filter(Boolean);
  let current = root;
  for (const part of parts) {
    current = path.join(current, part);
    const entry = fs.lstatSync(current, { throwIfNoEntry: false });
    if (entry?.isSymbolicLink()) throw new Error('拒绝符号链接：' + current);
  }
  return file;
}

// A registered Monorepo member can keep its state beside the Workspace tools.
export function memberStateRelative(id) {
  if (typeof id !== 'string' || !/^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$/u.test(id) || id.length > 48) {
    throw new Error('无效的 Workspace 成员 ID：' + id);
  }
  return '.harness/projects/' + id;
}

function monorepoProjects(workspace) {
  const file = path.join(workspace, 'workspace.json');
  if (!fs.lstatSync(file, { throwIfNoEntry: false })?.isFile() ||
      !fs.lstatSync(path.join(workspace, '.harness/run-workspace.mjs'), { throwIfNoEntry: false })?.isFile()) return [];
  const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
  return manifest.repository === 'monorepo' && Array.isArray(manifest.projects) ? manifest.projects : [];
}

export function monorepoProjectWorkspace(project) {
  const parent = path.dirname(project);
  if (monorepoProjects(parent).some(member => member.directory === path.basename(project))) return parent;
}

function hasMemberState(directory) {
  return ['bifang/inventory.json', 'bifang-source.json', 'stages.json', 'creation.json', 'verification.json',
    'release-context.json', rustAdapterBindingsName, '.bifang-write-lock'].some(name => fs.existsSync(ordinaryPath(directory, name)));
}

export function projectStateDirectory(root) {
  const project = path.resolve(root);
  const local = ordinaryPath(project, '.harness');
  const parent = path.dirname(project);
  const member = monorepoProjects(parent).find(item => item.directory === path.basename(project));
  if (!member) return local;
  const relative = memberStateRelative(member.id);
  if (member.stateDirectory !== undefined && member.stateDirectory !== relative) {
    throw new Error('成员 stateDirectory 必须是 ' + relative);
  }
  const shared = ordinaryPath(parent, relative);
  const entry = fs.lstatSync(shared, { throwIfNoEntry: false });
  if (entry && !entry.isDirectory()) throw new Error('成员状态路径应为普通目录：' + shared);
  if (!entry && !member.stateDirectory) return local;
  if (fs.existsSync(local) && hasMemberState(local)) throw new Error('成员同时存在集中与本地状态目录：' + member.id);
  return shared;
}

export function projectStatePath(root, name) {
  return ordinaryPath(projectStateDirectory(root), name);
}

export function projectFromStateDirectory(directory) {
  if (path.basename(directory) === '.harness') return path.dirname(directory);
  const workspace = path.resolve(directory, '../../..');
  const member = monorepoProjects(workspace).find(item => item.id === path.basename(directory));
  if (!member || path.basename(member.directory) !== member.directory) return undefined;
  const project = ordinaryPath(workspace, member.directory);
  return projectStateDirectory(project) === directory ? project : undefined;
}

export function projectRoot(input, allowMissing = false) {
  if (typeof input !== 'string' || !input.trim()) throw new Error('需要 --root <项目根>');
  const resolved = path.resolve(input);
  const entry = fs.lstatSync(resolved, { throwIfNoEntry: false });
  if (entry?.isSymbolicLink() || (entry && !entry.isDirectory()) || (!allowMissing && !entry)) {
    throw new Error('项目根应为普通目录：' + resolved);
  }
  if (entry) return fs.realpathSync.native(resolved);
  const parent = path.dirname(resolved);
  const parentEntry = fs.statSync(parent, { throwIfNoEntry: false });
  if (!parentEntry) throw new Error('保存位置的上级目录不存在：' + parent);
  if (!parentEntry.isDirectory()) throw new Error('保存位置的上级路径应为目录：' + parent);
  return path.join(fs.realpathSync.native(parent), path.basename(resolved));
}

export function* walk(directory, prefix = '') {
  for (const entry of fs.readdirSync(directory, { withFileTypes: true }).sort((a, b) => byCodeUnit(a.name, b.name))) {
    const file = path.join(directory, entry.name);
    const relative = prefix + entry.name;
    if (entry.isDirectory()) yield* walk(file, relative + '/');
    else if (entry.isFile()) yield [relative, file];
    else throw new Error('只能接管普通文件：' + file);
  }
}

export function readEntry(file, bytes = fs.readFileSync(file)) {
  return { bytes, executable: Boolean(fs.statSync(file).mode & 0o111) };
}

export function fileRecords(files) {
  return [...files].sort(([a], [b]) => byCodeUnit(a, b))
    .map(([relative, { bytes, executable }]) => ({ path: relative, sha256: sha256(bytes), executable: Boolean(executable) }));
}

export function writeTree(root, files) {
  for (const [relative, { bytes, executable = false }] of files) {
    const file = ordinaryPath(root, relative);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    const mode = executable && process.platform !== 'win32' ? 0o755 : 0o644;
    fs.writeFileSync(file, bytes, { flag: 'wx', mode });
    if (process.platform !== 'win32') fs.chmodSync(file, mode);
  }
}

export function skillResourceFor(step, plan) {
  return (id, relative) => {
    const source = plan.steps.find(item => item.id === id);
    if (!source) throw new Error(step.id + ' 的能力计划缺少 ' + id);
    const file = ordinaryPath(path.dirname(source.skill), relative);
    if (!fs.lstatSync(file).isFile()) throw new Error(id + ' 的资源应为普通文件：' + relative);
    return pathToFileURL(file);
  };
}

/** 从能力计划中加载指定能力 Skill 目录下的脚本模块，缺失时报告 missing。 */
export async function importCapabilityScript(steps, id, relative, missing) {
  const step = steps.find(item => item?.id === id);
  if (!step) throw new Error(missing);
  return import(skillResourceFor(step, { steps })(id, relative).href);
}

const capabilityId = /^[a-z0-9]+(?:-[a-z0-9]+)*\.[a-z0-9]+(?:-[a-z0-9]+)*$/u;

/** 能力自身声明 cargoBinary 时即为可按 Cargo 二进制接入的适配器；声明 cargoBinaryOf 的能力复用该适配器的映射。 */
function cargoBinaryAdapter(step, steps = []) {
  if (step?.cargoBinary) return step;
  return step?.cargoBinaryOf ? steps.find(item => item.id === step.cargoBinaryOf && item.cargoBinary) : undefined;
}

/** 依赖是否满足适配器声明的 Cargo features。 */
export function cargoBinaryFeaturesMet(member, declaration) {
  return member.dependencies.some(dependency => dependency.name === declaration.dependency && dependency.kind === null &&
    (declaration.features ?? []).every(feature => dependency.features.includes(feature)));
}
const rustAdoptionPlatforms = ['macos', 'windows', 'linux'];
const cargoName = /^[A-Za-z0-9_-]+$/u;

export function validateRustAdapterBindings(document) {
  const object = value => value !== null && typeof value === 'object' && !Array.isArray(value);
  const invalid = () => new Error('Rust 适配器映射须包含 schemaVersion 1、adapters 和有效的清单、包名、二进制名、目标平台');
  if (!object(document) || document.schemaVersion !== 1 || !object(document.adapters) ||
      Object.keys(document).some(key => !['schemaVersion', 'adapters'].includes(key))) throw invalid();
  for (const [id, entry] of Object.entries(document.adapters)) {
    if (!capabilityId.test(id) || !object(entry) ||
        Object.keys(entry).some(key => !['manifestPath', 'package', 'binary', 'targetPlatforms'].includes(key)) ||
        typeof entry.manifestPath !== 'string' || !validCargoManifestPath(entry.manifestPath) ||
        typeof entry.package !== 'string' || !cargoName.test(entry.package) ||
        typeof entry.binary !== 'string' || !cargoName.test(entry.binary) ||
        !Array.isArray(entry.targetPlatforms) || !entry.targetPlatforms.length ||
        new Set(entry.targetPlatforms).size !== entry.targetPlatforms.length ||
        entry.targetPlatforms.some(platform => !rustAdoptionPlatforms.includes(platform))) throw invalid();
  }
  return document;
}

function validCargoManifestPath(relative) {
  return path.posix.basename(relative) === 'Cargo.toml' && relative.split('/').every(segment =>
    segment && segment !== '.' && segment !== '..' && segment !== '.git' && !/[\\:\u0000-\u001f]/u.test(segment));
}

export function readRustAdapterBindings(root) {
  const file = projectStatePath(root, rustAdapterBindingsName);
  const entry = fs.lstatSync(file, { throwIfNoEntry: false });
  if (!entry) return undefined;
  if (!entry.isFile()) throw new Error('Rust 适配器映射应为普通文件：' + file);
  return validateRustAdapterBindings(JSON.parse(fs.readFileSync(file, 'utf8')));
}

export function readCargoPackageMetadata(root, manifestPath) {
  if (!validCargoManifestPath(manifestPath)) throw new Error('无效的 Cargo 清单路径：' + manifestPath);
  const manifest = ordinaryPath(root, manifestPath);
  if (!fs.lstatSync(manifest, { throwIfNoEntry: false })?.isFile()) throw new Error('Cargo 清单不存在：' + manifestPath);
  const result = spawnSync('cargo', ['metadata', '--offline', '--no-deps', '--format-version', '1', '--manifest-path', manifest], {
    cwd: root, env: { ...process.env, RUSTUP_AUTO_INSTALL: '0' }, encoding: 'utf8', timeout: 30_000, maxBuffer: 16 * 1024 * 1024,
  });
  if (result.status !== 0) throw new Error('Cargo 元数据读取失败：' + (result.error?.message ?? result.stderr).trim());
  const data = JSON.parse(result.stdout);
  const workspace = path.resolve(data.workspace_root);
  if (!relativeInside(root, workspace) && workspace !== monorepoProjectWorkspace(root)) {
    throw new Error('Cargo 工作区不在接入项目或登记的 Monorepo 内：' + manifestPath);
  }
  return data;
}

export function rustBinarySource(root, target) {
  if (!path.isAbsolute(target.src_path) || !relativeInside(root, target.src_path)) return undefined;
  const file = ordinaryPath(root, path.relative(root, target.src_path));
  return fs.lstatSync(file, { throwIfNoEntry: false })?.isFile() ? file : undefined;
}

export function resolveRustAdapterBinding(root, step, steps, previewBindings) {
  const adapterStep = cargoBinaryAdapter(step, steps);
  if (!adapterStep) return undefined;
  const adapter = adapterStep.id;
  const selected = (previewBindings ?? readRustAdapterBindings(root))?.adapters[adapter];
  if (!selected) return undefined;
  const { manifestPath, binary, targetPlatforms } = selected;
  const data = readCargoPackageMetadata(root, manifestPath);
  const manifest = ordinaryPath(root, manifestPath);
  const member = data.packages.find(pkg => pkg.name === selected.package && data.workspace_members.includes(pkg.id) &&
    path.relative(manifest, pkg.manifest_path) === '');
  const target = member?.targets.find(item => item.name === binary && item.kind.includes('bin'));
  if (!target || !rustBinarySource(root, target) || target['required-features']?.length) {
    throw new Error('Rust 适配器映射不再对应可直接构建的项目内二进制：' + adapter + ' ' + binary);
  }
  const declaration = adapterStep.cargoBinary;
  if (declaration.features?.length && !cargoBinaryFeaturesMet(member, declaration)) {
    throw new Error(adapter + ' 二进制的 ' + declaration.dependency + ' 依赖必须声明 ' + declaration.features.join('、') + '：' + manifestPath);
  }
  return { manifestPath, binary, member, data, workspaceRoot: data.workspace_root, targetPlatforms };
}

export async function hook(step, action) {
  const module = await import(pathToFileURL(step.hooks[action]).href);
  if (typeof module[action] !== 'function') throw new Error(step.id + ' 缺少 ' + action + ' hook');
  return context => {
    const { rustAdoptionBindings, ...input } = context;
    const rustAdapterBinding = context.root && ['check', 'version', 'renderVersion', 'ship', 'build'].includes(action)
      ? resolveRustAdapterBinding(context.root, step, context.plan?.steps, rustAdoptionBindings) : undefined;
    return module[action]({ ...input, ...(rustAdapterBinding ? { rustAdapterBinding } : {}), skillResource: skillResourceFor(step, context.plan) });
  };
}

export const rustQuality = 'rust.best-practices';

/** branch sync 不加载成员计划。只识别已启用 Rust 结构检查的下游受管层。 */
export function managedRustMembers(root) {
  const projects = monorepoProjects(root);
  const members = projects.length ? projects.map(({ directory }) => ordinaryPath(root, directory)) : [root];
  return members.filter(member => {
    const file = projectStatePath(member, 'bifang/inventory.json');
    return fs.lstatSync(file, { throwIfNoEntry: false })?.isFile() &&
      JSON.parse(fs.readFileSync(file, 'utf8')).active?.includes(rustQuality);
  });
}
