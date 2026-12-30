const draftTitle = /^\s*(?:\[(?:wip|draft|草稿)\]|(?:wip|draft|草稿)\s*[:：])/iu;

export function assertReadyPullRequestTitle(title) {
  if (draftTitle.test(title)) throw new Error('禁止提交草稿 PR，请移除 PR 标题中的草稿标记');
}

export function assertReadyPullRequest(isDraft, url) {
  const location = url ? '：' + url : '';
  if (isDraft === true) throw new Error('禁止提交草稿 PR，请在远端确认就绪后重新执行 push' + location);
  if (isDraft !== false) throw new Error('无法确认 PR 是否为草稿，已停止提交' + location);
}
