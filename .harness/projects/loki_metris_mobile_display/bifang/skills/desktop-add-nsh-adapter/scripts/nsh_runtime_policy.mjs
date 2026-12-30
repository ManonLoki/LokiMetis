/** 初始化、开发、升级和交付共用的 NSH 版本及目标合同。 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

export const NSH_STABLE_VERSION = '0.11.1';
export const NSH_STABLE_REVISION = '9b9260cd8ce04e797729e424c6188f79715bce85';
export const NSH_OFFICIAL_GIT = 'https://github.com/longbridge/nsh.git';
export const NSH_CARGO_VERSION = '=' + NSH_STABLE_VERSION;
const NSH_REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index';

// 与固定提交的 crates/（含 gpui 工作区）一起更新。nsh- 前缀也可以由应用自己的 NSHM 使用。
const officialCrates = new Set([
  'nsh-base', 'nsh-bundler', 'nsh-cli', 'nsh-core', 'nsh-dev', 'nsh-engine', 'nsh-extra',
  'nsh-gpu', 'nsh-gpui-host', 'nsh-i18n', 'nsh-ios-app', 'nsh-ios-host', 'nsh-js',
  'nsh-linux-app', 'nsh-linux-host', 'nsh-macos-app', 'nsh-macos-host', 'nsh-macros', 'nsh-package',
  'nsh-platform-android', 'nsh-platform-apple', 'nsh-platform-gpui', 'nsh-platform-ios',
  'nsh-platform-linux', 'nsh-platform-macos', 'nsh-platform-tui', 'nsh-platform-web',
  'nsh-platform-windows', 'nsh-testing', 'nsh-tui-host', 'nsh-updater', 'nsh-windows-app', 'nsh-windows-host',
]);

/** Cargo metadata 的 name 是实际包名，rename 是依赖键。两处都不能用别名替换官方运行时。 */
export function isNshRuntimeDependency({ name, rename, source }) {
  return officialCrates.has(name) || officialCrates.has(rename) ||
    source?.split('?')[0] === 'git+' + NSH_OFFICIAL_GIT;
}

const NSH_CLI_VERSION = `nsh ${NSH_STABLE_VERSION} (${NSH_STABLE_REVISION.slice(0, 7)})`;
const NSH_RUNTIME_ERROR = `Harness NSH 仅支持官方 v${NSH_STABLE_VERSION}。请使用 crates.io 精确版本 ${NSH_CARGO_VERSION} 和 ${NSH_CLI_VERSION}，检查依赖来源与补丁覆盖。`;
/** 恢复深链接使用的固定 URL Scheme。 */
export const nshScheme = projectId => 'app-' + projectId.replaceAll('_', '-');

/** 从 nsh.json 和页面文件判断已启用的桌面附加能力，接入扫描与工程检查共用。 */
export function nshDesktopOptions(config, projectId, hasPage) {
  return [
    ['nsh.single-instance', config?.singleInstance === true],
    ['nsh.deep-link', Boolean(projectId) && Array.isArray(config?.schemes) && config.schemes.includes(nshScheme(projectId))],
    ['nsh.tray', config?.application?.quitMode === 'explicit'],
    ['nsh.about', hasPage('about.tsx')],
    ['nsh.sponsor', hasPage('sponsor.tsx')],
  ];
}

export const NSH_TARGETS = Object.freeze(['desktop', 'mobile', 'web', 'tui']);
const desktopPlatforms = Object.freeze(['windows', 'macos', 'linux']);
export const NSH_HOST_DESKTOP_PLATFORMS = Object.freeze({ win32: 'windows', darwin: 'macos', linux: 'linux' });
export const NSH_TARGET_PLATFORMS = Object.freeze({
  desktop: desktopPlatforms,
  mobile: Object.freeze(['android', 'ios']),
  web: Object.freeze(['web']),
  tui: desktopPlatforms,
});

