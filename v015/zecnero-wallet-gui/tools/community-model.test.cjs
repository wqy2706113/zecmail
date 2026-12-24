'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
require('../ui/js/community-model.js');
const { build } = globalThis.CommunityModel;
const now = 1700000000;
function event(id, kind, author, target = '', text = '', age = 0) {
  return { id, kind, author, target, text, seq: Number(id), media: [], created: now - age };
}
function view(events, config = {}) {
  return build({ events, me: 'a', blocked: [], reports: [], filters: [], personalized: true, ...config }, now);
}

test('oldest uses inclusion height even for backdated events and leaves latest intact', () => {
  const id = 'abcd1234'.repeat(8);
  const v = view([event('2','post','a','','backdated',30), event('3','post','b','','first',10),
    {...event('4','post','c','','later'),id}, event('5','post','a','','pending',90)],
    {chain:true,chain_ids:['2','3',id],chain_pending:['5'],chain_heights:{'2':9,'3':5,[id]:7}});
  assert.deepEqual(v.rank('oldest').map(p=>p.id),['3',id,'2','5']);
  assert.equal(v.rank('latest')[0].id,id);
  assert.equal(v.search('ABCD1234').results[0].id,id);
  assert.equal(v.search(id).results[0].id,id);
});

test('chain feed isolates historical relay activity and distinguishes pending posts', () => {
  const log = [
    event('1', 'post', 'b'), event('2', 'post', 'b'), event('3', 'post', 'a'),
    event('4', 'reaction', 'c', '2'), event('5', 'reaction', 'a', '2'),
    event('6', 'follow', 'c', 'a'), event('7', 'follow', 'a', 'b')
  ];
  const v = view(log, { chain: true, chain_ids: ['2', '5', '7'], chain_pending: ['3'] });
  assert.deepEqual([...v.posts.keys()], ['2', '3']);
  assert.equal(v.stats.get('2').likes.size, 1);
  assert.equal(v.confirmed.has('3'), false);
  assert.ok(v.pending.has('3'));
  assert.ok(v.mine.has('b'));
  assert.equal(v.notifications.length, 0);
  assert.equal(view(log, { chain: true }).posts.size, 0);
  assert.equal(view(log).posts.size, 3);
});

test('on-chain fee review rejects changed drafts, identities, media, fees and network', () => {
  const { previewFee } = globalThis.CommunityModel;
  const who = { chain: true, me: 'a', network: 'regtest' };
  const media = [{ cid: 'cid', thumb: 'thumb', width: 20, height: 10 }];
  const draft = { kind: 'reply', text: '社区', target: 'post', media };
  const signed = { ...draft, author: 'a', network: 'regtest' };
  const quote = { id: 'p', network: 'regtest', parts: 2, fee: 15000, event: signed };
  assert.equal(previewFee(who, draft, quote), '0.00015000 ZMR');
  assert.equal(previewFee(who, draft, { ...quote, fee: 123456789 }), '1.23456789 ZMR');
  assert.equal(previewFee(who, draft, { ...quote, fee: 1 }), '0.00000001 ZMR');
  assert.equal(previewFee({ ...who, chain: false }, draft, quote), '');
  for (const change of [{ id: '' }, { network: 'mainnet' }, { parts: 41 }, { parts: 0 },
    { fee: -1 }, { fee: 0 }, { fee: 1.5 }, { fee: 2 ** 53 }, { fee: '15000' }]) {
    assert.equal(previewFee(who, draft, { ...quote, ...change }), '');
  }
  for (const change of [{ kind: 'post' }, { author: 'x' }, { text: 'different' },
    { network: 'mainnet' }, { target: 'x' }, { media: [] }, { media: [{ ...media[0], thumb: 'x' }] },
    { profile: { name: 'x' } }]) {
    assert.equal(previewFee(who, draft, { ...quote, event: { ...signed, ...change } }), '');
  }
  const profile = { name: 'a', bio: 'b', avatar: '', banner: '', mail: '{"b":2,"a":1}', tip: '' };
  const user = { kind: 'profile', profile };
  const review = update => previewFee(who, user, { ...quote, event: {
    ...event('8', 'profile', 'a'), network: 'regtest', profile: { ...profile, ...update }
  } });
  assert.equal(review({ mail: '{"a":1,"b":2}' }), '0.00015000 ZMR');
  assert.equal(review({ mail: '{"a":2,"b":2}' }), '');
  assert.equal(review({ tip: 'unrequested address' }), '');
});

