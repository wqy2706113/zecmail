// Android-size touch smoke test for the shared v0.3.0-alpha.3 web UI.
// Desktop Chromium emulation only. No APK, WebView, Android keyboard or
// native cryptography is being tested. All IPC and identities are synthetic.
'use strict';
const assert = require('node:assert/strict');
const {chromium} = require('playwright');
const {pathToFileURL} = require('node:url');
const {resolve} = require('node:path');

function fixtures(lang) {
  localStorage.setItem('zecmail.ui.locale.v1', lang);
  localStorage.setItem('zecmail.community.rules.v1', 'read');
  const me = 'b'.repeat(64), other = 'a'.repeat(64), id = 'c'.repeat(64);
  const network = 'regtest';
  const snapshot = {me, network, chain:true, chain_height:120, chain_tip:120, chain_ids:[id], chain_pending:[],
    chain_blocks:[], chain_remaining:0, events:[{id,author:other,kind:'post',seq:1,media:[],created:1700000010,
      target:'',text:'#ZecMail/frequency\nZMD1\n**Hello**'}],saved:[],blocked:[],reports:[],filters:[],relays:[],
    kubo:'',gateway:'',personalized:false,auto_media:false,pending:0};
  const item = {id, verified:true, hpke:true, sender:'test@zecmail', public_key:other, fingerprint:me,
    reply_address:'nuregtest1example', subject:'Mobile fixture', height:45,
    body:'ZATT1\nbafkrei' + 'a'.repeat(52) + '.' + '9'.repeat(64) + '\nZMD1\n**hello**',
    confirmations:4, txid:id, fragments:3};
  const blocked = [];
  const state = {me, groups:[], invites:[], pending:[], output:''};
  const actors = [1,7,10].map((level,i) => ({id:String(i+1).repeat(64), level}));
  const lab = {network:'ZecMail/isolated-services/v1', treasury:other, actors, time:120, height:2, seats:5,
    cutoff:300, income:0, compensation:0, outflow:0, records:[]};
  window.mock = {calls:[], unexpected:[], taps:0};
  window.addEventListener('pointerdown', e => { if (e.pointerType === 'touch') mock.taps++; }, true);
  window.__TAURI__ = {core:{invoke:async (cmd, args = {}) => {
    const {req} = args, a = req?.action;
    const label = [cmd, req?.op, a?.kind || a?.cmd].filter(Boolean).join('/');
    mock.calls.push(label);
    switch (cmd) {
      case 'app_state': return {hasWallet:true, unlocked:true, needsBackup:false, network};
      case 'wallet_capabilities': return {watchOnly:false, incomingOnly:false, transparent:[]};
      case 'wallet_overview': return {network, shieldedTotal:'0.0 ZMR'};
      case 'mail_network_status': return {network, available:true, peers:3, height:120, synced:true};
      case 'mail_hpke_status': return {available:true,exists:true,unlocked:true,failures:0};
      case 'mail_hpke_unlock': return {payload:{version:2},signature:'synthetic-public-card'};
      case 'mail_contacts_get': return [{public_key:other, fingerprint:me, address:item.reply_address, fingerprint_checked:true, hpke:true}];
      case 'mail_inbox_probe': return blocked.length ? [] : [item];
      case 'mail_blocklist': return structuredClone(blocked);
      case 'mail_block':
        blocked.push({target:args.target,note:args.note,blocked_at:1735500000});
        return;
      case 'mail_unblock': blocked.length = 0; return;
      case 'mail_fee_probe':
      case 'mail_send_preview':
        if (!req.require_hpke || !req.body.startsWith('ZMD1\n')) break;
        return {hpke:true,id:'fixture',network:'Regtest',recipient:req.to,subject:req.subject,
          fee:1,amount:2,total:3,bytes:1256,fragments:3,expiry_height:125};
      case 'mail_send_cancel': return;
      case 'community':
        switch (req.op) {
          case 'snapshot': return structuredClone(snapshot);
          case 'status': return {exists:true, network};
          case 'sync': return {sent:0, received:0, errors:[]};
          case 'ipfs_status': return {running:false,supported:false};
          case 'z_pulse': return {seconds:0,today:0,online:false};
          case 'z_cards': return [];
          case 'service':
            if (a.cmd === 'status' || a.cmd === 'cancel') return structuredClone(lab);
            if (a.cmd === 'quote') return structuredClone({...lab, quote:{
              kind:a.area === 'group' ? 'group' : 'pin', nonce:id, actor:actors[0].id, level:1, post:id,
              area:a.area, base:100000000, treasury:other, duration:0, discount:0, service:100000000,
              fee:20000, total:100020000, compensation:null}});
            break;
          case 'circle':
            state.output = '';
            if (a.kind === 'create' && a.approved) {
              state.groups.push({id,owner:me,name:a.name,about:a.about,avatar:a.avatar,invite_all:a.invite_all,
                epoch:1,muted:false,unread:0,members:[{id:me, role:'owner'}],messages:[]});
            } else if (a.kind === 'send' && a.body.startsWith('ZMD1\n')) {
              state.groups[0].messages.push({id,author:me,body:a.body,reply:'',epoch:1});
              state.output = 'ZMC1.' + '0'.repeat(1024);
            } else if (a.kind !== 'list') break;
            return structuredClone(state);
        }
    }
    mock.unexpected.push(label);
    throw Error('Unexpected mock IPC');
  }}};
}

