// In-memory consensus fixture. No calls leave the process.
'use strict';
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path'),zlib=require('node:zlib');
const {test}=require('node:test'),assert=require('node:assert/strict');
const clean=require('./public.cjs');
const genesis='a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195';
const id=n=>n.toString(16).padStart(64,'0');
function fixture(legacy=false){
  let head=14,fork=0,invalid=false,batches=0,single=false,fail=false;
  const seen=[],messages=[],requests=[],delays=[];
  const hash=n=>n===0?genesis:id(n+(fork&&n>=fork?10000:0));
  const server=async(url,options)=>{
    assert.equal(options.credentials,'omit');
    assert.equal(options.redirect,'error');
    const args=JSON.parse(options.body),many=Array.isArray(args);
    requests.push({url,count:many?args.length:1});
    if(fail)throw Error('Failed to fetch');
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
    if(height===13){
      const cid='bafkrei'+'a'.repeat(52);
      events[0].media=[{cid,thumb:cid,width:4,height:2}];
    }
    if(height===6)events.push({kind:'delete',id:id(99),author:id(40),target:hash(1)});
    if(height===7)events.push({kind:'delete',id:id(101),author:id(41),target:hash(2)});
    return JSON.stringify({ok:true,result:{height,events,hash:hash(height),previous:invalid?id(4444):hash(height-1)}});
  };
  const self={},oldRows=Array.from({length:14},(_,idx)=>({
    height:idx+1,hash:hash(idx+1),previous:hash(idx),
    events:idx===12?[{kind:'post',id:hash(13),author:id(40),text:'item 13',attachments:1}]:[]
  }));
  const indexedDB=legacy?{open(){
    const request={result:{transaction(){
      const tx={objectStore:()=>({getAll:()=>({result:[...oldRows]}),put:row=>{oldRows[row.height-1]=row;}})};
      queueMicrotask(()=>tx.oncomplete());return tx;
    }}};
    queueMicrotask(()=>request.onsuccess());return request;
  }}:undefined;
  vm.runInNewContext(fs.readFileSync(path.join(__dirname,'history-worker.js'),'utf8'),{
    self,indexedDB,fetch:server,wasm_bindgen:decoder,Response,Blob,AbortController,atob,TextDecoder,DecompressionStream,
    setTimeout:(f,ms)=>{delays.push(ms);return ms>1000?null:setTimeout(f,0);},clearTimeout,postMessage:m=>messages.push(m)
  });
  const send=op=>self.onmessage({data:{op,archive:zlib.gzipSync('synthetic').toString('base64')}});
  send('init');
  return {seen,requests,delays,batches:()=>batches,set(o){head=o.head??head;fork=o.fork??fork;invalid=o.invalid??invalid;single=o.single??single;fail=o.fail??fail;},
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
test('legacy browser cache re-reads only missing image heights and checks both hashes',async()=>{
  const api=fixture(true);
  await api.step('init','offline');
  assert.equal(api.requests.length,0);
  const initial=await api.step('start-public','synced');
  assert.deepEqual(api.seen,[13]);
  const image=clean({network:'mainnet',events:initial.events}).events[0].media[0];
  assert.equal(image.width,4);assert.equal(image.height,2);
  assert.equal(image.cid,'bafkrei'+'a'.repeat(52));
  await api.step('retry','synced');
  assert.deepEqual(api.seen,[13]);
  const bad=fixture(true);
  bad.set({invalid:true});
  assert.equal((await bad.step('start-public','error')).why,'fork');
});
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
test('own node only unless explicitly selected, no fallback on network error',async()=>{
  const api=fixture();
  assert.equal(api.requests.length,0);
  api.set({fail:true});
  await api.step('start','error');
  await api.step('retry','error');
  assert.deepEqual(api.requests.map(r=>r.url),Array(2).fill('http://127.0.0.1:8732/'));
  await api.step('pause','offline');
  api.set({fail:false});
  await api.step('start-public','synced');
  assert.ok(api.requests.slice(2).every(r=>r.url==='https://rpc.zecnero.org/'));
  await api.step('pause','offline');
  await api.step('start','synced');
  assert.ok(api.requests.slice(-3).every(r=>r.url==='http://127.0.0.1:8732/'));
});
test('public request budget for 25 blocks, idle, then one new block',async()=>{
  const api=fixture();
  api.set({head:25});
  await api.step('start-public','synced');
  assert.deepEqual(api.requests.map(r=>r.count),[1,1,1,12,12,1]);
  assert.equal(api.delays.filter(n=>n===500).length,2);
  assert.equal(api.delays.at(-1),60000);
  await api.step('retry','synced');
  assert.equal(api.requests.length,6+3);
  api.set({head:26});
  await api.step('retry','synced');
  assert.equal(api.requests.length,6+3+5);
  assert.equal(api.seen.length,26);
  assert.ok(api.requests.every(r=>r.url==='https://rpc.zecnero.org/'));
});
