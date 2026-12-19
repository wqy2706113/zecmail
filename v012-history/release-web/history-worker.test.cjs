// In-memory consensus fixture. No calls leave the process.
'use strict';
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path'),zlib=require('node:zlib');
const {test}=require('node:test'),assert=require('node:assert/strict');
const clean=require('./public.cjs');
const genesis='a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195';
const id=n=>n.toString(16).padStart(64,'0');
function fixture(){
  let head=14,fork=0,invalid=false,batches=0,single=false;
  const seen=[],messages=[];
  const hash=n=>n===0?genesis:id(n+(fork&&n>=fork?10000:0));
  const server=async(url,options)=>{
    assert.equal(url,'https://rpc.zecnero.org/');
    assert.equal(options.credentials,'omit');
    const args=JSON.parse(options.body),many=Array.isArray(args);
    if(many&&single){batches++;return new Response('{}',{status:400});}
    function reply({id,method,params:p}){
      let result;
      if(method==='getblockchaininfo')result={chain:'main',blocks:head,bestblockhash:hash(head)};
      else if(method==='getblockhash')result=hash(p[0]);
      else if(method==='getblock'){
        const n=Number(p[0]);seen.push(n);result=n.toString(16).padStart(8,'0');
      }else throw Error('Unknown method');
      return {id,result};
    }
    return Response.json(many?args.map(reply).reverse():reply(args));
  };
  const decoder=async()=>{};
  decoder.read_block=raw=>{
    const {height}=JSON.parse(raw);
    const events=[];
    if([1,2,13].includes(height))events.push({kind:'post',id:hash(height),author:id(40),text:'item '+height});
    if(height===6)events.push({kind:'delete',id:id(99),author:id(40),target:hash(1)});
    if(height===7)events.push({kind:'delete',id:id(101),author:id(41),target:hash(2)});
    return JSON.stringify({ok:true,result:{height,events,hash:hash(height),previous:invalid?id(4444):hash(height-1)}});
  };
  const self={};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname,'history-worker.js'),'utf8'),{
    self,fetch:server,wasm_bindgen:decoder,Response,Blob,AbortController,atob,TextDecoder,DecompressionStream,
    setTimeout:(f,ms)=>ms>1000?null:setTimeout(f,0),clearTimeout,postMessage:m=>messages.push(m)
  });
  const send=op=>self.onmessage({data:{op,archive:zlib.gzipSync('synthetic').toString('base64')}});
  send('init');
  return {seen,batches:()=>batches,set(o){head=o.head??head;fork=o.fork??fork;invalid=o.invalid??invalid;single=o.single??single;},
    async step(op,phase){
      const at=messages.length;send(op);
      for(let i=0;i<500;i++){
        const out=messages.slice(at).find(x=>x.phase===phase);
        if(out)return out;
        await new Promise(resolve=>setTimeout(resolve,4));
      }
      throw Error('Missing phase '+phase);
    }};
}
test('newest-first full history, author deletes, fork repair, subsequent tip',async()=>{
  const api=fixture();
  const initial=await api.step('start','synced');
  assert.equal(initial.first,1);assert.equal(initial.last,14);
  assert.deepEqual(api.seen,Array.from({length:14},(_,i)=>14-i));
  const visible=clean({network:'mainnet',events:initial.events});
  assert.deepEqual(visible.events.map(e=>e.id),[id(2),id(13)]);
  api.set({fork:11,head:15});
  const repaired=await api.step('retry','synced');
  assert.equal(repaired.last,15);assert.deepEqual(api.seen.slice(14),[11,12,13,14,15]);
  assert.ok(repaired.events.some(e=>e.id===id(10013)));assert.ok(!repaired.events.some(e=>e.id===id(13)));
  api.set({head:10});
  assert.equal((await api.step('retry','error')).why,'behind');
});
test('unsupported JSON batches fall back. Invalid chain links are rejected',async()=>{
  const single=fixture();single.set({single:true});
  assert.equal((await single.step('start','synced')).first,1);assert.equal(single.batches(),1);
  const bad=fixture();bad.set({invalid:true});
  const invalid=await bad.step('start','error');assert.equal(invalid.why,'fork');assert.equal(invalid.first,0);
});
