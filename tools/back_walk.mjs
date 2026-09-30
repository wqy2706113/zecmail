// Scripted check: every Back / Cancel path, every tab -> Settings -> Back,
// and the webview's own back/forward inputs must land on a screen that
// renders, quickly, while the window stays responsive. Run it once while the
// wallet is scanning and once when it is idle.
//
// Run against a TEST instance only (its own settings folder, WebView2
// profile and wallet folder), started with remote debugging, e.g.:
//
//   set WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=39223
//   set ZECNERO_GUI_CONFIG_DIR=C:\scratch\cfg
//   set ZECNERO_GUI_WALLET_DIR=C:\scratch\wallets
//   set WEBVIEW2_USER_DATA_FOLDER=C:\scratch\wv
//   set ZECNERO_GUI_PUBLIC_NODE_URL=http://127.0.0.1:38800   (optional: a local gateway)
//   zecnero-wallet-gui.exe
//
//   node back_walk.mjs 39223 welcome                          (no wallet file for the network)
//   node back_walk.mjs 39223 restore <passphrase> <24 words>  (restores, then walks mid-scan)
//   node back_walk.mjs 39223 unlocked <passphrase> [send-to address]
//   node back_walk.mjs 39223 tabs [idle|scanning|any]         (wallet already open)
//
// Options: --pid <n> checks with Windows that the GUI process keeps
// responding (Get-Process Responding) after every Back.
//
// Needs Node 22+ (global WebSocket). Exits non-zero on any failure, on any
// uncaught page exception and on any console error.

import { execSync } from 'node:child_process';

const argv = process.argv.slice(2);
const pidAt = argv.indexOf('--pid');
const pid = pidAt >= 0 ? argv.splice(pidAt, 2)[1] : null;
const [port, mode, ...rest] = argv;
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
// A renderer that does not answer within 3 s counts as hung.
const js = async (expr) => {
  const r = await Promise.race([send('Runtime.evaluate', { expression: `(async()=>{${expr}})()`, awaitPromise: true, returnByValue: true }), sleep(3000).then(() => null)]);
  const v = r ? r.result?.result?.value : undefined;
  // A promise rejected during a navigation comes back as {}.
  return v !== null && typeof v === 'object' && !Array.isArray(v) && Object.keys(v).length === 0 ? undefined : v;
};

function responding(name) {
  if (!pid) return;
  let out = '';
  try {
    out = execSync(`powershell.exe -NoProfile -Command "(Get-Process -Id ${pid}).Responding"`, { timeout: 15000 }).toString().trim();
  } catch (e) { out = 'error: ' + e.message; }
  if (out !== 'True') { problems.push(`${name}: window not responding (${out})`); console.log(`FAIL ${name}: window not responding (${out})`); }
}

async function statusText() {
  return (await js(`const s=document.getElementById('sync-label'); return s ? s.textContent.trim() : ''`)) || '';
}

// Waits up to 60 s for the control: buttons stay disabled while an action runs.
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
// within `ms` (the old bug left the window blank for as long as a sync ran).
async function expect(name, page, marker, ms = 2500) {
  const t0 = Date.now();
  let last = '';
  while (Date.now() - t0 < ms) {
    last = String((await js(`return location.pathname+'|'+document.body.innerText.trim().replace(/\\s+/g,' ')`)) || '');
    const [p, text = ''] = last.split('|');
    if (p === '/' + page && text.length > 20 && text.toLowerCase().includes(marker.toLowerCase())) {
      const st = page === 'wallet.html' ? `  [${await statusText()}]` : '';
      console.log(`ok   ${name}  -> ${page} (${Date.now() - t0} ms)${st}`);
      return true;
    }
    await sleep(100);
  }
  problems.push(`${name}: expected ${page} with "${marker}", got ${last.slice(0, 600)}`);
  console.log(`FAIL ${name}  -> ${last.slice(0, 160)}`);
  return false;
}
async function step(name, action, page, marker, ms) {
  if ((await action()) === false) { problems.push(`${name}: control not found`); console.log(`FAIL ${name} (control not found)`); return false; }
  return expect(name, page, marker, ms);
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
  responding(name);
}

const TAB_MARK = { Overview: 'Total balance', Send: 'Review send', Receive: 'Your unified address', History: 'History', 'Import key': 'WIF' };

