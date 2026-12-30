import {observe} from './observations.mjs'

export const modes = ['quick','focus','full','release','inspect']
export const hex = value => typeof value==='string' && /^[a-f0-9]{64}$/.test(value)
export const text = value => typeof value==='string' && value.trim().length>0
export function check(condition, message) {
  if (!condition) throw new Error(message)
}
export function id(value, key) {
  check(typeof value==='string' && /^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,119}$/.test(value), '无效标识 '+key)
}
const compare = (a,b) => a<b ? -1 : a>b ? 1 : 0
const blocked = reason => ({status:'blocked',reason})
const disputed = reason => ({...blocked(reason),disputed:true})
const failure = reason => ({status:'fail',reason})

function validate(run) {
  check(run?.schemaVersion===1 && modes.includes(run.mode),'要求 schemaVersion 1 和有效 mode')
  check(['live','replay','fixture'].includes(run.source),'source 需标记 live、replay 或 fixture')
  for(const k of ['project','batch','member','target','channel']) id(run[k],k)
  check(hex(run.artifactSha256),'artifactSha256 需要小写 SHA-256')
  if(run.originSha256!==undefined)check(hex(run.originSha256),'无效的原件摘要')
  check(Array.isArray(run.cases) && run.cases.some(c=>c && c.required!==false),'计划须至少包含一个必测实例')
  const cases=new Map()
  for(const c of run.cases) {
    check(c && typeof c==='object','用例格式错误')
    for (const k of ['id','layer','environment','subject','kind']) id(c[k],k)
    check(c.required===undefined || typeof c.required==='boolean','required 应为布尔值')
    check(!cases.has(c.id),'重复计划 ID '+c.id)
    check(c.rule && typeof c.rule==='object' && !Array.isArray(c.rule),'缺少规则 '+c.id)
    if (c.kind==='assertions') check(Array.isArray(c.rule.keys) && c.rule.keys.length>0 &&
      c.rule.keys.every(text) && new Set(c.rule.keys).size===c.rule.keys.length,'断言键需非空且唯一 '+c.id)
    if (c.kind==='assertions') for(const k of c.rule.keys) id(k,'keys')
    cases.set(c.id,c)
  }
  for(const c of cases.values()){
    const seen=new Set([c.id])
    let parent=c.parent
    while(parent!==undefined){
      check(cases.has(parent) && !seen.has(parent),'父子关系缺失或循环 '+c.id)
      seen.add(parent)
      parent=cases.get(parent).parent
    }
  }
  return cases
}

