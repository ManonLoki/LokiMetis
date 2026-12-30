import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { NSH_STABLE_REVISION, NSH_STABLE_VERSION, NSH_TARGET_PLATFORMS } from '../desktop-add-nsh-adapter/scripts/nsh_runtime_policy.mjs';

export const patchFramework = {
  version: NSH_STABLE_VERSION,
  revision: NSH_STABLE_REVISION,
  targets: [...NSH_TARGET_PLATFORMS.desktop, ...NSH_TARGET_PLATFORMS.mobile, 'ios-simulator', ...NSH_TARGET_PLATFORMS.web],
  trial(source, patches) {
    return tryPatches(source, NSH_STABLE_REVISION, patches);
  },
};

// Trial uses no checkout. Only a package script can request an isolated source copy.
export function tryPatches(source, revision, patches, output) {
  const cwd = fs.realpathSync(source);
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'nsh-patches-'));
  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('GIT_')));
  env.GIT_NO_LAZY_FETCH = '1';
  env.GIT_NO_REPLACE_OBJECTS = '1';
  const git = (args, input) => execFileSync('git', args, { cwd, input, env, encoding: 'utf8', stdio: 'pipe' }).trim();
  try {
    if (git(['rev-parse', '--show-prefix'])) throw new Error('请选择框架源码仓库根');
    if (git(['rev-parse', '--verify', 'HEAD']) !== revision) throw new Error('NSH 源码提交与能力包不匹配');
    const objects = git(['rev-parse', '--path-format=absolute', '--git-path', 'objects']);
    // An empty Git directory keeps hooks, attributes from local overrides and filters out of the build.
    env.GIT_CONFIG_NOSYSTEM = '1';
    env.GIT_CONFIG_GLOBAL = os.devNull;
    const store = path.join(temp, 'store');
    git(['init', '--bare', '--quiet', '--template=', store]);
    env.GIT_DIR = store;
    env.GIT_ALTERNATE_OBJECT_DIRECTORIES = JSON.stringify(objects);
    git(['read-tree', revision]);
    for (const bytes of patches) git(['apply', '--cached', '--whitespace=nowarn', '-'], bytes);
    const tree = git(['write-tree']);
    if (output) {
      env.GIT_WORK_TREE = output;
      git(['checkout-index', '--all', '--prefix=' + output + path.sep]);
    }
    return tree;
  } finally {
    fs.rmSync(temp, { recursive: true, force: true });
  }
}

const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

// The caller must build against the supplied directory and reject on a failed build.
export async function withPatchedNsh(source, build, env = process.env) {
  const { BIFANG_PATCH_PLAN: plan, BIFANG_PATCH_RECEIPT: receipt, BIFANG_PATCH_MANIFEST: manifest } = env;
  if (!plan || !receipt || !manifest) throw new Error('缺少 Harness 构建补丁输入');
  const evidence = JSON.parse(fs.readFileSync(plan, 'utf8'));
  if (evidence.sourceRevision !== NSH_STABLE_REVISION || evidence.version !== NSH_STABLE_VERSION ||
      !patchFramework.targets.includes(evidence.target) || !evidence.patches?.length ||
      sha256(fs.readFileSync(manifest)) !== evidence.manifestSha256) throw new Error('NSH 补丁计划与清单或框架不符');
  const inputs = evidence.patches.map((patch, index) => {
    const bytes = fs.readFileSync(path.join(path.dirname(plan), index + '.patch'));
    if (sha256(bytes) !== patch.sha256) throw new Error('暂存补丁摘要不符：' + patch.id);
    return bytes;
  });
  const output = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), 'nsh-patched-'));
  try {
    const tree = tryPatches(source, NSH_STABLE_REVISION, inputs, output);
    const result = await build(output, evidence.target, tree);
    fs.writeFileSync(receipt, JSON.stringify(evidence), { flag: 'wx' });
    return result;
  } finally {
    fs.rmSync(output, { recursive: true, force: true });
  }
}
