// Offline front-end simulation. No wallet, IPFS daemon, chain, signatures
// or broadcast calls. Native crypto and transport have separate Rust tests.
'use strict';
const assert = require('node:assert/strict');
const {chromium} = require('playwright');
const {pathToFileURL} = require('node:url');
const {resolve} = require('node:path');

function fixture() {
  localStorage.setItem('zecmail.ui.locale.v1',new URLSearchParams(location.search).get('lang'));
  const fp = 'b'.repeat(64), pk = 'a'.repeat(64), address = 'nu1synthetic';
  const reference = 'bafkrei' + 'a'.repeat(52) + '.' + '9'.repeat(64);
  const legacy = {id:'11'.repeat(16),txid:'a'.repeat(64),sender:'test@zecmail',verified:true,public_key:pk,
    fingerprint:fp,reply_address:address,subject:'Older message',body:'Legacy mail remains readable',
    hpke:false,height:2,confirmations:33,fragments:1};
  const sealed = {...legacy,id:'22'.repeat(16),txid:'b'.repeat(64),subject:'New',hpke:true,
    body:'ZATT1\n' + reference + '\nPrivate file'};
  const sim = window.sim = {enabled:false,unlocked:false,changed:[],uploads:[],downloads:[],issues:[],
    previews:[],cancelled:0,verified:true,network:'mainnet'};
  window.__TAURI__ = {core:{invoke:async (cmd,args={}) => {
    const req = args.req;
    if (cmd === 'app_state') return {unlocked:true,needsBackup:false,network:'mainnet'};
    if (cmd === 'mail_network_status') return {network:'mainnet',peers:4,height:34,available:true,synced:true};
    if (cmd === 'mail_hpke_status') return {enabled:sim.enabled,available:sim.enabled,mainnet:true,failures:0,
      exists:true,unlocked:sim.unlocked};
    if (cmd === 'mail_hpke_mainnet') {
      if (args.enabled && args.acknowledged !== true) throw Error('Mainnet HPKE requires explicit approval.');
      sim.enabled = args.enabled;
      sim.unlocked = false;
      sim.changed.push(args);
      return;
    }
    if (cmd === 'mail_hpke_unlock' && sim.enabled && args.password === 'synthetic-password') {
      sim.unlocked = true;
      return {payload:{version:2}, signature:'synthetic'};
    }
    if (cmd === 'mail_inbox_probe') return sim.unlocked && sim.enabled ? [sealed,legacy] : [legacy];
    if (cmd === 'mail_contacts_get') return [{address,alias:'test',fingerprint:fp,public_key:pk,
      fingerprint_checked:sim.verified,hpke:true}];
    if (cmd === 'mail_send_preview' || cmd === 'mail_fee_probe') {
      if (req.require_hpke && !sim.enabled) throw Error('Enable HPKE for this Mainnet wallet session first.');
      sim.previews.push({strict:req.require_hpke,pinned:req.reply_fingerprint === fp,
        attached:req.body.startsWith('ZATT1\n' + reference + '\n')});
      return {network:'Mainnet',id:'mock',recipient:address,subject:req.subject,hpke:!sim.downgrade,
        fragments:3,bytes:1240,fee:1,amount:2,total:3,expiry_height:89};
    }
    if (cmd === 'mail_send_cancel') { sim.cancelled++; return; }
    if (cmd === 'community') {
      if (req.op === 'status') return {network:sim.network,exists:true};
      if (req.op === 'z_cards') return [];
      if (req.op === 'z_pulse') return {seconds:0,today:0,online:false};
      if (req.op === 'private_upload' || req.op === 'private_load') {
        if (req.network !== sim.network) throw Error('Network changed');
        if (!req.mainnet_ack || !req.approved || req.network !== 'mainnet' || !['mail','group'].includes(req.scope)
          || (req.scope === 'mail' && (!sim.enabled || req.group_session))
          || (req.scope === 'group' && req.group_session !== 'c'.repeat(64))) throw Error('Missing consent');
        if (req.op === 'private_upload') {
          if (atob(req.data) !== 'synthetic attachment') throw Error('Unexpected file');
          sim.uploads.push(req.scope);
          return reference;
        }
        if (req.reference !== reference) throw Error('Invalid reference');
        sim.downloads.push(req.scope);
        return {text:'safe file output'};
      }
    }
    sim.issues.push(cmd + '/' + req?.op);
    throw Error('Unexpected IPC');
  }}};
}

