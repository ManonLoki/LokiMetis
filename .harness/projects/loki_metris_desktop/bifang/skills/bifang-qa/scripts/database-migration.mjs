import { assertFields } from './files.mjs';
import { hasText, readRuleSource } from './rule-source.mjs';

const ruleNames = ['backup', 'rehearsal', 'dialect', 'version', 'isolation', 'location', 'authorization'];
const rehearsalRules = ['rehearsal', 'dialect', 'version', 'isolation', 'location'];
const migrationRule = { scope: 'harness', file: 'WORKFLOWS.md', anchor: '数据库迁移' };
const rehearsalCases = ['empty', 'historical', 'repeat', 'interruptedRetry'];
const validLocation = value => value === 'local' || value === 'remote';
const hasList = value => Array.isArray(value) && value.length > 0 && value.every(hasText);
const covers = (scope, required) => hasList(scope) && hasList(required) && required.every(resource => scope.includes(resource));

function readRules(root, input) {
  assertFields(input, [...ruleNames, 'rehearsalCases'], 'rules');
  const rules = {};
  for (const [name, value] of Object.entries(input)) {
    const label = 'rules.' + name;
    if (name === 'version') {
      assertFields(value, ['mode', 'source'], label);
      if (value.mode !== 'exact' && value.mode !== 'compatible') throw new Error(label + '.mode 应为 exact 或 compatible');
      rules[name] = { mode: value.mode, source: readRuleSource(root, value.source, label) };
    } else if (name === 'location') {
      assertFields(value, ['value', 'source'], label);
      if (!validLocation(value.value)) throw new Error(label + '.value 应为 local 或 remote');
      rules[name] = { value: value.value, source: readRuleSource(root, value.source, label) };
    } else if (name === 'rehearsalCases') {
      assertFields(value, rehearsalCases, label);
      rules[name] = Object.fromEntries(Object.entries(value)
        .map(([scenario, source]) => [scenario, readRuleSource(root, source, label + '.' + scenario)]));
    } else {
      rules[name] = readRuleSource(root, value, label);
    }
  }
  return rules;
}

function checkBackup(input, target) {
  assertFields(input, ['instance', 'pointInTime', 'recoverability'], 'backup');
  const missing = [];
  if (input.instance !== target.instance) missing.push('备份未关联目标实例 ' + target.instance);
  if (typeof input.pointInTime !== 'string' || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:\d{2})$/u.test(input.pointInTime) ||
      !Number.isFinite(Date.parse(input.pointInTime))) {
    missing.push('缺少带时区的备份时间点');
  }
  if (!hasText(input.recoverability)) missing.push('缺少可恢复性证据');
  return missing.length ? { status: 'missing', missing } : { status: 'verified', missing, evidence: input };
}

function compatibilityIssue(candidate, target, rule) {
  const { version, compatibility } = candidate;
  if (!hasText(version)) return '缺少副本数据库版本';
  if (rule?.mode === 'exact' && version !== target.version) {
    return '规则要求版本 ' + target.version + '，副本为 ' + version;
  }
  const matches = compatibility?.migration === target.migration &&
    compatibility?.targetVersion === target.version && compatibility?.environmentVersion === version;
  if (matches && ['incompatible', 'unknown'].includes(compatibility.status)) {
    return '目标版本 ' + target.version + ' 与副本版本 ' + version + ' 的 SQL 兼容性未通过：' + compatibility.detail;
  }
  if (version !== target.version && !(matches && compatibility.status === 'compatible')) {
    return '缺少本次迁移在目标版本 ' + target.version + ' 与副本版本 ' + version + ' 间的 SQL 兼容性证据';
  }
}

function checkInspection(input, target) {
  const identity = ['instance', 'dialect', 'version', 'migration'];
  const references = ['reference', 'configuration', 'schema', 'migrator', 'mode', 'paths'];
  assertFields(input, [...identity, ...references, 'ledger'], 'inspection');
  const issues = [];
  for (const field of identity) {
    if (input[field] !== target[field]) issues.push('只读证据须匹配 target.' + field);
  }
  for (const field of references) {
    if (!hasText(input[field])) issues.push('缺少只读证据 inspection.' + field);
  }

  const ledger = input.ledger ?? {};
  assertFields(ledger, ['status', 'reference', 'detail', 'differences'], 'inspection.ledger');
  if (!hasText(ledger.reference)) issues.push('缺少实际迁移台账或台账不适用的证据');
  if (!['matched', 'known-difference', 'empty', 'not-applicable', 'unknown-difference', 'partially-applied'].includes(ledger.status)) {
    issues.push('缺少迁移台账核对状态');
  }
  if (['known-difference', 'not-applicable'].includes(ledger.status) && !hasText(ledger.detail)) {
    issues.push('缺少历史差异的精确匹配依据或台账不适用的原因');
  }
  if (ledger.status === 'known-difference' && !validLedgerDifferences(ledger.differences, target.instance)) {
    issues.push('缺少与目标实例绑定的历史差异记录，须逐项核对原始编号、名称和摘要');
  }
  const unresolved = ['unknown-difference', 'partially-applied'].includes(ledger.status) ||
    (target.historyRequired && ledger.status === 'empty');
  if (unresolved) issues.push('按目标真实结构和台账确认历史状态，完成恢复或补迁后重新核对');
  return { status: unresolved ? 'failed' : issues.length ? 'pending' : 'verified', issues, evidence: input };
}

