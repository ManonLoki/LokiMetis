#!/usr/bin/env node
/** 执行行数门禁并校验当前成员的受管清单。 */
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  canonicalRoot, inspectRepository as inspectUpstream, main as upstreamMain,
} from '../../tools/desktop/checks/check_file_line_limits.mjs';
import { digest, monorepoProjectWorkspace, ordinaryPath, projectStatePath, sha256 } from '../../.harness/lifecycle-io.mjs';

/** 受管文件在项目扫描范围外，单独核对集中清单，不再豁免任何成员脚本。 */
function verifyHarness(root) {
  if (!monorepoProjectWorkspace(root)) return;
  const base = projectStatePath(root, 'bifang');
  const manifest = ordinaryPath(base, 'inventory.json');
  const { sha256: expected, ...inventory } = JSON.parse(readFileSync(manifest, 'utf8'));
  if (inventory.schemaVersion !== 1 || digest(inventory) !== expected) throw new Error('Harness 清单摘要不匹配');
  for (const entry of inventory.files) {
    const file = ordinaryPath(base, entry.path);
    if (sha256(readFileSync(file)) !== entry.sha256) {
      throw new Error('Harness 受管文件缺失或已修改：' + file);
    }
  }
}

/** 成员源文件一律使用通用行数限制，不设置目录级例外。 */
export function inspectRepository(root) {
  const report = inspectUpstream(root);
  const [canonical] = canonicalRoot(root);
  if (canonical) {
    try {
      verifyHarness(canonical);
    } catch (error) {
      report.errors.push(error.message);
      report.ok = false;
    }
  }
  return report;
}

/** 复用上游命令参数、诊断和退出码，不另建阈值或扫描规则。 */
export function main(args = process.argv.slice(2)) { return upstreamMain(args, inspectRepository); }

if (path.resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  try { process.exitCode = main(); }
  catch (error) { process.stderr.write(`ERROR: ${error.message}\n`); process.exitCode = 2; }
}
