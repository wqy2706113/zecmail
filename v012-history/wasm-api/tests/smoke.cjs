// Offline dispatch and signer compatibility test. Uses only synthetic notes.
// node tests/smoke.cjs path/to/pkg [path/to/fixture-binary]
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { execFileSync } = require('node:child_process');
const { webcrypto, verify, createPublicKey } = require('node:crypto');
globalThis.crypto ??= webcrypto;
globalThis.self = globalThis;
globalThis.fetch = () => { throw new Error('Offline test must not perform a network request'); };
const pkg = process.argv[2] || path.resolve(__dirname, '../../wasm-core/pkg');
vm.runInThisContext(fs.readFileSync(path.join(pkg, 'zecmail.js'), 'utf8') +
  '\nglobalThis.engine=wasm_bindgen;');
function run(op, payload = {}) {
  const out = JSON.parse(engine.dispatch(JSON.stringify({ ...payload, op })));
  if (!out.ok) throw new Error(out.error);
  return out.result;
}

function fakeBlock(tx, parent) {
  // One transaction. Deliberately synthetic header with no PoW or coinbase.
  const header = Buffer.alloc(141);
  header.writeUInt32LE(4, 0);
  Buffer.from(parent, 'hex').reverse().copy(header, 4);
  Buffer.from(tx.txid, 'hex').reverse().copy(header, 36);
  header.writeUInt32LE(1234567890, 100);
  return header.toString('hex') + '01' + tx.raw;
}

async function smoke() {
  await engine({ module_or_path: fs.readFileSync(path.join(pkg, 'zecmail_bg.wasm')) });
  assert.throws(() => run('view'), /locked/i);
  const { phrase, view } = run('create', { birthday: 201 });
  assert.equal(phrase.split(' ').length, 24);
  assert.equal(view.balance, '0.00000000');
  assert.equal(view.height, null);
  assert.throws(() => run('identity', { alias: '.bad' }), /alias/i);
  const identity = run('identity', { alias: 'web-test' }).identity;
  assert.equal(identity.address, view.address);
  assert.match(identity.fingerprint, /^[0-9a-f]{64}$/);
  const card = JSON.parse(identity.card);
  assert.equal(card.payload.network, 'mainnet');
  const pub = createPublicKey({format:'jwk', key:{
    kty:'OKP',crv:'Ed25519',x:Buffer.from(card.payload.public_key,'hex').toString('base64url')
  }});
  assert.ok(verify(null, Buffer.from('ZecMail Identity Card v1\0' + JSON.stringify(card.payload)),
    pub, Buffer.from(card.signature,'hex')));
  const tip = { chain: 'main', hash: 'ab'.repeat(32), blocks: 200 };
  const tree = { height: 200, hash: tip.hash };
  assert.throws(() => run('init', { hash: '11'.repeat(32), tree }), /checkpoint/);
  run('init', { hash: tip.hash, tree });
  assert.throws(() => run('block', { height: 201, raw: '00' }), /validation/);
  assert.equal(run('view').height, 200);
  const send = { tip, to: view.address, amount: '0.00020000', memo: 'test' };
  assert.throws(() => run('preview', { ...send, amount: '0.00000001' }), /minimum/i);
  assert.throws(() => run('preview', { ...send, memo: '字'.repeat(171) }), /512/);
  assert.throws(() => run('preview', send), /funds/i);
  assert.throws(() => run('preview', { ...send, tip: { ...tip, chain: 'test' } }), /Mainnet/);
  assert.throws(() => run('preview', { ...send, tip: { ...tip, hash: '33'.repeat(32) } }), /sync/i);
  const mail = { tip, to: identity.card, subject: '测试', body: 'Line one\n第二行' };
  assert.throws(() => run('mail_preview', mail), /funds/i);
  assert.throws(() => run('mail_preview', { ...mail, to: identity.card.replace('web-test', 'other') }), /signature/i);
  const saved = run('save');
  run('lock');
  assert.equal(run('unlock', { data: saved }).identity.fingerprint, identity.fingerprint);
  run('lock');
  assert.equal(run('restore', { phrase, birthday: 201 }).address, view.address);
  assert.equal(run('identity', { alias: 'web-test' }).identity.card, identity.card);
  run('lock');
  console.log('OK create, restore, encrypted-store interface, identity and negative cases');
  if (!process.argv[3]) return;
  const data = execFileSync(path.resolve(process.argv[3]), { encoding: 'utf8' }).trim();
  const wallet = run('unlock', { data });
  assert.equal(wallet.spendable, '0.05000000');
  for (const kind of ['send', 'mail']) {
    const own = wallet.address;
    const prepare = () => kind === 'send'
      ? run('preview', { ...send, to: own })
      : run('mail_preview', { ...mail, to: wallet.identity.card });
    const old = prepare();
    run('cancel');
    assert.throws(() => run('confirm', { tip, id: old.id, approved: true }), /preview/i);
    const q = prepare();
    assert.equal(q.kind, kind);
    assert.equal(q.to, own);
    if (kind === 'mail') assert.ok(q.parts >= 2);
    assert.throws(() => run('confirm', { tip, id: q.id }), /approval/i);
    const t = Date.now();
    const signed = run('confirm', { tip, id: q.id, approved: true });
    assert.match(signed.txid, /^[0-9a-f]{64}$/);
    assert.match(signed.raw, /^[0-9a-f]+$/);
    assert.equal(signed.expiry, q.expiry);
    assert.equal(run('view').pending.length, 1);
    assert.equal(run('view').spendable, '0.00000000');
    assert.throws(() => run('confirm', { tip, id: q.id, approved: true }), /preview/i);
    const state = run('save');
    run('lock');
    run('unlock', { data: state });
    assert.deepEqual(run('rebroadcast', { tip, txid: signed.txid, approved: true }), signed);
    const tampered = JSON.parse(state);
    tampered.pending[0].raw += '00';
    run('lock');
    run('unlock', {data:JSON.stringify(tampered)});
    assert.throws(() => run('rebroadcast', { tip, txid: signed.txid, approved: true }), /verification/i);
    run('lock');
    run('unlock', { data: state });
    const raw = fakeBlock(signed, tip.hash);
    assert.throws(() => run('block', { height: 201, raw: fakeBlock(signed, 'ff'.repeat(32)) }), /validation/);
    assert.throws(() => run('block', { height: 201, raw: fakeBlock({...signed, txid:'55'.repeat(32)}, tip.hash) }), /validation/);
    assert.equal(run('block', { height: 201, raw }).height, 201);
    const after = run('view');
    assert.equal(after.history[0].txid, signed.txid);
    assert.equal(after.history[0].net, '-' + q.fee);
    assert.equal(after.pending.length, 0);
    if (kind === 'mail') {
      assert.equal(after.inbox.length, 1);
      assert.equal(after.inbox[0].subject, mail.subject);
      assert.equal(after.inbox[0].body, mail.body);
      assert.equal(after.inbox[0].fingerprint, wallet.identity.fingerprint);
    } else {
      assert.equal(after.history[0].memo, send.memo);
    }
    assert.equal(run('rewind').height, 200);
    assert.equal(run('view').pending.length, 1);
    run('lock');
    console.log('OK offline ' + kind + ' proof, signing, pending, read, rewind (' + (Date.now() - t) + ' ms)');
    run('unlock', { data });
  }
  run('lock');
}
smoke().catch(e => { console.error(e.message); process.exitCode = 1; });
