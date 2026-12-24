// Isolated, offline browser tests. Every Tauri RPC below uses synthetic data.
const assert = require('node:assert/strict');
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
const file = name => pathToFileURL(resolve(__dirname, '../ui/' + name + '.html')).href;
const cid = 'bafkrei' + 'a'.repeat(52);
const wire = 'ZMD1\n' + [
  '# Title','## 第二章','**bold** *italics* ~~removed~~','> quote','---','1. one\n2. two',
  '- bullet','`inline`','```rust\nlet value = 42; // comment\n```',
  '| a | b |\n|---|---|\n| 1 | 2 |','[Docs](https://example.org/path?x=a&y=b)',
  '![tracking](https://tracker.invalid/t.gif)','![public](ipfs://' + cid + ')',
  '<script>window.scriptExecuted=true</script>','<img src="https://tracker.invalid/x.gif" onerror="alert(1)">'
].join('\n\n');

(async () => {
  const browser = await chromium.launch({channel:process.platform === 'win32' ? 'msedge' : undefined,
    headless:true, args:['--disable-background-networking','--no-first-run']});
  try {
    const page = await browser.newPage({offline:true});
    page.setDefaultTimeout(6000);
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('request', r => { if (/^https?:/i.test(r.url())) errors.push('unexpected external request'); });
    await page.addInitScript(({wire}) => {
      localStorage.setItem('zecmail.ui.locale.v1','en');
      localStorage.setItem('zecmail.community.rules.v1','read');
      const item = {id:'abc',txid:'1'.repeat(64),body:wire,subject:'Markdown',sender:'Test',verified:true,
        height:3,confirmations:21,fragments:2,public_key:'a'.repeat(64),fingerprint:'b'.repeat(64)};
      const me = 'b'.repeat(64), id = 'c'.repeat(64), network = 'regtest';
      const snapshot = {network,me,events:[{id,seq:1,created:1700000000,text:'#ZecMail/frequency\n' + wire,
        author:me,target:'',kind:'post',media:[]}],chain:true,chain_height:200,chain_tip:200,chain_blocks:[],
        chain_ids:[id],chain_pending:[],chain_remaining:0,blocked:[],saved:[],filters:[],relays:[],reports:[],
        auto_media:true,personalized:false,gateway:'http://127.0.0.1:8080',kubo:'http://127.0.0.1:5001'};
      window.ops = [];
      window.__TAURI__ = {core:{invoke:async (cmd,args={}) => {
        const req = args.req || {};
        window.ops.push({cmd,req});
        if (cmd === 'app_state') return {unlocked:true,needsBackup:false,network};
        if (cmd === 'mail_network_status') return {network,height:200,network_height:200,peers:3,available:true,synced:true};
        if (cmd === 'wallet_overview') return {network,shieldedTotal:'0.00 ZMR'};
        if (cmd === 'mail_inbox_probe') return [item];
        if (cmd === 'mail_hpke_status') return {available:true,exists:true,unlocked:true};
        if (cmd === 'mail_contacts_get') return [
          {alias:'test',address:'recipient',fingerprint_checked:true,hpke:true},
          {alias:'legacy',address:'legacy',fingerprint_checked:false,hpke:false}
        ];
        if (cmd === 'mail_fee_probe' || cmd === 'mail_send_preview')
          return {id:'q',network:'Mainnet',subject:req.subject,recipient:req.to,hpke:!!req.require_hpke,fragments:3,fee:'0.00015000',
            bytes:1000,total:'0.00015162',amount:'0.00000162',fragment_amount:'0.00000054',expiry_height:123};
        if (cmd === 'mail_send_cancel') return;
        if (cmd === 'community') {
          if (req.op === 'snapshot') return structuredClone(snapshot);
          if (req.op === 'status') return {exists:true,network:window.testNetwork || network};
          if (req.op === 'private_upload' && req.approved === true) return 'bafkrei' + 'a'.repeat(52) + '.' + '0'.repeat(64);
          if (req.op === 'private_load' && req.approved === true) return {text:'<script>inert output</script>'};
          if (req.op === 'sync') return {sent:0,received:0,errors:[]};
          if (req.op === 'ipfs_status') return {running:false,supported:false};
          if (req.op === 'z_cards') return [];
          if (req.op === 'z_pulse') return {seconds:0,today:0,online:false};
          if (req.op === 'chain_preview') return {id:'price',network,bytes:750,parts:2,fee:15000,total:15000,memo_addresses:['nu1a','nu1b'],
            event:{id:'d'.repeat(64),seq:2,author:me,target:'',created:1700000001,network,...req}};
          if (req.op === 'chain_cancel') return;
          if (req.op === 'load') return 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRdoAAAAASUVORK5CYII=';
        }
        throw Error('Unexpected IPC ' + cmd + '/' + req.op);
      }}};
    },{wire});

    await page.goto(file('mail'));
    const reader = page.locator('.mail-reader .zmd-content');
    await reader.waitFor();
    for (const selector of ['h1','h2','strong','em','del','blockquote','hr','ul','ol','p code',
      'pre .zmd-kw','pre .zmd-num','pre .zmd-comment','table th','table td','details.zmd-source'])
      assert.ok(await reader.locator(selector).count(),selector);
    assert.equal(await reader.locator('img,svg,script,a,iframe,video,style,[src],[href]').count(),0);
    assert.equal(await reader.locator('button.zmd-link').count(),1);
    assert.match(await reader.innerText(),/<script>/);
    assert.equal(await page.evaluate(() => window.scriptExecuted),undefined);
    await reader.locator('button.zmd-link').click();
    assert.equal(await page.locator('dialog.zmd-dialog code').textContent(),'https://example.org/path?x=a&y=b');
    assert.match(await page.locator('dialog.zmd-dialog').innerText(),/IP address/);
    await page.keyboard.press('Escape');
    assert.equal(page.url(),file('mail'));
    console.log('PASS • Local formatting, syntax highlighting, no active HTML or private image requests, external link warning');

    const check = await page.evaluate(async () => {
      const links = ['javascript:alert(1)','data:text/html,a','http://example.org','file:///x','https://user:pass@example.org',
        'https://localhost/','https://127.0.0.1/','https://[::1]/','https://example.org:444/a',
        'https://example.org/%0d%0a','https://example.org/\u202eevil','https://example.org/' + 'a'.repeat(2050)];
      const samples = links.map(url => ZMarkdown.render('ZMD1\n[x](' + url + ')'));
      const nested = ZMarkdown.render('ZMD1\n' + '> '.repeat(20) + 'quote');
      const large = ZMarkdown.render('ZMD1\n' + '**x**'.repeat(5000));
      const legacy = ZMarkdown.render('**old mail**');
      const el = document.createElement('textarea');
      const reserved = ['ZMD1\nword','ZPL1\nword'].every(x => {
        el.value=x;
        return ZMarkdown.render(ZMarkdown.encode(el)).textContent === x;
      });
      const host = document.createElement('div');
      document.body.append(host);
      host.append(...samples, nested, large);
      const until = performance.now() + 5000;
      while (host.querySelector('[data-zmd=pending]') && performance.now() < until)
        await new Promise(resolve => setTimeout(resolve,20));
      const rejected = samples.every(n => n.dataset.zmd === 'formatted' && !n.querySelector('button,a,[href]'));
      host.remove();
      return [rejected,nested.dataset.zmd === 'fallback',large.dataset.zmd === 'limit',
        legacy.textContent === '**old mail**' && !legacy.querySelector('strong'),reserved];
    });
    assert.deepEqual(check,Array(5).fill(true));
    console.log('PASS • Unsafe URL rejection, nesting and length limits, plain-text compatibility and escaped prefixes');

    await page.click('#compose');
    await page.fill('#mail-to','recipient');
    await page.fill('#mail-subject','Subject');
    await page.fill('#mail-body','**你好**');
    await page.click('#compose-panel .zmd-modes button:nth-child(3)');
    await page.waitForSelector('#compose-panel .zmd-preview strong');
    assert.equal(await page.locator('.zmd-preview strong').textContent(),'你好');
    assert.match(await page.locator('#mail-size').innerText(),/^22 bytes/);
    await page.click('#mail-fee-preview');
    await page.waitForFunction(() => document.querySelector('#mail-fee-result').innerText.includes('1000'));
    await page.click('#mail-send-prepare');
    await page.waitForSelector('#mail-send-panel');
    const summary = await page.locator('#mail-send-summary').innerText();
    assert.match(summary,/1000 bytes/);
    assert.match(summary,/Memo fragments: 3/);
    assert.match(summary,/0\.00015000 ZMR/);
    assert.deepEqual(await page.evaluate(() => ops.filter(x => ['mail_fee_probe','mail_send_preview'].includes(x.cmd))
      .map(x => x.req.body)),Array(2).fill('ZMD1\n**你好**'));
    await page.click('#compose-panel .zmd-modes button:first-child');
    await page.waitForFunction(() => ops.some(x => x.cmd === 'mail_send_cancel'));
    assert.equal(await page.isVisible('#mail-send-panel'),false);
    assert.equal(await page.evaluate(() => ops.some(x => x.cmd === 'mail_send_confirm' || x.req.op === 'upload')),false);
    const sample = {name:'note.txt',mimeType:'text/plain',buffer:Buffer.from('synthetic attachment')};
    const add = () => page.setInputFiles('#compose-panel .za-edit input[type=file]',sample);
    const putCount = () => page.evaluate(() => ops.filter(x => x.req.op === 'private_upload').length);
    await page.evaluate(() => { window.testNetwork = 'mainnet'; });
    await add();
    await page.getByText('Enable HPKE for this Mainnet wallet session first.').waitFor();
    await page.evaluate(() => { window.testNetwork = 'regtest'; });
    await page.fill('#mail-to','legacy');
    await add();
    await page.getByText('Choose a contact with a verified HPKE card.').waitFor();
    await page.fill('#mail-to','recipient');
    await add();
    await page.locator('dialog.za-consent[open]').waitFor();
    await page.keyboard.press('Escape');
    await page.waitForSelector('.za-attach:enabled');
    assert.equal(await putCount(),0);
    await add();
    await page.click('dialog.za-consent button.zmd-accept');
    await page.waitForSelector('.za-remove');
    assert.equal(await putCount(),1);
    assert.equal(await page.isChecked('#mail-require-hpke'),true);
    await page.click('#mail-send-prepare');
    await page.waitForSelector('#mail-send-panel');
    const request = await page.evaluate(() => ops.filter(x => x.cmd === 'mail_send_preview').at(-1).req);
    assert.equal(request.require_hpke,true);
    assert.equal(request.body,'ZATT1\n' + cid + '.' + '0'.repeat(64) + '\n**你好**');
    assert.doesNotMatch(await page.locator('body').textContent(),/0{64}/);
    const views = await page.evaluate(body => {
      const group = ZMarkdown.render(body, {private:true,group:true});
      const mail = ZMarkdown.render(body, {private:true,hpke:true});
      const rejected = ZMarkdown.render(body, {private:true,hpke:false});
      const publicPost = ZMarkdown.render(body, {private:false});
      document.body.append(group);
      return [!!group.querySelector('.za-fetch'),!!mail.querySelector('.za-fetch'),!rejected.querySelector('button'),
        !publicPost.querySelector('button'),ZMarkdown.plain(body) === '**你好**',
        ![mail,group,rejected,publicPost].some(el => el.textContent.includes('0'.repeat(64)))];
    },request.body);
    assert.deepEqual(views,Array(6).fill(true));
    await page.click('.za-fetch');
    assert.equal(await page.locator('dialog.za-consent code').textContent(),cid);
    assert.equal(await page.evaluate(() => ops.some(x => x.req.op === 'private_load')),false);
    await page.click('dialog.za-consent button.zmd-accept');
    await page.waitForSelector('.za-reader pre');
    assert.equal(await page.locator('.za-reader pre').textContent(),'<script>inert output</script>');
    assert.equal(await page.locator('.za-reader script').count(),0);
    await page.fill('#mail-to','other');
    assert.equal(await page.isVisible('#mail-send-panel'),false);
    assert.equal(await page.isVisible('.za-remove'),false);
    assert.equal(await page.evaluate(() => ZMarkdown.encode(document.getElementById('mail-body'))),'**你好**');
    assert.equal(await page.evaluate(() => ops.some(x => x.req.op === 'upload' || x.cmd === 'mail_send_confirm')),false);
    await page.evaluate(() => {
      const root = document.createElement('div');
      root.id = 'group-test';
      const field = document.createElement('textarea');
      root.append(field);
      document.body.append(root);
      ZMarkdown.editor(field,{private:true,group:true});
    });
    const group = page.locator('#group-test');
    await group.locator('.zmd-modes button:nth-child(3)').click();
    await group.locator('textarea').fill('**membership**');
    await group.locator('input[type=file]').setInputFiles(sample);
    await page.click('dialog.za-consent button.zmd-accept');
    await group.locator('.za-remove').waitFor();
    await group.locator('.zmd-preview strong').waitFor();
    assert.equal(await group.locator('textarea').evaluate(field => ZMarkdown.encode(field)),
      'ZATT1\n' + cid + '.' + '0'.repeat(64) + '\nZMD1\n**membership**');
    assert.doesNotMatch(await group.textContent(),/0{64}/);
    await group.locator('textarea').fill('');
    assert.equal(await group.locator('.za-remove').isVisible(),false);
    await group.evaluate(el => el.remove());
    console.log('PASS • Attachment UI consent, HPKE enforcement, group reader, no key in text, changing recipient clears attachment');
    await page.click('#compose-panel .zmd-modes button:nth-child(3)');
    await page.locator('#mail-body').selectText();
    await page.click('#compose-panel .zmd-tools .zmd-italic');
    assert.equal(await page.locator('#mail-body').inputValue(),'***你好***');
    await page.waitForSelector('.zmd-preview em strong');
    await page.evaluate(() => dispatchEvent(new Event('zecmail-session-unavailable')));
    assert.equal(await page.locator('#mail-body').inputValue(),'');
    assert.equal(await page.locator('#compose-panel .zmd-preview').textContent(),'');
    assert.equal(await page.locator('#compose-panel .zmd-modes button:first-child').getAttribute('aria-pressed'),'true');
    console.log('PASS • Mail live preview, UTF-8 length, preview/sign input parity, stale review cancellation');

    await page.goto(file('community'));
    await page.click('#composer .zmd-modes button:last-child');
    await page.fill('#composer textarea',wire.slice(5));
    await page.waitForSelector('#composer .zmd-preview table');
    for (const width of [320,390,720,960,1280]) {
      await page.setViewportSize({width,height:800});
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
      assert.equal(overflow,false,'preview layout at ' + width + 'px');
    }
    await page.click('#composer .zmd-modes button:first-child');
    await page.fill('#composer textarea','');
    await page.click('article .post-toggle');
    const ipfs = page.locator('.post-body button.zmd-link').filter({hasText:'Load IPFS image'});
    await ipfs.waitFor();
    const loads = () => page.evaluate(() => ops.filter(x => x.req.op === 'load').map(x => x.req.cid));
    assert.deepEqual(await loads(),[]);
    await ipfs.click();
    assert.equal(await page.locator('dialog.zmd-dialog code').textContent(),cid);
    await page.keyboard.press('Escape');
    assert.deepEqual(await loads(),[]);
    await ipfs.click();
    await page.click('dialog.zmd-dialog .zmd-accept');
    await page.waitForSelector('dialog.lightbox img');
    assert.deepEqual(await loads(),[cid]);
    await page.keyboard.press('Escape');
    console.log('PASS • Public IPFS requires explicit consent even when regular media autoload is enabled');

    for (const kind of ['post','reply']) {
      if (kind === 'reply') await page.getByRole('button',{name:'Reply',exact:true}).click();
      const editor = page.locator(kind === 'post' ? '#composer .editor' : 'dialog .editor');
      await editor.locator('.zmd-modes button:nth-child(2)').click();
      await editor.locator('textarea').fill('**你好**');
      assert.match(await editor.locator('.controls small').innerText(),/^15 \/ /);
      await editor.locator('.controls > button.primary').click();
      const review = page.locator('dialog:has(.chain-content)');
      await review.waitFor();
      assert.match(await review.innerText(),/Memo parts · 2 · 750 B/);
      assert.match(await review.innerText(),/0\.00015000 ZMR/);
      assert.match(await review.innerText(),/Zecnero network fee/);
      assert.match(await review.innerText(),/Zecmail service fee now\s+0\.00000000 ZMR/);
      assert.match(await review.innerText(),/Total spent now\s+0\.00015000 ZMR/);
      const sent = await page.evaluate(() => ops.filter(x => x.req.op === 'chain_preview').at(-1).req);
      assert.equal(sent.text,(kind === 'post' ? '#ZecMail/frequency\n' : '') + 'ZMD1\n**你好**');
      assert.equal(sent.kind,kind);
      await page.keyboard.press('Escape');
      await review.waitFor({state:'detached'});
      assert.equal(await editor.locator('textarea').inputValue(),'**你好**');
    }
    assert.equal(await page.evaluate(() => ops.some(x => ['upload','chain_confirm'].includes(x.req.op))),false);
    assert.deepEqual(errors,[]);
    console.log('PASS • Board and reply format, exact signed byte/fragments/fee display, no broadcast or external requests');
  } finally { await browser.close(); }
})().catch(e => {console.error(e);process.exitCode=1;});
