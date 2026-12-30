import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { monorepoProjectWorkspace, projectFromStateDirectory, projectStateDirectory, projectStatePath } from './lifecycle-io.mjs';

export const releaseStages = ['test', 'beta', 'release'];
export const stages = ['dev', ...releaseStages];
export const stageConfigPath = '.harness/stages.json';
export const stageRunnerName = 'stage-runner.mjs';

export function stageEnvironment(stage, extra) {
  if (!stages.includes(stage)) throw new Error('无效的 Harness 阶段：' + stage);
  const env = { ...process.env, ...extra, BIFANG_STAGE: stage };
  // Each test command starts its own runner, including when called from a Node test.
  if (stage === 'test') delete env.NODE_TEST_CONTEXT;
  return env;
}

const require = createRequire(import.meta.url);
export const cargoBuildResource = 'scripts/cargo_device_config.mjs';

function cargoArguments(args, passthrough) {
  const separator = args.indexOf('--');
  if (passthrough) return separator < 0 ? [] : args.slice(separator + 1);
  return separator < 0 ? args : args.slice(0, separator);
}

function packageManagerName(command) {
  return /^(npm|npx|pnpm)(?:\.(?:com|exe|bat|cmd))?$/iu.exec(command)?.[1].toLowerCase();
}

const packageDirectoryOptions = new Set(['--dir', '-C', '--prefix', '--workspace', '-w', '--filter', '-F']);
const packageValueOptions = new Set([...packageDirectoryOptions, '--package', '-p', '--config', '--userconfig', '--registry']);
const packageScopeOptions = new Set([...packageDirectoryOptions, '--workspace-root', '--workspaces', '--recursive', '-r', '--global', '-g']);

function packageOperand(args, start) {
  let index = start;
  while (index < args.length && args[index].startsWith('-')) {
    if (args[index] === '--') return index + 1;
    index += packageValueOptions.has(args[index]) ? 2 : 1;
  }
  return index;
}

function nshPackageDirectory(root) {
  const candidates = [root, ...fs.readdirSync(root, { withFileTypes: true })
    .filter(entry => entry.isDirectory() && !entry.name.startsWith('.') && entry.name !== 'node_modules')
    .map(entry => path.join(root, entry.name))].filter(directory =>
    fs.lstatSync(path.join(directory, 'nsh.json'), { throwIfNoEntry: false })?.isFile() &&
    fs.lstatSync(path.join(directory, 'Cargo.toml'), { throwIfNoEntry: false })?.isFile());
  if (candidates.length !== 1) throw new Error('NSH 打包需要定位唯一的应用 Cargo.toml：' + root);
  return candidates[0];
}

function cargoRouteConfiguration(route) {
  if (!Object.hasOwn(route, 'cargo')) return;
  const { cargo } = route;
  const relative = value => typeof value === 'string' && value.trim().length > 0 &&
    !path.posix.isAbsolute(value) && !/[\\:\u0000-\u001f]/u.test(value);
  if (!cargo || typeof cargo !== 'object' || Array.isArray(cargo) ||
      Object.keys(cargo).some(key => key !== 'manifestPath' && key !== 'buildDirectory') ||
      !relative(cargo.manifestPath) || path.posix.basename(cargo.manifestPath) !== 'Cargo.toml' ||
      (Object.hasOwn(cargo, 'buildDirectory') && !relative(cargo.buildDirectory))) {
    throw new Error('Rust 构建入口的 cargo 需要相对于项目根的 manifestPath 和可选的 buildDirectory');
  }
  return cargo;
}

