import { assertFields } from './files.mjs';
import { hasText, readRuleSource } from './rule-source.mjs';

const scopeFields = ['project', 'environment', 'channel', 'release', 'distribution'];
const evidenceKinds = ['report', 'command', 'health', 'automated-test', 'isolated-rehearsal',
  'service-delivery', 'client-staging', 'device-activation'];
const statuses = ['passed', 'failed', 'pending', 'not-applicable', 'authorized-skip'];

function checkResult(root, check) {
  assertFields(check, ['id', 'phase', 'kind', 'status', 'summary', 'reference', 'minimum',
    'requirement', 'skipAuthorization'], 'checks 条目');
  const { id, phase, kind, status, summary, reference, minimum, requirement, skipAuthorization } = check;
  if (![id, phase, summary].every(hasText) || !evidenceKinds.includes(kind) || !statuses.includes(status)) {
    throw new Error('checks 条目需要 id、phase、kind、status 和 summary');
  }
  if ([reference, minimum, skipAuthorization].some(value => value !== undefined && !hasText(value))) {
    throw new Error(id + ' 的证据编号、最小条件和跳过授权须为非空文字');
  }
  if (['passed', 'failed'].includes(status) && !hasText(reference)) throw new Error(id + ' 缺少实测证据编号');
  if (['failed', 'pending'].includes(status) && !hasText(minimum)) throw new Error(id + ' 缺少继续所需的最小条件');
  if (status === 'authorized-skip' && !hasText(skipAuthorization)) throw new Error(id + ' 缺少跳过授权记录');
  const source = requirement === undefined ? undefined : readRuleSource(root, requirement, id);
  return { ...check, ...(source && { requirement: source }) };
}

export function inspectAppUpdate(root, model) {
  assertFields(model, ['target', 'operation', 'checks', 'publicationAuthorization'], '更新检查请求');
  const { target, operation, checks, publicationAuthorization } = model;
  if (!['review', 'rehearsal', 'publish'].includes(operation)) {
    throw new Error('operation 应为 review、rehearsal 或 publish');
  }
  const targetFields = [...scopeFields, 'artifactSha256'];
  assertFields(target, targetFields, 'target');
  if (!scopeFields.every(field => hasText(target[field]))) {
    throw new Error('target 需要项目、环境、渠道、发布版本或标识及分发范围');
  }
  if ((target.artifactSha256 !== undefined || operation === 'publish') &&
      (typeof target.artifactSha256 !== 'string' || !/^[a-f0-9]{64}$/u.test(target.artifactSha256))) {
    throw new Error('正式发布复核需要制品的 SHA-256 摘要');
  }
  if (!Array.isArray(checks) || checks.length === 0) throw new Error('checks 需要本次适用的证据条目');
  const results = checks.map(check => checkResult(root, check));
  if (new Set(results.map(check => check.id)).size !== results.length) throw new Error('checks 含有重复的 id');
  const blocking = results.filter(check => check.requirement && check.status !== 'passed').map(check => ({
    condition: check.id, phase: check.phase, source: check.requirement, minimum: check.minimum ?? check.summary,
  }));

  let authorization = { status: 'not-applicable' };
  if (operation === 'publish') {
    const approval = publicationAuthorization ?? {};
    assertFields(approval, [...targetFields, 'reference'], 'publicationAuthorization');
    if (targetFields.every(field => approval[field] === target[field]) && hasText(approval.reference)) {
      authorization = { status: 'verified', reference: approval.reference };
    } else {
      authorization = { status: 'missing' };
      blocking.push({
        condition: 'publication-authorization', phase: 'publish',
        source: { scope: 'harness', file: 'WORKFLOWS.md', anchor: '应用更新与整包升级' },
        minimum: '提供覆盖本次项目、环境、渠道、发布、分发范围和制品摘要的发布授权记录',
      });
    }
  }

  return { target, operation, checks: results, authorization,
    gate: { scope: 'submitted-checks', status: blocking.length ? 'hold' : 'clear', blocking } };
}
