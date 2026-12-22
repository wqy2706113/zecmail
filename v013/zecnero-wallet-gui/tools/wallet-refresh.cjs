// Offline browser checks for periodic overview/history updates. No real wallet or node.
'use strict';
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const assert = require('node:assert/strict');

function bridge() {
  localStorage.setItem('zecmail.ui.locale.v1', 'en');
  const zero = '0.00000000 ZMR';
  const makeRow = (i, confirmed) => ({
    dir:'in', label:'Received', tag:confirmed ? 'Orchard' : 'Pending',
    height:confirmed ? 120 : null, confirmations:confirmed ? 1 : 0,
    txid:i.toString(16).padStart(64,'0'), amt:'+' + i + '.00000000'
  });
  const m = window.mock = {makeRow, polls:0, histories:0, rows:Array.from({length:32}, (_, i) => makeRow(i + 1, true))};
  // Retain the real two-second poll. Extra calls exercise out-of-order replies
  // without introducing network or clock dependencies.
  const interval = window.setInterval;
  window.setInterval = (fn, ms, ...args) => {
    if (ms === 2000) m.poll = fn;
    return interval(fn, ms, ...args);
  };
  m.overview = {network:'Mainnet', total:'0.62500000 ZMR', atomicProtected:zero,
    transparent:zero, spendable:zero, orchard:'0.62500000 ZMR',
    shieldedTotal:'0.62500000 ZMR', shieldedOnly:true, saplingAllowed:false,
    shielded:zero, sub:[], sync:{ok:true,label:'Synced',detail:''}};
  window.__TAURI__={core:{invoke:async (cmd, {req,id}={}) => {
    if (cmd==='community' && req.op==='z_pulse') return {seconds:0,today:0,online:false};
    if (cmd==='wallet_overview') {
      m.polls++;
      const result = structuredClone({...m.overview,activity:m.rows.slice(0,5)});
      if (m.holdOverview) { m.holdOverview=false; await new Promise(resolve => m.releaseOverview=resolve); }
      return result;
    }
    if (cmd==='wallet_history') {
      m.histories++;
      const result = structuredClone({rows:m.rows, note:''});
      if (m.holdHistory) { m.holdHistory=false; await new Promise(resolve => m.releaseHistory=resolve); }
      if (m.failHistory) throw Error('Temporary history error');
      return result;
    }
    if (cmd==='wallet_rescan') {
      m.overview.sync = {ok:false,label:'Scanning',detail:''};
      return 'Rescanning from block 1. The status at the bottom left shows the progress.';
    }
    if (cmd==='send_preview') return {id:'mock',to:req.to,inputs:'0',notes:'1',
      amount:'0.01000000 ZMR',fee:'0.00020000 ZMR',change:'0.61480000 ZMR',total:'0.01020000 ZMR'};
    if (cmd==='send_confirm' && id==='mock') {
      const sent=makeRow(99,false);
      m.rows.unshift(sent);
      return sent.txid;
    }
    console.error('Unexpected IPC '+cmd);
    throw Error('Unexpected IPC '+cmd);
  }}};
}

