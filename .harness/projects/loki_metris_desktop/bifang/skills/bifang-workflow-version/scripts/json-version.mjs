import fs from 'node:fs';
import path from 'node:path';

// Locate the literal value of an immediate object property in already validated JSON.
// Keeping character offsets avoids serializing unrelated lockfile numbers or changing whitespace.
function property(source, objectStart, key) {
  const tokens = /"(?:[^"\\]|\\.)*"|[{}[\],:]|[^\s{}[\],:"]+/gu;
  tokens.lastIndex = objectStart;
  const next = () => tokens.exec(source);
  if (next()?.[0] !== '{') return null;
  let found = null;
  for (let name = next(); name && name[0] !== '}'; name = next()) {
    next(); // colon
    const value = next();
    let depth = ['{', '['].includes(value[0]) ? 1 : 0;
    while (depth) {
      const token = next()[0];
      if (token === '{' || token === '[') depth++;
      if (token === '}' || token === ']') depth--;
    }
    if (JSON.parse(name[0]) === key) {
      if (found) throw new Error('版本配置字段重复：' + key);
      found = { start: value.index, end: tokens.lastIndex };
    }
    if (next()[0] === '}') break;
  }
  return found;
}

function replaceVersion(source, file, currentVersion, expectedVersion, isLock) {
  JSON.parse(source);
  const fields = [property(source, 0, 'version')];
  if (isLock) {
    const packages = property(source, 0, 'packages');
    const rootPackage = packages && property(source, packages.start, '');
    const mirror = rootPackage && property(source, rootPackage.start, 'version');
    if (mirror) fields.push(mirror);
  }
  for (const field of fields) {
    if (!field || JSON.parse(source.slice(field.start, field.end)) !== currentVersion) {
      throw new Error('版本镜像与当前版本不一致：' + file);
    }
  }
  let result = source;
  for (const { start, end } of fields.sort((left, right) => right.start - left.start)) {
    result = result.slice(0, start) + JSON.stringify(expectedVersion) + result.slice(end);
  }
  return result;
}

export function renderJsonVersion(relative, { root, ordinaryPath, editText, currentVersion, expectedVersion }) {
  const update = (file, isLock) => editText(file, source => replaceVersion(source, file, currentVersion, expectedVersion, isLock));
  update(relative, false);
  if (path.basename(relative) !== 'package.json') return;
  for (const name of ['package-lock.json', 'npm-shrinkwrap.json']) {
    const lock = path.join(path.dirname(relative), name);
    if (fs.existsSync(ordinaryPath(root, lock))) update(lock, true);
  }
}
