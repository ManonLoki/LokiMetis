import { lstatSync, readFileSync, realpathSync } from 'node:fs';
import path from 'node:path';
import { entry } from './files.mjs';
import { validCommand } from './acceptance.mjs';

const scopes = new Map([
  ['quick', '定位改动和直接调用方，跑定向单测，再从真实入口完成一次核心操作并独立读回。'],
  ['focus', '限定缺陷、功能或设备，复现原场景，补正常、边界、失败恢复和相邻路径。'],
  ['full', '逐项覆盖适用模块、历史故障和跨成员旅程。共享库变更要逐个核对实际消费端。'],
  ['release', '在全量回归基础上，逐目标绑定正式制品摘要、渠道、源码和运行身份，复验安装、升级与恢复。'],
  ['inspect', '按既定小集合和同等条件重复检查，对照上次样本，保留首次异常和复查差异。'],
]);

// Each target has a small user journey and a deeper failure/recovery exercise.
const journeys = {
  'react-web': () => [
    'React Web：在 Edge 用新会话访问部署后的静态站点，鼠标和键盘走完主流程，刷新深层链接并核对结果。',
    '验证多标签、会话失效和旧缓存更新。若可切换身份，延迟旧响应，观察新旧页面有无串用数据。',
  ],
  'plasmo-extension': () => [
    'Plasmo：在目标浏览器装入对应扩展制品，从工具栏和适用页面触发功能，核对页面实际变化。',
    '按声明区分 Chrome MV3 和 Firefox MV2。检查拒绝权限、后台重启、跨标签同步及升级后的扩展存储。',
  ],
  tauri: () => [
    'Tauri：在目标系统安装并启动交付包，用原生窗口完成任务，关闭后重开核对数据与窗口状态。',
    '用旧版隔离资料升级，再卸载重装。按启用项验证托盘、单实例、深链接、全局快捷键及权限拒绝。',
  ],
  nsh: () => [
    'NSH：按已启用的桌面、移动、Web 或终端目标分别启动对应产物，完成核心任务并重开读回。',
    '区分开发宿主、安装包、模拟器与真机。按端验证多窗口恢复、移动安全区及前后台、浏览器刷新或终端键盘导航。',
  ],
  'go-server': () => [
    'Go 服务：解压目标系统和架构的服务包，在隔离端口启动，从正常客户端调用业务入口并核对真实结果。',
    '检验配置缺失、依赖不可用、超时取消与重启恢复，核对失败请求没有留下意外写入或残余进程。',
  ],
  'rust-server': () => [
    'Rust 服务：从归档副本启动，核对健康探针后再走实际业务请求，独立读取结果并检查服务重启。',
    '验证中间件拒绝、并发写入及失败恢复。按启用项核对缓存失效、队列重投、对象存储或流式连接取消。',
  ],
  cli: () => [
    'Rust CLI：在独立工作目录运行交付二进制，执行一条只读业务命令，分别核对退出码、标准输出与错误输出。',
    '覆盖未知参数、含空格和中文路径、缺失资料。验证结构化输出可解析、错误归属正确、只读操作未改动文件。',
  ],
  mcp: () => [
    'Rust stdio MCP：用实际目标客户端连接交付二进制，初始化、列出工具并调用只读工具，核对返回内容。',
    '验证无效参数、取消、断连和再次连接。检查普通日志未混入协议输出，客户端兼容性按实际客户端单列。',
  ],
};

const extras = [
  [/\.(?:persistence|mongodb)$/, '用空库和旧库副本跑真实迁移，复查重复启动、写入中断与恢复，记录故障实际发生阶段。'],
  [/\.(?:file-operations|object-storage)$/, '按实际入口验证文件往返、缺失目录、占用或无权限。失败后核对原件完整且未产生成功记录。'],
  [/\.app-update$/, '用兼容与不兼容旧版验证更新，分别取证服务端下发、暂存、验签和重启激活。'],
  [/\.(?:auth-session|access-control|write-recovery|event-stream)$/, '切换身份后检查缓存、事件与撤权。对关键写入丢弃成功回执，先独立读回再重试，核对操作生效次数。'],
  [/\.(?:graphql|api-contract)$/, '以实际客户端核对请求、响应、空值、权限错误和字段约定，覆盖已启用的 REST 或 GraphQL 接口。'],
  [/\.(?:external-process|external-command)$/, '在受控环境验证外部进程启动失败、取消和回收，只核对本轮创建的子进程。'],
];

const stages = ['test', 'beta', 'release'];
const idPattern = /^[a-z0-9][a-z0-9_-]{0,95}$/iu;
const validId = value => typeof value === 'string' && idPattern.test(value);
const array = input => Array.isArray(input) ? input : [];
const unique = items => [...new Set(items)];