(async () => {
  const browser = await chromium.launch({headless:true,channel:process.platform === 'win32' ? 'msedge' : undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const errors = [];
    const context = await browser.newContext({offline:true,hasTouch:true,serviceWorkers:'block'});
    await context.addInitScript(fixture);
    await context.route(/^https?:/, route => {errors.push('network attempted');return route.abort();});
    const page = await context.newPage();
    page.on('pageerror',err => errors.push(err.message));
    page.setDefaultTimeout(8000);
    const $ = selector => page.locator(selector);
    const tap = selector => $(selector).tap();
    const add = () => $('#compose-panel .za-edit input[type=file]').setInputFiles({
      name:'note.txt',mimeType:'text/plain',buffer:Buffer.from('synthetic attachment')
    });
    const approve = async () => {
      await $('.za-consent[open] .za-ack').waitFor();
      assert.equal(await $('.za-consent .zmd-accept').isDisabled(),true);
      assert.equal(await $('.za-ack input').isChecked(),false);
      assert((await $('.za-risk').innerText()).includes('IPFS'));
      assert(await $('.za-consent').evaluate(n => n.scrollWidth <= n.clientWidth + 1));
      await tap('.za-ack input');
      await tap('.za-consent .zmd-accept');
    };
    const privateStateClean = async () => {
      const state = await page.evaluate(() => document.body.innerHTML + JSON.stringify(localStorage) +
        JSON.stringify(sessionStorage) + Array.from(document.querySelectorAll('input,textarea')).map(n=>n.value).join('|'));
      assert.doesNotMatch(state,/9{64}|synthetic-password/);
    };
    for (const [lang,warning] of [['en','forward secrecy'],['zh-CN','前向保密'],['ko','전방 비밀성']]) {
      await page.setViewportSize({width:lang === 'en' ? 1280 : 360,height:800});
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/mail.html')).href+'?lang='+lang);
      await $('.mail-reader:has-text("Legacy mail remains readable")').waitFor();
      await tap('#mail-hpke-info');
      await $('#mp-mainnet-enable').waitFor();
      assert((await $('.mp-mainnet').innerText()).includes(warning));
      assert((await $('.mp-mainnet').innerText()).includes('ZMR'));
      assert(await $('.mp-settings').evaluate(n => n.scrollWidth <= n.clientWidth+1));
      assert.equal(await $('#mp-password').count(),0);
      assert(await $('#mp-mainnet-enable').isDisabled());
      await tap('#mp-mainnet-ack');
      await $('#mp-mainnet-enable').evaluate(n => n.click());
      assert.deepEqual(await page.evaluate(() => sim.changed),[]);
      await tap('#mp-mainnet-enable');
      await $('#mp-password').fill('synthetic-password');
      await tap('#mp-hpke-submit');
      await $('#mp-card').waitFor();
      await privateStateClean();
      await tap('.mp-close');
      await tap('.mp-list-hpke');
      await tap('.mail-reader .za-fetch');
      await $('.za-consent .za-ack').waitFor();
      await privateStateClean();
      await tap('.za-consent button:not(.zmd-accept)');
      assert.deepEqual(await page.evaluate(() => sim.downloads),[]);
      await tap('.mail-reader .za-fetch');
      await approve();
      await $('.za-reader pre:text("safe file output")').waitFor();
      assert.deepEqual(await page.evaluate(() => sim.downloads),['mail']);
      await tap('.mail-reply');
      assert(await $('#mail-require-hpke').isChecked());
      await $('#mail-body').fill('private reply');
      await tap('#mail-require-hpke');
      await page.evaluate(() => { sim.downgrade = true; });
      await tap('#mail-fee-preview');
      await $('#mail-fee-result:text("HPKE")').waitFor();
      await tap('#mail-send-prepare');
      await page.waitForFunction(() => sim.cancelled === 1);
      assert(await $('#mail-send-panel').isHidden());
      assert(await page.evaluate(() => sim.previews.every(p => p.strict && p.pinned)));
      await page.evaluate(() => { sim.downgrade = false; sim.verified = false; });
      await add();
      await $('.za-edit [role=status]:text("HPKE")').waitFor();
      assert.deepEqual(await page.evaluate(() => sim.uploads),[]);
      await page.evaluate(() => {sim.verified = true;});
      await add();
      await $('.za-consent .za-ack').waitFor();
      await page.evaluate(() => {sim.network = 'testnet';});
      await approve();
      await $('.za-attach:enabled').waitFor();
      assert.deepEqual(await page.evaluate(() => sim.uploads),[]);
      await page.evaluate(() => {sim.network = 'mainnet';});
      await add();
      await approve();
      await $('.za-remove').waitFor();
      assert.deepEqual(await page.evaluate(() => sim.uploads),['mail']);
      await tap('#mail-send-prepare');
      await $('#mail-send-panel').waitFor();
      assert.equal(await $('#mainnet-ack').isChecked(),false);
      assert(await $('#mail-send-confirm').isDisabled());
      assert((await $('#mail-send-summary').innerText()).includes('HPKE'));
      assert.deepEqual(await page.evaluate(() => sim.previews.at(-1)),{strict:true,pinned:true,attached:true});
      await privateStateClean();
      await tap('#mail-hpke-info');
      await tap('#mp-mainnet-disable');
      await $('#mp-mainnet-enable').waitFor();
      assert(await $('#mp-mainnet-enable').isDisabled());
      assert(await $('#mail-send-panel').isHidden());
      assert(await $('.za-remove').isHidden());
      await tap('.mp-close');
      await add();
      await $('.za-edit [role=status]:text("HPKE")').waitFor();
      assert.deepEqual(await page.evaluate(() => sim.uploads),['mail']);
      await tap('#inbox-open');
      await $('.mail-reader:has-text("Legacy mail remains readable")').waitFor();
      assert.equal(await $('.mp-list-hpke').count(),0);
      assert.deepEqual(await page.evaluate(() => sim.changed),[
        {enabled:true,acknowledged:true},{enabled:false,acknowledged:false}
      ]);
      // A private group has independent authorization and its own per-file review.
      await page.evaluate(() => {
        const root = document.createElement('div'), area = document.createElement('textarea');
        root.id = 'group-test';
        root.append(area);
        document.body.append(root);
        ZMarkdown.editor(area,{private:true,group:true,groupNetwork:'mainnet',groupSession:()=>'c'.repeat(64)});
      });
      await $('#group-test textarea').fill('group message');
      const groupFile = () => $('#group-test input[type=file]').setInputFiles({
        name:'note.txt',mimeType:'text/plain',buffer:Buffer.from('synthetic attachment')
      });
      await groupFile();
      await $('.za-consent .za-ack').waitFor();
      await page.evaluate(() => dispatchEvent(new Event('zecmail-circles-closed')));
      await $('.za-consent').waitFor({state:'detached'});
      assert.deepEqual(await page.evaluate(() => sim.uploads),['mail']);
      await groupFile();
      await approve();
      await $('#group-test .za-remove').waitFor();
      assert.deepEqual(await page.evaluate(() => sim.uploads),['mail','group']);
      await privateStateClean();
      assert.deepEqual(await page.evaluate(() => sim.issues),[]);
      console.log('PASS '+lang+' simulated Mainnet HPKE, legacy inbox, explicit opt-in/out, stale preview, no downgrade, private attachment consent and network binding');
    }
    assert.deepEqual(errors,[]);
  } finally { await browser.close(); }
})().catch(e => {console.error(e);process.exitCode=1;});
