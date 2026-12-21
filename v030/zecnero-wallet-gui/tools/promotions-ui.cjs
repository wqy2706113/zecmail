// Offline integration: synthetic mainnet-shaped snapshots, never a real wallet or node.
'use strict';
const assert=require('node:assert/strict');
const {chromium}=require('playwright');
const {resolve}=require('node:path');
const {pathToFileURL}=require('node:url');
(async()=>{
  const browser=await chromium.launch({headless:true,channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const page=await browser.newPage({offline:true});
    const failures=[];
    page.setDefaultTimeout(4600);
    page.on('pageerror',e=>{failures.push(e.message);console.error(e.message);});
    page.on('request',r=>{if(/^https?:/.test(r.url())) failures.push('External request');});
    await page.addInitScript(()=>{
      const lang=new URLSearchParams(location.search).get('lang');
      localStorage.setItem('zecmail.ui.locale.v1',lang);
      localStorage.setItem('zecmail.community.rules.v1','read');
      localStorage.removeItem('zecmail.ui.hide-promotions.v1');
      const ident=x=>x.repeat(64), address=x=>'nu1'+x.repeat(98);
      const me=ident('e'), key=ident('c'), network='mainnet', own=address('p'),order=ident('9');
      const post=(n,author,label)=>({id:n,author,network,kind:'post',seq:1,media:[],created:1700000010,
        target:'',text:'#ZecMail/frequency\n'+label});
      const events=[post(key,me,'My <script>post</script>')];
      const b={ready:true,treasury:'',seats:[],holds:[],now:1700000900,depth:21,hours:96,owns:true,level:7,global:180000000,board:18000000,basis:100};
      const s={me,network,chain:true,chain_height:120,chain_tip:120,chain_pending:[],chain_blocks:[],
        chain_remaining:0,events,saved:[],blocked:[ident('3')],reports:[ident('4')],filters:['muted'],relays:[],
        kubo:'',gateway:'',personalized:false,auto_media:false,pending:0,promotions:b,
        zid:{ready:true,registry:{assets:{},primary:{},minutes:{},trades:[]},scores:{},seconds:0,today:0,paid:[]}};
      for(let i=1;i<=5;i++) {
        const id=ident(String(i));
        events.push(post(id,id,['','Visible bid','Protected','Blocked text','Reported text','Muted text'][i]));
        b.seats.push({id,author:id,end:b.now+10000,tx:id,terms:{post:id,service:200000000,area:'all',treasury:address('a'),
          payout:address(String(i)),refund:i===2?200000000:0}});
      }
      s.chain_ids=events.map(e=>e.id);
      s.chain_heights=Object.fromEntries(s.chain_ids.map(i=>[i,80]));
      window.s=s;
      window.calls=[];
      window.invalid='';
      let last;
      window.__TAURI__={core:{invoke:async(cmd,{req}={})=>{
        if(cmd==='app_state')return {unlocked:true,needsBackup:false};
        if(cmd==='mail_network_status')return {network,available:true,height:120,peers:5,synced:true};
        if(cmd==='receive_unified_address')return {addr:own};
        if(cmd==='community'){
          if(req.op==='status')return {exists:true,network};
          if(req.op==='snapshot')return structuredClone(s);
          if(req.op==='z_pulse')return {online:true,seconds:0,today:0};
          if(req.op==='sync')return {sent:0,received:0,errors:[]};
          if(req.op==='ipfs_status')return {running:false,supported:false};
          calls.push(req);
          if(req.op==='pin_treasury'){b.treasury=req.address;return structuredClone(s);}
          if(req.op==='chain_cancel'||req.op==='z_split_cancel')return {};
          if(req.op==='pin_split_preview')return {network,id:'split',asset:'@pin',listing:'@pin',address:own,price:'100000',fee:'10000'};
          if(req.op==='z_split_confirm')return {txid:ident('8')};
          if(req.op==='pin_reserve'||req.op==='pin_payment'){
            if(window.invalid==='funds')throw Error('Insufficient funds');
            const pay=req.op==='pin_payment';
            const terms=pay?b.holds[0].bill.terms:{area:req.area,post:req.post,replace:req.replace,basis:b.basis,
              treasury:b.treasury,payout:own,service:req.area==='all'?b.global:b.board,refund:req.replace?200000000:0,
              beneficiary:req.replace?address('1'):'',marker:ident('a')};
            const event={kind:pay?'pinpay':'pinlock',network,author:me,media:[],target:pay?req.order:req.post,
              text:JSON.stringify(pay?b.holds[0].bill:terms)};
            const q={id:pay?'payment':'reservation',network,terms,event,expiry:s.chain_tip+4,parts:3,bytes:1000,
              fee:20000,total:20000+(pay?terms.service+terms.refund:0)};
            if(window.invalid==='amount')q.total++;
            if(window.invalid==='network')q.network='testnet';
            if(window.invalid==='event')q.event.text='{}';
            last=q;
            return structuredClone(q);
          }
          if(req.op==='pin_confirm'){
            if(last.id==='reservation')b.holds.push({order,author:me,height:101,bill:{terms:last.terms,deadline:154}});
            else b.holds=[];
            return structuredClone(s);
          }
        }
        calls.push({op:'unexpected',cmd});throw Error('Unexpected IPC');
      }}};
    });
    const count=op=>page.evaluate(op=>calls.filter(c=>c.op===op).length,op);
    const click=sel=>page.locator(sel).click();
    const confirm=async()=>{
      const b=page.locator('.pin-approve');
      assert(await b.isDisabled());
      await page.locator('.pin-review input[type=checkbox]').check();
      assert(await b.isEnabled());
      await b.evaluate(el=>el.click());
      assert(await b.isVisible());
      await b.click();
      await page.locator('.pin-review').waitFor({state:'detached'});
    };
    for(const [lang,width] of [['zh-CN',1280],['en',360],['ko',390]]) {
      await page.setViewportSize({width,height:850});
      await page.goto(pathToFileURL(resolve(__dirname,'../ui/community.html')).href+'?lang='+lang);
      await click('#promotions-open');
      assert.equal(await count('service'),0);
      assert.equal(await page.locator('.pin-reserve').count(),0);
      const a='nu1'+'a'.repeat(98);
      await page.locator('.pin-address').fill(a);
      await page.locator('.pin-repeat').fill(a+'z');
      await page.locator('.pin-market .check input').check();
      assert(await page.locator('.pin-apply').isDisabled());
      await page.locator('.pin-repeat').fill(a);
      assert(await page.locator('.pin-apply').isDisabled());
      await page.locator('.pin-market .check input').check();
      await click('.pin-apply');
      await page.locator('.pin-bid').waitFor();
      assert.equal(await page.locator('.pin-bid').count(),1);
      assert.equal(await page.locator('#live-pins .pin-link').count(),2);
      assert.equal(await page.locator('#live-pins .pin-time').count(),2);
      assert.equal(await page.locator('#live-pins .pin-seat.board-all').count(),2);
      assert(!/Blocked text|Reported text|Muted text/.test(await page.locator('.pin-market').textContent()));
      assert.equal(await page.locator('.pin-market script').count(),0);
      await page.evaluate(()=>ZServices.hidePromotions(true));
      assert(await page.locator('#live-pins').isHidden());
      await page.evaluate(()=>ZServices.hidePromotions(false));
      await click('.pin-market .dismiss');
      await click('#live-pins .pin-toggle');
      assert.equal(await page.locator('#live-pins .pin-link').count(),0);
      await click('#live-pins .pin-toggle');
      assert.equal(await page.locator('#live-pins .pin-link').count(),2);
      await click('#promotions-open');
      await page.locator('.pin-area').selectOption('frequency');
      await click('.pin-reserve');
      await click('.pin-cancel');
      assert.equal(await count('chain_cancel'),1);
      await page.locator('.pin-area').selectOption('all');
      for(const bad of ['amount','network','event','funds']) {
        await page.evaluate(v=>window.invalid=v,bad);
        await click('.pin-bid');
        await page.locator('.pin-review .pin-warning').waitFor();
        assert.equal(await page.locator('.pin-approve').count(),0);
        await click('.pin-review .dismiss');
      }
      assert.equal(await count('pin_confirm'),0);
      await page.evaluate(()=>window.invalid='');
      await click('.pin-market .pin-trust:last-child summary');
      await click('.pin-split');
      await click('.pin-cancel');
      assert.equal(await count('z_split_cancel'),1);
      await click('.pin-split');
      await confirm();
      assert.deepEqual(await page.evaluate(()=>calls.find(c=>c.op==='z_split_confirm')),
        {op:'z_split_confirm',id:'split',approved:true});
      await click('.pin-refresh');
      await click('.pin-bid');
      const review=page.locator('.pin-review');
      assert((await review.textContent()).includes('3.80000000 ZMR'));
      assert((await review.textContent()).includes('0.00020000 ZMR'));
      assert(await review.evaluate(d=>d.scrollWidth<=d.clientWidth+2));
      await confirm();
      assert.deepEqual(await page.evaluate(()=>calls.find(c=>c.op==='pin_confirm')),
        {op:'pin_confirm',id:'reservation',total:20000,network:'mainnet',approved:true});
      await click('.pin-refresh');
      assert((await page.locator('.pin-market').textContent()).includes('20 / 21'));
      assert(await page.locator('.pin-pay').isDisabled());
      await page.evaluate(()=>{
        s.chain_tip=s.chain_height=121;s.promotions.basis=101;
        s.promotions.seats.shift();s.promotions.global=200000000;
        s.promotions.holds[0].bill.deadline=125;
      });
      await click('.pin-refresh');
      assert(await page.locator('.pin-pay').isDisabled());
      await page.evaluate(()=>s.promotions.holds[0].bill.deadline=126);
      await click('.pin-refresh');
      await click('.pin-pay');
      assert((await review.textContent()).includes('3.80020000 ZMR'));
      await confirm();
      assert.deepEqual(await page.evaluate(()=>calls.filter(c=>c.op==='pin_confirm')[1]),
        {op:'pin_confirm',id:'payment',total:380020000,network:'mainnet',approved:true});
      await click('.pin-refresh');
      await click('.pin-reserve');
      await page.evaluate(()=>window.dispatchEvent(new Event('zecmail-session-unavailable')));
      assert.equal(await page.locator('.pin-review[open],.pin-market[open]').count(),0);
      assert.equal(await count('pin_confirm'),2);
      assert.equal(await count('chain_cancel'),5);
      assert.equal(await count('service'),0);
      assert.equal(await count('unexpected'),0);
      assert.deepEqual(failures,[]);
    }
    console.log('Mainnet pin UI passed offline in zh-CN, en and ko. No live wallet or network.');
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});

