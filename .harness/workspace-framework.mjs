import fs from 'node:fs';
import path from 'node:path';
import { byCodeUnit, digest, ordinaryPath, relativeInside, sha256 } from './lifecycle-io.mjs';
import { cargoTables } from './workspace-cargo.mjs';

export const frameworkDirectory = 'framework';
// Tool state and generated output; generated manifests may contain machine-specific dependency paths.
const ignored = new Set(['.git', '.harness', '.nsh', '.plasmo', '.workspace-assets', 'node_modules', 'vendor', 'target', 'dist', 'build', 'coverage']);
const manifests = new Map([['package.json', 'node'], ['Cargo.toml', 'rust'], ['go.mod', 'go']]);
const configNames = /^(?:package(?:-lock)?\.json|npm-shrinkwrap\.json|pnpm-(?:workspace|lock)\.yaml|yarn\.lock|bun\.lock|Cargo\.(?:toml|lock)|go\.(?:mod|work)|(?:ts|js)config(?:\.[\w-]+)?\.json)$/u;
const localProtocol = /^(?:file|link|portal|(?:path|git)\+file):/iu;
const onDisk = /^(?:\.{1,2}(?:[/\\]|$)|[/\\]|~(?:[/\\]|$)|[a-z]:)/iu;

function* sourceFiles(directory, prefix = '') {
  const entries = fs.readdirSync(directory, { withFileTypes: true }).sort((left, right) => byCodeUnit(left.name, right.name));
  for (const entry of entries) {
    if (ignored.has(entry.name) || entry.name === '.DS_Store') continue;
    const relative = path.posix.join(prefix, entry.name);
    if (entry.isDirectory()) yield* sourceFiles(path.join(directory, entry.name), relative);
    else if (entry.isFile() || entry.isSymbolicLink()) yield [relative, entry];
  }
}

