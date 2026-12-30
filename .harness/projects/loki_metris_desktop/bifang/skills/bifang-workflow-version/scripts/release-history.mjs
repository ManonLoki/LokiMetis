import { spawnSync } from 'node:child_process';

// Read Git objects directly so the calculation survives branch cleanup and fresh clones.
function repository(root) {
  const env = { ...process.env };
  for (const key of ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_NAMESPACE', 'GIT_INDEX_FILE',
    'GIT_OBJECT_DIRECTORY', 'GIT_ALTERNATE_OBJECT_DIRECTORIES']) delete env[key];
  return (args, optional = false) => {
    const result = spawnSync('git', ['--no-replace-objects', '--literal-pathspecs', '-C', root, ...args],
      { env, encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, windowsHide: true });
    if (result.error) throw result.error;
    if (result.status === 0) return result.stdout;
    if (optional) return null;
    throw new Error('无法读取版本历史：' + result.stderr.trim());
  };
}

function releaseContext(git, ref, member) {
  const files = member ? ['.harness/projects/' + member.id + '/release-context.json',
    member.directory + '/.harness/release-context.json'] : ['.harness/release-context.json'];
  for (const file of files) {
    const data = git(['show', ref + ':' + file], true);
    if (data !== null) return JSON.parse(data);
  }
  return null;
}

function versionNumber(version) {
  return version.split('.').reduce((number, part) => number * 100n + BigInt(part), 0n);
}

function findBaseline(git, head, member, verifyVersion) {
  const namespace = member ? member.id + '/' : '';
  const lines = git(['for-each-ref', '--merged', head, '--format=%(refname:strip=2)', 'refs/tags']).trimEnd();
  const tags = [];
  for (const tag of lines.split('\n').filter(Boolean)) {
    if (!tag.startsWith(namespace)) continue;
    const name = tag.slice(namespace.length);
    const match = /^v(\d+\.\d+\.\d+)(?:-(?:(test|beta)\.)?\d{8})?$/u.exec(name);
    let version, channel;
    if (!match && !/\d+\.\d+\.\d+/u.test(name)) continue;
    // A recorded custom tag can look like a standard tag for another channel.
    const context = releaseContext(git, 'refs/tags/' + tag, member);
    if (context?.tag === tag && context.project === member?.id) ({ version, channel } = context);
    else if (match) {
      version = match[1];
      channel = match[2] ?? 'release';
    } else continue;
    verifyVersion(version);
    tags.push({ tag, version, channel, rank: versionNumber(version) });
  }
  const saved = releaseContext(git, head, member);
  if (saved?.tag && !tags.some(item => item.tag === saved.tag)) {
    throw new Error('找不到已记录的可达发布标签 ' + saved.tag + '，请同步完整发布历史和标签');
  }
  const highest = tags.reduce((rank, tag) => rank > tag.rank ? rank : tag.rank, 0n);
  // A fresh clone can already have the published channel and tag while main still awaits its PR.
  // In that case starting over from the source commit would allocate the same version twice.
  const outside = git(['for-each-ref', '--no-merged', head, '--format=%(refname:strip=2)', 'refs/tags']).trimEnd();
  for (const tag of outside.split('\n').filter(name => name.startsWith(namespace) && /\d+\.\d+\.\d+/u.test(name))) {
    const ref = 'refs/tags/' + tag;
    const context = releaseContext(git, ref, member);
    if (context?.tag !== tag || context.project !== member?.id || !/^(?:[a-f\d]{40}|[a-f\d]{64})$/u.test(context.sourceHead) ||
        versionNumber(verifyVersion(context.version)) < highest) continue;
    const taggedHead = git(['rev-parse', ref + '^{commit}']).trim();
    if (context.sourceHead === head && git(['rev-parse', 'HEAD']).trim() === taggedHead) continue;
    if (git(['merge-base', '--is-ancestor', context.sourceHead, head], true) !== null) {
      throw new Error('请先将已有发布标签 ' + tag + ' 的提交经 PR 合入主分支后再计算版本');
    }
  }
  if (!tags.length) return null;
  const matching = tags.filter(tag => tag.rank === highest);
  let best = matching[0];
  if (matching.length > 1) {
    let distance = Infinity;
    for (const candidate of matching) {
      const count = Number(git(['rev-list', '--count', head, '^refs/tags/' + candidate.tag]));
      if (count < distance) { best = candidate; distance = count; }
    }
  }
  return { version: best.version, tag: best.tag, head: git(['rev-parse', 'refs/tags/' + best.tag + '^{commit}']).trim(),
    channels: matching.map(tag => tag.channel) };
}

