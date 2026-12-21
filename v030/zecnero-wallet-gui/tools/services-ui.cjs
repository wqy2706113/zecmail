// The Rust tests exercise settlement. This fixture verifies isolated IPC,
// explicit approvals, multilingual presentation and local feed visibility.
'use strict';
const assert = require('node:assert/strict');
const {chromium} = require('playwright');
const {resolve} = require('node:path');
const {pathToFileURL} = require('node:url');
(async()=>{
  const browser = await chromium.launch({headless:true,channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const page=await browser.newPage({offline:true});
    page.setDefaultTimeout(5000);
    const failures=[];
    page.on('pageerror',e=>failures.push(e.message));
    page.on('request',r=>{if(/^https?:/.test(r.url())) failures.push('Unexpected access');});
    await page.addInitScript(()=>{
      localStorage.setItem('zecmail.ui.locale.v1',new URLSearchParams(location.search).get('lang'));
      localStorage.setItem('zecmail.community.rules.v1','read');
      localStorage.removeItem('zecmail.ui.hide-promotions.v1');
      const me='e'.repeat(64), post='c'.repeat(64), treasury='b'.repeat(64);
      const snapshot={me,network:'regtest',chain:true,chain_height:120,chain_tip:120,chain_ids:[post],chain_pending:[],
        chain_blocks:[],chain_remaining:0,events:[{id:post,author:me,kind:'post',seq:1,media:[],created:1700000010,
          target:'',text:'#ZecMail/frequency\nHello <script>.'}],saved:[],blocked:[],reports:[],filters:[],relays:[],
        kubo:'',gateway:'',personalized:false,auto_media:false,pending:0};
      const actors=[1,7,10].map((level,i)=>({id:String(i+1).repeat(64),level}));
      const lang = new URLSearchParams(location.search).get('lang');
      const hours = lang==='zh-CN' ? 96 : lang==='en' ? 480 : 800;
      const asset = {id:post, owner:me, pixels:'1'.repeat(1024)};
      snapshot.zid={ready:true,registry:{assets:{[post]:asset},primary:{[me]:post},minutes:{},trades:[]},
        scores:{},seconds:hours*3600,today:0,paid:[]};
      const lab={network:'ZecMail/isolated-services/v1',treasury,actors,time:120,height:2,seats:5,cutoff:300,
        income:0,compensation:0,outflow:0,records:[]};
      const order={kind:'pin',nonce:'9'.repeat(64),actor:actors[1].id,level:7,post,area:'all',base:200000000,
        treasury,duration:21600,discount:10,service:180000000,fee:20000,total:180020000,compensation:null};
      const old={status:'active',start:120,end:21720,order,id:'a'.repeat(64)};
      lab.records.push(old,{...old,id:'f'.repeat(64),order:{...order,area:'frequency'}});
      window.calls=[];
      window.unexpected=[];
      window.__TAURI__={core:{invoke:async(cmd,{req}={})=>{
        if(cmd==='app_state')return {unlocked:true,needsBackup:false};
        if(cmd==='mail_network_status')return {network:'regtest',available:true,height:120,peers:9,synced:true};
        if(cmd==='community'){
          if(req.op==='status')return {exists:true,network:'regtest'};
          if(req.op==='snapshot')return structuredClone(snapshot);
          if(req.op==='z_pulse')return {online:true,seconds:snapshot.zid.seconds,today:0};
          if(req.op==='sync')return {sent:0,received:0,errors:[]};
          if(req.op==='ipfs_status')return {running:false,supported:false};
          if(req.op==='service'){
            const a = req.action;
            window.calls.push(a);
            if(a.cmd==='quote'){
              const bid=a.replace && lab.records.find(r=>r.id===a.replace);
              const mock={...order,area:a.area,post:a.area==='group'?'':post,duration:a.area==='group'?0:21600,
                compensation:bid ? {beneficiary:bid.order.actor,replaces:bid.id,amount:bid.order.service}:null,
                total:bid?360020000:180020000};
              return structuredClone({...lab,quote:mock});
            }
            if(a.cmd==='status'||a.cmd==='confirm'||a.cmd==='cancel') return structuredClone(lab);
            if(a.cmd==='mine'){
              if(a.seconds===3600){
                const more=[5,6,7,8].map(i=>({...old,id:String(i).repeat(64),order:{...order,post:String(i).repeat(64)}}));
                lab.records.push(...more);
              }
              return structuredClone(lab);
            }
          }
        }
        window.unexpected.push(cmd+' '+req?.op);
        throw Error('Unexpected IPC');
      }}};
    });
    for(const [lang,width] of [['zh-CN',1280],['en',400],['ko',414]]) {
      await page.setViewportSize({width,height:840});
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/community.html')).href+'?lang='+lang);
      await page.locator('#services-open').click();
      const calc = page.locator('.sv-estimate');
      await calc.waitFor();
      const expected = lang==='zh-CN' ? '1.8' : lang==='en' ? '1.6' : '2';
      assert((await calc.textContent()).includes('2 ZMR → '+expected+' ZMR'));
      assert((await calc.textContent()).includes('0 ZMR'));
      assert(await page.evaluate(()=>calls.every(a=>!('level' in a))));
      await page.locator('.sv-list .primary').click();
      await page.locator('.sv-cost').waitFor();
      assert.equal(await page.locator('.sv-total strong').textContent(),'1.8002 ZMR');
      const fits=()=>page.evaluate(()=>[...document.querySelectorAll('.sv-modal,.sv-body,.sv-cost,.sv-list')].every(x=>x.scrollWidth<=x.clientWidth+1));
      assert(await fits(),lang+' overflow');
      await page.keyboard.press('Escape');
      await page.waitForFunction(()=>calls.at(-1)?.cmd==='cancel');
      assert.deepEqual(await page.evaluate(()=>calls.map(x=>x.cmd)),['status','quote','cancel']);
      await page.locator('button[data-board="frequency"]').click();
      assert.equal(await page.locator('#service-pins .sv-seat').count(),1);
      assert.equal(await page.locator('#service-pins script').count(),0);
      await page.evaluate(()=>ZServices.hidePromotions(true));
      assert(await page.locator('#service-pins').isHidden());
      await page.evaluate(()=>ZServices.openGroup());
      assert.equal(await page.evaluate(()=>calls.at(-1).area),'group');
      await page.locator('.sv-body .primary').click();
      await page.locator('.sv-list').waitFor({state:'hidden'});
      const approval=await page.evaluate(()=>calls.at(-1));
      assert.deepEqual(approval,{cmd:'confirm',id:'9'.repeat(64),approved:true});
      await page.locator('.sv-selects select').first().selectOption('all');
      await page.locator('.sv-clock button').nth(1).click();
      await page.locator('.sv-bid').first().waitFor();
      assert.equal(await page.locator('.sv-list .primary').count(),0);
      assert.equal(await page.locator('.sv-bid').count(),5);
      await page.locator('.sv-bid').first().click();
      assert.equal(await page.locator('.sv-total strong').textContent(),'3.6002 ZMR');
      assert.equal(await page.evaluate(()=>calls.at(-1).replace),'a'.repeat(64));
      assert(await fits(),lang+' bid overflow');
      await page.evaluate(()=>window.dispatchEvent(new Event('zecmail-session-unavailable')));
      assert.equal(await page.locator('dialog.sv-modal[open]').count(),0);
      assert.equal(await page.locator('#service-pins .sv-seat').count(),0);
      assert.deepEqual(await page.evaluate(()=>unexpected),[]);
    }
    assert.deepEqual(failures,[]);
    console.log('Service lab DOM passed in zh-CN, en and ko. IPC is isolated.');
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});
