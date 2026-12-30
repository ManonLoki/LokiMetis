#!/usr/bin/env node
/** 应用设备级 Cargo 配置，并在构建前核实实际工作区输出目录。 */
import { spawnSync } from "node:child_process";
import { lstatSync, realpathSync, statSync } from "node:fs";
import { userInfo } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const targetVariables = ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"];
const directoryVariables = [...targetVariables, "CARGO_BUILD_BUILD_DIR"];
const environmentKey = key => process.platform === "win32" ? key.toUpperCase() : key;

/** 判断候选路径是否落在同一目录或其后代中，路径可以分属不同 Windows 卷。 */
function isWithin(root, candidate) {
  const relative = path.relative(root, candidate);
  return relative !== ".." && !relative.startsWith(`..${path.sep}`) && !path.isAbsolute(relative);
}

/** 真实目录可能尚未创建，只解析已存在的祖先并保留待创建的路径部分。 */
function canonicalDirectory(directory) {
  if (typeof directory !== "string" || !path.isAbsolute(directory)) {
    throw new Error("Cargo must report an absolute output directory");
  }
  const missing = [];
  for (let current = path.resolve(directory); ; current = path.dirname(current)) {
    try {
      const canonical = realpathSync(current);
      if (!statSync(canonical).isDirectory()) throw new Error("Cargo output path is not a directory: " + directory);
      return path.join(canonical, ...missing.reverse());
    } catch (error) {
      if (error.code !== "ENOENT" || current === path.dirname(current)) throw error;
      if (lstatSync(current, { throwIfNoEntry: false })) throw error;
      missing.push(path.basename(current));
    }
  }
}

/** 使用只读、离线 metadata 查询实际 Cargo 的 target_directory。 */
function readMetadata(run, command, args, options) {
  const result = run(command, args, options);
  if (result.status !== 0) {
    const detail = result.error?.code ?? `exit ${result.status ?? "unknown"}`;
    throw new Error(`Cargo metadata could not resolve the device configuration (${detail})`);
  }
  try { return JSON.parse(result.stdout); }
  catch { throw new Error("Cargo metadata must return valid JSON"); }
}

/** 保留系统 Rust/Cargo/sccache 设置，同时让调用方继续使用自己的非 Rust 隔离设置。 */
function deviceEnvironment(host, child, home) {
  const environment = { ...host, ...child };
  const isRustSetting = name => /^(?:CARGO(?:_|$)|RUST(?:UP|C|DOC)(?:_|$)|RUSTFLAGS$|RUSTDOCFLAGS$|SCCACHE(?:_|$))/u.test(name);
  for (const key of Object.keys(environment)) {
    if (isRustSetting(environmentKey(key))) delete environment[key];
  }
  for (const [key, value] of Object.entries(host)) {
    const name = environmentKey(key);
    if (isRustSetting(name) && value !== undefined) environment[name] = value;
  }
  const profile = host[process.platform === "win32" ? "USERPROFILE" : "HOME"];
  for (const [key, folder] of [["CARGO_HOME", ".cargo"], ["RUSTUP_HOME", ".rustup"]]) {
    const configured = environment[key] && path.resolve(environment[key]);
    // An outer isolation layer can set both HOME and the corresponding tool's default home.
    const derivedFromProfile = profile && path.relative(home, path.resolve(profile)) && configured &&
      !path.relative(path.resolve(profile, folder), configured);
    environment[key] = configured && !derivedFromProfile ? configured : path.join(home, folder);
  }
  // Probe any requested directory overrides, including those introduced by the isolated environment.
  for (const [key, value] of Object.entries(child)) {
    const name = environmentKey(key);
    if (directoryVariables.includes(name) && typeof value === "string") environment[name] = value;
  }
  return environment;
}

/** 提取会影响 Cargo 清单、工具链和配置查找的参数。 */
function cargoInvocation(args) {
  const toolchain = args[0]?.startsWith("+") ? args[0] : undefined;
  let manifest;
  const configs = [];
  for (let index = toolchain ? 1 : 0; index < args.length && args[index] !== "--"; ++index) {
    const [name, value] = args[index].split(/=(.*)/su, 2);
    if (name === "--target-dir") throw new Error("Cargo --target-dir is forbidden; use the device-global target directory");
    if (name.startsWith("-C")) throw new Error("Specify the Cargo working directory with cwd");
    if (name !== "--config" && name !== "--manifest-path") continue;
    const argument = value ?? args[++index];
    if (!argument || argument.startsWith("--")) throw new Error("Cargo option requires a value: " + name);
    if (name === "--config") configs.push("--config", argument);
    else manifest = argument;
  }
  return { toolchain, manifest, configs };
}

