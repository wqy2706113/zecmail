// Offline regression for the public card, contact inspection and both fee IPC formats.
'use strict';
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const assert = require('node:assert/strict');

function setup({lang, serialized}) {
  localStorage.setItem('zecmail.ui.locale.v1', lang);
  const card = {payload:{alias:'tester',version:1,network:'mainnet',public_key:'a'.repeat(64),
    reply_address:'nu1synthetic'},signature:'c'.repeat(128)};
  const cardText = JSON.stringify(card,null,2);
  const identity = {alias:'tester',network:'mainnet',public_key:card.payload.public_key,
    address:card.payload.reply_address, fingerprint:'b'.repeat(64),card:serialized ? cardText : card};
  const sim = window.sim = {card,cardText,unexpected:[],inspections:[],copied:[]};
  Object.defineProperty(navigator,'clipboard',{value:{writeText:async text=>sim.copied.push(text)}});
  window.__TAURI__ = {core:{invoke:async (cmd,args={})=>{
    const req = args.req;
    if (cmd === 'app_state') return {unlocked:true,needsBackup:false,network:'mainnet'};
    if (cmd === 'mail_network_status') return {network:'mainnet',height:9,synced:true,peers:3,available:true};
    if (cmd === 'mail_hpke_status') return {enabled:true,unlocked:true,mainnet:true,exists:true,available:true};
    if (cmd === 'mail_hpke_unlock') return identity.card;
    if (cmd === 'mail_inbox_probe' || cmd === 'mail_contacts_get') return [];
    if (cmd === 'mail_identity_get') return identity;
    if (cmd === 'mail_contact_inspect') {
      sim.inspections.push(args.card);
      return {...identity,hpke:serialized};
    }
    if (cmd === 'mail_send_cancel') return;
    if (cmd === 'mail_fee_probe' || cmd === 'mail_send_preview') {
      // commands.rs returns zmr() in MailFeeView, format_zmr() in the final preview.
      const unit = cmd === 'mail_fee_probe' ? ' ZMR' : '';
      return {id:'preview',network:'Mainnet',hpke:serialized,subject:req.subject,recipient:identity.address,
        bytes:1100,fragments:3,amount:'0.00010000'+unit,fee:'0.00005000'+unit,total:'0.00015000'+unit,
        expiry_height:44};
    }
    if (cmd === 'community' && req.op === 'z_cards') return [];
    if (cmd === 'community' && req.op === 'status') return {network:'mainnet',exists:false};
    if (cmd === 'community' && req.op === 'z_pulse') return {seconds:0,today:0,online:false};
    if (cmd === 'community' && req.op === 'unread') return {count:0};
    sim.unexpected.push([cmd,req?.op]);
    throw Error('Unexpected command');
  }}};
}

function checkAmounts(text) {
  assert.equal((text.match(/\bZMR\b/g)||[]).length,3,text);
  for (const value of ['0.00010000 ZMR','0.00005000 ZMR','0.00015000 ZMR']) {
    assert(text.includes(value),text);
  }
}

(async()=>{
  const browser = await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,
    headless:true,args:['--disable-background-networking','--no-first-run']});
  try {
    const issues = [];
    for (const [lang,width,serialized] of [['en',1320,false],['zh-CN',360,true],['ko',390,false]]) {
      const page = await browser.newPage({offline:true,viewport:{width,height:810}});
      page.setDefaultTimeout(5000);
      page.on('pageerror',err=>issues.push(err.message));
      page.on('request',r=>{if (/^https?:/.test(r.url())) issues.push('Unexpected network request');});
      await page.addInitScript(setup,{lang,serialized});
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/mail.html')).href);
      await page.click('#contacts-open');
      const json = await page.evaluate(()=>sim.cardText);
      await page.fill('#contact-card',json);
      await page.locator('#contact-preview:has-text("nu1synthetic")').waitFor();
      const preview = await page.locator('#contact-preview').innerText();
      assert(!preview.includes('\\n'));
      assert(preview.includes('\n'+'b'.repeat(64)+'\n') && preview.includes('\nnu1synthetic\n'));
      assert.deepEqual(await page.evaluate(()=>sim.inspections),[json]);
      await page.click('#compose');
      await page.fill('#mail-to','nu1synthetic');
      await page.fill('#mail-subject','test');
      await page.fill('#mail-body','literal \\n in user text');
      await page.click('#mail-fee-preview');
      await page.locator('#mail-fee-result:has-text("0.00015000")').waitFor();
      checkAmounts(await page.locator('#mail-fee-result').innerText());
      await page.click('#mail-send-prepare');
      await page.locator('#mail-send-panel').waitFor();
      checkAmounts(await page.locator('#mail-send-summary').innerText());
      assert.equal(await page.locator('#mail-body').inputValue(),'literal \\n in user text');
      await page.click('#mail-send-cancel');
      await page.click('#mail-hpke-info');
      await page.fill('#mp-password','synthetic-test-only');
      await page.click('#mp-hpke-submit');
      await page.locator('#mp-card').waitFor();
      assert.deepEqual(JSON.parse(await page.inputValue('#mp-card')), JSON.parse(json));
      await page.click('.mp-close');
      await page.click('#identity-open');
      await page.locator('#identity-details').waitFor();
      assert.equal(await page.inputValue('#identity-card'),json);
      await page.click('#identity-copy-card');
      assert.deepEqual(await page.evaluate(()=>sim.copied),[json]);
      assert.deepEqual(await page.evaluate(()=>sim.unexpected),[]);
      await page.close();
      console.log('PASS',lang,width,'card preview, HPKE, copy integrity, fee estimate and send preview');
    }
    assert.deepEqual(issues,[]);
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});
