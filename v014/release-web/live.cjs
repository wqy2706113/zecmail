// Optional, tightly bounded read-only CORS smoke test. No wallet operations.
'use strict';
const {chromium}=require('playwright');
const {pathToFileURL}=require('node:url'),path=require('node:path');
if(process.env.ZECMAIL_LIVE_READ_ONLY!=='1'||!process.argv[2])throw Error('Opt in and supply the generated Viewer or Web HTML path.');
const file=pathToFileURL(path.resolve(process.argv[2])).href;
const endpoint='https://rpc.zecnero.org/';
const embedded=process.argv[3]==='web';
(async()=>{
  const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,args:['--disable-background-networking','--no-first-run']});
  let blocks=0,queries=0;
  try{
    const context=await browser.newContext({serviceWorkers:'block',acceptDownloads:false});
    const page=await context.newPage();
    page.on('response',r=>{if(r.url()===endpoint)console.log('RPC',r.status());});
    page.on('pageerror',()=>console.error('page error'));
    page.on('console',e=>{if(e.type()==='error')console.error(e.text().slice(0,220));});
    await context.route('**/*',async route=>{
      const req=route.request();
      if(req.method()==='GET'&&req.url()===file)return route.continue();
      if(req.url()!==endpoint)return route.abort();
      if(req.method()==='OPTIONS')return route.continue();
      if(req.method()!=='POST'||++queries>8)return route.abort();
      const parsed=JSON.parse(req.postData()),rows=Array.isArray(parsed)?parsed:[parsed];
      if(rows.length>12||!rows.every(r=>{
        const p=r.params;
        if(!Array.isArray(p)||!Number.isSafeInteger(r.id)||r.jsonrpc!=='2.0')return false;
        if(r.method==='getblockchaininfo')return p.length===0;
        if(r.method==='getblockhash')return p.length===1&&Number.isSafeInteger(p[0])&&p[0]>=0;
        if(r.method==='getblock')return p.length===2&&/^[0-9]{1,10}$/.test(p[0])&&p[1]===0;
        return false;
      }))return route.abort();
      const n=rows.filter(r=>r.method==='getblock').length;
      if(blocks+n>24)return route.abort();
      blocks+=n;console.log(rows[0].method,rows.length);
      return route.continue();
    });
    await page.goto(file);
    if(embedded)await page.click('#go-community');
    const host=embedded?page.frameLocator('iframe'):page;
    await host.locator('#history-public').waitFor({timeout:5000});
    if(queries!==0)throw Error('Unexpected pre-consent request');
    await host.locator('#history-public').click();
    await host.locator('#history-bar[value]:not([value="0"]),#history[data-phase="error"]').first().waitFor({state:'attached',timeout:60000});
    const progress=await host.locator('#history-progress').innerText();
    const phase=await host.locator('#history').getAttribute('data-phase');
    console.log(phase,progress,'raw blocks requested',blocks);
    if(await host.locator('#history-pause').count())await host.locator('#history-pause').click();
    if(!blocks||phase==='error'||!progress.includes('#'))throw Error('Public history sync failed');
  }finally{await browser.close();}
})().catch(e=>{console.error(e.message.slice(0,220));process.exitCode=1;});