function manifestIn(cwd, root) {
  for (let directory = cwd; ; directory = path.dirname(directory)) {
    const manifest = path.join(directory, "Cargo.toml");
    if (lstatSync(manifest, { throwIfNoEntry: false })) return manifest;
    if (directory === root) throw new Error("Cargo.toml was not found within the project");
  }
}

const rustArchitectures = { arm64: "aarch64", x64: "x86_64", ia32: "i686" };
const rustSystems = { darwin: "darwin", linux: "linux", win32: "windows" };

/** Validates `rustc -vV` output against the running host and returns its native target triple. */
export function hostTripleFrom(rustcOutput, { platform = process.platform, arch = process.arch } = {}) {
  const triple = /^host: ([a-z0-9_.-]+)\r?$/mu.exec(rustcOutput)?.[1];
  const architecture = rustArchitectures[arch];
  const system = rustSystems[platform];
  if (!triple || !architecture || !system || !triple.startsWith(architecture + "-") || !triple.split("-").includes(system)) {
    throw new Error("Rust 工具链宿主与本机系统或架构不一致：" + (triple ?? "未知"));
  }
  return triple;
}

/** Native target triple of the Rust toolchain used in `cwd`. */
export function rustHostTriple(cwd, { timeout = 30_000 } = {}) {
  const result = spawnSync("rustc", ["-vV"], { cwd, encoding: "utf8", timeout, windowsHide: true });
  if (result.error || result.status !== 0) {
    throw new Error("无法读取 Rust 宿主：" + (result.error?.message ?? result.stderr?.trim()));
  }
  return hostTripleFrom(result.stdout);
}

/** 校验执行位置与设备的有效 Cargo 设置，并返回供真实构建继承的环境。 */
export function prepareCargoBuild({
  projectRoot, manifestPath, buildDirectory = manifestPath ? path.dirname(manifestPath) : ".",
  locked = false, args = [], environment = process.env, hostEnvironment = process.env, run = spawnSync,
}) {
  const { toolchain, manifest: manifestArgument, configs } = cargoInvocation(args);
  const root = realpathSync(projectRoot);
  const cwd = realpathSync(path.resolve(root, buildDirectory));
  if (!isWithin(root, cwd)) throw new Error("Cargo build directory must belong to the project");
  const providedManifest = manifestPath && realpathSync(path.resolve(root, manifestPath));
  const invocationManifest = manifestArgument && realpathSync(path.resolve(cwd, manifestArgument));
  if (providedManifest && invocationManifest && path.relative(providedManifest, invocationManifest)) {
    throw new Error("Cargo --manifest-path differs from the build route manifest");
  }
  const manifest = providedManifest || invocationManifest || realpathSync(manifestIn(cwd, root));
  if (!isWithin(root, manifest) || path.basename(manifest) !== "Cargo.toml") {
    throw new Error("Cargo manifest and build directory must belong to the project");
  }
  const home = userInfo().homedir;
  const env = deviceEnvironment(hostEnvironment, environment, home);
  const probeEnv = { ...env, RUSTUP_AUTO_INSTALL: "0" };
  const globalEnv = { ...probeEnv };
  for (const key of directoryVariables) delete globalEnv[key];
  const probe = ["metadata", "--format-version", "1", "--no-deps", "--offline", "--manifest-path", manifest];
  if (locked) probe.push("--locked");
  const options = { cwd, env: probeEnv, encoding: "utf8", timeout: 30_000, maxBuffer: 32 * 1024 * 1024, windowsHide: true };

  // Cargo discovers config using cwd, while rustup may select a toolchain using the original cwd.
  const rustup = run("rustup", ["which", ...(toolchain ? ["--toolchain", toolchain.slice(1)] : []), "cargo"], options);
  const toolchainCargo = rustup.status === 0 ? rustup.stdout.trim() : "cargo";
  if (rustup.status === 0 && !path.isAbsolute(toolchainCargo)) throw new Error("rustup returned an invalid active Cargo path");
  const global = readMetadata(run, toolchainCargo, probe, { ...options, cwd: path.parse(cwd).root, env: globalEnv });
  const owner = canonicalDirectory(global.workspace_root);
  let targetDirectory = canonicalDirectory(global.target_directory);
  let buildDirectoryBaseline = global.build_directory;
  const defaultTarget = path.join(global.workspace_root, "target");
  if (!path.relative(defaultTarget, global.target_directory)) {
    // 宿主配置文件未声明 target-dir 时，严格读取宿主环境显式导出的绝对共享路径，不硬编码默认目录名。
    const hostDirs = deviceEnvironment(hostEnvironment, {}, home);
    const configured = hostDirs.CARGO_TARGET_DIR || hostDirs.CARGO_BUILD_TARGET_DIR;
    if (!configured || !path.isAbsolute(configured)) {
      throw new Error("Cargo requires a configured device-global target directory outside the project");
    }
    const hostGlobalEnv = { ...globalEnv };
    for (const key of directoryVariables) {
      if (typeof hostDirs[key] === "string" && hostDirs[key]) hostGlobalEnv[key] = hostDirs[key];
    }
    const hostGlobal = readMetadata(run, toolchainCargo, probe, { ...options, cwd: path.parse(cwd).root, env: hostGlobalEnv });
    targetDirectory = canonicalDirectory(hostGlobal.target_directory);
    buildDirectoryBaseline = hostGlobal.build_directory;
  }
  if (isWithin(root, targetDirectory) || isWithin(owner, targetDirectory)) {
    throw new Error("Cargo requires a configured device-global target directory outside the project");
  }
  if (buildDirectoryBaseline) {
    const canonicalBaselineBuild = canonicalDirectory(buildDirectoryBaseline);
    if (isWithin(root, canonicalBaselineBuild) || isWithin(owner, canonicalBaselineBuild)) {
      throw new Error("Cargo requires a configured device-global build directory outside the project");
    }
  }
  const actual = readMetadata(run, "cargo", [...(toolchain ? [toolchain] : []), ...configs, ...probe], options);
  const actualTarget = canonicalDirectory(actual.target_directory);
  if (path.relative(targetDirectory, actualTarget)) {
    throw new Error(`Cargo target_directory differs from the device-global configuration: ${actualTarget} (expected ${targetDirectory})`);
  }
  const actualBuild = actual.build_directory && canonicalDirectory(actual.build_directory);
  if (actualBuild && (!buildDirectoryBaseline || path.relative(canonicalDirectory(buildDirectoryBaseline), actualBuild))) {
    throw new Error(`Cargo build_directory differs from the device-global configuration: ${actualBuild}`);
  }
  if (!actualBuild && (buildDirectoryBaseline || env.CARGO_BUILD_BUILD_DIR)) {
    throw new Error("Cargo metadata did not report the configured build_directory");
  }
  // An explicitly inherited relative value must stay bound to the directory we just verified.
  for (const key of targetVariables) {
    if (env[key] && !path.isAbsolute(env[key])) env[key] = targetDirectory;
  }
  return { targetDirectory, environment: env };
}

