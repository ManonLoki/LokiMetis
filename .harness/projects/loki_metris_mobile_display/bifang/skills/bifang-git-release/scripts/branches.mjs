import fs from 'node:fs';
import path from 'node:path';
import { writeAtomic } from '../../desktop-configure-git-commits/scripts/configure_git_commit.mjs';

const types = new Set(['feature', 'fixed', 'reconstructor']);
export function branchType(branch) {
  const match = /^(?:(feature|fixed)-\d{8}-.+|(reconstructor)-\d{8})$/u.exec(branch);
  return match?.[1] ?? match?.[2] ?? null;
}

function branchDate(value) {
  const now = new Date();
  const date = value ?? [now.getFullYear(), String(now.getMonth() + 1).padStart(2, '0'), String(now.getDate()).padStart(2, '0')].join('-');
  const parsed = new Date(date + 'T00:00:00Z');
  if (!/^\d{4}-\d{2}-\d{2}$/u.test(date) || !Number.isFinite(parsed.getTime()) || parsed.toISOString().slice(0, 10) !== date) {
    throw new Error('分支日期须为有效的 YYYY-MM-DD');
  }
  return date;
}

export const primaryMergePrefix = '同步远端主分支 ';

const previousHookScript = `#!/bin/sh
branch=$(git symbolic-ref -q --short HEAD) || exit 0
date_pattern='[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]'
case "$branch" in
  feature-$date_pattern-?*|fixed-$date_pattern-?*|reconstructor-$date_pattern) ;;
  *) exit 0 ;;
esac
type=\${branch%%-*}
trailers=$(git -c trailer.separators=: interpret-trailers --parse --no-divider -- "$1") || exit 1
if ! printf '%s\\n' "$trailers" | awk -F: 'tolower($1) == "bifang-change-type" && ++count > 1 { exit 1 }'; then
  echo '提交尾注包含重复的 Bifang-Change-Type，请保留一条后重试。' >&2
  exit 1
fi
exec git -c trailer.separators=: interpret-trailers --no-divider --in-place --if-exists replace --if-missing add --trailer "Bifang-Change-Type: $type" -- "$1"
`;

const hookScript = previousHookScript.replace('#!/bin/sh\n', `#!/bin/sh
if [ "$2" = merge ]; then
  IFS= read -r subject < "$1" || :
  case "$subject" in
    "${primaryMergePrefix}"*) exit 0 ;;
  esac
fi
`);

function updateOwnedHook(file) {
  const entry = fs.lstatSync(file, { throwIfNoEntry: false });
  if (!entry?.isFile() || fs.readFileSync(file, 'utf8') !== previousHookScript) return;
  const directory = fs.mkdtempSync(path.join(path.dirname(file), '.bifang-hook-'));
  try {
    const next = path.join(directory, 'prepare-commit-msg');
    fs.writeFileSync(next, hookScript, { mode: entry.mode & 0o777 });
    fs.renameSync(next, file);
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
}

export function refreshOwnedBranchHooks(commonDir) {
  updateOwnedHook(path.join(commonDir, 'bifang-classify-commit'));
  const hooks = path.join(commonDir, 'hooks');
  if (fs.lstatSync(hooks, { throwIfNoEntry: false })?.isDirectory()) {
    updateOwnedHook(path.join(hooks, 'prepare-commit-msg'));
  }
}

const rustHook = `#!/bin/sh
git diff --cached --quiet --no-ext-diff --no-renames -- '*.rs' 'Cargo.toml' '*/Cargo.toml'
case $? in
  0) exit 0 ;;
  1) ;;
  *) echo '无法读取 Git 暂存区' >&2; exit 1 ;;
esac
exec node "$(git rev-parse --git-common-dir)/bifang-rust-check/deslop.mjs"
`;

function installHook(run, commonDir, { event, name, filename, script, prepare }) {
  const wrapper = 'sh "$(git rev-parse --git-common-dir)/' + filename + '"';
  // Pre-commit runs at the checkout root. Keep Git's directory resolution for nonstandard layouts.
  const command = name === 'bifang-nsh'
    ? 'if test -d .git && test -z "$GIT_DIR$GIT_COMMON_DIR" && test ! -f .git/commondir; then exec node .git/bifang-nsh-check/nsh-precommit.mjs; else ' + wrapper + '; fi'
    : wrapper;
  const prefix = 'hook.' + name + '.';
  const key = prefix + 'event';
  const probe = run(['-c', key + '=' + event, '-c', prefix + 'command=true', 'hook', 'list', event], { check: false });
  const legacy = path.resolve(run(['rev-parse', '--path-format=absolute', '--git-path', 'hooks/' + event]).stdout.trimEnd());
  // Git 升级后仍沿用本仓库已安装的文件钩子，避免同时触发两次。
  const ownsLegacy = path.dirname(legacy) === path.join(commonDir, 'hooks') &&
    fs.lstatSync(legacy, { throwIfNoEntry: false })?.isFile() && fs.readFileSync(legacy, 'utf8') === script;
  const supportsConfig = !ownsLegacy && probe.returncode === 0 && probe.stdout.split(/\r?\n/u).includes(name);
  const file = supportsConfig ? path.join(commonDir, filename) : legacy;
  const existing = fs.lstatSync(file, { throwIfNoEntry: false });
  const owned = script === hookScript ? [hookScript, previousHookScript] : [script];
  if (existing && (!existing.isFile() || !owned.includes(fs.readFileSync(file, 'utf8')))) {
    throw new Error('已有提交 hook，已保留原文件。请使用支持配置式 hook 的 Git 2.54 或以上版本以并存 ' + event);
  }
  if (supportsConfig) {
    for (const [field, expected] of [['command', command], ['event', event], ['enabled', 'true']]) {
      const values = run(['config', '--get-all', prefix + field], { check: false }).stdout.trimEnd();
      if (field === 'command' && existing && values === wrapper) continue;
      if (values && values !== expected) throw new Error(event + ' hook 配置已被占用：' + prefix + field);
    }
  } else if (path.dirname(file) !== path.join(commonDir, 'hooks') || fs.lstatSync(path.dirname(file), { throwIfNoEntry: false })?.isSymbolicLink()) {
    throw new Error('当前 Git 使用自定义 hooksPath；请使用支持配置式 hook 的 Git 2.54 或以上版本以保留已有 hooks');
  }
  prepare?.();
  if (!existing) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, script, { flag: 'wx', mode: 0o755 });
  } else if (script === hookScript) updateOwnedHook(file);
  if (!supportsConfig && process.platform !== 'win32') fs.chmodSync(file, 0o755);
  if (supportsConfig) {
    run(['config', '--local', prefix + 'command', command]);
    run(['config', '--local', key, event]);
  }
}