// Receive shows both addresses (and QRs) at once, from local keys.
async function checkReceive(when) {
  const t0 = Date.now();
  while (Date.now() - t0 < 2000) {
    const r = await js(`const t=[...document.querySelectorAll('div')].find(d=>/^n[m2][1-9A-HJ-NP-Za-km-z]{30,}$/.test(d.textContent.trim())); const z=document.getElementById('sapling-addr'); const u=document.getElementById('unified-addr'); const q=document.querySelectorAll('svg rect').length; return {t: t?t.textContent.trim():'', z: z?z.textContent.trim():'', u: u?u.textContent.trim():'', rects: q}`);
    if (r && r.t && r.z && /^nu(test|regtest)?1/.test(r.u) && r.rects > 100) { console.log(`ok   receive ${when}: ${r.u.slice(0, 14)}…, ${r.t.slice(0, 8)}… and ${r.z.slice(0, 16)}…, QR drawn (${Date.now() - t0} ms)`); return; }
    await sleep(100);
  }
  problems.push(`receive ${when}: addresses or QR missing after 2 s`);
  console.log(`FAIL receive ${when}: addresses or QR missing after 2 s`);
}

// History shows what is known at once (never "Loading…" for long).
async function checkHistory(when) {
  const t0 = Date.now();
  while (Date.now() - t0 < 2000) {
    const txt = (await js(`return document.body.innerText`)) || '';
    if (!txt.includes('Loading')) {
      const note = (await js(`const n=document.getElementById('history-note'); return n?n.textContent.trim():''`)) || '';
      console.log(`ok   history ${when}: shown in ${Date.now() - t0} ms${note ? ' (note: ' + note.slice(0, 70) + '…)' : ''}`);
      return;
    }
    await sleep(100);
  }
  problems.push(`history ${when}: still "Loading" after 2 s`);
  console.log(`FAIL history ${when}: still "Loading" after 2 s`);
}

// Every tab, then Settings from it, then Back; the wallet page must render
// and the window must respond each time.
async function walkTabs(when) {
  for (const tab of ['Overview', 'Send', 'Receive', 'History', 'Import key']) {
    await step(`${when}: ${tab} tab`, () => click(tab), 'wallet.html', TAB_MARK[tab]);
    if (tab === 'Receive') await checkReceive(when);
    if (tab === 'History') await checkHistory(when);
    await step(`${when}: ${tab} -> Settings`, () => click('Settings'), 'settings.html', 'Node connection');
    await step(`${when}: ${tab} -> Settings -> Back`, backBtn, 'wallet.html', 'Total balance');
    responding(`${when}: ${tab} -> Settings -> Back`);
  }
  // Twice in a row, fast: Settings, Back, Settings, Back.
  for (let i = 0; i < 2; i++) {
    await step(`${when}: quick Settings #${i + 1}`, () => click('Settings'), 'settings.html', 'Node connection');
    await step(`${when}: quick Back #${i + 1}`, backBtn, 'wallet.html', 'Total balance');
  }
  responding(`${when}: quick Settings/Back`);
  await webviewBack(`${when}: Alt+Left/Right, Browser keys, mouse X1/X2`, 'wallet.html', 'Total balance');
}

async function waitStatus(re, ms) {
  const t0 = Date.now();
  let s = '';
  while (Date.now() - t0 < ms) { s = await statusText(); if (re.test(s)) return s; await sleep(500); }
  return s;
}

