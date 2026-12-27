// Standalone black-box soak test. Node >= 20; the product itself does not need Node.
const {spawn,execFileSync}=require('node:child_process');
const fs=require('node:fs');
const path=require('node:path');
const {createInterface}=require('node:readline');
const assert=require('node:assert/strict');
const {once}=require('node:events');
const binary=path.resolve(process.argv[2]);
const compact=(process.argv[4]||"compact")==="compact";
const fixed=Number(process.argv[5]||0);
assert(Number.isSafeInteger(fixed)&&fixed>=0&&fixed<=50000);
const count=Number(process.argv[3]||20000);
assert(Number.isSafeInteger(count)&&count>=100&&count<=1000000);
const root=fs.mkdtempSync(path.resolve("target","soak-"));
const cli=(...args)=>JSON.parse(execFileSync(binary,["--home",root,...args],{encoding:"utf8"}));
const review=cli("demo");
if(fixed){
  // A disposable synthetic fixture. Real clients must not self-approve preferences.
  for(let i=0;i<12;i++){
    const p=cli("call","taste_learn",JSON.stringify({project:"open-studio",artifact_type:"poster",
      aspect:"area-"+i,rule:"Keep the headline compact "+i,reason:"Examples from synthetic fixture "+i}));
    cli("--owner","call","taste_confirm",JSON.stringify({preference_id:p.preference_id}));
  }
}
const child=spawn(binary,["--home",root,"mcp",...(compact?[]:["--full-tools"])],{stdio:["pipe","pipe","inherit"],windowsHide:true});
const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]();
let id=0;
async function rpc(method,params){
  child.stdin.write(JSON.stringify({jsonrpc:"2.0",method,id:++id,params})+"\n");
  const line=await lines.next();
  assert(!line.done,"early EOF");
  const msg=JSON.parse(line.value);
  assert.equal(msg.id,id);
  assert(!msg.error,JSON.stringify(msg.error));
  if(msg.result.isError)throw Error(msg.result.content[0].text);
  return msg.result;
}
let largestText=0;
async function tool(name,args){
  if(compact){
    if(name==="review_get"){
      name="taste_open";args={id:args.review_id,...(args.preview?{part:"preview"}:{})};
    }else if(name==="session_manage"&&args.action==="get"){
      name="taste_open";args={id:args.session_id};
    }else if(name!=="taste_recall"){
      args={op:name,args};name="taste_action";
    }
  }
  const result=await rpc("tools/call",{name,arguments:args});
  const text=result.content[0].text;
  largestText=Math.max(largestText,Buffer.byteLength(text));
  if(compact){
    assert(largestText<=2048,"text over budget");
    assert.equal(result.structuredContent,undefined);
    JSON.parse(text);
    assert.equal(result.content.length,args.part==="preview"?2:1);
  }
  return result;
}
function sample(){
  const p=child.pid;
  if(process.platform==="win32"){
    const s=execFileSync("powershell.exe",["-NoProfile","-NonInteractive","-Command",
      "Get-Process -Id "+p+" | Select-Object PrivateMemorySize64,WorkingSet64,HandleCount,PeakWorkingSet64 | ConvertTo-Json -Compress"],{windowsHide:true,encoding:"utf8"});
    const m=JSON.parse(s);
    return {privateBytes:m.PrivateMemorySize64,rss:m.WorkingSet64,peak:m.PeakWorkingSet64,handles:m.HandleCount};
  }
  if(process.platform==="linux"){
    const s=fs.readFileSync("/proc/"+p+"/status","utf8");
    return {rss:Number(/VmRSS:\s+(\d+)/.exec(s)[1])*1024,peak:Number(/VmHWM:\s+(\d+)/.exec(s)[1])*1024,
       handles:fs.readdirSync("/proc/"+p+"/fd").length};
  }
  return {rss:Number(execFileSync("ps",["-p",String(p),"-o","rss="],{encoding:"utf8"}))*1024};
}
const brief={project:"open-studio",artifact_type:"poster"};
const kinds={};
async function task(i){
  if(i%500===0){
    const result=await tool("review_get",{review_id:review.review_id,preview:true});
    assert.equal(result.content[1].type,"image");
    return "sheet";
  }
  if(!fixed&&i%20===0){
    await tool("reference_manage",{...brief,action:"add",artifact:{text:"example "+i},title:"询价草稿 "+i,tags:["保存","报价"]});return "add";
  }
  if(i%4===1){
    await tool("taste_recall",{...brief,task:"询价",byte_budget:1800});return "recall";
  }
  if(i%4===2){
    await tool("review_get",{review_id:review.review_id});return "review";
  }
  if(i%4===3){
    await tool("session_manage",{action:"list",project:brief.project});return "list";
  }
  await tool("session_manage",{action:"get",session_id:review.session_id});return "get";
}
async function main(){
  const samples=[];
  try{
    await rpc("initialize",{protocolVersion:"2025-11-25",capabilities:{},clientInfo:{name:"soak",version:"1"}});
    child.stdin.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n');
    for(let i=0;i<fixed;i++){
      await tool("reference_manage",{...brief,action:"add",artifact:{text:"example "+i},title:"询价草稿 "+i,tags:["保存","报价"]});
    }
    for(let i=-500;i<0;i++)await task(i);
    samples.push({after:0,...sample()});
    const start=performance.now();
    for(let i=1;i<=count;i++){
      const t=performance.now();
      const type=await task(i);
      (kinds[type]??=[]).push(performance.now()-t);
      if(i%Math.ceil(count/10)===0||i===count){
        const row={after:i,...sample()};samples.push(row);console.log(JSON.stringify(row));
      }
    }
    const times={};
    for(const [name,arr] of Object.entries(kinds)){
      arr.sort((a,b)=>a-b);
      times[name]={count:arr.length,p50Ms:+arr[Math.floor(arr.length*.5)].toFixed(3),p95Ms:+arr[Math.floor(arr.length*.95)].toFixed(3)};
    }
    const report={root,compact,fixed,largestText,seconds:+((performance.now()-start)/1000).toFixed(3),warmup:500,count,times,samples};
    child.stdin.end();const [code]=await once(child,"exit");assert.equal(code,0);
    report.health=cli("doctor","--deep");assert.equal(report.health.integrity,"ok");
    fs.writeFileSync(path.join(root,"report.json"),JSON.stringify(report,null,2));
    console.log(JSON.stringify({...report,samples:undefined}));
  }finally{if(child.exitCode===null)child.kill()}
}
main().catch(e=>{console.error(e);process.exitCode=1});