(async()=>{
  const browser=await chromium.launch({headless:true, channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  const url=pathToFileURL(resolve(__dirname,'../ui/wallet.html')).href+'?view=assets';
  const errors=[];
  try {
    for (const [width,height,mobile] of [[1280,610,false],[390,800,true]]) {
      const page=await browser.newPage({offline:true, viewport:{width,height},isMobile:mobile,hasTouch:mobile});
      page.setDefaultTimeout(7000);
      page.on('pageerror',e=>errors.push(e.message));
      page.on('console',m=>{if(m.text().startsWith('Unexpected IPC')) errors.push(m.text());});
      page.on('request',r=>{if(/^https?:/.test(r.url())) errors.push('Unexpected external request');});
      await page.addInitScript(bridge);
      await page.goto(url);
      await page.waitForSelector('.scroll .amt');
      await page.evaluate(()=>document.fonts.ready);
      const offset=()=>page.locator('.scroll').evaluate(el=>el.scrollTop);
      const go=label=>page.locator('.side-nav button[data-zm-nav="'+label+'"]').click();
      const at=()=>page.locator('.amt').filter({hasText:'+10.'}).evaluate(el=>el.parentElement.getBoundingClientRect().top);
      const scroll=page.locator('.scroll');
      const [top,before]=await scroll.evaluate(el=>{
        el.scrollTop=el.scrollHeight;
        window.oldScroller=el;
        return [el.scrollTop,mock.polls];
      });
      assert.ok(top>30,'the viewport needs scrolling');
      await page.waitForFunction(n=>mock.polls>n,before);
      assert.equal(await offset(),top,'the periodic overview refresh must not jump to the top');
      assert(await scroll.evaluate(el=>el===window.oldScroller),'identical snapshots must leave the scroll container intact');
      await page.evaluate(()=>{
        mock.overview.sync.detail='advanced';
        mock.poll();
        document.dispatchEvent(new CustomEvent('community-unread',{detail:3}));
      });
      await page.waitForFunction(()=>document.querySelector('#sync-detail').textContent==='advanced');
      assert.equal(await offset(),top,'sync and unread changes preserve the overview');
      await go('History');
      await page.waitForSelector('[aria-expanded]');
      assert.equal(await offset(),0,'switching panels starts at the top');
      await scroll.evaluate(el=>{el.scrollTop=el.querySelectorAll('[aria-expanded]')[9].parentElement.offsetTop-32;});
      await page.locator('[aria-expanded]').nth(9).click();
      await page.waitForSelector('.scroll code');
      const anchor=await at();
      assert.ok(await offset()>0);
      await page.evaluate(()=>{
        mock.holdHistory=mock.holdOverview=true;
        mock.poll();
        mock.rows.unshift(mock.makeRow(66,true));
        mock.overview.sync.detail='current';
        mock.rows[10].confirmations=2;
        mock.poll();
      });
      await page.waitForFunction(()=>document.querySelector('.scroll code')?.parentElement.textContent.includes('2 confirmations'));
      assert.ok(Math.abs(await at()-anchor)<=1,'a newly inserted transaction must not displace the row being read');
      await page.evaluate(()=>{mock.releaseHistory();mock.releaseOverview();});
      assert.match(await page.locator('.scroll code').evaluate(el=>el.parentElement.textContent),/2 confirmations/);
      assert.equal(await page.locator('#sync-detail').textContent(),'current');
      await page.evaluate(()=>{ mock.failHistory=true; mock.poll(); });
      await page.waitForSelector('.bar:has-text("Temporary history error")');
      await page.evaluate(()=>{ mock.failHistory=false; mock.poll(); });
      await page.waitForSelector('.bar:has-text("Temporary history error")',{state:'detached'});
      await go('Overview');
      assert.equal(await offset(),0);
      await page.locator('.side-btn').first().click();
      await page.waitForSelector('.bar:has-text("Rescanning")');
      await page.evaluate(()=>{mock.overview.sync={ok:true,label:'Synced',detail:''};mock.poll();});
      await page.waitForSelector('.bar:has-text("Rescanning")',{state:'detached'});
      await go('Send');
      await page.click('#src-shielded');
      await page.fill('#to','nu1mock');
      await page.fill('#amt','0.01');
      await page.click('#send-review');
      await page.locator('.pane button').first().click();
      await page.waitForSelector('#send-status:has-text("Unconfirmed")');
      await page.evaluate(()=>{mock.rows.unshift(mock.makeRow(100,true));mock.poll();});
      assert.equal(await page.locator('#send-status').textContent(),'Unconfirmed');
      await page.evaluate(()=>{mock.rows[1]=mock.makeRow(99,true);mock.poll();});
      await page.waitForSelector('#send-status:has-text("1 confirmation")');
      await page.evaluate(()=>{mock.rows[1]=mock.makeRow(99,false);mock.poll();});
      await page.waitForSelector('#send-status:has-text("Unconfirmed")');
      await page.close();
      console.log('PASS wallet scroll, inserted transactions, stale IPC, rescan and send confirmations',width,height);
    }
    assert.deepEqual(errors,[]);
  } finally { await browser.close(); }
})().catch(err=>{ console.error(err);process.exitCode=1; });
