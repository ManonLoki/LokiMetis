import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { branchDriver, branchType, installNshHook, installRustHook, nshHookFiles, primaryMergePrefix, refreshOwnedBranchHooks } from './branches.mjs';
import { assertReadyPullRequest, assertReadyPullRequestTitle } from './pull-request-policy.mjs';
import { cleanupDriver } from '../../bifang-git-cleanup/scripts/cleanup.mjs';
import { bootstrapIdentity, checkInstallation, install, resolveRepository, runGit, validateCommitMessage } from '../../desktop-configure-git-commits/scripts/configure_git_commit.mjs';

const protectedBranches = new Set(['main', 'master']);
const releaseChannels = new Set(['test', 'beta', 'release']);
const exactPathCase = ['-c', 'core.ignorecase=false'];
const giteaScript = fileURLToPath(new URL('./gitea-pr.mjs', import.meta.url));
const pullRequestBodyLimit = 65_536;

// Windows 的命令行长度有限，写索引或提交时一次传入全部字面路径，避免分批写入。
function pathInput(paths) {
  if (!paths.length || paths.some(file => !file || file.includes('\0'))) throw new Error('Git 路径不能为空或包含 NUL');
  return { input: paths.join('\0') + '\0' };
}

function runWithPaths(run, args, paths) {
  return run(['--literal-pathspecs', ...args, '--pathspec-from-file=-', '--pathspec-file-nul'], pathInput(paths));
}

/** 去掉会把命令重定向到其他仓库的 GIT_* 变量。 */
function isolatedEnvironment(env = process.env) {
  const isolated = { ...env };
  for (const name of ['GIT_DIR', 'GIT_COMMON_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY',
    'GIT_ALTERNATE_OBJECT_DIRECTORIES', 'GIT_NAMESPACE', 'GIT_PREFIX']) delete isolated[name];
  return isolated;
}

function isolatedGit(root, args) {
  return spawnSync('git', ['--no-optional-locks', '-c', 'core.fsmonitor=false', '-c', 'core.untrackedCache=false',
    '-C', root, ...args], { env: isolatedEnvironment(), encoding: 'buffer', maxBuffer: 32 * 1024 * 1024, windowsHide: true });
}

const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

/**
 * 读取项目本地仓库的 HEAD、分支、索引与工作区状态摘要，供迁移在预览和应用之间复核。
 * moving 为 true 时项目目录将整体下移，须为独立 .git 目录且没有外部工作树或对象库。
 */
export function repositoryIdentity(root, moving) {
  const dotGit = path.join(root, '.git');
  const entry = fs.lstatSync(dotGit, { throwIfNoEntry: false });
  if (!entry) {
    if (moving && isolatedGit(root, ['rev-parse', '--show-toplevel']).status === 0) {
      throw new Error('项目属于外层 Git 工作区，请选择独立项目的 Git 根');
    }
    return null;
  }
  if (!entry.isDirectory()) {
    if (moving) throw new Error('目录迁移需要本地 .git 目录，当前项目由外部 Git 工作区管理');
    return null;
  }
  const worktree = isolatedGit(root, ['config', '--local', '--get', 'core.worktree']);
  if (moving && (worktree.status === 0 || ['commondir', 'worktrees', 'objects/info/alternates']
    .some(relative => fs.existsSync(path.join(dotGit, relative))))) {
    throw new Error('Git 项目声明了外部工作树或对象库，需先处理这些路径再迁移目录');
  }
  const head = isolatedGit(root, ['rev-parse', '--verify', 'HEAD']);
  const branch = isolatedGit(root, ['symbolic-ref', '--quiet', 'HEAD']);
  const status = isolatedGit(root, ['status', '--porcelain=v1', '-z', '--untracked-files=all', '--ignore-submodules=all']);
  if (status.status !== 0) throw new Error('无法读取项目 Git 状态：' + String(status.stderr || status.error?.message));
  const index = path.join(dotGit, 'index');
  return {
    head: head.status === 0 ? String(head.stdout).trim() : null,
    branch: branch.status === 0 ? String(branch.stdout).trim() : null,
    indexSha256: fs.existsSync(index) ? sha256(fs.readFileSync(index)) : null,
    statusSha256: sha256(status.stdout),
  };
}

export function initializeWorkspaceRepository(root) {
  const env = isolatedEnvironment();
  const enclosing = runGit(root, ['rev-parse', '--show-toplevel'], { env, check: false });
  if (enclosing.returncode === 0) throw new Error('新 Monorepo 不能创建在现有 Git 仓库内');
  runGit(root, ['init', '--initial-branch=main', '--template='], { env });
}

