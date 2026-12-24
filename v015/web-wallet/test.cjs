/* Offline integration. Stub Rust and RPC in memory so the real browser
   controller, durable encrypted storage and approval boundary are exercised.
   The synthetic wallet is never emitted as a deliverable. */
'use strict';
const {chromium}=require('playwright');
const fs=require('node:fs'),vm=require('node:vm'),path=require('node:path'),assert=require('node:assert/strict');
const {pathToFileURL}=require('node:url');
const testDir=process.env.ZECMAIL_TEST_DIR||path.join(__dirname,'test-temp');
const pkg=process.env.ZECMAIL_TEST_PKG||path.join(__dirname,'../wasm-core/pkg');
fs.mkdirSync(testDir,{recursive:true});
const host=path.join(testDir,'test-host.html');
fs.writeFileSync(host,'<!doctype html><title>Offline test</title>');
function simulatedBackend(){
  let snapshot,quote;
  const hash='2'.repeat(64),txid='9'.repeat(64),raw='05000080'+'aa'.repeat(64),address='nu1'+'q'.repeat(100);
  const words=Array.from({length:24},(_,i)=>'fixture'+i).join(' ');
  self.fetch=async(url,opt)=>{
    const input=JSON.parse(opt.body);
    if(Array.isArray(input)){
      if(!input.length||input.length>12||input.some(q=>q.method!=='getblock'||q.params[1]!==0))throw Error('Unexpected batch');
      return new Response(JSON.stringify(input.reverse().map(q=>({id:q.id,result:'aa'.repeat(32)}))));
    }
    const {id,method,params}=input;
    if(url!=='http://127.0.0.1:8732/')throw Error('Unexpected node');
    let result;
    if(method==='getblockchaininfo')result={chain:'main',blocks:8371,bestblockhash:hash};
    else if(method==='getblockhash')result=params[0]===0?'a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195':hash;
    else if(method==='z_gettreestate')result={height:Number(params[0]),hash};
    else if(method==='getblock')result='aa'.repeat(32);
    else if(method==='sendrawtransaction'&&params[0]===raw)result=txid;
    else throw Error('Unexpected test RPC');
    return new Response(JSON.stringify({id,result}));
  };
  const stub=async()=>{};
  stub.dispatch=json=>{
    const req=JSON.parse(json);
    let result;
    switch(req.op){
      case 'create':
        snapshot={address,secret:'FIXTURE_OPAQUE_DATA',height:null,hash:null,birthday:req.birthday,identity:null,
          pending:[],history:[],inbox:[],balance:'0.04000000',spendable:'0.04000000',locked:'0.00000000'};
        result={phrase:words,view:snapshot};break;
      case 'unlock':result=snapshot=JSON.parse(req.data);snapshot.protection={ready:false};break;
      case 'guard_begin':case 'guard_reset':
        snapshot.protection={ready:false,height:8355};result={height:8355,hash};break;
      case 'guard_block':
        if(req.height!==snapshot.protection.height+1)throw Error('Skipped reservation history');
        snapshot.protection.height=req.height;result={height:req.height,hash};break;
      case 'guard_check':
        if(snapshot.protection.height!==req.tip.blocks)throw Error('Incomplete reservation history');
        result=snapshot.protection={ready:true,height:req.tip.blocks,reserved:'0.01000000',until:8480};break;
      case 'save':result=JSON.stringify(snapshot);break;
      case 'view':result=snapshot;break;
      case 'init':snapshot.height=req.tree.height;snapshot.hash=hash;result=snapshot;break;
      case 'block':snapshot.height=req.height;result=snapshot;break;
      case 'identity':snapshot.identity={alias:req.alias,address,fingerprint:'fingerprint',card:'card'};result=snapshot;break;
      case 'preview':case 'mail_preview':
        result=quote={id:'test',kind:req.op==='preview'?'send':'mail',to:req.to,amount:'0.01000000',fee:'0.00010000',
          total:'0.01010000',memo:req.memo,subject:req.subject,body:req.body,expiry:8396,parts:1};
        if(req.op==='mail_preview')Object.assign(result,{amount:'0.00000054',total:'0.00010054'});
        break;
      case 'cancel':result=true;quote=null;break;
      case 'confirm':
        if(req.approved!==true||req.id!==quote.id)throw Error('Invalid authorization');
        result={txid,raw,expiry:8396};snapshot.pending.push({...quote,txid});quote=null;break;
      default:throw Error('Unexpected test op');
    }
    return JSON.stringify({ok:true,result});
  };
  return stub;
}
function bundle(real){
  let html;
  const tf=path.join(__dirname,'build.cjs');
  const blank=path.join(testDir,'blank.html');
  require('node:child_process').execFileSync(process.execPath,[path.join(__dirname,'../release-web/build.cjs'),'-',blank,pkg]);
  const files={...fs,
    readFileSync(...args){
      const name=path.basename(args[0]);
      if(!real&&name==='zecmail.js')return 'const wasm_bindgen=('+simulatedBackend.toString()+')();';
      if(!real&&name==='zecmail_bg.wasm')return Buffer.from([0,97,115,109,1,0,0,0]);
      return fs.readFileSync(...args);
    },
    writeFileSync(name,text){assert.equal(path.basename(name),'test.html');html=text;}
  };
  vm.runInNewContext(fs.readFileSync(tf,'utf8'),{
    require:s=>s==='node:fs'?files:require(s),Buffer,__dirname,console,process:{argv:['node',tf,blank,path.join(testDir,'test.html'),pkg]}
  });
  return html;
}
async function test(){
  const useReal=process.env.ZECMAIL_TEST_REAL_WASM==='1';
  const html=bundle(useReal);
  const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,
    headless:true,args:['--disable-background-networking','--no-first-run']});
  try{
    const page=await browser.newPage({offline:true,viewport:{width:1300,height:840}});
    const errors=[];
    page.on('console',e=>{if(e.type()==='error'){errors.push(e.text());console.log(e.text().slice(0,200));}});
    page.on('pageerror',e=>errors.push(e.message));
    page.on('request',r=>{if(/^https?:/.test(r.url()))errors.push('Unexpected network request');});
    page.setDefaultTimeout(8000);
    await page.goto(pathToFileURL(host).href);
    await page.setContent(html);
    const click=s=>page.locator(s).first().click();
    const press=name=>page.getByRole('button',{name,exact:true}).first().click();
    const wait=s=>page.waitForSelector(s);
    const type=(s,v)=>page.locator(s).fill(v);
    const fits=async()=>assert.deepEqual(await page.evaluate(()=>Array.from(document.querySelectorAll('body,main,.gate,.stage,.panel,dialog,.rail')).filter(e=>e.scrollWidth>e.clientWidth+2).map(e=>e.className)),[]);
    await wait('#pass');await fits();assert.deepEqual(errors,[]);
    await click('#go-studio');
    const reader=page.frameLocator('iframe');
    await reader.locator('.zp-plane').waitFor();
    await click('#go-home');
    assert.equal(await page.inputValue('#node'),'https://rpc.zecnero.org/');
    await press('本机节点');
    assert.equal(await page.inputValue('#node'),'http://127.0.0.1:8732/');
    await press('公共节点 · rpc.zecnero.org');
    assert.equal(await page.inputValue('#node'),'https://rpc.zecnero.org/');
    await press('本机节点');await type('#birth','8370');
    const pwd='test-only-password-123';
    await type('#pass',pwd);await type('#repeat',pwd);
    assert.equal(await page.locator('#unlock').isDisabled(),true);
    await click('.consent input');await click('#unlock');
    await wait('#setup-word');
    const challenge=(await page.locator('#dialog label.field').innerText()).match(/\d+/)[0];
    const word=await page.locator('.words li').nth(Number(challenge)-1).innerText();
    await type('#setup-word',word);await click('#dialog .consent input');await click('#dialog .primary');
    await wait('#sync');await fits();
    const backup=async()=>{
      const [d]=await Promise.all([page.waitForEvent('download'),press('导出加密备份')]);
      const raw=fs.readFileSync(await d.path(),'utf8');
      for(const forbidden of ['FIXTURE_OPAQUE_DATA','fixture1',pwd,'nu1qqqqqq'])assert.ok(!raw.includes(forbidden));
      const record=JSON.parse(raw);
      assert.equal(record.iterations,600000);
      assert.ok(record.ciphertext);
      return record;
    };
    const first=await backup();
    await click('#lock');await type('#pass','incorrect password');await click('#unlock');await wait('#alert.bad');
    assert.equal(await page.locator('#go-send').count(),0);
    await type('#pass',pwd);await click('#unlock');await wait('#sync');
    await click('#go-mail');await press('邮箱名片');await type('#alias','user_test');await press('签署并保存名片');
    await click('#dialog .consent input');await click('#dialog .primary');await wait('code.block');
    await click('#go-home');
    const changed=await backup();
    assert.notEqual(first.iv,changed.iv);assert.notEqual(first.ciphertext,changed.ciphertext);
    await click('#go-mail');await press('写邮件');
    await type('#subject','Saved while unlocked');await type('#body','Test draft');
    await click('#go-home');await click('#go-mail');
    assert.equal(await page.locator('#body').inputValue(),'Test draft');
    await click('#go-home');
    if(!useReal){
      await click('#go-send');assert.equal(await page.locator('#preview').isDisabled(),true);
      await click('#go-home');await click('#sync');await page.getByText('已扫描至 8371 / 8371').waitFor();
      await page.getByText('锁单保留（已计入锁定）').waitFor();
      await click('#go-send');await type('#to','nu1'+'y'.repeat(90));await type('#amount','0.01');
      await click('#preview');await wait('#confirm');
      assert.equal(await page.locator('#confirm').isDisabled(),true);
      await press('取消');await click('#preview');await wait('#confirm');
      await click('#dialog .consent input');await click('#confirm');await page.getByText('节点已接收').waitFor();
      await press('关闭');await page.getByText('待确认交易').waitFor();
      await click('#lock');await type('#pass',pwd);await click('#unlock');await page.getByText('待确认交易').waitFor();
      await click('#sync');await page.getByText('已核对链上 Z 身份与置顶锁单至区块 8371').waitFor();
      await click('#go-mail');await press('写邮件');await type('#to','nu1'+'z'.repeat(90));
      await type('#subject','Offline');await type('#body','Local test');
      assert.equal(await page.locator('#preview').isDisabled(),true);
      await click('.consent input');await click('#preview');await wait('#confirm');
      const receipt=await page.locator('#dialog').innerText();
      for(const value of ['nu1'+'z'.repeat(90),'收件人所得','0.00000054 ZMR','网络手续费（矿工）','0.00010000 ZMR',
        '无开发者或金库收款','0.00000000 ZMR','0.00010054 ZMR'])assert.ok(receipt.includes(value),value);
      assert.ok(!receipt.includes('ZMR ZMR'));
      assert.ok(await page.locator('#confirm').isDisabled());
      await press('取消');
    }
    await press('EN');
    for(const width of [320,390,768,1040,1440]){
      await page.setViewportSize({width,height:850});
      for(const id of ['home','send','receive','mail','settings']){await click('#go-'+id);await fits();}
    }
    await click('#go-studio');await reader.locator('.zp-plane').waitFor();
    await reader.getByText('Pixel studio',{exact:true}).first().waitFor({state:'attached'});
    await click('#lock');await wait('#pass');assert.deepEqual(errors,[]);
    console.log('PASS Browser wallet offline. Engine:',useReal?'native WASM':'simulated RPC and Rust');
  }finally{await browser.close();}
}
test().catch(e=>{console.error(e);process.exitCode=1;});
