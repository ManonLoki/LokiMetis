import fs from 'node:fs';
import path from 'node:path';

export function normalizeNshWorkspaceInputs(inputs) {
  if (!Array.isArray(inputs) || inputs.some(input => typeof input !== 'string' ||
      /[\\:\u0000-\u001f]/u.test(input) || input.split('/').some(part => !part.trim() || part === '.' || part === '..'))) {
    throw new Error('NSH 的 Workspace 构建输入必须是由普通相对文件路径组成的数组');
  }
  return [...new Set(inputs)];
}

export function findNshWorkspaceMember(project) {
  const workspace = path.dirname(project);
  const file = path.join(workspace, 'workspace.json');
  if (!fs.lstatSync(file, { throwIfNoEntry: false })?.isFile()) return;
  const manifest = JSON.parse(fs.readFileSync(file, 'utf8'));
  if (manifest?.repository !== 'monorepo' || !Array.isArray(manifest.projects)) return;
  const member = manifest.projects.find(item => item?.directory === path.basename(project));
  return member && { workspace, member };
}

function inputFile(root, input, describe, createParents = false) {
  const parts = input.split('/');
  const name = parts.pop();
  let directory = root;
  if (!fs.lstatSync(directory, { throwIfNoEntry: false })?.isDirectory()) throw new Error(describe(directory));
  for (const part of parts) {
    directory = path.join(directory, part);
    const entry = fs.lstatSync(directory, { throwIfNoEntry: false });
    if (!entry && createParents) fs.mkdirSync(directory);
    else if (!entry?.isDirectory()) throw new Error(describe(directory));
  }
  const file = path.join(directory, name);
  const entry = fs.lstatSync(file, { throwIfNoEntry: false });
  if (!entry?.isFile() && (entry || !createParents)) throw new Error(describe(file));
  return { file, exists: !!entry };
}

/** 在编译前核对源码。自定义适配器裁剪 Workspace 后调用同一入口以补齐并核对暂存文件。 */
export function prepareNshWorkspaceInputs({ sourceWorkspace, stagedWorkspace, environment = process.env, member, target }) {
  const declared = environment.BIFANG_WORKSPACE_INPUTS;
  let inputs;
  try {
    inputs = normalizeNshWorkspaceInputs(declared === undefined ? ['workspace.json'] : JSON.parse(declared));
  } catch (error) {
    throw new Error('NSH 打包收到无效的 BIFANG_WORKSPACE_INPUTS：' + error.message);
  }
  const label = [member, target].filter(Boolean).join(' / ');
  const context = 'NSH 打包' + (label ? '（' + label + '）' : '');
  const source = path.resolve(sourceWorkspace);
  const stage = path.resolve(stagedWorkspace ?? source);
  const sources = inputs.map(input => {
    const describe = file => `${context}的源码 Workspace 缺少普通构建输入 ${input}（${file}）`;
    return { input, file: inputFile(source, input, describe).file };
  });
  if (source === stage) return;
  for (const { input, file } of sources) {
    const describe = file => `${context}的暂存 Workspace 无法写入普通构建输入 ${input}（${file}）`;
    const destination = inputFile(stage, input, describe, true);
    const original = fs.readFileSync(file);
    if (!destination.exists) fs.writeFileSync(destination.file, original, { flag: 'wx' });
    if (!fs.readFileSync(destination.file).equals(original)) {
      throw new Error(`${context}的暂存构建输入与源码不一致 ${input}（${destination.file}）`);
    }
  }
}
