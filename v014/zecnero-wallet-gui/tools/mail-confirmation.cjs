// Offline click-through with synthetic signed-message records. No signing, network or wallet.
'use strict';
const assert = require('node:assert/strict');
const {pathToFileURL} = require('node:url');
const {resolve} = require('node:path');
const {chromium} = require('playwright');

function bridge() {
  localStorage.setItem('zecmail.ui.locale.v1',new URLSearchParams(location.search).get('lang'));
  const m = window.mock = {count:0, polls:0, state:'pending', outcome:'broadcast'};
  const row = (txid, status) => ({
    status, height:status==='confirmed'?100:null, confirmations:status==='confirmed'?3:0,
    record:{txid, created:12345678, amount:54, fee:20000, expiry_height:144,
      message:{payload:{version:1,subject:'test '+txid[0],recipient:'nu1mock',body:'test body'}}}
  });
  const interval=window.setInterval;
  window.setInterval=(fn,ms,...args)=>{
    if(ms===15000) m.poll=fn;
    return interval(fn,ms,...args);
  };
  window.__TAURI__={core:{invoke:async (cmd,{req,id,mainnetAck}={})=>{
    if(cmd==='app_state') return {network:'mainnet',unlocked:true,needsBackup:false};
    if(cmd==='mail_network_status') return {network:'mainnet',peers:12,height:120,synced:true,available:true};
    if(cmd==='mail_hpke_status') return {enabled:true,mainnet:true,exists:true,available:true,unlocked:true};
    if(cmd==='mail_inbox_probe'||cmd==='mail_contacts_get') return [];
    if(cmd==='community' && req.op==='z_cards') return [];
    if(cmd==='community' && req.op==='z_pulse') return {seconds:0,today:0,online:false};
    if(cmd==='mail_send_preview') return {network:'Mainnet',id:'mock',hpke:true,recipient:req.to,
      subject:req.subject,bytes:512,fragments:2,expiry_height:144,
      fragment_amount:'0.00000054',amount:'0.00000108',fee:'0.00020000 ZMR',total:'0.00020108',...m.invalid};
    if(cmd==='mail_send_cancel' && id==='mock') {m.cancelled=true;return;}
    if(cmd==='mail_send_confirm' && id==='mock' && mainnetAck===true) {
      m.count++;
      m.txid=String(m.count).repeat(64);
      window.dispatchEvent(new Event('zecmail-contacts-updated'));
      if (m.holdSend) await new Promise(resolve=>m.releaseSend=resolve);
      if (m.outcome==='fail') throw Error('Test broadcast error');
      return {recorded:m.outcome!=='unrecorded',status:m.outcome==='unknown'?'check_history':'broadcast',txid:m.txid};
    }
    if(cmd==='mail_outbox_list') {
      m.polls++;
      const snapshot=[row('a'.repeat(64),'confirmed')];
      if(m.state!=='missing') snapshot.push(row(m.txid,m.state));
      if(m.delay) {m.delay=false;await new Promise(resolve=>m.resume=resolve);}
      if(m.failOutbox) throw Error('Test outbox error');
      return snapshot;
    }
    console.error('Unexpected IPC '+cmd);
    throw Error('Unexpected IPC '+cmd);
  }}};
}

