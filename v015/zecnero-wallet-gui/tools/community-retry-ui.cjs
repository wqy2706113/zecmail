// Offline regression for the community scanner and its independent wallet status.
'use strict';
const assert = require('node:assert/strict');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const {chromium} = require('playwright');

(async () => {
  const browser = await chromium.launch({
    headless: true, channel: process.platform === 'win32' ? 'msedge' : undefined,
    args: ['--disable-background-networking', '--no-first-run']
  });
  try {
    const page = await browser.newPage({offline: true});
    page.setDefaultTimeout(8000);
    const failures = [];
    page.on('pageerror', err => failures.push(err.message));
    page.on('request', req => { if (/^https?:/.test(req.url())) failures.push('External request'); });
    await page.addInitScript(() => {
      localStorage.setItem('zecmail.ui.locale.v1', 'zh-CN');
      localStorage.setItem('zecmail.community.rules.v1', 'read');
      const network = 'mainnet';
      window.mock = {available: true, remaining: 48, report: {}, unexpected: []};
      window.__TAURI__ = {core: {invoke: async (cmd, {req} = {}) => {
        if (cmd === 'app_state') return {unlocked: true, needsBackup: false};
        if (cmd === 'mail_network_status') return {network, available: mock.available, height: 120, peers: 5, synced: true};
        if (cmd === 'community') {
          if (req.op === 'status') return {exists: true, network};
          if (req.op === 'ipfs_status') return {running: false, supported: false};
          if (req.op === 'sync') return {sent: 0, received: 0, errors: [], scanning: true, ...mock.report};
          if (req.op === 'snapshot') return {
            me: 'e'.repeat(64), network, events: [], saved: [], blocked: [], reports: [], filters: [],
            relays: [], kubo: '', gateway: '', pending: 0, chain: true, chain_ids: [], chain_pending: [],
            chain_blocks: [], chain_tip: 120, chain_height: 120, chain_remaining: mock.remaining,
            chain_first: mock.remaining + 1, chain_floor: 1
          };
        }
        mock.unexpected.push([cmd, req?.op]);
        throw Error('Unexpected IPC');
      }}};
    });
    await page.goto(pathToFileURL(resolve(__dirname, '../ui/community.html')).href);
    const stage = name => page.waitForSelector('#network-panel[data-stage="' + name + '"]');
    const text = id => page.locator('#' + id).innerText();
    const noWarning = async () => assert.ok(await page.locator('#network-error').isHidden());
    const scan = async (report, fields = {}) => {
      await page.evaluate(patch => Object.assign(window.mock, patch), {report, ...fields});
      await page.click('#sync');
    };
    const retry = {unchanged: true, retrying: true};
    await stage('history');
    assert.match(await text('node-detail'), /48/);
    await page.fill('#composer textarea', 'draft');
    await scan(retry);
    await stage('retrying');
    await noWarning();
    assert.doesNotMatch(await text('node-state'), /已同步|节点离线|同步失败/);
    assert.equal(await text('node-peers'), '5');
    assert.equal(await text('node-height'), '120');

    // Allow the real poll timer to observe recovery without a manual refresh.
    await page.evaluate(() => Object.assign(mock, {remaining: 36, report: {}}));
    await stage('history');
    assert.match(await text('node-detail'), /36/);
    await noWarning();

    await scan(retry);
    await stage('retrying');
    await scan({unchanged: true, errors: ['Community node busy or rate limited']});
    await stage('error');
    assert.ok(await page.locator('#network-error').isVisible());
    assert.match(await text('network-error'), /限流|频繁|限制/);
    assert.doesNotMatch(await text('network-error'), /钱包节点不可用/);
    assert.equal(await text('node-peers'), '5');
    await scan({}, {remaining: 24});
    await stage('history');
    assert.match(await text('node-detail'), /24/);
    await noWarning();

    await scan(retry, {available: false});
    await stage('offline');
    assert.equal(await text('node-state'), '节点离线');
    assert.equal(await text('node-peers'), '—');
    await scan({scanning: false}, {available: true, remaining: 0});
    await stage('synced');
    await noWarning();

    // Once history is complete there is no background reader. The real
    // foreground scheduler must retry without waiting for the normal poll.
    await scan({...retry, scanning: false, retry_after: 2});
    await stage('retrying');
    await noWarning();
    await page.evaluate(() => { mock.report = {scanning: false}; });
    await stage('synced');
    // A pending success and a later failure can arrive in the same poll.
    await scan({retrying: true, unchanged: false}, {remaining: 12});
    await stage('retrying');
    assert.match(await text('node-detail'), /12/);
    await noWarning();
    await scan({unchanged: true, errors: ['Community node read interrupted']});
    await stage('error');
    assert.match(await text('network-error'), /读取区块/);
    await scan({scanning: false}, {remaining: 0});
    await stage('synced');
    assert.equal(await page.locator('#composer textarea').inputValue(), 'draft');
    assert.deepEqual(await page.evaluate(() => mock.unexpected), []);
    assert.deepEqual(failures, []);
    console.log('Community retry, auto-resume, rate limit, wallet offline and final sync passed.');
  } finally {
    await browser.close();
  }
})().catch(err => { console.error(err); process.exitCode = 1; });
