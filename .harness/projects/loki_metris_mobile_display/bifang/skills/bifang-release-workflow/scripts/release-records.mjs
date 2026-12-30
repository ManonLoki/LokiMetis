/**
 * Builds the engineering-record snapshot committed with a release. Harness
 * supplies the path guard, hash and Workspace lookup it uses elsewhere, so the
 * archive matches the managed layer without importing Harness source.
 */
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const kinds = new Map([['work_plan', 'Work Plan'], ['adr', 'ADR'], ['changelog', 'ChangeLog']]);
const directories = [...kinds.keys()].map(kind => 'docs/' + kind);
const objectId = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/u;
const posix = path.posix;
const byCodeUnit = (left, right) => left < right ? -1 : left > right ? 1 : 0;

function git(root, args, { input, optional = false } = {}) {
  const env = { ...process.env };
  for (const key of ['GIT_DIR', 'GIT_COMMON_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY',
    'GIT_ALTERNATE_OBJECT_DIRECTORIES', 'GIT_NAMESPACE', 'GIT_PREFIX']) delete env[key];
  const result = spawnSync('git', ['--no-replace-objects', '--literal-pathspecs', '-C', root, ...args],
    { env, input, maxBuffer: 128 * 1024 * 1024, windowsHide: true });
  if (result.error) throw result.error;
  if (result.status === 0) return result.stdout;
  if (optional && result.status === 1) return null;
  throw new Error('无法读取发布工程记录：' + result.stderr.toString().trim());
}

function candidate(file, memberId) {
  const match = /^docs\/(work_plan|adr|changelog)\/(.+\.md)$/u.exec(file);
  if (!match || posix.basename(file).toLowerCase() === 'readme.md') return null;
  const [scope, ...rest] = match[2].split('/');
  if (memberId && rest.length && scope !== memberId && scope !== '_shared') return null;
  return { kind: match[1], filterScope: !!memberId && (!rest.length || scope === '_shared') };
}