(async()=>{
  const browser=await chromium.launch({headless:true,channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  const errors=[];
  const url=pathToFileURL(resolve(__dirname,'../ui/mail.html')).href+'?view=compose&lang=';
  try {
    for (const [lang,width] of [['en',1320],['zh-CN',390],['ko',360]]) {
      const page=await browser.newPage({offline:true,viewport:{width,height:820},isMobile:width<600,hasTouch:width<600});
      page.setDefaultTimeout(6000);
      page.on('pageerror',e=>errors.push(e.message));
      page.on('request',r=>{if(/^https?:/.test(r.url()))errors.push('External request');});
      page.on('console',m=>{if(m.text().startsWith('Unexpected IPC'))errors.push(m.text());});
      await page.addInitScript(bridge);
      const text=id=>page.locator('#'+id).textContent();
      const tap=id=>page.locator('#'+id).click();
      const toast=()=>text('mail-feedback');
      const translate=key=>page.evaluate(k=>ZecI18n.t(k),key);
      const send=async()=>{
        await page.fill('#mail-to','nu1mock');
        await page.fill('#mail-subject','review');
        await page.fill('#mail-body','mock');
        await tap('mail-send-prepare');
        await page.waitForSelector('#mail-send-panel');
        const summary=await text('mail-send-summary');
        for(const amount of ['0.00000054','0.00000108','0.00000000','0.00020000','0.00020108']) assert.ok(summary.includes(amount+' ZMR'));
        assert(summary.includes('nu1mock') && summary.includes('Zecnero'));
        assert.doesNotMatch(summary,/ZMR\s+ZMR/);
        assert(await page.locator('#mail-send-confirm').isDisabled());
        await page.check('#mainnet-ack');
        await tap('mail-send-confirm');
      };
      const receipt=async(key,digit='1')=>{
        const label=await translate(key);
        await page.waitForFunction(([label,id])=>{
          const feedback=document.querySelector('#mail-feedback').textContent;
          return feedback.includes(label)&&feedback.includes(id);
        },[label,digit.repeat(64)]);
      };
      const refresh=state=>page.evaluate(async state=>{mock.state=state;await mock.poll();}, state);
      const lock=()=>page.evaluate(()=>window.dispatchEvent(new Event('zecmail-session-unavailable')));
      const noReceipt=async()=>{
        assert.equal(await toast(),'');
        assert.equal(await text('mail-send-status'),'');
        assert.equal(await text('mail-send-summary'),'');
      };
      await page.goto(url+lang);
      await page.fill('#mail-to','nu1mock');
      await page.fill('#mail-subject','invalid review');
      await page.fill('#mail-body','mock');
      for(const change of [{total:'0.00020109'},{fragment_amount:'0.00000053'},{recipient:''},{fee:'0.00020000 ZMR ZMR'}]) {
        await page.evaluate(change=>{mock.invalid=change;mock.cancelled=false;},change);
        await tap('mail-send-prepare');
        await page.waitForFunction(()=>mock.cancelled);
        assert(await page.locator('#mail-send-panel').isHidden());
        assert(await page.locator('#mail-send-confirm').isDisabled());
        assert.equal(await text('mail-send-summary'),'');
        assert.equal(await page.evaluate(()=>mock.count),0);
      }
      await page.evaluate(()=>delete mock.invalid);
      await send();
      await page.waitForSelector('#outbox-list .sent-pending');
      assert.equal(await text('mail-send-status'),'');
      await receipt('Broadcast · Awaiting confirmation');
      await refresh('confirmed');
      await receipt('Confirmed');
      assert((await toast()).includes('3'));
      await refresh('pending');
      await receipt('Broadcast · Awaiting confirmation');
      await refresh('expiry_check');
      await receipt('Expired · Check transaction history');
      for(const state of ['check_history','missing']) {
        await refresh(state);
        await receipt('Outcome unverified · Do not resend');
      }
      await page.evaluate(async()=>{mock.failOutbox=true;await mock.poll();mock.failOutbox=false;});
      await receipt('Outcome unverified · Do not resend');
      await page.evaluate(()=>{mock.state='confirmed';mock.delay=true;mock.poll();});
      await tap('compose');
      await noReceipt();
      await page.evaluate(()=>{mock.state='pending';});
      await send();
      await page.waitForSelector('#outbox-list .sent-pending');
      await page.evaluate(()=>mock.resume());
      await receipt('Broadcast · Awaiting confirmation','2');
      assert(!(await toast()).includes('1'.repeat(64)));
      assert(!(await text('outbox-list')).includes('1'.repeat(64)));
      await page.evaluate(()=>{mock.state='confirmed';mock.delay=true;mock.poll();});
      await lock();
      await page.evaluate(()=>mock.resume());
      await noReceipt();
      assert.equal(await text('outbox-list'),'');
      await page.goto(url+lang);
      await page.evaluate(()=>{mock.holdSend=true;});
      await send();
      await lock();
      await page.evaluate(()=>mock.releaseSend());
      await noReceipt();
      assert.equal(await page.evaluate(()=>mock.polls),0);
      for(const [outcome,warning] of [
        ['unrecorded','Local broadcast record is unconfirmed. Check wallet history.'],
        ['unknown','Broadcast outcome requires verification. Do not resend.'],
        ['fail','Check wallet history before deciding whether to resend.']
      ]) {
        await page.goto(url+lang);
        await page.evaluate(v=>{mock.outcome=v;},outcome);
        await send();
        await page.waitForSelector('#mail-send-panel',{state:'hidden'});
        const warningText=await text('mail-send-status');
        assert(warningText.includes(await translate(warning)));
        await tap('inbox-open');
        await tap('compose');
        assert.equal(await text('mail-send-status'),warningText);
        assert(await page.locator('#mail-send-prepare').isDisabled());
        assert.equal(await page.evaluate(()=>mock.count),1);
        assert.equal(await toast(),'');
        await lock();
        await noReceipt();
      }
      console.log('PASS mail receipt, reorg, stale responses, unknown outcome, lock and ticker',lang,width);
      await page.close();
    }
    assert.deepEqual(errors,[]);
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});
