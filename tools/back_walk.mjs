// Scripted check: every Back / Cancel path, plus the webview's own
// back/forward inputs, must land on a screen that renders.
//
// Run against a TEST instance only (its own settings folder, WebView2
// profile and a Regtest node), started with remote debugging, e.g.:
//
//   set WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=39223
//   set ZECNERO_GUI_CONFIG_DIR=C:\scratch\cfg
//   set WEBVIEW2_USER_DATA_FOLDER=C:\scratch\wv
//   zecnero-wallet-gui.exe
//
//   node back_walk.mjs 39223 unlocked <passphrase> <regtest address>
//   node back_walk.mjs 39223 welcome            (no wallet file for the network)
//
// Needs Node 22+ (global WebSocket). Exits non-zero on any failure, on any
// uncaught page exception and on any console error.

const [port, mode, pass, addr] = process.argv.slice(2);
const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const ws = new WebSocket(list.find((p) => p.type === 'page').webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));

let seq = 0;
const waiting = new Map();
const problems = [];
ws.onmessage = (m) => {
  const d = JSON.parse(m.data);
  if (d.id && waiting.has(d.id)) { waiting.get(d.id)(d); waiting.delete(d.id); return; }
  if (d.method === 'Runtime.exceptionThrown') problems.push('exception: ' + d.params.exceptionDetails.exception?.description);
  if (d.method === 'Runtime.consoleAPICalled' && d.params.type === 'error') problems.push('console.error: ' + d.params.args.map((a) => a.value ?? a.description).join(' '));
  if (d.method === 'Log.entryAdded' && d.params.entry.level === 'error') problems.push('log: ' + d.params.entry.text);
};
const send = (method, params = {}) => new Promise((r) => { const id = ++seq; waiting.set(id, r); ws.send(JSON.stringify({ id, method, params })); });
await send('Runtime.enable');
await send('Log.enable');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const js = async (expr) => (await send('Runtime.evaluate', { expression: `(async()=>{${expr}})()`, awaitPromise: true, returnByValue: true })).result?.result?.value;

// Waits up to 60 s for the control: buttons stay disabled while a sync runs.
async function click(label) {
  const t0 = Date.now();
  while (Date.now() - t0 < 60000) {
    if (await js(`const b=[...document.querySelectorAll('button')].find(b=>b.textContent.trim().toLowerCase()===${JSON.stringify(label.toLowerCase())}&&!b.disabled); if(!b) return false; b.click(); return true;`)) return true;
    await sleep(250);
  }
  return false;
}
const backBtn = () => js(`const b=document.querySelector('button[aria-label=Back]'); if(!b) return false; b.click(); return true;`);
const setVal = (id, v) => js(`const e=document.getElementById(${JSON.stringify(id)}); e.value=${JSON.stringify(v)}; e.dispatchEvent(new Event('input',{bubbles:true})); return true;`);

// Rendered = the expected page, visible text, and a screen marker present,
// within `ms` (the old bug left index.html blank for as long as a sync ran).
async function expect(name, page, marker, ms = 2500) {
  const t0 = Date.now();
  let last = '';
  while (Date.now() - t0 < ms) {
    last = await js(`return location.pathname+'|'+document.body.innerText.trim().replace(/\\s+/g,' ')`).catch(() => '') || '';
    const [p, text = ''] = last.split('|');
    if (p === '/' + page && text.length > 20 && text.toLowerCase().includes(marker.toLowerCase())) {
      console.log(`ok   ${name}  -> ${page} (${Date.now() - t0} ms)`);
      return;
    }
    await sleep(100);
  }
  problems.push(`${name}: expected ${page} with "${marker}", got ${last.slice(0, 120)}`);
  console.log(`FAIL ${name}  -> ${last.slice(0, 120)}`);
}
async function step(name, action, page, marker, ms) {
  if ((await action()) === false) { problems.push(`${name}: control not found`); console.log(`FAIL ${name} (control not found)`); return; }
  await expect(name, page, marker, ms);
}
async function webviewBack(name, page, marker) {
  const before = await js('return history.length');
  for (const [key, code] of [['ArrowLeft', 37], ['ArrowRight', 39]]) {
    await send('Input.dispatchKeyEvent', { type: 'rawKeyDown', modifiers: 1, key, code: key, windowsVirtualKeyCode: code });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 1, key, code: key, windowsVirtualKeyCode: code });
  }
  for (const k of [['BrowserBack', 166], ['BrowserForward', 167]]) {
    await send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: k[0], code: k[0], windowsVirtualKeyCode: k[1] });
    await send('Input.dispatchKeyEvent', { type: 'keyUp', key: k[0], code: k[0], windowsVirtualKeyCode: k[1] });
  }
  for (const button of ['back', 'forward']) {
    await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: 5, y: 5, button, buttons: 0, clickCount: 1 });
    await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 5, y: 5, button, buttons: 0, clickCount: 1 });
  }
  await sleep(700);
  console.log(`     history.length = ${before}`);
  await expect(name, page, marker);
}

