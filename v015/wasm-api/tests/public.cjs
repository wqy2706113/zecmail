// Offline public scanner comparison. Supply a directory of binary blocks
// named by height and, optionally, a local native-reader regression reference.
'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createHash, createPublicKey, verify } = require('node:crypto');
const [dir, reference] = process.argv.slice(2);
if (!dir) throw new Error('Pass a directory of public blocks named by height');
const pkg = process.env.ZECMAIL_TEST_PKG||path.resolve(__dirname, '../../wasm-core/pkg');
globalThis.self = globalThis;
globalThis.fetch = () => { throw new Error('Network access in offline test'); };
vm.runInThisContext(fs.readFileSync(path.join(pkg, 'zecmail.js'), 'utf8') +
  '\nglobalThis.scanner=wasm_bindgen;');

const sha = x => createHash('sha256').update(x).digest();
const read = request => JSON.parse(scanner.read_block(JSON.stringify(request)));
const locked = () => assert.match(JSON.parse(scanner.dispatch('{"op":"view"}')).error, /locked/i);

function verifyEvent(e) {
  const p = e.profile;
  const fields = ['ZSOCIAL1', e.version, e.network, e.author, e.created, e.seq, e.kind,
    e.target, e.text, e.media.map(m => [m.cid, m.thumb, m.width, m.height]),
    p && [p.name, p.bio, p.avatar, p.banner, p.mail, p.tip]];
  const digest = sha(JSON.stringify(fields));
  assert.equal(e.id, digest.toString('hex'));
  const key = createPublicKey({ format: 'jwk', key: {
    kty: 'OKP', crv: 'Ed25519', x: Buffer.from(e.author, 'hex').toString('base64url')
  }});
  assert(verify(null, digest, key, Buffer.from(e.signature, 'hex')));
}

async function main() {
  await scanner({module_or_path: fs.readFileSync(path.join(pkg, 'zecmail_bg.wasm'))});
  locked();
  const heights = fs.readdirSync(dir).filter(n => /^[1-9][0-9]*$/.test(n)).map(Number).sort((a,b) => a-b);
  assert(heights.length > 0);
  const actual = new Map();
  const counts = Object.create(null);
  let last;
  let joined = 0;
  for (const height of heights) {
    const bytes = fs.readFileSync(path.join(dir, String(height)));
    const raw = bytes.toString('hex');
    const hash = sha(sha(bytes.subarray(0, 141))).reverse().toString('hex');
    const previous = Buffer.from(bytes.subarray(4, 36)).reverse().toString('hex');
    if (last && height === last.height + 1) {
      assert.equal(previous, last.hash);
      joined++;
    }
    const response = read({height, raw, hash, previous});
    assert(response.ok, 'Block ' + height + ' failed: ' + response.error);
    const result = response.result;
    assert.equal(result.height, height);
    assert.equal(result.hash, hash);
    assert.equal(result.previous, previous);
    assert.equal(result.time, bytes.readUInt32LE(100));
    assert(result.tx_count > 0);
    for (const e of result.events) {
      assert.equal(e.network, 'mainnet');
      assert.equal(e.height, height);
      assert.equal(e.included, result.time);
      assert.match(e.txid, /^[0-9a-f]{64}$/);
      verifyEvent(e);
      actual.set(e.id, e);
      counts[e.kind] = (counts[e.kind] || 0) + 1;
    }
    if (!last) {
      assert.deepEqual(read({height, raw}), response);
      assert(!read({height: height + 1, raw}).ok);
      assert(!read({height, raw, hash: '11'.repeat(32)}).ok);
      assert(!read({height, raw, previous: '11'.repeat(32)}).ok);
      assert(!read({height, raw: raw + '00'}).ok);
      assert(!read({height, raw: raw.slice(0, -4)}).ok);
      assert(!read({height, raw, events: []}).ok);
      const changed = Buffer.from(bytes);
      changed[36] ^= 1;
      assert(!read({height, raw: changed.toString('hex')}).ok);
    }
    last = result;
  }
  if (reference) {
    const expected = JSON.parse(fs.readFileSync(reference, 'utf8')).events;
    assert(expected.length > 0);
    for (const row of expected) {
      const e = actual.get(row.id);
      assert(e, 'Missing native event at ' + row.height);
      for (const field of ['height','author','kind','target','text','created','seq']) {
        assert.equal(e[field], row[field]);
      }
      assert.equal(e.media.length, row.attachments);
    }
    console.log('Matched native reference at heights', expected.map(e => e.height).join(', '));
  }
  locked();
  console.log('OK public WASM scanner', JSON.stringify({blocks: heights.length, joined, counts}));
}
main().catch(e => { console.error(e.message); process.exitCode = 1; });
