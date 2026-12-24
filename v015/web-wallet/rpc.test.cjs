// No sockets. The wallet transport sees only an in-memory node.
'use strict';
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path');
const {test}=require('node:test'),assert=require('node:assert/strict');
function fixture(fail=false){
  const calls=[];
  const genesis='a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195';
  const tip='a'.repeat(64);
  async function fetch(url,opt){
    calls.push({url,credentials:opt.credentials,redirect:opt.redirect});
    if(fail)throw Error('network');
    const args=JSON.parse(opt.body);
    const reply=({id,method,params})=>({id,result:method==='getblockchaininfo'
      ?{chain:'main',blocks:12000,bestblockhash:tip}
      :method==='getblockhash'&&params[0]===0?genesis:tip});
    return Response.json(Array.isArray(args)?args.map(reply):reply(args));
  }
  const context={fetch,AbortController,TextDecoder,URL,setTimeout,clearTimeout};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname,'rpc.js'),'utf8'),context);
  return {calls,create:context.ZecRPC.create};
}
test('wallet transport keeps the selected endpoint and omits credentials',async()=>{
  for(const url of [undefined,'https://example.invalid/','http://127.0.0.1:8732/','https://rpc.zecnero.org/']){
    const {calls,create}=fixture();
    const rpc=create(url);
    assert.equal(calls.length,0);
    await rpc.probe();
    assert.equal((await rpc.blocks(1,12)).length,12);
    assert.equal(calls.length,4);
    for(const c of calls)assert.deepEqual(c,{url:url||'https://rpc.zecnero.org/',credentials:'omit',redirect:'error'});
  }
});
test('failed local probe cannot contact a public fallback',async()=>{
  const {calls,create}=fixture(true);
  await assert.rejects(create('http://127.0.0.1:8732/').probe(),/NETWORK/);
  assert.deepEqual(calls.map(c=>c.url),Array(2).fill('http://127.0.0.1:8732/'));
  for(const invalid of ['http://example.invalid/','https://user:pass@example.invalid/','https://example.invalid/?token=abc']){
    assert.throws(()=>create(invalid),/NETWORK/);
  }
  assert.equal(calls.length,2);
});