// 只安装 Harness 提供的固定文件。提交时从 Git 私有目录执行，避免读取工作区中未暂存的检查脚本。
function installCheck(run, commonDir, name, script, directory, files, names) {
  installHook(run, commonDir, {
    event: 'pre-commit', name, filename: name, script,
    prepare() {
      const target = path.join(commonDir, directory);
      const entry = fs.lstatSync(target, { throwIfNoEntry: false });
      if (entry && !entry.isDirectory()) throw new Error('提交检查路径已被占用：' + target);
      for (const filename of names) {
        const file = path.join(target, filename);
        const previous = fs.lstatSync(file, { throwIfNoEntry: false });
        if (previous && !previous.isFile()) throw new Error('提交检查脚本路径已被占用：' + file);
        if (previous && fs.readFileSync(file).equals(files[filename])) continue;
        writeAtomic(file, files[filename]);
      }
    },
  });
}

export function installRustHook(run, commonDir, files) {
  installCheck(run, commonDir, 'bifang-deslop-please', rustHook, 'bifang-rust-check', files,
    ['deslop.mjs', 'lifecycle-io.mjs', 'cargo_device_config.mjs']);
}

export const nshHookFiles = ['lifecycle-io.mjs', 'nsh-pack-files.mjs', 'sources.json', 'nsh-precommit.mjs'];

export function installNshHook(run, commonDir, files) {
  const script = '#!/bin/sh\nexec node "$(git rev-parse --git-common-dir)/bifang-nsh-check/nsh-precommit.mjs"\n';
  const names = files['nsh-pack-files.mjs'] ? nshHookFiles : ['sources.json', 'nsh-precommit.mjs'];
  installCheck(run, commonDir, 'bifang-nsh', script, 'bifang-nsh-check', files, names);
}