export function git({ root, initialization = false, env = process.env }) {
  if (initialization) return initializationDriver(root, env);
  const repo = resolveRepository(root);
  const run = (args, options) => runGit(repo.root, args, { env, ...options });
  const oid = ref => {
    const result = run(['rev-parse', '--verify', '--quiet', ref], { check: false });
    return result.returncode === 0 ? result.stdout.trim() : null;
  };

  function branchPosition(expected, { baseline = false, shippingChannel } = {}) {
    const ref = run(['symbolic-ref', '--quiet', 'HEAD'], { check: false }).stdout.trim();
    if (!ref.startsWith('refs/heads/') && (ref || shippingChannel === undefined)) {
      throw new Error('需要切换到 Git 工作分支');
    }
    const branch = ref ? ref.slice('refs/heads/'.length) : null;
    if (branch && expected !== undefined && branch !== expected && branch !== shippingChannel) {
      throw new Error('请切换到本次已确认的分支 ' + expected);
    }
    for (const name of ['MERGE_HEAD', 'CHERRY_PICK_HEAD', 'REVERT_HEAD']) {
      if (oid(name)) throw new Error('仓库有未完成的 Git 操作：' + name);
    }
    const gitDirectory = run(['rev-parse', '--absolute-git-dir']).stdout.trimEnd();
    for (const name of ['rebase-merge', 'rebase-apply', 'sequencer']) {
      if (fs.lstatSync(path.join(gitDirectory, name), { throwIfNoEntry: false })) {
        throw new Error('仓库有未完成的 Git 操作：' + name);
      }
    }
    if (!baseline && run(['status', '--porcelain=v1', '--untracked-files=all']).stdout) {
      throw new Error('推送或发布需要干净的工作区');
    }
    const head = oid('HEAD');
    if (!baseline && !head) throw new Error('推送或发布需要已提交源码');
    return { branch, head };
  }

  const inspectBranch = expected => branchPosition(expected);

  function inspect(branch, tag) {
    run(['check-ref-format', 'refs/heads/' + branch]);
    const { head } = inspectBranch(branch);
    return { head, parent: oid('HEAD^'), tagged: oid('refs/tags/' + tag + '^{commit}') };
  }

  function inspectShip(branch, channel, tag) {
    run(['check-ref-format', 'refs/heads/' + branch]);
    const { head } = branchPosition(branch, { shippingChannel: channel });
    // Shallow checkouts retain the parent in the commit object even when Git cannot resolve HEAD^.
    const headers = run(['--no-replace-objects', 'cat-file', 'commit', head]).stdout.split('\n\n', 1)[0];
    const parent = headers.split('\n').find(line => line.startsWith('parent '))?.slice('parent '.length) ?? null;
    return { head, parent, tagged: oid('refs/tags/' + tag + '^{commit}') };
  }

  function inspectTaggedSource(tag) {
    const ref = 'refs/tags/' + tag;
    run(['check-ref-format', ref]);
    const position = branchPosition(undefined, { shippingChannel: null });
    const tagged = oid(ref + '^{commit}');
    if (!tagged || position.head !== tagged) throw new Error('当前提交与本次构建的标签不一致：' + tag);
    return { ...position, tagged };
  }

  function commit(paths, message) {
    validateCommitMessage(message);
    runWithPaths(run, ['add'], paths);
    // 提交后按 HEAD 取结果，避免长文件名的逐条摘要撑爆子进程输出缓冲。
    runWithPaths(run, ['commit', '--quiet', '-m', message, '--only'], paths);
    return oid('HEAD');
  }

  function commitCaseSensitiveBaseline(paths, message, { head, branch }, caseRemovedPaths) {
    if (!head) throw new Error('区分文件名大小写的基线需要已有 Git 提交');
    if (!caseRemovedPaths?.length || caseRemovedPaths.some(file => !paths.includes(file))) {
      throw new Error('区分文件名大小写的基线需要所选路径中的旧文件名');
    }
    validateCommitMessage(message);
    const ref = 'refs/heads/' + branch;
    const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'bifang-git-case-index-'));
    try {
      const format = run(['rev-parse', '--show-object-format']).stdout.trim();
      const objects = run(['rev-parse', '--path-format=absolute', '--git-path', 'objects']).stdout.trimEnd();
      const hooks = run(['rev-parse', '--path-format=absolute', '--git-path', 'hooks']).stdout.trimEnd();
      const environment = isolatedEnvironment(env);
      run(['init', '--bare', '--template=', '--object-format=' + format, temporary], { env: environment });
      const ownedHook = 'bifang-classify-commit';
      const hookFile = path.join(repo.commonDir, ownedHook);
      if (fs.lstatSync(hookFile, { throwIfNoEntry: false })?.isFile()) {
        fs.copyFileSync(hookFile, path.join(temporary, ownedHook));
      }
      for (const name of ['bifang-deslop-please', 'bifang-rust-check']) {
        const source = path.join(repo.commonDir, name);
        if (fs.existsSync(source)) fs.cpSync(source, path.join(temporary, name), { recursive: true });
      }
      const args = ['--git-dir=' + temporary, '--work-tree=' + repo.root,
        '-c', 'include.path=' + path.join(repo.commonDir, 'config'), '-c', 'core.bare=false',
        '-c', 'core.hooksPath=' + hooks, ...exactPathCase];
      const privateGit = (command, options) => run([...args, ...command], {
        env: { ...environment, GIT_OBJECT_DIRECTORY: objects }, ...options,
      });
      const prepare = (...command) => privateGit(command).stdout.trimEnd();
      prepare('symbolic-ref', 'HEAD', ref);
      prepare('update-ref', ref, head);
      prepare('read-tree', head);
      // On a case-insensitive filesystem, the deleted spelling still opens the new file.
      privateGit(['update-index', '--force-remove', '-z', '--stdin'], pathInput(caseRemovedPaths));
      const remaining = paths.filter(file => !caseRemovedPaths.includes(file));
      if (remaining.length) runWithPaths(privateGit, ['add'], remaining);
      const tree = prepare('write-tree');
      // commit --only rereads that spelling. Commit the private index against the reviewed parent instead.
      prepare('commit', '--quiet', '-m', message);
      const next = prepare('rev-parse', '--verify', ref + '^{commit}');
      if (prepare('rev-parse', '--verify', next + '^{tree}') !== tree) {
        throw new Error('提交 hook 更改了已审阅的 Workspace 基线文件，暂存区未被修改');
      }
      if (prepare('rev-parse', '--verify', next + '^') !== head || run(['symbolic-ref', '--quiet', 'HEAD']).stdout.trim() !== ref) {
        throw new Error('Workspace 基线分支已变化，暂存区未被修改，请重新预览');
      }
      try {
        run(['update-ref', '--no-deref', '-m', 'commit: ' + message, ref, next, head]);
      } catch (error) {
        throw new Error('无法更新已审阅的 Workspace 分支，暂存区未被修改：' + error.message, { cause: error });
      }
      try {
        if (run(['symbolic-ref', '--quiet', 'HEAD']).stdout.trim() !== ref || oid('HEAD') !== next) throw new Error('当前分支已变化');
        // A two-tree merge updates the real index under Git's lock and preserves unrelated staged changes.
        run([...exactPathCase, 'read-tree', '-i', '-m', head, next]);
      } catch (error) {
        throw new Error('Workspace 基线已提交至 ' + next + '，请核对暂存区：' + error.message, { cause: error });
      }
      return next;
    } finally {
      fs.rmSync(temporary, { recursive: true, force: true });
    }
  }

  function filesInScope(args, paths, { caseSensitive = false } = {}) {
    // diff、ls-files 和 ls-tree 不支持 --pathspec-from-file，只分批读取，给引号和固定参数留出空间。
    const batches = [];
    let remaining = 0;
    for (const file of paths) {
      const size = Buffer.byteLength(file) + 3;
      if (size > remaining) {
        batches.push([]);
        remaining = 16_384;
      }
      batches.at(-1).push(file);
      remaining -= size;
    }
    return batches.flatMap(batch => run([...(caseSensitive ? exactPathCase : []), '--literal-pathspecs', ...args, '--', ...batch])
      .stdout.split('\0').filter(Boolean));
  }

  function stagedFiles(paths, options) {
    // 回滚需要重命名两端的路径，无论它们是否在同一批。
    return filesInScope(['diff', '--cached', '--name-only', '-z', '--no-renames'], paths, options);
  }

  function baselineFiles(paths, options) {
    return [...new Set(filesInScope(['ls-files', '--cached', '--others', '--exclude-standard', '-z'], paths, options))].sort();
  }

  function changedBaselinePaths(paths) {
    if (!paths.length) return [];
    if (!oid('HEAD')) return baselineFiles(paths);
    const tracked = filesInScope(['diff', '--name-only', '--no-renames', '-z', 'HEAD'], paths);
    const untracked = filesInScope(['ls-files', '--others', '--exclude-standard', '-z'], paths);
    return [...new Set([...tracked, ...untracked])].sort();
  }

  function assertScopeUnstaged(paths, options) {
    const staged = stagedFiles(paths, options);
    if (staged.length) throw new Error('本轮基线路径已有暂存改动，请先审阅：' + staged.join('、'));
  }

  function baseline({ paths, fallbackUsername, position, caseSensitive = false, caseRemovedPaths }) {
    if (JSON.stringify(branchPosition(undefined, { baseline: true })) !== JSON.stringify(position)) {
      throw new Error('Workspace 基线准备后 Git 分支或提交发生变化');
    }
    assertScopeUnstaged(paths, { caseSensitive });
    bootstrapIdentity(root, { fallbackUsername });
    install(root, { replace: false });
    checkInstallation(root);
    try {
      const message = 'chore: 初始化 Workspace 子项目';
      return caseSensitive ? commitCaseSensitiveBaseline(paths, message, position, caseRemovedPaths) : commit(paths, message);
    } catch (error) {
      if (caseSensitive || oid('HEAD') !== position.head) throw error;
      const staged = stagedFiles(paths);
      if (staged.length) {
        if (position.head) runWithPaths(run, ['restore', '--staged'], staged);
        else runWithPaths(run, ['rm', '--cached', '--quiet', '-f', '--ignore-unmatch'], staged);
      }
      throw error;
    }
  }

  function tag(ref, head) {
    const existing = oid('refs/tags/' + ref + '^{commit}');
    if (existing && existing !== head) throw new Error('同名标签指向其他提交：' + ref);
    if (!existing) run(['tag', ref, head]);
    if (oid('refs/tags/' + ref + '^{commit}') !== head) throw new Error('标签复读与本地提交不一致');
  }

  function releaseChannelHead(channel, sourceHead) {
    if (!releaseChannels.has(channel)) throw new Error('无效的发布渠道分支：' + channel);
    const ref = 'refs/heads/' + channel;
    if (run(['symbolic-ref', '--quiet', ref], { check: false }).returncode === 0) {
      throw new Error('发布渠道须为直接引用：' + channel);
    }
    const previous = oid(ref);
    if (previous && previous !== sourceHead && run(['merge-base', '--is-ancestor', previous, sourceHead], { check: false }).returncode !== 0) {
      throw new Error('本地渠道分支无法快进：' + channel);
    }
    if (run(['worktree', 'list', '--porcelain', '-z']).stdout.split('\0').includes('branch ' + ref)) {
      throw new Error('其他工作树已检出发布渠道分支：' + channel);
    }
    return previous;
  }

  function releaseTagObject(name, head) {
    if (run(['config', '--bool', '--get', 'tag.gpgSign'], { check: false }).stdout.trim() !== 'true') return head;
    // Let git create the signed object without publishing its final ref ahead of the channel.
    const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'bifang-release-tag-'));
    try {
      const format = run(['rev-parse', '--show-object-format']).stdout.trim();
      run(['init', '--bare', '--template=', '--object-format=' + format, temporary]);
      const args = ['--git-dir=' + temporary, '-c', 'include.path=' + path.join(repo.commonDir, 'config')];
      const objects = run(['rev-parse', '--path-format=absolute', '--git-path', 'objects']).stdout.trimEnd();
      const options = { env: { ...env, GIT_OBJECT_DIRECTORY: objects } };
      run([...args, 'tag', '-s', '-m', name, '--', name, head], options);
      return run([...args, 'rev-parse', 'refs/tags/' + name], options).stdout.trim();
    } finally {
      fs.rmSync(temporary, { recursive: true, force: true });
    }
  }

  function finishRelease(branch, channel, name, head, previous) {
    if (!protectedBranches.has(branch)) throw new Error('发布来源须为 main 或 master');
    if (releaseChannelHead(channel, head) !== previous) throw new Error('本地发布渠道已变化，请重新预览');
    const tagRef = 'refs/tags/' + name;
    run(['check-ref-format', tagRef]);
    const existing = oid(tagRef);
    if (existing && oid(tagRef + '^{commit}') !== head) throw new Error('同名标签指向其他提交：' + name);
    const zero = '0'.repeat(head.length);
    const tagUpdate = existing ? 'verify ' + tagRef + ' ' + existing : 'create ' + tagRef + ' ' + releaseTagObject(name, head);
    run(['update-ref', '--no-deref', '--stdin'], { input: [
      'verify refs/heads/' + branch + ' ' + head,
      'update refs/heads/' + channel + ' ' + head + ' ' + (previous ?? zero),
      tagUpdate, '',
    ].join('\n') });
  }

  function remoteKnown(remote) {
    if (!/^[a-zA-Z0-9][a-zA-Z0-9._/-]*$/u.test(remote) ||
        !run(['remote']).stdout.trim().split(/\r?\n/u).includes(remote)) {
      throw new Error('需要显式指定已配置的 Git 远端');
    }
  }

  const remoteNames = () => run(['remote']).stdout.trim().split(/\r?\n/u).filter(Boolean);

  function resolveRemote(input, remotes = remoteNames()) {
    const remote = input ?? (remotes.includes('origin') ? 'origin' : remotes.length === 1 ? remotes[0] : undefined);
    remoteKnown(remote);
    return remote;
  }

  function remoteUrl(remote) {
    remoteKnown(remote);
    return run(['remote', 'get-url', '--', remote]).stdout.trim();
  }

  function isRemoteEmpty(remote) {
    remoteKnown(remote);
    return run(['ls-remote', '--', remote]).stdout.trim().length === 0;
  }

  function assertPushAllowed(remote, branch) {
    assertPushRemote(remote);
    if (protectedBranches.has(branch) && !isRemoteEmpty(remote)) {
      throw new Error(`远端 ${remote} 非空仓库，禁止直接向 ${branch} 推送；请切换到工作分支后再推送并创建 PR`);
    }
  }

  function queryRemoteRefs(remote, refs, options = []) {
    remoteKnown(remote);
    const queried = run(['ls-remote', ...options, '--', remote, ...refs]).stdout.trim();
    return new Map(queried.split(/\r?\n/u).filter(Boolean).map(line => line.split(/\s+/u).reverse()));
  }
  const remoteRefs = (remote, refs) => queryRemoteRefs(remote, refs, ['--refs']);

  function remoteDefaultBranch(remote, heads = remoteRefs(remote, ['refs/heads/*'])) {
    remoteKnown(remote);
    const symref = run(['ls-remote', '--symref', '--', remote, 'HEAD'], { check: false }).stdout.trim();
    const match = symref.match(/^ref:\s+refs\/heads\/([^\s]+)\tHEAD$/mu);
    if (match && heads.has('refs/heads/' + match[1])) return match[1];
    for (const candidate of ['main', 'master']) {
      if (heads.has('refs/heads/' + candidate)) return candidate;
    }
    const first = [...heads.keys()].sort()[0];
    return first ? first.slice('refs/heads/'.length) : null;
  }

  function mainBranch(remote, defaultBranch = remoteDefaultBranch(remote)) {
    let base = defaultBranch;
    if (!protectedBranches.has(base)) {
      const heads = remoteRefs(remote, ['refs/heads/main', 'refs/heads/master']);
      base = ['main', 'master'].find(name => heads.has('refs/heads/' + name));
    }
    if (!base) throw new Error('远端需要已提交的 main 或 master；空仓库请先推送初始主分支');
    return base;
  }

  function fetchObjects(remote, heads) {
    const missing = heads.filter(head => !oid(head + '^{commit}'));
    if (missing.length) run(['fetch', '--no-tags', '--no-write-fetch-head', '--refmap=', '--', remote, ...missing]);
  }

  function githubRepoSlug(url) {
    const https = url.match(/^https:\/\/github\.com\/([a-z0-9-]+\/[a-z0-9_.-]+?)(?:\.git)?\/?$/iu);
    if (https) return https[1];
    const ssh = url.match(/^(?:git@github\.com:|ssh:\/\/git@github\.com\/)([a-z0-9-]+\/[a-z0-9_.-]+?)(?:\.git)?\/?$/iu);
    return ssh ? ssh[1] : null;
  }

  function assertPushRemote(remote) {
    const readUrl = remoteUrl(remote);
    const destinations = run(['remote', 'get-url', '--push', '--all', '--', remote]).stdout.trim().split(/\r?\n/u);
    const readSlug = githubRepoSlug(readUrl)?.toLowerCase();
    if (destinations.length !== 1 || (destinations[0] !== readUrl &&
        (!readSlug || githubRepoSlug(destinations[0])?.toLowerCase() !== readSlug))) {
      throw new Error('请配置读写指向同一仓库的单个远端，以核对待推送或清理的分支');
    }
  }

  const ancestorOf = (older, newer) => older === newer ||
    run(['--no-replace-objects', 'merge-base', '--is-ancestor', older, newer], { check: false }).returncode === 0;

  function directRef(ref) {
    if (run(['symbolic-ref', '--quiet', ref], { check: false }).returncode === 0) {
      throw new Error('Git 操作需要直接引用，当前为符号引用：' + ref);
    }
    return oid(ref);
  }

  function fetchTrackingBranch(remote, branch) {
    const tracking = 'refs/remotes/' + remote + '/' + branch;
    // 更新符号跟踪引用可能移动被检出的本地分支。
    directRef(tracking);
    run(['fetch', '--no-tags', '--no-write-fetch-head', '--refmap=', '--', remote, '+refs/heads/' + branch + ':' + tracking]);
    return directRef(tracking);
  }

  function syncPrimary({ remote: requestedRemote, base: requestedBase, expectedBaseHead }) {
    if (requestedBase !== undefined && !protectedBranches.has(requestedBase)) throw new Error('开发来源须为远端 main 或 master');
    const initial = branchPosition(undefined, { baseline: true });
    const remotes = remoteNames();
    if (requestedRemote === undefined && !remotes.length) return { status: 'no-remote', ...initial };
    const remote = resolveRemote(requestedRemote, remotes);
    const heads = remoteRefs(remote, ['refs/heads/main', 'refs/heads/master']);
    if (!heads.size && isRemoteEmpty(remote)) return { status: 'empty-remote', ...initial, remote };
    const base = requestedBase ?? remoteDefaultBranch(remote, heads);
    if (!heads.has('refs/heads/' + base)) throw new Error('远端不存在所选 main 或 master：' + (base ?? remote));
    const baseHead = fetchTrackingBranch(remote, base);
    if (!baseHead) throw new Error('无法获取远端主分支提交：' + remote + '/' + base);
    if (expectedBaseHead !== undefined && baseHead !== expectedBaseHead) throw new Error('PR 目标分支已变化，请重新预览推送');
    const current = branchPosition(undefined, { baseline: true });
    if (current.branch !== initial.branch || current.head !== initial.head) throw new Error('本地分支或提交在同步时发生变化，请重试');
    const details = { ...current, remote, base, baseHead };
    if (current.head && ancestorOf(baseHead, current.head)) return { status: 'up-to-date', ...details };
    if (run(['status', '--porcelain=v1', '--untracked-files=all', '--ignore-submodules=none']).stdout) {
      throw new Error('同步主分支需要干净的工作区，请保留并处理已有改动后重试');
    }
    const fastForwardOnly = protectedBranches.has(current.branch);
    if (!fastForwardOnly && current.head && !ancestorOf(current.head, baseHead)) refreshOwnedBranchHooks(repo.commonDir);
    // 仓库保存的合并策略可能忽略远端内容，这次合并使用 Git 的默认策略。
    const configIndex = Number(env.GIT_CONFIG_COUNT ?? 0);
    const mergeEnvironment = { ...env, GIT_CONFIG_COUNT: String(configIndex + 1),
      ['GIT_CONFIG_KEY_' + configIndex]: 'branch.' + current.branch + '.mergeOptions',
      ['GIT_CONFIG_VALUE_' + configIndex]: '' };
    try {
      run(['--no-replace-objects', 'merge', fastForwardOnly ? '--ff-only' : '--ff', '--no-edit', '--no-autostash', '--no-squash', '--commit',
        '--no-overwrite-ignore', '-m', primaryMergePrefix + remote + '/' + base, baseHead], { env: mergeEnvironment });
    } catch (error) {
      const conflicts = run(['diff', '--name-only', '--diff-filter=U', '-z']).stdout.split('\0').filter(Boolean);
      if (!conflicts.length) throw error;
      throw Object.assign(new Error(`合入 ${remote}/${base} 时遇到内容冲突，Git 已保留本地合并现场。` +
        `\n${conflicts.map(file => '- ' + JSON.stringify(file)).join('\n')}` +
        '\n核对双方改动并解决冲突，对解决文件运行 git add，使用 git -c core.editor=true merge --continue 完成合并，再重跑原命令。',
      { cause: error }), { code: 'BIFANG_MERGE_CONFLICT', conflicts });
    }
    const { branch, head } = branchPosition(undefined, { baseline: true });
    if (branch !== current.branch || !head || !ancestorOf(baseHead, head)) throw new Error('同步后无法确认本地分支包含远端主分支提交');
    return { status: 'synchronized', ...details, head };
  }

  function releaseSource(inputRemote, inputBranch) {
    const remote = resolveRemote(inputRemote);
    assertPushRemote(remote);
    const branch = inputBranch ?? mainBranch(remote);
    if (!protectedBranches.has(branch)) throw new Error('发布来源须为远端 main 或 master');
    const ref = 'refs/heads/' + branch;
    const head = remoteRefs(remote, [ref]).get(ref);
    if (!head) throw new Error('远端不存在发布来源分支：' + branch);
    fetchObjects(remote, [head]);
    return { remote, branch, head };
  }

  function canAdvanceReleaseRef(previous, head) {
    return !previous || ancestorOf(previous, head);
  }

  function syncReleaseSource(source) {
    const { remote, branch, head } = source;
    if (!protectedBranches.has(branch)) throw new Error('发布来源须为远端 main 或 master');
    const ref = 'refs/heads/' + branch;
    if (remoteRefs(remote, [ref]).get(ref) !== head) throw new Error('远端发布来源已变化，请重新预览');
    const position = branchPosition(undefined, { shippingChannel: null });
    const previous = directRef(ref);
    if (!canAdvanceReleaseRef(previous, head)) {
      throw new Error('本地 ' + branch + ' 包含尚未合入远端的提交；请通过工作分支处理后重新发布');
    }
    if (fetchTrackingBranch(remote, branch) !== head) throw new Error('远端发布来源已变化，请重新预览');
    if (!previous) {
      run(['switch', '--no-overwrite-ignore', '--no-track', '-c', branch, head]);
    } else {
      if (position.branch !== branch) run(['switch', '--no-overwrite-ignore', '--no-guess', '--', branch]);
      if (inspectBranch(branch).head !== previous) throw new Error('本地发布来源已变化，请重新预览');
      if (head !== previous) run(['merge', '--ff-only', '--no-autostash', '--no-overwrite-ignore', head]);
    }
    const current = inspectBranch(branch);
    if (current.head !== head) throw new Error('本地与远端发布来源不一致');
    return current;
  }

  function planReleaseRefs(source, channel, tagName) {
    const { remote, branch, head } = source;
    if (!protectedBranches.has(branch) || !releaseChannels.has(channel)) {
      throw new Error('发布推送必须从远端 main 或 master 到 test、beta 或 release');
    }
    const sourceRef = 'refs/heads/' + branch;
    const channelRef = 'refs/heads/' + channel;
    const tagRef = tagName === undefined ? null : 'refs/tags/' + tagName;
    if (tagRef) run(['check-ref-format', tagRef]);
    const remoteSnapshot = remoteRefs(remote, [sourceRef, channelRef, ...(tagRef ? [tagRef] : [])]);
    if (remoteSnapshot.get(sourceRef) !== head) throw new Error('远端发布来源已变化，请重新预览');
    const localChannel = directRef(channelRef);
    const remoteChannel = remoteSnapshot.get(channelRef) ?? null;
    if (remoteChannel) fetchObjects(remote, [remoteChannel]);
    if (!canAdvanceReleaseRef(localChannel, head)) throw new Error('本地渠道分支无法快进：' + channel);
    if (!canAdvanceReleaseRef(remoteChannel, head)) throw new Error('远端渠道分支无法快进：' + channel);
    const localTag = tagRef ? directRef(tagRef) : null;
    const remoteTag = tagRef ? remoteSnapshot.get(tagRef) ?? null : null;
    if (remoteTag && remoteTag !== localTag) fetchObjects(remote, [remoteTag]);
    if ((localTag && oid(localTag + '^{commit}') !== head) || (remoteTag && oid(remoteTag + '^{commit}') !== head)) {
      throw new Error('同名标签指向其他提交：' + tagName);
    }
    if (localTag && remoteTag && localTag !== remoteTag) throw new Error('本地与远端同名标签对象不一致：' + tagName);
    return { localChannel, remoteChannel, localTag, remoteTag };
  }

  function describePullRequest(remote, { branch, head, base, title, body } = {}) {
    if (isRemoteEmpty(remote)) return null;
    const targetBase = base ?? mainBranch(remote);
    run(['check-ref-format', 'refs/heads/' + targetBase]);
    if (targetBase === branch) throw new Error('PR 目标不能是当前开发分支');
    const ref = 'refs/heads/' + targetBase;
    const baseHead = remoteRefs(remote, [ref]).get(ref);
    if (!baseHead) throw new Error('远端不存在所选 PR 目标分支：' + targetBase);
    fetchObjects(remote, [baseHead]);
    const range = baseHead + '..' + head;
    const commits = run(['log', '--format=%h %s', range]).stdout.trim().split(/\r?\n/u).filter(Boolean);
    if (!commits.length) throw new Error('当前分支没有目标分支之外的提交，无法创建 PR');
    const files = run(['-c', 'core.quotePath=false', 'diff', '--name-status', baseHead + '...' + head])
      .stdout.trim().split(/\r?\n/u).filter(Boolean);
    const type = branchType(branch);
    const prefix = { feature: 'feat', fixed: 'fix', reconstructor: 'refactor' }[type];
    const firstSubject = commits.map(line => line.replace(/^[a-f0-9]+\s+/u, ''))
      .find(subject => !subject.startsWith(primaryMergePrefix)) ?? branch;
    const description = title?.trim() || firstSubject;
    assertReadyPullRequestTitle(description);
    const prTitle = prefix && !/^[a-z]+(?:\([^)]*\))?!?:\s/u.test(description)
      ? prefix + ': ' + description : description;
    let introduction = body?.trim() ?? '';
    let commitLines = commits.map(line => `- ${line}`).join('\n');
    let fileLines = files.length ? files.map(line => `- ${line}`).join('\n') : '- 无变更文件记录';
    const renderBody = (intro = introduction) => [
      ...(intro ? [intro, ''] : []),
      '## 本次改动内容',
      '',
      `- 源分支：\`${branch}\``,
      `- 目标分支：\`${targetBase}\``,
      '',
      '### 提交记录',
      commitLines,
      '',
      '### 变更文件',
      fileLines,
      ...(type ? ['', 'Bifang-Change-Type: ' + type] : []),
    ].join('\n');

    // Bound UTF-8 bytes conservatively for GitHub's PR body limit.
    const overLimit = () => Buffer.byteLength(renderBody()) > pullRequestBodyLimit;
    const fileSummary = `- 共 ${files.length} 个文件，详细路径见 PR 的文件差异。`;
    if (Buffer.byteLength(fileLines) > Buffer.byteLength(fileSummary) && overLimit()) fileLines = fileSummary;
    const commitSummary = `- 共 ${commits.length} 条提交，详细记录见 PR 的提交列表。`;
    if (Buffer.byteLength(commitLines) > Buffer.byteLength(commitSummary) && overLimit()) commitLines = commitSummary;
    if (overLimit()) {
      const notice = '已省略正文末尾内容。';
      let remaining = pullRequestBodyLimit - Buffer.byteLength(renderBody(notice)) - 2;
      let end = 0;
      for (const character of introduction) {
        remaining -= Buffer.byteLength(character);
        if (remaining < 0) break;
        end += character.length;
      }
      introduction = [introduction.slice(0, end).trimEnd(), notice].join('\n\n');
    }
    return { base: targetBase, baseHead, head: branch, title: prTitle, body: renderBody(), commits, files };
  }

  function spawnPrCli(cli, args) {
    const settings = { cwd: repo.root, env, encoding: 'utf8', maxBuffer: 4 * 1024 * 1024 };
    if (process.platform === 'win32' && /\.[cm]?js$/iu.test(cli)) {
      return spawnSync(process.execPath, ['--', cli, ...args], settings);
    }
    return spawnSync(cli, args, settings);
  }

  function runPrCli(cli, args) {
    const result = spawnPrCli(cli, args);
    if (result.error?.code === 'ENOENT') {
      throw new Error(`未找到 PR 工具 ${cli}，请配置并登录 PR CLI`);
    }
    if (result.error) throw new Error(`创建 PR 失败：${result.error.message}`);
    if (result.status !== 0) {
      throw new Error(`创建 PR 失败：${(result.stderr || result.stdout || '').trim() || '未知错误'}`);
    }
    return result.stdout.trim();
  }

  function callGitea(remote, action, pr, head) {
    const result = spawnSync(process.execPath, [giteaScript], {
      cwd: repo.root, env: isolatedEnvironment(env), timeout: 45000, maxBuffer: 1024 * 1024, encoding: 'utf8',
      input: JSON.stringify({ remote, action, pr, head }),
    });
    if (result.status !== 0) throw new Error('Gitea PR 处理进程失败');
    let reply;
    try { reply = JSON.parse(result.stdout); } catch { throw new Error('Gitea PR 处理进程返回无效结果'); }
    if (reply?.error) throw new Error(reply.error);
    return reply;
  }

  const giteaHosts = new Map();
  function prTool(remote) {
    const url = remoteUrl(remote);
    const repoSlug = githubRepoSlug(url);
    if (repoSlug) return { cli: env.BIFANG_PR_CLI || 'gh', repoArgs: ['--repo', 'github.com/' + repoSlug] };
    if (url.startsWith('https://')) {
      if (!giteaHosts.has(url)) giteaHosts.set(url, callGitea(url, 'detect'));
      if (giteaHosts.get(url)) return { gitea: url };
    }
    return env.BIFANG_PR_CLI ? { cli: env.BIFANG_PR_CLI, repoArgs: [], custom: true } : null;
  }

  const prToolAvailable = remote => Boolean(prTool(remote));

  const prMetadataTool = tool => tool.repoArgs.length ? { ...tool, cli: 'gh', custom: false } : tool;

  function openPullRequests(remote, pr, tool = prTool(remote)) {
    if (!tool) throw new Error('请为所选远端配置兼容 gh 的 BIFANG_PR_CLI 以核对已有 PR');
    if (tool.gitea) return { ...tool, existing: callGitea(tool.gitea, 'open', pr) };
    const selected = prMetadataTool(tool);
    const { cli, repoArgs } = selected;
    const limit = 1000;
    const listed = runPrCli(cli, ['pr', 'list', ...repoArgs, '--head', pr.head,
      '--state', 'open', '--limit', String(limit), '--json', 'url,number,baseRefName,isCrossRepository,isDraft']);
    const pulls = JSON.parse(listed);
    if (!Array.isArray(pulls)) throw new Error('PR CLI 返回了无效的 PR 列表');
    if (pulls.length >= limit) throw new Error('PR 列表达到查询上限，无法确认工作分支的全部 PR 状态');
    let existing;
    for (const pull of pulls) {
      if (pull?.isCrossRepository === true) continue;
      assertReadyPullRequest(pull?.isDraft, pull?.url);
      if (!pull.url || !pull.baseRefName) throw new Error('PR CLI 未返回 PR 地址或目标分支');
      if (pull.baseRefName === pr.base) existing ??= pull;
    }
    return { ...selected, existing };
  }

  function verifyReadyPullRequest({ cli, repoArgs }, target, url) {
    let detail;
    try {
      detail = JSON.parse(runPrCli(cli, ['pr', 'view', target, ...repoArgs, '--json', 'isDraft']));
    } catch (error) {
      throw new Error('无法核对 PR 草稿状态，请确认 PR CLI 支持 pr view --json isDraft：' + url, { cause: error });
    }
    assertReadyPullRequest(detail?.isDraft, url);
  }

  function createPullRequest(remote, pr) {
    if (!pr) return { status: 'skipped', reason: '远端为空仓库首次初始化推送，无基线分支可创建 PR' };
    assertReadyPullRequestTitle(pr.title);
    let temp;
    try {
      const contents = { base: pr.base, head: pr.head, title: pr.title, body: pr.body };
      const tool = prTool(remote);
      if (!tool) {
        return { status: 'skipped', reason: '远端未识别为 GitHub 或 HTTPS Gitea，工作分支已推送，请在远端平台手动创建 PR 并直接设为可评审', ...contents };
      }
      if (tool.gitea) return { ...callGitea(tool.gitea, 'upsert', pr), ...contents };
      const delivery = openPullRequests(remote, pr, tool);
      const { cli, repoArgs, existing, custom } = delivery;
      if (custom && !existing) {
        return { status: 'skipped', reason: '兼容 PR CLI 只处理已有可评审 PR，工作分支已推送，请在远端平台手动创建 PR 并直接设为可评审', ...contents };
      }
      const args = ['--title', pr.title];
      if (custom) args.push('--body', pr.body);
      else {
        temp = fs.mkdtempSync(path.join(os.tmpdir(), 'bifang-pr-'));
        const file = path.join(temp, 'body.md');
        fs.writeFileSync(file, pr.body, { mode: 0o600 });
        args.push('--body-file', file);
      }
      if (existing) {
        const target = String(existing.number ?? existing.url);
        runPrCli(cli, ['pr', 'edit', target, ...repoArgs, ...args]);
        verifyReadyPullRequest(delivery, target, existing.url);
        return { status: 'updated', url: existing.url, number: existing.number, ...contents };
      }
      const url = runPrCli(cli, ['pr', 'create', ...repoArgs, '--base', pr.base, '--head', pr.head, '--draft=false', ...args]);
      if (!url) throw new Error('PR CLI 未返回新建 PR 地址');
      verifyReadyPullRequest(delivery, url, url);
      return { status: 'created', url, ...contents };
    } catch (error) {
      throw new Error('工作分支已推送，但 PR 未确认完成。修复后重新执行 push，会创建或更新同一 PR：' + error.message);
    } finally {
      if (temp) fs.rmSync(temp, { recursive: true, force: true });
    }
  }

  const disallowedMergeStrategyPattern = /(?:merge commits?|squash merges?|rebase merges?) (?:are )?not allowed|not allowed to create (?:merge commits?|squash merges?|rebase merges?)/iu;
  const skippedAutoMergePattern = /permission|forbidden|\b403\b|not authorized|unauthorized|not accessible|access denied|must have write access|viewer.?cannot.?merge|not allowed to merge|only .*collaborators|branch protection|protected branch|policy prohibits|base branch policy|review(?:ing|s)? (?:is |are )?required|approving review|code owner|status check|required check|merge queue|not mergeable|cannot be merged|blocked|administrator privileges|--admin|unexpected pr command merge|unknown command.*merge|无权限|权限不足|不具备.*权限|没有.*权限|保护分支|需要审批|检查未通过/iu;

  function mergePullRequest(remote, prResult, { head } = {}) {
    if (!prResult || prResult.status === 'skipped') {
      return { status: 'skipped', reason: prResult?.reason ?? '未创建 PR，跳过自动合并' };
    }
    const tool = prTool(remote);
    if (!tool) {
      return { status: 'skipped', reason: '未配置可用的 PR CLI，已略过自动合并' };
    }
    if (tool.gitea) return { url: prResult.url, number: prResult.number, ...callGitea(tool.gitea, 'merge', prResult, head) };
    const { cli, repoArgs } = tool;
    const review = prMetadataTool(tool);
    const target = String(prResult.number ?? prResult.url);
    const strategies = ['--merge', '--squash', '--rebase'];
    let lastError = '';
    for (const strategy of strategies) {
      verifyReadyPullRequest(review, target, prResult.url);
      const args = ['pr', 'merge', target, ...repoArgs, strategy, ...(head ? ['--match-head-commit', head] : [])];
      const result = spawnPrCli(cli, args);
      if (result.status === 0) {
        const detail = spawnPrCli(review.cli, ['pr', 'view', target, ...repoArgs, '--json', 'state,headRefOid,mergeCommit,isDraft']);
        if (detail.status !== 0) throw new Error('合并命令已返回成功，无法核对远端 PR 状态：' + prResult.url);
        let observed;
        try { observed = JSON.parse(detail.stdout); } catch { throw new Error('PR CLI 返回无效的合并状态：' + prResult.url); }
        assertReadyPullRequest(observed?.isDraft, prResult.url);
        if (head && observed.headRefOid !== head) throw new Error('远端 PR 源提交与待合并提交不一致：' + prResult.url);
        if (observed.state === 'OPEN') {
          return { status: 'pending', reason: '远端 PR 仍处于打开状态，等待确认合并', url: prResult.url };
        }
        if (observed.state !== 'MERGED' || !/^[a-f0-9]{40}(?:[a-f0-9]{24})?$/u.test(observed.mergeCommit?.oid)) {
          throw new Error('远端未确认 PR 合并：' + prResult.url);
        }
        return {
          status: 'merged',
          strategy: strategy.slice(2),
          url: prResult.url,
          ...(prResult.number !== undefined ? { number: prResult.number } : {}),
        };
      }
      const message = (result.stderr || result.stdout || result.error?.message || '').trim() || '未知错误';
      lastError = message;
      if (disallowedMergeStrategyPattern.test(message)) continue;
      if (skippedAutoMergePattern.test(message)) {
        verifyReadyPullRequest(review, target, prResult.url);
        return { status: 'skipped', reason: '当前账号不具备自动合并权限或受仓库策略限制，已略过自动合并：' + message };
      }
      throw new Error('工作分支已推送且 PR 已就绪，但自动合并 PR 失败：' + message);
    }
    verifyReadyPullRequest(review, target, prResult.url);
    return { status: 'skipped', reason: '仓库不允许默认自动合并策略，已略过自动合并：' + lastError };
  }

  function occupiedInOtherWorktree(ref) {
    const currentRoot = fs.realpathSync(repo.root);
    let worktreePath = null;
    for (const entry of run(['worktree', 'list', '--porcelain', '-z']).stdout.split('\0')) {
      if (entry.startsWith('worktree ')) worktreePath = fs.realpathSync(entry.slice('worktree '.length));
      else if (entry === 'branch ' + ref && worktreePath && worktreePath !== currentRoot) return true;
      else if (!entry) worktreePath = null;
    }
    return false;
  }

  function finishPushCleanup(remote, { branch, head, base, merged = false } = {}) {
    if (!base || protectedBranches.has(branch)) {
      return { status: 'skipped', reason: '当前为主分支或无目标主分支，无需切换或清理业务分支' };
    }
    const current = inspectBranch(branch);
    if (current.head !== head) throw new Error('推送收尾前本地分支提交发生变化：' + branch);
    const baseRef = 'refs/heads/' + base;
    if (occupiedInOtherWorktree(baseRef)) {
      return { status: 'skipped', reason: `其他工作树已检出主分支 ${base}，保留当前业务分支 ${branch}` };
    }
    const latestBaseHead = fetchTrackingBranch(remote, base);
    if (!latestBaseHead) throw new Error('无法获取远端主分支提交：' + remote + '/' + base);
    const localBase = directRef(baseRef);
    let primaryAligned = true;
    let primaryWarning;
    if (!localBase) {
      run(['switch', '--no-overwrite-ignore', '--no-track', '-c', base, latestBaseHead]);
    } else {
      run(['switch', '--no-overwrite-ignore', '--no-guess', '--', base]);
      if (localBase !== latestBaseHead) {
        if (ancestorOf(localBase, latestBaseHead)) {
          run(['merge', '--ff-only', '--no-autostash', '--no-overwrite-ignore', latestBaseHead]);
        } else {
          primaryAligned = false;
          primaryWarning = `本地 ${base} 包含尚未合入远端的提交，已切回本地 ${base} 但未快进覆盖`;
        }
      }
    }
    const switched = inspectBranch(base);
    const branchRef = 'refs/heads/' + branch;
    let localDeleted = false;
    let localRetainedReason;
    if (occupiedInOtherWorktree(branchRef)) {
      localRetainedReason = `其他工作树已检出业务分支 ${branch}，已保留本地分支`;
    } else if (oid(branchRef) === head) {
      run(['update-ref', '--no-deref', '-d', branchRef, head]);
      run(['config', '--remove-section', 'branch.' + branch], { check: false });
      localDeleted = true;
    } else {
      localRetainedReason = `本地业务分支 ${branch} 提交已变化，已保留本地分支`;
    }
    let remoteDeleted = false;
    let remoteRetainedReason;
    if (merged) {
      const currentRemote = remoteRefs(remote, [branchRef]).get(branchRef) ?? null;
      if (!currentRemote) {
        remoteDeleted = true;
      } else if (currentRemote === head) {
        const deleted = run(['push', '--no-follow-tags', '--force-with-lease=' + branchRef + ':' + head, '--', remote, ':' + branchRef],
          { check: false });
        if (deleted.returncode === 0 && !remoteRefs(remote, [branchRef]).has(branchRef)) {
          remoteDeleted = true;
        } else {
          remoteRetainedReason = '远端业务分支清理未完成：' + (deleted.stderr || deleted.stdout || '未知错误').trim();
        }
      } else {
        remoteRetainedReason = `远端业务分支 ${branch} 包含新提交，已保留远端分支`;
      }
    } else {
      remoteRetainedReason = 'PR 尚未合并，保留远端业务分支';
    }
    return {
      status: 'completed',
      switchedTo: switched.branch,
      head: switched.head,
      baseHead: latestBaseHead,
      primaryAligned,
      ...(primaryWarning ? { primaryWarning } : {}),
      branch,
      localDeleted,
      ...(localRetainedReason ? { localRetainedReason } : {}),
      remoteDeleted,
      ...(remoteRetainedReason ? { remoteRetainedReason } : {}),
    };
  }

  function mergedPullRequest(remote, base, baseHead, branch, head) {
    let tool;
    try {
      tool = prTool(remote);
      if (tool?.gitea) {
        const merged = callGitea(tool.gitea, 'merged', { base, head: branch }, head);
        return merged && ancestorOf(merged.mergeHead, baseHead) ? { number: merged.number, mergeHead: merged.mergeHead } : null;
      }
    } catch { return null; }
    if (!tool) return null;
    const { cli, repoArgs } = prMetadataTool(tool);
    const args = ['pr', 'list', ...repoArgs, '--base', base, '--head', branch, '--state', 'merged',
      '--json', 'number,headRefName,headRefOid,baseRefName,mergeCommit,isCrossRepository'];
    const result = spawnPrCli(cli, args);
    if (result.status !== 0) return null;
    let pulls;
    try { pulls = JSON.parse(result.stdout); } catch { return null; }
    if (!Array.isArray(pulls)) return null;
    const match = pulls.find(pr => pr?.isCrossRepository === false && pr.baseRefName === base &&
      pr.headRefName === branch && pr.headRefOid === head && /^[a-f0-9]{40}(?:[a-f0-9]{24})?$/u.test(pr.mergeCommit?.oid) &&
      run(['--no-replace-objects', 'merge-base', '--is-ancestor', pr.mergeCommit.oid, baseHead], { check: false }).returncode === 0);
    return match ? { number: match.number, mergeHead: match.mergeCommit.oid } : null;
  }

  function publishRefs(remote, targets, { atomic = false, expectedRefs = {} } = {}) {
    assertPushRemote(remote);
    const protectedTargets = targets
      .filter(({ ref }) => ref.startsWith('refs/heads/'))
      .map(({ ref }) => ref.slice('refs/heads/'.length))
      .filter(branch => protectedBranches.has(branch));
    if (protectedTargets.length && !isRemoteEmpty(remote)) {
      throw new Error(`远端 ${remote} 非空仓库，禁止直接向 ${protectedTargets.join('、')} 推送；请切换到工作分支后再推送并创建 PR`);
    }
    const leases = protectedTargets.map(branch => '--force-with-lease=refs/heads/' + branch + ':');
    for (const [ref, previous] of Object.entries(expectedRefs)) {
      leases.push('--force-with-lease=' + ref + ':' + (previous ?? ''));
    }
    const push = run(['push', '--no-follow-tags', '--recurse-submodules=no', ...leases, ...(atomic ? ['--atomic'] : []), '--', remote,
      ...targets.map(({ ref, expected }) => expected + ':' + ref)], { check: false });
    const actual = remoteRefs(remote, targets.map(({ ref }) => ref));
    const report = targets.map(item => ({ ...item, actual: actual.get(item.ref) ?? null }));
    if (report.some(item => item.actual !== item.expected)) {
      throw new Error('远端引用未完全对齐：' + JSON.stringify(report) + (push.returncode ? '\n' + push.stderr.trim() : ''));
    }
    return report;
  }

  function publish(remote, branch, channel, tagName, head) {
    if (!protectedBranches.has(branch) || !releaseChannels.has(channel)) {
      throw new Error('发布推送必须从 main 或 master 到 test、beta 或 release');
    }
    const ref = 'refs/tags/' + tagName;
    const tagOid = oid(ref);
    if (!tagOid || oid(ref + '^{commit}') !== head) throw new Error('标签与待推送源码提交不一致');
    return publishRefs(remote, [
      { ref: 'refs/heads/' + channel, expected: head },
      { ref, expected: tagOid },
    ], { atomic: true });
  }

  function publishRelease(source, channel, tagName, expectedRefs) {
    const { remote, branch, head } = source;
    if (typeof tagName !== 'string') throw new Error('发布需要指定标签');
    if (inspectBranch(branch).head !== head) throw new Error('本地发布来源已变化，请重新预览');
    const snapshot = planReleaseRefs(source, channel, tagName);
    if (expectedRefs && Object.keys(snapshot).some(key => expectedRefs[key] !== snapshot[key])) {
      throw new Error('发布渠道或标签在预览后发生变化');
    }
    const channelRef = 'refs/heads/' + channel;
    const tagRef = 'refs/tags/' + tagName;
    if (run(['worktree', 'list', '--porcelain', '-z']).stdout.split('\0').includes('branch ' + channelRef)) {
      throw new Error('其他工作树已检出发布渠道分支：' + channel);
    }
    const tagOid = snapshot.localTag ?? snapshot.remoteTag ?? releaseTagObject(tagName, head);
    if (remoteRefs(remote, ['refs/heads/' + branch]).get('refs/heads/' + branch) !== head) {
      throw new Error('远端发布来源已变化，请重新预览');
    }
    const refs = publishRefs(remote, [
      { ref: channelRef, expected: head },
      { ref: tagRef, expected: tagOid },
    ], { atomic: true, expectedRefs: { [channelRef]: snapshot.remoteChannel, [tagRef]: snapshot.remoteTag } });
    const zero = '0'.repeat(head.length);
    try {
      run(['update-ref', '--no-deref', '--stdin'], { input: [
        'verify refs/heads/' + branch + ' ' + head,
        'update ' + channelRef + ' ' + head + ' ' + (snapshot.localChannel ?? zero),
        'update ' + tagRef + ' ' + tagOid + ' ' + (snapshot.localTag ?? zero),
        '',
      ].join('\n') });
      if (directRef(channelRef) !== head || directRef(tagRef) !== tagOid || oid(tagRef + '^{commit}') !== head) {
        throw new Error('本地渠道或标签复读不一致');
      }
    } catch (error) {
      throw new Error('远端渠道和标签已发布，本地同步未完成；重新预览后可重试：' + error.message);
    }
    return { refs, remoteSourceHead: remoteRefs(remote, ['refs/heads/' + branch]).get('refs/heads/' + branch) ?? null };
  }

  function isStaleLock(directory) {
    const ownerFile = path.join(directory, 'owner.json');
    try {
      const owner = JSON.parse(fs.readFileSync(ownerFile, 'utf8'));
      if (!owner || owner.host !== os.hostname() || !Number.isInteger(owner.pid) || owner.pid <= 0) return false;
      try {
        process.kill(owner.pid, 0);
        return false;
      } catch (error) {
        return error?.code === 'ESRCH';
      }
    } catch {
      return false;
    }
  }

  async function withLock(callback) {
    const directory = path.join(repo.commonDir, 'bifang-release.lock');
    const acquire = () => {
      fs.mkdirSync(directory);
      fs.writeFileSync(path.join(directory, 'owner.json'), JSON.stringify({
        pid: process.pid, host: os.hostname(), createdAt: new Date().toISOString(),
      }) + '\n', { flag: 'wx' });
    };
    try {
      acquire();
    } catch (error) {
      if (error?.code === 'EEXIST' && isStaleLock(directory)) {
        fs.rmSync(directory, { recursive: true, force: true });
        acquire();
      } else {
        throw error;
      }
    }
    try { return await callback(); }
    finally { fs.rmSync(directory, { recursive: true, force: true }); }
  }

  function branchChanges(base, head, { fromMergeBase = false } = {}) {
    if (!base) return null;
    if (fromMergeBase) {
      const common = run(['--no-replace-objects', 'merge-base', base, head], { check: false });
      if (common.returncode !== 0) return null;
      base = common.stdout.trim();
    } else if (!ancestorOf(base, head)) {
      return null;
    }
    return run(['--no-replace-objects', 'diff', '--name-only', '--no-renames', '-z', base, head])
      .stdout.split('\0').filter(Boolean);
  }

  return { ...branchDriver({ run, oid, inspectBranch, mainBranch, remoteRefs, fetchObjects, commonDir: repo.commonDir }),
    nshHookFiles,
    installNshHook: files => installNshHook(run, repo.commonDir, files),
    installRustHook: files => installRustHook(run, repo.commonDir, files),
    ...cleanupDriver({ run, oid, mainBranch, remoteDefaultBranch, remoteRefs, fetchObjects, assertPushRemote, mergedPullRequest, commonDir: repo.commonDir }),
    readyPullRequestCreation: true,
    inspect, inspectShip, inspectTaggedSource, inspectBranch, commit, tag, releaseChannelHead, finishRelease, remoteKnown, isRemoteEmpty, assertPushAllowed,
    checkRefFormat: ref => run(['check-ref-format', ref]),
    remoteDefaultBranch, resolveRemote, describePullRequest, createPullRequest, mergePullRequest, finishPushCleanup,
    publish, releaseSource, syncReleaseSource, planReleaseRefs, publishRelease,
    withLock, oid, baseline, assertScopeUnstaged, syncPrimary,
    inspectBaseline: () => branchPosition(undefined, { baseline: true }),
    supportsCaseSensitiveBaseline: true,
    baselineFiles, changedBaselinePaths,
    readCommitted: (head, file) => run(['show', head + ':' + file]).stdout,
    committedPaths: (head, paths) => new Set(filesInScope(['ls-tree', '--name-only', '-z', head], paths)),
    remoteBranch: (remote, branch) => remoteRefs(remote, ['refs/heads/' + branch]).get('refs/heads/' + branch) ?? null,
    branchChanges,
    pushBranch: (remote, { branch, head }, pr) => {
      assertPushAllowed(remote, branch);
      const current = inspectBranch(branch);
      if (current.head !== head) throw new Error('待推送提交与当前工作分支不一致');
      if (!isRemoteEmpty(remote)) {
        if (pr === null) throw new Error('远端已初始化，请重新预览推送与 PR');
        const target = pr ?? describePullRequest(remote, { branch, head });
        assertReadyPullRequestTitle(target.title);
        if (target.head !== branch) throw new Error('PR 工作分支与待推送分支不一致');
        if (remoteRefs(remote, ['refs/heads/' + target.base]).get('refs/heads/' + target.base) !== target.baseHead) {
          throw Object.assign(new Error('PR 目标分支已变化，请重新同步后推送'),
            { code: protectedBranches.has(target.base) ? 'BIFANG_PR_BASE_CHANGED' : 'BIFANG_PR_TARGET_CHANGED' });
        }
        if (prToolAvailable(remote)) openPullRequests(remote, target);
      } else if (pr) {
        throw new Error('远端主分支已移除，请重新预览');
      }
      return publishRefs(remote, [{ ref: 'refs/heads/' + branch, expected: head }]);
    },
    versionTags: (version, prefix = 'v') => run(['tag', '--list', prefix + version, prefix + version + '-*'])
      .stdout.trim().split(/\r?\n/u).filter(Boolean),
    unstage(paths) {
      if (!paths.length) return;
      const staged = stagedFiles(paths);
      if (staged.length) runWithPaths(run, ['restore', '--staged'], staged);
    },
    commitFiles: head => run(['diff-tree', '--no-commit-id', '--name-only', '-z', '-r', head]).stdout.split('\0').filter(Boolean) };
}