function validLedgerDifferences(differences, instance) {
  if (!Array.isArray(differences) || !differences.length) return false;
  const entryFields = ['id', 'name', 'digest'];
  return differences.every(difference => {
    assertFields(difference, ['instance', 'recorded', 'expected', 'reference'], 'inspection.ledger.differences');
    const { recorded, expected } = difference;
    assertFields(recorded, entryFields, '历史迁移台账实际条目');
    assertFields(expected, entryFields, '历史迁移台账预期条目');
    return difference.instance === instance && hasText(difference.reference) &&
      entryFields.every(field => hasText(recorded[field]) && hasText(expected[field])) &&
      entryFields.some(field => recorded[field] !== expected[field]);
  });
}

function checkRehearsalCases(input) {
  assertFields(input, rehearsalCases, 'rehearsal.cases');
  for (const [name, result] of Object.entries(input)) {
    const field = 'rehearsal.cases.' + name;
    assertFields(result, ['status', 'reference', 'detail'], field);
    if (!['pass', 'fail', 'pending', 'not-applicable', 'authorized-skip'].includes(result.status) ||
      (result.status !== 'pending' && !hasText(result.reference)) ||
      (['not-applicable', 'authorized-skip'].includes(result.status) && !hasText(result.detail))) {
      throw new Error(field + ' 需要验证状态、已知结果的证据引用，以及不适用或跳过的原因');
    }
  }
  return input;
}

function checkRehearsalCoverage(checked, historyRequired) {
  const verified = checked.filter(candidate => candidate.status === 'verified');
  const cases = {};
  const issues = [];
  for (const name of rehearsalCases) {
    const results = verified.filter(candidate => candidate.cases[name])
      .map(candidate => ({ candidate: candidate.id, ...candidate.cases[name] }));
    const statuses = ['fail', 'pass', 'authorized-skip', 'not-applicable', 'pending'];
    cases[name] = statuses.map(status => results.find(result => result.status === status)).find(Boolean) ?? { status: 'pending' };
    if (cases[name].status === 'pending') issues.push('缺少演练场景 ' + name + ' 的证据');
    if (cases[name].status === 'fail') issues.push('修复并重新验证演练场景 ' + name);
  }
  if (historyRequired && cases.historical.status === 'not-applicable') {
    issues.push('目标有历史迁移记录，需要代表性旧库的演练');
  }
  if (!Object.values(cases).some(result => result.status === 'pass')) issues.push('至少需要一条实际迁移演练通过记录');
  return { cases, issues };
}