if (mode === 'unlocked') {
  await expect('start', 'unlock.html', 'Unlock your wallet');
  await step('unlock: Node settings -> Back', () => click('Node settings'), 'settings.html', 'Node connection');
  await step('', backBtn, 'unlock.html', 'Unlock your wallet');
  await step('unlock: Back', backBtn, 'unlock.html', 'Unlock your wallet');
  await webviewBack('unlock: Alt+Left/Right, Browser keys, mouse X1/X2', 'unlock.html', 'Unlock your wallet');
  await setVal('pass', pass);
  await step('unlock', () => click('UNLOCK'), 'wallet.html', 'Total balance', 30000);
  await step('wallet: Settings (while syncing)', () => click('Settings'), 'settings.html', 'Node connection');
  await step('settings: Back', backBtn, 'wallet.html', 'Total balance');
  for (const tab of ['Send', 'Receive', 'History', 'Import key']) {
    await step(`wallet: ${tab} tab`, () => click(tab), 'wallet.html', tab === 'Import key' ? 'WIF' : tab);
    await step(`wallet: ${tab} -> Overview`, () => click('Overview'), 'wallet.html', 'Total balance');
  }
  await webviewBack('wallet: Alt+Left/Right, Browser keys, mouse X1/X2', 'wallet.html', 'Total balance');
  await step('wallet: Send tab', () => click('Send'), 'wallet.html', 'Review send');
  await setVal('to', addr);
  await setVal('amt', '0.5');
  await click('Shielded'); // mined coins are shielded first (Mainnet rule)
  await setVal('to', addr);
  await setVal('amt', '0.5');
  await step('send: Review send', () => click('Review send'), 'wallet.html', 'Cancel', 60000);
  await step('send confirm: Cancel', () => click('Cancel'), 'wallet.html', 'Review send');
  await step('wallet: Overview', () => click('Overview'), 'wallet.html', 'Total balance');
  if (await js(`return !![...document.querySelectorAll('button')].find(b=>b.textContent.trim()==='Shield it'&&!b.disabled)`)) {
    await step('overview: Shield it', () => click('Shield it'), 'wallet.html', 'Cancel', 120000);
    await step('shield confirm: Cancel', () => click('Cancel'), 'wallet.html', 'Total balance');
  } else {
    console.log('skip shield confirm: nothing to shield');
  }
  await step('wallet: Settings -> Back again', () => click('Settings'), 'settings.html', 'Node connection');
  await step('', backBtn, 'wallet.html', 'Total balance');
  // Lock waits for a running sync (seconds); the page says "Locking…" meanwhile.
  await step('wallet: Lock wallet', () => click('Lock wallet'), 'unlock.html', 'Unlock your wallet', 90000);
  await setVal('pass', pass);
  await step('unlock again', () => click('UNLOCK'), 'wallet.html', 'Total balance', 30000);
} else if (mode === 'welcome') {
  await expect('start', 'welcome.html', 'Create a new wallet');
  await step('welcome: Node settings', () => click('Node settings'), 'settings.html', 'Node connection');
  await step('settings: Back', backBtn, 'welcome.html', 'Create a new wallet');
  await step('welcome: Create', () => click('Create a new wallet'), 'create.html', 'passphrase');
  await step('create: Back', backBtn, 'welcome.html', 'Create a new wallet');
  await step('welcome: Restore', () => click('Restore from seed'), 'restore.html', 'Restore from seed');
  await step('restore: Back', backBtn, 'welcome.html', 'Create a new wallet');
  await webviewBack('welcome: Alt+Left/Right, Browser keys, mouse X1/X2', 'welcome.html', 'Create a new wallet');
  // Seed and verify: Back discards the unfinished wallet.
  await step('welcome: Create', () => click('Create a new wallet'), 'create.html', 'passphrase');
  await setVal('pass', 'back-walk-test-pass'); await setVal('pass2', 'back-walk-test-pass');
  await step('create: Continue', () => click('Continue'), 'seed.html', 'I wrote them down');
  await step('seed: Back (discard)', backBtn, 'welcome.html', 'Create a new wallet');
  await step('welcome: Create', () => click('Create a new wallet'), 'create.html', 'passphrase');
  await setVal('pass', 'back-walk-test-pass'); await setVal('pass2', 'back-walk-test-pass');
  await step('create: Continue', () => click('Continue'), 'seed.html', 'I wrote them down');
  await js(`document.querySelectorAll('input[type=checkbox]').forEach(c=>{if(!c.checked)c.click()}); return true`);
  await step('seed: I wrote them down', () => click('I wrote them down'), 'verify.html', 'Open my wallet');
  await step('verify: Back (discard)', backBtn, 'welcome.html', 'Create a new wallet');
} else {
  console.error('mode must be "unlocked" or "welcome"');
  process.exit(2);
}

ws.close();
if (problems.length) { console.log('\nPROBLEMS:\n' + problems.join('\n')); process.exit(1); }
console.log('\nall back paths render; no page exceptions or console errors');
process.exit(0);
