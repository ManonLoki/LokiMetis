import fs from 'node:fs';
import path from 'node:path';

const stageConfigPath = '.harness/stages.json';

export function defaultStageConfiguration(reports) {
  const unit = [];
  for (const { capability, frameworkCore, unit: offered } of reports) {
    if (!offered) throw new Error(capability + ' 的 check 未提供单元测试入口 unit');
    const { cwd, command, args, reporter, cargo, includeFrameworkCore } = offered;
    const entry = { capability, cwd, command, args, reporter, ...(cargo === undefined ? {} : { cargo }) };
    if (frameworkCore && command === 'cargo') {
      const core = { capability, cwd: '.', command, args: ['test', '--manifest-path', frameworkCore], reporter };
      if (includeFrameworkCore) unit.push(entry);
      else core.args.push('--lib');
      unit.push(core);
    } else {
      unit.push(entry);
    }
  }
  return { schemaVersion: 1, dev: {}, test: { unit, e2e: [] }, beta: { e2e: [] }, release: { e2e: [] } };
}

function ordinaryDirectory(root, relative) {
  if (relative === '.') return root;
  if (typeof relative !== 'string' || relative.split('/').some(part =>
    !part || part === '.' || part === '..' || /[\\:\u0000-\u001f]/u.test(part))) {
    throw new Error('阶段命令 cwd 应为项目内相对目录');
  }
  let directory = root;
  for (const part of relative.split('/')) {
    directory = path.join(directory, part);
    if (!fs.lstatSync(directory, { throwIfNoEntry: false })?.isDirectory()) {
      throw new Error('阶段命令目录不存在或不是普通目录：' + directory);
    }
  }
  return directory;
}

const reporters = ['cargo', 'go-json', 'vitest-json', 'tap'];

export function validCommand(route) {
  return typeof route?.command === 'string' && /^[a-z0-9][a-z0-9._-]*$/iu.test(route.command) &&
    typeof route.cwd === 'string' && Array.isArray(route.args) &&
    route.args.every(arg => typeof arg === 'string' && !arg.includes('\0'));
}

function commands(input, stage, key) {
  const entries = input?.[stage]?.[key];
  if (!Array.isArray(entries)) throw new Error(stageConfigPath + ' 缺少 ' + stage + '.' + key + ' 命令数组');
  for (const route of entries) {
    if (!validCommand(route) || (key === 'unit' &&
          (!reporters.includes(route.reporter) || typeof route.capability !== 'string' || !route.capability))) {
      throw new Error(stageConfigPath + ' 中的 ' + stage + '.' + key + ' 命令无效');
    }
  }
  return entries;
}

function stageConfiguration(directory, fallback) {
  if (!fs.lstatSync(directory, { throwIfNoEntry: false })?.isDirectory()) throw new Error('缺少普通 .harness 目录');
  const file = path.join(directory, 'stages.json');
  const entry = fs.lstatSync(file, { throwIfNoEntry: false });
  if (entry && !entry.isFile()) throw new Error(stageConfigPath + ' 应为普通文件');
  const input = entry ? JSON.parse(fs.readFileSync(file, 'utf8')) : fallback;
  if (input?.schemaVersion !== 1) throw new Error('需要版本 1 的 ' + stageConfigPath);
  return {
    unit: commands(input, 'test', 'unit'),
    test: Object.hasOwn(input.test, 'e2e') ? commands(input, 'test', 'e2e') : [],
    beta: commands(input, 'beta', 'e2e'),
    release: commands(input, 'release', 'e2e'),
  };
}

