import {qualityCases} from './quality-cases.mjs'
import {parseArgs} from 'node:util'
import {combine,check} from './evaluate.mjs'
import {readBundle,parse,read,encode} from './files.mjs'
import {report} from './report.mjs'
import {discover,preflight} from './discover.mjs'

const usage=`QA · 离线命令
  node scripts/qa.mjs cases --topic T01 [--topic D01]  只输出候选用例
  node scripts/qa.mjs discover --root 项目目录 [--mode release] [--project 成员ID]
  node scripts/qa.mjs preflight --input 动作数组.json
  node scripts/qa.mjs evaluate --input 批次目录 [--input 其他批次] --out 新目录
  模式 quick / focus / full / release / inspect
  判定退出码 0 所测范围通过，1 必测失败，2 受阻或待定，3 格式或工具错误
  发现命令仅输出清单。预检仅核对输入的数据。均不启动业务程序。`
const string={type:'string'},list={type:'string',multiple:true}
const options=new Map([
  ['cases',{topic:list}],
  ['discover',{root:string,mode:string,project:list}],
  ['preflight',{input:string}],
  ['evaluate',{input:list,out:string}]
])
function main([cmd,...args]){
  if(!cmd||cmd==='--help'||cmd==='help'){console.log(usage);return 0}
  check(options.has(cmd),'未知命令，使用 --help 查看用法')
  let v
  try{v=parseArgs({args,options:options.get(cmd),strict:true}).values}
  catch{throw Error('参数无效，使用 --help 查看用法')}
  if(cmd==='cases'){
    process.stdout.write(encode({cases:qualityCases(v.topic)}))
    return 0
  }
  if(cmd==='discover'){
    check(v.root,'缺少 --root')
    const data=discover(v.root,{mode:v.mode,projects:v.project})
    process.stdout.write(encode(data))
    return 0
  }
  check(v.input,'缺少 --input')
  if(cmd==='preflight'){
    const data=preflight(parse(read(v.input)))
    process.stdout.write(encode(data))
    return data.blocked.length?2:0
  }
  check(v.out,'缺少 --out')
  const doc=combine(v.input.map(readBundle))
  report(doc,v.out,v.input)
  for(const t of doc.targets)console.log([t.project,t.member,t.target,t.batch,t.source,t.decision,t.passed+'/'+t.required,
    ...t.open].join('  '))
  return doc.code
}
try {process.exitCode=main(process.argv.slice(2))}
catch(e){
  const msg=e.code ? '文件操作失败 '+e.code+'，请检查输入及输出父目录' :
    e.constructor===Error?e.message:'数据不符合约定，请核对输入结构'
  console.error('QA 未完成 · '+msg)
  process.exitCode=3
}