(async () => {
  const browser = await chromium.launch({headless:true,channel:process.platform === 'win32' ? 'msedge' : undefined,
    args:['--disable-background-networking','--no-first-run']});
  const failures = [];
  try {
    for (const [width,height,lang] of [[360,800,'zh-CN'],[412,915,'en'],[360,800,'ko'],[360,800,'en']]) {
      const device = width+'×'+height+' '+lang;
      const context = await browser.newContext({
        viewport:{width,height}, screen:{width,height}, deviceScaleFactor:2.625,
        isMobile:true, hasTouch:true, offline:true, serviceWorkers:'block',
        userAgent:'Mozilla/5.0 (Linux; Android 14; Mobile) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36'
      });
      await context.addInitScript(fixtures,lang);
      await context.route(/^https?:/, route => {failures.push(device+' network attempted');return route.abort();});
      const page = await context.newPage();
      page.on('pageerror', err => failures.push(device+' JS '+err.message));
      page.setDefaultTimeout(4500);
      const $ = s => page.locator(s);
      const tap = async s => $(s).tap();
      async function type(s,text) {
        await tap(s);
        assert(await $(s).evaluate(n => n === document.activeElement), s+' did not receive touch focus');
        await $(s).fill(text);
        assert.equal(await $(s).inputValue(),text);
      }
      async function fit(name,...selectors) {
        const issues = await page.evaluate(({selectors,width}) => {
          const out = [];
          for (const s of selectors) {
            const node = document.querySelector(s);
            if (!node || !node.getClientRects().length) {
              out.push(s+' not displayed');
              continue;
            }
            const box = node.getBoundingClientRect();
            if (node.scrollWidth > node.clientWidth+1) out.push(s+' scrollWidth='+node.scrollWidth+' clientWidth='+node.clientWidth);
            if (box.left < -1 || box.right > width+1) out.push(s+' bounds='+Math.round(box.left)+'..'+Math.round(box.right));
          }
          return out;
        },{selectors,width});
        if (issues.length) failures.push(device+' '+name+' '+issues.join(', '));
      }
      async function visit(name,run) {
        const url = pathToFileURL(resolve(__dirname, '../ui/'+name+'.html')).href;
        try {
          await page.goto(url);
          assert(await page.evaluate(() => navigator.maxTouchPoints > 0 && matchMedia('(pointer: coarse)').matches));
          await run();
          assert((await page.evaluate(() => mock.taps)) > 0);
        } catch (err) {
          failures.push(device+' '+name+' '+err.message.slice(0,310));
        } finally {
          const status = await page.evaluate(() => ({taps:mock.taps, unexpected:mock.unexpected}));
          if (status.unexpected.length) failures.push(device+' unexpected IPC '+status.unexpected.join(','));
          console.log(device, name, status.taps+' touch events');
        }
      }
      await visit('vault', async () => {
        await $('#kind:enabled').waitFor();
        await $('#kind').selectOption('seed');
        await fit('vault', 'html','.vault','.vault-box','#password');
        assert(await $('#perform').isDisabled());
        await type('#password','synthetic-only');
        await tap('#confirm-action');
        assert(await $('#perform').isEnabled());
        // Never request even a simulated secret. Verify blur clears entry.
        await page.evaluate(() => window.dispatchEvent(new Event('blur')));
        assert.equal(await $('#password').inputValue(),'');
        assert(await $('#perform').isDisabled());
      });
      await visit('community', async () => {
        await $('#circles-open:enabled').waitFor();
        await fit('community','html','#composer');
        await tap('#circles-open');
        await tap('.ci-new summary');
        await fit('group creation','dialog.ci-modal','.ci-new','.ci-create');
        await type('.ci-new input:not([type]):first-of-type','Mobile 讨论组');
        await tap('.ci-new input[type=checkbox]');
        await tap('.ci-create');
        await $('.ci-invite').waitFor();
        await fit('membership','.ci-modal','.ci-detail','.ci-invite');
        await tap('.ci-messages');
        await tap('.ci-compose .zmd-modes button:nth-child(3)');
        await type('.ci-compose textarea','**Private**');
        await $('.ci-compose .zmd-preview strong').waitFor();
        await fit('group editor','.ci-modal','.ci-compose','.ci-compose .zmd-bar','.ci-compose .za-edit');
        await tap('.ci-send');
        await $('.ci-message strong').waitFor();
        await fit('group packet','.ci-modal','.ci-output','.ci-copy');
        await tap('.ci-new summary');
        await tap('.ci-new .ci-price');
        await $('.sv-cost').waitFor();
        await fit('service fee','.sv-modal','.sv-cost','.sv-body','.sv-body button.primary');
        await tap('.sv-modal .dismiss');
        await page.waitForFunction(() => mock.calls.includes('community/service/cancel'));
        await tap('.ci-modal .dismiss');
        await tap('#composer .zmd-modes button:nth-child(3)');
        await type('#composer textarea','**Public**');
        await $('#composer .zmd-preview strong').waitFor();
        await fit('forum editor','html','#composer','#composer .zmd-bar');
      });
      await visit('mail', async () => {
        await $('.mail-block-sender').waitFor();
        await fit('navigation','.sidebar','.mail-navigation','.wallet-link','#mail-lock','#compose','#mail-privacy-open','#refresh');
        assert(await $('.mail-navigation button').evaluateAll(buttons => buttons.length >= 6 &&
          buttons.every(b => b.offsetHeight >= 44 && b.scrollWidth <= b.clientWidth+1)));
        await fit('inbox','html','main','header','#messages','.mail-layout','.mail-reader','.mail-block-sender');
        assert(await $('.mail-reader').evaluate((n,width) => n.clientWidth >= width * .8,width));
        await tap('#compose');
        await type('#mail-to','demo@zecmail');
        await fit('compose','#compose-panel','#mail-to','#mail-subject','#mail-body');
        await tap('#mail-compose-close');
        await tap('#inbox-open');
        await tap('.mail-list-item');
        await tap('.mail-reader .za-fetch');
        await $('dialog.za-consent').waitFor();
        await fit('attachment consent','dialog.za-consent','.za-consent .zmd-accept');
        assert(!(await $('dialog.za-consent').innerText()).includes('99999999'));
        await tap('.za-consent button:not(.zmd-accept)');
        await $('dialog.za-consent').waitFor({state:'detached'});
        await tap('.mail-block-sender');
        await $('#mp-save').waitFor();
        await fit('block sender','.mp-settings','.mp-stage','#mp-note','#mp-save');
        await type('#mp-note','Mobile only');
        await tap('#mp-save');
        await $('#messages .empty').waitFor();
        await tap('#mail-privacy-open');
        await $('.mp-record').waitFor();
        await fit('blocklist','.mp-settings','.mp-record','.mp-unblock');
        await tap('.mp-unblock');
        await $('.mp-record').waitFor({state:'detached'});
        await tap('.mp-close');
        await tap('#mail-hpke-info');
        await $('.mp-lock').waitFor();
        await fit('HPKE management','.mp-settings','.mp-stage','.mp-lock');
        await type('#mp-password','synthetic-mail-only');
        await tap('#mp-hpke-submit');
        await $('#mp-card').waitFor();
        await fit('HPKE public card','.mp-settings','#mp-card');
        assert(!(await $('#mp-card').inputValue()).includes('synthetic-mail-only'));
        await tap('.mp-close');
        await tap('.mail-reply');
        await $('#compose-panel').waitFor();
        assert(await $('#mail-require-hpke').isChecked());
        await tap('#compose-panel .zmd-modes button:nth-child(3)');
        await type('#mail-body','**Mobile**');
        await $('#compose-panel .zmd-preview strong').waitFor();
        await fit('mail editor','html','#compose-panel','#mail-body','#compose-panel .zmd-bar','#compose-panel .za-edit');
        await tap('#mail-fee-preview');
        await $('#mail-fee-result:text("HPKE")').waitFor();
        await tap('#mail-send-prepare');
        await $('#mail-send-summary:text("HPKE")').waitFor();
        await fit('mail review','html','#compose-panel','#mail-send-panel','#mail-send-cancel');
        await tap('#mail-send-cancel');
        await page.waitForFunction(() => mock.calls.includes('mail_send_cancel'));
      });
      await context.close();
    }
    assert.deepEqual(failures,[]);
    console.log('PASS mobile portrait simulation only, synthetic offline IPC. No Android WebView/device, wallet, real transaction or network.');
  } finally { await browser.close(); }
})().catch(err => { console.error(err); process.exitCode = 1; });