function initializationDriver(root, env) {
  const location = path.join(root, '.git');
  const run = (args, options) => runGit(root, args, { env, ...options });
  function files() {
    if (fs.lstatSync(location, { throwIfNoEntry: false })) throw new Error('项目已存在 Git 仓库');
    const temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'bifang-git-index-'));
    try {
      runGit(temporary, ['init', '--bare', '--template=']);
      const result = run(['--git-dir=' + temporary, '--work-tree=' + root,
        'ls-files', '--others', '--exclude-standard', '-z']);
      return result.stdout.split('\0').filter(Boolean).sort();
    } finally {
      fs.rmSync(temporary, { recursive: true, force: true });
    }
  }
  function baseline({ paths, fallbackUsername, rustHook }) {
    fs.mkdirSync(location);
    const created = fs.lstatSync(location);
    try {
      run(['init', '--initial-branch=main']);
      const repo = resolveRepository(root);
      bootstrapIdentity(root, { fallbackUsername });
      install(root, { replace: false });
      checkInstallation(root);
      if (rustHook) installRustHook(run, repo.commonDir, rustHook);
      const message = 'chore: 初始化项目';
      validateCommitMessage(message);
      runWithPaths(run, ['add'], paths);
      run(['commit', '--quiet', '-m', message]);
      const head = run(['rev-parse', 'HEAD']).stdout.trim();
      if (run(['status', '--porcelain=v1', '--untracked-files=all']).stdout ||
          run(['rev-list', '--count', 'HEAD']).stdout.trim() !== '1' ||
          run(['remote']).stdout) throw new Error('Git 初始基线复核失败，HEAD 为 ' + head);
      return { branch: 'main', head };
    } catch (error) {
      if (runGit(root, ['rev-parse', '--verify', 'HEAD'], { check: false }).returncode === 0) throw error;
      const current = fs.lstatSync(location, { throwIfNoEntry: false });
      if (current?.dev === created.dev && current.ino === created.ino) fs.rmSync(location, { recursive: true, force: false });
      throw error;
    }
  }
  return { files, baseline };
}
