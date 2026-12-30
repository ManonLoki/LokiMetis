import fs from 'node:fs';
import path from 'node:path';
import { relativeInside } from './lifecycle-io.mjs';
import { spawnSync } from 'node:child_process';

/**
 * Monorepo Workspace 的唯一 Cargo 工作区。
 *
 * Workspace 初始化时写入根 Cargo.toml；追加 Rust 子项目时，把适配器在成员内生成的独立工作区并入根：
 * 成员 crate 登记到根 members，第三方 crate 与 framework 库登记到根 [workspace.dependencies]，
 * 成员清单只以 `<crate>.workspace = true` 引用，项目事实迁到
 * [workspace.metadata.bifang-harness.projects.<目录>]。同名 crate 只能有一份登记。
 */
export const cargoManifest = 'Cargo.toml';
export const workspaceCargoIgnore = ['/target/', '/Cargo.lock'];

export function workspaceCargoTemplate() {
  return [
    '# Workspace 统一 Cargo 工作区。所有 crate 只在 [workspace.dependencies] 登记一次，',
    '# 成员清单用 `<crate>.workspace = true` 引用，不在成员内声明版本、路径或 Git 来源。',
    '[workspace]',
    'members = []',
    'exclude = [".harness"]',
    'resolver = "3"',
    '',
    '[workspace.package]',
    '',
    '[workspace.dependencies]',
    '',
  ].join('\n');
}

// ---- 最小 TOML 读取：只覆盖 Cargo 清单使用的单行值 ----

function skipSpace(text, index) {
  while (index < text.length && /[ \t]/u.test(text[index])) index += 1;
  return index;
}

function readValue(text, start) {
  let index = skipSpace(text, start);
  const char = text[index];
  if (char === '"') {
    let end = index + 1;
    while (end < text.length && text[end] !== '"') end += text[end] === '\\' ? 2 : 1;
    if (end >= text.length) throw new Error('未闭合的字符串');
    return { value: JSON.parse(text.slice(index, end + 1)), end: end + 1 };
  }
  if (char === "'") {
    const end = text.indexOf("'", index + 1);
    if (end < 0) throw new Error('未闭合的字符串');
    return { value: text.slice(index + 1, end), end: end + 1 };
  }
  if (char === '[') {
    const items = [];
    index += 1;
    for (;;) {
      index = skipSpace(text, index);
      if (text[index] === ']') return { value: items, end: index + 1 };
      const item = readValue(text, index);
      items.push(item.value);
      index = skipSpace(text, item.end);
      if (text[index] === ',') index += 1;
      else if (text[index] !== ']') throw new Error('无法解析数组');
    }
  }
  if (char === '{') {
    const table = {};
    index += 1;
    for (;;) {
      index = skipSpace(text, index);
      if (text[index] === '}') return { value: table, end: index + 1 };
      const key = /^([A-Za-z0-9_-]+(?:\s*\.\s*[A-Za-z0-9_-]+)*)\s*=/u.exec(text.slice(index));
      if (!key) throw new Error('无法解析内联表');
      const item = readValue(text, index + key[0].length);
      setDotted(table, key[1], item.value);
      index = skipSpace(text, item.end);
      if (text[index] === ',') index += 1;
      else if (text[index] !== '}') throw new Error('无法解析内联表');
    }
  }
  const literal = /^(true|false|-?\d+(?:\.\d+)?)/u.exec(text.slice(index));
  if (!literal) throw new Error('无法解析值');
  return { value: JSON.parse(literal[1]), end: index + literal[1].length };
}

function setDotted(table, key, value) {
  const parts = key.split('.').map(part => part.trim());
  let current = table;
  for (const part of parts.slice(0, -1)) current = current[part] ??= {};
  current[parts.at(-1)] = value;
}

/** 解析单行 `key = value`（允许行尾注释），失败返回 null。 */
export function parseAssignment(line) {
  const key = /^\s*([A-Za-z0-9_-]+(?:\s*\.\s*[A-Za-z0-9_-]+)*)\s*=/u.exec(line);
  if (!key) return null;
  const { value, end } = readValue(line, key[0].length);
  const rest = line.slice(end).trim();
  if (rest && !rest.startsWith('#')) throw new Error('无法解析：' + line.trim());
  const parts = key[1].split('.').map(part => part.trim());
  return { key: parts[0], path: parts, value };
}

