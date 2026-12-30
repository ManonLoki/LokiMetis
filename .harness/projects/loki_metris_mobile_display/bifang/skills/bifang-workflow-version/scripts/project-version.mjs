import { readReleaseHistory } from './release-history.mjs';

const productVersion = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/u;
const maximumMajor = '18446744073709551615';

export function verifyReleaseVersion(value) {
  const parts = typeof value === 'string' ? productVersion.exec(value) : null;
  if (!parts) throw new Error('发布版本须使用 x.y.z');
  const [, major, minor, patch] = parts;
  if (major.length > maximumMajor.length || (major.length === maximumMajor.length && major > maximumMajor)) {
    throw new Error('semantic version major must be within 0..' + maximumMajor);
  }
  if (minor.length > 2 || patch.length > 2) {
    throw new Error('semantic version minor and patch components must be within 0..99');
  }
  return value;
}

export function summarizeProjectVersions(sources) {
  if (!sources.length) throw new Error('需要至少一个项目版本来源');
  for (const { capability, version } of sources) {
    if (typeof version !== 'string' || !version.trim()) throw new Error(capability + ' 没有返回有效的项目版本');
  }
  const { version } = sources[0];
  if (sources.some(source => source.version !== version)) {
    throw new Error('组合项目的发布版本须一致：' + sources.map(item => item.capability + '=' + item.version).join('、'));
  }
  return { version, sources };
}

/** Compute one product increment per release, retaining the existing base-100 component bounds. */
export function nextProductVersion(previous, changes) {
  const [major, minor, patch] = verifyReleaseVersion(previous).split('.').map(BigInt);
  let value = major * 10000n + minor * 100n + patch;
  if (changes.includes('feature')) value += 100n - patch;
  else if (changes.includes('fixed')) value += 1n;
  return verifyReleaseVersion([value / 10000n, value / 100n % 100n, value % 100n].join('.'));
}

export function calculateReleaseVersion(options) {
  const { currentVersion, channel = 'release' } = options;
  verifyReleaseVersion(currentVersion);
  const { baseline, changes } = readReleaseHistory(options, verifyReleaseVersion);
  const expectedVersion = baseline ? nextProductVersion(baseline.version, changes) : currentVersion;
  const buildNumberIncrement = baseline ? Number(expectedVersion !== baseline.version) : null;
  let action = 'initial';
  if (baseline) {
    if (buildNumberIncrement === 1) action = 'bump';
    else if (!changes.length && !baseline.channels.includes(channel)) action = 'promote';
    else action = 'unchanged';
  }
  return { previousVersion: baseline?.version ?? null, baselineTag: baseline?.tag ?? null,
    baselineHead: baseline?.head ?? null, changes, expectedVersion, buildNumberIncrement, action };
}

export { renderJsonVersion } from './json-version.mjs';