function passedTests(route, output, root) {
  const { reporter } = route;
  if (reporter === 'cargo') {
    return [...output.matchAll(/^test result: ok\.\s+(\d+) passed/gmu)].reduce((sum, item) => sum + Number(item[1]), 0);
  }
  if (reporter === 'go-json') {
    return output.split('\n').filter(line => {
      if (!line.startsWith('{')) return false;
      const event = JSON.parse(line);
      return event.Action === 'pass' && typeof event.Test === 'string' && event.Test.length > 0;
    }).length;
  }
  if (reporter === 'tap') {
    const count = Number(/^# pass\s+(\d+)\s*$/mu.exec(output)?.[1] ?? 0);
    if (route.command !== 'node' || !route.args.includes('--test')) return count;
    // Node can report a test file without declared cases as one passing item, including in auto-discovery or glob runs.
    const cwd = path.resolve(root, route.cwd);
    const inputFiles = new Set(route.args.filter(arg => !arg.startsWith('-')).map(arg => path.resolve(cwd, arg)));
    const fileOnly = [...output.matchAll(/^ok \d+ - (.+)$/gmu)].filter(([, name]) => {
      const candidate = path.resolve(cwd, name.trim());
      return inputFiles.has(candidate) || Boolean(fs.lstatSync(candidate, { throwIfNoEntry: false })?.isFile());
    });
    return count - fileOnly.length;
  }
  const report = JSON.parse(output);
  return report.success === true ? report.numPassedTests : 0;
}

function execute(root, route, stage, extra, spawnStage, cargoConfigFile) {
  const cwd = ordinaryDirectory(root, route.cwd);
  // A relative report path also works through pnpm's Windows command shim.
  const temporary = route.reporter === 'vitest-json' && stage === 'test'
    ? fs.mkdtempSync(path.join(cwd, '.bifang-vitest-')) : null;
  const report = temporary && path.join(temporary, 'results.json');
  const entry = report
    ? { ...route, args: [...route.args, '--outputFile=./' + path.basename(temporary) + '/results.json'] }
    : route;
  try {
    const env = route.command === 'go' && stage === 'test' ? { ...extra, APP_ENV: 'test' } : extra;
    const result = spawnStage(entry, cwd, stage, env, {
      cargoConfigFile, projectRoot: root,
      encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 30 * 60_000, maxBuffer: 32 * 1024 * 1024,
    });
    if (result.status !== 0) {
      const detail = result.error?.message ?? (result.stderr + result.stdout).trim().slice(-5000);
      const failure = new Error(stage + ' 阶段命令失败：' + route.command + ' ' + route.args.join(' ') + '\n' + detail);
      if (!result.error && result.status !== null && ![126, 127].includes(result.status)) {
        failure.code = 'BIFANG_STAGE_CHECK_FAILED';
      }
      throw failure;
    }
    return report ? fs.readFileSync(report, 'utf8') : result.stdout;
  } finally {
    if (temporary) fs.rmSync(temporary, { recursive: true, force: true });
  }
}

// Harness supplies the member layout and the guarded process launcher for this run.
export function createAcceptance({ projectStateDirectory, spawnStage, cargoConfigFile }) {
  const configurationFor = (root, reports) => stageConfiguration(projectStateDirectory(root), defaultStageConfiguration(reports));

  function testProjectUnits(root, reports, configuration = configurationFor(root, reports)) {
    const routes = configuration.unit;
    if (!routes.length) throw new Error('test 阶段需要已登记的单元测试命令');
    for (const { capability } of reports) {
      if (!routes.some(route => route.capability === capability)) throw new Error('缺少单元测试命令：' + capability);
    }
    const results = routes.map(route => {
      const passed = passedTests(route, execute(root, route, 'test', undefined, spawnStage, cargoConfigFile), root);
      if (!Number.isInteger(passed) || passed < 1) throw new Error('单元测试未报告非空通过结果：' + route.capability);
      return { capability: route.capability, passed };
    });
    return { stage: 'test', results };
  }

  function runE2E(root, configuration, stage, artifacts = []) {
    const routes = configuration[stage];
    if (!routes?.length) throw new Error('已选择 E2E，需要在 ' + stageConfigPath + ' 登记 ' + stage + '.e2e 命令');
    for (const route of routes) execute(root, route, stage, { BIFANG_ARTIFACTS: JSON.stringify(artifacts) }, spawnStage, cargoConfigFile);
    return { status: 'passed', commands: routes.length };
  }

  function releaseGateConfiguration(root, reports, release) {
    const config = configurationFor(root, reports);
    if (release.gates?.semanticReview?.enabled && release.gates.semanticReview.evidence.sourceHead !== release.sourceHead) {
      throw new Error('语义审查证据未绑定本次发布的源码提交');
    }
    if (release.gates?.e2e.enabled && !config[release.channel]?.length) {
      throw new Error('已选择 E2E，需要在 ' + stageConfigPath + ' 登记 ' + release.channel + '.e2e 命令');
    }
    return config;
  }

  function releaseGateResults(root, config, release, unit, artifacts) {
    const { e2e, semanticReview } = release.gates ?? {};
    return {
      unit,
      e2e: e2e?.enabled ? runE2E(root, config, release.channel, artifacts) : { status: e2e ? 'skipped' : 'unrecorded' },
      semanticReview: { status: semanticReview ? semanticReview.enabled ? 'recorded' : 'skipped' : 'unrecorded' },
    };
  }

  return { testProjectUnits, releaseGateConfiguration, releaseGateResults };
}
