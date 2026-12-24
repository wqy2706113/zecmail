// Isolated browser fixtures, no network or funds. Only the IPC boundary is stubbed.
const {chromium}=require('playwright'), {resolve}=require('node:path'), {pathToFileURL}=require('node:url'), assert=require('node:assert/strict');
const shots=process.env.ZID_SHOTS;
(async()=>{
 const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,args:['--disable-background-networking','--no-first-run']});
 try {
  const page=await browser.newPage({viewport:{width:1280,height:1380},offline:true});
  page.setDefaultTimeout(5000);
  const errors=[];
  page.on('pageerror',e=>{errors.push(e.message);console.error(e.message)});
  page.on('request',r=>{if(/^https?:/.test(r.url()))errors.push('Unexpected request')});
  await page.addInitScript(()=>{
   const params=new URL(location.href).searchParams;
   localStorage.setItem('zecmail.ui.locale.v1',params.get('lang'));
   localStorage.setItem('zecmail.community.rules.v1','read');
   const me='4b3d35c1'.repeat(8),id='18fa32b9'.repeat(8),net=params.has('mockMainnet')?'mainnet':'regtest',creation=1700000000,now=Math.floor(Date.now()/1000);
   const profile={name:'Luna',avatar:'',banner:'',tip:'',bio:'',mail:''};
   const events=[{id:'b'.repeat(64),author:me,kind:'profile',seq:1,profile,media:[],created:now-20,target:'',text:''},
     {id:'c'.repeat(64),author:me,kind:'post',seq:2,media:[],created:now-3,target:'',text:'#ZecMail/frequency\nHello, ZecMail.'}];
   const s={me,network:net,events,chain:true,chain_height:9000,chain_tip:9000,chain_ids:events.map(e=>e.id),chain_pending:[],chain_blocks:[],chain_remaining:0,
     saved:[],blocked:[],reports:[],filters:[],relays:[],kubo:'',gateway:'',personalized:false,auto_media:false,pending:0};
   window.previewCount=0;
   window.__TAURI__={core:{invoke:async(cmd,{req}={})=>{
    if(cmd==='app_state')return {unlocked:true,needsBackup:false};
    if(cmd==='mail_network_status')return {network:net,available:true,height:9000,peers:9,synced:true};
    if(cmd==='receive_unified_address')return {addr:'nuregtest1'+'u'.repeat(40)};
    if(cmd!=='community')throw Error('Unexpected '+cmd);
    if(req.op==='ipfs_status')return {running:false,supported:false};
    if(req.op.startsWith('ipfs_')||['upload','load','keep_image'].includes(req.op)) {
      window.invalid=true;throw Error('Z avatars must not access IPFS');
    }
    if(req.op==='sync')return {sent:0,received:0,errors:[]};
    if(req.op==='status')return {exists:true,network:net};
    if(req.op==='z_pulse')return {online:true,seconds:2890000,today:8520};
    if(req.op==='snapshot'){
      const z=window.ZPixel,has=!params.has('empty');
      const a={id,owner:me,creator:me,pixels:z.templates[0],minted:creation,transfers:0,height:8360,mail:'',fingerprint:'',offer:null};
      s.zid={ready:!params.has('syncing'),registry:{assets:has?{[id]:a}:{},primary:has?{[me]:id}:{},minutes:{},trades:[]},scores:{[me]:{posts:48,activity:36,likes:126}},seconds:2890000,today:8520,paid:[]};
      return structuredClone(s);
    }
    if(req.op==='chain_preview'){
      if(req.kind!=='zmint'||!/^[0-9a-f]{1024}$/.test(req.text)||req.media?.length||req.profile) throw Error('Unexpected review');
      window.previewCount++;return {id:'test',network:net,fee:20000,total:20000,parts:3,memo_addresses:['nu1a','nu1b','nu1c'],event:{...req,author:me,network:net,media:[],profile:null}};
    }
    if(req.op==='chain_cancel'){window.cancelled=true;return;}
    window.invalid=true;throw Error('No writes allowed in UI fixture');
   }}};
  });
  const shot=async name=>{if(shots)await page.locator('.zi-shell').screenshot({path:resolve(shots,name+'.png')});};
  const navigate=(l,empty='')=>page.goto(pathToFileURL(resolve(__dirname,'../ui/community.html')).href+'?lang='+l+empty);
  const tab=async index=>{await page.locator('.zi-tab').nth(index).click();await page.waitForTimeout(100);};
  const open=async()=>{await page.locator('#zid-open').click();await page.locator('.zi-hero').waitFor();await page.evaluate(()=>document.fonts.ready);};
  const check=async()=>{const result=await page.evaluate(()=>[...document.querySelectorAll('.zi-shell,.zi-body,.zi-tabs,.zi-pane,.zi-hero,.zi-stage,.zmk-market,.zp-editor')].filter(n=>n.scrollWidth>n.clientWidth+2).map(n=>[n.className,n.scrollWidth,n.clientWidth]));assert.deepEqual(result,[]);};
  await navigate('en','&syncing=1');await open();
  assert.match(await page.locator('.zi-hero').textContent(),/Checking ownership/);
  assert.doesNotMatch(await page.locator('.zi-hero').textContent(),/Your first Z identity/);
  await page.click('.zi-device summary');
  assert.equal(await page.locator('.zi-device code').textContent(),'4b3d35c1'.repeat(8));
  await page.evaluate(()=>{window.go=path=>{window.requested=path;};});
  await page.click('.zi-device button');
  assert.equal(await page.evaluate(()=>window.requested),'vault.html?kind=complete');
  assert.equal(await page.evaluate(()=>window.previewCount),0);
  await navigate('zh-CN');await open();
  assert.equal(await page.locator('.zi-total').innerText(),'210');
  assert.ok(await page.locator('article .zi-verified').count()>0);
  await shot('identity');await tab(2);assert.equal(await page.locator('.zi-stage').count(),14);await shot('levels');
  await tab(1);await shot('studio');await page.locator('.zi-studio-footer button').click();
  await page.locator('.community-modal .chain-content canvas').waitFor();
  assert.equal(await page.locator('.community-modal .chain-actions .primary').isDisabled(),true);
  await page.keyboard.press('Escape');
  await page.waitForFunction(()=>window.cancelled);
  assert.deepEqual(await page.evaluate(()=>[window.previewCount,!!window.invalid]),[1,false]);
  await tab(3);await page.locator('.zmc-preview').first().click();await page.waitForTimeout(260);await shot('market');
  assert.equal(await page.locator('.zmc-demo').count(),1);
  for(const lang of ['zh-CN','en','ko']){
    await page.setViewportSize({width:1140,height:940});
    await navigate(lang,'&mockMainnet=1');await open();await tab(1);
    await page.locator('.zp-templates button').nth(1).click();
    await page.locator('.zi-studio-footer button').click();
    const modal=page.locator('.community-modal[open]');
    await modal.locator('.zi-mint-review canvas').waitFor();
    const msg=await modal.innerText();
    assert.match(msg,{'zh-CN':/完整上链，无需 IPFS/,'en':/on-chain. No IPFS needed/,'ko':/IPFS는 필요 없습니다/}[lang]);
    assert.match(msg,{'zh-CN':/3 条备注，写入同一笔交易/,'en':/3 memos in one transaction/,'ko':/메모 3개로 나누어 한 거래/}[lang]);
    assert.doesNotMatch(msg,/CID/);
    assert.match(msg,/0\.00020000 ZMR/);
    assert.equal(await modal.locator('.warn').count(),2);
    assert.equal(await modal.locator('.chain-actions .primary').isDisabled(),true);
    if(shots)await modal.screenshot({path:resolve(shots,'mint-'+lang+'.png')});
    for(const width of [1140,390,320]){
      await page.setViewportSize({width,height:780});
      assert.ok(await modal.evaluate(n=>n.scrollWidth<=n.clientWidth+1));
      assert.ok(await modal.locator('.zi-mint-review').evaluate(n=>n.scrollHeight<=n.clientHeight+1));
    }
    await page.keyboard.press('Escape');await page.waitForFunction(()=>window.cancelled);
    assert.deepEqual(await page.evaluate(()=>[window.previewCount,!!window.invalid]),[1,false]);
    console.log('Z mint, no IPFS or broadcast, mainnet warning and fee visible',lang);
    await page.setViewportSize({width:1140,height:850});await navigate(lang,'&empty=1');await open();
    assert.equal(await page.locator('article .zi-verified').count(),0);
    for(const width of [1140,740,390,320]){
      await page.setViewportSize({width,height:820});
      for(const k of [0,1,2,3]){await tab(k);await check();}
    }
    assert.ok(!await page.evaluate(()=>window.invalid));
    console.log('layout',lang,'OK');
  }
  assert.deepEqual(errors,[]);
  console.log('Z identity UI verified');
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
