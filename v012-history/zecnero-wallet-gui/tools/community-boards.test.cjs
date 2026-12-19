'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
require('../ui/js/community-model.js');
const { boards, encodeBoard, decodeBoard, build, previewFee } = globalThis.CommunityModel;
const now = 1700000000;
const event = (id, kind, author, text = '', target = '', age = 0) => Object.freeze({
  id, seq: Number(id), kind, author, text, target, created: now - age, media: []
});
const view = (events, config) => build({
  events, me: 'a', blocked: [], reports: [], filters: [], personalized: true, ...config
}, now);
const ids = rows => rows.map(e => e.id);

test('board header is one exact first line, preserving Unicode, empty captions and legacy text', () => {
  assert.deepEqual(boards, ['frequency', 'deep-web', 'ghost-files', 'cypherpunk', 'midnight']);
  for (const board of boards) {
    for (const text of ['', '深夜🌙\n첫 글', '#ZecMail/frequency\nanother marker']) {
      const signed = encodeBoard(board, text);
      assert.equal(signed, '#ZecMail/' + board + '\n' + text);
      assert.deepEqual(decodeBoard(signed), { board, text });
    }
  }
  for (const text of ['old post', ' #ZecMail/midnight\n', 'user\n#ZecMail/cypherpunk\n',
    '#ZecMail/all\n', '#ZecMail/future\n', '#ZecMail/deep-web', '#ZecMail/midnight\r\n']) {
    assert.deepEqual(decodeBoard(text), { board: 'frequency', text });
  }
  assert.throws(() => encodeBoard('all', 'text'), RangeError);
  assert.throws(() => encodeBoard('midnight\nsecond', 'text'), RangeError);
});

test('a header alone cannot create a blank card, but an image does not need a caption', () => {
  const blank = event('1', 'post', 'a', encodeBoard('midnight', '  '));
  const picture = { ...event('2', 'post', 'a', encodeBoard('midnight', '')), media: [{cid: 'test'}] };
  const v = view([blank, picture]);
  assert.deepEqual(ids(v.rank('latest')), ['2']);
  assert.equal(v.posts.get('2').text, '');
  assert.equal(v.byId.get('1'), blank);
});

test('board projection keeps original signatures and rejects a fee quote for a different board', () => {
  const draft = { kind: 'post', text: encodeBoard('deep-web', 'test') };
  const snapshot = { chain: true, network: 'regtest', me: 'a' };
  const signed = Object.freeze({ ...event('1', 'post', 'a', draft.text), network: snapshot.network });
  const v = view([signed], { ...snapshot, chain_pending: ['1'] });
  assert.equal(v.byId.get('1'), signed);
  assert.equal(v.byId.get('1').text, draft.text);
  assert.equal(v.posts.get('1').text, 'test');
  assert.equal(v.rank('latest', 'deep-web')[0].board, 'deep-web');
  const quote = { id: 'preview', fee: 10000, parts: 1, event: signed, network: 'regtest' };
  assert.equal(previewFee(snapshot, draft, quote), '0.00010000 ZMR');
  const changed = { ...signed, text: encodeBoard('midnight', 'test') };
  assert.equal(previewFee(snapshot, draft, { ...quote, event: changed }), '');
  assert.equal(previewFee(snapshot, draft, { ...quote, event: v.posts.get('1') }), '');
});

test('all five ranking modes, keyword results and topics are scoped, people remain global', () => {
  const v = view([
    event('1', 'post', 'a', '#chat old post'),
    event('2', 'post', 'b', encodeBoard('midnight', 'diary #日记 #日记 #chat')),
    event('3', 'post', 'a', encodeBoard('midnight', 'diary #日记'), '', 86401),
    event('4', 'post', 'b', encodeBoard('midnight', 'diary #old'), '', 604801),
    event('5', 'post', 'c', encodeBoard('ghost-files', 'diary #Ghost')),
    event('6', 'follow', 'a', '', 'b')
  ], { filters: ['ZecMail'] });
  assert.deepEqual(ids(v.rank('latest')), ['5', '2', '1', '3', '4']);
  assert.deepEqual(ids(v.rank('latest', 'frequency')), ['1']);
  assert.deepEqual(ids(v.rank('latest', 'midnight')), ['2', '3', '4']);
  assert.deepEqual(ids(v.rank('following', 'midnight')), ['2', '4']);
  assert.deepEqual(ids(v.rank('day', 'midnight')), ['2']);
  assert.deepEqual(ids(v.rank('week', 'midnight')), ['2', '3']);
  assert.deepEqual(ids(v.rank('recommended', 'midnight')), ['2', '3']);
  assert.deepEqual(v.search('c', 'midnight').people, ['c']);
  assert.deepEqual(ids(v.search('diary', 'ghost-files').results), ['5']);
  assert.deepEqual(ids(v.search('#chat', 'midnight').results), ['2']);
  assert.deepEqual(v.search('#ZecMail').results, []);
  assert.deepEqual(v.search('midnight').results, []);
  assert.deepEqual(v.topicsFor('midnight'), [['#日记', 2], ['#chat', 1]]);
  assert.deepEqual(v.topicsFor('cypherpunk'), []);
  assert.deepEqual(v.topicsFor(), v.topics);
  assert.equal(new Map(v.topics).get('#chat'), 2);
  assert.equal(new Map(v.topics).has('#zecmail'), false);
});

test('replies, quotes and notices inherit the root board even across filtered or late parents', () => {
  const literal = '#ZecMail/deep-web\nliteral reply';
  const log = [
    event('4', 'repost', 'c', 'quote', '3'),
    event('3', 'reply', 'a', 'nested', '2'),
    event('2', 'reply', 'b', literal, '1'),
    event('1', 'post', 'a', encodeBoard('cypherpunk', 'root')),
    event('5', 'reaction', 'b', '', '1')
  ];
  const v = view(log);
  assert.deepEqual(v.thread('1').map(r => r.post.board), ['cypherpunk', 'cypherpunk']);
  assert.equal(v.posts.get('2').text, literal);
  assert.deepEqual(ids(v.rank('latest', 'cypherpunk')), ['4', '1']);
  assert.deepEqual(ids(v.search('nested', 'cypherpunk').results), ['3']);
  assert.deepEqual(v.notifications.map(e => e.board), ['cypherpunk', 'cypherpunk', 'cypherpunk']);
  const hidden = view(log, { filters: ['root'], blocked: ['b'] });
  assert.deepEqual(ids(hidden.rank('latest', 'cypherpunk')), ['4']);
  const partial = view(log, { chain: true, chain_ids: ['2', '3', '4'] });
  assert.equal(partial.posts.get('4').board, 'frequency');
});

test('cyclic graphs fall back safely and deep threads resolve without recursion', () => {
  const cycle = view([event('1', 'reply', 'a', '', '2'), event('2', 'repost', 'b', '', '1')]);
  assert.equal(cycle.posts.get('2').board, 'frequency');
  const rows = Array.from({ length: 11000 }, (_, i) =>
    event(String(i), 'reply', 'a', '', String(i + 1)));
  rows.push(event('11000', 'post', 'b', encodeBoard('ghost-files', 'root')));
  assert.equal(view(rows).posts.get('0').board, 'ghost-files');
});