function checkCandidate(candidate, target, rules, inspection, historyRequired) {
  assertFields(candidate, ['id', 'location', 'authorized', 'available', 'instance', 'dialect', 'version',
    'isolation', 'compatibility', 'rehearsal'], 'candidates 条目');
  const { id, location, authorized, available, instance, dialect, version, isolation, compatibility, rehearsal } = candidate;
  if (!hasText(id) || !validLocation(location) || typeof authorized !== 'boolean' || typeof available !== 'boolean') {
    throw new Error('candidates 条目需要 id、location 和 authorized/available 布尔值');
  }
  if (compatibility !== undefined) {
    const fields = ['status', 'detail', 'migration', 'targetVersion', 'environmentVersion'];
    assertFields(compatibility, fields, 'compatibility');
    if (!['compatible', 'incompatible', 'unknown'].includes(compatibility.status) ||
        fields.some(field => !hasText(compatibility[field]))) {
      throw new Error('compatibility 需要状态、SQL 依据、本次迁移和两端版本');
    }
  }
  if (rehearsal !== undefined) {
    assertFields(rehearsal, ['migration', 'reference', 'assertions', 'history', 'migrator', 'mode', 'cases'], 'rehearsal');
  }

  const issues = [];
  if (!authorized) issues.push('未获得使用该副本演练的授权');
  if (!available) issues.push('该副本当前不可用');
  if (rules.location && rules.location.value !== location) issues.push('执行地点与 rules.location 引用的规则不符');
  if (!hasText(instance) || instance.trim() === target.instance.trim() || !hasText(isolation)) {
    issues.push('缺少与目标实例隔离的证据');
  }
  if (!hasText(dialect) || dialect.toLowerCase() !== target.dialect.toLowerCase()) {
    issues.push('需要与目标相同的数据库方言 ' + target.dialect);
  }
  const versionIssue = compatibilityIssue(candidate, target, rules.version);
  if (versionIssue) issues.push(versionIssue);
  const result = { id, location, instance, dialect, version, status: 'ineligible', issues };
  if (issues.length) return result;

  if (rehearsal?.migration !== target.migration) issues.push('缺少本次待发布迁移的演练记录');
  if (!hasText(rehearsal?.reference)) issues.push('缺少本次演练的证据位置');
  if (!hasList(rehearsal?.assertions)) {
    issues.push('缺少通过的迁移后结构或数据断言');
  }
  const historicalRun = rehearsal?.cases?.historical?.status === 'pass';
  if (historyRequired && historicalRun && !hasText(rehearsal?.history)) {
    issues.push('缺少适用的历史迁移记录核对结果');
  }
  if (inspection.status !== 'verified' || rehearsal?.migrator !== inspection.evidence.migrator ||
      rehearsal?.mode !== inspection.evidence.mode) {
    issues.push('需要使用与部署相同的迁移器和迁移模式');
  }
  result.cases = checkRehearsalCases(rehearsal?.cases ?? {});
  if (issues.length) return { ...result, status: 'ready' };
  return { ...result, status: 'verified', evidence: rehearsal };
}

function checkCutover(input, target) {
  assertFields(input, ['instance', 'migration', 'scope', 'order', 'applicationRollback', 'recovery', 'restoreWrites'], 'cutover');
  const issues = [];
  if (input.instance !== target.instance || input.migration !== target.migration) issues.push('切换计划须匹配目标实例及迁移');
  if (!hasList(input.scope)) issues.push('缺少拟变更的服务、实例或网关配置范围');
  if (!hasList(input.order)) issues.push('缺少迁移和应用切换的实际顺序');
  if (!['compatible', 'incompatible'].includes(input.applicationRollback)) issues.push('缺少旧二进制与迁移后结构的兼容性结论');
  if (!hasText(input.recovery)) issues.push('缺少回退或恢复路径的证据');
  if (!hasText(input.restoreWrites)) issues.push('缺少数据恢复时对备份之后写入的处理，或不适用原因');
  return { status: issues.length ? 'pending' : 'verified', issues, evidence: input };
}

function checkAuthorization(input, target, cutover) {
  assertFields(input, ['instance', 'migration', 'reference', 'scope'], 'authorization');
  return input.instance === target.instance && input.migration === target.migration && hasText(input.reference) &&
    covers(input.scope, cutover.evidence.scope)
    ? { status: 'verified', evidence: input }
    : { status: 'missing' };
}

function checkPostCutover(input, target, inspection, authorization) {
  const references = ['reference', 'before', 'after'];
  assertFields(input, ['instance', 'migration', 'scope', 'migrator', 'mode', 'status', 'assertions', ...references], 'postCutover');
  const issues = [];
  const matchesTarget = input.instance === target.instance && input.migration === target.migration;
  if (!matchesTarget) issues.push('执行证据须匹配目标实例及迁移');
  const scopeCovered = covers(authorization.evidence?.scope, input.scope);
  if (!scopeCovered) issues.push('执行范围须在生产授权内');
  if (inspection.status !== 'verified' || input.migrator !== inspection.evidence.migrator || input.mode !== inspection.evidence.mode) {
    issues.push('生产执行须匹配已核对的迁移入口和模式');
  }
  for (const field of references) {
    if (!hasText(input[field])) issues.push('缺少执行证据 postCutover.' + field);
  }
  if (!hasList(input.assertions)) issues.push('缺少上线后的结构、关键数据和应用读写断言');
  if (input.status !== undefined && !['pass', 'fail', 'pending'].includes(input.status)) {
    throw new Error('postCutover.status 应为 pass、fail 或 pending');
  }
  const scopeExceeded = authorization.status === 'verified' && hasList(input.scope) && !scopeCovered;
  const status = matchesTarget && hasText(input.reference) && (input.status === 'fail' || scopeExceeded) ? 'failed'
    : input.status === 'pass' && !issues.length ? 'verified' : 'pending';
  return { status, stage: 'after-production', source: migrationRule, issues, ...(Object.keys(input).length && { evidence: input }) };
}

