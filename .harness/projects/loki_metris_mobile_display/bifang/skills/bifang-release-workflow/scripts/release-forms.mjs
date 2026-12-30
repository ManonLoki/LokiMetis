const gateDecisionFields = [
  { id: 'enabled', type: 'boolean', required: true },
  { id: 'reason', type: 'string', required: false, help: '填写跳过原因时提供具体说明。' },
  { id: 'risk', type: 'string', required: false, help: '填写风险时提供具体说明。' },
];
const releaseDate = new Intl.DateTimeFormat('en-CA', {
  timeZone: 'Asia/Shanghai', year: 'numeric', month: '2-digit', day: '2-digit',
});

function today() {
  const { year, month, day } = Object.fromEntries(releaseDate.formatToParts().map(({ type, value }) => [type, value]));
  return year + '-' + month + '-' + day;
}

export function describeReleaseFields({ releaseStages }) {
  return [
    { id: 'channel', label: '发布渠道', type: 'choice', options: releaseStages, required: true },
    { id: 'remote', label: 'Git 远端', type: 'string', required: false, derived: true,
      help: '默认使用 origin 或唯一的已配置远端。有其他明确选择时填写远端名。' },
    { id: 'branch', label: '远端主分支', type: 'choice', options: ['main', 'master'], required: false, derived: true,
      help: '默认从所选远端识别 main 或 master，发布时使用该分支的最新提交。' },
    { id: 'targetBranch', label: '目标发布分支', type: 'string', required: false, derived: true,
      help: '由 channel 确定，显式填写时须与 channel 完全相同。Workspace 各成员共享同名渠道分支。' },
    { id: 'tag', label: '发布标签', type: 'string', required: false, derived: true,
      help: '默认按源码版本、渠道和日期生成。自定义标签须是合法的 Git 标签名且包含源码版本，Monorepo 中须以该成员 ID 和斜杠开头。' },
    { id: 'version', label: '源码版本', type: 'string', required: false, derived: true,
      help: '使用远端源码已经提交的版本。显式填写时须与源码版本一致。' },
    { id: 'date', label: '发布日期', type: 'date', required: false, derived: true,
      help: '默认使用中国标准时间的日期，可按 YYYY-MM-DD 固定本次打标签的日期。' },
    { id: 'gates', label: '本次发布的可选检查', type: 'object', required: false,
      help: '复用本次已确认的检查。省略时执行单元测试。填写时提供 E2E 和语义审查的启用值，启用语义审查时附上本成员的 evidence。',
      choices: [
        { id: 'e2e', label: '源码端到端验收（E2E）', type: 'object', required: true, fields: gateDecisionFields,
          help: '此阶段执行可直接检验源码的命令。制品端到端验收由单独请求的 build --e2e 执行。' },
        { id: 'semanticReview', label: '语义审查', type: 'object', required: true, fields: [...gateDecisionFields,
          { id: 'evidence', type: 'object', requiredWhen: { enabled: true }, fields: ['file', 'sha256', 'sourceHead', 'summary'],
            help: 'file 须为绝对路径，sha256 与文件内容一致，sourceHead 须匹配本次远端源码提交。' }] },
      ] },
  ];
}

export async function parseReleaseRequest(input, { assertFields, readReleaseGates, releaseStages, verifyReleaseVersion, defaultVersion }) {
  assertFields(input, [...describeReleaseFields({ releaseStages }).map(field => field.id), 'notes'], 'release');
  const { branch, channel, targetBranch, tag, remote } = input;
  if (remote !== undefined && (typeof remote !== 'string' || !remote.trim() || remote !== remote.trim())) {
    throw new Error('remote 须为已配置的 Git 远端名');
  }
  if (branch !== undefined && !['main', 'master'].includes(branch)) throw new Error('发布来源须为远端 main 或 master');
  if (!releaseStages.includes(channel)) throw new Error('发布渠道必须是 test、beta 或 release');
  if (targetBranch !== undefined && targetBranch !== channel) throw new Error('targetBranch 必须等于发布渠道 ' + channel);
  const requestedVersion = input.version === undefined ? defaultVersion : input.version;
  const version = requestedVersion === undefined ? undefined : await verifyReleaseVersion(requestedVersion);
  if (defaultVersion !== undefined && version !== defaultVersion) {
    throw new Error('发布请求的 version 须与远端源码版本 ' + defaultVersion + ' 一致');
  }
  if (tag !== undefined) {
    if (typeof tag !== 'string' || !tag || /[\s\u0000-\u001f\u007f]/u.test(tag)) throw new Error('无效的发布标签 tag');
    if (version !== undefined && !tag.includes(version)) throw new Error('自定义发布标签 tag 须包含源码版本号 ' + version);
  }
  const date = input.date === undefined ? today() : input.date;
  if (typeof date !== 'string' || !/^\d{4}-\d{2}-\d{2}$/u.test(date)) throw new Error('date 须为 YYYY-MM-DD 格式的日期');
  const day = new Date(date + 'T00:00:00Z');
  if (!Number.isFinite(day.valueOf()) || date !== day.toISOString().slice(0, 10)) throw new Error('date 须为 YYYY-MM-DD 格式的日期');
  return { branch, remote, channel, targetBranch, tag, version, date, gates: readReleaseGates(input.gates === undefined
    ? { e2e: { enabled: false }, semanticReview: { enabled: false } } : input.gates) };
}
