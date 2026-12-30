import { createHash, createPublicKey, X509Certificate } from 'node:crypto';
import { lstatSync, readFileSync } from 'node:fs';
import path from 'node:path';

const directory = 'update-verification';
const declaration = directory + '.json';
const sha256 = data => createHash('sha256').update(data).digest('hex');
const ordinary = file => lstatSync(file, { throwIfNoEntry: false });

function publicFingerprint(bytes, file) {
  const pem = /^-----BEGIN (PUBLIC KEY|RSA PUBLIC KEY|CERTIFICATE)-----\r?\n([A-Za-z0-9+/=\r\n]+)\r?\n-----END \1-----(?:\r?\n)?$/u.exec(bytes.toString('latin1'));
  if (!pem) throw new Error(file + ' 需要单个 PEM 公钥或公有证书');
  const encoded = pem[2].replace(/[\r\n]/gu, '');
  const der = Buffer.from(encoded, 'base64');
  if (der.toString('base64') !== encoded) throw new Error(file + ' 的 PEM 编码无效');
  try {
    const certificate = pem[1] === 'CERTIFICATE' ? new X509Certificate(der) : undefined;
    const type = pem[1] === 'RSA PUBLIC KEY' ? 'pkcs1' : 'spki';
    const key = certificate?.publicKey ?? createPublicKey({ key: der, format: 'der', type });
    const canonical = certificate?.raw ?? key.export({ format: 'der', type });
    if (!canonical.equals(der)) throw new Error('unexpected DER data');
    return sha256(key.export({ format: 'der', type: 'spki' }));
  } catch {
    throw new Error(file + ' 的公开验证材料无法解析');
  }
}

export function readPublicVerification(root) {
  const manifest = path.join(root, declaration);
  const stat = ordinary(manifest);
  if (!stat) return [];
  if (!stat.isFile()) throw new Error(declaration + ' 应为普通文件');
  const config = JSON.parse(readFileSync(manifest, 'utf8'));
  if (!config || Object.keys(config).length !== 1 || !Array.isArray(config.publicKeys)) {
    throw new Error(declaration + ' 应声明 publicKeys 列表');
  }
  const seen = new Set();
  return config.publicKeys.map(file => {
    if (typeof file !== 'string' || !/^update-verification\/[A-Za-z0-9][A-Za-z0-9._-]*\.pem$/u.test(file) ||
        /^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/iu.test(path.basename(file)) || seen.has(file.toLowerCase())) {
      throw new Error(declaration + ' 应列出 update-verification/ 内互不重复的 PEM 文件');
    }
    seen.add(file.toLowerCase());
    const source = path.join(root, file);
    if (!ordinary(path.join(root, directory))?.isDirectory() || !ordinary(source)?.isFile()) {
      throw new Error(file + ' 应为项目内的普通文件');
    }
    const bytes = readFileSync(source);
    return { path: file, size: bytes.length, sha256: sha256(bytes), fingerprint: publicFingerprint(bytes, file) };
  });
}
