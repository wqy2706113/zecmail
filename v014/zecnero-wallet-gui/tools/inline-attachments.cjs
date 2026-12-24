// Offline touch UI exercise with mock IPC. Native cryptography and image
// processing run separately in community::media::sealed::tests.
'use strict';
const assert = require('node:assert/strict');
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');

function setup() {
  localStorage.setItem('zecmail.ui.locale.v1', new URLSearchParams(location.search).get('lang'));
  const reference = 'i1.' + 'K'.repeat(2146), address = 'nu1fixture';
  const sim = window.sim = {enabled:true, verified:true, fail:'', sends:0, estimates:0, errors:[],
    calls:[], group:'b'.repeat(64), prepared:'', reference, cancelled:0};
  function unexpected(cmd) { sim.errors.push(cmd); throw Error('Forbidden IPC'); }
  window.__TAURI__ = {core:{invoke:async (cmd, args={}) => {
    const r = args.req;
    if (cmd === 'app_state') return {unlocked:true,needsBackup:false,network:'mainnet'};
    if (cmd === 'mail_network_status') return {network:'mainnet',peers:3,height:9,available:true,synced:true};
    if (cmd === 'mail_hpke_status') return {enabled:sim.enabled,mainnet:true,unlocked:true,exists:true,available:sim.enabled,failures:0};
    if (cmd === 'mail_inbox_probe') return [];
    if (cmd === 'mail_contacts_get') return [{address,alias:'tester',hpke:true,fingerprint_checked:sim.verified,
      fingerprint:'f'.repeat(64),public_key:'c'.repeat(64)}];
    if (cmd === 'mail_send_cancel') { sim.cancelled++; return; }
    if (cmd === 'mail_send_preview' || cmd === 'mail_fee_probe') {
      if (r.require_hpke !== true || !r.body.startsWith('ZATT1\n'+reference+'\n') || !sim.enabled ||
          r.to !== 'tester' || r.subject !== 'fixture') unexpected('bad HPKE request');
      if (cmd === 'mail_send_preview') {
        if (sim.prepared !== r.body) unexpected('estimate differs from preview');
        sim.sends++;
      } else {
        sim.estimates++;
        sim.prepared = r.body;
      }
      if (sim.fail === 'oversize') throw Error('The encoded signed message exceeds 4096 bytes.');
      if (sim.fail === 'wait') await new Promise(resolve => {sim.finish = resolve;});
      const unit = cmd === 'mail_fee_probe' ? ' ZMR' : '';
      return {network:'Mainnet',id:'mock',recipient:address,subject:r.subject,hpke:sim.fail !== 'downgrade',
        fragments:10,bytes:4250,fee:'0.00051000'+unit,fragment_amount:'0.00000054'+unit,amount:'0.00000540'+unit,total:'0.00051540'+unit,expiry_height:89};
    }
    if (cmd === 'community') {
      if (r.op === 'status') return {exists:false,network:'mainnet'};
      if (r.op === 'z_cards') return [];
      if (r.op === 'z_pulse') return {seconds:0,today:0,online:false};
      if (r.op === 'private_inline') {
        if (r.network !== 'mainnet' || r.approved !== true || r.mainnet_ack !== true ||
          !(r.scope === 'mail' ? sim.enabled && !r.group_session : r.scope === 'group' && r.group_session === sim.group)) {
          unexpected('missing attachment permission');
        }
        if (typeof r.text === 'boolean') {
          if (r.text && atob(r.data) !== 'x'.repeat(1536)) unexpected('invalid local text input');
          sim.calls.push(r.scope + (r.text ? ':text':':photo'));
          return reference;
        }
        if (r.data !== reference) unexpected('invalid embedded data');
        sim.calls.push(r.scope+':open');
        return {text:'<img src=x onerror=alert(1)> inert'};
      }
    }
    unexpected(cmd + '/' + r?.op);
  }}};
}