/** 目标类别必须唯一且来自正式目标集合。 */
function validateNshTargets(targets) {
  if (!Array.isArray(targets) || !targets.length) throw new Error('NSH target selection missing');
  if (new Set(targets).size !== targets.length || targets.some(target => !NSH_TARGETS.includes(target))) throw new Error('invalid NSH targets');
}

/** 每个类别必须有具体平台，平台也必须归属于已选类别。 */
export function validateNshPlatforms(targets, platforms) {
  validateNshTargets(targets);
  const supported = new Set(targets.flatMap(target => NSH_TARGET_PLATFORMS[target]));
  if (!Array.isArray(platforms) || !platforms.length ||
      new Set(platforms).size !== platforms.length ||
      platforms.some(platform => !supported.has(platform)) ||
      targets.some(target => !NSH_TARGET_PLATFORMS[target].some(platform => platforms.includes(platform)))) {
    throw new Error('NSH targets and target-platforms mismatch');
  }
}

/** CLI 必须匹配发布标签的版本和短提交。 */
export function assertNshCliVersion(output) {
  if (output.trim() !== NSH_CLI_VERSION) throw new Error(`NSH CLI and Cargo runtime revision do not match. Expected ${NSH_CLI_VERSION}.`);
}

export function checkNshCli(cwd, { env = process.env, run = spawnSync } = {}) {
  const result = run('nsh', ['--version'], {
    cwd, env, encoding: 'utf8', timeout: 10_000, windowsHide: true,
  });
  if (result.status !== 0) throw new Error(result.error?.message ?? result.stderr?.trim() ?? 'NSH CLI failed to report its version');
  assertNshCliVersion(result.stdout);
}

/** NSH 在变量缺失时回退到应用内 target，仅向其进程传递 Cargo 已解析的全局目录。 */
export function nshCargoEnvironment(targetDirectory, environment = process.env) {
  return environment.CARGO_TARGET_DIR === targetDirectory ? environment : { ...environment, CARGO_TARGET_DIR: targetDirectory };
}

/** 为 iOS Rust runner 的 bindgen 提供与编译目标相同的 Xcode SDK。 */
export function nshIosEnvironment(command, environment, { host = process.platform, run = spawnSync } = {}) {
  if (host !== 'darwin' || !['run', 'test', 'package'].includes(command?.[0])) return environment;
  if (environment.BINDGEN_EXTRA_CLANG_ARGS !== undefined) return environment;
  const flags = command.includes('--') ? command.slice(0, command.indexOf('--')) : command;
  const index = flags.findIndex(arg => arg === '--target' || arg.startsWith('--target='));
  if (index < 0) return environment;
  const target = flags[index] === '--target' ? flags[index + 1] : flags[index].slice('--target='.length);
  if (!['ios', 'ios-simulator'].includes(target)) return environment;
  if (command[0] === 'package') return withIosSdk(environment, target === 'ios', run);

  // NSH resolves --device against simulators first, even when signing options are present.
  const simulator = withIosSdk(environment, false, run);
  const signedDevice = ['--device', '--sign', '--profile'].every(flag =>
    flags.some(arg => arg === flag || arg.startsWith(flag + '=')));
  return signedDevice ? withIosSdk(simulator, true, run) : simulator;
}

function withIosSdk(environment, device, run) {
  // The CLI selects the simulator target from its own binary architecture.
  const triples = device ? ['aarch64-apple-ios'] : ['aarch64-apple-ios-sim', 'x86_64-apple-ios'];
  const keys = triples.flatMap(triple => {
    const variable = 'BINDGEN_EXTRA_CLANG_ARGS_' + triple;
    const key = variable.replaceAll('-', '_');
    return environment[variable] === undefined && environment[key] === undefined ? [key] : [];
  });
  if (!keys.length) return environment;
  const sdk = device ? 'iphoneos' : 'iphonesimulator';
  const found = run('xcrun', ['--sdk', sdk, '--show-sdk-path'], { encoding: 'utf8', timeout: 10_000 });
  const sdkPath = found.stdout?.trim();
  if (found.status !== 0 || !sdkPath || !path.isAbsolute(sdkPath)) {
    throw new Error('无法定位 Xcode ' + sdk + ' SDK');
  }
  return { ...environment, ...Object.fromEntries(keys.map(key => [key, '-isysroot ' + JSON.stringify(sdkPath)])) };
}

