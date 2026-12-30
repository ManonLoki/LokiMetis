import fs from 'node:fs';
import path from 'node:path';

function occupiedBranches(run, commonDir) {
  const occupied = new Set(run(['worktree', 'list', '--porcelain', '-z']).stdout.split('\0')
    .filter(value => value.startsWith('branch ')).map(value => value.slice(7)));
  // A worktree temporarily detaches HEAD during rebase and bisect, but still owns these refs.
  const linked = path.join(commonDir, 'worktrees');
  const directories = [commonDir, ...(fs.existsSync(linked) ? fs.readdirSync(linked, { withFileTypes: true })
    .filter(entry => entry.isDirectory()).map(entry => path.join(linked, entry.name)) : [])];
  for (const dir of directories) {
    for (const relative of ['rebase-merge/head-name', 'rebase-apply/head-name', 'rebase-merge/update-refs', 'BISECT_START']) {
      const file = path.join(dir, relative);
      if (!fs.existsSync(file)) continue;
      const lines = fs.readFileSync(file, 'utf8').trim().split(/\r?\n/u);
      for (const ref of lines.filter(line => line.startsWith('refs/heads/'))) occupied.add(ref);
      if (relative === 'BISECT_START') occupied.add('refs/heads/' + lines[0]);
    }
  }
  return occupied;
}

/** Delete only refs whose reviewed tips are still contained in the chosen remote primary. */
export function cleanupDriver({ run, oid, mainBranch, remoteDefaultBranch, remoteRefs, fetchObjects, assertPushRemote, mergedPullRequest, commonDir }) {
  function planCleanup(remote = 'origin') {
    assertPushRemote(remote);
    const remoteHeads = remoteRefs(remote, ['refs/heads/*']);
    const defaultBranch = remoteDefaultBranch(remote);
    const base = mainBranch(remote, defaultBranch);
    const baseHead = remoteHeads.get('refs/heads/' + base);
    if (!baseHead) throw new Error('远端主分支已变化，请重新预览');
    fetchObjects(remote, [baseHead]);
    const local = new Map();
    const output = run(['for-each-ref', '--format=%(refname)%09%(objectname)%09%(symref)%09%(upstream:remotename)', 'refs/heads/']).stdout;
    for (const row of output.trimEnd().split('\n').filter(Boolean)) {
      const [ref, head, symbolic, upstream] = row.split('\t');
      local.set(ref, { head, symbolic, upstream });
    }
    const occupied = occupiedBranches(run, commonDir);
    const candidates = [];
    const skipped = [];
    for (const ref of [...new Set([...local.keys(), ...remoteHeads.keys()])].sort()) {
      const branch = ref.slice('refs/heads/'.length);
      const entry = local.get(ref);
      const localHead = entry?.head ?? null;
      const remoteHead = remoteHeads.get(ref) ?? null;
      let reason;
      let mergedPr;
      if (['main', 'master', defaultBranch].includes(branch) || /(?:^|\/)(?:test|beta|release)$/u.test(branch)) reason = '主分支或发布渠道';
      else if (occupied.has(ref)) reason = '工作树已检出';
      else if (entry?.symbolic || (entry?.upstream && entry.upstream !== remote)) reason = '符号引用或跟踪其他上游';
      else if (localHead && remoteHead && localHead !== remoteHead) reason = '本地与远端分支有差异';
      else {
        // If a remote tip was merged, fetching the primary already downloaded its object.
        const tip = localHead ?? remoteHead;
        if (!oid(tip + '^{commit}') || run(['--no-replace-objects', 'merge-base', '--is-ancestor', tip, baseHead], { check: false }).returncode !== 0) {
          mergedPr = mergedPullRequest(remote, base, baseHead, branch, tip);
          if (!mergedPr) reason = '尚未确认完整合入远端主分支';
        }
      }
      if (reason) skipped.push({ branch, reason });
      else candidates.push({ branch, local: localHead, remote: remoteHead, ...(mergedPr ? { mergedPr } : {}) });
    }
    return { remote, base, baseHead, candidates, skipped };
  }

  function cleanBranches(plan) {
    const fresh = planCleanup(plan.remote);
    if (fresh.base !== plan.base || fresh.baseHead !== plan.baseHead ||
        JSON.stringify(fresh.candidates) !== JSON.stringify(plan.candidates)) {
      throw new Error('清理预览后分支已变化，请重新预览');
    }
    const remoteItems = fresh.candidates.filter(item => item.remote);
    if (remoteItems.length) {
      run(['push', '--atomic', '--no-follow-tags',
        ...remoteItems.map(item => '--force-with-lease=refs/heads/' + item.branch + ':' + item.remote),
        '--', fresh.remote, ...remoteItems.map(item => ':refs/heads/' + item.branch)]);
      if (remoteRefs(fresh.remote, remoteItems.map(item => 'refs/heads/' + item.branch)).size) {
        throw new Error('远端分支清理后发生变化，请重新预览');
      }
    }
    // Recheck worktree occupancy after the network operation; local deletions compare old OIDs atomically.
    const localItems = fresh.candidates.filter(item => item.local);
    if (localItems.length) {
      const current = planCleanup(fresh.remote);
      if (current.baseHead !== fresh.baseHead || localItems.some(item => !current.candidates.some(
        candidate => candidate.branch === item.branch && candidate.local === item.local && !candidate.remote))) {
        throw new Error('本地分支清理前状态发生变化，已保留本地引用，请重新预览');
      }
      run(['update-ref', '--no-deref', '--stdin'], { input: localItems.map(
        item => 'delete refs/heads/' + item.branch + ' ' + item.local + '\n').join('') });
      for (const item of localItems) {
        run(['config', '--remove-section', 'branch.' + item.branch], { check: false });
      }
    }
    return { remote: fresh.remote, base: fresh.base, baseHead: fresh.baseHead, deleted: fresh.candidates, skipped: fresh.skipped };
  }
  return { planCleanup, cleanBranches };
}
