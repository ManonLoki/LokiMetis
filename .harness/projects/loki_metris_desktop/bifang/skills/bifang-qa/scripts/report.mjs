import {fresh,save,encode} from './files.mjs'

const names={pass:'通过',fail:'失败',blocked:'受阻'}
const sources={fixture:'合成示例',replay:'历史回放',live:'本轮现场记录'}
const quote=x=>'`'+x+'`'
function format(doc,compact){
  const lines=[compact?'# QA 摘要回传':'# QA 逐项验收报告','',
    '整体退出码 '+doc.code+'。各目标单独判定，范围外项目未评估。此报告不执行发布。','']
  for(const t of doc.targets){
    lines.push('## '+[t.project,t.member,t.target].map(quote).join(' / ')+'　'+t.decision,'',
      [sources[t.source],t.mode,t.channel,'批次 '+quote(t.batch),'必测通过 '+t.passed+'/'+t.required,
        '尝试 '+t.attemptCount].join(' · '),'','- 候选 SHA-256 '+quote(t.artifactSha256),
      '- 计划 SHA-256 '+quote(t.planSha256))
    if(t.originSha256) lines.push('- 原回执 SHA-256 '+quote(t.originSha256))
    if(t.source!=='live') lines.push('- 仅统计离线观察。没有启动被测应用，不能据此放行。')
    if(t.open.length) lines.push('- 未满足的必测项 '+t.open.map(quote).join('、'))
    for(const w of t.warnings)lines.push('- '+w)
    for(const g of t.groups)lines.push('- 汇总 '+quote(g.id)+' '+names[g.status]+' '+g.open.map(quote).join('、'))
    lines.push('','| 实例 | 范围 | 判定 | 依据 | 证据号 |','|---|---|---|---|---|')
    for(const r of t.results)lines.push('| '+quote(r.id)+(r.required?'':'（选测）')+' | '+
      [r.subject,r.environment,r.layer].map(quote).join(' / ')+' | '+names[r.status]+' | '+r.reason+
      ' | '+(r.attempts.map(x=>quote(x.attemptId)).join('、')||'未登记')+' |')
    if(!compact){
      lines.push('','### 尝试明细','','| 实例 | 尝试 | 执行/发现 | 退出码 | 判定与依据 | 回执 SHA-256（索引值） |','|---|---|---|---|---|---|')
      for(const r of t.results)for(const a of r.attempts)
        lines.push('| '+quote(r.id)+' | '+quote(a.attemptId)+' | '+(a.counts?.executed??'—')+'/'+(a.counts?.discovered??'—')+
          ' | '+(a.exitCode??'—')+' | '+names[a.status]+' · '+a.reason+' | '+quote(a.sha256)+' |')
    }
    lines.push('')
  }
  if(compact)lines.push('仅含结论与索引。复核须另取匹配的计划和回执，转发前检查所有代号。','')
  return lines.join('\n')
}
export function report(doc,out,inputs){
  const root=fresh(out,inputs)
  save(root,'decision.json',encode(doc))
  save(root,'decision.md',format(doc,false))
  save(root,'return.md',format(doc,true))
}