function read(base, relative) {
  const { file, stat } = entry(base, relative);
  if (!stat) return;
  if (!stat.isFile() || stat.size > 4 * 1024 * 1024) throw new Error('项目元数据不是普通文件或过大');
  let data;
  try {
    data = JSON.parse(readFileSync(file, 'utf8').replace(/^\uFEFF/u, ''));
  } catch {
    throw new Error('无法读取项目元数据，请检查 JSON 格式与访问权限');
  }
  if (!data || typeof data !== 'object' || Array.isArray(data)) throw new Error('项目元数据需要 JSON 对象');
  return data;
}

function stateDirectory(base, root, member) {
  const local = entry(root, '.harness');
  if (local.stat && !local.stat.isDirectory()) throw new Error('成员状态目录无效');
  if (!member) return local.file;
  const central = '.harness/projects/' + member.id;
  if (member.stateDirectory !== undefined && member.stateDirectory !== central) throw new Error('成员 stateDirectory 无效');
  const shared = entry(base, central);
  if (shared.stat && !shared.stat.isDirectory()) throw new Error('集中状态目录无效');
  if (!shared.stat && !member.stateDirectory) return local.file;
  if (['stages.json', 'bifang/capabilities.json', 'bifang/inventory.json', 'creation.json', 'rust-adapters.json']
    .some(name => entry(local.file, name).stat)) throw new Error('同一成员同时有本地及集中状态，需先确认配置来源');
  return shared.file;
}

function routeCounts(config, warnings) {
  function count(key, routes) {
    const valid = array(routes).filter(validCommand);
    if (routes !== undefined && (!Array.isArray(routes) || routes.length !== valid.length)) warnings.push(key + ' 包含无效命令登记。');
    return valid.length;
  }
  const unit = count('test.unit', config?.test?.unit);
  const e2e = Object.fromEntries(stages.map(s => [s, count(s + '.e2e', config?.[s]?.e2e)]));
  const absent = stages.filter(s => !e2e[s]);
  if (absent.length) warnings.unshift('【E2E 未登记】' + absent.join('、') + ' 阶段没有有效 E2E 命令，不能认定已通过。');
  if (!unit) warnings.push('test.unit 未发现单元测试命令，需核实实际测试入口。');
  return { unit, e2e };
}

function inferTargets(root, member, bindings, capabilities, config, registered) {
  const hints = new Set();
  const tech = array(member?.technologies).filter(v => typeof v === 'string').map(v => v.toLowerCase());
  const signals = [...capabilities, ...Object.keys(bindings), ...array(config?.test?.unit).map(r => r?.capability)];
  for (const type of Object.keys(journeys)) {
    if (signals.some(v => typeof v === 'string' && v.startsWith(type + '.')) ||
        tech.includes(type.replaceAll('-', ' '))) hints.add(type);
  }
  if (tech.includes('plasmo')) hints.add('plasmo-extension');
  if (!registered.length) {
    const pkg = read(root, 'package.json');
    const deps = { ...pkg?.dependencies, ...pkg?.devDependencies };
    const has = name => entry(root, name).stat?.isFile();
    if (has('nsh.json') || Object.keys(pkg?.scripts ?? {}).some(s => s.startsWith('nsh:'))) hints.add('nsh');
    if (has('src-tauri/tauri.conf.json') || has('tauri.conf.json') || deps['@tauri-apps/api']) hints.add('tauri');
    if (deps.plasmo) hints.add('plasmo-extension');
    if (deps.react && deps.vite && !['plasmo-extension', 'nsh', 'tauri'].some(t => hints.has(t))) hints.add('react-web');
  }
  for (const { id } of array(member?.development).filter(Boolean)) {
    if (id === 'cli' || id === 'cli-run') hints.add('cli');
    if (id === 'mcp-stdio') hints.add('mcp');
  }
  return Object.keys(journeys).filter(type => hints.has(type));
}

function plan(mode, targets, capabilities) {
  const checks = [scopes.get(mode), '用必测 ID 核对实际执行和断言。首次接入或工具变更时验证正例、故意失败和零用例均得到预期判定。'];
  const detailed = ['focus', 'full', 'release'].includes(mode);
  for (const type of targets) checks.push(...journeys[type]().slice(0, detailed ? 2 : 1));
  if (detailed) {
    if (targets.some(t => ['react-web', 'plasmo-extension', 'tauri', 'nsh'].includes(t))) {
      checks.push('按首次使用者视角寻找真实入口，区分可见、可操作与完成。检查空态、报错、窄窗、缩放和键盘焦点，比较修复前后的操作步数。');
    }
    if (targets.length > 1) checks.push('对共享业务使用同一组合成输入跨端核对结果，逐端记录独立制品与未验证目标。');
    for (const [pattern, check] of extras) if (capabilities.some(c => pattern.test(c))) checks.push(check);
  }
  return checks;
}

