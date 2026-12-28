// Optional interop suite. No packages are downloaded by the product.
// NODE_PATH should contain @modelcontextprotocol/sdk (1.x) and ajv (8.x).
const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { mkdtempSync, readFileSync, copyFileSync } = require("node:fs");
const path = require("node:path");
const { Client } = require("@modelcontextprotocol/sdk/client/index.js");
const { StdioClientTransport } = require("@modelcontextprotocol/sdk/client/stdio.js");
const { ElicitRequestSchema } = require("@modelcontextprotocol/sdk/types.js");
const Ajv = require("ajv");
const bin = path.resolve(process.argv[2]);
const root = mkdtempSync(path.resolve("target", "sdk profile-"));
const run = (...args) => JSON.parse(execFileSync(bin, ["--home", root, ...args], {encoding:"utf8"}));
const plugin = run("package");
const config = JSON.parse(readFileSync(path.join(plugin.marketplace,"plugins/tastequay/.mcp.json"))).mcpServers.tastequay;
let promptCount=0, yes=false;
const compact=(process.argv[3]||"compact")==="compact";
if(!compact)config.args.push("--full-tools");
let maxTextBytes=0;
const used=new Set();
async function connect(approval=true){
  const client=new Client({name:"tq-check",version:"1.0.0"}, {capabilities:approval?{elicitation:{form:{}}}:{}});
  if(approval)client.setRequestHandler(ElicitRequestSchema,async req=>{
    assert.match(req.params.message,/header/);
    promptCount++;
    return yes?{action:"accept",content:{approve:true}}:{action:"decline"};
  });
  await client.connect(new StdioClientTransport(config));
  const {tools}=await client.listTools();
  const validator=new Ajv({strict:false});
  const schemas=new Map(tools.map(t=>[t.name,validator.compile(t.inputSchema)]));
  assert(!schemas.has("session_delete"));
  return {client,schemas,call:async(name,args,ok=true)=>{
    if(compact&&!schemas.has(name)){
      args={op:name,args};
      name="taste_action";
    }
    const valid=schemas.get(name);
    assert(valid,name);
    assert(valid(args),JSON.stringify(valid.errors));
    used.add(name);
    const out=await client.callTool({name,arguments:args});
    assert.equal(!out.isError,ok,JSON.stringify(out.content[0]).slice(0,400));
    const text=out.content[0].text;
    maxTextBytes=Math.max(maxTextBytes,Buffer.byteLength(text));
    if(compact){
      assert(maxTextBytes<=2048);
      assert.equal(out.structuredContent,undefined);
      if(args.part!=="preview")assert.equal(out.content.length,1);
      return {...JSON.parse(text),image:out.content.find(i=>i.type==="image")};
    }
    if(!ok)return JSON.parse(text);
    assert.deepEqual(JSON.parse(out.content[0].text),out.structuredContent);
    return {...out.structuredContent,image:out.content.find(i=>i.type==="image")};
  }};
}
async function main(){
  const a=await connect(),b=await connect(false);
  const brief={project:"sample",artifact_type:"poster"};
  try{
    assert.equal(a.schemas.size,compact?3:13);
    if(compact){
      const help=await a.call("taste_action",{op:"review_request"});
      assert.match(help.args,/session_id/);
      assert.equal(run("stats").sessions,0);
    }
    assert.equal((await a.call("capture",{project:brief.project})).capture,"off");
    if(!compact)assert.deepEqual((await a.call("feedback_manage",{action:"list",project:brief.project})).items,[]);
    else assert.deepEqual((await a.call("observations",{project:brief.project})).items,[]);
    const info=await a.call("session_manage",{action:"info"});
    assert.equal(info.max_file_bytes,24*1024*1024);
    const session=await a.call("session_manage",{action:"create",...brief,title:"A/B/C",goal:"Show the next step"});
    const send={session_id:session.session_id,round:session.round};
    let revision=session.revision;
    for(let i=0;i<3;i++){
      const file="poster-"+i+".png";
      copyFileSync(path.resolve("examples",file),path.join(plugin.import_root,file));
      const receipt=await a.call("candidate_submit",{...send,title:"hidden-"+i,artifact:{path:file}});
      assert.equal(receipt.revision,revision+1);
      revision=receipt.revision;
    }
    const stale=await b.call("review_request",{...send,revision:session.revision},false);
    assert.equal(stale.error.code,"conflict");
    const r=await a.call("review_request",{...send,revision});
    const review={review_id:r.review_id};
    const board=compact?await b.call("taste_open",{id:r.review_id,part:"preview"}):
      await b.call("review_get",{...review,preview:true});
    if(compact){
      const same=await b.call("taste_open",{id:r.review_id,part:"preview",if_unchanged:board.etag});
      assert.equal(same.unchanged,true);
      assert(!same.image);
      board.cards=(await b.call("taste_open",{id:r.review_id,part:"cards"})).value;
    }
    assert.equal(board.image.mimeType,"image/jpeg");
    assert.equal(board.cards[0].candidate_id,board.labels.A);
    assert(!board.cards[0].title);
    const file=path.join(root,"sheet.jpg");
    run("export",r.review_id,file);
    assert(Buffer.from(board.image.data,"base64").equals(readFileSync(file)));
    const ref=await a.call("reference_manage",{action:"add",...brief,title:"Header layout",artifact:{asset_id:board.cards[0].asset_id}});
    const preview=compact?await b.call("taste_open",{id:ref.reference_id,part:"preview"}):
      await b.call("reference_manage",{action:"preview",asset_id:ref.asset_id});
    assert.equal(preview.image.mimeType,"image/jpeg");
    await b.call("reference_manage",{action:"annotate",reference_id:ref.reference_id,mark:{aspect:"header",note:"large",region:[0,0,1,0.25]}});
    const readRef=await a.call("reference_manage",{action:"get",reference_id:ref.reference_id});
    assert.equal(readRef.annotation_count,1);
    if(compact)assert.equal(readRef.annotations,undefined);
    const notes=compact?(await a.call("taste_open",{id:ref.reference_id,part:"annotations"})).value:readRef.annotations;
    assert.equal(notes[0].mark.note,"large");
    await a.call("review_record",{...review,decision:"revise",user_reply:"Retain A's header and B's layout",base_candidate:board.labels.B,
      preserve:[{candidate_id:board.labels.A,mark:{aspect:"header",note:"readable"}}]});
    assert.equal((await b.call("session_manage",{action:"get",session_id:send.session_id})).round,2);
    const scope={...brief,audience:"editors",channel:"email"};
    const p=await b.call("taste_learn",{...scope,...review,aspect:"header",rule:"one large line",reason:"readable"});
    const key={preference_id:p.preference_id};
    assert.equal((await b.call("taste_confirm",key,false)).error.code,"forbidden");
    assert.equal((await a.call("taste_confirm",key,false)).error.code,"forbidden");
    assert.equal((await b.call("taste_recall",scope)).preferences.length,0);
    yes=true;
    await a.call("taste_confirm",key);
    assert.equal((await b.call("taste_recall",{...scope,channel:"print"})).preferences.length,0);
    const recalled=await b.call("taste_recall",{...scope,task:"header"});
    assert.equal(recalled.preferences[0].rule,"one large line");
    if(compact){
      assert(!recalled.preferences[0].reason);
      const same=await b.call("taste_recall",{...scope,task:"header",if_unchanged:recalled.etag});
      assert.equal(same.unchanged,true);
      const reason=await b.call("taste_open",{id:p.preference_id,part:"reason"});
      assert.equal(reason.value,"readable");
      const last=await b.call("taste_open",{id:send.session_id,part:"previous_result"});
      assert.equal(last.preserve[0].candidate_id,board.labels.A);
    }
    const list=await a.call("taste_list",{project:scope.project,state:"confirmed"});
    assert.equal(list.items.length,1);
    assert.equal(list.items[0].audience,scope.audience);
    assert.equal(list.items[0].channel,scope.channel);
    await a.call("taste_forget",key);
    assert.equal((await b.call("taste_recall",scope)).preferences.length,0);
    assert.equal(promptCount,3);
    assert.deepEqual([...used].sort(),[...a.schemas.keys()].sort());
    assert.equal(run("doctor","--deep").hashes_checked,3);
    console.log(JSON.stringify({compact,maxTextBytes,passed:used.size,clients:2,confirmations:promptCount,sheetBytes:readFileSync(file).length,home:root}));
  }finally{await Promise.all([a.client.close(),b.client.close()]);}
}
main().catch(e=>{console.error(e);process.exitCode=1});