/** 按 Cargo 的旧文件名优先规则读取同一目录的配置。 */
function cargoConfigIn(directory) {
  for (const name of ['config', 'config.toml']) {
    const file = path.join(directory, name);
    if (fs.existsSync(file)) return file;
  }
}

/** 读取 Cargo 配置和清单中的内联表。 */
function inlineCargoFields(value) {
  if (!value.startsWith('{') || !value.endsWith('}')) return null;
  return new Map(statements(value.slice(1, -1), ',').map(statement => {
    const equals = statement.indexOf('=');
    const keys = keyPath(statement.slice(0, equals).trim());
    if (equals < 0 || keys?.length !== 1) throw new Error('invalid Cargo inline config field');
    return [keys[0], statement.slice(equals + 1).trim()];
  }));
}

/** metadata --no-deps 只报告声明来源。另查项目和 Cargo 配置里的包替换，包括改名补丁。 */
function rejectRuntimeOverride(keys, value) {
  const index = keys[0] === 'patch' ? 2 : keys[0] === 'replace' ? 1 : 0;
  if (!index) return;
  if (keys.length <= index) {
    for (const [key, nested] of inlineCargoFields(value) ?? []) rejectRuntimeOverride([...keys, key], nested);
    return;
  }
  const name = keys[index].split('#').at(-1).split(':')[0];
  const alias = keys.length === index + 1 ? inlineCargoFields(value)?.get('package') :
    keys[index + 1] === 'package' ? value : undefined;
  if (officialCrates.has(name) || alias && officialCrates.has(stringValue(alias, 'package'))) throw new Error(NSH_RUNTIME_ERROR);
}

/** NSH 子进程会直接运行未传目标的 Cargo 命令，要求配置保留默认宿主。 */
export function assertNshDefaultCargoBuildTarget(directory, environment = process.env) {
  const message = 'NSH host builds require the default Cargo host target without build.target or CARGO_BUILD_TARGET overrides';
  if (environment.CARGO_BUILD_TARGET?.trim()) throw new Error(message);
  const seen = new Set();
  const visit = (file, optional = false) => {
    let source;
    try { source = fs.readFileSync(file, 'utf8'); }
    catch (error) {
      if (optional && error.code === 'ENOENT') return;
      throw error;
    }
    const identity = fs.realpathSync(file);
    if (seen.has(identity)) return;
    seen.add(identity);
    let section = [];
    for (const statement of statements(source)) {
      if (statement.startsWith('[')) {
        section = keyPath(statement.slice(1, -1));
        continue;
      }
      const equals = statement.indexOf('=');
      if (equals < 0 || !section) continue;
      const keys = keyPath(statement.slice(0, equals).trim());
      if (!keys) continue;
      const field = [...section, ...keys];
      const value = statement.slice(equals + 1).trim();
      rejectRuntimeOverride(field, value);
      if (equalPath(field, ['build', 'target']) || equalPath(field, ['build'])) {
        const target = field.length === 2 ? value : inlineCargoFields(value)?.get('target');
        if (target !== undefined && !/^\[\s*\]$/u.test(target)) throw new Error(message);
      }
      if (!equalPath(field, ['include']) || !value.startsWith('[') || !value.endsWith(']')) continue;
      for (const item of statements(value.slice(1, -1), ',')) {
        const fields = inlineCargoFields(item);
        const includeFile = stringValue(fields ? fields.get('path') : item, 'config include.path');
        visit(path.resolve(path.dirname(file), includeFile), fields?.get('optional') === 'true');
      }
    }
  };
  const global = cargoConfigIn(path.resolve(directory, environment.CARGO_HOME || path.join(os.userInfo().homedir, '.cargo')));
  if (global) visit(global);
  for (let current = directory; ; current = path.dirname(current)) {
    const local = cargoConfigIn(path.join(current, '.cargo'));
    if (local) visit(local);
    if (current === path.dirname(current)) break;
  }
}

