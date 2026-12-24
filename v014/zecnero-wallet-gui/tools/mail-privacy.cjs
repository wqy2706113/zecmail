// Offline DOM regression: mocked IPC, no real credentials, signing, or network.
const {chromium} = require('playwright');
const {strict: assert} = require('node:assert');
const {pathToFileURL} = require('node:url');
const {resolve} = require('node:path');
(async () => {
  const browser = await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,
    headless:true, args:['--disable-background-networking','--no-first-run']});
  try {
    const page = await browser.newPage({offline:true});
    const errors = [];
    page.setDefaultTimeout(5500);
    page.on('pageerror', err => errors.push(err.message));
    page.on('request', r => {if (/^https?:/.test(r.url())) errors.push('network request');});
    await page.addInitScript(() => {
      const fp='b'.repeat(64), item={sender:'local@zecmail',verified:true,alias:'local',public_key:'a'.repeat(64),
        id:'1'.repeat(32),fingerprint:fp,txid:'2'.repeat(64),reply_address:'nuregtest1example',
        subject:'test',body:'message',height:45,confirmations:4,fragments:3,hpke:true};
      const search = new URLSearchParams(location.search);
      localStorage.setItem('zecmail.ui.locale.v1',search.get('lang'));
      const status = {available:!search.has('main'),exists:true,unlocked:true,failures:0};
      const rows = [];
      window.trace = [];
      window.__TAURI__={core:{invoke:async (cmd, args={})=>{
        const {req} = args;
        if(cmd==='app_state')return {unlocked:true,needsBackup:false};
        if(cmd==='settings_get')return {network:'Regtest',nodeMode:'OwnNode',rpcPort:1234,cookiePath:''};
        if(cmd==='community'&&req.op==='z_cards')return [];
        if(cmd==='community'&&req.op==='z_pulse')return {seconds:0,today:0,online:false};
        if(cmd==='mail_network_status')return {network:'regtest',available:true,peers:2,height:46,synced:true};
        if(cmd==='mail_hpke_status')return {...status};
        if(cmd==='mail_contacts_get')return [{public_key:item.public_key, fingerprint:fp,
          address:item.reply_address, fingerprint_checked:!search.has('untrusted')}];
        if(cmd==='mail_hpke_lock'){status.unlocked=false;return;}
        if(cmd==='mail_hpke_unlock'){status.unlocked=true;return {payload:{version:2},signature:'public'};}
        if(cmd==='mail_inbox_probe')return rows.some(r=>r.target===fp)||!status.unlocked ? [] : [item];
        if(cmd==='mail_blocklist')return rows;
        if(cmd==='mail_block'){
          const i=rows.findIndex(r=>r.target===args.target);
          const block={target:args.target,note:args.note,blocked_at:1735500000};
          if(i<0)rows.push(block);else rows[i]=block;
          return;
        }
        if(cmd==='mail_unblock'){
          window.trace.push(['unblock',args.restore]);
          rows.splice(rows.findIndex(r=>r.target===args.target),1);
          return;
        }
        if(cmd==='mail_send_cancel'){window.trace.push(['cancel',args.id]);return;}
        if(cmd==='mail_fee_probe'||cmd==='mail_send_preview'){
          if (req.reply_fingerprint !== fp) throw Error('Missing reply fingerprint');
          window.trace.push([cmd, req.require_hpke]);
          return {hpke:!window.fakeDowngrade,id:'fixture',network:'Regtest',recipient:'nu1mock',subject:req.subject,
            fee:'0.00015000',amount:'0.00000162',fragment_amount:'0.00000054',total:'0.00015162',bytes:1256,fragments:3,expiry_height:55};
        }
        window.trace.push(['unexpected',cmd]);
        throw Error('unknown command '+cmd);
      }}};
    });
    const goto = (file,query)=>page.goto(pathToFileURL(resolve(__dirname,'../ui/'+file+'.html')).href+'?'+query);
    const wait = selector=>page.locator(selector).first().waitFor();
    for (const locale of ['en','zh-CN','ko']) {
      await goto('mail','lang='+locale);
      await wait('.mail-block-sender');
      await wait('.mp-badges span:nth-child(3)');
      assert.equal(await page.locator('.mp-badges span').count(),3);
      await page.click('.mail-block-sender');
      assert.equal(await page.inputValue('#mp-target'),'b'.repeat(64));
      assert.equal(await page.locator('#mp-target').isEditable(),false);
      const note='<img src=x onerror=alert(1)> 蓝';
      await page.fill('#mp-note',note);
      await page.click('#mp-save');
      await wait('#messages .empty');
      await page.click('#mail-privacy-open');
      await wait('.mp-record bdi');
      assert.equal(await page.textContent('.mp-record bdi'),note);
      assert.equal(await page.locator('.mp-record img').count(),0);
      await page.click('.mp-edit');
      assert.equal(await page.inputValue('#mp-note'),note);
      await page.fill('#mp-note','new private note');
      await page.click('#mp-save');
      await wait('.mp-record bdi:text("new private note")');
      await page.check('#mp-restore-0');
      await page.click('.mp-unblock');
      await page.locator('.mp-record').waitFor({state:'detached'});
      await page.click('.mp-close');
      await page.click('.mail-reply');
      assert(await page.isChecked('#mail-require-hpke'));
      await page.fill('#mail-body','private draft');
      await page.click('#mail-fee-preview');
      await wait('#mail-fee-result:text("HPKE")');
      await page.evaluate(()=>window.fakeDowngrade=true);
      await page.click('#mail-send-prepare');
      await wait('#mail-send-status:text("HPKE")');
      assert.equal(await page.isVisible('#mail-send-panel'),false);
      await page.evaluate(()=>window.fakeDowngrade=false);
      await page.click('#mail-send-prepare');
      await wait('#mail-send-summary:text("HPKE")');
      await page.uncheck('#mail-require-hpke');
      assert.equal(await page.isVisible('#mail-send-panel'),false);
      await page.click('#mail-compose-close');
      await page.click('#mail-hpke-info');
      await page.click('.mp-lock');
      await wait('#messages .empty');
      await page.fill('#mp-password','test-only-mail-password');
      await page.click('#mp-hpke-submit');
      await wait('#mp-card');
      assert.equal((await page.inputValue('#mp-card')).includes('test-only'),false);
      await page.click('.mp-close');
      await wait('.mail-block-sender');
      assert.deepEqual(await page.evaluate(()=>trace),[
        ['unblock',true],['mail_fee_probe',true],['mail_send_preview',true],['cancel','fixture'],
        ['mail_send_preview',true],['cancel','fixture']
      ]);
      await goto('settings','from=wallet&lang='+locale);
      await page.click('#mail-privacy-open');
      await page.fill('#mp-target','f'.repeat(64));
      await page.click('#mp-save');
      await page.click('.mp-unblock');
      await page.locator('.mp-record').waitFor({state:'detached'});
      assert.deepEqual(await page.evaluate(()=>trace),[['unblock',false]]);
      await goto('mail','lang='+locale+'&untrusted=1');
      await wait('.mail-block-sender');
      assert.equal(await page.locator('.mp-badges span').count(),2);
      await goto('mail','lang='+locale+'&main=1');
      await page.click('#mail-privacy-open');
      await page.click('button[data-panel=hpke]');
      await wait('.mp-muted');
      assert.equal(await page.isVisible('#mp-password'),false);
      assert.equal(await page.isVisible('#mail-hpke-info'),false);
      console.log('Mail privacy UI OK', locale);
    }
    assert.deepEqual(errors,[]);
  } finally { await browser.close(); }
})().catch(error=>{console.error(error);process.exitCode=1;});

