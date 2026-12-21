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
        window.closedCircles = 0;
        window.badCalls = [];
        window.permits = {opened:0,closed:0,loads:0,uploads:0};
        window.relay = {started:0,paused:0,polls:0,offline:false};
        let authorization;
        let active;
        function requireSession(req) {
          if (!active || req.group_session !== active) {
            badCalls.push('stale or missing dialog');
            throw Error('Stale dialog');
          }
        }
        window.addEventListener('zecmail-circles-closed', () => window.closedCircles++);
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
            if (req.op === 'circle_open') {
              if (network !== 'mainnet' || req.network !== network || req.approved !== true) {
                badCalls.push('invalid request for authorization');
                throw Error();
              }
              active = ('f' + String(++permits.opened)).repeat(32);
              if (window.delayGrant) await new Promise(resolve => {window.resumeGrant = resolve;});
              return active;
            }
            if (req.op === 'circle_close') {
              requireSession(req);
              active = undefined;
              permits.closed++;
              return;
            }
            if (req.op === 'private_load' || req.op === 'private_upload') {
              requireSession(req);
              if (req.scope !== 'group' || !req.mainnet_ack || !req.approved || req.network !== 'mainnet') {
                badCalls.push('missing group attachment consent');
                throw Error();
              }
              if (req.op === 'private_load') {
                permits.loads++;
                return {text:'offline file'};
              }
              permits.uploads++;
              return attachment.split('\n')[1];
            }
            if (req.op === 'circle_delivery_start') {
              if (network === 'mainnet') requireSession(req);
              if (req.network !== network || !req.approved || req.mainnet_ack !== (network === 'mainnet')
                || req.origin !== 'https://relay.invalid') throw Error('Bad consent');
              authorization = 'ab'.repeat(32);
              store.delivery = {origin:req.origin,pending:0};
              relay.started++;
              return authorization;
            }
            if (req.op === 'circle_delivery_stop') {
              if (req.delivery_session !== authorization) badCalls.push('Revoked different grant');
              authorization = undefined;
              relay.paused++;
              return;
            }
            if (req.op === 'circle_delivery_sync') {
              if (network === 'mainnet') requireSession(req);
              if (!authorization || req.delivery_session !== authorization || req.network !== network) {
                badCalls.push('Sync out of scope'); throw Error();
              }
              relay.polls++;
              if (relay.offline) throw Error('SECRET');
              if (relay.throttled) return {limited:true,failed:true,delivery:structuredClone(store.delivery)};
              store.delivery.pending = 0;
              const incoming = relay.incoming;
              if (incoming) {
                store.groups[0].messages.push(receive(incoming));
                relay.incoming = '';
              }
              return {delivery:structuredClone(store.delivery),view:incoming ? structuredClone(store) : null};
            }
            if (req.op === 'circle') {
              if (network === 'mainnet') requireSession(req);
              if (req.network !== network || req.approved !== (network === 'mainnet')) {
                window.badCalls.push('network or consent mismatch');
                throw Error('Network or consent mismatch');
              }
              const next = run(req.action);
              if (authorization && req.action.kind === 'send') {
                if (req.delivery_session !== authorization) badCalls.push('Queue without grant');
                next.queued = true;
                next.delivery.pending = ++store.delivery.pending;
              }
              return next;
            }
          }
          window.badCalls.push(cmd + '/' + req.op);
          throw Error('Unexpected IPC ' + cmd + '/' + req.op);
        }}};
      }, {network,lang});
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/community.html')).href);
      await page.locator('#circles-open').click();
      await page.locator('.ci-warning').waitFor();
      return page;
    }
    const main = await session('mainnet', 'zh-CN', true);
    const mainControl = s => main.locator(s);
    assert.match(await mainControl('.ci-warning').innerText(), /MAINNET[\s\S]*手动交付[\s\S]*不会自动送达/);
    assert.equal(await mainControl('.ci-root').count(), 0);
    assert.ok(await mainControl('.ci-enable').isDisabled());
    assert.ok(await mainControl('.ci-modal').evaluate(e => e.scrollWidth <= e.clientWidth + 1));
    await mainControl('.ci-opt-in input').check();
    await mainControl('.ci-enable').evaluate(node => node.click());
    assert.deepEqual(await main.evaluate(() => calls), []);
    assert.equal(await main.evaluate(() => permits.opened),0);
    await mainControl('.ci-cancel-open').click();
    await main.waitForFunction(() => closedCircles === 1);
    await mainControl('#circles-open').click();
    assert.ok(await mainControl('.ci-enable').isDisabled());
    assert.deepEqual(await main.evaluate(() => calls), []);
    await mainControl('.ci-opt-in input').check();
    await mainControl('.ci-enable').click();
    await mainControl('.ci-card').waitFor();
    assert.deepEqual(await main.evaluate(() => calls), [{kind:'list'}]);
    assert.equal(await mainControl('.ci-price').count(), 0);
    await mainControl('.ci-new summary').click();
    await mainControl('.ci-new input').first().fill('模拟讨论组');
    await mainControl('.ci-create').click();
    await mainControl('.ci-messages').click();
    const acceptFile = async () => {
      await mainControl('.za-consent .za-ack input').check();
      await mainControl('.za-consent .zmd-accept').click();
    };
    await mainControl('.ci-message .za-fetch').click();
    await acceptFile();
    await main.getByText('offline file').waitFor();
    await mainControl('.ci-compose textarea').fill('local-only test');
    await mainControl('.ci-compose input[type=file]').setInputFiles({
      name:'local.txt',mimeType:'text/plain',buffer:Buffer.from('synthetic group attachment')
    });
    await acceptFile();
    await mainControl('.ci-compose .za-remove').waitFor();
    assert.deepEqual(await main.evaluate(() => permits),{opened:1,closed:0,loads:1,uploads:1});
    assert.doesNotMatch(await main.evaluate(() => document.body.innerHTML + JSON.stringify(localStorage) +
      JSON.stringify(sessionStorage) + JSON.stringify(calls)),/(?:f1){32}/);
    await mainControl('.ci-send').click();
    assert.equal(await mainControl('.ci-output textarea').inputValue(), 'ciphertext');
    assert.match(await mainControl('.ci-info').innerText(), /手动交付/);
    assert.deepEqual(await main.evaluate(() => calls.map(c => c.kind)), ['list','create','send']);
    await mainControl('.ci-modal .dismiss').click();
    await main.waitForFunction(() => closedCircles === 2);
    assert.equal(await main.evaluate(() => permits.closed),1);
    await mainControl('#circles-open').click();
    assert.ok(await mainControl('.ci-enable').isDisabled());
    await mainControl('.ci-opt-in input').check();
    await mainControl('.ci-enable').click();
    await mainControl('.ci-message strong').waitFor();
    const retained = await mainControl('.ci-compose textarea').elementHandle();
    await retained.fill('unsent local fixture');
    await main.evaluate(() => window.dispatchEvent(new Event('zecmail-session-unavailable')));
    await main.waitForFunction(() => closedCircles === 3 && !document.querySelector('.ci-modal[open]'));
    assert.equal(await retained.evaluate(el => el.value), '');
    assert.deepEqual(await main.evaluate(() => permits),{opened:2,closed:2,loads:1,uploads:1});
    // A grant arriving after dismissal is immediately revoked, never used.
    await main.evaluate(() => { window.delayGrant = true; });
    await mainControl('#circles-open').click();
    await mainControl('.ci-opt-in input').check();
    await mainControl('.ci-enable').click();
    await main.waitForFunction(() => typeof resumeGrant === 'function');
    await mainControl('.ci-modal .dismiss').click();
    await main.waitForFunction(() => closedCircles === 4);
    await main.evaluate(() => resumeGrant());
    await main.waitForFunction(() => permits.closed === 3);
    await main.evaluate(() => ZCircles.open('unsupported'));
    assert.match(await mainControl('.ci-warning').innerText(), /网络无法识别/);
    assert.equal(await mainControl('.ci-root,.ci-enable').count(), 0);
    assert.deepEqual(await main.evaluate(() => calls.map(c => c.kind)), ['list','create','send','list']);
    assert.deepEqual(await main.evaluate(() => badCalls), []);
    await main.close();
    const auto = await session('mainnet', 'zh-CN', true);
    const item = query => auto.locator(query);
    await item('.ci-opt-in input').check();
    await item('.ci-enable').click();
    await item('.ci-new summary').click();
    await item('.ci-new input').first().fill('Offline test');
    await item('.ci-create').click();
    await item('.ci-messages').click();
    await item('.ci-delivery summary').click();
    await item('.ci-endpoint').fill('https://relay.invalid');
    assert.ok(await item('.ci-start').isDisabled());
    await item('.ci-delivery input[type=checkbox]').check();
    await item('.ci-start').evaluate(el => el.click());
    assert.equal(await auto.evaluate(() => relay.started),0);
    await item('.ci-start').click();
    await auto.waitForFunction(() => relay.polls > 0);
    assert.equal(await item('.ci-send').innerText(),'加密并发送');
    assert.ok(await item('.ci-modal').evaluate(e => e.scrollWidth <= e.clientWidth + 1));
    await auto.evaluate(() => {relay.offline=true;});
    await item('.ci-compose textarea').fill('offline message');
    await item('.ci-send').click();
    await auto.waitForFunction(() => document.querySelector('.ci-status').textContent.includes('重试'));
    assert.match(await item('.ci-delivery summary').innerText(),/排队 1/);
    assert.ok(await item('.ci-output').isHidden());
    await item('.ci-compose textarea').fill('unsent draft');
    await auto.evaluate(() => {relay.offline=false;relay.incoming='encrypted reply';});
    await item('.ci-retry').click();
    await auto.getByText('encrypted reply').waitFor();
    assert.equal(await item('.ci-compose textarea').inputValue(),'unsent draft');
    assert.match(await item('.ci-delivery summary').innerText(),/排队 0/);
    assert.doesNotMatch(await auto.evaluate(() => document.body.innerHTML + JSON.stringify(localStorage)
      + JSON.stringify(sessionStorage)),/(?:ab){32}|SECRET/);
    await item('.ci-stop').click();
    assert.equal(await item('.ci-send').innerText(),'加密消息');
    assert.equal(await auto.evaluate(() => relay.paused),1);
    await item('.ci-delivery input[type=checkbox]').check();
    await item('.ci-start').click();
    await auto.waitForFunction(() => relay.started===2);
    await auto.evaluate(() => {relay.throttled=true;window.dispatchEvent(new Event('online'));});
    await auto.waitForFunction(() => document.querySelector('.ci-status').textContent.includes('一分钟'));
    assert.equal(await item('.ci-retry').isDisabled(),true);
    const count=await auto.evaluate(() => relay.polls);
    await auto.evaluate(() => window.dispatchEvent(new Event('online')));
    await auto.evaluate(() => new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
    assert.equal(await auto.evaluate(() => relay.polls),count);
    await item('.ci-modal .dismiss').click();
    await auto.waitForFunction(() => relay.paused===2 && permits.closed===1);
    assert.deepEqual(await auto.evaluate(() => badCalls),[]);
    await auto.close();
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
    assert.ok(await find('.ci-output').isHidden());
    assert.equal(await out(), '');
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
    assert.deepEqual(await page.evaluate(() => badCalls), []);
    await page.close();
    const small = await session('testnet','ko', true);
    assert.match(await small.locator('.ci-warning').innerText(), /실험/);
    await small.locator('.ci-new summary').click();
    await small.locator('.ci-new input').first().fill('한국어');
    await small.locator('.ci-create').click();
    await small.locator('.ci-messages').click();
    assert.ok(await small.locator('.ci-modal').evaluate(e => e.scrollWidth <= e.clientWidth + 1));
    assert.deepEqual(await small.evaluate(() => badCalls), []);
    assert.deepEqual(errors, []);
    console.log('PASS circles UI: per-dialog mainnet and relay consent, offline queue, retry, inbound refresh, draft preservation, stop, network isolation, lock cleanup, manual delivery, en/zh/ko, narrow layout, approvals, membership, replies, Markdown, search, privacy, byte limits and failure recovery (offline mock)');
  } finally { await browser.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
