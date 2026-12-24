// Isolated, offline browser. The wallet, clipboard and QR matrix are synthetic.
// This exercises trusted review UI and disclosure, not native QR encoding.
'use strict';
const assert = require('node:assert/strict');
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const file = (name,lang) => pathToFileURL(resolve(__dirname,'../ui/'+name+'.html')).href+'?view=assets&lang='+lang;
(async () => {
  const browser = await chromium.launch({headless:true,channel:process.platform === 'win32' ? 'msedge' : undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const context = await browser.newContext({offline:true,hasTouch:true,serviceWorkers:'block'});
    const errors = [];
    await context.route(/^https?:/, route => {errors.push('unexpected network request');return route.abort();});
    const page = await context.newPage();
    page.on('pageerror',e => errors.push(e.message));
    page.on('popup',() => errors.push('unexpected popup'));
    page.setDefaultTimeout(5500);
    await page.addInitScript(() => {
      localStorage.setItem('zecmail.ui.locale.v1',new URLSearchParams(location.search).get('lang'));
      window.mock = {copies:[], calls:[], unexpected:[]};
      Object.defineProperty(navigator,'clipboard',{value:{writeText:async text => {
        if (mock.fail) throw Error('mock clipboard disabled');
        mock.copies.push(text);
      }}});
      const me = 'a'.repeat(64);
      const network = 'regtest';
      window.__TAURI__ = {core:{invoke:async(cmd,{req} = {}) => {
        mock.calls.push(cmd);
        if (cmd === 'app_state') return {hasWallet:true,unlocked:true,needsBackup:false,network};
        if (cmd === 'mail_identity_get') return {alias:'mock',network,public_key:me,fingerprint:me,
          address:'nuregtest1example',card:{fixture:true}};
        if (cmd === 'mail_identity_qr') return ['111','101','111'];
        if (cmd === 'mail_contacts_get') return [];
        if (cmd === 'mail_inbox_probe') return [{id:'1'.repeat(32),txid:'2'.repeat(64),sender:'example@zecmail',
          public_key:me,fingerprint:me,verified:true,subject:'Link test',height:1,confirmations:9,fragments:3,
          body:'ZMD1\n[https://trusted.example/](https://ex\u0430mple.org/) [ignored](http://example.org)'}];
        if (cmd === 'mail_network_status') return {network,available:true,height:45,peers:3,synced:true};
        if (cmd === 'mail_hpke_status') return {available:true,exists:false,unlocked:false};
        if (cmd === 'community' && req?.op === 'z_cards') return [];
        if (cmd === 'community' && req?.op === 'z_pulse') return {seconds:0,today:0,online:false};
        if (cmd === 'wallet_overview') return {network, watchOnly:false, hasUnified:true, hasSapling:true,
          saplingAllowed:true, total:'0.0 ZMR',activity:[],sub:[],sync:{ok:true,label:'Synced',detail:''}};
        if (['receive_unified_address','receive_shielded_address','receive_address'].includes(cmd))
          return {addr:'mock-'+cmd,size:3,qr:'111101111'};
        mock.unexpected.push(cmd);
        throw Error('unexpected IPC');
      }}};
    });
    const $ = s => page.locator(s);
    const review = (target,label) => page.evaluate(([href,text]) => {
      ZLinkSafety.review(ZLinkSafety.external(href),text);
    },[target,label]);
    const closed = () => $('dialog.zls-review').waitFor({state:'detached'});
    const copies = () => page.evaluate(() => mock.copies);
    const langHints = {
      en:['IP address', 'differ', 'International','fingerprint', 'full address'],
      'zh-CN':['IP 地址', '不同', '国际字符', '指纹', '完整地址'],
      ko:['IP 주소', '다릅니다', '다국어', '지문', '전체 주소']
    };
    for (const [lang,[ip,diff,idn,fingerprint,address]] of Object.entries(langHints)) {
      await page.setViewportSize({width:360,height:800});
      const home = file('mail',lang);
      await page.goto(home);
      const link = $('.mail-reader button.zmd-link');
      await link.waitFor();
      assert.equal(await link.count(),1);
      assert.equal(await $('.mail-reader a,.mail-reader [href]').count(),0);
      await link.evaluate(n => n.click());
      assert.equal(await $('dialog.zls-review').count(),0);
      await link.tap();
      assert.equal(await $('.zls-label').textContent(),'https://trusted.example/');
      assert((await $('.zls-host').innerText()).startsWith('xn--'));
      assert((await $('.zls-idn').innerText()).includes(idn));
      assert((await $('.zls-mismatch').innerText()).includes(diff));
      await $('.zls-cancel').tap();
      await closed();
      assert.deepEqual(await copies(),[]);
      const rejected = await page.evaluate(() => {
        const invalid = ['javascript:alert(1)','file:///x','http://example.org','data:text/html,x','//example.org',
          'https://localhost','https://host.local','https://sub.internal','https://test.home.arpa',
          'https://127.0.0.1','https://127.1','https://[::1]','https://0x7f000001','https://site..org',
          'https://-site.org','https://site-.org','https://site.org.','https://user:pass@example.org/',
          'https://@example.org','https://example.org:8443','https://example.org:','https:///example.org',
          'https://%65xample.org','https://example.org/%0D%0a','https://example.org/%E2%80%AE',
          'https://ex\u200bample.org','https://example.org/\u202Efoo','https://ex\\ample.org',
          'https://example.org/a b','https://example.org/%zz','https://example.org/'+'a'.repeat(2049)];
        const changed = ZLinkSafety.external('https://example.org/');
        changed.username = 'other';
        ZLinkSafety.review(changed,'safe');
        ZLinkSafety.review('javascript:alert(1)','safe');
        return invalid.filter(s => ZLinkSafety.external(s) !== null);
      });
      assert.deepEqual(rejected,[]);
      assert.equal(await $('dialog.zls-review').count(),0);
      const host = 'https://example.org/full?q=1&ref=%20#section';
      await review(host,'https://safe.example/ <img src=x> \u202E');
      assert.equal(await $('dialog.zmd-dialog code').textContent(),host);
      assert.equal(await $('.zls-host').textContent(),'example.org');
      assert((await $('.zls-mismatch').innerText()).includes(diff));
      assert((await $('.zls-review').innerText()).includes(ip));
      assert(!(await $('.zls-label').innerText()).includes('\u202E'));
      assert.equal(await $('.zls-review :is(a,img,script,iframe,[href],[src])').count(),0);
      assert(await $('.zls-cancel').evaluate(n => n === document.activeElement));
      await page.evaluate(() => document.querySelector('.zls-review .zmd-accept').click());
      assert.deepEqual(await copies(),[]);
      await page.keyboard.press('Escape');
      await closed();
      await review('https://exаmple.org/','example.org'); // Cyrillic a
      assert((await $('.zls-idn').innerText()).includes(idn));
      assert((await $('.zls-host').innerText()).startsWith('xn--'));
      assert((await $('.zls-review code').innerText()).startsWith('https://xn--'));
      await $('.zls-cancel').tap();
      await closed();
      await review('https://ｅxample.org/', 'example.org'); // fullwidth e normalized by URL()
      assert.equal(await $('.zls-idn').count(),1);
      await $('.zls-cancel').tap();
      await closed();
      await review('https://example.org/'+'a'.repeat(1500),'x'.repeat(512));
      assert(await $('.zls-review').evaluate(d => d.scrollWidth <= d.clientWidth+1 &&
        d.getBoundingClientRect().width <= innerWidth && d.getBoundingClientRect().height <= innerHeight));
      await page.evaluate(() => window.dispatchEvent(new Event('zecmail-session-unavailable')));
      await closed();
      await review('https://example.org:443/', 'example.org');
      assert.equal(await $('.zls-mismatch').count(),0);
      assert.deepEqual(await copies(),[]);
      await $('.zls-review .zmd-accept').tap();
      await closed();
      assert.deepEqual(await copies(),['https://example.org/']);
      await page.evaluate(() => { mock.fail = true; });
      await review(host,'Docs');
      await $('.zls-review .zmd-accept').tap();
      await $('.zls-status').waitFor();
      assert.equal(await page.evaluate(() => window.getSelection().toString()),host);
      await $('.zls-cancel').tap();
      await closed();
      assert.equal(page.url(),home);
      await $('#identity-open').tap();
      await $('#identity-qr-warning').waitFor();
      assert((await $('#identity-qr-warning').innerText()).includes(fingerprint));
      assert(!(await page.evaluate(() => mock.calls.includes('mail_identity_qr'))));
      await $('#identity-show-qr').tap();
      await $('#identity-qr-panel').waitFor();
      assert(await $('#identity-qr').evaluate(n => n.width > 0 && n.getAttribute('aria-describedby') === 'identity-qr-warning'));
      await $('#identity-show-qr').tap();
      assert(await $('#identity-qr-panel').isHidden());
      assert.deepEqual(await page.evaluate(() => mock.unexpected),[]);
      assert.deepEqual(await copies(),['https://example.org/']);

      await page.setViewportSize({width:1280,height:900});
      await page.goto(file('wallet',lang));
      await $('#total').waitFor();
      await $('.cards-main button').last().click();
      await $('#unified-addr').waitFor();
      await $('#sapling-addr').waitFor();
      assert((await $('#receive-qr-warning').textContent()).includes(address));
      assert.equal(await $('svg[aria-describedby="receive-qr-warning"]').count(),3);
      assert.equal(await $('#unified-addr').textContent(),'mock-receive_unified_address');
      assert.deepEqual(await copies(),[]);
      assert.deepEqual(await page.evaluate(() => mock.unexpected),[]);
      console.log('PASS', lang, 'HTTPS policy, spoof warnings, explicit copy, QR hints and mocked wallet receive UI');
    }
    assert.deepEqual(errors,[]);
  } finally { await browser.close(); }
})().catch(e => {console.error(e);process.exitCode=1;});
