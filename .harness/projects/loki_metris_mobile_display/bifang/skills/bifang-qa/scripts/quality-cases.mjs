// Drafts for the existing plan.cases protocol. They never constitute observations.
const templates = [
  ['T01', 'late', 'component', '两个订阅共享读取，强制刷新后令旧读取分别晚成功和晚失败', '一次初读，保留刷新后的数据、错误和忙碌状态', 'sharedRead latestWins currentError'],
  ['T01', 'resume', 'host', '隐藏后连续失效，再恢复与卸载', '合并补读，解绑后不再写回', 'paused coalesced released'],
  ['T02', 'equivalence', 'unit', '同一快照用空集、重复、极值对比快慢路径，分块中取消', '结果、顺序和错误一致，不提交部分结果', 'equivalent ordered cancelSafe'],
  ['T02', 'resources', 'host', '固定输入、环境、模式与操作，记录前后曲线和取消响应', '可比且满足本次计划约定的预算', 'comparable withinBudget responsive'],
  ['T03', 'recover', 'host', '并发写同一目标，在替换前后中断并重复恢复', '只读到完整版本，保留其他写入者的文件', 'completeVersion ownedCleanup repeatable'],
  ['T04', 'bindings', 'database', '复用连接，交替绑定空值、不同整数宽度和极值，回读结果', '类型兼容或如约诊断，不隐式截断', 'connectionReused typeChecked exactReadback'],
  ['T05', 'glyphs', 'render', '混排组合字符、缺字和不同字重，缩到省略号也放不下', '字素完整，缺字局部处理，绘制在界内', 'clustersIntact localFallback insideBounds'],
  ['T06', 'trial', 'source', '比较原版与试应用版，改变来源、摘要、顺序并重复应用', '有效补丁能应用，无效输入被拒，复核退役条件', 'trialApplied invalidRejected retirementChecked'],
  ['T06', 'archive', 'artifact', '将实际补丁回执与目标和归档比对，再运行原问题用例', '来源和有序摘要一致，问题已修复', 'targetBound hashesMatch regressionPassed'],
  ['D01', 'hover', 'render', '读取悬停时均匀底色、覆盖层和普通文字色', '最终合成对比度满足所选阈值', { state: 'hover', minRatio: 4.5 }],
  ['D02', 'type', 'render', '切换不同位数、单位、混排和回退字体', '基线稳定，关键信息可读', 'baselineStable fullValue'],
  ['D03', 'icons', 'render', '亮暗底切换透明和彩色图片，模拟加载失败', '轮廓可辨，位置稳定，原图未改写', 'visible stableSlot originalIntact'],
  ['D04', 'layout', 'host', '断点两侧放大字体并滚到末项', '长标题不遮挡操作，末项和焦点可达', 'noOverlap lastReachable focusVisible'],
  ['D05', 'composition', 'render', '同宽异高、同高异宽以及无图时比较首屏', '主次清楚，主体与文字安全区得到保护', 'priorityClear safeCrop readable'],
  ['D06', 'focus', 'host', '刷新、重试、关闭再返回，开启减少动效后重放', '阅读位置和焦点合理，终态一致', 'positionKept focusRestored sameEndState'],
];

export function qualityCases(topics) {
  const selected = new Set(topics);
  if (!selected.size || [...selected].some(id => !templates.some(([topic]) => topic === id))) {
    throw new Error('请用 --topic 选择 T01 至 T06 或 D01 至 D06');
  }
  return templates.filter(([id]) => selected.has(id)).map(([subject, name, layer, steps, expected, rule]) => ({
    id: subject + '.' + name, subject, environment: 'isolated', layer, steps, expected,
    ...(typeof rule === 'string' ? { kind: 'assertions', rule: { keys: rule.split(' ') } }
      : { kind: 'contrast', rule: { ...rule } }),
  }));
}