function cargoBuildRoute(route, cwd, projectRoot) {
  const cargo = cargoRouteConfiguration(route);
  const direct = /^cargo(?:\.exe)?$/iu.test(path.basename(route.command));
  const manager = packageManagerName(route.command);
  const actionIndex = manager ? packageOperand(route.args, 0) : 0;
  const action = route.args[actionIndex];
  const wrapped = manager && manager !== 'npx' && ['run', 'run-script', 'exec', 'dlx'].includes(action);
  const tool = wrapped ? packageOperand(route.args, actionIndex + 1) : actionIndex;
  const script = route.args[tool];
  const packageTool = wrapped || manager === 'npx' || manager === 'pnpm';
  const invokesTauri = packageTool &&
    /^(?:tauri|@tauri-apps\/cli(?:@[^\s]+)?)$/u.test(script);
  const tauri = route.capability === 'tauri.package' || route.id === 'tauri' ||
    /^tauri(?:\.exe)?$/iu.test(route.command) || invokesTauri;
  const nshPackage = route.capability === 'nsh.package';
  const nshExecutable = /^nsh(?:\.exe)?$/iu;
  const invokesNsh = packageTool && nshExecutable.test(script);
  const nsh = invokesNsh || nshExecutable.test(path.basename(route.command)) ||
    route.capability === 'nsh.adapter' || route.id === 'nsh' || route.id?.startsWith('nsh-');
  const nshChecker = route.args.some(arg => /(?:^|[/\\])(?:check_nsh_toolchain|run_scoped_tests)\.mjs$/u.test(arg));
  if (!(direct || tauri || nshPackage || nsh || nshChecker || route.reporter === 'cargo' || cargo)) return;

  if (!cargo && manager && (invokesTauri || invokesNsh || nshPackage) && route.args.slice(0, tool).some(arg =>
    packageScopeOptions.has(arg.split('=', 1)[0]) || /^-[CFw]./u.test(arg))) {
    throw new Error('改变包管理器工作范围的 Rust 命令需要声明 cargo.manifestPath 和实际构建目录');
  }
  const separatesNpmScript = manager === 'npm' && (action === 'run' || action === 'run-script') && route.args[tool + 1] === '--';
  const toolArgs = invokesTauri ? route.args.slice(separatesNpmScript ? tool + 2 : tool + 1) : route.args;
  const args = direct ? cargoArguments(route.args, false) : tauri ? cargoArguments(toolArgs, true) : [];
  // NSH can otherwise choose its own target directory when Cargo's setting comes from config.toml alone.
  const forwardTarget = !direct && (nshPackage || nsh || nshChecker);
  if (cargo) {
    const { manifestPath, buildDirectory } = cargo;
    return { manifestPath: path.resolve(projectRoot, manifestPath), args, forwardTarget,
      buildDirectory: path.resolve(projectRoot, buildDirectory ?? path.dirname(manifestPath)) };
  }
  if (!direct) {
    let native;
    if (tauri) native = path.join(cwd, 'src-tauri');
    else if (nshPackage || (nshChecker && route.args.includes('package'))) native = nshPackageDirectory(projectRoot);
    if (native) {
      const customNshPackage = nshPackage && manager === 'pnpm' && action === 'run' && script?.startsWith('package:');
      return { manifestPath: path.join(native, 'Cargo.toml'), buildDirectory: customNshPackage ? cwd : native, args, forwardTarget };
    }
  }
  return { buildDirectory: cwd, args, forwardTarget };
}

function loadCargoBuildGate(file) {
  if (!file || !fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()) return;
  const { prepareCargoBuild } = require(file);
  if (typeof prepareCargoBuild === 'function') return prepareCargoBuild;
}

function stageCargoEnvironment(route, cwd, projectRoot, cargoConfigFile, cargoConfigCandidate, environment) {
  const cargo = cargoBuildRoute(route, cwd, projectRoot);
  if (!cargo) return environment;

  const managed = projectStatePath(projectRoot, 'bifang/skills/bifang-rust-core/' + cargoBuildResource);
  const prepareCargoBuild = loadCargoBuildGate(managed) ?? loadCargoBuildGate(cargoConfigCandidate) ??
    loadCargoBuildGate(typeof cargoConfigFile === 'function' ? cargoConfigFile() : cargoConfigFile);
  if (!prepareCargoBuild) {
    throw new Error('Rust 构建需要支持全局 Cargo 配置门禁的 rust.core，请运行 packs sync --pack rust 或更新项目受管层');
  }

  const root = monorepoProjectWorkspace(projectRoot) ?? projectRoot;
  const { forwardTarget, ...build } = cargo;
  const prepared = prepareCargoBuild({ ...build, projectRoot: root, environment });
  return forwardTarget ? { ...prepared.environment, CARGO_TARGET_DIR: prepared.targetDirectory } : prepared.environment;
}