test('likes and follows count distinct authors and support removal without reviving older events', () => {
  const log = [
    event('1', 'post', 'a'), event('2', 'reaction', 'b', '1'), event('3', 'reaction', 'b', '1'),
    event('4', 'follow', 'b', 'a'), event('5', 'follow', 'b', 'a'), event('6', 'delete', 'c', '1')
  ];
  const active = view(log);
  assert.equal(active.stats.get('1').likes.size, 1);
  assert.equal(active.followers.get('a').size, 1);
  assert.deepEqual(active.notifications.map(e => e.id), ['5', '3']);
  const undone = view([...log, event('7', 'delete', 'b', '3'), event('8', 'unfollow', 'b', 'a')]);
  assert.equal(undone.stats.get('1').likes.size, 0);
  assert.equal(undone.followers.has('a'), false);
  assert.deepEqual(undone.notifications, []);
});

test('reply traversal, exact Unicode tags, local filtering, reports and blocks', () => {
  const profile = { ...event('1', 'profile', 'a'), profile: { name: 'Orange', bio: '' } };
  const log = [
    profile, event('2', 'post', 'a', '', '#社区 #社区 #한국 #Rust #RustDev'),
    event('3', 'reply', 'b', '2', 'click bait'), event('4', 'reply', 'c', '3'),
    event('5', 'reply', 'b', '2'), event('6', 'reaction', 'b', '2')
  ];
  const v = view(log);
  assert.deepEqual(v.thread('2').map(e => e.depth), [1, 2, 1]);
  assert.deepEqual(v.search('orange').people, ['a']);
  assert.deepEqual(v.search('#Rus').results, []);
  assert.equal(v.search('#한국').results.length, 1);
  assert.equal(new Map(v.topics).get('#社区'), 1);
  const filtered = view(log, { filters: ['BAIT'], reports: ['5'] });
  assert.deepEqual(filtered.thread('2'), []);
  const blocked = view(log, { blocked: ['b'] });
  assert.equal(blocked.stats.get('2').likes.size, 0);
  assert.deepEqual(blocked.notifications, []);
  assert.equal(view([...log, event('7', 'delete', 'a', '2')]).posts.has('2'), false);
});

test('rolling hot windows, per-author weighting, local recommendations and opt-out', () => {
  const log = [
    event('1', 'post', 'c', '', 'old', 604801),
    event('2', 'post', 'c', '', 'yesterday', 86401),
    event('3', 'post', 'b'), event('4', 'post', 'a'),
    event('5', 'follow', 'a', 'b'), event('6', 'follow', 'b', 'c')
  ];
  const v = view(log);
  assert.deepEqual(v.rank('day').map(e => e.id), ['4', '3']);
  assert.deepEqual(v.rank('week').map(e => e.id), ['4', '3', '2']);
  assert.deepEqual(v.rank('following').map(e => e.id), ['3']);
  assert.deepEqual(v.rank('recommended').map(e => e.id), ['3', '4', '2']);
  assert.deepEqual(v.suggest(), ['c']);
  assert.deepEqual(view(log, { personalized: false }).suggest(), []);
  const ranked = view([...log, event('7', 'reply', 'c', '3'), event('8', 'reply', 'c', '3'),
    event('9', 'reaction', 'b', '3'), event('10', 'repost', 'c', '3')]);
  assert.equal(ranked.scores.get('3'), (1 + 2 + 2 + 3) / (2 ** 1.35));
});
