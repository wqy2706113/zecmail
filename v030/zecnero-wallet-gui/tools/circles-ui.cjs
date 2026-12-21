// Offline browser tests for circle controls. Synthetic IPC only; the
// OpenMLS protocol and encrypted storage have separate native tests.
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const assert = require('node:assert/strict');

(async () => {
  const browser = await chromium.launch({channel:process.platform === 'win32' ? 'msedge' : undefined,
    headless:true, args:['--disable-background-networking','--no-first-run']});
  try {
    const errors = [];
    async function session(network, lang, mobile = false) {
      const page = await browser.newPage({offline:true, viewport:mobile ? {width:360, height:750} : {width:1400, height:1000}});
      page.setDefaultTimeout(5500);
      page.on('pageerror', e => errors.push(e.message));
      page.on('request', r => { if (/^https?:/i.test(r.url())) errors.push('Unexpected network request'); });
      await page.addInitScript(({network, lang}) => {
        localStorage.setItem('zecmail.ui.locale.v1',lang);
        localStorage.setItem('zecmail.community.rules.v1','read');
        const me = 'b'.repeat(64), other = 'a'.repeat(64), gid = 'c'.repeat(64);
        const snap = {network,me,events:[],chain:true,chain_height:200,chain_tip:200,chain_blocks:[],
          chain_ids:[],chain_pending:[],chain_remaining:0,blocked:[],saved:[],filters:[],relays:[],reports:[],
          auto_media:true,personalized:false,gateway:'http://127.0.0.1:8080',kubo:'http://127.0.0.1:5001'};
        const invite = {id:'d'.repeat(64), name:'Guest <script>', from:other, group:gid, expires:1799999999};
        const store = {me, groups:[], invites:[], pending:[], output:''};
        const attachment = 'ZATT1\nbafkrei' + 'a'.repeat(52) + '.' + '9'.repeat(64) + '\nZMD1\n**private**';
        const receive = body => ({id:'e'.repeat(64), author:other, body, reply:'', epoch:3});
        const group = {id:gid, name:'G', about:'A', avatar:'🌀', owner:me, invite_all:false, epoch:3,
          muted:false, unread:1, members:[{id:me, role:'owner'}, {id:other, role:'member'}],
          messages:[receive(attachment)]};
        let last = '';
        window.calls = [];
        function run(a) {
          window.calls.push(a);
          const g = store.groups.find(group => group.id === a.group) || store.groups[0];
          store.output = '';
          switch (a.kind) {
            case 'list': break;
            case 'last': store.output = last; break;
            case 'create':
              if (!a.approved) throw Error();
              store.groups.push({...group, name:a.name, avatar:a.avatar, about:a.about, invite_all:a.invite_all});
              break;
            case 'card': store.output = 'join-card'; break;
            case 'invite':
              if (g.owner === me) store.pending.push({id:'inv', group:g.id, who:other, expires:1799999999});
              store.output = g.owner === me ? 'sealed-invite' : 'request';
              break;
            case 'import':
              if (a.packet === 'bad') throw Error('SECRET');
              if (a.packet === 'invite') store.invites.push(invite);
              if (a.packet === 'request') {
                if (!a.approve_request) throw Error(['Approve invitation request?', gid, other, 'f'.repeat(64)].join('\n'));
                store.output = 'sealed-invite';
              }
              if (a.packet === 'join') store.groups.push({...group,id:'z',name:'Guest',owner:other,
                members:[{id:other,role:'owner'}, {id:me,role:'admin'}]});
              if (a.packet === 'long') {
                for (let i=0; i<55; i++) g.messages.push({...receive('test '+i), id:String(i)});
              }
              break;
            case 'answer': store.invites = []; store.output = a.accept ? 'accept' : 'decline'; break;
            case 'revoke': store.pending = []; break;
            case 'role': g.members[1].role = a.admin ? 'admin' : 'member'; store.output = 'role'; break;
            case 'remove': g.members.pop(); store.output = 'remove'; break;
            case 'mute': g.muted = a.value; break;
            case 'read': g.unread = 0; break;
            case 'leave': store.output = 'leave'; break;
            case 'send':
              if (a.body === 'fail') throw Error('SECRET');
              g.messages.push({id:'sent',author:me,epoch:3,body:a.body,reply:a.reply});
              store.output = 'ciphertext';
              break;
            default: throw Error('bad action');
          }
          if (store.output) last = store.output;
          return structuredClone(store);
        }
        window.__TAURI__ = {core:{invoke:async (cmd, args={}) => {
          const req = args.req || {};
          if (cmd === 'app_state') return {unlocked:true,needsBackup:false,network};
          if (cmd === 'mail_network_status') return {network,height:200,network_height:200,peers:3,available:true,synced:true};
          if (cmd === 'wallet_overview') return {network,shieldedTotal:'0.00 ZMR'};
          if (cmd === 'community') {
            if (req.op === 'snapshot') return structuredClone(snap);
            if (req.op === 'status') return {exists:true,network};
            if (req.op === 'sync') return {sent:0,received:0,errors:[]};
            if (req.op === 'ipfs_status') return {running:false,supported:false};
            if (req.op === 'z_cards') return [];
            if (req.op === 'z_pulse') return {seconds:0,today:0,online:false};
            if (req.op === 'circle') return run(req.action);
          }
          throw Error('Unexpected IPC ' + cmd + '/' + req.op);
        }}};
      }, {network,lang});
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/community.html')).href);
      await page.locator('#circles-open').click();
      await page.locator('.ci-warning').waitFor();
      return page;
    }
    const blocked = await session('mainnet', 'zh-CN');
    assert.match(await blocked.locator('.ci-warning').innerText(), /不支持主网/);
    assert.equal(await blocked.locator('.ci-root').count(), 0);
    assert.deepEqual(await blocked.evaluate(() => calls), []);
    await blocked.close();
    const page = await session('regtest', 'en');
    const find = selector => page.locator(selector);
    const click = selector => find(selector).click();
    const submit = async () => {
      const before = await page.evaluate(() => calls.length);
      await click('dialog[open]:not(.ci-modal) button.primary');
      await page.waitForFunction(before => calls.length > before && !document.querySelector('.ci-root').inert, before);
    };
    const out = () => find('.ci-output textarea').inputValue();
    const send = async value => {
      if (!await find('.ci-imports').evaluate(e => e.open)) await click('.ci-imports summary');
      await find('.ci-imports textarea').fill(value);
      await click('.ci-import');
    };
    await click('.ci-card');
    assert.equal(await out(), 'join-card');
    await click('.ci-output button:last-child');
    await click('.ci-last');
    assert.equal(await out(), 'join-card');
    await click('.ci-new summary');
    const fields = find('.ci-new input:not([type=checkbox])');
    await fields.nth(0).fill('测'.repeat(35));
    await click('.ci-create');
    assert.match(await find('.ci-info').innerText(), /80 B/);
    await fields.nth(0).fill('Private <script>');
    await fields.nth(1).fill('🪐');
    await fields.nth(2).fill('Test group');
    await find('.ci-new input[type=checkbox]').check();
    await click('.ci-create');
    assert.deepEqual(await page.evaluate(() => calls.at(-1)), {kind:'create', name:'Private <script>',
      avatar:'🪐', about:'Test group', invite_all:true, approved:true});
    assert.equal(await find('.ci-root script').count(), 0);
    await find('.ci-detail textarea').fill('bad');
    await click('.ci-invite');
    assert.match(await find('.ci-info').innerText(), /Invalid join card/);
    const card = 'ZMC1.' + Buffer.from(JSON.stringify({author:'f'.repeat(64)})).toString('base64url');
    await find('.ci-detail textarea').fill(card);
    await click('.ci-invite');
    await submit();
    assert.equal(await out(), 'sealed-invite');
    await click('.ci-revoke');
    assert.equal(await find('.ci-revoke').count(), 0);
    await click('.ci-role');
    await submit();
    assert.equal(await out(), 'role');
    assert.match(await find('.ci-role').innerText(), /Make member/);
    await click('.ci-remove');
    await submit();
    assert.equal(await out(), 'remove');
    assert.equal(await find('.ci-remove, .ci-leave').count(), 0);
    await send('request');
    assert.match(await find('dialog[open]:not(.ci-modal)').innerText(), /f{64}/);
    await submit();
    assert.equal(await out(), 'sealed-invite');
    assert.equal(await page.evaluate(() => calls.at(-1).approve_request), true);
    await click('.ci-messages');
    assert.equal(await find('.ci-badge').count(),1);
    assert.equal(await find('.ci-message strong').innerText(), 'private');
    assert.doesNotMatch(await find('.ci-detail').innerText(), /99999999|ZATT1/);
    const input = find('.ci-compose textarea');
    await input.fill('fail');
    await click('.ci-send');
    assert.equal(await input.inputValue(), 'fail');
    assert.doesNotMatch(await find('.ci-info').innerText(), /SECRET/);
    await click('.ci-mute');
    assert.equal(await find('.ci-badge').count(),0);
    assert.equal(await input.inputValue(), 'fail');
    await click('.ci-read');
    await click('.ci-reply');
    assert.doesNotMatch(await find('.ci-quote').innerText(), /99999999|ZATT1/);
    await input.fill('测'.repeat(1500));
    assert.equal(await find('.ci-send').isDisabled(), true);
    await find('.ci-compose').getByText('Markdown',{exact:true}).click();
    await input.fill('**reply**');
    await click('.ci-send');
    assert.equal(await out(), 'ciphertext');
    const sent = await page.evaluate(() => calls.at(-1));
    assert.equal(sent.reply,'e'.repeat(64));
    assert.equal(sent.body,'ZMD1\n**reply**');
    await send('long');
    assert.equal(await find('.ci-message').count(),40);
    await click('.ci-older');
    assert.equal(await find('.ci-message').count(),17);
    await click('.ci-newer');
    const search = find('.ci-detail input:not([type])');
    await search.fill('99999999');
    assert.equal(await find('.ci-message').count(),0);
    await search.fill('private');
    assert.equal(await find('.ci-message').count(),1);
    await send('bad');
    assert.match(await find('.ci-info').innerText(), /failed/i);
    assert.doesNotMatch(await find('.ci-modal').innerText(), /SECRET/);
    await send('invite');
    await click('.ci-decline');
    assert.equal(await out(), 'decline');
    await send('invite');
    await click('.ci-accept');
    await submit();
    assert.equal(await out(), 'accept');
    await send('join');
    await find('.ci-group').last().click();
    await click('.ci-members');
    assert.equal(await find('.ci-role, .ci-remove').count(), 0);
    await find('.ci-detail textarea').fill(card);
    await click('.ci-invite');
    await submit();
    assert.equal(await out(), 'request');
    await click('.ci-leave');
    await submit();
    assert.equal(await out(), 'leave');
    await page.close();
    const small = await session('testnet','ko', true);
    assert.match(await small.locator('.ci-warning').innerText(), /실험/);
    await small.locator('.ci-new summary').click();
    await small.locator('.ci-new input').first().fill('한국어');
    await small.locator('.ci-create').click();
    await small.locator('.ci-messages').click();
    assert.ok(await small.locator('.ci-modal').evaluate(e => e.scrollWidth <= e.clientWidth + 1));
    assert.deepEqual(errors, []);
    console.log('PASS circles UI: mainnet guard, en/zh/ko, narrow layout, card/import, approvals, membership, replies, Markdown, search, privacy, byte limits and failure recovery (offline mock)');
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
