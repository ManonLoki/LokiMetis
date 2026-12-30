// Plan fields select the contract. A runner's overall status is never a business assertion.
const blocked = reason => ({ status: 'blocked', reason });
const fail = reason => ({ status: 'fail', reason });
const pass = reason => ({ status: 'pass', reason });
const record = value => value !== null && typeof value === 'object' && !Array.isArray(value);
const text = value => typeof value === 'string' && value.trim().length > 0;
const bool = value => typeof value === 'boolean';
const count = value => Number.isSafeInteger(value) && value >= 0;
const positive = value => count(value) && value > 0;
const fingerprints = list => Array.isArray(list) && Array.from(list).every(text);
const documents = list => fingerprints(list) && list.length > 0;
const rows = list => fingerprints(list) && new Set(list).size === list.length;
const equal = (a, b) => a.length === b.length && a.every((entry, i) => entry === b[i]);

// Before/after describe a single action window, not the final count of all like-named items.
function write(f, r) {
  const { before, after, uiCount } = f;
  if (!rows(before) || !rows(after) || !count(uiCount)) return blocked('缺少唯一记录指纹或独立会话读回');
  const unchanged = before.every(row => after.includes(row));
  if (r.mode === 'independent') {
    const expected = r.count === undefined ? 1 : r.count;
    if (f.newIntent !== true || !positive(expected)) return blocked('缺少独立新建意图或计划数量');
    return unchanged && after.length === before.length + expected && uiCount === after.length
      ? pass('独立新增数量正确，原记录保留') : fail('独立新增数量、原记录或界面读回不符');
  }
  if (!before.length || f.sameIntent !== true) return blocked('未确认原操作及其已提交记录');
  if (r.mode === 'conflict') {
    if (f.changedPayload !== true || !bool(f.rejected)) return blocked('缺少变更内容的冲突实测');
    if (!f.rejected) return fail('同一意图更换内容未被拒绝');
  } else if (r.mode === 'retry' || r.mode === 'restartRetry') {
    if (f.committedBeforeDrop !== true || f.responseLost !== true || f.retried !== true)
      return blocked('缺少提交后丢失回执并实际重试的证据');
    if (r.mode === 'restartRetry' && f.restartedBeforeRetry !== true) return blocked('未证明重启后再次提交');
    if (before.length !== 1) return fail('首次提交已经产生多条记录');
  } else return blocked('未识别写入规则');
  return unchanged && after.length === before.length && uiCount === after.length
    ? pass('原记录及独立会话读回一致') : fail('原记录发生变化、重复生效或界面读回不符');
}

// Some native receipts contain only the host's comparison plus file identity.
// Accept that narrower proof only if the frozen plan explicitly permits it.
function snapshot(f, r) {
  if (f.snapshot !== undefined || f.changed !== undefined) {
    if (!documents(f.snapshot) || !documents(f.changed)) return blocked('缺少恢复前资料或快照内容读回');
    return equal(f.snapshot, f.changed) ? pass('快照保留导出后的变更') : fail('快照未保留恢复前资料');
  }
  if (r.allowDriverReadback !== true || !count(f.snapshotCount) || !text(f.snapshotHash) || !bool(f.containsChanges))
    return blocked('缺少可核验的快照及变更对账');
  return f.snapshotCount === 1 && f.containsChanges ? pass('本机断言确认唯一快照保留变更') : fail('本机快照数量或内容不符');
}