(async () => {
  const browser = await chromium.launch({headless:true,channel:process.platform === 'win32' ? 'msedge' : undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    for (const [lang,width,label] of [['zh-CN',360,'内嵌小附件'],['en',412,'Small encrypted file'],['ko',360,'작은 암호화 첨부']]) {
      const errors = [];
      const context = await browser.newContext({offline:true,hasTouch:true,isMobile:true,
        viewport:{width,height:800},serviceWorkers:'block'});
      await context.addInitScript(setup);
      await context.route(/^https?:/i, route => { errors.push('external traffic'); return route.abort(); });
      const p = await context.newPage();
      p.setDefaultTimeout(6000);
      p.on('pageerror',e => errors.push(e.message));
      const $ = selector => p.locator(selector);
      const tap = selector => $(selector).tap();
      const txt = n => ({name:'private.txt',mimeType:'text/plain',buffer:Buffer.alloc(n,120)});
      async function choose(root, file=txt(1536)) {
        const event = p.waitForEvent('filechooser');
        await tap(root+' .za-inline');
        await (await event).setFiles(file);
      }
      async function approve() {
        await $('.za-consent[open] .za-ack').waitFor();
        assert.doesNotMatch(await $('.za-consent').innerText(),/risk|experimental|风险|实验功能|위험|실험 기능/i);
        assert(await $('.za-consent').evaluate(n => n.scrollWidth <= n.clientWidth+1));
        assert(await $('.za-consent .zmd-accept').isDisabled());
        assert(!await $('.za-consent .za-ack input').isChecked());
        await tap('.za-consent .za-ack input');
        await $('.za-consent .zmd-accept').evaluate(n=>n.click());
        assert(await $('.za-consent').isVisible());
        await tap('.za-consent .zmd-accept');
      }
      async function hidden() {
        assert(await p.evaluate(() => !document.documentElement.outerHTML.includes(sim.reference) &&
          !JSON.stringify([localStorage,sessionStorage]).includes(sim.reference)));
      }
      await p.goto(pathToFileURL(resolve(__dirname,'../ui/mail.html')).href+'?lang='+lang);
      await tap('#compose');
      await $('#mail-to').fill('tester');
      await $('#mail-subject').fill('fixture');
      await $('#mail-body').fill('hello');
      assert.equal(await $('.za-inline').innerText(),label);
      assert(await $('.za-attach').isVisible());
      const mail = '#compose-panel', field = '#mail-body';
      const status = $('.za-edit [role=status]');
      await choose(mail,txt(1537));
      await $('.za-edit [role=status]:text("1,536")').waitFor();
      assert.equal(await $('.za-consent').count(),0);
      await p.evaluate(()=>sim.enabled=false);
      await choose(mail);
      await $('.za-edit [role=status]:text("HPKE")').waitFor();
      await p.evaluate(()=>{ sim.enabled=true; sim.verified=false; });
      await choose(mail);
      await $('.za-edit [role=status]:text("HPKE")').waitFor();
      await p.evaluate(()=>sim.verified=true);
      await choose(mail);
      await tap('.za-consent button:not(.zmd-accept)');
      await $('.za-inline:enabled').waitFor();
      assert.deepEqual(await p.evaluate(()=>sim.calls),[]);
      for (const fail of ['downgrade','oversize']) {
        await p.evaluate(x=>sim.fail=x,fail);
        await choose(mail);
        await approve();
        await $('.za-inline:enabled').waitFor();
        assert((await status.innerText()).includes(fail==='downgrade'?'HPKE':'Kubo'));
        assert(!await $('.za-remove').isVisible());
      }
      await p.evaluate(()=>sim.fail='wait');
      await choose(mail);
      await approve();
      await p.waitForFunction(()=>!!sim.finish);
      await $(field).fill('edited during estimate');
      await p.evaluate(()=>{ sim.finish(); sim.fail=''; });
      await $('.za-inline:enabled').waitFor();
      assert.equal(await $(field).evaluate(n=>ZMarkdown.encode(n)),'edited during estimate');
      await choose(mail);
      await approve();
      await $('.za-remove').waitFor();
      assert(await $('#mail-require-hpke').isChecked());
      assert((await status.innerText()).includes('0.00051540 ZMR'));
      assert((await status.innerText()).includes('nu1fixture'));
      assert.equal((await status.innerText()).match(/\bZMR\b/g)?.length,5);
      assert(await $('.za-edit').evaluate(n=>n.scrollWidth<=n.clientWidth+1));
      await hidden();
      await tap('#mail-send-prepare');
      await $('#mail-send-panel').waitFor();
      assert(await $('#mail-send-confirm').isDisabled());
      assert((await $('#mail-send-summary').innerText()).includes('0.00051000 ZMR'));
      await $(field).fill('new message');
      await $('#mail-send-panel').waitFor({state:'hidden'});
      assert(!(await status.innerText()).includes('0.00051540'));
      assert.equal(await p.evaluate(()=>sim.cancelled),1);
      await p.evaluate(()=>{
        const wire = sim.prepared;
        if (ZMarkdown.plain(wire)!=='edited during estimate') throw Error('wrong snippet');
        const root = document.createElement('div');
        root.id='inline-test';
        root.append(ZMarkdown.render(wire,{private:true,hpke:true}));
        root.append(ZMarkdown.render(wire,{private:true,hpke:false}));
        document.body.append(root);
      });
      assert.equal(await $('#inline-test .za-fetch').count(),1);
      await tap('#inline-test .za-fetch');
      await approve();
      await $('#inline-test pre:text("inert")').waitFor();
      assert.equal(await $('#inline-test img').count(),0);
      await hidden();
      await tap('#mail-require-hpke');
      assert.equal(await $(field).evaluate(n=>ZMarkdown.encode(n)),'new message');
      await p.evaluate(()=>{
        sim.enabled=false;
        const g = document.createElement('div'), t = document.createElement('textarea');
        g.id='group';g.append(t);document.body.append(g);
        ZMarkdown.editor(t,{private:true,group:true,groupNetwork:'mainnet',groupSession:()=>sim.group});
      });
      await $('#group textarea').fill('文'.repeat(647));
      await choose('#group');
      assert.equal(await $('.za-consent').count(),0);
      assert((await $('#group [role=status]').innerText()).includes('Kubo'));
      await $('#group textarea').fill('文'.repeat(646)+'AB');
      await choose('#group',{name:'tiny.png',mimeType:'image/png',buffer:Buffer.from('synthetic image')});
      await approve();
      await $('#group .za-remove').waitFor();
      const count = await $('#group textarea').evaluate(n=>{
        const wire = ZMarkdown.encode(n);
        document.getElementById('group').append(ZMarkdown.render(wire,{private:true,group:true,
          groupNetwork:'mainnet',groupSession:()=>sim.group}));
        return new TextEncoder().encode(wire).length;
      });
      assert.equal(count,4096);
      await tap('#group .za-fetch');
      await approve();
      await $('#group pre:text("inert")').waitFor();
      await hidden();
      await p.evaluate(()=>window.dispatchEvent(new Event('zecmail-circles-closed')));
      assert(await $('#group .za-remove').isHidden());
      assert.deepEqual(await p.evaluate(()=>[sim.sends,sim.estimates,sim.calls,sim.errors]),
        [1,4,['mail:text','mail:text','mail:text','mail:text','mail:open','group:photo','group:open'],[]]);
      assert.deepEqual(errors,[]);
      console.log('PASS '+lang+' '+width+'px inline attachments: offline synthetic HPKE, MLS, consent, fee and byte limits, no IPFS/legacy fallback');
      await context.close();
    }
  } finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1;});
