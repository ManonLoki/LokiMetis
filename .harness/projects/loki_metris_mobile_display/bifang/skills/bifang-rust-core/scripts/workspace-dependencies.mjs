import path from 'node:path';

const dependencyHeader = /^(?:target\..+\.)?(?:dev-|build-)?dependencies$/u;

/** 包含平台条件、构建与开发依赖。调用方传入工作区工具解析的清单表。 */
export function workspaceDependencyKeys(tables, { inheritedOnly = false } = {}) {
  const keys = new Set();
  for (const { header, entries } of tables) {
    if (!dependencyHeader.test(header)) continue;
    for (const { key, path: parts, value } of entries) {
      if (!inheritedOnly || value?.workspace === true || (parts?.[1] === 'workspace' && value === true)) keys.add(key);
    }
  }
  return keys;
}

/** 使用完整的 cargo metadata --no-deps 包集合。宿主视图的 workspace_members 可能已按项目裁剪。 */
export function workspaceDependencyUsage({ packages }) {
  const keys = new Set();
  // 目录表示 Cargo 仍能找到该成员。只有依赖键才能证明有消费者需要根依赖声明。
  const directories = new Set();
  for (const pkg of packages) {
    directories.add(path.dirname(pkg.manifest_path));
    for (const dep of pkg.dependencies) {
      keys.add(dep.rename ?? dep.name);
      if (dep.path) directories.add(path.resolve(dep.path));
    }
  }
  return { keys, directories };
}
const inheritedEntry = /^\s*[A-Za-z0-9_-]+\s*(?:\.\s*workspace\s*=\s*true|=\s*\{(?=[^}]*\bworkspace\s*=\s*true\b)[^}]*\})\s*(?:#.*)?$/u;
const sourceKeys = /\b(?:version|path|git|branch|tag|rev|registry|package)\s*=/u;

/**
 * 成员 crate 只能用 `<crate>.workspace = true`（可附 features/optional）引用工作区登记的 crate，
 * 不得在成员内声明版本、路径、Git 或注册表来源。返回违规描述。
 */
export function dependencyViolations(manifests) {
  const violations = [];
  for (const { file, text } of manifests) {
    let header = null;
    for (const line of text.split(/\r?\n/u)) {
      const table = /^\s*\[([^\][]+)\]\s*(?:#.*)?$/u.exec(line);
      if (table) {
        header = table[1].trim();
        if (/(?:^|\.)(?:dev-|build-)?dependencies\./u.test(header)) violations.push(file + ' [' + header + ']');
        continue;
      }
      if (!header || !dependencyHeader.test(header) || !line.trim() || line.trim().startsWith('#')) continue;
      const name = /^\s*([A-Za-z0-9_-]+)/u.exec(line)?.[1] ?? line.trim();
      const inline = /\{([^}]*)\}/u.exec(line)?.[1] ?? '';
      if (!inheritedEntry.test(line) || sourceKeys.test(inline)) violations.push(file + ' [' + header + '] ' + name);
    }
  }
  return violations;
}

/** 接入工具与只读验收使用同一份 Cargo 成员约束。 */
export function assertWorkspaceDependencies(manifests) {
  const violations = dependencyViolations(manifests);
  if (violations.length) {
    throw new Error('Cargo 成员须引用工作区登记的 crate（<crate>.workspace = true），不得自行声明版本、路径或来源：\n' +
      violations.join('\n'));
  }
}