function backupCore(f, r) {
  switch (r.mode) {
    case 'snapshot': return snapshot(f, r);
    case 'empty':
      if (f.initialCount !== 0 || !['empty', 'success'].includes(f.feedback) || !bool(f.fileWritten) || !bool(f.queued))
        return blocked('未核实空资料、明确反馈、文件及排队状态');
      if (f.feedback === 'success' && f.fileWritten && f.importRejected === true) return fail('空资料提示备份成功，原件却无法导入');
      return f.feedback === 'empty' && !f.fileWritten && !f.queued
        ? pass('明确提示无资料，未生成文件或安排恢复') : fail('空资料反馈错误或产生副作用');
    case 'export':
      if (!documents(f.source)) return blocked('缺少导出前资料摘要');
      if (f.archive !== undefined) {
        if (!fingerprints(f.archive)) return blocked('缺少导出内容读回');
        return equal(f.source, f.archive) ? pass('导出与源资料一致') : fail('导出内容与源资料不符');
      }
      if (r.allowDriverReadback !== true || !text(f.archiveHash) || !positive(f.bytes) || !bool(f.archiveMatchesSource))
        return blocked('缺少归档内容对账');
      return f.archiveMatchesSource ? pass('本机断言确认导出与源资料一致') : fail('本机导出对账不符');
    case 'import':
      if (!text(f.archiveHash) || !bool(f.accepted)) return blocked('缺少档案标识或导入结果');
      if (!f.accepted) return fail('导出的档案被拒绝导入');
      if (!text(f.requestHash)) return blocked('缺少待恢复请求摘要');
      if (f.archiveHash !== f.requestHash) return fail('排入恢复的档案不符');
      if (f.before !== undefined || f.pending !== undefined) {
        if (!documents(f.before) || !documents(f.pending)) return blocked('缺少待重启期间资料对账');
        return equal(f.before, f.pending) ? pass('待恢复档案匹配且当前资料未变') : fail('重启前资料被提前替换');
      }
      if (r.allowDriverReadback !== true || !bool(f.unchangedBeforeRestart)) return blocked('缺少重启前资料对账');
      return f.unchangedBeforeRestart ? pass('档案匹配，本机断言确认待重启期间资料未变') : fail('重启前资料被提前替换');
    case 'restore':
      if (![f.exported, f.changed, f.restored].every(documents) || equal(f.exported, f.changed)
        || f.restarted !== true || !bool(f.requestCleared)) return blocked('缺少可区分的变更、重启或恢复读回');
      if (!equal(f.exported, f.restored) || !f.requestCleared) return fail('恢复结果不符或请求未清除');
      if (r.requireSnapshot === false) return pass('重启后资料一致且请求已清除，快照另验');
      if (!documents(f.snapshot)) return blocked('缺少回退快照读回');
      return equal(f.changed, f.snapshot) ? pass('重启恢复一致，快照保留新增资料') : fail('回退快照内容不符');
    default: return blocked('未识别备份规则');
  }
}

function backup(f, r) {
  const result = backupCore(f, r);
  if (result.status !== 'pass') return result;
  // Never discard a second observation because the detailed fingerprints happened to match.
  const extra = { export: 'archiveMatchesSource', import: 'unchangedBeforeRestart',
    snapshot: 'containsChanges', restore: 'containsChanges' }[r.mode];
  if (extra && Object.hasOwn(f, extra) && f[extra] !== true)
    return blocked('文档指纹与本机对账不一致或不完整，需核查');
  if (['snapshot','restore'].includes(r.mode) && Object.hasOwn(f,'snapshotCount')) {
    if (!count(f.snapshotCount)) return blocked('快照计数无效');
    if (f.snapshotCount !== 1) return fail('回退快照数量不符');
  }
  const checks = r.mode === 'export' ? [['envelopeMatches', 'requireEnvelope', '归档结构']] :
    r.mode === 'restore' ? [['visibleMatches', 'requireVisible', '界面读回'], ['byteExact', 'requireByteExact', '字节对账']] : [];
  for (const [key, required, label] of checks) {
    if (f[key] === false) return fail(label + '不符');
    if ((Object.hasOwn(f, key) || r[required] === true) && !bool(f[key])) return blocked('缺少有效的' + label + '结果');
  }
  return result;
}

