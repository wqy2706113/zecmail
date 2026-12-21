// Standalone offline test for the full mailbox DOM, with synthetic IPC responses.
const {chromium}=require('playwright');
const {resolve}=require('node:path');
const {pathToFileURL}=require('node:url');
const assert=require('node:assert/strict');
const {version}=require('../src-tauri/tauri.conf.json');

(async()=>{
  const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const page=await browser.newPage({offline:true});
    const errors=[];
    page.setDefaultTimeout(4500);
    page.on('pageerror',err=>errors.push(err.message));
    page.on('request',r=>{if(/^https?:/.test(r.url()))errors.push('unexpected network request')});
    await page.addInitScript(()=>{
      const key='a'.repeat(64),fp='b'.repeat(64);
      const item={alias:'Luna',sender:'Luna',public_key:key,fingerprint:fp,address:'nuregtest1example',
        verified:true,txid:'8'.repeat(64),subject:'hello',body:'text',height:8,confirmations:3,fragments:1};
      localStorage.setItem('zecmail.ui.locale.v1',new URLSearchParams(location.search).get('lang'));
      window.__TAURI__={core:{invoke:async(cmd,{req}={})=>{
        if(cmd==='community'&&req.op==='z_cards')return [{key,fingerprint:fp,id:'8'.repeat(64),pixels:window.ZPixel.templates[0]}];
        if(cmd==='mail_inbox_probe')return [{...item,id:1},{...item,id:2,verified:false},
          {...item,id:3,fingerprint:'f'.repeat(64)},{...item,id:4,public_key:'c'.repeat(64)}];
        if(cmd==='mail_contacts_get')return [];
        if(cmd==='mail_fee_probe'||cmd==='mail_send_preview')throw Error('Not enough spendable funds: this needs 0.00020000 ZMR including the fee, 0.00010000 ZMR is spendable.');
        if(cmd==='mail_network_status')return {network:'regtest',available:true,peers:2,height:10,synced:true};
        if(cmd==='mail_contact_inspect')return item;
        if(cmd==='app_state')return {unlocked:true,needsBackup:false};
        if(cmd==='community'&&req.op==='z_pulse')return {seconds:0,today:0,online:false};
        throw Error('unexpected operation '+cmd);
      }}};
    });
    for(const locale of ['zh-CN','en','ko']){
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/mail.html')).href+'?lang='+locale);
      await page.locator('.list-sender .zi-verified').waitFor();
      assert.equal(await page.locator('.list-sender').count(),4);
      assert.equal(await page.locator('.list-sender .zi-verified').count(),1);
      assert.equal(await page.locator('.mail-reader .zi-verified').count(),1);
      assert.equal(await page.locator('html').getAttribute('lang'),locale);
      assert.ok((await page.locator('.sidebar footer').innerText()).includes('ZecMail v'+version+' · Masquerade'));
      await page.click('#compose');
      await page.fill('#mail-to','nuregtest1example');
      await page.fill('#mail-subject','mock');
      await page.fill('#mail-body','draft');
      for(const [action,result] of [['#mail-fee-preview','#mail-fee-result'],['#mail-send-prepare','#mail-send-status']]) {
        await page.click(action);
        await page.waitForFunction(id=>document.querySelector(id).textContent.includes('V2'),result);
        const content=await page.locator(result).textContent();
        assert.match(content,({'zh-CN':/锁单保护/,ko:/예약 보호/,en:/protected for V2/})[locale]);
        assert.match(content,/0\.00020000 ZMR/);
        assert.match(content,/0\.00010000 ZMR/);
        assert.equal(await page.locator('#mail-send-panel').isVisible(),false);
        assert.equal(await page.locator('#mail-body').inputValue(),'draft');
        assert.equal(await page.locator(action).isDisabled(),false);
      }
      await page.click('#mail-compose-close');
      await page.click('#contacts-open');
      await page.fill('#contact-card','{}');
      await page.locator('#contact-preview .zi-verified').waitFor();
      const text=await page.locator('#contact-preview').innerText();
      assert(!text.includes('\\n'));
      assert(text.split('\n').length>=9);
      assert(text.includes('\n'+'b'.repeat(64)+'\n'));
      assert(text.includes('\nnuregtest1example\n'));
      await page.evaluate(()=>dispatchEvent(new Event('zecmail-session-unavailable')));
      assert.equal(await page.locator('.zi-verified').count(),0);
      console.log('Mail verification, badge removal and identity preview newlines OK',locale);
    }
    assert.deepEqual(errors,[]);
  } finally {await browser.close()}
})().catch(e=>{ console.error(e);process.exitCode=1; });
