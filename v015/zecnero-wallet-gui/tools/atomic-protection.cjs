// Offline wallet DOM regression. Only the mock below can answer an IPC call.
// No wallet file, signing endpoint or real credentials are used here.
'use strict';
const {chromium}=require('playwright');
const {resolve}=require('node:path');
const {pathToFileURL}=require('node:url');
const assert=require('node:assert/strict');

(async()=>{
  const browser=await chromium.launch({headless:true,channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const page=await browser.newPage({offline:true,viewport:{width:1366,height:850}});
    page.setDefaultTimeout(7000);
    const errors=[];
    page.on('pageerror',err=>errors.push(err.message));
    page.on('request',r=>{if(/^https?:/.test(r.url())) errors.push('unexpected network request')});
    await page.addInitScript(()=>{
      localStorage.setItem('zecmail.ui.locale.v1',new URLSearchParams(location.search).get('lang'));
      const zero='0.00000000 ZMR';
      window.overview={network:'Mainnet',total:'0.62500000 ZMR',atomicProtected:'0.50000000 ZMR',
        transparent:'0.02500000 ZMR',spendable:'0.02500000 ZMR',orchard:'0.10000000 ZMR',
        shieldedTotal:'0.10000000 ZMR',shieldedOnly:true,saplingAllowed:false,shielded:zero,
        activity:[],sub:[],sync:{ok:true,label:'Synced',detail:''}};
      window.attempts=[];
      window.__TAURI__={core:{invoke:async(cmd,{req,id}={})=>{
        if(cmd==='wallet_overview') return structuredClone(overview);
        if(cmd==='community'&&req.op==='z_pulse')return {seconds:0,today:0,online:false};
        attempts.push({cmd,req,id});
        if(cmd==='send_preview') {
          if(!window.allowPreview) throw Error('Not enough spendable funds: this needs 0.10020000 ZMR including the fee, 0.10000000 ZMR is spendable.');
          return {id:'mock',to:req.to,inputs:'0',notes:'1',amount:'0.01000000 ZMR',fee:'0.00020000 ZMR',
            change:'0.08980000 ZMR',total:'0.01020000 ZMR'};
        }
        if(cmd==='send_cancel')return;
        throw Error('unexpected operation '+cmd);
      }}};
    });
    const wallet=pathToFileURL(resolve(__dirname,'../ui/wallet.html')).href+'?view=assets&lang=';
    const waitText=(id,value)=>page.waitForFunction(([id,value])=>document.getElementById(id)?.textContent===value,[id,value]);
    const value=id=>page.locator('#'+id).textContent();
    const setBalance=async(protectedValue,available)=>{
      await page.evaluate(([protectedValue,available])=>{
        Object.assign(overview,{atomicProtected:protectedValue,orchard:available,shieldedTotal:available});
      },[protectedValue,available]);
    };
    for(const [lang,protection,insufficient,funding,stale] of [
      ['zh-CN',/保护金额可能高于售价/,/可用余额不足/,/花费的票据无法恢复/,/重新预览/],
      ['en',/value can exceed the price/,/Not enough spendable funds/,/cannot be restored/,/review again/],
      ['ko',/보호 금액이 판매가보다 클/,/잔액이 부족합니다/,/복구할 수 없습니다/,/다시 검토/]
    ]) {
      await page.goto(wallet+lang);
      await waitText('atomic-protected','0.50000000 ZMR');
      assert.equal(await value('total'),'0.62500000 ZMR');
      if(lang==='en') assert.equal(await page.locator('.cards-main > span').first().textContent(),'Total balance');
      assert.equal(await value('spendable'),'0.10000000 ZMR');
      assert.equal(await value('shielded-value'),'0.10000000 ZMR');
      assert.equal(await value('orchard-value'),'0.10000000 ZMR');
      assert.equal(await value('transparent-value'),'0.02500000 ZMR');
      assert.match(await value('atomic-protection-note'),protection);
      const messages=await page.evaluate(()=>[
        ZecI18n.display('Atomic funding note unavailable'),
        ZecI18n.display('Preview is stale: a shielded note was spent or is no longer spendable; preview again'),
        ZecI18n.display('unrelated wallet error')
      ]);
      assert.match(messages[0],funding);
      assert.match(messages[1],stale);
      assert.equal(messages[2],'unrelated wallet error');
      for(const width of [390,1040,1366]) {
        await page.setViewportSize({width,height:850});
        assert.ok(await page.locator('.cards-main').evaluate(e=>e.scrollWidth<=e.clientWidth+1),lang+' '+width);
      }
      await page.locator('.cards-main button').first().click();
      assert.equal(await page.locator('#src-shielded').getAttribute('aria-pressed'),'true');
      assert.match(await value('send-available'),/0\.10000000 ZMR/);
      assert.equal(await page.locator('#send-protection-note').count(),1);
      assert.equal(await page.locator('#send-max').isDisabled(),true);
      assert.equal(await page.locator('#send-review').isDisabled(),false);
      await page.fill('#to','nu1mock');
      await page.fill('#amt','0.1');
      await page.click('#send-review');
      await page.waitForFunction(()=>document.querySelector('.pane').textContent.includes('0.10020000 ZMR'));
      assert.match(await page.locator('.pane').textContent(),insufficient);
      assert.equal(await page.locator('#amt').inputValue(),'0.1');
      assert.equal(await page.locator('#send-review').isDisabled(),false);
      assert.equal(await page.evaluate(()=>attempts[0].req.fromShielded),true);
      await page.evaluate(()=>{window.allowPreview=true});
      await page.fill('#amt','0.01');
      await page.click('#send-review');
      await page.waitForFunction(()=>document.querySelector('.pane').textContent.includes('0.01020000 ZMR'));
      if(lang==='en') assert.match(await page.locator('.pane').textContent(),/Total leaving wallet/);
      assert.deepEqual(await page.evaluate(()=>attempts.map(x=>x.cmd)),['send_preview','send_preview']);
      await page.locator('.pane button').last().click();
      assert.deepEqual(await page.evaluate(()=>attempts.map(x=>x.cmd)),['send_preview','send_preview','send_cancel']);
      await setBalance('0.60000000 ZMR','0.00000000 ZMR');
      await page.waitForSelector('#send-review:disabled');
      assert.equal(await page.locator('#send-max').isDisabled(),true);
      await page.click('#src-transparent');
      assert.match(await value('send-available'),/0\.02500000 ZMR/);
      assert.equal(await page.locator('#send-review').isDisabled(),false);
      assert.equal(await page.locator('#send-max').isDisabled(),false);
      assert.equal(await page.locator('#send-protection-note').count(),0);
      await page.click('#src-shielded');
      await setBalance('0.00000000 ZMR','0.60000000 ZMR');
      await page.waitForSelector('#send-review:enabled');
      assert.equal(await page.locator('#send-protection-note').count(),0);
      await page.locator('.side-nav button').first().click();
      await waitText('atomic-protected','0.00000000 ZMR');
      assert.equal(await page.locator('#atomic-protection-note').count(),0);
      assert.equal(await value('spendable'),'0.60000000 ZMR');
      assert.equal(await value('total'),'0.62500000 ZMR');
      assert.equal(await page.evaluate(()=>attempts.length),3);
      if(lang==='zh-CN') {
        await setBalance('—','—');
        await waitText('atomic-protected','—');
        assert.equal(await page.locator('#atomic-protection-note').count(),0);
      }
      console.log('V2 wallet overview, remaining balance, zero-funds controls and expiry OK',lang);
    }
    await page.goto(wallet+'en');
    await page.evaluate(()=>Object.assign(overview,{watchOnly:true,incomingOnly:true}));
    await page.waitForFunction(()=>document.querySelector('.cards-main > span')?.textContent==='Observed deposits');
    assert.equal(await page.locator('#spendable').count(),0);
    assert.deepEqual(errors,[]);
  } finally {await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