function quoted(value) {
  if (value.startsWith('"')) {
    try { return JSON.parse(value); }
    catch { return value.slice(1, -1); }
  }
  return /^[`']/u.test(value) ? value.slice(1, -1) : value;
}

function nodeReferences(data, name, out) {
  function inspect(value, field) {
    if (typeof value === 'string') {
      const workspacePath = /^workspace:(\.{1,2}[/\\].*|[/\\].*|[a-z]:.*)$/iu.exec(value)?.[1];
      if (localProtocol.test(value) || onDisk.test(value) || workspacePath !== undefined) out(value, field);
    } else if (value && typeof value === 'object') {
      for (const [key, child] of Object.entries(value)) inspect(child, field + '.' + key);
    }
  }
  if (name === 'package.json') {
    for (const key of ['dependencies', 'devDependencies', 'optionalDependencies', 'peerDependencies', 'overrides', 'resolutions']) {
      inspect(data?.[key], key);
    }
    inspect(data?.pnpm?.overrides, 'pnpm.overrides');
    return;
  }
  if (/^(?:ts|js)config/u.test(name)) {
    const { baseUrl, paths: aliases } = data?.compilerOptions ?? {};
    const base = typeof baseUrl === 'string' ? baseUrl : '.';
    if (typeof baseUrl === 'string') out(baseUrl, 'baseUrl', { baseDirectory: true });
    for (const [alias, paths] of Object.entries(aliases ?? {})) {
      for (const target of Array.isArray(paths) ? paths : []) {
        if (typeof target === 'string' && target) out(target, 'paths.' + alias, { alias: true, base });
      }
    }
    return;
  }
  for (const [key, value] of Object.entries(data?.packages ?? {})) {
    if (value?.link || typeof value?.resolved === 'string' && localProtocol.test(value.resolved)) {
      if (typeof value.resolved === 'string') out(value.resolved, 'packages.' + key, { lock: true });
    }
  }
  function lockDependencies(dependencies) {
    for (const [key, value] of Object.entries(dependencies ?? {})) {
      if (typeof value?.resolved === 'string' && (localProtocol.test(value.resolved) || onDisk.test(value.resolved))) {
        out(value.resolved, 'dependencies.' + key, { lock: true });
      }
      lockDependencies(value?.dependencies);
    }
  }
  lockDependencies(data?.dependencies);
}

function declarationReferences(name, source, out) {
  if (name.endsWith('.json')) {
    const json = /^(?:ts|js)config/u.test(name)
      ? source.replace(/("(?:\\.|[^"\\])*")|\/\/[^\r\n]*|\/\*[\s\S]*?\*\//gu,
        (_, string) => string ?? ' ')
        .replace(/("(?:\\.|[^"\\])*")|,(?=\s*[}\]])/gu, (_, string) => string ?? '')
      : source;
    nodeReferences(JSON.parse(json.replace(/^\uFEFF/u, '')), name, out);
  } else if (name === 'Cargo.toml') {
    for (const { header, entries } of cargoTables(source)) {
      if (header === null) continue;
      if (/(?:^|\.)(?:(?:dev-|build-)?dependencies|patch|replace)(?:\.|$)/u.test(header)) {
        for (const entry of entries) {
          const location = entry.path.at(-1) === 'path' ? entry.value : entry.value?.path;
          if (typeof location === 'string') out(location, '[' + header + '].path');
        }
      } else if (header === 'workspace') {
        for (const { key, value } of entries) {
          if (['members', 'default-members', 'exclude'].includes(key) && Array.isArray(value)) {
            for (const item of value) if (typeof item === 'string') out(item, key, { lock: true });
          }
        }
      } else if (header === 'package') {
        const pointer = entries.find(entry => entry.path.length === 1 && entry.key === 'workspace')?.value;
        if (typeof pointer === 'string') out(pointer, 'package.workspace', { workspaceMember: true });
      }
    }
  } else if (name === 'go.mod' || name === 'go.work') {
    let use = false;
    for (const line of source.split(/\r?\n/u).map(value => value.trim())) {
      if (/^use\s*\(/u.test(line)) use = true;
      else if (line.startsWith(')')) use = false;
      else if (line && !line.startsWith('//')) {
        const spec = /=>\s*("(?:\\.|[^"\\])*"|`[^`]*`|\S+)/u.exec(line)?.[1];
        const location = spec && quoted(spec);
        if (location && (onDisk.test(location) || localProtocol.test(location))) out(location, 'replace');
        const useLine = use ? line : /^use\s+(.+)$/u.exec(line)?.[1];
        if (useLine) {
          const token = /^("(?:\\.|[^"\\])*"|`[^`]*`|\S+)/u.exec(useLine)?.[1];
          if (token) out(quoted(token), 'use', { workspaceMember: true });
        }
      }
    }
  } else {
    for (const token of source.matchAll(/(?:[\s"':=(]|^)((?:file|link|portal|(?:path|git)\+file):[^\s"'<>\]]+)/giu)) {
      out(token[1], '本地锁定路径', { lock: true });
    }
    if (name.endsWith('.yaml')) {
      for (const [, field, token] of source.matchAll(/(?:^|[\s{,])(directory|path):\s*("(?:\\.|[^"\\])*"|'[^'\r\n]*'|[^\s,}\]]+)/gmu)) {
        const value = quoted(token);
        if (!localProtocol.test(value) && localReference(value).absolute) out(value, field, { lock: true });
      }
    }
  }
}

export function isDependencyDeclaration(relative) {
  return configNames.test(path.posix.basename(relative)) && !relative.split('/').some(part => ignored.has(part));
}

export function dependencyReferences(root, edits = new Map(), workspace) {
  const references = [];
  const cargoManifests = new Map();
  const add = (file, content) => {
    if (path.posix.basename(file) === 'Cargo.toml') cargoManifests.set(file, content);
    try {
      declarationReferences(path.posix.basename(file), content, (reference, field, settings) =>
        references.push({ file, field, reference, ...settings }));
    } catch (error) {
      throw new Error('读取依赖声明失败 ' + file + '。' + error.message, { cause: error });
    }
  };
  const pending = new Map(edits);
  for (const [relative, stat] of sourceFiles(root)) {
    if (!isDependencyDeclaration(relative)) continue;
    if (pending.has(relative)) {
      const content = pending.get(relative);
      if (content !== null) add(relative, content);
      pending.delete(relative);
    } else {
      const file = path.join(root, relative);
      if (stat.isSymbolicLink() && !relativeInside(root, fs.realpathSync(file))) {
        throw new Error('依赖声明链接超出当前项目：' + relative);
      }
      add(relative, fs.readFileSync(file, 'utf8'));
    }
  }
  for (const [relative, content] of pending) {
    if (content !== null && isDependencyDeclaration(relative)) add(relative, content);
  }
  references.push(...cargoInheritedReferences(root, workspace, cargoManifests));
  return references;
}

export function localReference(reference) {
  const value = reference.replace(localProtocol, '').replace(/^workspace:/iu, '');
  let resolved;
  try { resolved = decodeURIComponent(value).replaceAll('\\', '/'); }
  catch { resolved = value.replaceAll('\\', '/'); }
  return { absolute: /^(?:[/~]|[a-z]:)/iu.test(resolved), path: resolved };
}

const cargoPackage = /^\s*\[package\][ \t]*(?:#[^\r\n]*)?\r?\n([\s\S]*?)(?=^\s*\[|(?![\s\S]))/mu;
const cargoWorkspacePackage = /^\s*\[workspace\.package\][ \t]*(?:#[^\r\n]*)?\r?\n([\s\S]*?)(?=^\s*\[|(?![\s\S]))/mu;
const cargoVersion = /^[ \t]*version[ \t]*=[ \t]*(?:"([^"\r\n]+)"|'([^'\r\n]+)')[ \t]*(?:#[^\r\n]*)?$/mu;

function literalCargoVersion(table) {
  const match = cargoVersion.exec(table);
  return match?.[1] ?? match?.[2];
}

function inheritedCargoVersion(pkg, directory, workspace, versionEdits) {
  const pointer = /^[ \t]*workspace[ \t]*=[ \t]*("(?:\\.|[^"\\\r\n])*"|'[^'\r\n]*')[ \t]*(?:#[^\r\n]*)?$/mu.exec(pkg);
  const location = pointer && quoted(pointer[1]);
  if (location && localReference(location).absolute) throw new Error('Cargo package.workspace 必须为 Workspace 内的相对目录');
  let owner = location ? path.resolve(directory, location) : directory;
  while (relativeInside(workspace, owner)) {
    // Check every path component before reading a Cargo manifest outside the library.
    const file = ordinaryPath(workspace, path.relative(workspace, path.join(owner, 'Cargo.toml')));
    if (fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()) {
      const source = versionEdits?.get(file) ?? fs.readFileSync(file, 'utf8');
      const table = cargoWorkspacePackage.exec(source);
      if (table) {
        const version = literalCargoVersion(table[1]);
        if (version) return version;
      }
      if (/^\s*\[workspace\][ \t]*(?:#[^\r\n]*)?$/mu.test(source)) break;
    }
    if (pointer || owner === workspace) break;
    owner = path.dirname(owner);
  }
  throw new Error('无法在当前 Workspace 解析继承的 Cargo 包版本：' + directory);
}

function libraryIdentity(directory, workspace, versionEdits) {
  return [...manifests].flatMap(([file, kind]) => {
    const target = path.join(directory, file);
    if (!fs.lstatSync(target, { throwIfNoEntry: false })?.isFile()) return [];
    const source = fs.readFileSync(target, 'utf8');
    if (kind === 'node') {
      const { name, version } = JSON.parse(source);
      return [{ kind, name, version }];
    }
    if (kind === 'go') return [{ kind, name: /^module\s+([^\r\n]+)/mu.exec(source)?.[1]?.trim() }];
    const pkg = cargoPackage.exec(source)?.[1] ?? '';
    const inherits = /^[ \t]*version(?:[ \t]*\.[ \t]*workspace[ \t]*=[ \t]*true|[ \t]*=[ \t]*\{[ \t]*workspace[ \t]*=[ \t]*true[ \t]*\})[ \t]*(?:#[^\r\n]*)?$/mu.test(pkg);
    return [{ kind, name: /^name\s*=\s*["']([^"']+)/mu.exec(pkg)?.[1],
      version: inherits && workspace ? inheritedCargoVersion(pkg, directory, workspace, versionEdits) : literalCargoVersion(pkg) }];
  });
}

export function librarySnapshot(directory, { pathDependency = false, workspace, versionEdits } = {}) {
  const identities = libraryIdentity(directory, workspace, versionEdits);
  const hasCargoManifest = identities.some(({ kind }) => kind === 'rust');
  const files = [];
  for (const [relative, stat] of sourceFiles(directory)) {
    // The consuming Cargo project resolves path dependencies using its own lockfile.
    if (pathDependency && hasCargoManifest && relative === 'Cargo.lock') continue;
    const file = path.join(directory, relative);
    if (stat.isSymbolicLink()) {
      const link = fs.readlinkSync(file);
      let resolved;
      try { resolved = fs.realpathSync(file); }
      catch { throw new Error('framework 库包含失效的符号链接：' + relative); }
      if (localReference(link).absolute || !relativeInside(directory, resolved)) {
        throw new Error('framework 库包含指向外部的链接：' + relative);
      }
      files.push({ path: relative, link });
    } else {
      files.push({ path: relative, sha256: sha256(fs.readFileSync(file)), executable: Boolean(fs.statSync(file).mode & 0o111) });
    }
  }
  return { manifests: identities, sourceSha256: digest(files) };
}

const cargoDependencyHeader = /^(?:target\..+\.)?(?:dev-|build-)?dependencies$/u;

/** Crates registered with a path in a Cargo workspace manifest, resolved to absolute directories. */
function cargoRegistryPaths(source, directory) {
  const paths = new Map();
  for (const { header, entries } of source === undefined ? [] : cargoTables(source)) {
    if (header === 'workspace.dependencies') {
      for (const entry of entries) {
        const location = entry.path.length === 2 && entry.path[1] === 'path' ? entry.value : entry.value?.path;
        if (typeof location === 'string') paths.set(entry.key, path.resolve(directory, location));
      }
    } else if (header?.startsWith('workspace.dependencies.')) {
      const location = entries.find(entry => entry.path.length === 1 && entry.key === 'path')?.value;
      if (typeof location === 'string') paths.set(header.slice('workspace.dependencies.'.length), path.resolve(directory, location));
    }
  }
  return paths;
}

/**
 * 成员只写 `<crate>.workspace = true`；按所属工作区（项目自身或 Workspace 根统一工作区）的登记
 * 还原为相对本清单的本地路径引用，使 framework 用量仍按成员清单追踪。读取与其他声明使用同一文件视图。
 */
function cargoInheritedReferences(root, workspace, manifests) {
  const workspaceFile = workspace && path.join(workspace, 'Cargo.toml');
  const registry = new Map([
    ...(workspaceFile && workspace !== root && fs.lstatSync(workspaceFile, { throwIfNoEntry: false })?.isFile()
      ? cargoRegistryPaths(fs.readFileSync(workspaceFile, 'utf8'), workspace) : []),
    ...cargoRegistryPaths(manifests.get('Cargo.toml'), root),
  ]);
  if (!registry.size) return [];
  const references = [];
  for (const [relative, source] of manifests) {
    for (const { header, entries } of cargoTables(source)) {
      const sub = header && /^(.+)\.([A-Za-z0-9_-]+)$/u.exec(header);
      const inherited = header && cargoDependencyHeader.test(header)
        ? entries.filter(entry => entry.path.length === 2 && entry.path[1] === 'workspace' ? entry.value === true
          : entry.path.length === 1 && entry.value?.workspace === true).map(entry => [header, entry.key])
        : sub && cargoDependencyHeader.test(sub[1]) && entries.some(entry => entry.path.length === 1 && entry.key === 'workspace' && entry.value === true)
          ? [[sub[1], sub[2]]] : [];
      for (const [table, name] of inherited) {
        if (!registry.has(name)) continue;
        const reference = path.relative(path.dirname(path.join(root, relative)), registry.get(name)).split(path.sep).join('/') || '.';
        references.push({ file: relative, field: '[' + table + '].workspace', reference });
      }
    }
  }
  return references;
}

export function inspectFramework(project, workspace, {
  snapshot = false, readReferences = root => dependencyReferences(root, undefined, workspace), versionEdits,
} = {}) {
  const framework = workspace && path.join(workspace, frameworkDirectory);
  if (framework) {
    const entry = fs.lstatSync(framework, { throwIfNoEntry: false });
    if (entry && !entry.isDirectory()) throw new Error('framework 必须为 Workspace 下的普通目录');
  }
  const selected = new Map();
  const issues = [];
  const usages = [];
  function collect(root, owner) {
    for (const entry of readReferences(root)) {
      const file = root === project ? entry.file : path.relative(workspace, path.join(root, entry.file)).split(path.sep).join('/');
      const local = localReference(entry.reference);
      const fail = reason => issues.push({ file, field: entry.field, reference: entry.reference, reason });
      if (local.absolute) {
        fail('本地依赖使用了绝对路径');
        continue;
      }
      if (entry.lock) continue;
      const base = entry.base !== undefined ? localReference(entry.base) : null;
      if (base?.absolute) continue;
      const relative = entry.alias ? local.path.split('*')[0] : local.path;
      const target = path.resolve(root, path.dirname(entry.file), base?.path ?? '.', relative);
      let actual;
      try { actual = fs.realpathSync(target); }
      catch (error) { if (!['ENOENT', 'ENOTDIR'].includes(error.code)) throw error; }
      if (relativeInside(owner, target) && (!actual || relativeInside(owner, actual))) {
        if (!actual && !entry.alias && !entry.baseDirectory) fail('找不到本地依赖入口');
        continue;
      }
      if (entry.workspaceMember && workspace && actual && relativeInside(workspace, actual)) continue;
      if (entry.baseDirectory && framework && actual && relativeInside(framework, target) && relativeInside(framework, actual)) continue;
      if (framework && relativeInside(framework, target) && !actual) {
        fail('找不到对应的 framework 库或依赖入口');
        continue;
      }
      actual ??= target;
      if (!framework || !relativeInside(framework, target) || !relativeInside(framework, actual) || actual === framework) {
        fail('跨目录的本地库须放在当前 Workspace 的 framework 中');
        continue;
      }
      const name = path.relative(framework, target).split(path.sep)[0];
      const library = path.join(framework, name);
      if (!fs.lstatSync(library, { throwIfNoEntry: false })?.isDirectory() ||
          !relativeInside(library, actual) || !fs.existsSync(actual)) {
        fail('找不到对应的 framework 库或依赖入口');
        continue;
      }
      const libraryPath = frameworkDirectory + '/' + name;
      usages.push({ file, reference: entry.reference, library: libraryPath });
      if (selected.has(libraryPath)) continue;
      const identity = snapshot ? librarySnapshot(library, { pathDependency: true, workspace, versionEdits }) : { manifests: libraryIdentity(library, workspace) };
      if (!identity.manifests.length) {
        fail('framework 库须声明 package.json、Cargo.toml 或 go.mod');
        continue;
      }
      selected.set(libraryPath, { path: libraryPath, ...identity });
      collect(library, library);
    }
  }
  collect(project, project);
  return { libraries: [...selected.values()].sort((left, right) => byCodeUnit(left.path, right.path)), usages, issues };
}

export function requireFrameworkPaths(result) {
  if (result.issues.length) {
    throw new Error(result.issues.map(item => item.file + ' ' + item.field + ' ' + item.reason + '：' + item.reference).join('\n'));
  }
  return result;
}