const changeTypes = { feat: 'feature', fix: 'fixed', refactor: 'reconstructor' };
function classified({ message, trailer }) {
  if (trailer) {
    const values = new Set(trailer.split(',').map(value => value.trim()));
    if (values.size !== 1 || !Object.values(changeTypes).includes([...values][0])) throw new Error('提交分类尾注无效：' + trailer);
    return [...values][0];
  }
  const subject = message.split('\n', 1)[0];
  const branch = /^(?:Merge (?:pull request #[0-9]+ from |branch ['"])|合并(?:开发)?分支\s+)(?:[^\s/]+\/)?(feature|fixed|reconstructor)-\d{4}-?\d{2}-?\d{2}(?:[-'"]|$)/iu.exec(subject);
  if (branch) return branch[1].toLowerCase();
  return changeTypes[/^(feat|fix|refactor)(?:\([^)]+\))?!?:\s/u.exec(subject)?.[1]];
}

function commitsInRange(git, range) {
  // Empty tokens separate commits; Git paths and commit messages cannot contain a NUL byte.
  const fields = git(['-c', 'trailer.separators=:', 'log', '--topo-order', '--no-renames', '--diff-merges=first-parent', '--name-only', '-z',
    '--format=%x00%H%x00%P%x00%(trailers:key=Bifang-Change-Type,valueonly,separator=%x2C)%x00%B', range]).split('\0');
  const commits = [];
  let index = 0;
  while (index < fields.length - 1) {
    if (fields[index++] !== '') throw new Error('无法解析 Git 版本差异记录');
    const head = fields[index++];
    const parents = fields[index++].split(' ').filter(Boolean);
    const trailer = fields[index++];
    const message = fields[index++];
    const paths = [];
    while (index < fields.length && fields[index]) {
      const file = fields[index++];
      paths.push(paths.length ? file : file.replace(/^\n/u, ''));
    }
    commits.push({ head, parents, message, trailer, paths });
  }
  return commits;
}

function changeCategories(git, base, head, paths) {
  const netFiles = new Set(git(['diff', '--name-only', '--no-renames', '-z', base, head, '--', ...paths]).split('\0').filter(Boolean));
  if (!netFiles.size) return [];
  const commits = commitsInRange(git, base + '..' + head);
  const commitIds = new Set(commits.map(commit => commit.head));
  const canceled = new Set();
  const categories = new Set();
  const unclassified = [];
  const merged = new Set();
  for (const commit of commits) {
    const reverted = /^This reverts commit ([a-f\d]{40,64})(?:\.|, reversing)?$/mu.exec(commit.message)?.[1];
    if (merged.has(commit.head)) continue;
    if (commit.parents.length > 1 && (canceled.has(commit.head) || classified(commit))) {
      // A classified or reverted merge owns its net diff, including supporting commits.
      for (const parent of commit.parents.slice(1)) {
        const side = git(['rev-list', parent, '^' + commit.parents[0], '^' + base]).trimEnd();
        for (const id of side.split('\n')) merged.add(id);
      }
    }
    if (canceled.has(commit.head)) continue;
    if (reverted && commitIds.has(reverted)) {
      canceled.add(reverted);
      continue;
    }
    const affected = commit.paths.filter(file => netFiles.has(file));
    if (!affected.length) continue;
    const type = classified(commit);
    if (type) categories.add(type);
    else if (commit.parents.length < 2 && !/^chore\(release\): 发布 v\d+\.\d+\.\d+$/mu.test(commit.message) &&
        affected.some(file => !/(?:^|\/)(?:docs\/|README(?:\.[^/]*)?$|CHANGELOG(?:\.[^/]*)?$)/iu.test(file))) {
      unclassified.push(commit.head.slice(0, 12));
    }
  }
  if (unclassified.length) {
    throw new Error('发布差异缺少需求分类（' + unclassified.join('、') + '），请核对分类分支或提交记录');
  }
  return ['feature', 'fixed', 'reconstructor'].filter(type => categories.has(type));
}

export function readReleaseHistory({ repositoryRoot, sourceHead = 'HEAD', member = null, sharedPaths = [] }, verifyVersion) {
  const git = repository(repositoryRoot);
  const head = git(['rev-parse', '--verify', '--end-of-options', sourceHead + '^{commit}']).trim();
  if (git(['rev-parse', '--is-shallow-repository']).trim() === 'true') throw new Error('版本比较需要完整的提交历史，请先补全 shallow clone');
  const baseline = findBaseline(git, head, member, verifyVersion);
  const paths = member ? [member.directory, '.harness/projects/' + member.id, 'assets', ...sharedPaths] : [];
  const changes = baseline ? changeCategories(git, baseline.head, head, paths) : [];
  return { baseline, changes };
}
