// Mock IPC only. No keys, real payments, wallet data or external resources.
const {test}=require('node:test');
const assert=require('node:assert/strict');
const {priceOf,format,paymentAllowed,Payment,pending,reservable}=require('../ui/js/z-market.js');
const seller='a'.repeat(64), buyer='b'.repeat(64), asset='c'.repeat(64);
const order='d'.repeat(64), offerID='e'.repeat(64), bidID='f'.repeat(64);
const txid='9'.repeat(64), addr='nutest1'+'q'.repeat(80);
function fixture(lock=order) {
  const offer={id:offerID,buyer,lock,locked_at:10,price:'1200000',address:addr,bids:[]};
  const a={id:asset,owner:seller,offer,pixels:'0123456789abcdef'.repeat(64)};
  const s={chain:true,network:'testnet',me:buyer,chain_tip:11,chain_pending:[],events:[],
    zid:{ready:true,registry:{assets:{[asset]:a},trades:[]},paid:[]}};
  const q={id:'preview-1',asset,order:lock,address:addr,price:offer.price,fee:'10000',network:'testnet'};
  const calls=[];
  const call=async(op,p)=>{
    calls.push([op,p]);
    if (op==='z_pay_preview') return q;
    if (op==='z_pay_confirm') return {txid};
  };
  return {s,a,q,calls,call,flow:new Payment(call,s,a)};
}
const mainAddress='nu1'+'q'.repeat(100), ownAddress='nu1'+'x'.repeat(100);
const marker='8'.repeat(64);
function v2(lock='3'.repeat(64)) {
  const f=fixture(lock);
  f.s.network='mainnet';f.s.chain_tip=30;
  f.s.zid.atomic={available:true,enabled:true,depth:6,window:144};
  Object.assign(f.a.offer,{atomic:true,depth:21,address:mainAddress,deadline:154,pay_from:30,pay_until:148});
  Object.assign(f.q,{network:'mainnet',address:mainAddress,atomic:true,listing:offerID,
    deadline:154,expiry:70,memo:'ZID2:'+lock,depth:21});
  return f;
}
function splitFixture() {
  const {s,a,calls}=v2();
  Object.assign(a.offer,{lock:'',buyer:'',locked_at:0,deadline:0,pay_from:0,pay_until:0});
  const q={id:'split-1',network:s.network,asset,listing:offerID,address:ownAddress,price:'100000',fee:'10000'};
  const call=async(op,p)=>{
    calls.push([op,p]);
    if(op==='z_split_preview') return q;
    if(op==='z_split_confirm') return {txid};
  };
  return {s,a,q,calls,call,flow:new Payment(call,s,a,ownAddress)};
}