/** 开发与目标测试只能在实际支持该桌面或终端目标的本机执行。 */
export function assertNshNativeDevelopmentTarget(selection, target, host = process.platform) {
  const current = NSH_HOST_DESKTOP_PLATFORMS[host];
  const capability = target === 'tui' ? 'tui' : 'desktop';
  if (!current || ![capability, current].includes(target) ||
      !selection['nsh-targets'].includes(capability) || !selection['target-platforms'].includes(current)) {
    throw new Error(`NSH ${target} requires a selected native host platform`);
  }
}

/** 检查 Cargo 实际报告的成员和直接依赖，包括改名、开发和目标特定依赖。 */
export function assertNshCargoRuntime(root, metadata) {
  const facts = metadata.metadata?.['bifang-harness'];
  if (path.resolve(metadata.workspace_root) !== root ||
      !Array.isArray(facts?.interfaces) || facts.interfaces.length !== 1 ||
      facts.interfaces[0] !== 'nsh' || Object.hasOwn(facts, 'gui-framework')) {
    throw new Error('requires NSH workspace with interfaces = ["nsh"]');
  }
  validateNshPlatforms(facts['nsh-targets'], facts['target-platforms']);
  const id = facts['project-id'];
  if (typeof id !== 'string' || !/^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$/u.test(id)) throw new Error('invalid project-id');
  const name = id + '_nsh';
  const workspace = metadata.packages.filter(pkg => metadata.workspace_members.includes(pkg.id));
  const app = workspace.find(pkg => pkg.name === name &&
    [root, path.join(root, name)].includes(path.dirname(pkg.manifest_path)));
  if (!app) throw new Error('NSH member missing');
  const dependencies = workspace.flatMap(pkg => pkg.dependencies).filter(isNshRuntimeDependency);
  if (!app.dependencies.some(dep => dep.name === 'nsh-core' && !dep.kind && !dep.optional && !dep.target) ||
      dependencies.some(dep => (officialCrates.has(dep.rename) && dep.rename !== dep.name) ||
        dep.path || dep.source !== NSH_REGISTRY || dep.req !== NSH_CARGO_VERSION)) {
    throw new Error(NSH_RUNTIME_ERROR);
  }
  return app;
}

/**
 * Monorepo Workspace 的成员没有自己的 Cargo 工作区，由根工作区统一登记。
 * 按项目目录取出 [workspace.metadata.bifang-harness.projects.<目录>] 与目录内成员，
 * 使调用方得到与独立工作区相同的视图；原工作区根保留在 cargo_workspace_root。
 */
export function projectCargoView(root, metadata) {
  const workspaceRoot = path.resolve(metadata.workspace_root);
  if (workspaceRoot === root) return metadata;
  const directory = path.relative(workspaceRoot, root);
  const facts = metadata.metadata?.['bifang-harness']?.projects?.[directory];
  if (!directory || directory.startsWith('..') || path.isAbsolute(directory) || directory.includes(path.sep) || !facts) {
    return metadata;
  }
  const inside = id => path.resolve(metadata.packages.find(pkg => pkg.id === id)?.manifest_path ?? '/').startsWith(root + path.sep);
  return { ...metadata, workspace_root: root, cargo_workspace_root: workspaceRoot,
    workspace_members: metadata.workspace_members.filter(inside),
    metadata: { ...metadata.metadata, 'bifang-harness': facts } };
}