if (mode === 'welcome') {
  await expect('start', 'welcome.html', 'Create a new wallet');
  await step('welcome: Node settings', () => click('Node settings'), 'settings.html', 'Node connection');
  const privacy = await js(`const p=document.getElementById('privacy'); return p?p.textContent:''`);
  if (!/IP address/.test(privacy || '') || !/transparent addresses/.test(privacy || '')) problems.push('settings: privacy paragraph missing');
  await step('settings: Back', backBtn, 'welcome.html', 'Create a new wallet');
  await step('welcome: Create', () => click('Create a new wallet'), 'create.html', 'passphrase');
  await step('create: Back', backBtn, 'welcome.html', 'Create a new wallet');
  await step('welcome: Restore', () => click('Restore from seed'), 'restore.html', 'Restore from seed');
  await step('restore: Back', backBtn, 'welcome.html', 'Create a new wallet');
  await webviewBack('welcome: Alt+Left/Right, Browser keys, mouse X1/X2', 'welcome.html', 'Create a new wallet');
  // Seed and verify: Back discards the unfinished wallet.
  await step('welcome: Create', () => click('Create a new wallet'), 'create.html', 'passphrase');
  await setVal('pass', 'back-walk-test-pass'); await setVal('pass2', 'back-walk-test-pass');
  await step('create: Continue', () => click('Continue'), 'seed.html', 'I wrote them down', 30000);
  await step('seed: Back (discard)', backBtn, 'welcome.html', 'Create a new wallet');
  await step('welcome: Create', () => click('Create a new wallet'), 'create.html', 'passphrase');
  await setVal('pass', 'back-walk-test-pass'); await setVal('pass2', 'back-walk-test-pass');
  await step('create: Continue', () => click('Continue'), 'seed.html', 'I wrote them down', 30000);
  await js(`document.querySelectorAll('input[type=checkbox]').forEach(c=>{if(!c.checked)c.click()}); return true`);
  await step('seed: I wrote them down', () => click('I wrote them down'), 'verify.html', 'Open my wallet');
  await step('verify: Back (discard)', backBtn, 'welcome.html', 'Create a new wallet');
} else if (mode === 'restore') {
  const [pass, ...words] = rest;
  await expect('start', 'welcome.html', 'Create a new wallet');
  await step('welcome: Restore', () => click('Restore from seed'), 'restore.html', 'Restore from seed');
  await setVal('phrase', words.join(' '));
  await setVal('pass', pass); await setVal('pass2', pass);
  // The wallet opens at once; the scan runs in the background.
  await step('restore: Restore wallet', () => click('Restore wallet'), 'wallet.html', 'Total balance', 30000);
  const s = await waitStatus(/Scanning your wallet/, 20000);
  console.log(`     status after restore: ${s}`);
  if (!/Scanning your wallet/.test(s)) problems.push(`restore: expected a scan in progress, status "${s}"`);
  await walkTabs('mid-scan');
  const s2 = await statusText();
  console.log(`     status after the walk: ${s2}`);
  if (!/Scanning your wallet/.test(s2)) console.log('     (the scan finished during the walk)');
} else if (mode === 'tabs') {
  const want = rest[0] || 'any';
  await expect('start', 'wallet.html', 'Total balance', 10000);
  if (want === 'idle') console.log(`     waiting for Synced: ${await waitStatus(/^Synced/, 600000)}`);
  if (want === 'scanning') console.log(`     waiting for a scan: ${await waitStatus(/Scanning your wallet/, 60000)}`);
  await walkTabs(want === 'idle' ? 'idle' : (want === 'scanning' ? 'mid-scan' : 'walk'));
} else if (mode === 'unlocked') {
  const [pass, addr] = rest;
  await expect('start', 'unlock.html', 'Unlock your wallet');
  await step('unlock: Node settings -> Back', () => click('Node settings'), 'settings.html', 'Node connection');
  await step('', backBtn, 'unlock.html', 'Unlock your wallet');
  await step('unlock: Back', backBtn, 'unlock.html', 'Unlock your wallet');
  await webviewBack('unlock: Alt+Left/Right, Browser keys, mouse X1/X2', 'unlock.html', 'Unlock your wallet');
  await setVal('pass', pass);
  await step('unlock', () => click('UNLOCK'), 'wallet.html', 'Total balance', 30000);
  await walkTabs('after unlock');
  if (addr) {
    await step('wallet: Send tab', () => click('Send'), 'wallet.html', 'Review send');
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
  }
  // Lock no longer waits for a sync: it should be quick.
  await step('wallet: Lock wallet', () => click('Lock wallet'), 'unlock.html', 'Unlock your wallet', 10000);
  await setVal('pass', pass);
  await step('unlock again', () => click('UNLOCK'), 'wallet.html', 'Total balance', 30000);
} else {
  console.error('mode must be "welcome", "restore", "tabs" or "unlocked"');
  process.exit(2);
}

ws.close();
if (problems.length) { console.log('\nPROBLEMS:\n' + problems.join('\n')); process.exit(1); }
console.log('\nall paths render; the window kept responding; no page exceptions or console errors');
process.exit(0);