function inspectMember(base, member, mode) {
  const { file: root, stat } = member ? entry(base, member.directory) : { file: base, stat: lstatSync(base) };
  if (!stat?.isDirectory()) throw new Error('没有找到目标成员目录');
  const state = stateDirectory(base, root, member);
  const creation = read(state, 'creation.json')?.project;
  const fallback = creation?.projectId ?? path.basename(root);
  const id = member?.id ?? (validId(fallback) ? fallback : 'standalone');
  const config = read(state, 'stages.json');
  const selection = read(state, 'bifang/capabilities.json');
  const inventory = read(state, 'bifang/inventory.json');
  const capabilities = unique([...array(selection?.selected), ...array(inventory?.active),
    ...array(inventory?.selection?.selected)].filter(c => typeof c === 'string' && /^[a-z][a-z0-9-]*(?:\.[a-z][a-z0-9-]*)+$/u.test(c))).sort();
  const registered = Object.keys(journeys).filter(t => capabilities.includes(t + '.adapter'));
  const bindings = !registered.length || registered.some(t => t === 'cli' || t === 'mcp')
    ? read(state, 'rust-adapters.json')?.adapters ?? {} : {};
  const platforms = unique([...array(member?.targetPlatforms), ...array(creation?.targetPlatforms),
    ...Object.values(bindings).flatMap(b => array(b?.targetPlatforms))].filter(validId));
  const candidates = inferTargets(root, member, bindings, capabilities, config, registered);
  const inferredTargets = candidates.filter(t => !registered.includes(t));
  const targets = registered.length ? registered : candidates;
  const warnings = [];
  if (!capabilities.length) warnings.push('未读取到受管能力清单，需核对项目实际入口。');
  if (!targets.length) warnings.push('未识别具体端，请按实际交付形式补充测试。');
  if (inferredTargets.length) warnings.push('发现能力清单未登记的适配器线索，需确认交付范围：' + inferredTargets.join('、'));
  if (!platforms.length) warnings.push('未声明目标平台，需核对实际宿主与架构。');
  if (!config) warnings.push('未找到成员 stages.json。');
  const counts = routeCounts(config, warnings);
  return { id, targets, inferredTargets, platforms, capabilities, stages: counts, checks: plan(mode, targets, capabilities), warnings };
}

/** Read declarations only. A registered command says nothing about actual test execution. */
export function discover(root, { mode = 'release', projects = [] } = {}) {
  if (!scopes.has(mode)) throw new Error('未知 QA 模式，支持 quick、focus、full、release、inspect');
  if (!Array.isArray(projects) || !projects.every(validId)) throw new Error('projects 应为成员 ID 数组');
  try {
    const base = realpathSync(root);
    const workspace = read(base, 'workspace.json');
    if (workspace && !Array.isArray(workspace.projects)) throw new Error('workspace.json 缺少 projects 数组');
    const members = workspace?.projects ?? [null];
    if (workspace && (members.some(m => !validId(m?.id)) || unique(members.map(m => m.id)).length !== members.length)) {
      throw new Error('Workspace 成员 ID 无效或重复');
    }
    const selected = members.filter(m => !m || !projects.length || projects.includes(m.id));
    const results = selected.map(m => inspectMember(base, m, mode));
    if (projects.some(id => !results.some(p => p.id === id))) throw new Error('指定的成员不存在');
    const warnings = results.flatMap(p => p.warnings.map(w => p.id + ' · ' + w));
    if (!results.length) warnings.push('工作区尚无成员，未安排测试。');
    return { mode, projects: results, warnings };
  } catch (error) {
    if (error.code) throw new Error('项目元数据不可访问，请核对项目根目录和权限');
    throw error;
  }
}

/** Evaluate each action independently from observed resource metadata. No process or disk is changed. */
export function preflight(actions) {
  if (!Array.isArray(actions) || actions.some(a => !validId(a?.id)) ||
      unique(actions.map(a => a.id)).length !== actions.length) throw new Error('预检动作必须有唯一的有效 ID');
  const ready = [];
  const blocked = [];
  for (const { id, disks = [], processes = [] } of actions) {
    const reasons = [];
    const volumes = new Map();
    if (!Array.isArray(disks)) reasons.push('磁盘信息无效');
    for (const disk of array(disks)) {
      if (!validId(disk?.id) || ![disk.freeBytes, disk.requiredBytes].every(n => Number.isSafeInteger(n) && n >= 0)) {
        reasons.push('磁盘可用容量或预算未知');
        continue;
      }
      if (disk.writable !== true) reasons.push(disk.id + ' 未确认可写');
      const volume = volumes.get(disk.id) ?? { free: disk.freeBytes, needed: 0 };
      volume.free = Math.min(volume.free, disk.freeBytes);
      volume.needed += disk.requiredBytes;
      volumes.set(disk.id, volume);
    }
    for (const [key, volume] of volumes) if (volume.free < volume.needed) reasons.push(key + ' 可用空间低于本次预算');
    if (!Array.isArray(processes) || processes.some(p => p?.ownedByRun !== true)) reasons.push('进程未确认归属本轮，禁止干预');
    if (reasons.length) blocked.push({ id, reasons: unique(reasons) });
    else ready.push(id);
  }
  return { ready, blocked };
}