function renderValue(value) {
  if (typeof value === 'string') return JSON.stringify(value);
  if (Array.isArray(value)) return '[' + value.map(renderValue).join(', ') + ']';
  if (value && typeof value === 'object') {
    const entries = Object.entries(value);
    return entries.length ? '{ ' + entries.map(([key, item]) => key + ' = ' + renderValue(item)).join(', ') + ' }' : '{}';
  }
  return String(value);
}

function canonical(value) {
  if (Array.isArray(value)) return value.map(canonical);
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.keys(value).sort().map(key => [key, canonical(value[key])]));
  }
  return value;
}

const sameSpec = (left, right) => JSON.stringify(canonical(left)) === JSON.stringify(canonical(right));

function hasExistingFeatures(current, requested) {
  const left = typeof current === 'string' ? { version: current, features: [] } : current;
  const right = typeof requested === 'string' ? { version: requested, features: [] } : requested;
  if (!left || typeof left !== 'object' || !right || typeof right !== 'object') return false;
  const { features: existing = [], ...currentSettings } = left;
  const { features: required = [], ...requestedSettings } = right;
  return Array.isArray(existing) && Array.isArray(required)
    && sameSpec(currentSettings, requestedSettings)
    && required.every(feature => existing.includes(feature));
}

/** 按表头切分；第一个块为表头之前的内容（header 为 null）。 */
export function splitSections(text) {
  const sections = [{ header: null, lines: [] }];
  for (const line of text.replace(/\r\n/gu, '\n').split('\n')) {
    const header = /^\s*\[([^\][]+)\]\s*(?:#.*)?$/u.exec(line) ??
      /^\s*\[(\[\s*(?:bin|example|test|bench)\s*\])\]\s*(?:#.*)?$/u.exec(line);
    if (header) sections.push({ header: header[1].trim(), lines: [line] });
    else if (/^\s*\[\[/u.test(line)) throw new Error('Cargo 清单不支持数组表：' + line.trim());
    else sections.at(-1).lines.push(line);
  }
  return sections;
}

const joinSections = sections => sections.filter(section => section.header !== null || section.lines.length)
  .map(section => section.lines.join('\n')).join('\n');

const renderSections = (sections, original) => joinSections(sections).replace(/\n/gu, original.includes('\r\n') ? '\r\n' : '\n');

function multiLineArrays(lines) {
  const out = [];
  for (let index = 0; index < lines.length; index += 1) {
    let line = lines[index];
    if (/=\s*\[[^\]]*$/u.test(line.replace(/#.*$/u, ''))) {
      while (index + 1 < lines.length && !/\]/u.test(line.replace(/"(?:\\.|[^"\\])*"/gu, ''))) {
        index += 1;
        line += ' ' + lines[index].trim();
      }
      line = line.replace(/,\s*\]/u, ']');
    }
    out.push(line);
  }
  return out;
}

/**
 * Tolerant table view of any Cargo manifest for dependency scanning. Array tables become their table name
 * and lines outside the supported value syntax are skipped instead of rejecting the manifest.
 */
export function cargoTables(text) {
  const sections = [{ header: null, lines: [] }];
  for (const line of text.replace(/\r\n/gu, '\n').split('\n')) {
    const header = /^\s*\[\[?\s*([^\][]+?)\s*\]\]?\s*(?:#.*)?$/u.exec(line);
    if (header) sections.push({ header: header[1], lines: [] });
    else sections.at(-1).lines.push(line.replace(/^\s*#.*$/u, ''));
  }
  return sections.map(({ header, lines }) => ({ header, entries: multiLineArrays(lines).flatMap(line => {
    if (!line.trim()) return [];
    try { return [parseAssignment(line)].filter(Boolean); } catch { return []; }
  }) }));
}

function assignments(section) {
  return multiLineArrays(section.lines.slice(section.header === null ? 0 : 1))
    .filter(line => line.trim() && !line.trim().startsWith('#'))
    .map(line => {
      const parsed = parseAssignment(line);
      if (!parsed) throw new Error('无法解析 [' + section.header + ']：' + line.trim());
      return parsed;
    });
}

const dependencyTable = /^(?:target\.(?:'[^']*'|"[^"]*"|[^.]+)\.)?(?:dev-|build-)?dependencies$/u;
const memberOnlyKeys = new Set(['workspace', 'optional']);

function inherited(spec) {
  return spec && typeof spec === 'object' && spec.workspace === true;
}

function memberEntry(name, spec) {
  const extra = Object.entries(spec ?? {}).filter(([key]) => key === 'optional');
  return extra.length ? name + ' = ' + renderValue({ workspace: true, ...Object.fromEntries(extra) }) : name + '.workspace = true';
}

function registrySpec(spec, base, root) {
  if (typeof spec === 'string') return spec;
  const registry = Object.fromEntries(Object.entries(spec).filter(([key]) => !memberOnlyKeys.has(key)));
  if (typeof registry.path === 'string') {
    const resolved = path.resolve(base, registry.path);
    if (!relativeInside(root, resolved)) throw new Error('Cargo 本地依赖超出 Workspace：' + registry.path);
    registry.path = path.relative(root, resolved).split(path.sep).join('/');
  }
  return registry;
}

function packageField(sections, field) {
  const table = sections.find(section => section.header === 'workspace.package');
  return table ? assignments(table).find(item => item.key === field && item.path.length === 1)?.value : undefined;
}

/**
 * 读取 Workspace 根 Cargo.toml 的登记，供框架用量与依赖门禁解析 `<crate>.workspace = true`。
 */
export function workspaceRegistry(text) {
  const sections = splitSections(text);
  const table = sections.find(section => section.header === 'workspace.dependencies');
  return new Map(table ? assignments(table).map(item => [item.key, item.value]) : []);
}

function declaredMembers(sections) {
  const table = sections.find(section => section.header === 'workspace');
  return table ? assignments(table).find(item => item.key === 'members')?.value ?? [] : [];
}

export function workspaceCargoMembers(text) {
  return declaredMembers(splitSections(text));
}

class CargoWorkspace {
  constructor(text) {
    this.sections = splitSections(text);
    if (!this.section('workspace')) throw new Error('Workspace 根 Cargo.toml 缺少 [workspace]');
    for (const header of ['workspace.package', 'workspace.dependencies']) this.ensure(header);
    this.registry = workspaceRegistry(text);
  }

  section(header) {
    return this.sections.find(section => section.header === header);
  }

  ensure(header) {
    let section = this.section(header);
    if (!section) {
      section = { header, lines: ['[' + header + ']'] };
      this.trimEnd();
      this.sections.push(section);
    }
    return section;
  }

  trimEnd() {
    const last = this.sections.at(-1);
    while (last.lines.length > 1 && !last.lines.at(-1).trim()) last.lines.pop();
    last.lines.push('');
  }

  setMembers(members) {
    const section = this.section('workspace');
    const lines = multiLineArrays(section.lines);
    const rendered = members.length ? ['members = ['].concat(members.map(item => '  ' + JSON.stringify(item) + ','), [']'])
      : ['members = []'];
    const index = lines.findIndex(line => /^\s*members\s*=/u.test(line));
    if (index < 0) lines.splice(1, 0, ...rendered);
    else lines.splice(index, 1, ...rendered);
    section.lines = lines;
  }

  packageValue(field) {
    return packageField(this.sections, field);
  }

  setPackageValue(field, value) {
    const section = this.section('workspace.package');
    const current = this.packageValue(field);
    if (current === undefined) {
      const at = section.lines.length && !section.lines.at(-1).trim() ? section.lines.length - 1 : section.lines.length;
      section.lines.splice(at, 0, field + ' = ' + renderValue(value));
    } else if (current !== value) {
      throw new Error('Workspace 统一 ' + field + ' 为 ' + current + '，子项目声明为 ' + value);
    }
  }

  register(name, spec, source, { reuseFeatures = false } = {}) {
    const current = this.registry.get(name);
    if (current !== undefined) {
      if (!sameSpec(current, spec) && !(reuseFeatures && hasExistingFeatures(current, spec))) {
        throw new Error('Workspace 已登记 ' + name + ' = ' + renderValue(current) + '，' + source + ' 需要 ' + renderValue(spec) +
          '。请先统一根 Cargo.toml 的登记');
      }
      return;
    }
    const section = this.section('workspace.dependencies');
    const at = section.lines.length && !section.lines.at(-1).trim() ? section.lines.length - 1 : section.lines.length;
    section.lines.splice(at, 0, name + ' = ' + renderValue(spec));
    this.registry.set(name, spec);
  }

  addProjectMetadata(directory, lines) {
    const header = 'workspace.metadata.bifang-harness.projects.' + directory;
    if (this.section(header)) throw new Error('Workspace 已登记项目 Cargo 元数据：' + directory);
    this.trimEnd();
    this.sections.push({ header, lines: ['[' + header + ']', ...lines, ''] });
  }

  text() {
    return joinSections(this.sections).replace(/\n{3,}/gu, '\n\n').replace(/\n*$/u, '\n');
  }
}

function rewriteMember(file, projectVersion, workspace, root) {
  const sections = splitSections(fs.readFileSync(file, 'utf8'));
  const base = path.dirname(file);
  const crate = path.relative(root, file);
  for (const section of sections) {
    if (section.header === 'package') {
      section.lines = section.lines.map((line, index) => {
        if (!index) return line;
        const item = !line.trim() || line.trim().startsWith('#') ? null : parseAssignment(line);
        if (!item || !['version', 'edition', 'rust-version'].includes(item.key)) return line;
        const isInherited = item.path[1] === 'workspace' || inherited(item.value);
        if (item.key === 'version') {
          if (!isInherited) return line;
          if (!projectVersion) throw new Error(crate + ' 继承了项目版本，但项目工作区缺少 version');
          return 'version = ' + JSON.stringify(projectVersion);
        }
        if (!isInherited) workspace.setPackageValue(item.key, item.value);
        return item.key + '.workspace = true';
      });
    } else if (section.header && dependencyTable.test(section.header)) {
      section.lines = section.lines.map((line, index) => {
        if (!index || !line.trim() || line.trim().startsWith('#')) return line;
        const item = parseAssignment(line);
        if (!item) throw new Error(crate + ' [' + section.header + '] 无法解析：' + line.trim());
        if (item.path.length === 2 && item.path[1] === 'workspace' && item.value === true) {
          if (!workspace.registry.has(item.key)) throw new Error(crate + ' 引用了未登记的 crate：' + item.key);
          return line;
        }
        if (item.path.length !== 1) throw new Error(crate + ' [' + section.header + '] 不支持的依赖写法：' + line.trim());
        if (inherited(item.value)) {
          if (!workspace.registry.has(item.key)) throw new Error(crate + ' 引用了未登记的 crate：' + item.key);
          return line;
        }
        workspace.register(item.key, registrySpec(item.value, base, root), crate);
        return memberEntry(item.key, typeof item.value === 'object' ? item.value : {});
      });
    } else if (section.header && /(?:^|\.)(?:(?:dev-|build-)?dependencies)\./u.test(section.header)) {
      throw new Error(crate + ' 不支持的依赖子表：[' + section.header + ']');
    }
  }
  fs.writeFileSync(file, joinSections(sections));
}

/**
 * 把暂存成员 `<root>/<directory>` 的独立 Cargo 工作区并入根清单文本，并改写其成员与同批 framework 库。
 * 返回新的根 Cargo.toml 文本；成员目录下的工作区清单与锁文件被移除。
 */
export function liftProjectWorkspace({ root, directory, rootText, frameworkCrates = [] }) {
  const projectRoot = path.join(root, directory);
  const manifest = path.join(projectRoot, cargoManifest);
  if (!fs.lstatSync(manifest, { throwIfNoEntry: false })?.isFile()) return null;
  const sections = splitSections(fs.readFileSync(manifest, 'utf8'));
  if (!sections.some(section => section.header === 'workspace')) return null;
  const workspace = new CargoWorkspace(rootText);
  const allowed = new Set(['workspace', 'workspace.package', 'workspace.dependencies', 'workspace.metadata.bifang-harness']);
  const unknown = sections.find(section => section.header && !allowed.has(section.header));
  if (unknown) throw new Error(directory + '/Cargo.toml 含无法并入 Workspace 的 [' + unknown.header + ']，请手动迁移');
  const members = declaredMembers(sections);
  const projectVersion = packageField(sections, 'version');
  for (const field of ['edition', 'rust-version']) {
    const value = packageField(sections, field);
    if (value !== undefined) workspace.setPackageValue(field, value);
  }
  const dependencies = sections.find(section => section.header === 'workspace.dependencies');
  for (const item of dependencies ? assignments(dependencies) : []) {
    if (item.path.length !== 1) throw new Error(directory + ' 的 [workspace.dependencies] 不支持写法：' + item.path.join('.'));
    workspace.register(item.key, registrySpec(item.value, projectRoot, root), directory + '/Cargo.toml', { reuseFeatures: true });
  }
  const crates = [...members.map(member => path.join(projectRoot, member, cargoManifest)),
    ...frameworkCrates.map(crate => path.join(root, crate, cargoManifest))];
  // framework 库先登记自身，再改写引用它们的成员。
  for (const crate of frameworkCrates) {
    const text = fs.readFileSync(path.join(root, crate, cargoManifest), 'utf8');
    const name = assignments(splitSections(text).find(section => section.header === 'package'))
      .find(item => item.key === 'name')?.value;
    if (typeof name !== 'string') throw new Error(crate + ' 缺少 package.name');
    workspace.register(name, { path: crate }, crate);
  }
  for (const file of crates) rewriteMember(file, projectVersion, workspace, root);
  const metadata = sections.find(section => section.header === 'workspace.metadata.bifang-harness');
  if (metadata && assignments(metadata).some(item => item.key === 'dependency-lock-policy')) {
    throw new Error(directory + ' 声明了 dependency-lock-policy；统一工作区共用根 Cargo.lock，请在根 [workspace.metadata.bifang-harness] 设置');
  }
  if (metadata) workspace.addProjectMetadata(directory, metadata.lines.slice(1).filter((line, index, all) =>
    line.trim() || index < all.length - 1).filter(line => line.trim()));
  const known = new Set(declaredMembers(workspace.sections));
  const added = [...frameworkCrates, ...members.map(member => directory + '/' + member)].filter(member => !known.has(member));
  workspace.setMembers([...known, ...added]);
  fs.rmSync(manifest);
  fs.rmSync(path.join(projectRoot, 'Cargo.lock'), { force: true });
  return workspace.text();
}

/** 独立链接的库只需在根登记。已有继承声明和自定义依赖选项仍由消费者保留。 */
export function planLocalCargoDependency({ root, member, crate, rootText, memberText, crateText, additions = [],
  direct = true, referenced = false }) {
  if (!relativeInside(root, member) || !relativeInside(member, crate) || path.resolve(member) === path.resolve(crate)) {
    throw new Error('本地 crate 必须在工作区成员目录内');
  }
  const library = splitSections(crateText);
  if (library.some(s => s.header === 'workspace')) throw new Error('本地 crate 不应另建 [workspace]');
  const pkg = library.find(s => s.header === 'package');
  const name = pkg && assignments(pkg).find(item => item.key === 'name' && item.path.length === 1)?.value;
  if (typeof name !== 'string' || !/^[a-zA-Z0-9_-]+$/u.test(name)) throw new Error('本地 crate 的 package.name 无效');
  const workspace = new CargoWorkspace(rootText);
  const members = declaredMembers(workspace.sections);
  const relative = dir => path.relative(root, dir).split(path.sep).join('/');
  if (!members.includes(relative(member))) throw new Error('未登记的 Cargo 成员目录：' + relative(member));
  const location = relative(crate);
  const host = splitSections(memberText);
  const deps = host.find(section => section.header === 'dependencies');
  const matches = [];
  for (const section of host) {
    if (section.header === 'dependencies.' + name) throw new Error('不支持依赖子表：' + name);
    if (section !== deps) continue;
    for (const [index, line] of section.lines.entries()) {
      if (!line.trimStart().startsWith(name)) continue;
      const entry = parseAssignment(line);
      if (entry?.key === name) matches.push({ entry, index, line });
    }
  }
  if (matches.length > 1) throw new Error('需要唯一的 [dependencies] 项：' + name);
  const { entry, index, line } = matches[0] ?? {};
  const current = workspace.registry.get(name);
  if (workspace.section('workspace.dependencies.' + name) ||
      current !== undefined && (current.path !== location || current.package && current.package !== name)) {
    throw new Error('工作区路径与本地 crate 不符：' + name);
  }
  if (!entry) {
    if (!current && (direct || referenced)) workspace.register(name, { path: location }, location);
    if (direct) {
      if (!deps) throw new Error('缺少 [dependencies]：' + name);
      deps.lines.splice(1, 0, name + '.workspace = true');
    }
  } else if (entry.path.length === 2 && entry.path[1] === 'workspace' && entry.value === true ||
      entry.path.length === 1 && inherited(entry.value)) {
    if (!current) workspace.register(name, { path: location }, location);
  } else {
    const spec = entry.value;
    if (entry.path.length !== 1 || typeof spec?.path !== 'string' || path.resolve(member, spec.path) !== path.resolve(crate) ||
        Object.keys(spec).some(key => !['path', 'features', 'optional', 'default-features'].includes(key))) {
      throw new Error('本地依赖的名称或来源冲突：' + name);
    }
    const { path: local, features, optional, ...settings } = spec;
    const suffix = line.slice(readValue(line, line.indexOf('=') + 1).end);
    const standalone = !direct && Object.keys(spec).length === 1 && !suffix.trim();
    if (!standalone || referenced) workspace.register(name, registrySpec({ path: local, ...settings }, member, root), relative(member));
    const options = { workspace: true };
    if (features !== undefined) options.features = features;
    if (optional !== undefined) options.optional = optional;
    const value = Object.keys(options).length > 1 ? ' = ' + renderValue(options) : '.workspace = true';
    if (standalone) deps.lines.splice(index, 1);
    else deps.lines[index] = line.match(/^\s*/u)[0] + name + value + suffix;
  }
  for (const [key, spec] of additions) workspace.register(key, spec, location);
  if (!members.includes(location)) {
    // Only touch members. The general scaffold renderer also reformats other arrays in [workspace].
    const lines = workspace.section('workspace').lines;
    const start = lines.findIndex(line => /^\s*members\s*=\s*\[/u.test(line));
    if (start < 0) throw new Error('无法定位 Cargo workspace.members');
    const last = lines.findIndex((line, i) => i >= start && /\]\s*(?:#.*)?$/u.test(line));
    if (last < 0) throw new Error('无法定位 Cargo workspace.members 末尾');
    const value = JSON.stringify(location);
    if (last > start && /^\s*members\s*=\s*\[\s*(?:#.*)?$/u.test(lines[start])) {
      const at = /^\s*\]/u.test(lines[last]) && /,\s*$/u.test(lines[last - 1]) ? last : start + 1;
      lines.splice(at, 0, '  ' + value + ',');
    } else {
      lines[start] = lines[start].replace('[', '[' + value + ', ');
    }
  }
  return { name, rootText: renderSections(workspace.sections, rootText), memberText: renderSections(host, memberText) };
}

/** 仅处理指定表中的普通声明。保留行文本供调用方核对所有权，避免按名称误删别处的依赖。 */
export function cargoDeclarations(text, table, name) {
  return splitSections(text).filter(s => s.header === table).flatMap(s => s.lines.slice(1).flatMap(line => {
    if (!line.trimStart().startsWith(name)) return [];
    const entry = parseAssignment(line);
    return entry?.key === name ? [{ line, entry }] : [];
  }));
}

export function withoutCargoDeclaration(text, table, name, expected) {
  const sections = splitSections(text);
  const section = sections.find(s => s.header === table);
  const index = section?.lines.indexOf(expected) ?? -1;
  if (index < 1 || parseAssignment(expected)?.key !== name) throw new Error('Cargo 声明与登记不符：' + name);
  section.lines.splice(index, 1);
  return renderSections(sections, text);
}

/** 从显式成员中暂时排除候选项，仍有路径引用的 crate 会由 Cargo 自动发现。 */
export function withoutWorkspaceMembers(text, locations) {
  if (!locations.size) return text;
  const sections = splitSections(text);
  const workspace = sections.find(s => s.header === 'workspace');
  const members = declaredMembers(sections);
  const keep = members.filter(dir => !locations.has(dir));
  if (keep.length === members.length) return text;
  const start = workspace.lines.findIndex(line => /^\s*members\s*=\s*\[/u.test(line));
  const end = workspace.lines.findIndex((line, i) => i >= start && /\]\s*(?:#.*)?$/u.test(line));
  if (start < 0 || end < 0) throw new Error('无法定位 Cargo workspace.members');
  // Inline additions are prepended with a comma and a space. Keep all other formatting and comments.
  for (const dir of locations) {
    const prefix = workspace.lines[start].split('#', 1)[0];
    const item = JSON.stringify(dir) + ', ';
    if (prefix.includes(item)) workspace.lines[start] = workspace.lines[start].replace(item, '');
  }
  if (start !== end) {
    workspace.lines = workspace.lines.filter((line, i) => {
      if (i <= start || i >= end) return true;
      const item = /^\s*("[^"]+"|'[^']+')\s*,?\s*$/u.exec(line);
      return !item || !locations.has(readValue(item[1], 0).value);
    });
  }
  const result = renderSections(sections, text);
  if (!sameSpec(workspaceCargoMembers(result), keep)) throw new Error('无法安全移除非标准的 Cargo 成员声明');
  return result;
}

/** 只更新明确指定的本地库版本与继承的依赖。已有复杂声明不自动降级。 */
export function editLocalCargoPackage(text, { version, add = [], remove = [], addDev = [], removeDev = [] }) {
  const sections = splitSections(text);
  if (version !== undefined) {
    if (!/^(?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*)){2}$/u.test(version)) throw new Error('模块版本须为 x.y.z');
    const pkg = sections.find(s => s.header === 'package');
    const at = pkg?.lines.findIndex(line => /^\s*version\s*=\s*["']/u.test(line)) ?? -1;
    if (at < 0) throw new Error('模块缺少独立的 package.version');
    pkg.lines[at] = pkg.lines[at].replace(/["'][^"']*["']/u, JSON.stringify(version));
  }
  editInheritedDependencies(sections, text, 'dependencies', add, remove);
  editInheritedDependencies(sections, text, 'dev-dependencies', addDev, removeDev);
  return renderSections(sections, text);
}

function editInheritedDependencies(sections, text, header, add, remove) {
  if (!add.length && !remove.length) return;
  let table = sections.find(s => s.header === header);
  for (const key of new Set([...add, ...remove])) {
    if (!/^[A-Za-z0-9_-]+$/u.test(key) || add.includes(key) && remove.includes(key)) throw new Error('无效的依赖：' + key);
    const [declared] = cargoDeclarations(text, header, key);
    if (remove.includes(key)) {
      if (declared && declared.line.trim() !== key + '.workspace = true') throw new Error('拒绝移除自定义依赖：' + key);
      if (declared) table.lines.splice(table.lines.indexOf(declared.line), 1);
    } else if (!declared) {
      if (!table) {
        table = { header, lines: ['[' + header + ']', ''] };
        sections.push(table);
      }
      table.lines.splice(1, 0, key + '.workspace = true');
    }
  }
  if (table && remove.length && table.lines[0] === '[' + header + ']' && table.lines.slice(1).every(l => !l.trim())) {
    sections.splice(sections.indexOf(table), 1);
  }
}

/** 用 Cargo 自身确认根工作区可以加载；本机没有 Cargo 时跳过。 */
export function validateWorkspaceCargo(root) {
  const result = spawnSync('cargo', ['metadata', '--offline', '--no-deps', '--format-version', '1'], {
    cwd: root, encoding: 'utf8', timeout: 60_000, maxBuffer: 32 * 1024 * 1024,
  });
  if (result.error?.code === 'ENOENT') return false;
  if (result.status !== 0) throw new Error('Workspace Cargo 工作区无法加载：' + (result.error?.message ?? result.stderr.trim()));
  return true;
}