/** 兼容仅查询目标目录的已有调用方。 */
export function resolveCargoDeviceTarget({ environment = process.env, hostEnvironment = environment, ...options }) {
  return prepareCargoBuild({ ...options, environment, hostEnvironment }).targetDirectory;
}

/** 查询 Cargo 输出路径，或为手动构建应用已校验的环境。 */
function main(args = process.argv.slice(2)) {
  const separator = args.indexOf("--");
  const child = separator < 0 ? [] : args.slice(separator + 1);
  if (separator >= 0 && !child.length) throw new Error("Provide a build command after --");
  const { values } = parseArgs({ args: separator < 0 ? args : args.slice(0, separator), options: {
    "project-root": { type: "string", default: "." }, manifest: { type: "string" },
    cwd: { type: "string" }, "command-cwd": { type: "string" }, locked: { type: "boolean", default: false },
  } });
  const projectRoot = path.resolve(values["project-root"]);
  const manifestPath = values.manifest;
  const buildDirectory = values.cwd ?? (manifestPath ? path.dirname(manifestPath) : ".");
  const [command, ...commandArgs] = child;
  const direct = command && /^cargo(?:\.exe)?$/iu.test(path.basename(command));
  const commandCwd = realpathSync(path.resolve(projectRoot, values["command-cwd"] ?? buildDirectory));
  if (!isWithin(realpathSync(projectRoot), commandCwd)) throw new Error("Command working directory must belong to the project");
  if (direct && path.relative(realpathSync(path.resolve(projectRoot, buildDirectory)), commandCwd)) {
    throw new Error("Cargo must run in the directory checked by the gate");
  }
  const { targetDirectory, environment } = prepareCargoBuild({
    projectRoot, manifestPath, buildDirectory, locked: values.locked,
    args: direct ? commandArgs : [],
  });
  if (!command) {
    process.stdout.write(`${JSON.stringify({ targetDirectory })}\n`);
    return;
  }
  const options = { cwd: commandCwd, env: environment, stdio: "inherit" };
  const windowsPnpm = process.platform === "win32" && command === "pnpm";
  if (windowsPnpm && commandArgs.some(arg => !/^[a-z0-9_:@=./-]+$/iu.test(arg))) {
    throw new Error("Invalid Windows pnpm argument");
  }
  const result = windowsPnpm
    ? spawnSync([command, ...commandArgs].join(" "), { ...options, shell: true })
    : spawnSync(command, commandArgs, options);
  if (result.error) throw result.error;
  process.exitCode = result.status ?? 1;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try { main(); }
  catch (error) { process.stderr.write(`${error.message}\n`); process.exitCode = 1; }
}
