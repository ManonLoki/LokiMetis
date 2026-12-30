import fs from 'node:fs';
import path from 'node:path';
import { assertFields, entry } from './files.mjs';
import { text as hasText } from './evaluate.mjs';

export { hasText };

export function readRuleSource(root, source, name) {
  assertFields(source, ['file', 'line', 'text'], name + ' 的规则出处');
  const { file, line, text } = source;
  if (!hasText(file) || path.isAbsolute(file) || file.split('/').some(part => !part || part === '.' || part === '..') ||
      /[\\:\u0000-\u001f]/u.test(file) || !Number.isSafeInteger(line) || line < 1 || !hasText(text) || /[\r\n]/u.test(text)) {
    throw new Error(name + ' 需要规则出处 file、line 和对应的单行原文 text');
  }
  const { file: resolved, stat } = entry(root, file);
  if (!stat?.isFile() || fs.readFileSync(resolved, 'utf8').split(/\r?\n/u)[line - 1]?.trim() !== text.trim()) {
    throw new Error(name + ' 的规则出处无法核对：' + file + ':' + line);
  }
  return { file, line, text: text.trim() };
}
