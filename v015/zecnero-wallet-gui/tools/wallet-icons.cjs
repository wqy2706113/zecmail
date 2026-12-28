// Offline navigation check using only a synthetic wallet snapshot.
'use strict';
const {chromium} = require('playwright');
const assert = require('node:assert/strict');
const {mkdirSync} = require('node:fs');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const url = pathToFileURL(resolve(__dirname,'../ui/wallet.html')).href+'?view=assets';
const shots = process.argv[2];
if (shots) mkdirSync(shots,{recursive:true});

function mock(locale) {
  localStorage.setItem('zecmail.ui.locale.v1',locale);
  const zero='0.00000000 ZMR';
  window.__TAURI__={core:{invoke:async (cmd,{req}={})=>{
    if (cmd==='mining' && req.op==='heartbeat') return false;
    if (cmd==='community' && req.op==='z_pulse') return {seconds:0,unread_available:true};
    if (cmd==='community' && req.op==='unread') return {count:99};
    if (cmd==='wallet_overview') return {
      network:'Mainnet',total:zero,atomicProtected:zero,transparent:zero,spendable:zero,
      orchard:zero,shieldedTotal:zero,shieldedOnly:true,saplingAllowed:false,
      shielded:zero,sub:[],activity:[],sync:{ok:true,label:'Synced',detail:''}
    };
    console.error('Unexpected IPC '+cmd);
    throw Error(cmd);
  }}};
}

async function inspect(buttons) {
  await document.fonts.ready;
  return Promise.all(buttons.map(async button=>{
    const key=button.dataset.navKey, label=button.dataset.zmNav||button.textContent;
    const icon=getComputedStyle(button,'::before'), box=button.getBoundingClientRect();
    const match=/^url\("([^"]+)"\)$/.exec(icon.backgroundImage);
    const src=match && new URL(match[1],location.href);
    if (!src || src.protocol!=='file:' || !src.pathname.endsWith('.svg') ||
        ['none','normal'].includes(icon.content) || parseFloat(icon.width)<12 ||
        parseFloat(icon.height)<12 || icon.display==='none' || icon.visibility!=='visible' ||
        Number(icon.opacity)===0) throw Error('Missing icon on '+label);
    const image=new Image();
    image.src=src.href;
    await image.decode();
    if (!label.trim() || !button.innerText.trim() || !box.width || !box.height ||
        box.left<0 || box.right>innerWidth+1 || box.top<0 || box.bottom>innerHeight+1 ||
        button.scrollWidth>button.clientWidth+1 || button.scrollHeight>button.clientHeight+1)
      throw Error('Clipped control '+label+' at '+innerWidth+' px');
    return {key,action:button.dataset.walletAction,src:src.pathname};
  }));
}

(async()=>{
  const browser=await chromium.launch({headless:true,channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  const errors=[];
  try {
    const languages={en:'en-US','zh-CN':'zh-CN',ko:'ko-KR',fr:'fr-FR',ja:'ja-JP',it:'it-IT',de:'de-DE'};
    for (const locale of Object.keys(languages)) for (const mobile of [false,true]) {
      const page=await browser.newPage({offline:true, isMobile:mobile, hasTouch:mobile,
        viewport:mobile?{width:390,height:844}:{width:1440,height:960},
        ...(mobile?{userAgent:'Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36 Chrome/130.0 Mobile Safari/537.36'}:{})});
      page.setDefaultTimeout(6000);
      page.on('pageerror',e=>errors.push(e.message));
      page.on('console',m=>{if(m.text().startsWith('Unexpected IPC')) errors.push(m.text());});
      page.on('request',r=>{if(/^https?:/.test(r.url())) errors.push(r.url());});
      page.on('requestfailed',r=>{if(r.url().endsWith('.svg')) errors.push(r.url());});
      await page.addInitScript(mock,locale);
      await page.goto(url);
      await page.waitForSelector('.side-nav [data-nav-key="import"]');
      await page.waitForSelector('.side-nav .community-unread');
      assert.equal(await page.evaluate(()=>window.ZecI18n.locale()),languages[locale]);
      if(locale!=='en')assert.notEqual(await page.locator('[data-nav-key=overview]').innerText(),'OVERVIEW');
      const rows=await page.locator('.side-nav button, .side-btn').evaluateAll(inspect);
      const keys=['overview','send','receive','history','import','vault','community','mining','settings'];
      assert.deepEqual(rows.map(r=>r.key).filter(Boolean),keys);
      if (shots && !mobile && locale!=='ko') {
        await page.screenshot({path:resolve(shots,'Wallet-'+(locale==='zh-CN'?'CN':locale.toUpperCase())+'.png')});
      }
      const actions=page.locator('.wallet-actions [data-wallet-action]');
      await actions.first().scrollIntoViewIfNeeded();
      rows.push(...await actions.evaluateAll(inspect));
      assert.deepEqual(rows.map(r=>r.action).filter(Boolean),['rescan','lock','send','receive']);
      assert.equal(rows.length,keys.length+4);
      assert.equal(new Set(rows.map(r=>r.src)).size,rows.length);
      assert.deepEqual(errors,[]);
      await page.close();
      console.log('PASS',locale,mobile?'Android layout':'desktop',rows.length,'wallet controls with decoded SVGs');
    }
  } finally {await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
