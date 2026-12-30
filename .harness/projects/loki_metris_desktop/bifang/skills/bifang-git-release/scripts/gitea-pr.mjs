import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { assertReadyPullRequest, assertReadyPullRequestTitle } from './pull-request-policy.mjs';

const oid = /^[a-f0-9]{40}(?:[a-f0-9]{24})?$/u;
const pageSize = 50;
const strategies = [
  ['merge', 'allow_merge_commits'], ['squash', 'allow_squash_merge'], ['rebase', 'allow_rebase'],
  ['rebase-merge', 'allow_rebase_explicit'], ['fast-forward-only', 'allow_fast_forward_only_merge'],
];

function repositoryUrl(remote) {
  if (typeof remote !== 'string' || !remote.startsWith('https://') || /[\s\\]/u.test(remote)) return null;
  let url;
  try { url = new URL(remote); } catch { return null; }
  if (url.username || url.password || url.search || url.hash) return null;
  const parts = url.pathname.slice(1).replace(/\/$/u, '').split('/');
  const [owner, name] = parts.splice(-2);
  const repository = name?.replace(/\.git$/iu, '');
  if (!repository || ![...parts, owner, repository].every(part => /^[a-z0-9_.-]+$/iu.test(part))) return null;
  const instance = [url.origin, ...parts].join('/');
  const slug = owner + '/' + repository;
  return { instance, slug, repository: instance + '/' + slug };
}

function gitAuthorization(remote) {
  const result = spawnSync('git', ['-c', 'credential.interactive=false', 'credential', 'fill'], {
    input: 'url=' + remote + '\n\n', encoding: 'utf8', timeout: 10000,
    env: { ...process.env, GIT_TERMINAL_PROMPT: '0', GIT_ASKPASS: '', SSH_ASKPASS: '', GCM_INTERACTIVE: 'Never' },
  });
  const lines = result.status === 0 ? result.stdout.split(/\r?\n/u) : [];
  const username = lines.find(line => line.startsWith('username='))?.slice(9);
  const password = lines.find(line => line.startsWith('password='))?.slice(9);
  if (!username || !password) throw new Error('Git 凭据助手未提供 Gitea HTTPS 凭据，请先配置具有仓库和 PR 权限的凭据');
  return 'Basic ' + Buffer.from(username + ':' + password).toString('base64');
}

class HttpError extends Error {
  constructor(operation, status) {
    const detail = [401, 403].includes(status) ? '，请核对 Git 凭据助手内凭据的 Gitea API 权限' : '';
    super('Gitea ' + operation + ' 返回 HTTP ' + status + detail);
    this.status = status;
  }
}

