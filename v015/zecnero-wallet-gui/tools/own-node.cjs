// Native onboarding and node settings, tested with offline, mocked Tauri IPC.
const {chromium} = require('playwright');
const assert = require('node:assert/strict');
const {pathToFileURL} = require('node:url');
const {resolve} = require('node:path');

(async () => {
  const browser = await chromium.launch({channel: process.platform === 'win32' ? 'msedge' : undefined,
    headless:true, args:['--disable-background-networking','--no-first-run']});
  try {
    for (const [locale, hint, label] of [
      ['en', 'Android', 'Public node'], ['zh-CN', '安卓', '公共节点'], ['ko', 'Android', '공용 노드']
    ]) {
      const page = await browser.newPage({offline:true, viewport:{width:360, height:740}});
      page.setDefaultTimeout(5000);
      const errors = [];
      page.on('pageerror', e => errors.push(e.message));
      page.on('request', r => {if (/^https?:/.test(r.url())) errors.push('unexpected network access');});
      await page.addInitScript(lang => {
        localStorage.setItem('zecmail.ui.locale.v1',lang);
        const networks = [['Mainnet', 'https://rpc.zecnero.org'], ['Testnet', 'https://node.zecnero.org']];
        window.calls = [];
        window.__TAURI__ = {core:{invoke:async (cmd, args={}) => {
          if (cmd === 'settings_get') {
            const network = args.network || 'Mainnet';
            const testnet = network === 'Testnet';
            if(window.mockBuiltIn && !testnet)return {network,networks,managed:true,managedAvailable:true,nodeMode:'OwnNode',rpcPort:8732};
            return {network, networks, nodeMode:testnet ? 'Custom' : 'OwnNode',
              rpcPort:testnet ? 18732 : 8732, customUrl:testnet ? 'https://my-node.example.org' : ''};
          }
          if (cmd === 'app_state')return {nodeRuntime:{phase:'running',blocks:423,peers:7}};
          if (cmd === 'settings_set' && window.mockBuiltIn){window.builtin=args.settings;return;}
          if (cmd === 'settings_set') { window.calls.push(args.settings.nodeMode); return; }
          if (cmd === 'node_test') { window.calls.push('probe'); throw Error('offline'); }
          throw Error('Unexpected IPC command ' + cmd);
        }}};
      }, locale);
      await page.goto(pathToFileURL(resolve(__dirname, '../ui/welcome.html')).href);
      assert.ok((await page.locator('#choose-node').innerText()).includes(hint));
      await page.locator('#choose-node').click();
      await page.locator('#mode-ownnode:enabled[aria-checked="true"]').waitFor();
      assert.equal(await page.locator('#port').inputValue(), '8732');
      const save = () => page.locator('.card-wide button').last().click();
      await save();
      await page.getByText('offline', {exact:true}).waitFor();
      assert.deepEqual(await page.evaluate(() => window.calls), ['OwnNode','probe']);
      assert.equal(await page.locator('#mode-ownnode').getAttribute('aria-checked'), 'true');
      await page.locator('button[aria-pressed]').last().click();
      await page.locator('#mode-custom:enabled[aria-checked="true"]').waitFor();
      assert.equal(await page.locator('#nodeurl').inputValue(), 'https://my-node.example.org');
      await page.locator('button[aria-pressed]').first().click();
      await page.locator('#mode-ownnode:enabled[aria-checked="true"]').waitFor();
      assert.ok((await page.locator('#mode-public').innerText()).includes(label));
      await page.locator('#mode-public').click();
      assert.deepEqual(await page.evaluate(() => window.calls), ['OwnNode','probe']);
      await save();
      await page.getByText('offline', {exact:true}).waitFor();
      assert.deepEqual(await page.evaluate(() => window.calls), ['OwnNode','probe','Public','probe']);
      assert.deepEqual(errors, []);
      await page.evaluate(() => {window.mockBuiltIn=true;});
      await page.locator('button[aria-pressed]').last().click();
      await page.locator('#mode-custom:enabled[aria-checked="true"]').waitFor();
      await page.locator('button[aria-pressed]').first().click();
      await page.locator('#mode-builtin:enabled[aria-checked="true"]').waitFor();
      await page.locator('#full-node-info').filter({hasText:'423'}).waitFor();
      await save();
      await page.waitForFunction(()=>window.builtin?.managed===true && window.builtin.nodeMode==='OwnNode');
      await page.close();
      console.log('PASS', locale, 'loopback, failed connection, saved custom URL and explicit public choice');
    }
  } finally { await browser.close(); }
})().catch(error => {console.error(error); process.exitCode = 1;});