test('a buyer with an active V2 reservation cannot split or reserve a second listing',async()=>{
  const {a,s,calls,flow}=splitFixture();
  assert.equal(reservable(s,a),true);
  s.zid.registry.assets[bidID]={...v2().a,id:bidID};
  assert.equal(reservable(s,a),false);
  await assert.rejects(flow.preview());
  assert.deepEqual(calls,[]);
  s.zid.registry.assets[bidID].offer.buyer=seller;
  assert.equal(reservable(s,a),true);
});
test('a rejected funding preview closes without approval and permits no signing',async()=>{
  const {a,s}=v2();
  const calls=[];
  const flow=new Payment(async op=>{calls.push(op); throw Error('Atomic funding note unavailable');},s,a);
  await assert.rejects(flow.preview(),/Atomic funding note unavailable/);
  assert.equal(flow.phase,'closed');
  await assert.rejects(flow.confirm(true));
  assert.deepEqual(calls,['z_pay_preview']);
});
test('price precision, dust and maximum supply use exact decimal strings',()=>{
  assert.equal(priceOf('0.00000054'),'54');
  assert.equal(priceOf('1.23'),'123000000');
  assert.equal(priceOf('21000000'),'2100000000000000');
  assert.equal(format(1200000n+10000n),'0.01210000 ZMR');
  for(const input of [1,'-1','0.00000053','0.000000001','1e-8','+1','21000000.00000001','0','1\n',' 1',null]) {
    assert.equal(priceOf(input),'');
  }
});
test('V1 never previews unreserved, pending, already paid or mainnet orders',async()=>{
  for(const invalid of [
    s=>s.network='mainnet',s=>s.network='other',s=>s.me=seller,s=>s.chain=false,
    s=>s.chain_tip=10,s=>s.zid.ready=false,s=>s.zid.paid.push(order),
    (_,o)=>o.lock='',(_,o)=>o.buyer=seller,(_,o)=>o.price='1',(_,o)=>o.address='nu1'+'q'.repeat(80),
    s=>{s.events=[{id:'x',author:s.me,kind:'zask'}];s.chain_pending=['x'];assert.ok(pending(s));}
  ]) {
    const {a,s,flow,calls}=fixture();
    invalid(s,a.offer);
    await assert.rejects(flow.preview());
    assert.deepEqual(calls,[]);
  }
  const {s,a}=fixture();s.network='regtest';a.offer.address='nuregtest1'+'r'.repeat(80);
  assert.equal(paymentAllowed(s,a),true);
});
test('mismatched wallet quotes are always discarded',async()=>{
  for(const change of [{network:'mainnet'},{asset:order},{order:asset},{price:'55'},{address:addr+'p'},
    {fee:'0'},{fee:-2},{fee:'1.5'},{fee:'2100000000000000'}]) {
    const {q,flow,calls}=fixture();Object.assign(q,change);
    await assert.rejects(flow.preview());
    await assert.rejects(flow.confirm(true));
    assert.deepEqual(calls,[['z_pay_preview',{asset,order}],['z_pay_cancel',{id:q.id}]]);
  }
});
test('cancelling while review is loading discards the late quote; stale state blocks signing',async()=>{
  const first=fixture();
  const load=first.flow.preview();
  await first.flow.cancel();
  await assert.rejects(load);
  assert.equal(first.calls.at(-1)[0],'z_pay_cancel');
  const next=fixture();
  await next.flow.preview();
  next.a.offer.address+='x';
  await assert.rejects(next.flow.confirm(true));
  assert.equal(next.calls.at(-1)[0],'z_pay_cancel');
});
test('only an explicit independent confirmation submits once',async()=>{
  const {flow,calls,q}=fixture('1'.repeat(64));
  await assert.rejects(flow.confirm(true));
  await flow.preview();
  await assert.rejects(flow.confirm(false));
  const result=flow.confirm(true);
  await assert.rejects(flow.confirm(true));
  assert.equal(await result,txid);
  assert.deepEqual(calls,[
    ['z_pay_preview',{asset,order:q.order}],['z_pay_confirm',{id:q.id,approved:true}]
  ]);
});
test('an ambiguous response blocks a second submission even after remounting',async()=>{
  const {call,s,a}=fixture('2'.repeat(64));
  const flow=new Payment(async(op,r)=>op==='z_pay_confirm'?{}:call(op,r),s,a);
  await flow.preview();
  await assert.rejects(flow.confirm(true));
  await assert.rejects(new Payment(call,s,a).preview());
});
test('mainnet requires the active V2 session, buyer, valid reservation and payment window',async()=>{
  for(const change of [
    s=>s.zid.atomic.enabled=false,s=>s.zid.atomic.enabled=1,s=>s.zid.atomic.available=false,
    s=>delete s.zid.atomic,s=>s.zid.atomic.depth=0,s=>s.zid.atomic.window=145,
    s=>s.chain_tip=29,s=>s.chain_tip=149,s=>s.me=seller,s=>s.zid.ready=false,
    (_,o)=>o.atomic=false,(_,o)=>delete o.atomic,(_,o)=>o.lock=offerID.slice(1),
    (_,o)=>o.locked_at=1,(_,o)=>o.buyer=seller,(_,o)=>o.deadline=149,(_,o)=>o.pay_until=154,
    (_,o)=>o.pay_from=29,(_,o)=>o.pay_until=152,(_,o)=>delete o.depth,(_,o)=>o.depth=6
  ]) {
    const {s,a,flow,calls}=v2();
    change(s,a.offer);
    await assert.rejects(flow.preview());
    assert.deepEqual(calls,[]);
  }
  const {s,a}=v2();
  assert.ok(paymentAllowed(s,a));
  s.chain_tip=148;
  assert.ok(paymentAllowed(s,a));
  for(const network of ['testnet','regtest']) {
    s.network=network;
    const depth=network==='testnet'?21:2, window=network==='testnet'?144:60;
    Object.assign(s.zid.atomic,{depth,window});
    Object.assign(a.offer,{depth,pay_from:10+depth-1,pay_until:10+window-6,deadline:10+window});
    s.chain_tip=a.offer.pay_from;
    a.offer.address=network==='testnet'?addr:'nuregtest1'+'a'.repeat(70);
    assert.ok(paymentAllowed(s,a));
    Object.assign(a.offer,{depth:6,pay_from:15});
    s.chain_tip=15;
    assert.equal(paymentAllowed(s,a),false);
  }
});
test('new signed six-confirmation orders and legacy 21-confirmation orders coexist',async()=>{
  const {s,a,q,flow,calls}=v2();
  s.chain_tip=15;
  assert.equal(paymentAllowed(s,a),false);
  Object.assign(a.offer,{depth:6,pay_from:15});
  q.depth=6;
  s.chain_tip=14;
  assert.equal(paymentAllowed(s,a),false);
  s.chain_tip=15;
  assert.equal(paymentAllowed(s,a),true);
  await flow.preview();
  s.chain_tip=14;
  await assert.rejects(flow.confirm(true));
  assert.equal(calls.at(-1)[0],'z_pay_cancel');
  s.chain_tip=148;
  assert.equal(paymentAllowed(s,a),true);
  s.chain_tip=149;
  assert.equal(paymentAllowed(s,a),false);
  s.chain_tip=15;
  Object.assign(a.offer,{depth:1,pay_from:10});
  assert.equal(paymentAllowed(s,a),false);
});
test('V2 rejects substituted listings, order memos, expiry and protocol downgrades',async()=>{
  for(const change of [{atomic:false},{atomic:undefined},{listing:asset},{memo:'ZID1:'+'3'.repeat(64)},
    {memo:undefined},{memo:'ZID2:'+order},{deadline:153},{expiry:155},{expiry:34},{depth:6},{depth:undefined},
    {expiry:31.1},{network:'testnet'},{fee:'-1'},{asset:order},{order:asset},{address:ownAddress},{price:'55'}]) {
    const {q,flow,calls}=v2();Object.assign(q,change);
    await assert.rejects(flow.preview());
    await assert.rejects(flow.confirm(true));
    assert.deepEqual(calls,[['z_pay_preview',{asset,order:'3'.repeat(64)}],['z_pay_cancel',{id:q.id}]]);
  }
  for(const change of [s=>s.zid.atomic.enabled=false,s=>s.chain_tip=70,
    s=>s.zid.paid.push('3'.repeat(64)),s=>s.chain_tip=29]) {
    const {s,flow,calls}=v2();
    await flow.preview();
    change(s);
    await assert.rejects(flow.confirm(true));
    assert.equal(calls.at(-1)[0],'z_pay_cancel');
  }
  const {s,a,flow,calls}=v2('4'.repeat(64));
  await flow.preview();
  await assert.rejects(flow.confirm(false));
  assert.equal(await flow.confirm(true),txid);
  assert.equal(paymentAllowed(s,a),false);
  assert.equal(calls.length,2);
});
test('self-transfer quotes bind wallet, amount, network and listing independently of seller payment',async()=>{
  for(const change of [{address:mainAddress},{asset:order},{listing:order},{price:'100001'},
    {network:'testnet'},{fee:'0'}]) {
    const {flow,q,calls}=splitFixture();
    Object.assign(q,change);
    await assert.rejects(flow.preview());
    assert.deepEqual(calls,[['z_split_preview',{asset,listing:offerID}],['z_split_cancel',{id:q.id}]]);
  }
  for(const change of [s=>s.zid.atomic.enabled=false,(_,o)=>o.atomic=false,(_,o)=>o.lock=order,s=>s.me=seller]) {
    const {s,a,flow,calls}=splitFixture();
    change(s,a.offer);
    assert.equal(reservable(s,a),false);
    await assert.rejects(flow.preview());
    assert.deepEqual(calls,[]);
  }
  const {s,a,flow,calls,call}=splitFixture();
  assert.ok(reservable(s,a));
  await flow.preview();
  await assert.rejects(flow.confirm(false));
  assert.equal(await flow.confirm(true),txid);
  await assert.rejects(new Payment(call,s,a,ownAddress).preview());
  assert.deepEqual(calls.at(-1),['z_split_confirm',{id:'split-1',approved:true}]);
});
test('offline UI exercises listing, reservation, cancellation, payment and delivery',
  {skip:process.env.ZECMAIL_CHART_BROWSER!=='1',timeout:90000},async()=>{
    const {chromium}=require('playwright');
    const fs=require('node:fs'), path=require('node:path');
    const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,
      headless:true,args:['--disable-background-networking','--no-first-run']});
    try {
      const page=await browser.newPage({viewport:{width:320,height:860},offline:true});
      page.setDefaultTimeout(4500);
      const errors=[];
      page.on('pageerror',e=>errors.push(e.message));
      await page.route('**/*',r=>r.abort());
      await page.setContent('<!doctype html><html lang="zh-CN"><body><main><div id="holder"></div></main></body></html>');
      const file=(type,name)=>path.resolve(__dirname,'../ui',type,name+'.'+type);
      for(const style of ['community','community-network','z-pixel','z-chart','z-market']) {
        await page.addStyleTag({content:fs.readFileSync(file('css',style),'utf8')});
      }
      await page.addStyleTag({content:'body {display:block;}'});
      for(const script of ['z-pixel','z-chart','z-market']) await page.addScriptTag({path:file('js',script)});
      const mount=(s,q,focus,options={})=>page.evaluate(([snapshot,quote,focus,options])=>{
        window.instance?.destroy();
        const lang=options.lang||'zh-CN';
        window.ZID={T:(en,zh,ko)=>lang==='zh-CN'?zh:lang==='ko-KR'?ko:en};
        window.ZecI18n={locale:()=>lang,display:x=>x};
        window.calls=[];window.preview=null;
        window.api=async(cmd,args)=>{
          if(cmd==='receive_unified_address') return {addr:options.self||quote.address};
          const req=args.req;
          window.calls.push(req);
          if(req.op==='z_pay_preview') {
            if(options.fundingMissing) throw Error('Atomic funding note unavailable');
            return quote;
          }
          if(req.op==='z_enable_atomic') return {enabled:req.approved};
          if(req.op==='z_marker') return {split:!!options.split,marker:options.marker};
          if(req.op==='z_split_preview') return quote;
          if(req.op==='z_receipt') return {received:window.isPaid};
          if(['z_pay_confirm','z_split_confirm'].includes(req.op)) return {txid:'9'.repeat(64)};
          if(!['z_pay_cancel','z_split_cancel'].includes(req.op)) throw Error('Unexpected IPC: '+req.op);
        };
        window.instance=window.ZMarket.mount(document.getElementById('holder'),{
          snapshot,focus,publish:async(kind,target,text)=>{
            if(['zlist2','zupgrade','zhold2'].includes(kind)) window.preview=window.ZMarket.publication(snapshot,{kind,target,text});
            window.calls.push([kind,target,text]);
          },profileName:()=>'<b>name</b>',refresh:()=>{}
        });
      },[s,q,focus,options]);
      const click=name=>page.getByRole('button',{name,exact:true}).click();
      const calls=()=>page.evaluate(()=>window.calls);
      const update=s=>page.evaluate(snapshot=>window.instance.update(snapshot),s);
      const fits=async()=>assert.ok(await page.locator('.zmk-market').evaluate(e=>e.scrollWidth<=e.clientWidth+1));
      const {s,a,q}=fixture();
      const o=a.offer;
      s.me=seller;s.network='mainnet';a.offer=null;
      s.zid.atomic={available:true,enabled:false,depth:6,window:144};
      await mount(s,q);await click('了解并启用原子交易');
      assert.equal(await page.getByRole('button',{name:'仅在本次会话启用'}).isDisabled(),true);
      assert.ok((await page.locator('.zmk-detail').innerText()).includes('6 / 144'));
      await fits();await click('取消');
      assert.deepEqual(await calls(),[]);
      await click('了解并启用原子交易');await page.locator('.zmk-check').check();
      await click('仅在本次会话启用');
      assert.deepEqual(await calls(),[{op:'z_enable_atomic',approved:true}]);
      await mount(s,{...q,address:mainAddress},asset);
      await page.locator('.zmk-price').fill('0.012');
      assert.equal(await page.locator('.zmk-primary').isDisabled(),true);
      await page.locator('.zmk-check').check();
      await click('预览挂单及手续费');
      assert.deepEqual(await calls(),[['zask',asset,'1200000|'+mainAddress]]);
      await fits();
      a.offer={...o,lock:'',buyer:'',address:mainAddress};s.me=buyer;
      await mount(s,q);await click('查看详情');
      assert.equal(await page.locator('.zmk-detail button').count(),0);
      await fits();
      s.network='testnet';a.offer.address=addr;s.zid.atomic.depth=21;
      await mount(s,q);await click('查看详情');
      assert.equal(await page.locator('.zmk-detail button').count(),0);
      a.offer.bids=[{id:bidID,buyer}];
      await mount(s,q);await click('查看详情');await click('撤销求购');
      assert.deepEqual(await calls(),[['zdrop',asset,bidID]]);
      s.me=seller;s.zid.atomic.enabled=true;
      await mount(s,q,asset);
      assert.equal(await page.getByRole('button',{name:'预览升级及手续费'}).count(),0);
      assert.equal(await page.getByRole('button',{name:'撤销挂单'}).count(),1);
      assert.equal(await page.evaluate(([state,target,text])=>{
        try {window.ZMarket.publication(state,{kind:'zupgrade',target,text});return true;}
        catch(_){return false;}
      },[s,asset,offerID]),false);
      a.offer.bids=[];
      await mount(s,q,asset);
      assert.equal(await page.getByRole('button',{name:'预览升级及手续费'}).isDisabled(),true);
      await page.locator('.zmk-check').check();await click('预览升级及手续费');
      assert.deepEqual(await calls(),[['zupgrade',asset,offerID]]);
      a.offer=o;s.me=buyer;
      await mount(s,q);await click('查看详情');await click('预览付款');
      await fits();
      assert.equal(await page.getByRole('button',{name:'确认支付测试币'}).isDisabled(),true);
      assert.ok((await page.locator('.zmk-detail').innerText()).includes('0.01210000 ZMR'));
      await click('取消');
      assert.deepEqual(await calls(),[{op:'z_pay_preview',asset,order},{op:'z_pay_cancel',id:q.id}]);
      await click('查看详情');await click('预览付款');
      await page.locator('.zmk-check').check();await click('确认支付测试币');
      assert.deepEqual((await calls()).at(-1),{op:'z_pay_confirm',id:q.id,approved:true});
      await mount(s,q);await click('查看详情');
      assert.equal(await page.locator('.zmk-detail button').count(),0);
      s.me=seller;
      await mount(s,q);await click('查看详情');await click('核实收款');
      assert.equal(await page.locator('.zmk-check').count(),0);
      await page.evaluate(()=>window.isPaid=true);
      await click('核实收款');await page.locator('.zmk-check').check();
      await click('预览交割及手续费');
      assert.deepEqual((await calls()).at(-1),['zfill',asset,order]);
      const {s:main,a:item,q:pay}=v2();
      const locked=item.offer;
      item.offer=null;main.me=seller;
      await mount(main,pay);await click('关闭原子交易');
      assert.deepEqual(await calls(),[{op:'z_enable_atomic',approved:false}]);
      await mount(main,pay,asset);
      await page.locator('.zmk-price').fill('0.012');
      assert.equal(await page.getByRole('button',{name:'预览挂单及手续费'}).isDisabled(),true);
      await page.locator('.zmk-check').check();await click('预览挂单及手续费');
      assert.deepEqual(await calls(),[['zlist2',asset,'1200000|'+mainAddress+'|6']]);
      assert.ok(await page.evaluate(()=>window.preview.rows.some(([,v])=>v==='6 / 144')));
      for(const suffix of ['', '|06', '|6|6','|21']) {
        assert.equal(await page.evaluate(([state,target,text])=>{
          try {window.ZMarket.publication(state,{kind:'zlist2',target,text});return true;}
          catch(_){return false;}
        },[main,asset,'1200000|'+mainAddress+suffix]),false);
      }
      item.offer={...locked,lock:'',buyer:'',atomic:false};
      await mount(main,pay,asset);await page.locator('.zmk-check').check();await click('预览升级及手续费');
      assert.deepEqual(await calls(),[['zupgrade',asset,offerID+'|6']]);
      assert.ok(await page.evaluate(()=>window.preview.rows.some(([name])=>name==='挂单编号')));
      item.offer.atomic=true;main.zid.atomic.enabled=false;
      await mount(main,pay,asset);
      assert.match(await page.locator('.zmk-detail').innerText(),/重新挂单/);
      await click('撤销挂单');
      assert.deepEqual(await calls(),[['zdrop',asset,offerID]]);
      main.me=buyer;
      await mount(main,pay);await click('查看详情');
      assert.equal(await page.getByRole('button',{name:'准备锁单'}).count(),0);
      main.zid.atomic.enabled=true;
      const split=splitFixture().q;
      await mount(main,split,undefined,{split:true,self:ownAddress});await click('查看详情');
      await click('准备锁单');await click('预览屏蔽自转');await fits();
      assert.equal(await page.getByRole('button',{name:'确认向自己转账'}).isDisabled(),true);
      assert.ok(!(await page.locator('.zmk-detail').innerText()).includes(mainAddress));
      await click('取消');
      assert.deepEqual(await calls(),[{op:'z_marker',asset,listing:offerID},{op:'z_split_preview',asset,listing:offerID},
        {op:'z_split_cancel',id:split.id}]);
      await click('查看详情');await click('准备锁单');await click('预览屏蔽自转');
      await page.locator('.zmk-check').check();await click('确认向自己转账');
      assert.deepEqual((await calls()).at(-1),{op:'z_split_confirm',id:split.id,approved:true});
      await mount(main,pay,undefined,{marker});await click('查看详情');await click('准备锁单');
      assert.match(await page.locator('.zmk-protection').innerText(),/整张 Orchard 资金票据/);
      await fits();await click('预览锁单及手续费');
      assert.deepEqual(await calls(),[{op:'z_marker',asset,listing:offerID},['zhold2',asset,offerID+'|'+marker]]);
      assert.ok(await page.evaluate(()=>window.preview.rows.some(([,v])=>v==='21 / 144')));
      const warnings=(await page.evaluate(()=>window.preview.warnings)).join(' ');
      for(const pattern of [/整张 Orchard/,/高于售价/,/自动解除/,/旧版或未同步/,/恢复已花费/]) assert.match(warnings,pattern);
      item.offer=locked;main.me=seller;
      await mount(main,pay,asset);await fits();
      assert.equal(await page.locator('.zmk-detail button').count(),0);
      assert.equal(await page.locator('.zmk-protection').count(),0);
      main.me=buyer;
      for(const [lang,info,error] of [
        ['zh-CN',/旧版或未同步/,/已花费的票据无法恢复/],
        ['en-US',/older or unsynced/,/cannot be restored/],
        ['ko-KR',/구버전이나 동기화되지 않은/,/복구할 수 없습니다/]
      ]) {
        await mount(main,pay,undefined,{lang,fundingMissing:true});
        await page.locator('.zmk-card button').click();
        assert.match(await page.locator('.zmk-protection').innerText(),info);
        await page.locator('.zmk-detail button.zmk-primary').click();
        assert.match(await page.locator('.zmk-detail').innerText(),error);
        assert.equal(await page.locator('.zmk-detail button.zmk-primary').count(),0);
        assert.deepEqual(await calls(),[{op:'z_pay_preview',asset,order:locked.lock}]);
        assert.equal(await page.locator('.zmk-check').count(),0);
        await fits();
      }
      main.me=buyer;main.chain_tip=29;
      await mount(main,pay);await click('查看详情');
      assert.equal(await page.locator('.zmk-detail button').count(),0);
      const newer=v2('7'.repeat(64));
      Object.assign(newer.a.offer,{depth:6,pay_from:15});
      newer.q.depth=6;
      newer.s.chain_tip=14;
      await mount(newer.s,newer.q);await click('查看详情');
      assert.match(await page.locator('.zmk-detail').innerText(),/5 \/ 6/);
      assert.equal(await page.getByRole('button',{name:'预览付款'}).count(),0);
      newer.s.chain_tip=15;
      await update(newer.s);await click('预览付款');
      assert.match(await page.locator('.zmk-detail').innerText(),/6 \/ 144/);
      assert.equal(await page.getByRole('button',{name:'确认支付主网 ZMR'}).isDisabled(),true);
      await click('取消');
      assert.equal((await calls()).at(-1).op,'z_pay_cancel');
      await mount(main,pay);await click('查看详情');
      main.chain_tip=30;await update(main);await click('预览付款');
      assert.equal(await page.getByRole('button',{name:'确认支付主网 ZMR'}).isDisabled(),true);
      assert.match(await page.locator('.zmk-protection').innerText(),/其他付款、发帖和邮件/);
      assert.ok((await page.locator('.zmk-detail').innerText()).includes('ZID2:'+locked.lock));
      await fits();main.chain_tip=149;await update(main);
      assert.equal(await page.getByRole('button',{name:'确认支付主网 ZMR'}).count(),0);
      assert.deepEqual((await calls()).at(-1),{op:'z_pay_cancel',id:pay.id});
      main.chain_tip=30;
      await mount(main,pay);await click('查看详情');await click('预览付款');
      await page.locator('.zmk-check').check();await click('确认支付主网 ZMR');
      assert.deepEqual(await calls(),[{op:'z_pay_preview',asset,order:locked.lock},
        {op:'z_pay_confirm',id:pay.id,approved:true}]);
      await mount(main,pay);await click('查看详情');
      assert.equal(await page.locator('.zmk-detail button').count(),0);
      assert.deepEqual(errors,[]);
    } finally {await browser.close();}
  });