function ui(f, r) {
  if (f.visible !== true) return blocked('缺少实际可见控件');
  const keys = ['text', 'enabled', 'expanded'].filter(key => Object.hasOwn(r, key));
  if (!keys.length) return blocked('缺少控件验证目标');
  if (keys.includes('text') && (!text(r.text) || !text(r.locale) || f.locale !== r.locale || typeof f.text !== 'string'))
    return blocked('缺少目标语言下的控件文字');
  if (keys.includes('expanded') && f.attempted !== true) return blocked('未操作展开控件');
  for (const key of keys) {
    if (key !== 'text' && (!bool(r[key]) || !bool(f[key]))) return blocked('缺少控件状态读回');
    if (r[key] !== f[key]) return fail(key === 'text' ? '可见文案与预期不符' : '实际控件状态与预期不符');
  }
  return pass('所测控件属性符合预期');
}

function fault(f, r) {
  if (r.target !== undefined && (!text(r.target) || f.target !== r.target)) return blocked('未命中目标环境');
  if (!text(r.stage) || f.stage !== r.stage) return blocked('未命中计划故障时点');
  if (!documents(f.before) || !documents(f.after)) return blocked('缺少故障前后资料对账');
  return equal(f.before, f.after) ? pass('故障时点命中且恢复对账一致') : fail('故障恢复后资料不符');
}

function capacity(f, r) {
  if (!positive(r.minInFlight) || !Number.isFinite(r.minSeconds) || r.minSeconds <= 0
    || !Number.isFinite(r.maxP95Ms) || r.maxP95Ms < 0 || !Number.isFinite(r.maxErrorRate)
    || r.maxErrorRate < 0 || r.maxErrorRate > 1) return blocked('缺少负载、时长或性能目标');
  if (!positive(f.peakInFlight) || !Number.isFinite(f.seconds) || f.peakInFlight < r.minInFlight || f.seconds < r.minSeconds)
    return blocked('实际在途峰值或运行时长未覆盖目标');
  if (!positive(f.requests) || f.requests < f.peakInFlight || !count(f.errors) || f.errors > f.requests
    || !Number.isFinite(f.p95Ms) || f.p95Ms < 0) return blocked('缺少有效请求样本、错误数或延迟');
  return f.p95Ms <= r.maxP95Ms && f.errors / f.requests <= r.maxErrorRate
    ? pass('实测峰值、时长、延迟与错误率满足所列目标') : fail('实测延迟或错误率超出目标');
}

// Solid, encoded sRGB layers in paint order. Complex backgrounds need host evidence.
function contrast(f, r) {
  const rgb = value => typeof value === 'string' && /^#[0-9a-f]{6}$/iu.test(value);
  const channels = value => value.slice(1).match(/../gu).map(pair => parseInt(pair, 16) / 255);
  const opacity = n => Number.isFinite(n) && n >= 0 && n <= 1;
  const blend = (base, color, alpha) => channels(color).map((v, i) => alpha * v + (1 - alpha) * base[i]);
  const luminance = color => color.reduce((y, c, i) =>
    y + [0.2126, 0.7152, 0.0722][i] * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4), 0);
  if (!text(r.state) || f.state !== r.state || !Number.isFinite(r.minRatio) || r.minRatio < 1 || r.minRatio > 21 ||
      f.surface !== 'solid-srgb' || !rgb(f.background) || !rgb(f.foreground) ||
      !opacity(f.textOpacity) || !Array.isArray(f.overlays)) return blocked('缺少对应状态的均匀 sRGB 表面、文字或阈值');
  let background = channels(f.background);
  for (const layer of f.overlays) {
    if (!record(layer) || !rgb(layer.color) || !opacity(layer.opacity)) return blocked('叠色数据不完整');
    background = blend(background, layer.color, layer.opacity);
  }
  const a = luminance(background), b = luminance(blend(background, f.foreground, f.textOpacity));
  const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  const detail = '文字对比度约 ' + ratio.toFixed(3) + '∶1，目标 ' + r.minRatio + '∶1';
  return ratio >= r.minRatio ? pass(detail) : fail(detail);
}

const checks = new Map(Object.entries({ write, backup, ui, fault, capacity, contrast }));
export function observe(kind, facts, rule = {}) {
  if (!record(facts) || !record(rule)) return blocked('缺少结构化观察或规则');
  return checks.has(kind) ? checks.get(kind)(facts, rule) : blocked('未识别观察类型');
}
