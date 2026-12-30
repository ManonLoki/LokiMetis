/** NSH 独立打包配置；版本、包与接口事实来自 Cargo metadata。 */
import fs from 'node:fs';
import { desktopPolicy } from '../nsh_workspace.mjs';
import path from 'node:path';
import { safePath, relativePath } from './nsh_filesystem.mjs';
import { validateLocalNetwork } from './nsh_macos_network.mjs';

export const PACKAGER_VERSION = '0.11.8';
export const TARGETS = {
  'aarch64-apple-darwin': { platform: 'macos', host: 'darwin', arch: 'aarch64', formats: ['app', 'dmg'] },
  'x86_64-apple-darwin': { platform: 'macos', host: 'darwin', arch: 'x86_64', formats: ['app', 'dmg'] },
  'x86_64-pc-windows-msvc': { platform: 'windows', host: 'win32', arch: 'x86_64', formats: ['nsis'] },
  'aarch64-unknown-linux-gnu': { platform: 'linux', host: 'linux', arch: 'aarch64', debArch: 'arm64', machine: 183, formats: ['deb', 'tar.gz'] },
  'x86_64-unknown-linux-gnu': { platform: 'linux', host: 'linux', arch: 'x86_64', debArch: 'amd64', machine: 62, formats: ['deb', 'tar.gz'] },
};

/** 初始化器只写中性身份，不把产品用途或发布选择写入配置。 */
export function renderDefaultConfig({ projectId, nameZh, nameEn, owner, logoPath = `${projectId}_nsh/assets/logo.png` }) {
  const identifier = `com.${projectId.replaceAll('_', '-')}.app`;
  return {
    schemaVersion: 1, package: `${projectId}_nsh`, binary: `${projectId}_nsh`,
    productName: nameZh, productNameEn: nameEn, identifier, publisher: owner,
    icons: { source: logoPath, macos: 'packaging/icons/app.icns', windows: 'packaging/icons/app.ico' },
    macos: { minimumSystemVersion: '14.0', signingIdentity: null, background: 'packaging/macos/background.png' },
    windows: { signing: null, extractor: null },
    nsis: { installMode: 'currentUser', languages: ['SimpChinese', 'English'], displayLanguageSelector: true },
    resources: [],
  };
}

/** 所有用户可见文字必须可安全进入文件名、plist 和 NSIS 字符串。 */
function text(value, label, filename = false) {
  if (typeof value !== 'string' || !value || value !== value.trim() || !value.isWellFormed() || value.length > 200
      || /[\x00-\x1f\x7f]/u.test(value) || value.includes('${') || (filename && /[\\/:*?<>|]/u.test(value))) throw new Error(`invalid ${label}`);
  return value;
}

/** 固定键集合使字段遗漏与额外 hook 配置都失败关闭。 */
function keys(object, expected, label) {
  if (!object || typeof object !== 'object' || Array.isArray(object) || Object.keys(object).sort().join(',') !== [...expected].sort().join(',')) throw new Error(`invalid ${label} fields`);
}

/** 单一严格 schema 拒绝未声明的工程配置、hook 与签名字段。 */
export function validateConfig(value) {
  keys(value, ['schemaVersion','package','binary','productName','productNameEn','identifier','publisher','icons','macos','windows','nsis',...(Object.hasOwn(value ?? {},'resources')?['resources']:[]),...(Object.hasOwn(value ?? {},'releaseNotesUi')?['releaseNotesUi']:[]),...(Object.hasOwn(value ?? {},'linux')?['linux']:[])], 'NSH config');
  if (value.schemaVersion !== 1) throw new Error('unsupported NSH config schema');
  if (value.releaseNotesUi !== undefined && typeof value.releaseNotesUi !== 'boolean') throw new Error('releaseNotesUi must be a boolean');
  for (const key of ['package','binary']) if (!/^[A-Za-z][A-Za-z0-9_-]*$/u.test(value[key])) throw new Error(`invalid ${key}`);
  for (const key of ['productName','productNameEn','publisher']) text(value[key], key, key.startsWith('product'));
  if (value.linux !== undefined) {
    keys(value.linux,['summary','summaryZh','description','descriptionZh'],'linux');
    for (const [key,entry] of Object.entries(value.linux)) text(entry,`linux ${key}`);
  }
  if (!/^[a-zA-Z0-9-]+(?:\.[a-zA-Z0-9-]+)+$/u.test(value.identifier)) throw new Error('invalid application identifier');
  keys(value.icons, ['source','macos','windows'], 'icons');
  for (const icon of Object.values(value.icons)) relativePath(icon);
  if (!value.icons.source.endsWith('.png') || !value.icons.macos.endsWith('.icns') || !value.icons.windows.endsWith('.ico')) throw new Error('icons require PNG/ICNS/ICO paths');
  keys(value.macos, ['minimumSystemVersion','signingIdentity','background',...(Object.hasOwn(value.macos ?? {},'agent')?['agent']:[]),...(Object.hasOwn(value.macos ?? {},'localNetwork')?['localNetwork']:[])], 'macos');
  validateLocalNetwork(value.macos.localNetwork);
  if (value.macos.agent !== undefined && typeof value.macos.agent !== 'boolean') throw new Error('macos.agent must be a boolean');
  if (!/^\d+\.\d+(?:\.\d+)?$/u.test(value.macos.minimumSystemVersion) || Number(value.macos.minimumSystemVersion.split('.')[0]) < 14) throw new Error('NSH macOS minimum must be >= 14.0');
  relativePath(value.macos.background);
  if (value.macos.signingIdentity !== null && !text(value.macos.signingIdentity,'signingIdentity').startsWith('Developer ID Application: ')) throw new Error('macOS candidate signing needs Developer ID Application');
  keys(value.windows, ['signing','extractor'], 'windows');
  if (value.windows.extractor !== null && !['7z','7zr','7z.exe','7zr.exe'].includes(value.windows.extractor)) throw new Error('extractor must name an approved global 7z/7zr CLI; migrate old project-local paths explicitly');
  if (value.windows.signing !== null) {
    keys(value.windows.signing, ['certificateThumbprint','timestampUrl'], 'windows.signing');
    if (!/^[A-Fa-f0-9]{40}$/u.test(value.windows.signing.certificateThumbprint) || !/^https:\/\/[^\s]+$/u.test(value.windows.signing.timestampUrl)) throw new Error('invalid Authenticode configuration');
  }
  keys(value.nsis, ['installMode','languages','displayLanguageSelector'], 'nsis');
  if (!['currentUser','perMachine','both'].includes(value.nsis.installMode) || typeof value.nsis.displayLanguageSelector !== 'boolean'
      || !Array.isArray(value.nsis.languages) || !value.nsis.languages.length || value.nsis.languages.some(item => !['SimpChinese','English'].includes(item)) || new Set(value.nsis.languages).size !== value.nsis.languages.length) throw new Error('invalid NSIS options');
  if (value.resources !== undefined) {
    if (!Array.isArray(value.resources)) throw new Error('resources must be an array');
    for (const resource of value.resources) {
      keys(resource,['source','macos','windows',...(Object.hasOwn(resource ?? {},'linux') ? ['linux'] : [])],'resource');
      for (const [key,item] of Object.entries(resource)) { text(item,`resource ${key}`); relativePath(item); }
    }
  }
  return value;
}