/** 项目自己的 Cargo.toml，或 Monorepo Workspace 根 Cargo.toml 中本项目的元数据表。 */
export function nshCargoManifest(root) {
  const own = path.join(root, 'Cargo.toml');
  if (fs.lstatSync(own, { throwIfNoEntry: false })?.isFile()) {
    return { file: own, metadata: ['workspace', 'metadata', 'bifang-harness'] };
  }
  const shared = path.join(path.dirname(root), 'Cargo.toml');
  if (fs.lstatSync(shared, { throwIfNoEntry: false })?.isFile()) {
    return { file: shared, metadata: ['workspace', 'metadata', 'bifang-harness', 'projects', path.basename(root)] };
  }
  throw new Error('NSH 项目缺少普通 Cargo.toml');
}

/** 只读查询 Cargo 实际使用的工作区。 */
export function readNshCargoMetadata(root, { environment = process.env, run = spawnSync } = {}) {
  const result = run('cargo', ['metadata', '--offline', '--no-deps', '--format-version', '1'], {
    cwd: root, env: environment, encoding: 'utf8', timeout: 30_000, maxBuffer: 16 * 1024 * 1024, windowsHide: true,
  });
  if (result.status !== 0) throw new Error(`Cargo metadata failed: ${result.error?.message ?? result.stderr.trim()}`);
  return projectCargoView(root, JSON.parse(result.stdout));
}

/** 只读确认本地 Cargo 元数据并定位 Mixed 成员。 */
export function readNshCargoApp(root) {
  return assertNshCargoRuntime(root, readNshCargoMetadata(root));
}

/** 当前模板的 Mixed 入口由同一应用目录中的 nsh.json 和 App.tsx 构成。 */
export function readNshMixedConfig(directory) {
  const configFile = path.join(directory, 'nsh.json');
  if (!fs.lstatSync(directory, { throwIfNoEntry: false })?.isDirectory() ||
      !fs.lstatSync(configFile, { throwIfNoEntry: false })?.isFile()) {
    throw new Error('NSH config 必须是应用目录中的普通文件');
  }
  const config = JSON.parse(fs.readFileSync(configFile, 'utf8'));
  if (config?.rust !== '.' || Object.hasOwn(config, 'root')) throw new Error('NSH Mixed/Rust 入口无效');
  if (!fs.lstatSync(path.join(directory, 'App.tsx'), { throwIfNoEntry: false })?.isFile()) {
    throw new Error('NSH Mixed TSX 入口 App.tsx 缺失或不是普通文件');
  }
  return config;
}

/** 以字符串和数组边界分句，防止注释、多行文本伪装成接口元数据。 */
export function statements(source, delimiter = "\n") {
  const result = [];
  let current = "";
  let quote = null;
  let triple = false;
  let escaped = false;
  let depth = 0;
  for (let index = 0; index < source.length; index += 1) {
    const character = source[index];
    if (quote !== null) {
      current += character;
      if (quote === '"' && escaped) escaped = false;
      else if (quote === '"' && character === "\\") escaped = true;
      else if (character === quote && (!triple || source.slice(index, index + 3) === quote.repeat(3))) {
        if (triple) { current += quote.repeat(2); index += 2; }
        quote = null;
      }
      continue;
    }
    if (character === '"' || character === "'") {
      quote = character;
      triple = source.slice(index, index + 3) === character.repeat(3);
      current += triple ? character.repeat(3) : character;
      if (triple) index += 2;
    } else if (character === "#") {
      while (index + 1 < source.length && source[index + 1] !== "\n") index += 1;
    } else if (character === delimiter && depth === 0) {
      if (current.trim()) result.push(current.trim());
      current = "";
    } else {
      if (character === "[" || character === "{") depth += 1;
      if (character === "]" || character === "}") depth -= 1;
      current += character;
    }
  }
  if (quote !== null || depth !== 0) throw new Error("Cargo 接口元数据包含未结束的字符串或数组");
  if (current.trim()) result.push(current.trim());
  return result;
}

