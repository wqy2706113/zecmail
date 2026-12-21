// Offline UI regression. Two pages share a synthetic origin and mock IPC.
'use strict';
const assert = require('node:assert/strict');
const {resolve, sep} = require('node:path');
const {chromium} = require('playwright');
const key = 'zecmail.markdown.plain.v1';
const origin = 'https://markdown.invalid';
const root = resolve(__dirname, '../ui');
const selector = '#markdown-preference';

function fixture(locale) {
  localStorage.setItem('zecmail.ui.locale.v1', locale);
  localStorage.setItem('zecmail.community.rules.v1', 'read');
  const me = 'a'.repeat(64), author = 'b'.repeat(64), id = 'c'.repeat(64), network = 'regtest';
  const body = 'ZMD1\n**fixture**';
  const item = {body, subject:'Synthetic', id, sender:'Example', verified:true, txid:id,
    fingerprint:me, public_key:author, confirmations:7, height:200, fragments:1};
  const snapshot = {network, me, chain:true, chain_height:200, chain_tip:200, chain_blocks:[],
    chain_ids:[id], chain_pending:[], chain_remaining:0, blocked:[], saved:[], filters:[], reports:[],
    relays:[], auto_media:false, personalized:false, gateway:'', kubo:'',
    events:[{id, author, seq:1, created:1700000000, kind:'post', target:'', media:[],
      text:'#ZecMail/frequency\n' + body}]};
  window.events = [];
  window.unexpected = [];
  window.addEventListener('zecmail-markdown-preference', event => events.push(event.detail));
  window.__TAURI__ = {core:{invoke:async (cmd, {req} = {}) => {
    if (cmd === 'app_state') return {unlocked:true, needsBackup:false, network};
    if (cmd === 'mail_network_status') return {network, height:200, peers:3, available:true, synced:true};
    if (cmd === 'wallet_overview') return {network, shieldedTotal:'0.0 ZMR'};
    if (cmd === 'mail_hpke_status') return {available:true, exists:true, unlocked:true};
    if (cmd === 'mail_inbox_probe') return [item];
    if (cmd === 'mail_contacts_get' || cmd === 'mail_blocklist') return [];
    if (cmd === 'community') {
      if (req.op === 'status') return {exists:true, network};
      if (req.op === 'snapshot') return structuredClone(snapshot);
      if (req.op === 'sync') return {sent:0, received:0, errors:[]};
      if (req.op === 'ipfs_status') return {running:false, supported:false};
      if (req.op === 'z_cards') return [];
      if (req.op === 'z_pulse') return {seconds:0, today:0, online:false};
    }
    unexpected.push([cmd, req?.op]);
    throw Error('Unexpected IPC');
  }}};
}

async function verifyLayout(page, width, lang) {
  await page.setViewportSize({width, height:850});
  const result = await page.evaluate(id => {
    const button = document.querySelector(id);
    const box = button.getBoundingClientRect();
    const tooSmall = box.width < 44 || box.height < (innerWidth <= 720 ? 44 : 38);
    const outside = box.left < 0 || box.right > innerWidth + 1;
    const clipped = button.scrollWidth > button.clientWidth + 1;
    const overlap = [...button.parentElement.children].some(node => {
      if (node === button || !node.getClientRects().length) return false;
      const r = node.getBoundingClientRect();
      return box.left < r.right && box.right > r.left && box.top < r.bottom && box.bottom > r.top;
    });
    const search = document.querySelector('#search input');
    const searchBlocked = search && search.getBoundingClientRect().width < 65;
    return {tooSmall, outside, clipped, overlap, searchBlocked:!!searchBlocked};
  }, selector);
  assert.ok(!Object.values(result).some(Boolean), [page.url(), width, lang, JSON.stringify(result)].join(' '));
}