function evaluateOne(run,hash,c,entry) {
  if(entry.error) return disputed(entry.error)
  const x=entry.receipt
  if(!x || typeof x!=='object') return disputed('缺少回执')
  const expected={
    project:run.project, batch:run.batch, member:run.member, target:run.target, channel:run.channel,
    caseId:c.id, attemptId:entry.attemptId, subject:c.subject, environment:c.environment, layer:c.layer,
    runtimeSha256:run.artifactSha256, planSha256:hash
  }
  const mismatch=Object.keys(expected).filter(k=>x[k]!==expected[k])
  if(mismatch.length) return disputed('身份或范围不匹配 '+mismatch.join(', '))
  if(run.source==='live' && x.countsOrigin!==undefined && x.countsOrigin!=='runner')
    return disputed('现场计划不可使用离线计数')
  if(x.proof!=='raw') return blocked('仅摘要或无原始断言，需补本轮可核验观察')
  const n=x.counts
  if(!n || !['discovered','executed','skipped','failed'].every(k=>Number.isSafeInteger(n[k]) && n[k]>=0)
    || n.executed+n.skipped!==n.discovered || n.failed>n.executed) return blocked('未提供有效的发现、执行、跳过与失败计数')
  if(!n.executed) return blocked('零执行或全跳过')
  if(x.complete!==true) return blocked('执行未完结，保留现场并核查超时或夹具')
  if(n.failed) return failure('执行器报告本实例有失败断言')
  const facts=x.facts
  if(!facts || typeof facts!=='object' || Array.isArray(facts))return blocked('缺少独立观测值')
  if(c.kind==='backup'){
    for(const k of ['archiveHash','requestHash','snapshotHash']){
      const v=facts[k]
      const alias=run.source==='replay' && typeof v==='string' && /^H[1-9]\d*$/.test(v)
      if(Object.hasOwn(facts,k) && !hex(v) && !alias) return disputed('无效的档案摘要 '+k)
    }
  }
  let result
  if(c.kind==='assertions'){
    const fail=c.rule.keys.filter(k=>Object.hasOwn(facts,k)&&facts[k]===false)
    const missing=c.rule.keys.filter(k=>!Object.hasOwn(facts,k)||facts[k]!==true)
    if(fail.length) return failure('断言失败 '+fail.join(', '))
    if(missing.length) return blocked('缺少断言 '+missing.join(', '))
    result={status:'pass',reason:'计划断言全部命中'}
  } else result=observe(c.kind,facts,c.rule)
  if(c.kind==='capacity' && [facts.peakInFlight,c.rule.minInFlight,facts.seconds,c.rule.minSeconds].every(Number.isFinite)){
    result.reason+='。实测峰值/目标 '+facts.peakInFlight+'/'+c.rule.minInFlight+
      '，时长/目标（秒） '+facts.seconds+'/'+c.rule.minSeconds
  }
  if(c.kind==='write' && Array.isArray(facts.before) && Array.isArray(facts.after) && Number.isSafeInteger(facts.uiCount)){
    result.reason+='。记录 '+facts.before.length+' → '+facts.after.length+'，界面 '+facts.uiCount
  }
  if(result.status==='fail')return result
  if(x.status!==undefined && !['passed','failed','blocked'].includes(x.status))
    return disputed('执行状态未知，需核查')
  if(x.status==='blocked') return blocked('执行器明确报告受阻')
  if(result.status==='pass' && x.status==='failed') return disputed('执行器与业务观察矛盾')
  if(x.exitCode!==0) return blocked('进程异常或未提供退出码，未证实业务失败')
  if(result.status==='pass' && n.skipped) return blocked('本实例仍有未执行的子检查，请分项登记')
  return result
}

function timeOf(value){
  if(typeof value!=='string' || !/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d{1,3})?Z$/.test(value))return NaN
  const ts=Date.parse(value)
  return Number.isFinite(ts) && new Date(ts).toISOString().slice(0,19)===value.slice(0,19) ? ts : NaN
}

function assessCase(run,hash,c,entries) {
  const attempts=entries.map(e=>{
    const x=e.receipt
    const info={attemptId:e.attemptId,sha256:e.sha256}
    if(Number.isFinite(timeOf(x?.observedAt)))info.observedAt=x.observedAt
    if(x?.previousAttemptId!==undefined && entries.some(y=>y.attemptId===x.previousAttemptId))
      info.previousAttemptId=x.previousAttemptId
    if(Number.isSafeInteger(x?.exitCode)) info.exitCode=x.exitCode
    if(x?.counts) info.counts=Object.fromEntries(['discovered','executed','skipped','failed']
      .filter(k=>Number.isSafeInteger(x.counts[k])).map(k=>[k,x.counts[k]]))
    return {...info,...evaluateOne(run,hash,c,e)}
  }).sort((a,b)=>compare(a.attemptId,b.attemptId))
  const byId=new Map(entries.map(e=>[e.attemptId,e.receipt]))
  const visited=new Set()
  let inconsistent=false
  for(const e of entries){
    let x=e.receipt
    const path=new Set()
    while(x && !visited.has(x)){
      if(path.has(x)){inconsistent=true;break}
      path.add(x)
      const time=timeOf(x.observedAt)
      if(x.observedAt!==undefined && !Number.isFinite(time)) inconsistent=true
      if(x.previousAttemptId===undefined) break
      const prev=byId.get(x.previousAttemptId)
      if(!prev || !(timeOf(prev.observedAt)<time)) inconsistent=true
      x=prev
    }
    for(const v of path) visited.add(v)
  }
  const missing=['steps','expected'].filter(k=>!text(c[k]))
  // Same candidate: an observed failure survives another green attempt.
  // An incomplete attempt can be filled by a complete one of identical scope.
  let status='blocked',reason='没有对应尝试'
  const failed=attempts.filter(a=>a.status==='fail')
  if(failed.length){
    status='fail'
    reason=failed[0].reason
    if(attempts.some(x=>x.status==='pass')) reason+='。同候选结果冲突，保留失败'
  }else if(inconsistent) reason='尝试前序或时间矛盾，需核查'
  else if(attempts.some(x=>x.disputed)) reason=attempts.find(x=>x.disputed).reason
  else if(missing.length) reason='计划缺字段 '+missing.join(', ')
  else if(attempts.some(a=>a.status==='pass')){
    status='pass'
    reason=attempts.find(a=>a.status==='pass').reason
  } else if(attempts.length) reason=attempts[0].reason
  return {id:c.id,parent:c.parent,subject:c.subject,environment:c.environment,layer:c.layer,
    required:c.required!==false, status,reason,attempts}
}

