// Offline integration with the production worker, WASM and only local public
// block files. The new, unfunded wallet is discarded at process exit.
'use strict';
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm'),zlib=require('node:zlib');
const {createHash,webcrypto}=require('node:crypto'),assert=require('node:assert/strict');
const blocks=process.argv[2];
if(!blocks)throw Error('Provide mainnet block fixtures 8356 through 8575');
const read=n=>fs.readFileSync(path.join(blocks,String(n)));
const sha=x=>createHash('sha256').update(x).digest();
const hash=n=>n===0?'a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195':
  sha(sha(read(n).subarray(0,141))).reverse().toString('hex');
const pkg=process.env.ZECMAIL_TEST_PKG||path.join(__dirname,'../wasm-core/pkg');
const endpoint='https://example.invalid/';
globalThis.crypto??=webcrypto;globalThis.self=globalThis;
let mode='corrupt',height=8575,reads=0,batches=0,serial=0,answer;
globalThis.fetch=async(url,opt)=>{
  assert.equal(url,endpoint);assert.equal(opt.credentials,'omit');
  const query=JSON.parse(opt.body);
  function reply({id,method,params}){
    const n=Number(params[0]);
    switch(method){
      case 'getblockchaininfo':return {id,result:{chain:'main',blocks:height,bestblockhash:hash(height)}};
      case 'getblockhash':return {id,result:hash(n)};
      case 'z_gettreestate':return {id,result:{height:n,hash:hash(n)}};
      case 'getblock':{
        assert.deepEqual(params,[String(n),0]);
        const raw=read(n);reads++;
        if(mode==='corrupt'&&n===8356)raw[36]^=1;
        return {id,result:raw.toString('hex')};
      }
      default:throw Error('Unexpected worker RPC');
    }
  }
  if(!Array.isArray(query))return new Response(JSON.stringify(reply(query)));
  assert.ok(query.length>1&&query.length<=12);
  batches++;
  const rows=query.map(reply).reverse();
  if(mode==='missing')rows.pop();
  return new Response(JSON.stringify(rows));
};
globalThis.postMessage=m=>{
  if(m.kind==='store'){
    assert.ok(m.record.ciphertext);
    return self.onmessage({data:{op:'ack',token:m.token,saved:true}});
  }
  if(m.kind==='progress'){
    if(mode==='stop')self.onmessage({data:{op:'stop'}});
    return;
  }
  assert.equal(m.serial,serial);answer=m;
};
async function call(op,payload={}){
  answer=null;
  await self.onmessage({data:{op,serial:++serial,endpoint,...payload}});
  assert.ok(answer);
  if(answer.kind!=='result')throw Error(answer.error);
  return answer.result;
}
async function test(){
  for(const file of [path.join(pkg,'zecmail.js'),...['rpc.js','vault.js','worker.js'].map(s=>path.join(__dirname,s))]){
    vm.runInThisContext(fs.readFileSync(file,'utf8'));
  }
  const archive=zlib.gzipSync(fs.readFileSync(path.join(pkg,'zecmail_bg.wasm'))).toString('base64');
  await call('initWorker',{archive});
  const created=await call('create',{birthday:8576,password:crypto.getRandomValues(new Uint8Array(32))});
  const {view}=await call('finish',{approved:true,word:created.words[created.index]});
  const trySend=()=>call('preview',{kind:'send',to:view.address,amount:'0.01000000',memo:''});
  await assert.rejects(call('sync'),/ZSYNC/);
  await assert.rejects(trySend(),/ZSYNC/);
  mode='missing';
  await assert.rejects(call('sync'),/NETWORK/);
  assert.equal((await call('view')).protection.ready,false);
  mode='stop';
  assert.equal((await call('sync')).stopped,true);
  await assert.rejects(trySend(),/ZSYNC/);
  reads=batches=0;mode='valid';
  const result=await call('sync');
  assert.equal(result.view.protection.ready,true);
  assert.equal(result.view.protection.height,8575);
  assert.equal(result.view.protection.reserved,'0.00000000');
  assert.equal(reads,220);assert.equal(batches,19);
  await assert.rejects(trySend(),/funds/i);
  await call('sync');assert.equal(reads,220);
  height=8574;
  await assert.rejects(trySend(),/ZSYNC/);
  await assert.rejects(call('sync'),/BIRTHDAY|HASH/);
  assert.equal((await call('view')).protection.ready,false);
  console.log('PASS real WASM worker replay, failed links, missing rows, pause, resume, stale tip');
}
test().catch(e=>{console.error(e.message);process.exitCode=1;});