(async () => {
  const browser = await chromium.launch({headless:true, channel:process.platform === 'win32' ? 'msedge' : undefined,
    args:['--no-first-run', '--disable-background-networking']});
  const failures = [];
  try {
    for (const [locale, label] of [['zh-CN','Markdown 格式显示'], ['en','Markdown formatting'], ['ko','마크다운 서식 표시']]) {
      const context = await browser.newContext({offline:true, hasTouch:true, serviceWorkers:'block'});
      context.setDefaultTimeout(6500);
      await context.route('**/*', async request => {
        const url = new URL(request.request().url());
        const path = resolve(root, '.' + decodeURIComponent(url.pathname));
        if (url.origin === origin && path.startsWith(root + sep)) return request.fulfill({path});
        failures.push('External request ' + url.origin);
        return request.abort();
      });
      await context.addInitScript(fixture, locale);
      const mail = await context.newPage(), forum = await context.newPage();
      for (const [page, name] of [[mail,'mail'], [forum,'community']]) {
        page.on('pageerror', err => failures.push(err.message));
        await page.goto(origin + '/' + name + '.html');
        await page.getByRole('switch', {name:label, checked:true}).waitFor();
        assert.equal(await page.locator(selector).count(), 1);
        for (const width of [1440, 1381, 1121, 960, 931, 721, 700, 451, 412, 360, 320]) {
          await verifyLayout(page, width, locale);
        }
      }
      console.log('PASS', locale, 'mail + community switch at 11 widths');
      const plain = async (page, enabled) => {
        await page.waitForFunction(flag => window.ZMarkdownPreference.plain() === flag, enabled);
        assert.equal(await page.locator(selector).getAttribute('aria-checked'), String(!enabled));
      };
      const reader = mail.locator('.mail-reader .body');
      const post = forum.locator('#timeline article.reading .post-body .zmd-managed');
      await forum.locator('#timeline .post-toggle').first().click();
      await post.locator('strong').waitFor();
      await reader.locator('strong').waitFor();
      await forum.locator(selector).tap();
      await plain(mail,true);
      await plain(forum,true);
      assert.equal(await mail.evaluate(k => localStorage.getItem(k), key),'1');
      assert.equal(await reader.textContent(), '**fixture**');
      assert.equal(await post.textContent(), '**fixture**');
      assert.deepEqual(await mail.evaluate(() => events), [{plain:true, persisted:true}]);
      await mail.reload();
      await plain(mail,true);
      await reader.waitFor();
      assert.equal(await reader.textContent(), '**fixture**');
      await mail.locator(selector).press('Space');
      await plain(forum,false);
      await reader.locator('strong').waitFor();
      await post.locator('strong').waitFor();
      await mail.click('#compose');
      for (const [page, container, field] of [
        [mail, '#compose-panel', '#mail-body'], [forum, '#composer', '#composer textarea']
      ]) {
        await page.click(container + ' .zmd-modes button:last-child');
        await page.fill(field,'**draft**');
        await page.locator(container + ' .zmd-preview strong').waitFor();
        await page.locator(field).evaluate(el => {
          el.setSelectionRange(2,7);
          window.draftEvents = 0;
          el.addEventListener('input', () => window.draftEvents++);
        });
      }
      await mail.locator(selector).tap();
      for (const [page, container, field] of [
        [mail, '#compose-panel', '#mail-body'], [forum, '#composer', '#composer textarea']
      ]) {
        await plain(page,true);
        await page.waitForFunction(s => document.querySelector(s).textContent === '**draft**',container+' .zmd-preview');
        assert.deepEqual(await page.locator(field).evaluate(el =>
          [el.value, ZMarkdown.encode(el), el.selectionStart, el.selectionEnd, window.draftEvents]),
          ['**draft**','ZMD1\n**draft**',2,7,0]);
      }
      await forum.evaluate(k => localStorage.removeItem(k),key);
      await plain(mail,false);
      await mail.locator('#compose-panel .zmd-preview strong').waitFor();
      await mail.evaluate(() => {
        Storage.prototype.setItem = () => { throw new DOMException('Quota exceeded','QuotaExceededError'); };
      });
      await mail.locator(selector).tap();
      await plain(mail,true);
      await mail.locator('#markdown-preference-note').waitFor();
      assert.deepEqual(await mail.evaluate(() => events.at(-1)), {plain:true, persisted:false});
      for (const page of [mail,forum]) assert.deepEqual(await page.evaluate(() => unexpected), []);
      console.log('PASS', locale, 'touch, keyboard, cross-window updates, reload, previews, signed bytes, blocked storage');
      await context.close();
    }
    assert.deepEqual(failures,[]);
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
