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
      const events=[post(key,me,'My <script>post</script>'),post(ident('d'),me,'My second post'),
        post(ident('f'),me,'Awaiting confirmations')];
      const b={ready:true,official:true,treasury:address('a'),seats:[],holds:[],now:1700000900,depth:6,post_depth:1,hours:96,owns:true,level:7,global:180000000,board:18000000,basis:100};
      switch(new URLSearchParams(location.search).get('mode')){
        case 'legacy': delete b.official; break;
        case 'unverified': b.official='true'; break;
        case 'missing': b.official=false; b.treasury=''; break;
        case 'invalid': b.treasury='invalid'; break;
        case 'syncing': b.ready=false; break;
      }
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
      s.chain_pending=[ident('f')];
      s.chain_ids=events.map(e=>e.id).filter(id=>id!==ident('f'));
      s.chain_heights=Object.fromEntries(s.chain_ids.map(i=>[i,80]));
      s.chain_heights[ident('d')]=120;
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
          if(req.op==='chain_cancel'||req.op==='z_split_cancel')return {};
          if(req.op==='pin_split_preview')return {network,id:'split',asset:'@pin',listing:'@pin',address:own,price:'100000',fee:'10000'};
          if(req.op==='z_split_confirm')return {txid:ident('8')};
          if(req.op==='pin_reserve'||req.op==='pin_payment'){
            if(window.invalid==='funds')throw Error('Insufficient funds');
            const pay=req.op==='pin_payment';
            const terms=pay?b.holds[0].bill.terms:{area:req.area,post:req.post,replace:req.replace,basis:b.basis,
              treasury:b.treasury,payout:own,service:req.area==='all'?b.global:b.board,refund:req.replace?200000000:0,
              beneficiary:req.replace?address('1'):'',marker:ident('a'),rules:'v2'};
            if(window.invalid==='address')terms.treasury=address('z');
            if(window.invalid==='downgrade')delete terms.rules;
            const event={kind:pay?'pinpay':'pinlock',network,author:me,media:[],target:pay?req.order:req.post,
              text:JSON.stringify(pay?b.holds[0].bill:terms)};
            const q={id:pay?'payment':'reservation',network,terms,event,expiry:s.chain_tip+4,parts:3,bytes:1000,
              memo_addresses:[address('7'),address('8'),address('9')],fee:20000,total:20000+(pay?terms.service+terms.refund:0)};
            if(window.invalid==='amount')q.total++;
            if(window.invalid==='memos')q.memo_addresses.pop();
            if(window.invalid==='network')q.network='testnet';
            if(window.invalid==='event')q.event.text='{}';
            if(window.invalid==='wrong-rules')q.event.text=JSON.stringify({...terms,rules:'v3'});
            last=q;
            return structuredClone(q);
          }
          if(req.op==='pin_confirm'){
            if(last.id==='reservation') {
              s.chain_tip=s.chain_height=125;b.basis=105;
              b.holds.push({order,author:me,height:121,bill:{terms:last.terms,deadline:265}});
            }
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
      const a='nu1'+'a'.repeat(98);
      const url=pathToFileURL(resolve(__dirname,'../ui/community.html')).href+'?lang='+lang;
      const labels={en:'Official treasury address','zh-CN':'官方金库地址',ko:'공식 금고 주소'};
      const captions={en:'displaced author','zh-CN':'被替换的原作者',ko:'원래 작성자'};
      for(const mode of ['legacy','unverified','missing','invalid','syncing','ready']){
        await page.goto(url+'&mode='+mode);
        await click('#promotions-open');
        assert.equal(await page.locator('#treasury-open,.pin-address,.pin-repeat,.pin-apply,.pin-market input:not([type=checkbox])').count(),0);
        assert.equal(await page.evaluate(()=>typeof window.ZTreasury),'undefined');
        assert.equal(await count('service'),0);
        assert.equal(await count('pin_treasury'),0);
        if(mode==='ready'||mode==='syncing'){
          const info=await page.locator('.pin-official').textContent();
          assert(info.includes(a) && info.includes(labels[lang]) && info.includes(captions[lang]),lang+' '+mode+' '+info);
        } else {
          assert(await page.locator('.pin-unavailable').isVisible());
          assert(!(await page.locator('.pin-market').textContent()).includes(a));
        }
        if(mode!=='ready')assert.equal(await page.locator('.pin-reserve,.pin-bid,.pin-pay,.pin-split,#live-pins .pin-link').count(),0);
      }
      await page.locator('.pin-bid').waitFor();
      assert.equal(await page.locator('.pin-bid').count(),1);
      assert.equal(await page.locator('#live-pins .pin-link').count(),2);
      assert.equal(await page.locator('#live-pins .pin-time').count(),2);
      assert.equal(await page.locator('#live-pins .pin-seat.board-all').count(),2);
      assert(!/Blocked text|Reported text|Muted text/.test(await page.locator('.pin-market').textContent()));
      assert.equal(await page.locator('.pin-market script').count(),0);
      await page.evaluate(()=>ZPromotions.hidePromotions(true));
      assert(await page.locator('#live-pins').isHidden());
      assert.equal(await page.evaluate(()=>localStorage.getItem('zecmail.ui.hide-promotions.v1')),'1');
      await page.evaluate(()=>ZPromotions.hidePromotions(false));
      await click('.pin-market .dismiss');
      await click('#live-pins .pin-toggle');
      assert.equal(await page.locator('#live-pins .pin-link').count(),0);
      await click('#live-pins .pin-toggle');
      assert.equal(await page.locator('#live-pins .pin-link').count(),2);
      await click('#configure');
      const help=await page.locator('.chain-setting').innerText();
      assert(help.includes({en:'in the background','zh-CN':'后台继续回填',ko:'백그라운드'}[lang]));
      await click('dialog[open] .dismiss');
      assert.equal(await page.locator('#circles-open,#services-open,#service-pins').count(),0);
      assert(await page.evaluate(()=>!window.ZServices && !window.ZCircles));
      assert(!/classic|经典社区|클래식/i.test(await page.locator('#nav').innerText()));
      const options=label=>page.locator('#timeline article').filter({hasText:label}).locator('header button.link').filter({hasText:'•••'}).click();
      await options('Visible bid');
      assert.equal(await page.locator('.pin-action').count(),0);
      await click('dialog[open] .dismiss');
      await options('Awaiting confirmations');
      await click('.pin-action');
      assert((await page.locator('.pin-market').textContent()).includes('0 / 1'));
      assert.equal(await page.locator('.pin-post,.pin-reserve,.pin-bid').count(),0);
      await click('.pin-market .dismiss');
      await options('My second post');
      assert.equal(await page.locator('.pin-action').innerText(),
        {en:'Paid pin · Mainnet','zh-CN':'付费置顶 · 主网',ko:'유료 고정 · 메인넷'}[lang]);
      await click('.pin-action');
      assert.equal(await page.locator('.pin-post').inputValue(),'d'.repeat(64));
      assert.equal(await count('pin_reserve'),0);
      await page.locator('.pin-area').selectOption('frequency');
      await click('.pin-reserve');
      assert.equal(await page.evaluate(()=>calls.find(c=>c.op==='pin_reserve').post),'d'.repeat(64));
      await click('.pin-cancel');
      assert.equal(await count('chain_cancel'),1);
      await page.locator('.pin-area').selectOption('all');
      for(const bad of ['amount','memos','network','event','funds','address','downgrade','wrong-rules']) {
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
      assert((await review.textContent()).includes(a));
      assert((await review.textContent()).includes('nu1'+'1'.repeat(98)));
      assert.equal(await review.locator('.fee-memos code').count(),3);
      assert((await review.locator('.pin-bill').innerText()).includes('0.00000000 ZMR'));
      assert((await review.locator('.pin-bill').innerText()).includes('Zecnero'));
      assert(!(await review.locator('.pin-bill').innerText()).includes('3.80000000 ZMR'));
      assert(await review.evaluate(d=>d.scrollWidth<=d.clientWidth+2));
      await confirm();
      assert.deepEqual(await page.evaluate(()=>calls.find(c=>c.op==='pin_confirm')),
        {op:'pin_confirm',id:'reservation',total:20000,network:'mainnet',approved:true});
      await click('.pin-refresh');
      assert((await page.locator('.pin-market').textContent()).includes('5 / 6'));
      assert(await page.locator('.pin-pay').isDisabled());
      await page.evaluate(()=>{
        window.firstPost=document.querySelector('#timeline article');
        s.chain_tip=s.chain_height=126;s.promotions.basis=106;
        s.promotions.seats.shift();s.promotions.global=200000000;
        // No pin refresh click and no new community events after this block.
        document.dispatchEvent(new Event('visibilitychange'));
      });
      await page.waitForFunction(()=>document.querySelector('.pin-market')?.textContent.includes('6 / 6') &&
        document.querySelector('.pin-pay:enabled'));
      assert(await page.evaluate(()=>window.firstPost===document.querySelector('#timeline article')));
      assert.equal(await page.locator('#live-pins .pin-seat').count(),1);
      assert.equal(await count('pin_payment'),0);
      assert.equal(await count('pin_confirm'),1);
      // A legacy order must retain its original 21-confirmation threshold.
      await page.evaluate(()=>{
        window.newOrder=s.promotions.holds[0];
        const old=structuredClone(newOrder);
        delete old.bill.terms.rules;
        old.bill.terms.post='c'.repeat(64);
        old.bill.terms.basis=85;
        old.height=107;
        old.bill.deadline=251;
        s.promotions.holds=[old];
      });
      await click('.pin-refresh');
      assert((await page.locator('.pin-market').textContent()).includes('20 / 21'));
      assert(await page.locator('.pin-pay').isDisabled());
      await page.evaluate(()=>{
        s.promotions.holds[0].height=106;
        s.promotions.holds[0].bill.deadline=250;
      });
      await click('.pin-refresh');
      assert((await page.locator('.pin-market').textContent()).includes('21 / 21'));
      assert(await page.locator('.pin-pay').isEnabled());
      await click('.pin-pay');
      await click('.pin-cancel');
      assert.equal(await count('pin_confirm'),1);
      await page.evaluate(()=>{
        s.promotions.holds=[window.newOrder];
        s.promotions.holds[0].bill.deadline=130;
      });
      await click('.pin-refresh');
      assert(await page.locator('.pin-pay').isDisabled());
      await page.evaluate(()=>s.promotions.holds[0].bill.deadline=131);
      await click('.pin-refresh');
      await click('.pin-pay');
      assert((await review.textContent()).includes('3.80020000 ZMR'));
      assert((await review.textContent()).includes('1.80000000 ZMR'));
      assert((await review.textContent()).includes('2.00000000 ZMR'));
      assert((await review.textContent()).includes(a));
      assert((await review.textContent()).includes('nu1'+'1'.repeat(98)));
      await confirm();
      assert.deepEqual(await page.evaluate(()=>calls.filter(c=>c.op==='pin_confirm')[1]),
        {op:'pin_confirm',id:'payment',total:380020000,network:'mainnet',approved:true});
      await click('.pin-refresh');
      await click('.pin-reserve');
      await page.evaluate(()=>window.dispatchEvent(new Event('zecmail-session-unavailable')));
      assert.equal(await page.locator('.pin-review[open],.pin-market[open]').count(),0);
      assert.equal(await count('pin_confirm'),2);
      assert.equal(await count('chain_cancel'),10); // 7 rejected quotes + board, legacy and lock-screen cancellations
      assert.equal(await count('pin_treasury'),0);
      assert.equal(await count('treasury'),0);
      assert.equal(await count('service'),0);
      assert.equal(await count('circle'),0);
      assert.equal(await count('unexpected'),0);
      assert.deepEqual(failures,[]);
    }
    console.log('Mainnet pin UI passed offline in zh-CN, en and ko. No live wallet or network.');
  } finally { await browser.close(); }
})().catch(e=>{console.error(e);process.exitCode=1;});

