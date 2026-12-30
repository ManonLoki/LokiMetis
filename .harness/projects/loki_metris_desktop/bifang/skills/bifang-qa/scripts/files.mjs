import {createHash} from 'node:crypto'
import {lstatSync,readFileSync,writeFileSync,mkdirSync,realpathSync} from 'node:fs'
import {resolve,dirname,relative,isAbsolute,sep,join} from 'node:path'
import {check,id,hex,evaluate} from './evaluate.mjs'

export const digest=bytes=>createHash('sha256').update(bytes).digest('hex')
export const encode=x=>JSON.stringify(x,null,2)+'\n'
export const save=(dir,file,content)=>writeFileSync(join(dir,file),content,{flag:'wx'})
const inside=(root,path)=>{
  const r=relative(root,path)
  return !(r==='..'||r.startsWith('..'+sep)||isAbsolute(r))
}
export function fresh(out,inputs=[]){
  check(typeof out==='string' && out.trim(),'请指定新的输出目录')
  const path=resolve(out)
  const parent=realpathSync(dirname(path))
  const actual=resolve(parent,relative(dirname(path),path))
  check(!inputs.some(input=>inside(realpathSync(input),actual)),'输出目录不能在输入批次中')
  check(!lstatSync(path,{throwIfNoEntry:false}),'输出路径已存在，请指定新的目录')
  mkdirSync(path)
  return path
}
export function read(file,label='输入'){
  const stat=lstatSync(file)
  check(stat.isFile()&&!stat.isSymbolicLink()&&stat.size<=16*1024*1024,label+' 必须是 16 MiB 以内的普通文件')
  return readFileSync(file)
}
function decode(bytes,label){
  try {return new TextDecoder('utf-8',{fatal:true}).decode(bytes)}
  catch {throw Error(label+' 要求 UTF-8')}
}
export function parse(bytes,label='输入'){
  try {return JSON.parse(typeof bytes==='string'?bytes:decode(bytes,label))}
  catch {throw Error(label+' 的 JSON 或 UTF-8 格式错误')}
}
function evidence(root,row){
  const {file,caseId,attemptId,sha256}=row
  id(caseId,'caseId'); id(attemptId,'attemptId')
  check(hex(sha256),'缺少有效的回执摘要 '+attemptId)
  check(typeof file==='string' && /^receipts\/[a-zA-Z0-9_-][a-zA-Z0-9_.-]{0,118}\.json$/.test(file) &&
    !/^receipts\/(con|prn|aux|nul|com\d|lpt\d)\./i.test(file),'非法回执路径 '+attemptId)
  const base={caseId,attemptId,sha256}
  let bytes
  try {
    const dir=join(root,'receipts')
    check(lstatSync(dir).isDirectory() && !lstatSync(dir).isSymbolicLink() &&
      inside(root,realpathSync(dir)),'回执目录不允许链接或越界')
    bytes=read(join(root,file),'回执 '+attemptId)
  } catch(e){
    if(e.code==='ENOENT')return {...base,error:'回执文件缺失'}
    throw e
  }
  if(digest(bytes)!==sha256)return {...base,error:'回执摘要与索引不一致'}
  return {...base,receipt:parse(bytes,'回执 '+attemptId)}
}
export function readBundle(input){
  check(lstatSync(input).isDirectory(),'输入批次必须为普通目录')
  const root=realpathSync(input)
  const plan=read(join(root,'plan.json'),'计划')
  const run=parse(plan,'plan.json')
  const lines=decode(read(join(root,'attempts.jsonl'),'尝试索引'),'attempts.jsonl').split(/\r?\n/)
  const entries=[]
  for(const [i,line] of lines.entries()){
    if(!line.trim())continue
    const row=parse(line,'attempts.jsonl 行 '+(i+1))
    check(row && typeof row==='object','无效索引行 '+(i+1))
    entries.push(evidence(root,row))
  }
  return evaluate(run,digest(plan),entries)
}

export function assertFields(value, allowed, label) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) {
    throw new Error(`${label} 应为 JSON 对象`);
  }
  for (const key of Object.keys(value)) {
    if (!allowed.includes(key)) throw new Error(`${label} 包含未知字段 ${key}`);
  }
}

// Never follow a link or a junction while locating member metadata or project rules.
export function entry(base, relative) {
  if (typeof relative !== 'string' || !relative) throw new Error('成员目录无效');
  let file = base;
  let stat;
  for (const part of relative.split(/[\\/]/u)) {
    if (!part || part === '.' || part === '..' || /[:\0]|[ .]$/u.test(part)) {
      throw new Error('成员路径必须位于工作区内');
    }
    file = join(file, part);
    stat = lstatSync(file, { throwIfNoEntry: false });
    if (stat?.isSymbolicLink()) throw new Error('拒绝读取链接或联接目录');
  }
  return { file, stat };
}