function matchesScope(markdown, id, file) {
  const sections = markdown.replaceAll('\r\n', '\n').split(/^## /mu);
  const scope = sections.find(section => section.startsWith('项目范围\n'));
  const ids = [...(scope ?? '').matchAll(/^- \[([^\]]+)\]\(/gmu)].map(match => match[1]);
  if (!ids.length) throw new Error('工程记录缺少项目范围，请列出适用的成员或移入该成员的记录目录：' + file);
  return ids.includes(id);
}

function scanCommit(host, repo, head, { base = '', prefix = '', memberId } = {}) {
  if (!objectId.test(head)) throw new Error('工程记录归档需要完整的 Git 提交标识');
  const listing = git(repo, ['ls-tree', '-rz', '--full-tree', head, '--', ...directories.map(dir => base + dir)]);
  const entries = [];
  for (const line of listing.toString().split('\0').filter(Boolean)) {
    const separator = line.indexOf('\t');
    const header = line.slice(0, separator);
    const file = line.slice(separator + 1);
    const [mode, type, oid] = header.split(' ');
    const record = candidate(file.slice(base.length), memberId);
    if (!record) continue;
    if (type !== 'blob' || !/^100(?:644|755)$/u.test(mode)) throw new Error('工程记录必须为普通文件：' + file);
    entries.push({ ...record, file: prefix + file, oid });
  }
  if (!entries.length) return [];
  const blobs = git(repo, ['cat-file', '--batch'], { input: entries.map(({ oid }) => oid).join('\n') + '\n' });
  let offset = 0;
  const records = [];
  for (const { file, kind, filterScope, oid } of entries) {
    const end = blobs.indexOf(10, offset);
    const [actual, type, size] = blobs.toString('ascii', offset, end).split(' ');
    const data = blobs.subarray(end + 1, end + 1 + Number(size));
    if (actual !== oid || type !== 'blob' || !/^\d+$/u.test(size) || data.length !== Number(size)) {
      throw new Error('无法复核工程记录 Git 对象：' + file);
    }
    offset = end + data.length + 2;
    const markdown = data.toString('utf8');
    if (!filterScope || matchesScope(markdown, memberId, file)) {
      records.push({ kind, file, markdown, hash: host.sha256(data) });
    }
  }
  return records;
}

function diskScope(host, root, file, memberId) {
  const info = candidate(file, memberId);
  if (!info) return false;
  const absolute = host.ordinaryPath(root, file);
  if (!fs.lstatSync(absolute, { throwIfNoEntry: false })?.isFile()) return false;
  return !info.filterScope || matchesScope(fs.readFileSync(absolute, 'utf8'), memberId, file);
}

// Older Workspaces with independent member repos keep their shared records outside the product tag.
function externalRecords(host, workspace, pinned) {
  const { root, member } = workspace;
  if (pinned === null) return { workspaceHead: null, records: [] };
  const isRepository = fs.existsSync(path.join(root, '.git'));
  const head = pinned ?? (isRepository ? git(root, ['rev-parse', '--verify', '--quiet', 'HEAD'], { optional: true })?.toString().trim() : null);
  const records = head ? scanCommit(host, root, head, { memberId: member.id }) : [];
  if (pinned !== undefined) return { workspaceHead: pinned, records };
  const committed = new Set(records.map(({ file }) => file));
  const changes = [];
  if (isRepository) {
    const status = git(root, ['status', '--porcelain=v1', '-z', '--no-renames', '--untracked-files=all', '--', ...directories]);
    for (const line of status.toString().split('\0').filter(Boolean)) changes.push(line.slice(3));
    const ignored = git(root, ['ls-files', '-z', '--others', '--ignored', '--exclude-standard', '--', ...directories]);
    changes.push(...ignored.toString().split('\0').filter(Boolean));
  } else {
    for (const dir of directories) {
      const folder = host.ordinaryPath(root, dir);
      if (!fs.existsSync(folder)) continue;
      for (const entry of fs.readdirSync(folder, { recursive: true, withFileTypes: true })) {
        if (!entry.isDirectory()) changes.push(path.relative(root, path.join(entry.parentPath, entry.name)).split(path.sep).join('/'));
      }
    }
  }
  for (const file of changes) {
    if (committed.has(file) || diskScope(host, root, file, member.id)) {
      throw new Error('请先将工程记录提交到 Workspace 根 Git 仓库，或移入成员仓库的 docs/ 后提交：' + file);
    }
  }
  return { workspaceHead: head ?? null, records };
}

function relativeLink(from, to) {
  return (posix.relative(from, to) || '.').split('/').map(part =>
    encodeURIComponent(part).replaceAll('(', '%28').replaceAll(')', '%29')).join('/');
}

function renderRecord(record, archiveDirectory, anchors) {
  const { markdown, file, hash } = record;
  const lines = markdown.replaceAll('\r\n', '\n').trimEnd().split('\n');
  const title = /^# (.+)$/u.exec(lines[0]);
  if (title) lines.shift();
  let generatedSection;
  let fence;
  const body = lines.map(line => {
    const marker = /^ {0,3}(`{3,}|~{3,})/u.exec(line)?.[1];
    if (marker && !fence) { fence = marker; return line; }
    if (fence) {
      if (marker?.startsWith(fence) && line.trim() === marker) fence = undefined;
      return line;
    }
    const heading = /^(#{1,6}) (.+)$/u.exec(line);
    if (heading) {
      generatedSection = heading[1] === '##' ? heading[2] : undefined;
      return '#'.repeat(Math.min(6, heading[1].length + 2)) + ' ' + heading[2];
    }
    // The record generator writes relative links in these two structured sections.
    if (generatedSection !== '项目范围' && generatedSection !== '关联记录') return line;
    return line.replace(/^(- \[.*\]\()([^)]+)\)$/u, (original, label, url) => {
      if (/^(?:[a-z][\w+.-]*:|\/|#)/iu.test(url)) return original;
      let decoded;
      try { decoded = decodeURIComponent(url); } catch { return original; }
      const target = posix.normalize(posix.join(posix.dirname(file), decoded)).replace(/\/$/u, '');
      const link = anchors.has(target) ? '#' + anchors.get(target) :
        relativeLink(archiveDirectory, target) + (url.endsWith('/') ? '/' : '');
      return label + link + ')';
    });
  });
  const source = relativeLink(archiveDirectory, file);
  return ['<a id="' + anchors.get(file) + '"></a>', '', '### ' + (title?.[1] ?? posix.basename(file)), '',
    '[来源文件](' + source + ') · `' + file + '`', '', 'SHA-256 `' + hash + '`', ...body].join('\n');
}

/** host 提供 ordinaryPath、sha256 与 parentWorkspace，与 Harness 受管层的路径校验和摘要一致。 */
export function createReleaseRecordArchive({ root, state, sourceHead, release, workspaceHead }, host) {
  const { sha256, parentWorkspace } = host ?? {};
  if (typeof host?.ordinaryPath !== 'function' || typeof sha256 !== 'function' || typeof parentWorkspace !== 'function') {
    throw new Error('请更新 Harness 以提供发布工程记录归档所需的路径、摘要与 Workspace 读取');
  }
  const { version, date, channel, tag } = release;
  if (!['test', 'beta', 'release'].includes(channel) || !/^\d+\.\d+\.\d+$/u.test(version) ||
      !/^\d{4}-\d{2}-\d{2}$/u.test(date) || !tag) throw new Error('归档需要有效的发布渠道、版本、日期与标签');
  const archivePath = 'docs/releases/' + channel + '-v' + version + '-' + date + '-' + sha256(tag).slice(0, 16) + '.md';
  const workspace = state.workspace ?? parentWorkspace(root);
  const member = state.member ?? workspace?.member;
  const memberPrefix = member ? member.directory + '/' : '';
  let records;
  let provenance = {};
  if (state.workspace) {
    records = [...scanCommit(host, workspace.root, sourceHead, { memberId: member.id }),
      ...scanCommit(host, workspace.root, sourceHead, { base: memberPrefix })];
  } else {
    records = scanCommit(host, root, sourceHead, { prefix: memberPrefix });
    if (member) {
      const external = externalRecords(host, workspace, workspaceHead);
      records.push(...external.records);
      provenance = { workspaceHead: external.workspaceHead };
    }
  }
  records.sort((a, b) => byCodeUnit(a.file, b.file));
  const anchors = new Map(records.map(({ file }) => [file, 'record-' + sha256(file).slice(0, 16)]));
  const archiveDirectory = posix.dirname(memberPrefix + archivePath);
  const lines = ['# 发布工程记录', '', ...(member ? ['项目 `' + member.id + '`', ''] : []),
    '版本 `' + version + '` · 渠道 `' + channel + '` · ' + date, '', '标签 `' + tag + '`', '',
    '源码提交 `' + sourceHead + '`', ''];
  if (provenance.workspaceHead) lines.push('Workspace 工程记录提交 `' + provenance.workspaceHead + '`', '');
  lines.push('共 ' + records.length + ' 份工程记录。', '');
  for (const [kind, heading] of kinds) {
    lines.push('## ' + heading, '');
    const scoped = records.filter(record => record.kind === kind);
    if (!scoped.length) lines.push('无记录。', '');
    for (const record of scoped) lines.push(renderRecord(record, archiveDirectory, anchors), '');
  }
  const bytes = Buffer.from(lines.join('\n'));
  return { path: archivePath, bytes, sha256: sha256(bytes), count: records.length, ...provenance };
}