export function inspectDatabaseMigration(root, model) {
  const { schemaVersion } = model ?? {};
  if (schemaVersion !== 2) throw new Error('迁移检查请求 schemaVersion 应为 2，当前' + (schemaVersion === undefined ? '未填写' : '为 ' + JSON.stringify(schemaVersion)));
  assertFields(model, ['schemaVersion', 'target', 'rules', 'backup', 'candidates', 'inventoryComplete', 'authorization',
    'inspection', 'cutover', 'postCutover'], '迁移检查请求');
  const { target, candidates = [], inventoryComplete = false } = model;
  const identity = ['instance', 'dialect', 'version', 'migration'];
  assertFields(target, [...identity, 'historyRequired'], 'target');
  if (identity.some(field => !hasText(target[field])) ||
      (target.historyRequired !== undefined && typeof target.historyRequired !== 'boolean')) {
    throw new Error('target 需要 instance、dialect、version、migration 和可选的 historyRequired 布尔值');
  }
  if (!Array.isArray(candidates) || typeof inventoryComplete !== 'boolean') {
    throw new Error('candidates 应为数组，inventoryComplete 应为布尔值');
  }
  const rules = readRules(root, model.rules);
  const { backup: backupInput = {}, authorization: authorizationInput = {} } = model;
  const inspection = checkInspection(model.inspection ?? {}, target);
  const historyRequired = target.historyRequired || ['matched', 'known-difference'].includes(inspection.evidence.ledger?.status);
  const cutover = checkCutover(model.cutover ?? {}, target);
  const backup = checkBackup(backupInput, target);
  const authorization = { ...checkAuthorization(authorizationInput, target, cutover), source: rules.authorization ?? migrationRule };
  const checked = candidates.map(candidate => checkCandidate(candidate, target, rules, inspection, historyRequired));
  if (new Set(checked.map(item => item.id)).size !== checked.length) throw new Error('candidates 包含重复的 id');
  const selected = checked.find(item => item.status === 'verified') ?? checked.find(item => item.status === 'ready');
  const coverage = checkRehearsalCoverage(checked, historyRequired);
  const rehearsalFailed = Object.values(coverage.cases).some(result => result.status === 'fail');
  const rehearsal = {
    status: rehearsalFailed ? 'failed' : selected?.status === 'verified' && !coverage.issues.length ? 'verified'
      : selected || !inventoryComplete ? 'pending' : 'blocked',
    ...(selected && { candidate: selected.id }),
    inventoryComplete,
    candidates: checked,
    ...coverage,
  };

  const blocking = [];
  if (inspection.status !== 'verified') {
    blocking.push({ condition: 'inspection', source: migrationRule, minimum: inspection.issues.join('；') });
  }
  if (rules.backup && backup.status !== 'verified') {
    blocking.push({ condition: 'backup', source: rules.backup, minimum: backup.missing.join('；') });
  }
  const rehearsalSources = rehearsalRules.filter(name => Object.hasOwn(rules, name))
    .map(name => rules[name].source ?? rules[name]);
  if (rehearsal.status !== 'verified') {
    const version = rules.version?.mode === 'exact' ? '版本为 ' + target.version : '能验证目标版本 ' + target.version + ' 所用的迁移 SQL';
    const location = rules.location ? (rules.location.value === 'local' ? '本机' : '远程') : '';
    const minimum = selected ? [selected.id, ...selected.issues, ...coverage.issues].join('；')
      : '提供经授权且可用的' + location + ' ' + target.dialect + ' 隔离副本，' + version + '，再完成本次迁移演练';
    const [source = migrationRule, ...related] = rehearsalSources;
    blocking.push({ condition: 'rehearsal', source, ...(related.length && { related }), minimum });
  }
  for (const [scenario, source] of Object.entries(rules.rehearsalCases ?? {})) {
    if (coverage.cases[scenario].status !== 'pass') {
      blocking.push({ condition: 'rehearsal.' + scenario, source, minimum: '按条款验证演练场景 ' + scenario });
    }
  }
  if (cutover.status !== 'verified') {
    blocking.push({ condition: 'cutover', source: migrationRule, minimum: cutover.issues.join('；') });
  }
  if (authorization.status !== 'verified') {
    blocking.push({ condition: 'authorization', source: authorization.source,
      minimum: '提供覆盖目标实例、本次迁移和切换范围的生产执行授权记录' });
  }
  for (const blocker of blocking) blocker.stage = 'before-production';
  const postCutover = checkPostCutover(model.postCutover ?? {}, target, inspection, authorization);
  return { schemaVersion, target, rules, backup, rehearsal, authorization, inspection, cutover, postCutover,
    production: { status: blocking.length ? 'hold' : 'ready', blocking } };
}
