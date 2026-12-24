/* Synthetic fixtures for the offline test process only. Never added to releases. */
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const {pathToFileURL}=require('node:url');
const {chromium}=require('playwright');
const clean=require('./public.cjs');
const {execFileSync}=require('node:child_process');
const {templates}=require('../zecnero-wallet-gui/ui/js/z-pixel.js');
const id=i=>String(i.toString(16)).padStart(64,'a');
const data={network:'mainnet',chain_tip:123,as_of:'2026-12-19T09:33:00.000Z',secret:'PRIVATE_SPECIAL',
  events:[
    {kind:'profile',author:id(3),id:id(20),profile:{name:'Example',tip:'PRIVATE_SPECIAL'}},
    {kind:'post',author:id(3),id:id(4),text:'#ZecMail/cypherpunk\n#topic </script><img onerror=alert(1)>',created:1675353600},
    {kind:'reply',author:id(2),id:id(5),text:'reply',target:id(4),created:1675353666},
    {kind:'reaction',author:id(2),id:id(6),target:id(4),created:1675353669},
    {kind:'post',author:id(2),id:id(7),text:'PRIVATE_SPECIAL'},
    {kind:'delete',author:id(2),id:id(8),target:id(7)},
    {kind:'post',author:id(2),id:id(9),text:'PRIVATE_SPECIAL',pending:true}
  ],zid:{registry:{
    primary:{[id(3)]:id(1)},
    assets:{[id(1)]:{id:id(1),owner:id(3),pixels:templates[1],offer:{id:id(10),atomic:true,address:'PRIVATE_SPECIAL',price:'12000000'}}},
    trades:[0,1,2].map(n=>({id:id(11+n),asset:id(1),buyer:id(2),seller:id(3),time:1675353600+n*86400,price:String(100000+n*1000)}))
  }}};
const out=process.env.ZECMAIL_TEST_DIR||path.join(__dirname,'test-temp');
const pkg=process.env.ZECMAIL_TEST_PKG||path.join(__dirname,'../wasm-core/pkg');
fs.mkdirSync(out,{recursive:true});
const output=path.join(out,'test.html');
const blank=path.join(out,'blank.html');
execFileSync(process.execPath,[path.join(__dirname,'build.cjs'),'-',blank,pkg]);
const input=path.join(out,'test.json');
fs.writeFileSync(input,JSON.stringify(data));
assert.deepEqual(clean(data),clean(clean(data)));
execFileSync(process.execPath,[path.join(__dirname,'build.cjs'),input,output,pkg]);
const pageText=fs.readFileSync(output,'utf8');
assert.ok(!pageText.includes('PRIVATE_SPECIAL'));
assert.ok(!pageText.includes('</script><img onerror'));
assert.ok(!pageText.includes('demo-'));
(async()=>{
  const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,args:['--disable-background-networking','--no-first-run']});
  try {
    const page=await browser.newPage({offline:true,viewport:{width:1366,height:850}});
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('console',e=>{if(e.type()==='error')errors.push(e.text());});
    await page.route(/^https?:/,r=>{errors.push(r.request().url());r.abort();});
    page.setDefaultTimeout(3200);
    const open=async file=>{await page.goto(pathToFileURL(file).href);assert.deepEqual(errors,[]);};
    const click=selector=>page.locator(selector).first().click();
    async function fits(){
      const overflow=await page.evaluate(()=>Array.from(document.querySelectorAll('body,#app,main,.studio,.toolbar,.rail,.gallery,.market,.zmc-market,.boards,.zp-editor,.dialog-content')).filter(e=>e.scrollWidth>e.clientWidth+2).map(e=>[e.className,e.clientWidth,e.scrollWidth]));
      assert.deepEqual(overflow,[]);
    }
    async function save(selector) {
      const [download]=await Promise.all([page.waitForEvent('download'),click(selector)]);
      return fs.readFileSync(await download.path());
    }
    await open(output);
    await fits();
    assert.equal(await page.locator('.posts .post').count(),1);
    assert.ok((await page.locator('.message').innerText()).includes('</script>'));
    await click('.post-link');
    assert.equal(await page.locator('.thread .post').count(),1);
    await click('.round');
    await page.locator('.search').fill('reply');
    assert.equal(await page.locator('.posts .message').innerText(),'reply');
    await click('#nav-market');await page.waitForSelector('.zmc-canvas');
    assert.equal(await page.locator('.zmc-body .zmc-row').count(),3);
    await click('.zmc-tab');await fits();await click('.asset');await click('.dialog-content .primary');
    await page.waitForSelector('.zp-plane');await fits();
    assert.equal((await save('#export-bin')).toString('hex'),templates[1]);
    const png=await save('#export-png');
    assert.equal(png.readUInt32BE(16),512);
    await page.setInputFiles('input[accept=".bin,.hex,.txt"]',{name:'test.bin',mimeType:'application/octet-stream',buffer:Buffer.from(templates[2],'hex')});
    await page.waitForSelector('#notice');
    assert.equal((await save('#export-bin')).toString('hex'),templates[2]);
    await click('.zp-undo');
    assert.equal((await save('#export-bin')).toString('hex'),templates[1]);
    await click('#language');
    assert.equal(await page.locator('.zp-heading span').textContent(),'Pixel studio');
    for(const width of [320,390,768,850,1199,1500]) {
      await page.setViewportSize({width,height:850});
      for(const [route,selector] of [['studio','.zp-plane'],['community','.post-link'],['market','.zmc-canvas']]) {
        await click('#nav-'+route);await page.waitForSelector(selector);await fits();
        if(width===1500&&route==='studio')await page.screenshot({path:path.join(out,'studio.png')});
      }
    }
    await open(blank);
    await page.waitForSelector('#history-start');
    await page.waitForSelector('#history-public');
    await page.evaluate(()=>localStorage.setItem('ZecMail.PublicHistory.rpc.zecnero.org.v1','yes'));
    await page.reload();
    await page.waitForSelector('#history-start');
    await page.waitForSelector('#history-public');
    await click('#nav-studio');await page.waitForSelector('.zp-plane');
    await click('#nav-market');await page.waitForSelector('.zmc-empty');
    assert.equal(await page.locator('.zmc-preview').count(),0);
    await page.setInputFiles('input[accept=".json,application/json"]',input);
    await page.waitForSelector('.asset');await click('#nav-community');
    await page.waitForSelector('.post-link');
    await page.goto(pathToFileURL(output).href+'#embed/studio');await page.waitForSelector('.zp-plane');
    await fits();assert.equal(await page.locator('.rail').isVisible(),false);
    assert.deepEqual(errors,[]);
    console.log('PASS Offline viewer, CSP, injection safety, privacy, read-only community, chart, gallery, portrait imports/exports, EN/中文, embedded mode, layouts 320–1500.');
  }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