function groupResults(results,plan){
  const groups=new Map()
  for(const row of results){
    let parent=row.parent
    while(parent){
      if(!groups.has(parent)) groups.set(parent,[results.find(r=>r.id===parent)])
      groups.get(parent).push(row)
      parent=plan.get(parent).parent
    }
  }
  return [...groups].map(([id,rows])=>{
    const open=rows.filter(r=>r.required && r.status!=='pass')
    return {id,status:open.some(r=>r.status==='fail')?'fail':open.length?'blocked':'pass',
      open:open.map(r=>r.id).sort()}
  }).sort((a,b)=>compare(a.id,b.id))
}

export function evaluate(run,hash,entries) {
  check(hex(hash),'无效计划摘要')
  const cases=validate(run)
  const byCase=new Map([...cases.keys()].map(k=>[k,[]]))
  const seen=new Set()
  for(const e of entries){
    id(e?.attemptId,'attemptId')
    id(e?.caseId,'caseId')
    check(!seen.has(e.attemptId),'重复尝试 '+e.attemptId)
    check(cases.has(e.caseId),'未登记的计划实例 '+e.caseId)
    seen.add(e.attemptId)
    byCase.get(e.caseId).push(e)
  }
  const results=[...cases.values()].map(c=>assessCase(run,hash,c,byCase.get(c.id)))
    .sort((a,b)=>compare(a.id,b.id))
  const groups=groupResults(results,cases)
  const required=results.filter(x=>x.required)
  const open=required.filter(x=>x.status!=='pass')
  const warnings=[]
  if(run.mode==='release'){
    if(run.channel!=='release') warnings.push('交付渠道与正式候选不符')
    if(run.source!=='live') warnings.push('样本或历史回放不具备正式放行资格')
    if(!required.some(r=>['host','artifact'].includes(r.layer) && r.status==='pass'))
      warnings.push('没有通过交付物或目标宿主的必测检查')
  }
  if(results.some(x=>!x.required && x.status!=='pass')) warnings.push('选测遗留需人工评估，不自动接受风险')
  const code=open.some(x=>x.status==='fail')?1:open.length||warnings.length?2:0
  const decision=code===1?'必测失败':code===2?'暂缓判断':run.mode==='release'?'建议发布（限已登记范围）':'所测范围通过'
  return {schemaVersion:1,project:run.project,batch:run.batch,member:run.member,target:run.target,
    mode:run.mode,source:run.source,channel:run.channel,artifactSha256:run.artifactSha256,
    planSha256:hash,originSha256:run.originSha256,attemptCount:entries.length,required:required.length,passed:required.length-open.length,
    open:open.map(r=>r.id),decision,code,warnings,groups,results}
}

export function combine(targets) {
  check(targets.length>0,'没有目标')
  const key=x=>JSON.stringify([x.project,x.batch,x.member,x.target,x.artifactSha256])
  check(new Set(targets.map(key)).size===targets.length,'重复目标或重复候选，禁止合并计数')
  return {schemaVersion:1,code:targets.some(x=>x.code===1)?1:targets.some(x=>x.code===2)?2:0,
    targets:[...targets].sort((a,b)=>compare(key(a),key(b)))}
}
