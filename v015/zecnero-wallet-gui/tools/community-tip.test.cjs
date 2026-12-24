// No node, keys or assets. These fixtures exercise the IPC boundary only.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const Tip = require('../ui/js/community-tip.js');

const address = 'nu1' + 'q'.repeat(90);
const txid = 'aa'.repeat(32);
const quote = {
  id: 'preview-1', to: address, amount: '0.01000000 ZMR', fee: '0.00010000 ZMR',
  total: '0.01010000 ZMR', kind: 'shielded', inputs: '0', sweep: false, memo: ''
};
function fixture(results = {}, to = address) {
  const calls = [];
  const api = async (cmd, args) => {
    calls.push([cmd, args]);
    const value = { send_preview: quote, send_cancel: undefined, ...results }[cmd];
    if (value instanceof Error) throw value;
    return value;
  };
  return { tip: new Tip(api, to), calls };
}

test('an explicit approval sends one preview ID exactly once and tracks only its txid', async () => {
  const rows = [{ txid: 'bb'.repeat(32), height: 4, confirmations: 2 }];
  const { tip, calls } = fixture({ send_confirm: txid, wallet_history: { rows } });
  await tip.confirm();
  assert.deepEqual(calls, []);
  await tip.review('0.01');
  assert.equal(tip.state, 'pending');
  assert.deepEqual(calls, [['send_preview', { req: {
    to: address, amount: '0.01', max: false, memo: null, fromShielded: true, tip: true
  } }]]);
  const first = tip.confirm();
  assert.equal(tip.state, 'broadcasting');
  await Promise.all([first, tip.confirm()]);
  assert.equal(tip.state, 'broadcast');
  await tip.refresh();
  assert.equal(tip.state, 'broadcast');
  rows.push({txid, height: null, confirmations: 0});
  await tip.refresh();
  assert.equal(tip.state, 'broadcast');
  rows[1] = {txid, height: 6, confirmations: 1};
  await tip.refresh();
  assert.equal(tip.state, 'confirmed');
  assert.equal(tip.confirmations, 1);
  rows.pop();
  await tip.refresh();
  assert.equal(tip.state, 'unknown');
  assert.deepEqual(calls.slice(1, 2), [['send_confirm', { id: quote.id }]]);
  assert.ok(calls.slice(2).every(([c]) => c === 'wallet_history'));
});

test('insufficient funds including the fee never allow confirmation', async () => {
  const { tip, calls } = fixture({send_preview: new Error(
    'Not enough spendable funds: this needs 0.01010000 ZMR including the fee, 0.01000000 ZMR is spendable.'
  )});
  await assert.rejects(tip.review('0.01'), /including the fee/);
  await tip.confirm();
  assert.equal(tip.state, 'editing');
  assert.equal(calls.length, 1);
});

test('invalid input, a transparent address or Unicode controls do not preview', async () => {
  const { tip, calls } = fixture();
  for (const value of ['0', '0.000', '1e-2', '-1', '0.123456789', '']) {
    await assert.rejects(tip.review(value), /amountError/);
  }
  assert.equal(calls.length, 0);
  for (const to of ['N1' + 'z'.repeat(33), address + '\u202e', '<script>', 'nu1' + 'q'.repeat(1022)]) {
    const other = fixture({}, to);
    await assert.rejects(other.tip.review('0.01'), /Orchard/);
    assert.deepEqual(other.calls, []);
  }
});

test('all network prefixes use the same full profile length bound and reach wallet validation unchanged', async () => {
  for (const prefix of ['nu1', 'nutest1', 'nuregtest1']) {
    const to = prefix.padEnd(1024, 'q');
    const { tip, calls } = fixture({send_preview: new Error('wallet rejected invalid checksum')}, to);
    await assert.rejects(tip.review('0.01'), /checksum/);
    assert.equal(calls[0][1].req.to, to);
  }
});

test('a changed recipient, amount, source or hidden memo invalidates the preview', async () => {
  for (const change of [{to:'other'}, {amount:'0.10000000 ZMR'}, {inputs:'1'}, {memo:'text'}, {sweep:true}]) {
    const { tip, calls } = fixture({send_preview:{...quote, ...change}});
    await assert.rejects(tip.review('0.01'), /mismatch/);
    await tip.confirm();
    assert.deepEqual(calls.map(([c]) => c), ['send_preview', 'send_cancel']);
  }
});

test('cancel consumes the preview, also when closed while waiting', async () => {
  const { tip, calls } = fixture();
  await tip.review('0.01');
  await tip.cancel();
  await tip.confirm();
  assert.deepEqual(calls.slice(1), [['send_cancel', {id: quote.id}]]);
  const late = fixture();
  const waiting = late.tip.review('0.01');
  await late.tip.cancel();
  await assert.rejects(waiting);
  await late.tip.confirm();
  assert.deepEqual(late.calls.slice(1), [['send_cancel', {id: quote.id}]]);
});

test('stale approval is a failure, uncertain broadcasts and timeouts cannot be retried', async () => {
  for (const [message, state] of [
    ['This preview is no longer valid. Review the send again.', 'failed'],
    ['Preview is stale: preview older than 10 minutes; preview again', 'failed'],
    ['The wallet did not answer in time (send_confirm). Try again.', 'unknown'],
    ['Broadcast requires verification. TXID: ' + txid + '. Do not resend before checking wallet history.', 'unknown']
  ]) {
    const { tip, calls } = fixture({send_confirm:new Error(message)});
    await tip.review('0.01');
    await tip.confirm();
    assert.equal(tip.state, state);
    if (message.includes('TXID')) assert.equal(tip.txid, txid);
    await tip.confirm();
    await tip.review('0.01');
    assert.deepEqual(calls.map(([c]) => c), ['send_preview', 'send_confirm']);
  }
});

test('wallet history expansion follows a txid across polling and a pending preview is cancelled before entering Community', async () => {
  const vm = require('node:vm');
  const fs = require('node:fs');
  const source = fs.readFileSync(require.resolve('../ui/js/wallet.js'), 'utf8');
  const called = [];
  let wallet;
  const safety = fs.readFileSync(require.resolve('../ui/js/link-safety.js'), 'utf8');
  vm.runInNewContext(safety + '\n' + source, {
    window: { ZecI18n: {t: s => s, display: s => s}, addEventListener() {} },
    document: {documentElement: {lang: 'en'}},
    badgeFor: () => 'offline',
    DCLogic: class {
      state = {};
      setState(patch) { Object.assign(this.state, patch); }
    },
    mountDC: ({ Component }) => { wallet = new Component(); },
    api: async (cmd, args) => { called.push([cmd, args.id]); },
    go: page => called.push([page])
  });
  wallet.state.history = [{txid, dir: 'out', height: null}];
  assert.match(wallet.renderVals().receiveQrWarning, /full address/);
  const row = wallet.renderVals().history[0];
  assert.equal(row.expanded, false);
  row.toggleId();
  wallet.state.history.unshift({txid:'bb'.repeat(32), dir:'in', height:null});
  const refreshed = wallet.renderVals().history;
  assert.equal(refreshed[0].expanded, false);
  assert.equal(refreshed[1].expanded, true);
  assert.equal(refreshed[1].txid, txid);
  wallet.state.preview = {id:'cancel-me'};
  wallet.state.busy = true;
  const nav = () => wallet.renderVals().tabs.find(tab => tab.label === 'Community').go();
  await nav();
  assert.deepEqual(called, []);
  wallet.state.busy = false;
  await nav();
  assert.deepEqual(called, [['send_cancel', 'cancel-me'], ['community.html']]);
});
