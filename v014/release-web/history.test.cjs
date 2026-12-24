// Chromium test using actual binary public blocks. All RPC calls are fulfilled
// locally. No wallet, account, node connection, posting or remote resources.
'use strict';
const assert=require('node:assert/strict'),path=require('node:path'),fs=require('node:fs');
const {pathToFileURL}=require('node:url'),{createHash}=require('node:crypto'),{chromium}=require('playwright');
const [blocks,viewer,wallet]=process.argv.slice(2);
const genesis='a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195';
const sha=x=>createHash('sha256').update(x).digest();
const read=n=>fs.readFileSync(path.resolve(blocks,String(n)));
const hash=n=>n===0?genesis:sha(sha(read(n).subarray(0,141))).reverse().toString('hex');
async function run(browser,file,web,tip,expected){
  const url=pathToFileURL(path.resolve(file)).href;
  const endpoint=web?'https://rpc.zecnero.org/':'http://127.0.0.1:8732/';
  const choice=web?'#history-public':'#history-start';
  const ctx=await browser.newContext({offline:true,serviceWorkers:'block'});
  const page=await ctx.newPage();page.setDefaultTimeout(12000);
  let from=tip-11,head=tip,calls=0,blocked=0,batches=0;
  const requested=[],errors=[];
  page.on('pageerror',e=>{errors.push(e.message);console.error(e.message);});
  page.on('console',e=>{if(e.type()==='error'&&!e.text().includes('429'))console.error(e.text().slice(0,180));});
  await ctx.route('**/*',async route=>{
    const req=route.request();
    if(req.method()==='GET'&&req.url()===url)return route.continue();
    if(req.url()!==endpoint||!['OPTIONS','POST'].includes(req.method())){
      blocked++;return route.abort();
    }
    const headers={'access-control-allow-origin':'*','access-control-allow-methods':'POST, OPTIONS','access-control-allow-headers':'Content-Type'};
    if(req.method()==='OPTIONS')return route.fulfill({status:204,headers});
    calls++;
    const parsed=JSON.parse(req.postData()),many=Array.isArray(parsed),requests=many?parsed:[parsed];
    assert.ok(requests.length<=12);
    if(requests.some(r=>r.method==='getblock'&&Number(r.params[0])<from))
      return route.fulfill({status:429,headers,body:'{}'});
    const results=requests.map(({id,method,params})=>{
      const n=Number(params[0]);
      let result;
      if(method==='getblockchaininfo')result={chain:'main',blocks:head,bestblockhash:hash(head)};
      else if(method==='getblockhash')result=hash(n);
      else if(method==='getblock'){assert.equal(params[1],0);requested.push(n);result=read(n).toString('hex');}
      else throw Error('Unexpected RPC method');
      return {jsonrpc:'2.0',id,result};
    });
    if(many)batches++;
    return route.fulfill({status:200,headers,json:many?results.reverse():results[0]});
  });
  const show=async()=>{
    await page.goto(url);
    if(web)await page.click('#go-community');
    const host=web?page.frameLocator('iframe'):page;
    await host.locator('#history-start').waitFor();
    return host;
  };
  let host=await show();
  assert.equal(calls,0);
  await host.locator(choice).click();
  await host.locator('#history[data-phase=error]').waitFor();
  const progress=await host.locator('#history-progress').innerText();
  console.log(web?'Web':'Viewer',progress,'posts',await host.locator('.post-link').count(),'requests',calls);
  assert.ok(progress.includes('#'+from)&&progress.includes('#'+head));
  assert.equal(await host.locator('.post-link').count(),expected);
  assert.equal(batches,1);
  assert.deepEqual(requested,Array.from({length:12},(_,i)=>head-i));
  for(const width of [320,390,1180]){
    await page.setViewportSize({width,height:820});
    assert.ok(await host.locator('main').evaluate(e=>e.scrollWidth<=e.clientWidth+1));
  }
  await host.locator('#history-pause').click();
  await host.locator('#history-start').waitFor();
  const before=calls;
  host=await show();
  assert.equal(await host.locator('.post-link').count(),expected);
  assert.equal(calls,before);
  head++;
  await host.locator(choice).click();
  await host.locator('#history[data-phase=error]').waitFor();
  assert.deepEqual(requested.slice(12),[head]);
  assert.equal(blocked,0);assert.deepEqual(errors,[]);
  console.log('PASS offline public blocks, consent, paused cache and new-tip extension',web?'Web':'Viewer');
  await ctx.close();
}
(async()=>{
  const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,
    args:['--disable-background-networking','--no-first-run']});
  try{
    await run(browser,viewer,false,6911,3);
    await run(browser,wallet,true,7004,1);
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
