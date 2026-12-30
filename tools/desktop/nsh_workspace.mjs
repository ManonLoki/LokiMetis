/** 结构检查、开发预览和打包统一读取同一份 Cargo 工作区声明。 */
export function desktopPolicy(metadata) {
  const policy = metadata.metadata?.['bifang-harness'];
  const only = (values, name) => Array.isArray(values) && values.length === 1 && values[0] === name;
  if (!only(policy?.interfaces, 'nsh') || !only(policy['nsh-targets'], 'desktop')) throw new Error('requires the NSH desktop interface');
  if (!Array.isArray(policy['target-platforms']) || !policy['target-platforms'].length || policy['target-platforms'].some(value => !['macos','windows','linux'].includes(value))) throw new Error('invalid target-platforms');
  if (!['ignored','tracked'].includes(policy['dependency-lock-policy'] ?? 'ignored')) throw new Error('invalid dependency-lock-policy');
  if (typeof policy['project-id'] !== 'string' || policy['project-id'].length > 64 || !/^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$/u.test(policy['project-id'])) throw new Error('invalid project-id');
  return policy;
}