/** 支持 Cargo 常见裸键与引号键，未知键语法不猜测。 */
export function keyPath(value) {
  const parts = [];
  let remaining = value.trim();
  while (remaining) {
    const matched = /^(?:([A-Za-z0-9_-]+)|'([^']*)'|("(?:[^"\\]|\\.)*"))\s*/u.exec(remaining);
    if (!matched) return null;
    let part;
    try { part = matched[1] ?? matched[2] ?? JSON.parse(matched[3]); }
    catch { return null; }
    parts.push(part);
    remaining = remaining.slice(matched[0].length);
    if (!remaining) return parts;
    if (!remaining.startsWith(".")) return null;
    remaining = remaining.slice(1).trimStart();
    if (!remaining) return null;
  }
  return null;
}

export function equalPath(left, right) {
  return left?.length === right.length && left.every((value, index) => value === right[index]);
}

/** 受管 Cargo 字段只接受明确的字符串值。 */
export function stringValue(value, label) {
  if (/^'[^'\r\n]*'$/u.test(value)) return value.slice(1, -1);
  try {
    const parsed = JSON.parse(value);
    if (typeof parsed === "string") return parsed;
  } catch { /* 下方统一报告受管字段类型错误。 */ }
  throw new Error(`Cargo ${label} 必须是字符串`);
}

/** 读取工作区依赖的固定字段，覆盖内联表、子表、点分键和包别名。 */
export function readNshWorkspaceDependencies(source) {
  const dependencies = new Map();
  const pinFields = new Set(["package", "version", "git", "rev", "branch", "tag", "path", "registry", "registry-index"]);
  const record = (key, field, value) => {
    if (!pinFields.has(field)) return;
    if (!dependencies.has(key)) dependencies.set(key, new Map());
    const fields = dependencies.get(key);
    if (fields.has(field)) throw new Error(`Cargo 依赖 ${key} 重复声明 ${field}`);
    fields.set(field, stringValue(value.trim(), field));
  };

  let section = [];
  for (const statement of statements(source)) {
    if (statement.startsWith("[")) {
      const array = statement.startsWith("[[");
      section = keyPath(statement.slice(array ? 2 : 1, array ? -2 : -1));
      continue;
    }
    const separator = statement.indexOf("=");
    if (separator < 0) continue;
    const keys = keyPath(statement.slice(0, separator));
    if (!section || !keys) continue;
    const fullPath = [...section, ...keys];
    const value = statement.slice(separator + 1).trim();
    rejectRuntimeOverride(fullPath, value);
    if (!equalPath(fullPath.slice(0, 2), ["workspace", "dependencies"])) continue;
    const [, , key, field] = fullPath;
    if (fullPath.length === 4) record(key, field, value);
    if (fullPath.length !== 3) continue;
    if (!dependencies.has(key)) dependencies.set(key, new Map());
    if (value.startsWith('"') || value.startsWith("'")) record(key, 'version', value);
    if (!(value.startsWith("{") && value.endsWith("}"))) continue;
    for (const item of statements(value.slice(1, -1), ",")) {
      const equals = item.indexOf("=");
      if (equals < 0) continue;
      const fieldPath = keyPath(item.slice(0, equals));
      if (fieldPath?.length === 1) record(key, fieldPath[0], item.slice(equals + 1));
    }
  }
  return new Map([...dependencies].filter(([key, fields]) => isNshRuntimeDependency({
    name: fields.get("package") ?? key, rename: key,
    source: fields.has("git") ? "git+" + fields.get("git") : undefined,
  })));
}

/** 根清单必须声明 nsh-core；所有 NSH 工作区依赖都使用唯一正式版本。 */
export function assertNshWorkspacePin(source) {
  const declarations = readNshWorkspaceDependencies(source);
  if (!declarations.has("nsh-core") || [...declarations].some(([key, fields]) =>
    (officialCrates.has(key) && fields.has("package") && fields.get("package") !== key) ||
    fields.get("version") !== NSH_CARGO_VERSION ||
    ["git", "rev", "branch", "tag", "path", "registry", "registry-index"].some(field => fields.has(field)))) {
    throw new Error(NSH_RUNTIME_ERROR);
  }
}
