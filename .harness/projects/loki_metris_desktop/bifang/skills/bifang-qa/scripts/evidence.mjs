import path from 'node:path';
import { assertFields, digest, read } from './files.mjs';

function verifyFile({ file, sha256 }, label) {
  let bytes;
  try {
    bytes = read(file, label);
  } catch (cause) {
    throw new Error(label + '文件缺失、为空或摘要不匹配：' + file, { cause });
  }
  if (!bytes.length || digest(bytes) !== sha256) throw new Error(label + '文件缺失、为空或摘要不匹配：' + file);
}

export function readReleaseGates(gates) {
  assertFields(gates, ['e2e', 'semanticReview'], 'gates');
  return {
    e2e: gateChoice(gates.e2e, 'gates.e2e'),
    semanticReview: gateChoice(gates.semanticReview, 'gates.semanticReview', true),
  };
}

function gateChoice(input, name, review = false) {
  assertFields(input, ['enabled', 'reason', 'risk', ...(review && input?.enabled ? ['evidence'] : [])], name);
  if (typeof input.enabled !== 'boolean') throw new Error(name + '.enabled 需要本次发布的明确选择');
  const choice = { enabled: input.enabled };
  for (const key of ['reason', 'risk']) {
    if (Object.hasOwn(input, key)) {
      if (typeof input[key] !== 'string' || !input[key].trim()) throw new Error(name + '.' + key + ' 需要说明');
      choice[key] = input[key].trim();
    }
  }
  if (choice.enabled && review) choice.evidence = reviewEvidence(input.evidence);
  return choice;
}

function reviewEvidence(input) {
  assertFields(input, ['file', 'sha256', 'sourceHead', 'summary'], '语义审查证据');
  const { file, sourceHead, summary } = input;
  if (typeof file !== 'string' || !path.isAbsolute(file) || typeof sourceHead !== 'string' ||
      !/^(?:[0-9a-f]{40}|[0-9a-f]{64})$/u.test(sourceHead) ||
      typeof summary !== 'string' || !summary.trim()) throw new Error('语义审查需要证据、完整的 sourceHead 和摘要');
  verifyFile(input, '语义审查证据');
  return { sourceHead, sha256: input.sha256, summary: summary.trim() };
}

export function evidenceFiles(supplied, expected) {
  assertFields(supplied, ['sourceSha256', 'checks'], '初始化证据');
  if (supplied.sourceSha256 !== expected.sourceSha256 || !Array.isArray(supplied.checks)) {
    throw new Error('初始化证据未绑定当前源码快照');
  }
  const capabilities = expected.plan.steps.filter(item => item.projectEntry).map(item => item.id);
  const visited = new Set();
  const records = supplied.checks.map(item => {
    assertFields(item, ['capability', 'kind', 'file', 'sha256', 'summary'], '证据条目');
    const key = item.capability + ':' + item.kind;
    if (!capabilities.includes(item.capability) || !['tests', 'native'].includes(item.kind) || visited.has(key) ||
        typeof item.file !== 'string' || !path.isAbsolute(item.file) ||
        typeof item.summary !== 'string' || !item.summary.trim()) throw new Error('无效或重复的证据：' + key);
    verifyFile(item, '证据');
    visited.add(key);
    return { capability: item.capability, kind: item.kind, sha256: item.sha256, summary: item.summary };
  });
  for (const id of capabilities) {
    for (const kind of ['tests', 'native']) if (!visited.has(id + ':' + kind)) throw new Error('缺少初始化证据：' + id + ':' + kind);
  }
  return records;
}