function windowsEnvironmentValue(env, name) {
  const key = Object.keys(env).sort().find(key => key.toUpperCase() === name);
  return env[key];
}

function windowsPackageCommand(command, cwd, env) {
  const extensions = (windowsEnvironmentValue(env, 'PATHEXT') || '.COM;.EXE;.BAT;.CMD').split(';');
  const names = path.extname(command) ? [command]
    : extensions.filter(ext => /^\.(?:com|exe|bat|cmd)$/iu.test(ext)).map(ext => command + ext);
  const directories = (windowsEnvironmentValue(env, 'PATH') ?? '').split(path.delimiter).filter(Boolean);
  if (windowsEnvironmentValue(env, 'NODEFAULTCURRENTDIRECTORYINEXEPATH') === undefined) directories.unshift(cwd);
  for (const directory of directories) {
    for (const name of names) {
      const file = path.resolve(cwd, directory.replace(/^"(.*)"$/u, '$1'), name);
      if (fs.statSync(file, { throwIfNoEntry: false })?.isFile()) return file;
    }
  }
}

export function spawnStage(route, cwd, stage, extra, { projectRoot = cwd, cargoConfigFile, cargoConfigCandidate, ...options } = {}) {
  const { command, args } = route;
  const env = stageCargoEnvironment(route, cwd, projectRoot, cargoConfigFile, cargoConfigCandidate, stageEnvironment(stage, extra));
  const settings = { ...options, cwd, env };
  if (process.platform !== 'win32' || !packageManagerName(command)) {
    return spawnSync(command, args, settings);
  }
  const executable = windowsPackageCommand(command, cwd, env);
  if (!executable) {
    return { status: null, error: Object.assign(new Error('找不到 Windows 命令：' + command), { code: 'ENOENT' }) };
  }
  if (!/\.(?:bat|cmd)$/iu.test(executable)) return spawnSync(executable, args, settings);
  const words = [executable, ...args];
  // Keep arguments literal across cmd.exe's batch parsing and the shim's argv forwarding.
  if (words.some(word => /["%!\u0000-\u001f]/u.test(word))) throw new Error('Windows ' + command + ' 入口参数无效');
  const invocation = '"' + words.map(word => '"' + word.replace(/(\\+)$/u, '$1$1') + '"').join(' ') + '"';
  return spawnSync(windowsEnvironmentValue(env, 'COMSPEC') || 'cmd.exe', ['/d', '/s', '/v:off', '/c', invocation], {
    ...settings, shell: false, windowsVerbatimArguments: true,
  });
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url) {
  try {
    const root = process.argv[2] ? path.resolve(process.argv[2]) : projectFromStateDirectory(path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..'));
    if (!root) throw new Error('无法定位受管阶段脚本的成员');
    const created = projectStatePath(root, 'creation.json');
    const reports = fs.lstatSync(created, { throwIfNoEntry: false })?.isFile()
      ? JSON.parse(fs.readFileSync(created, 'utf8')).verified : [];
    const file = projectStatePath(root, 'bifang/skills/bifang-qa/scripts/acceptance.mjs');
    if (!fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()) throw new Error('成员缺少 qa.verify，请先升级受管层');
    const { createAcceptance } = await import(pathToFileURL(file));
    const qa = createAcceptance({ projectStateDirectory, spawnStage });
    process.stdout.write(JSON.stringify(qa.testProjectUnits(root, reports), null, 2) + '\n');
  } catch (error) {
    process.stderr.write('bifang-test: ' + error.message + '\n');
    process.exitCode = 1;
  }
}
