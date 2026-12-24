// Offline DOM coverage. The isolated browser receives mock IPC only.
'use strict';
const {chromium}=require('playwright');
const {resolve}=require('node:path');
const {pathToFileURL}=require('node:url');
const assert=require('node:assert/strict');
(async()=>{
  const browser=await chromium.launch({headless:true,channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const page=await browser.newPage({offline:true, viewport:{width:410,height:780}});
    page.setDefaultTimeout(5000);
    const failures=[];
    page.on('pageerror',()=>failures.push('page error'));
    page.on('request',r=>{if(/^https?:/.test(r.url())) failures.push('network')});
    await page.addInitScript(()=>{
      const params=new URLSearchParams(location.search);
      localStorage.setItem('zecmail.ui.locale.v1',params.get('lang')||'en');
      const watchOnly=params.has('mockwatch');
      const hasWallet=!params.has('restore');
      window.calls=[];
      window.__TAURI__={core:{invoke:async(cmd,args={})=>{
        calls.push(cmd);
        if(cmd==='onboard_new') {
          window.chosenScan=args.fromBlock1;
          throw Error('No wallet created. Check your node and retry, or choose to scan from block 1.');
        }
        if(cmd==='app_state')return {hasWallet,unlocked:hasWallet,network:'Regtest',android:params.has('android')};
        if(cmd==='wallet_backup' && params.has('cancel'))throw Error('Export canceled. No copy was saved.');
        if(cmd==='wallet_capabilities')return {watchOnly,incomingOnly:watchOnly,transparent:watchOnly?[]:['address']};
        if(cmd==='wallet_overview')return {network:'Regtest',watchOnly,incomingOnly:watchOnly,hasUnified:true,
          total:'0.00000000 ZMR',shieldedOnly:true,saplingAllowed:false,activity:[],sub:[],
          sync:{ok:true,label:'Synced',detail:''}};
        if(cmd==='community')return {seconds:0,today:0,online:false};
        if(cmd==='receive_unified_address') return {addr:'mock-address',size:1,qr:'1'};
        if(cmd==='wallet_secret' && args.passphrase==='test')return 'mock-disclosure';
        if(cmd==='wallet_backup' && args.passphrase==='test')return 'mock.zmb';
        if(cmd.startsWith('migration_')){
          const r=args.req;
          if(!r.approved || r.network!=='regtest' || r.passphrase!=='test' ||
            r.community_password!=='fixture-community'|| (cmd!=='migration_history' && r.mail_password!=='fixture-mail')){
            throw Error('Check the community password, network and archive.');
          }
          if(cmd==='migration_backup')return 'complete-fixture.zmb';
          if(cmd==='migration_restore'){
            if(args.archive==='encrypted fixture')window.restored=true;
            throw Error('Existing community or group files would be overwritten. Use a fresh profile.');
          }
          if(cmd==='migration_history')return [{id:'f'.repeat(64),name:'Private group',device:'a'.repeat(64),
            messages:Array.from({length:44},(_,i)=>({author:'b'.repeat(64),epoch:7,body:'<img> private row '+i}))}];
        }
        if(cmd==='onboard_reveal' && args.passphrase==='test')return ['test','only'];
        throw Error('mock rejection');
      }}};
    });
    const go=name=>page.goto(pathToFileURL(resolve(__dirname,'../ui',name.split('?')[0])).href+'?'+(name.split('?')[1]||''));
    const auth=async pass=>{
      await page.fill('#password',pass);
      await page.check('#confirm-action');
      await page.click('#perform');
    };
    for(const lang of ['en','zh-CN','ko']){
      await go('vault.html?kind=complete&lang='+lang);
      await page.waitForSelector('#kind:enabled');
      assert.equal(await page.inputValue('#kind'),'complete');
      assert.equal(await page.isDisabled('#perform'),true);
      assert.ok(!await page.evaluate(()=>calls.includes('migration_backup')));
      await go('restore.html?restore&lang='+lang);
      await page.locator('button[onClick="{{complete}}"],button').filter({hasText:/Restore complete backup|恢复完整备份|전체 백업 복원/}).first().click();
      await page.waitForSelector('#kind:enabled');
      assert.equal(await page.inputValue('#kind'),'migrate');
      assert.equal(await page.isDisabled('#perform'),true);
      assert.ok(!await page.evaluate(()=>calls.includes('migration_restore')));
      await go('create.html?restore&lang='+lang);
      assert.equal(await page.isChecked('#scan-all'),false);
      for(const all of [false,true]){
        if(all) await page.check('#scan-all');
        await page.fill('#pass','test-passphrase');
        await page.fill('#pass2','test-passphrase');
        await page.locator('button:not([aria-label])').last().click();
        await page.waitForFunction(all=>window.chosenScan===all,all);
        assert.equal(await page.inputValue('#pass'),'');
        assert.equal(await page.inputValue('#pass2'),'');
      }
      await go('vault.html?lang='+lang);
      await page.selectOption('#kind','seed');
      assert.ok(await page.isDisabled('#perform'));
      await auth('wrong');
      await page.waitForSelector('#status');
      assert.equal(await page.inputValue('#password'),'');
      assert.equal(await page.textContent('#disclosure'),'');
      await auth('test');
      await page.waitForSelector('#reveal');
      assert.equal(await page.textContent('#disclosure'),'mock-disclosure');
      assert.ok(await page.isDisabled('#perform'));
      await page.evaluate(()=>window.dispatchEvent(new Event('blur')));
      assert.equal(await page.textContent('#disclosure'),'');
      await page.selectOption('#kind','backup');
      await auth('test');
      await page.waitForSelector('#saved');
      assert.equal(await page.textContent('#path'),'mock.zmb');
      assert.ok(await page.evaluate(()=>document.body.scrollWidth<=innerWidth+1&&!JSON.stringify(localStorage).includes('mock-disclosure')));
      await page.selectOption('#kind','complete');
      await page.fill('#password','test');
      await page.check('#confirm-action');
      assert.ok(await page.isDisabled('#perform'));
      await page.fill('#community-password','fixture-community');
      await page.fill('#mail-password','fixture-mail');
      await page.locator('#perform').evaluate(b=>b.click());
      assert.ok(await page.evaluate(()=>!calls.includes('migration_backup')));
      await page.click('#perform');
      await page.waitForSelector('#saved');
      assert.equal(await page.textContent('#path'),'complete-fixture.zmb');
      assert.ok(await page.evaluate(()=>Array.from(document.querySelectorAll('input[type=password]')).every(i=>i.value==='')));
      await page.selectOption('#kind','history');
      await page.fill('#community-password','fixture-community');
      await auth('test');
      await page.waitForSelector('#archive-view');
      assert.equal(await page.locator('#archive-messages article').count(),40);
      assert.equal(await page.locator('#archive-messages img').count(),0);
      assert.match(await page.textContent('#archive-messages'),/private row 43/);
      await page.click('#earlier');
      assert.equal(await page.locator('#archive-messages article').count(),4);
      await page.click('#later');
      await page.evaluate(()=>window.dispatchEvent(new Event('blur')));
      assert.equal(await page.locator('#archive-messages article').count(),0);
      assert.ok(await page.evaluate(()=>!/(fixture-community|fixture-mail|private row)/.test(JSON.stringify(localStorage)+JSON.stringify(sessionStorage))));
      await go('vault.html?restore&lang='+lang);
      await page.selectOption('#kind','migrate');
      await page.setInputFiles('#archive',{name:'test.zmb',mimeType:'application/octet-stream',buffer:Buffer.from('encrypted fixture')});
      await page.fill('#community-password','fixture-community');
      await page.fill('#mail-password','fixture-mail');
      await auth('test');
      await page.waitForFunction(()=>window.restored && !document.getElementById('password').disabled);
      assert.ok(await page.isVisible('#status'));
      assert.ok(await page.evaluate(()=>Array.from(document.querySelectorAll('input[type=password]')).every(i=>i.value==='')));
      assert.ok(await page.evaluate(()=>document.body.scrollWidth<=innerWidth+1));
      await go('vault.html?android&lang='+lang);
      await page.selectOption('#kind','backup');
      await auth('test');
      await page.waitForSelector('#saved');
      assert.ok(await page.isHidden('#copy-path'));
      assert.ok(!(await page.textContent('#path')).includes('mock.zmb'));
      await go('vault.html?android&cancel&lang='+lang);
      await page.selectOption('#kind','backup');
      await auth('test');
      await page.waitForSelector('#status');
      await page.waitForFunction(()=>document.querySelector('#password').disabled===false);
      assert.ok(await page.isHidden('#saved'));
      assert.equal(await page.inputValue('#password'),'');
      await go('vault.html?android&restore&lang='+lang);
      await page.waitForSelector('#kind:enabled');
      assert.equal(await page.getAttribute('#archive','accept'),null);
      await go('vault.html?mockwatch=1&lang='+lang);
      await page.waitForSelector('#kind:enabled');
      assert.deepEqual(await page.locator('#kind option').evaluateAll(els=>els.map(el=>el.value)),['backup','uivk']);
      await go('wallet.html?view=assets&mockwatch=1&lang='+lang);
      await page.waitForSelector('#total');
      await page.waitForSelector('.cards-main button');
      assert.equal(await page.locator('#spendable,#shield-btn,#import-btn').count(),0);
      assert.equal(await page.locator('.cards-main button').count(),1);
      await page.click('.cards-main button');
      await page.waitForSelector('#unified-addr');
      assert.equal(await page.locator('#new-uaddr').count(),0);
      assert.ok(await page.evaluate(()=>!calls.includes('receive_address')));
      await go('vault.html?restore=1&lang='+lang);
      await page.waitForSelector('#kind:enabled');
      await auth('test');
      assert.ok(await page.evaluate(()=>!calls.includes('restore_backup')));
      await page.selectOption('#kind','watch');
      await page.fill('#viewing-key','mock-view');
      await page.fill('#confirm','test');
      await auth('test');
      await page.waitForFunction(()=>calls.includes('restore_watch'));
      assert.equal(await page.inputValue('#viewing-key'),'');
      assert.equal(await page.inputValue('#confirm'),'');
      await go('seed.html?lang='+lang);
      await page.waitForSelector('#seed-pass');
      assert.ok(await page.evaluate(()=>!calls.includes('onboard_reveal')));
      await page.fill('#seed-pass','test');
      await page.click('#seed-pass + button');
      await page.waitForFunction(()=>calls.includes('onboard_reveal')&&!document.querySelector('#seed-pass'));
      console.log(lang+' vault/restore/reauth/watch-only passed');
    }
    assert.deepEqual(failures,[]);
  }finally{await browser.close()}
})().catch(err=>{console.error(err);process.exitCode=1});
