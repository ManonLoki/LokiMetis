import fs from 'node:fs';
import path from 'node:path';
import { constants } from 'node:os';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { memberStateRelative, ordinaryPath, projectStateDirectory } from './lifecycle-io.mjs';
import { spawnStage, stageRunnerName } from './stage-runner.mjs';
import { inspectFramework, requireFrameworkPaths } from './workspace-framework.mjs';

export const workspaceManifest = 'workspace.json';
const projectId = /^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$/u;
const routeId = /^[a-z][a-z0-9-]*$/u;
const executable = /^[a-z0-9][a-z0-9._-]*$/iu;
const text = value => typeof value === 'string' && value.trim().length > 0;
const safePart = part => text(part) && part !== '.' && part !== '..' && !/[\\/:*?"<>|\u0000-\u001f]/u.test(part);
const reservedDirectories = new Set(['framework', '.git', '.harness', 'agents.md', 'package.json', workspaceManifest]);
const backendStages = new Set(['dev', 'test', 'beta', 'release']);
const loopbackHosts = new Set(['localhost', '127.0.0.1', '[::1]']);
const envVariable = /^[A-Z][A-Z0-9_]*$/u;
const envMap = value => value === undefined || (value && typeof value === 'object' && !Array.isArray(value) &&
  Object.entries(value).every(([name, text]) => envVariable.test(name) && typeof text === 'string' && !text.includes('\0')));

/** 入口登记时由能力包声明：env 始终注入，debugEnv 仅在 debug 模式注入且宿主环境已设置时保留宿主值。 */
function developmentEnvFor(entry, mode) {
  const debug = mode === 'debug' ? Object.entries(entry.debugEnv ?? {}).map(([key, value]) => [key, process.env[key] ?? value]) : [];
  return { ...entry.env, ...Object.fromEntries(debug) };
}

function validateWorkspaceBackend(backend, ids) {
  if (backend === undefined) return;
  if (!backend || typeof backend !== 'object' || Array.isArray(backend)) {
    throw new Error(workspaceManifest + ' 的 backend 应为对象');
  }
  for (const key of Object.keys(backend)) {
    if (!['member', 'baseUrls'].includes(key)) throw new Error(workspaceManifest + ' 的 backend 包含未知字段：' + key);
  }
  if (backend.member !== undefined && (typeof backend.member !== 'string' || !ids.has(backend.member))) {
    throw new Error(workspaceManifest + ' 的 backend.member 应指向已登记子项目：' + backend.member);
  }
  if (backend.baseUrls !== undefined) {
    if (!backend.baseUrls || typeof backend.baseUrls !== 'object' || Array.isArray(backend.baseUrls)) {
      throw new Error(workspaceManifest + ' 的 backend.baseUrls 应为对象');
    }
    for (const [stage, value] of Object.entries(backend.baseUrls)) {
      if (!backendStages.has(stage)) throw new Error(workspaceManifest + ' 的 backend.baseUrls 包含未知阶段：' + stage);
      const valid = typeof value === 'string' && /^https?:\/\//iu.test(value) && !/[\s\u0000-\u001f\u007f"'#?*\\]/u.test(value);
      const url = valid && URL.canParse(value) ? new URL(value) : null;
      const host = url?.hostname.replace(/\.+$/u, '');
      if (!url || url.username || url.password || !/^(?:[a-z0-9.-]+|\[[a-f0-9:]+\])$/iu.test(host) || url.port === '0' ||
          ((stage === 'beta' || stage === 'release') && url.protocol !== 'https:' && !loopbackHosts.has(host))) {
        throw new Error(workspaceManifest + ' 的 backend.baseUrls.' + stage + ' 地址无效');
      }
    }
  }
}

function projectDirectory(value) {
  return typeof value === 'string' && value.length <= 48 && projectId.test(value);
}

function routeDirectory(value) {
  return value === '.' || (typeof value === 'string' && value.split('/').every(safePart));
}

export function validateWorkspace(manifest) {
  if (manifest?.schemaVersion !== 1 || !text(manifest.name) || !Array.isArray(manifest.projects) ||
      (manifest.framework !== undefined && manifest.framework !== 'framework') ||
      (manifest.repository !== undefined && manifest.repository !== 'monorepo')) {
    throw new Error(workspaceManifest + ' 应声明版本 1、名称和项目清单');
  }
  const ids = new Set();
  const directories = new Set();
  for (const project of manifest.projects) {
    const directory = typeof project?.directory === 'string' ? project.directory.toLowerCase() : '';
    if (!projectDirectory(project?.id) || !safePart(project.directory) || ids.has(project.id) ||
        reservedDirectories.has(directory) || directories.has(directory) ||
        (manifest.repository === 'monorepo' && ['docs', '.gitignore'].includes(directory)) ||
        !text(project.name) || !text(project.purpose) || !Array.isArray(project.technologies) ||
        !project.technologies.every(text) || !Array.isArray(project.development)) {
      throw new Error(workspaceManifest + ' 中的项目条目无效或重复：' + project?.id);
    }
    if (project.stateDirectory !== undefined && (manifest.repository !== 'monorepo' || project.stateDirectory !== memberStateRelative(project.id))) {
      throw new Error('无效的成员 stateDirectory：' + project.id);
    }
    ids.add(project.id);
    directories.add(directory);
    const entries = new Set();
    let hasDefault = false;
    for (const entry of project.development) {
      if (typeof entry?.id !== 'string' || !routeId.test(entry.id) || entries.has(entry.id) ||
          !routeDirectory(entry.cwd) || typeof entry.command !== 'string' || !executable.test(entry.command) ||
          !Array.isArray(entry.args) || !entry.args.every(arg => typeof arg === 'string' && !arg.includes('\0')) ||
          (entry.default !== undefined && typeof entry.default !== 'boolean') || (entry.default && hasDefault) ||
          (entry.forwardArgs !== undefined && typeof entry.forwardArgs !== 'boolean') || !envMap(entry.env) || !envMap(entry.debugEnv)) {
        throw new Error(project.id + ' 的开发入口无效或重复：' + entry?.id);
      }
      entries.add(entry.id);
      hasDefault ||= entry.default === true;
    }
  }
  validateWorkspaceBackend(manifest.backend, ids);
  return manifest;
}

export function readWorkspace(root) {
  const file = path.join(root, workspaceManifest);
  if (!fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()) {
    throw new Error('需要普通的 Workspace 清单：' + file);
  }
  const bytes = fs.readFileSync(file);
  return { file, bytes, manifest: validateWorkspace(JSON.parse(bytes.toString('utf8'))) };
}

function workingDirectory(root, project, entry) {
  let cwd = root;
  for (const part of [project.directory, ...(entry.cwd === '.' ? [] : entry.cwd.split('/'))]) {
    cwd = path.join(cwd, part);
    if (!fs.lstatSync(cwd, { throwIfNoEntry: false })?.isDirectory()) {
      throw new Error('开发目录不存在或不是普通目录：' + cwd);
    }
  }
  return cwd;
}

export function resolveWorkspaceProjects(root, ids, { projects } = readWorkspace(root).manifest) {
  if (!Array.isArray(ids) || !ids.length || new Set(ids).size !== ids.length) {
    throw new Error('请指定一个或多个不同的 --project <项目 ID>');
  }
  return ids.map(id => {
    const member = projects.find(project => project.id === id);
    if (!member) throw new Error('未登记子项目：' + id);
    return { ...member, root: workingDirectory(root, member, { cwd: '.' }) };
  });
}

function listProjects(projects) {
  if (!projects.length) return 'Workspace 尚未添加子项目。';
  return projects.map(project => project.directory + '/  ' + project.name +
    (project.id === project.directory ? '' : ' (' + project.id + ')') + '\n' +
    '  用途 ' + project.purpose + '\n' +
    '  技术 ' + (project.technologies.join(' / ') || '待核对') + '\n' +
    '  开发入口 ' + (project.development.map(entry => entry.id).join('、') || '待登记')).join('\n\n');
}

function launch(cwd, entry, stage, env, projectRoot = cwd) {
  const result = spawnStage(entry, cwd, stage, env, { stdio: 'inherit', projectRoot });
  if (result.error) throw new Error('启动 ' + entry.command + ' 失败：' + result.error.message);
  return result.status ?? (result.signal ? 128 + constants.signals[result.signal] : 1);
}

function run(root, [mode, id, route, ...extra]) {
  if (!['list', 'dev', 'debug', 'test'].includes(mode) || (extra.length && extra[0] !== '--') ||
      (mode === 'list' && id !== undefined) || (mode === 'test' && route !== undefined)) {
    throw new Error('用法 pnpm run projects，pnpm run dev|debug <项目 ID> [开发入口 [-- 参数...]]，或 pnpm run test <项目 ID>');
  }
  const { manifest: { projects } } = readWorkspace(root);
  if (mode === 'list' || id === undefined && projects.length !== 1) {
    process.stdout.write(listProjects(projects) + '\n');
    if (mode === 'test' || (mode !== 'list' && projects.length)) throw new Error('请选择要启动或测试的项目 ID');
    return 0;
  }
  const project = id === undefined ? projects[0] : projects.find(item => item.id === id);
  if (!project) throw new Error('未登记子项目：' + id);
  const member = workingDirectory(root, project, { cwd: '.' });
  requireFrameworkPaths(inspectFramework(member, root));
  if (mode === 'test') {
    const state = projectStateDirectory(member);
    const entry = state === path.join(member, '.harness')
      ? ordinaryPath(state, 'bifang/' + stageRunnerName) : ordinaryPath(root, '.harness/' + stageRunnerName);
    if (!fs.lstatSync(entry, { throwIfNoEntry: false })?.isFile()) {
      throw new Error('子项目缺少 test 入口：' + entry);
    }
    return launch(member, { command: process.execPath, args: [entry, member] }, 'test');
  }
  const entry = route === undefined
    ? project.development.find(item => item.default) ?? (project.development.length === 1 ? project.development[0] : undefined)
    : project.development.find(item => item.id === route);
  if (!project.development.length) throw new Error(project.id + ' 的开发入口待登记');
  if (!entry) throw new Error(project.id + ' 的可选开发入口：' + project.development.map(item => item.id).join('、'));
  if (extra.length && !entry.forwardArgs) throw new Error(entry.id + ' 未启用开发参数透传');
  const env = developmentEnvFor(entry, mode);
  const invocation = extra.length ? { ...entry, args: [...entry.args, ...extra.slice(1)] } : entry;
  return launch(workingDirectory(root, project, entry), invocation, 'dev', env, member);
}

if (process.argv[1] && pathToFileURL(path.resolve(process.argv[1])).href === import.meta.url) {
  try {
    const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
    process.exitCode = run(root, process.argv.slice(2));
  } catch (error) {
    process.stderr.write('bifang-workspace: ' + error.message + '\n');
    process.exitCode = 1;
  }
}