async function request(fetcher, url, { method = 'GET', authorization, body } = {}) {
  let response;
  try {
    response = await fetcher(url, {
      method, redirect: 'manual', signal: AbortSignal.timeout(8000),
      headers: {
        Accept: 'application/json', ...(authorization ? { Authorization: authorization } : {}),
        ...(body === undefined ? {} : { 'Content-Type': 'application/json' }),
      },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new Error('无法访问 Git 远端的 PR API');
  }
  if (response.status >= 300 && response.status < 400 && authorization) throw new Error('Gitea PR API 重定向，请使用 Git 服务的最终 HTTPS 仓库地址');
  return { status: response.status, ok: response.ok, headers: response.headers, data: await response.json().catch(() => null) };
}

export async function giteaOperation({ remote, action, pr = {}, head }, { fetcher = fetch, authorize = gitAuthorization } = {}) {
  const target = repositoryUrl(remote);
  if (!target) return null;
  const baseUrl = target.instance + '/api/v1';
  if (action === 'detect') {
    const reply = await request(fetcher, baseUrl + '/version');
    if (reply.status >= 500) throw new HttpError('托管平台识别', reply.status);
    return (reply.ok && /^\d+\.\d+\.\d+/u.test(reply.data?.version ?? '')) ||
      (reply.status === 403 && reply.data?.message === 'Only signed in user is allowed to call APIs.');
  }
  if (action === 'open' || action === 'upsert') assertReadyPullRequestTitle(pr.title);

  const authorization = authorize(remote);
  const repoUrl = baseUrl + '/repos/' + target.slug;
  const pullsUrl = repoUrl + '/pulls';
  const api = async (url, operation, method, body) => {
    const reply = await request(fetcher, url, { method, body, authorization });
    if (!reply.ok) throw new HttpError(operation, reply.status);
    return reply.data;
  };
  const sameRepo = ref => ref?.repo?.full_name?.toLowerCase() === target.slug.toLowerCase();
  const branchName = ref => ref?.ref?.replace(/^refs\/heads\//u, '');
  const fromSource = pull => sameRepo(pull?.head) && sameRepo(pull.base) && branchName(pull.head) === pr.head;
  const matches = pull => fromSource(pull) && branchName(pull.base) === pr.base;
  function summary(pull) {
    if (!Number.isSafeInteger(pull.number) || pull.number < 1) throw new Error('Gitea 未返回有效的 PR 编号');
    return { number: pull.number, url: target.repository + '/pulls/' + pull.number };
  }
  function readySummary(pull) {
    const result = summary(pull);
    assertReadyPullRequest(pull.draft, result.url);
    return result;
  }
  async function find(state) {
    const merged = state === 'merged';
    const query = new URLSearchParams({ state: merged ? 'closed' : 'open', limit: String(pageSize) });
    if (merged) query.set('base_branch', pr.base);
    let selected = null;
    for (let page = 1; ; page += 1) {
      query.set('page', String(page));
      const reply = await request(fetcher, pullsUrl + '?' + query, { authorization });
      if (!reply.ok) throw new HttpError('查询 PR', reply.status);
      const pulls = reply.data;
      if (!Array.isArray(pulls)) throw new Error('Gitea 未返回有效的 PR 列表');
      if (merged) {
        const pull = pulls.find(item => matches(item) && item.merged === true && item.head.sha === head && oid.test(item.merge_commit_sha));
        if (pull) return pull;
      } else {
        for (const pull of pulls.filter(fromSource)) {
          readySummary(pull);
          if (!selected && branchName(pull.base) === pr.base) selected = pull;
        }
      }
      if (pulls.length < pageSize && !reply.headers.get('link')?.includes('rel="next"')) return selected;
    }
  }
  if (action === 'open') {
    const existing = await find('open');
    return existing ? summary(existing) : null;
  }
  if (action === 'merged') {
    const existing = await find('merged');
    return existing ? { ...summary(existing), mergeHead: existing.merge_commit_sha } : null;
  }
  if (action === 'upsert') {
    const body = { title: pr.title, body: pr.body };
    let existing = await find('open');
    if (!existing) {
      try {
        const created = await api(pullsUrl, '创建 PR', 'POST', { ...body, base: pr.base, head: pr.head });
        if (!matches(created) || created.state !== 'open') throw new Error('Gitea 返回的 PR 源分支、目标或状态不符合预期');
        return { status: 'created', ...readySummary(created) };
      } catch (error) {
        if (![409, 422].includes(error.status)) throw error;
        existing = await find('open');
        if (!existing) throw error;
      }
    }
    const identified = summary(existing);
    const updated = await api(pullsUrl + '/' + identified.number, '更新 PR', 'PATCH', body);
    if (!matches(updated) || updated.number !== identified.number || updated.state !== 'open') {
      throw new Error('Gitea PR 更新时源分支、目标或状态已变化');
    }
    return { status: 'updated', ...readySummary(updated) };
  }
  if (action !== 'merge' || !Number.isSafeInteger(pr.number) || pr.number < 1 || !oid.test(head)) {
    throw new Error('Gitea PR 合并需要核对编号和分支提交');
  }

  const pullUrl = pullsUrl + '/' + pr.number;
  const confirmed = pull => pull?.number === pr.number && sameRepo(pull.head) && sameRepo(pull.base) && branchName(pull.base) === pr.base &&
    pull.head.sha === head && pull.merged === true && oid.test(pull.merge_commit_sha);
  function requireExpectedHead(pull) {
    if (pull?.number !== pr.number || !matches(pull) || pull.head.sha !== head || pull.state !== 'open') {
      throw new Error('Gitea PR 的源分支、提交或状态已变化');
    }
    readySummary(pull);
  }
  let pull = await api(pullUrl, '读取 PR');
  for (let attempt = 0; attempt < 4 && pull?.state === 'open' && pull.mergeable === false; attempt += 1) {
    requireExpectedHead(pull);
    await delay(400);
    pull = await api(pullUrl, '读取 PR');
  }
  if (confirmed(pull)) return { status: 'merged', ...readySummary(pull) };
  requireExpectedHead(pull);
  const repository = await api(repoUrl, '读取仓库合并策略');
  const supported = strategies.filter(([style, field]) => repository?.[field] === true ||
    (repository?.[field] === undefined && style === 'merge'));
  const strategy = supported.find(([style]) => style === repository?.default_merge_style)?.[0] ?? supported[0]?.[0];
  if (!strategy) return { status: 'skipped', reason: 'Gitea 仓库未启用可自动执行的合并策略' };
  try {
    await api(pullUrl + '/merge', '合并 PR', 'POST', {
      do: strategy, head_commit_id: head, delete_branch_after_merge: false, merge_when_checks_succeed: false,
    });
  } catch (error) {
    if (![401, 403, 405, 409].includes(error.status)) throw error;
    const current = await api(pullUrl, '核对合并受阻后的 PR');
    if (confirmed(current)) return { status: 'merged', ...readySummary(current) };
    requireExpectedHead(current);
    if (error.status === 409) return { status: 'skipped', reason: 'Gitea 拒绝本次合并请求（HTTP 409），源提交仍与待合并提交一致' };
    return { status: 'skipped', reason: error.message + '，服务端拒绝自动合并' };
  }
  const observed = await api(pullUrl, '核对合并结果');
  if (!confirmed(observed)) {
    requireExpectedHead(observed);
    return { status: 'pending', reason: 'Gitea 已接收合并请求，尚未确认 PR 合并', ...summary(observed) };
  }
  return { status: 'merged', strategy, ...readySummary(observed) };
}

// Git 驱动保持同步接口，凭据只在子进程内由 Git 读取。
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    const values = JSON.parse(readFileSync(0, 'utf8'));
    process.stdout.write(JSON.stringify(await giteaOperation(values)));
  } catch (error) {
    process.stdout.write(JSON.stringify({ error: error.message }));
  }
}
