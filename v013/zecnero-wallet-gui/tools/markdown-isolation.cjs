// Offline rendering tests using the Tauri policy, a synthetic origin, no wallet.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const {chromium} = require('playwright');
const ui = path.join(__dirname,'../ui');
const csp = require('../src-tauri/tauri.conf.json').app.security.csp;
const scripts = ['js/link-safety.js','vendor/marked-source.js','js/markdown-worker.js',
  'js/markdown.js','js/private-attachments.js','js/markdown-preference.js'];
const origin = 'https://reader.invalid/';
const html = '<!doctype html><html lang="en"><main><header></header><section></section>' +
  '<textarea></textarea></main>' + scripts.map(s => '<script src="' + s + '"></script>').join('');
const doc = '# Daily log\n\n**local** [Notes](https://example.org/notes)';
(async () => {
  assert.match(csp,/worker-src blob:;/);
  for (const rule of ["script-src 'self';","frame-src 'none';","default-src 'none';","object-src 'none'"])
    assert.ok(csp.includes(rule));
  const browser = await chromium.launch({channel:process.platform === 'win32' ? 'msedge' : undefined,
    headless:true, args:['--disable-background-networking','--no-first-run']});
  try {
    const page = await browser.newPage({offline:true,serviceWorkers:'block'});
    page.setDefaultTimeout(7500);
    const failures = [];
    page.on('pageerror', err => failures.push(err.message));
    await page.context().route('**/*',route => {
      const url = route.request().url();
      if (url === origin) return route.fulfill({contentType:'text/html',body:html,
        headers:{'Content-Security-Policy':csp}});
      const script = scripts.find(s => origin + s === url);
      if (script) return route.fulfill({contentType:'text/javascript',body:fs.readFileSync(path.join(ui,script))});
      failures.push('Unexpected request');
      return route.abort();
    });
    await page.addInitScript(() => {
      window.check = {ipc:0,violations:0,inputs:[],ended:0,revoked:0};
      const invoke = () => {check.ipc++;};
      window.__TAURI__ = {core:{invoke}};
      window.__TAURI_INTERNALS__ = {invoke};
      addEventListener('securitypolicyviolation', () => check.violations++);
      window.Worker = class extends Worker {
        postMessage(body) {
          check.inputs.push(body);
          window.releaseInput = () => super.postMessage(body);
        }
        terminate() { check.ended++; super.terminate(); }
      };
      const revoke = URL.revokeObjectURL;
      URL.revokeObjectURL = url => { check.revoked++; revoke.call(URL,url); };
    });
    await page.goto(origin);
    const workerPromise = page.waitForEvent('worker');
    // Hold the test input until the dedicated worker has passed its startup check.
    await page.evaluate(body => {
      const reference = 'bafkrei' + 'a'.repeat(52) + '.' + '0'.repeat(64);
      const root = ZMarkdown.render('ZATT1\n' + reference + '\nZMD1\n' + body, {private:true,hpke:true});
      document.querySelector('section').append(root);
    },doc);
    const worker = await workerPromise;
    await page.waitForFunction(() => check.inputs.length === 1);
    assert.deepEqual(await worker.evaluate(() => ['window','document','__TAURI__','__TAURI_INTERNALS__',
      'ipc','importScripts','fetch','XMLHttpRequest','WebSocket','indexedDB','caches','Worker','BroadcastChannel']
      .filter(key => typeof self[key] !== 'undefined')),[]);
    await page.evaluate(() => releaseInput());
    await page.locator('section [data-zmd=formatted] strong').waitFor();
    assert.equal(await page.evaluate(() => typeof window.marked),'undefined');
    assert.deepEqual(await page.evaluate(() => check),{ipc:0,violations:0,inputs:[doc],ended:1,revoked:1});
    assert.equal(await page.locator('section .za-reader').count(),1);
    assert.ok(!(await page.locator('section').innerText()).includes('0'.repeat(64)));
    console.log('PASS • Actual worker, application CSP, no host bridge or bundled lexer on window, body only, attachment viewer preserved');

    await page.evaluate(() => {
      window.stub = {mode:'idle', live:0, peak:0, created:0, ended:0};
      window.Worker = class {
        constructor() {
          if (stub.mode === 'unavailable') throw Error('Worker unavailable');
          stub.created++;
          stub.peak = Math.max(stub.peak,++stub.live);
          if (stub.mode !== 'startup') queueMicrotask(() => this.onmessage?.({data:'ready'}));
        }
        postMessage() {
          if (stub.mode === 'stall') return;
          const payloads = {
            shape: {test:'data'}, unknown: '[["unrecognized","test"]]', invalid: '{',
            tooLong: ' '.repeat(65537), count: JSON.stringify(Array(1201).fill('word')),
            wide: JSON.stringify([['tr',Array(33).fill(['td',['t']])]]),
            deep: JSON.stringify(Array.from({length:18}).reduce(v=>[['p',v]],['n'])),
            type: '[["strong",{}]]', extra:'[["p",["safe"],"extra"]]'
          };
          const deliver = this.onmessage;
          queueMicrotask(() => deliver({data:payloads[stub.mode]}));
        }
        terminate() { stub.ended++; stub.live--; }
      };
    });
    for (const mode of ['startup','stall','unavailable','shape','unknown','invalid','tooLong','count','wide','deep','type','extra']) {
      await page.evaluate(({mode,doc}) => {
        stub.mode = mode;
        document.querySelector('section').replaceChildren(ZMarkdown.render('ZMD1\n'+doc));
      },{mode,doc});
      const fallback = page.locator('section [data-zmd=fallback]');
      await fallback.waitFor();
      assert.ok((await fallback.textContent()).endsWith(doc),mode);
      assert.equal(await fallback.locator('a,button,strong,[href],[src]').count(),0,mode);
      assert.equal(await page.evaluate(() => stub.live),0);
    }
    console.log('PASS • Startup and parsing timeouts, missing worker, malformed and oversized output all show inert text');
    await page.evaluate(() => {
      stub.mode = 'stall';
      const host = document.querySelector('section');
      host.replaceChildren(...Array.from({length:110},(_,i) => ZMarkdown.render('ZMD1\n**' + i + '**')));
    });
    assert.equal(await page.evaluate(() => stub.live),2);
    assert.ok(await page.locator('section [data-zmd=fallback]').count() > 0);
    await page.click('#markdown-preference');
    assert.equal(await page.locator('section [data-zmd=plain]').count(),110);
    assert.deepEqual(await page.evaluate(() => [stub.live,stub.peak,stub.created===stub.ended]),[0,2,true]);
    await page.evaluate(() => document.querySelector('section').replaceChildren(ZMarkdown.render('ZMD1\n**draft**')));
    assert.equal(await page.evaluate(() => stub.live),0);
    await page.click('#markdown-preference');
    await page.waitForFunction(() => stub.live===1);
    await page.evaluate(() => {
      const field = document.querySelector('textarea');
      ZMarkdown.editor(field);
      field.value = 'preview';
      document.querySelector('.zmd-modes button:last-child').click();
      window.atLock = stub.created;
      window.dispatchEvent(new Event('zecmail-session-unavailable'));
    });
    await page.evaluate(() => new Promise(resolve => setTimeout(resolve,150)));
    assert.deepEqual(await page.evaluate(() => [stub.live,stub.created===atLock,stub.created===stub.ended,
      check.revoked===stub.created+2,check.ipc,check.violations,document.querySelector('.zmd-preview').textContent]),
      [0,true,true,true,0,0,'']);
    await page.evaluate(() => {
      stub.mode = 'unknown';
      window.dispatchEvent(new Event('zecmail-inbox-available'));
    });
    await page.locator('section [data-zmd=fallback]').waitFor();
    assert.equal(await page.evaluate(() => stub.created === atLock+1 && stub.live===0),true);
    assert.deepEqual(failures,[]);
    console.log('PASS • Queue bounds, plain-only switch and lock cancel parsing and deferred previews, no requests or IPC');
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