export function branchDriver({ run, oid, inspectBranch, mainBranch, remoteRefs, fetchObjects, commonDir }) {
  const ancestorOf = (older, newer) => older === newer ||
    run(['--no-replace-objects', 'merge-base', '--is-ancestor', older, newer], { check: false }).returncode === 0;

  function directRef(ref) {
    if (run(['symbolic-ref', '--quiet', ref], { check: false }).returncode === 0) {
      throw new Error('Git 操作需要直接引用，当前为符号引用：' + ref);
    }
    return oid(ref);
  }

  function occupiedInOtherWorktree(ref) {
    const currentRoot = fs.realpathSync(run(['rev-parse', '--show-toplevel']).stdout.trimEnd());
    let worktreePath = null;
    for (const entry of run(['worktree', 'list', '--porcelain', '-z']).stdout.split('\0')) {
      if (entry.startsWith('worktree ')) worktreePath = fs.realpathSync(entry.slice('worktree '.length));
      else if (entry === 'branch ' + ref && worktreePath && worktreePath !== currentRoot) return true;
      else if (!entry) worktreePath = null;
    }
    return false;
  }

  function planBranch({ type, date: inputDate, summary = '', remote = 'origin', base: requestedBase, sourceHead }) {
    if (!types.has(type)) throw new Error('分支类别须为 feature、fixed 或 reconstructor');
    const date = branchDate(inputDate);
    const slug = String(summary).normalize('NFC').replace(/[^\p{L}\p{M}\p{N}_]+/gu, '-').replace(/^[-_]+|[-_]+$/gu, '');
    if (type !== 'reconstructor' && !/[\p{L}\p{N}]/u.test(slug)) {
      throw new Error('功能或修复分支需要需求简述');
    }
    const branch = [type, date.replaceAll('-', ''), ...(type === 'reconstructor' ? [] : [slug])].join('-');
    run(['check-ref-format', '--branch', branch]);
    const position = inspectBranch();
    const base = requestedBase ?? mainBranch(remote);
    if (base !== 'main' && base !== 'master') throw new Error('开发分支来源须为远端 main 或 master');
    const refs = remoteRefs(remote, ['refs/heads/' + base, 'refs/heads/' + branch]);
    const baseHead = refs.get('refs/heads/' + base);
    if (!baseHead || (sourceHead !== undefined && baseHead !== sourceHead)) {
      throw new Error('远端主分支已变化，请重新预览');
    }
    if (oid('refs/heads/' + branch) || refs.has('refs/heads/' + branch)) throw new Error('同名分支已存在：' + branch);
    const localBaseRef = 'refs/heads/' + base;
    const localBaseHead = directRef(localBaseRef);
    if (localBaseHead && oid(baseHead + '^{commit}') && !ancestorOf(localBaseHead, baseHead)) {
      throw new Error(`本地 ${base} 包含尚未合入远端的提交，无法与远端主分支对齐`);
    }
    if (localBaseHead && localBaseHead !== baseHead && occupiedInOtherWorktree(localBaseRef)) {
      throw new Error(`其他工作树已检出主分支 ${base}，无法与远端主分支对齐`);
    }
    return { type, date, summary: slug, branch, remote, base, baseHead, position,
      ...(requestedBase === undefined ? {} : { requestedBase }),
      ...(sourceHead === undefined ? {} : { sourceHead }) };
  }
  function createBranch(plan) {
    const current = planBranch({ ...plan, base: plan.requestedBase });
    if (current.branch !== plan.branch || current.base !== plan.base || current.baseHead !== plan.baseHead ||
        current.position.branch !== plan.position.branch || current.position.head !== plan.position.head) {
      throw new Error('分支创建预览已变化，请重新预览');
    }
    fetchObjects(plan.remote, [plan.baseHead]);
    const localBaseRef = 'refs/heads/' + plan.base;
    const localBase = directRef(localBaseRef);
    if (localBase && !ancestorOf(localBase, plan.baseHead)) {
      throw new Error(`本地 ${plan.base} 包含尚未合入远端的提交，无法与远端主分支对齐`);
    }
    if (localBase && localBase !== plan.baseHead && occupiedInOtherWorktree(localBaseRef)) {
      throw new Error(`其他工作树已检出主分支 ${plan.base}，无法与远端主分支对齐`);
    }
    installHook(run, commonDir, { event: 'prepare-commit-msg', name: 'bifang-classify-change',
      filename: 'bifang-classify-commit', script: hookScript });
    run(['switch', '--no-overwrite-ignore', '--no-track', '-c', plan.branch, plan.baseHead]);
    if (plan.sourceHead === undefined) {
      try {
        run(['pull', '--ff-only', '--no-rebase', '--no-tags', '--', plan.remote, 'refs/heads/' + plan.base]);
      } catch (error) {
        // A changed post-checkout hook or worktree is user data; never force a rollback over it.
        const ref = 'refs/heads/' + plan.branch;
        if (run(['symbolic-ref', '-q', 'HEAD'], { check: false }).stdout.trim() === ref &&
            oid(ref) === plan.baseHead && !run(['status', '--porcelain', '--untracked-files=all']).stdout) {
          run(['switch', '--', plan.position.branch]);
          run(['update-ref', '-d', ref, plan.baseHead]);
        }
        throw error;
      }
    }
    const head = inspectBranch(plan.branch).head;
    const latestLocalBase = directRef(localBaseRef);
    if (latestLocalBase !== head) {
      if (latestLocalBase && !ancestorOf(latestLocalBase, head)) {
        throw new Error(`本地 ${plan.base} 包含尚未合入远端的提交，无法与远端主分支对齐`);
      }
      if (latestLocalBase && occupiedInOtherWorktree(localBaseRef)) {
        throw new Error(`其他工作树已检出主分支 ${plan.base}，无法与远端主分支对齐`);
      }
      const zero = '0'.repeat(head.length);
      run(['update-ref', '--no-deref', localBaseRef, head, latestLocalBase ?? zero]);
    }
    const trackingRef = 'refs/remotes/' + plan.remote + '/' + plan.base;
    if (run(['symbolic-ref', '--quiet', trackingRef], { check: false }).returncode !== 0) {
      run(['update-ref', '--no-deref', trackingRef, head]);
    }
    return { ...current, head, baseHead: head, localBaseHead: head };
  }
  return { planBranch, createBranch };
}
