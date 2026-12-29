// Synthetic desktop IPC. Never starts IPFS, a wallet, a miner or a network request.
'use strict';
const assert = require('node:assert/strict');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const {chromium} = require('playwright');

function fixture({language, preference, auto, gate}) {
  localStorage.setItem('zecmail.ui.locale.v1', language);
  localStorage.setItem('zecmail.community.rules.v1', 'read');
  const network = 'mainnet';
  const data = {
    me:'a'.repeat(64), network, events:[], saved:[], blocked:[], reports:[], filters:[],
    relays:[], kubo:'', gateway:'', personalized:false, auto_media:auto, pending:0, chain:true,
    chain_ids:[], chain_pending:[], chain_blocks:[], chain_tip:12, chain_height:12, chain_remaining:0
  };
  if (preference !== undefined) data.auto_share_public = preference;
  window.saved = [];
  window.unexpected = [];
  window.__TAURI__ = {core:{invoke:async (cmd,{req}={}) => {
    if (cmd === 'app_state') return {unlocked:true, needsBackup:false};
    if (cmd === 'mail_network_status') return {network, available:true, height:12, peers:5, synced:true};
    if (cmd === 'community') {
      if (req.op === 'status') return {exists:true, network, supports_auto_share_public:gate};
      if (req.op === 'snapshot') {
        if (gate !== undefined) throw Error('Community locked');
        return {...data};
      }
      if (req.op === 'ipfs_status') return {running:true, supported:true};
      if (req.op === 'sync') return {sent:0, received:0, errors:[], unchanged:true};
      if (req.op === 'configure') {
        saved.push(req);
        return Object.assign(data,req);
      }
    }
    unexpected.push([cmd,req?.op]);
    throw Error('Unexpected IPC');
  }}};
}

(async () => {
  const browser = await chromium.launch({
    headless:true, channel:process.platform === 'win32' ? 'msedge' : undefined,
    args:['--disable-background-networking','--no-first-run']
  });
  const failures = [];
  const languages = ['en','zh-CN','ko','fr','ja','it','de'];
  const labels = new Set(), hints = new Set(), disclosures = new Set();
  async function run(input, verify) {
    const page = await browser.newPage({offline:true, viewport:{width:1200,height:800}});
    page.setDefaultTimeout(5000);
    page.on('pageerror', e => failures.push(e.message));
    page.on('request', r => { if (/^https?:/.test(r.url())) failures.push(r.url()); });
    try {
      await page.addInitScript(fixture,input);
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/community.html')).href);
      await verify(page);
      assert.deepEqual(await page.evaluate(() => window.unexpected), []);
    } finally {
      await page.close();
    }
  }
  async function settings(page) {
    await page.click('#nav button:last-child:enabled');
    await page.waitForSelector('dialog[open] .ipfs-manual');
  }
  async function save(page) {
    await page.click('dialog[open] button.primary');
    await page.waitForSelector('dialog[open]',{state:'detached'});
    return page.evaluate(() => saved.at(-1));
  }
  const box = page => page.locator('input[aria-describedby="public-image-sharing-help"]');
  try {
    for (const language of languages) {
      await run({language,gate:true}, async page => {
        await page.waitForSelector('#gate-text');
        const text = await page.locator('#gate-text').innerText();
        assert(text.includes('IPFS') && text.includes('CID'));
        assert.equal(await page.locator('dialog[open]').count(),0);
        if (language === 'en') assert.match(text,/temporarily shares images from recent public posts/);
        disclosures.add(text.slice(text.indexOf('IPFS')));
      });
      await run({language,preference:true,auto:true},async page => {
        await settings(page);
        const share = box(page);
        assert(await share.isChecked() && await share.isEnabled());
        const label = await share.locator('..').innerText();
        const hint = await page.locator('#public-image-sharing-help').innerText();
        assert(label.includes('IPFS') && hint.length > 30);
        labels.add(label); hints.add(hint);
        if (language !== 'en') return;
        assert.match(hint,/does not pin images or share private attachments/);
        const downloads = page.getByLabel('Allow automatic image downloads via the active IPFS node or gateway');
        await downloads.uncheck();
        assert(await share.isDisabled() && await share.isChecked());
        const first = await save(page);
        assert.equal(first.auto_media,false);
        assert.equal(first.auto_share_public,true);
        await settings(page);
        assert(await share.isDisabled() && await share.isChecked());
        await downloads.check();
        await share.uncheck();
        await downloads.uncheck();
        assert(await share.isDisabled() && !await share.isChecked());
        await downloads.check();
        const next = await save(page);
        assert.equal(next.auto_media,true);
        assert.equal(next.auto_share_public,false);
        await settings(page);
        assert(await share.isEnabled() && !await share.isChecked());
        await share.check();
        assert.equal((await save(page)).auto_share_public,true);
      });
    }
    assert.equal(labels.size,languages.length);
    assert.equal(hints.size,languages.length);
    assert.equal(disclosures.size,languages.length);
    await run({language:'en',gate:false}, async page => {
      await page.waitForSelector('#gate-text');
      const text = await page.locator('#gate-text').innerText();
      assert.match(text,/Desktop IPFS can share pinned images/);
      assert.doesNotMatch(text,/temporarily shares images/);
    });
    for (const preference of [undefined,null,'true']) {
      await run({language:'en',auto:true,preference},async page => {
        await settings(page);
        assert.equal(await box(page).count(),0);
        assert.equal(await page.locator('#public-image-sharing-help').count(),0);
        assert(!Object.hasOwn(await save(page),'auto_share_public'));
      });
    }
    assert.deepEqual(failures,[]);
    console.log('PASS · Community public image sharing, 7 languages, saved preference, automatic download dependency and legacy IPC.');
  } finally {
    await browser.close();
  }
})().catch(err => { console.error(err); process.exitCode=1; });
