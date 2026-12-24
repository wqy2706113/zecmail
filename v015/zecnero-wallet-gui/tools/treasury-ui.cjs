// Offline UI only. All keys, transactions, balances, secrets, network calls
// and clipboard writes are synthetic. No wallet, signatures or actual send.
'use strict';
const assert = require('node:assert/strict');
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const encrypted=i=>'ZMT1-MAINNET-'+String(i).repeat(650);
function fixture({lang,network,admin}) {
  const encrypted=i=>'ZMT1-MAINNET-'+String(i).repeat(650);
  localStorage.setItem('zecmail.ui.locale.v1',lang);
  localStorage.setItem('zecmail.community.rules.v1','read');
  const snap = {network,treasury_admin:admin,me:'b'.repeat(64),events:[],chain:true,chain_height:200,chain_tip:200,chain_blocks:[],
    chain_ids:[],chain_pending:[],chain_remaining:0,blocked:[],saved:[],filters:[],relays:[],reports:[],
    auto_media:false,personalized:false,gateway:'http://127.0.0.1:8080',kubo:'http://127.0.0.1:5001'};
  const s=window.sim={mode:'',calls:[],copies:[],errors:[]};
  const address='nu1'+'a'.repeat(100);
  Object.defineProperty(navigator,'clipboard',{value:{writeText:async text=>s.copies.push(text)}});
  function bad(why) { s.errors.push(why); throw Error('bad IPC'); }
  window.__TAURI__={core:{invoke:async(cmd,args={})=>{
    const req=args.req || {};
    if(cmd==='app_state')return {unlocked:true,needsBackup:false,network};
    if(cmd==='mail_network_status')return {network,height:200,network_height:200,peers:3,available:true,synced:true};
    if(cmd==='wallet_overview')return {network,shieldedTotal:'0.00 ZMR'};
    if(cmd!=='community')return bad(cmd);
    if(req.op==='snapshot')return structuredClone(snap);
    if(req.op==='status')return {exists:true,network};
    if(req.op==='sync')return {sent:0,received:0,errors:[]};
    if(req.op==='ipfs_status')return {running:false,supported:false};
    if(req.op==='z_cards')return [];
    if(req.op==='z_pulse')return {seconds:0,today:0,online:false};
    if(req.op!=='treasury' || network!=='mainnet')return bad(req.op);
    const a=req.action;
    s.calls.push(a.kind);
    if(a.kind==='cancel')return;
    if(a.kind==='receipts'){
      if(a.address!==address || Object.keys(a).sort().join(',')!=='address,kind')return bad('receipt arguments');
      if(s.mode==='missing')throw Error('unknown sensitive-error');
      if(s.mode==='malformed')return {ready:true,deposits:[{height:99,amount:1,txid:'invalid'}],withdrawals:[]};
      return {ready:s.mode!=='partial',
        deposits:[{txid:'f'.repeat(64),height:99,amount:1240000},
          {txid:'c'.repeat(64),height:100,amount:1250000}],
        withdrawals:[{source:'c'.repeat(64),txid:'d'.repeat(64),expiry:208}]};
    }
    if(a.kind==='send'){
      if(JSON.stringify(a)!==JSON.stringify({kind:'send',id:'4'.repeat(64),approved:true,total:1240000,to:'nu1'+'b'.repeat(100)}))return bad('send arguments');
      if(s.mode==='unknown')throw Error('unknown sensitive-error');
      if(s.mode==='txid')throw Error('Broadcast unconfirmed. Check transaction '+'9'.repeat(64)+' before retrying');
      return {txid:'e'.repeat(64)};
    }
    if(a.kind==='create'){
      if(a.approved!==true || a.passwords.join('')!=='fixture-password-1fixture-password-2fixture-password-3')return bad('passwords');
      return {shares:[1,2,3].map(encrypted)};
    }
    if(a.shares.join('')!==encrypted(1)+encrypted(3) || a.passwords.join('')!=='fixture-password-1fixture-password-3')return bad('restore');
    const result={address,participants:[1,3]};
    if(a.kind==='restore')return result;
    if(a.kind!=='review'||a.txid!=='f'.repeat(64)||a.height!==99||a.to!=='nu1'+'b'.repeat(100))return bad('review');
    if(s.mode==='wait')await new Promise(resolve=>s.finish=resolve);
    return {...result,id:'4'.repeat(64),amount:1230000,fee:10000,total:s.mode==='amount'?999:1240000,
      txid:a.txid,expiry:220,height:99,to:s.mode==='redirect'?address:a.to};
  }}};
}
(async()=>{
  const browser=await chromium.launch({headless:true,channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    for(const [lang,width,network,admin] of [
      ['en',412,'mainnet',true],['zh-CN',360,'mainnet',true],['ko',360,'mainnet',true],['en',412,'testnet',true],
      ['en',412,'mainnet','true'],['zh-CN',360,'mainnet',false],['ko',360,'mainnet',undefined]]){
      const errors=[];
      const context=await browser.newContext({offline:true,hasTouch:true,isMobile:true,viewport:{width,height:800},serviceWorkers:'block'});
      await context.addInitScript(fixture,{lang,network,admin});
      await context.route(/^https?:/,route=>{errors.push('network');return route.abort();});
      const page=await context.newPage();
      page.setDefaultTimeout(6000);
      page.on('pageerror',e=>{errors.push(e.message); console.error(e.message);});
      const $=sel=>page.locator(sel),tap=sel=>$(sel).tap();
      const fit=async()=>assert(await $('.zt-modal').evaluate(n=>n.scrollWidth<=n.clientWidth+1));
      const done=async()=>await $('.zt-modal').waitFor({state:'detached'});
      const calls=async(kind)=>page.evaluate(k=>sim.calls.filter(c=>c===k).length,kind);
      const clean=async()=>assert(await page.evaluate(()=>!/(fixture-password|ZMT1-MAINNET-|sensitive-error|4{64})/.test(
        document.documentElement.outerHTML+JSON.stringify([localStorage,sessionStorage])+
        Array.from(document.querySelectorAll('input,textarea')).map(n=>n.value).join(''))));
      const start=async()=>{
        if(!await $('#treasury-open').isVisible()) await tap('#menu');
        await tap('#treasury-open');
        await $('.zt-modal[open]').waitFor();
        await fit();
      };
      const pair=async()=>{
        for(const [pos,i] of [[0,1],[1,3]]){
          await $('.zt-share').nth(pos).fill(encrypted(i));
          await $('.zt-pass').nth(pos).fill('fixture-password-'+i);
        }
        await tap('.zt-ack');
      };
      const review=async(mode)=>{
        await page.evaluate(m=>sim.mode=m,mode);
        await tap('.zt-review');
        await pair();
        await $('.zt-height').fill('99');
        await $('.zt-txid').fill('f'.repeat(64));
        await $('.zt-to').fill('nu1'+'b'.repeat(100));
        await tap('.zt-submit');
      };
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/community.html')).href);
      await $('#space').waitFor();
      const assets=$('script[src$="treasury.js"],link[href$="treasury.css"]');
      assert.equal(await assets.count(),0);
      assert.equal(await page.evaluate(()=>typeof window.ZTreasury),'undefined');
      if(network==='testnet' || admin!==true){
        assert.equal(await $('#treasury-open').count(),0);
        assert.deepEqual(await page.evaluate(()=>sim.calls),[]);
        assert.deepEqual(errors,[]);
        await context.close();
        continue;
      }
      assert((await $('#treasury-open').textContent()).includes({en:'2-of-3 treasury','zh-CN':'三取二金库',ko:'2/3 금고'}[lang]));
      await start();
      assert.equal(await assets.count(),2);
      assert((await $('.zt-modal').innerText()).includes({
        en:'cannot change the official', 'zh-CN':'不会更改官方', ko:'공식 금고 주소는 변경되지 않습니다'
      }[lang]));
      assert.deepEqual(await page.evaluate(()=>sim.calls),[]);
      assert((await $('.zt-modal').innerText()).includes('0.00010054 ZMR'));
      await tap('.zt-create');
      assert(await $('.zt-make').isDisabled());
      for(let i=0;i<3;i++){
        await $('.zt-pass').nth(i).fill('fixture-password-'+(i+1));
        await $('.zt-confirm').nth(i).fill('fixture-password-'+(i+1));
      }
      await tap('.zt-ack');
      await $('.zt-confirm').nth(1).fill('mismatch');
      await tap('.zt-make');
      assert.equal(await calls('create'),0);
      await $('.zt-confirm').nth(1).fill('fixture-password-2');
      await $('.zt-make').evaluate(n=>n.click());
      assert.equal(await calls('create'),0);
      await tap('.zt-make');
      await $('.zt-export').waitFor();
      assert.equal(await $('.zt-pass').count(),0);
      await tap('.zt-modal .dismiss');
      assert(await $('.zt-discard').isVisible());
      await fit();
      for(let i=0;i<3;i++){
        await $('.zt-slot').nth(i).tap();
        assert.equal(await $('.zt-export').inputValue(),encrypted(i+1));
        await tap('.zt-copy');
        assert(await $('.zt-finish').isDisabled());
        await tap('.zt-saved');
      }
      await tap('.zt-finish');
      assert.deepEqual(await page.evaluate(()=>sim.copies),[1,2,3].map(encrypted));
      assert(await $('.zt-discard').isHidden());
      await clean();
      await tap('.zt-restore'); await pair(); await tap('.zt-submit');
      await $('.zt-value').first().waitFor();
      await clean();
      assert.equal(await $('.zt-value').first().textContent(),'nu1'+'a'.repeat(100));
      await $('.zt-receipts .zt-fill').waitFor();
      assert.equal(await calls('receipts'),1);
      assert.equal(await calls('send'),0);
      assert.equal(await calls('review'),0);
      assert.equal(await $('.zt-deposit').count(),2);
      assert.equal(await $('.zt-withdrawal').count(),1);
      assert.equal(await $('.zt-fill').count(),1);
      assert.equal(await $('.zt-deposit').nth(1).locator('.zt-warning').count(),1);
      assert.equal(await $('.zt-deposit').first().locator('.zt-value').nth(1).textContent(),'99');
      assert((await $('.zt-deposit').first().innerText()).includes('0.01240000 ZMR'));
      assert((await $('.zt-withdrawal').innerText()).includes('d'.repeat(64)));
      assert((await $('.zt-modal').innerText()).includes('0.00010054 ZMR'));
      await fit();
      for(const mode of ['partial','malformed','missing','']){
        await page.evaluate(m=>sim.mode=m,mode);
        await tap('.zt-refresh');
        if(mode) {
          await $('.zt-receipts > .zt-warning').waitFor();
          assert.equal(await $('.zt-fill').count(),0);
          assert.equal(await $('.zt-withdrawal').count(),mode==='partial'?1:0);
        } else await $('.zt-fill').waitFor();
        await clean();
      }
      await tap('.zt-fill');
      assert.equal(await $('.zt-txid').inputValue(),'f'.repeat(64));
      assert.equal(await $('.zt-height').inputValue(),'99');
      assert.equal(await $('.zt-to').inputValue(),'');
      assert.equal(await $('.zt-pass').first().inputValue(),'');
      assert(await $('.zt-submit').isDisabled());
      assert.equal(await calls('review'),0);
      assert.equal(await calls('send'),0);
      await pair();
      await $('.zt-to').fill('nu1'+'b'.repeat(100));
      await tap('.zt-submit');
      await $('.zt-send').waitFor();
      assert(await $('.zt-send').isDisabled());
      assert.equal(await calls('send'),0);
      await clean();
      await tap('.zt-back');
      for(const mode of ['redirect','amount']){
        await review(mode);
        await $('.zt-info').waitFor();
        assert.equal(await $('.zt-send').count(),0);
        await clean();
        await tap('.zt-back');
      }
      await review('');
      await $('.zt-send').waitFor();
      await fit();
      await clean();
      assert((await $('.zt-modal').innerText()).includes('0.01230000 ZMR'));
      assert((await $('.zt-modal').innerText()).includes('0.00010000 ZMR'));
      assert(await $('.zt-send').isDisabled());
      await tap('.zt-send-ack');
      await $('.zt-send').evaluate(n=>n.click());
      assert.equal(await calls('send'),0);
      await tap('.zt-send');
      await $('.zt-value').first().waitFor();
      assert.equal(await $('.zt-value').first().textContent(),'e'.repeat(64));
      assert.equal(await calls('send'),1);
      await tap('.zt-back');
      await review('unknown');
      await tap('.zt-send-ack'); await tap('.zt-send');
      assert.equal(await $('.zt-send').count(),0);
      await clean();
      assert.equal(await calls('send'),2);
      await tap('.zt-back');
      await review('txid');
      await tap('.zt-send-ack'); await tap('.zt-send');
      assert.equal(await $('.zt-value').first().textContent(),'9'.repeat(64));
      await tap('.zt-back');
      await review('wait');
      await page.waitForFunction(()=>!!sim.finish);
      await page.evaluate(()=>{dispatchEvent(new Event('zecmail-session-unavailable'));sim.finish();});
      await done();
      await clean();
      assert.equal(await calls('send'),3);
      assert((await calls('cancel'))>=7);
      assert.deepEqual(await page.evaluate(()=>sim.errors),[]);
      assert.deepEqual(errors,[]);
      console.log('PASS '+lang+' '+width+'px simulated treasury consent, independent exports, restore, exact amount, destination, no blind retries, stale session cleanup');
      await context.close();
    }
    console.log('PASS admin tools unloaded on testnet and ordinary clients. Browser simulation only, no cryptography, wallet or chain.');
  } finally {await browser.close();}
})().catch(e=>{ console.error(e);process.exitCode=1; });