/** Cargo 自己解析 TOML；只接受根工作区内选定的原生桌面包和二进制。 */
export function projectFacts(root, metadata, config) {
  const policy = desktopPolicy(metadata);
  if (path.resolve(metadata.workspace_root) !== root) throw new Error('Cargo workspace must equal project root');
  const packages = metadata.packages.filter(item => item.name === config.package && metadata.workspace_members.includes(item.id));
  if (packages.length !== 1) throw new Error('packaging package must resolve to one workspace member');
  const pkg = packages[0];
  const app = readDocument(root, 'nsh.json');
  if (app.version !== pkg.version) throw new Error('nsh.json version differs from Cargo');
  if (app.id !== config.identifier || app.rust !== config.package || app.root !== 'App') throw new Error('nsh.json app identity or Rust root differs from packaging');
  const member = path.relative(root, pkg.manifest_path).split(path.sep).join('/');
  safePath(root, member, { type: 'file' });
  if (!pkg.targets.some(item => item.name === config.binary && item.kind.includes('bin'))) throw new Error('selected GUI binary is absent');
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/u.exec(pkg.version);
  if (!match || BigInt(match[1]) > 18446744073709551615n || Number(match[2]) > 99 || Number(match[3]) > 99) throw new Error('invalid base-100 Cargo version');
  if (config.package !== policy['project-id'] + '_nsh' || member !== config.package + '/Cargo.toml') {
    throw new Error('NSH package must match the desktop member');
  }
  const manifests = policy['rust-test-manifests'] ?? ['Cargo.toml'];
  if (!Array.isArray(manifests) || !manifests.length) throw new Error('rust-test-manifests must not be empty');
  for (const manifest of manifests) safePath(root, manifest, { type: 'file' });
  return { project: policy['project-id'], version: pkg.version, manifests, lockPolicy: policy['dependency-lock-policy'] ?? 'ignored', platforms: policy['target-platforms'] };
}

/** 配置读取不做修正，缺失资产在选定平台构建时阻断。 */
export function readConfig(root) {
  return validateConfig(readDocument(root, 'packaging/nsh.json'));
}

/** 入口和打包配置使用相同的 UTF-8、长度和重复键检查。 */
function readDocument(root, relative) {
  const file = safePath(root, relative, { type: 'file' });
  if (fs.statSync(file).size > 64 * 1024) throw new Error('NSH config exceeds 64 KiB');
  const source = new TextDecoder('utf-8',{ fatal: true }).decode(fs.readFileSync(file));
  const value = JSON.parse(source);
  const frames = [];
  for (const match of source.matchAll(/"(?:\\.|[^"\\])*"|[{}\[\],:]|true|false|null|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/gu)) {
    const token = match[0], current = frames.at(-1);
    if (token === '{') frames.push({ object: true, key: true, keys: new Set() });
    else if (token === '[') frames.push({ object: false });
    else if (token === '}' || token === ']') frames.pop();
    else if (token === ',' && current?.object) current.key = true;
    else if (token === ':' && current?.object) current.key = false;
    else if (token.startsWith('"') && current?.object && current.key) {
      const key = JSON.parse(token);
      if (current.keys.has(key)) throw new Error(`duplicate NSH config field: ${key}`);
      current.keys.add(key);
    }
  }
  return value;
}
