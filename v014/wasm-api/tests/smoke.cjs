// Offline dispatch and signer compatibility test. Uses only synthetic notes.
// node tests/smoke.cjs path/to/pkg [path/to/fixture-binary]
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { execFileSync } = require('node:child_process');
const { webcrypto, verify, createPublicKey, createHash } = require('node:crypto');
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

// Synthetic mainnet-format coinbase and transaction root produced by the
// native transaction parser. No real transactions, credentials or network.
const seedBlock = fakeBlock({
  txid:'c81e225837138830621becf8d8653706624686677d0551523d4cdebb5f8f701c',
  raw:'050000800a27a7265a4d520300000000a420000001'+'00'.repeat(32)+
    'ffffffff0302a420ffffffff0100000000000000000151000000'
}, '2cdd0faa97ec6bf4a4fcc2c4f195b219ad8ad0c9a218b0868b8dd2bc7946efd5');
const sha = x => createHash('sha256').update(x).digest();
const tip = {chain:'main',blocks:8356,hash:sha(sha(Buffer.from(seedBlock.slice(0,282),'hex'))).reverse().toString('hex')};
function checked() {
  assert.equal(run('guard_begin').ready,false);
  assert.equal(run('guard_block',{height:8356,raw:seedBlock}).hash,tip.hash);
  assert.equal(run('guard_check',{tip}).ready,true);
}

async function smoke() {
  await engine({ module_or_path: fs.readFileSync(path.join(pkg, 'zecmail_bg.wasm')) });
  assert.throws(() => run('view'), /locked/i);
  const { phrase, view } = run('create', { birthday: 8357 });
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
  const tree = { height: tip.blocks, hash: tip.hash };
  assert.throws(() => run('init', { hash: '11'.repeat(32), tree }), /checkpoint/);
  run('init', { hash: tip.hash, tree });
  assert.throws(() => run('block', { height: 8357, raw: '00' }), /validation/);
  assert.equal(run('view').height, tip.blocks);
  const send = { tip, to: view.address, amount: '0.00020000', memo: 'test' };
  assert.throws(() => run('preview',send),/ZSYNC/);
  assert.throws(() => run('guard_check',{tip}),/ZSYNC/);
  assert.throws(() => run('guard_block',{height:8356,raw:'00'}),/ZSYNC/);
  const wrongParent=Buffer.from(seedBlock,'hex');wrongParent[4]^=1;
  assert.throws(() => run('guard_block',{height:8356,raw:wrongParent.toString('hex')}),/ZSYNC/);
  checked();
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
  assert.equal(run('restore', { phrase, birthday: 8357 }).address, view.address);
  assert.equal(run('identity', { alias: 'web-test' }).identity.card, identity.card);
  run('lock');
  console.log('OK create, restore, encrypted-store interface, identity and negative cases');
  if (!process.argv[3]) return;
  const fixture = JSON.parse(execFileSync(path.resolve(process.argv[3]), { encoding: 'utf8' }));
  Object.assign(fixture.scan.tip,{height:tip.blocks,block_hash:tip.hash});
  fixture.protection={ready:true};
  const data = JSON.stringify(fixture);
  assert.equal(run('unlock',{data}).spendable,'0.00000000');
  assert.throws(()=>run('preview',{...send,to:run('view').address}),/ZSYNC/);
  checked();
  const wallet = run('view');
  assert.equal(wallet.spendable, '0.05000000');
  const aborted=run('preview',{...send,to:wallet.address});
  run('guard_reset');
  assert.throws(()=>run('confirm',{tip,id:aborted.id,approved:true}),/ZSYNC/);
  checked();
  assert.throws(()=>run('confirm',{tip,id:aborted.id,approved:true}),/preview/i);
  run('lock');
  const altered=JSON.parse(data);
  altered.scan.tip.orchard_notes[0].nullifier='33'.repeat(32);
  run('unlock',{data:JSON.stringify(altered)});
  assert.throws(checked,/ZNOTE/);
  assert.equal(run('view').spendable,'0.00000000');
  run('lock');
  run('unlock',{data});
  checked();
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
    const units = value => BigInt(value.replace('.', ''));
    assert.equal(units(q.total), units(q.amount) + units(q.fee));
    if (kind === 'mail') {
      assert.ok(q.parts >= 2);
      assert.equal(units(q.amount), 54n * BigInt(q.parts));
    }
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
    assert.throws(()=>run('rebroadcast', { tip, txid:signed.txid, approved:true }),/ZSYNC/);
    checked();
    assert.deepEqual(run('rebroadcast', { tip, txid: signed.txid, approved: true }), signed);
    const tampered = JSON.parse(state);
    tampered.pending[0].raw += '00';
    run('lock');
    run('unlock', {data:JSON.stringify(tampered)});
    checked();
    assert.throws(() => run('rebroadcast', { tip, txid: signed.txid, approved: true }), /verification/i);
    run('lock');
    run('unlock', { data: state });
    const raw = fakeBlock(signed, tip.hash);
    assert.throws(() => run('block', { height: 8357, raw: fakeBlock(signed, 'ff'.repeat(32)) }), /validation/);
    assert.throws(() => run('block', { height: 8357, raw: fakeBlock({...signed, txid:'55'.repeat(32)}, tip.hash) }), /validation/);
    assert.equal(run('block', { height: 8357, raw }).height, 8357);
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
    assert.equal(run('rewind').height, tip.blocks);
    assert.equal(run('view').protection.ready,false);
    assert.equal(run('view').pending.length, 1);
    run('lock');
    console.log('OK offline ' + kind + ' proof, signing, pending, read, rewind (' + (Date.now() - t) + ' ms)');
    run('unlock', { data });
    checked();
  }
  run('lock');
}
smoke().catch(e => { console.error(e.message); process.exitCode = 1; });
