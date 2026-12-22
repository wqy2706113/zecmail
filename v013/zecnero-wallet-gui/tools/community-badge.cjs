// Offline UI regression. Only synthetic account metadata enters the WebView.
'use strict';
const assert = require('node:assert/strict');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const {chromium} = require('playwright');

function mockBridge(lang) {
  localStorage.setItem('zecmail.ui.locale.v1', lang);
  localStorage.setItem('zecmail.community.rules.v1', 'read');
  const me = 'e'.repeat(64), network = 'mainnet';
  const locked = new URLSearchParams(location.search).has('locked');
  const m = window.mock = {count: 127, height: 120, reads: [], polls: 0};
  const summary = () => ({me, network, count:m.count, height:m.height});
  window.__TAURI__ = {core:{invoke: async (cmd, {req} = {}) => {
    if (cmd === 'app_state') return {unlocked:true, needsBackup:false, network};
    if (cmd === 'wallet_overview') return {network:'Mainnet', shieldedTotal:'0.0 ZMR', sub:[], activity:[]};
    if (cmd === 'mail_network_status') return {network, available:true, peers:4, height:m.height, synced:true};
    if (cmd === 'mail_hpke_status') return {available:true, exists:true, unlocked:true};
    if (['mail_contacts_get','mail_inbox_probe','mail_blocklist'].includes(cmd)) return [];
    if (cmd === 'community') {
      if (req.op === 'status') return {exists:true, network};
      if (req.op === 'z_cards') return [];
      if (req.op === 'z_pulse') return {seconds:0, today:0, online:false, unread_available:true};
      if (req.op === 'unread') { m.polls++; return summary(); }
      if (req.op === 'mark_read') {
        m.reads.push(req);
        if (m.fail) throw Error('Test write failed');
        m.count = 0;
        const response = summary();
        if (m.pause) await new Promise(done => m.finish = done);
        return response;
      }
      if (req.op === 'snapshot') {
        if (locked) throw Error('Community locked');
        return {me, network, chain:true, chain_height:m.height, chain_tip:m.height, community_unread:m.count,
          events:[], chain_ids:[], chain_pending:[], chain_blocks:[], chain_remaining:0, chain_first:1,
          saved:[], blocked:[], reports:[], filters:[], relays:[], kubo:'', gateway:'', pending:0};
      }
      if (req.op === 'sync') return {sent:0, received:0, errors:[]};
      if (req.op === 'ipfs_status') return {running:false, supported:false};
    }
    const msg = 'Unexpected IPC ' + cmd + '/' + req?.op;
    console.error(msg);
    throw Error(msg);
  }}};
}

(async () => {
  const browser = await chromium.launch({headless:true, channel:process.platform === 'win32' ? 'msedge' : undefined,
    args:['--disable-background-networking','--no-first-run']});
  const failures = [];
  const url = name => pathToFileURL(resolve(__dirname, '../ui/' + name + '.html')).href;
  try {
    for (const [lang, width, words] of [['zh-CN',1320,'未读'],['en',360,'unread'],['ko',320,'읽지 않음']]) {
      const page = await browser.newPage({offline:true, viewport:{width, height:900}});
      page.setDefaultTimeout(7500);
      page.on('pageerror', e => failures.push(e.message));
      page.on('console', m => { if (m.text().startsWith('Unexpected IPC')) failures.push(m.text()); });
      page.on('request', r => { if (/^https?:/.test(r.url())) failures.push('External request'); });
      await page.addInitScript(mockBridge, lang);
      const badge = async count => {
        try {
          await page.waitForFunction(n => n === 0 ? !document.querySelector('.community-unread') :
            document.querySelector('.community-unread')?.textContent === String(n), count);
        } catch (error) {
          console.error(lang, width, page.url(), 'Expected count', count, failures, await page.evaluate(() => ({
            polls:window.mock?.polls, badge:document.querySelector('.community-unread')?.outerHTML,
            button:document.querySelector('#community-open')?.outerHTML
          })));
          throw error;
        }
        if (!count) return;
        const label = await page.locator('.community-unread').evaluate(node => {
          const b = node.closest('button'), r = node.getBoundingClientRect(), p = b.getBoundingClientRect();
          if (!r.width || !r.height || r.left < p.left-1 || r.right > p.right+1 || r.top < p.top-1 ||
              r.bottom > p.bottom+1 || r.right > innerWidth+1) throw Error('Unread badge outside button');
          return b.getAttribute('aria-label');
        });
        assert.ok(label.includes(words) && label.includes(String(count)), label);
      };
      for (const name of ['mail','wallet']) {
        await page.goto(url(name) + (name === 'wallet' ? '?view=assets' : ''));
        await badge(99);
        await page.evaluate(() => { mock.count = 4; document.dispatchEvent(new Event('visibilitychange')); });
        await badge(4);
        assert.equal(await page.evaluate(() => mock.reads.length), 0);
        await page.locator('button:has(.community-unread)').click();
        await page.waitForFunction(() => location.pathname.endsWith('community.html') && window.mock?.reads.length === 1);
        await badge(0);
        assert.equal(await page.evaluate(() => location.hash), '');
        assert.deepEqual(await page.evaluate(() => mock.reads[0]),
          {op:'mark_read', me:'e'.repeat(64), height:120, network:'mainnet'});
        assert.equal(await page.evaluate(() => mock.polls), 0);
      }
      const sync = async n => {
        await page.evaluate(value => { mock.height++; mock.count = value; }, n);
        await page.click('#sync');
        await badge(Math.min(99,n));
      };
      // The fast snapshot path still updates the count while reading the feed.
      await sync(101);
      await page.evaluate(() => { mock.pause = true; });
      await page.click('#community-open');
      await badge(0);
      await sync(2);
      await page.evaluate(() => { mock.pause = false; mock.finish(); });
      await badge(2);
      await page.evaluate(() => { mock.fail = true; });
      await page.click('#community-open');
      await page.waitForSelector('#message:not([hidden])');
      await badge(2);
      await page.evaluate(() => { mock.fail = false; });
      await page.click('#community-open');
      await badge(0);
      assert.deepEqual(await page.evaluate(() => mock.reads.map(r => r.height)), [120,121,122,122]);
      await page.goto(url('community') + '?locked=1#feed');
      await page.waitForSelector('#gate:not([hidden])');
      assert.equal(await page.evaluate(() => mock.reads.length), 0);
      await page.goto(url('mail'));
      await badge(99);
      await page.evaluate(() => window.dispatchEvent(new Event('zecmail-session-unavailable')));
      await badge(0);
      await page.close();
      console.log('Community unread cap, navigation, lock, failure and concurrent arrival passed', lang, width);
    }
    assert.deepEqual(failures, []);
  } finally { await browser.close(); }
})().catch(e => { console.error(e); process.exitCode = 1; });
