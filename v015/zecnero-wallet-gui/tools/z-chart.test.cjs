// Offline tests. No wallet calls or fixtures from a real user.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const { amount, startOf, normalize, candles, viewport } = require('../ui/js/z-chart.js');
const day = 86400;
const monday = Date.UTC(2025,0,6)/1000;
const sale = (id, price, time=monday) => ({
  id, asset:'asset-'+id, price, time, buyer:'buy-'+id, seller:'sell-'+id
});

test('prices are positive integer strings in atomic units, within the wallet range',()=>{
  const x = sale('a','1');
  assert.equal(amount(1n),'0.00000001');
  assert.equal(amount(120000000n),'1.20000000');
  assert.equal(amount(2100000000000000n),'21000000.00000000');
  for (const price of [null,1,0,Infinity,'2100000000000001','-1','0','0.1','1e8','0012','1\n','2 2','']) {
    assert.deepEqual(normalize([{...x,price}]),[]);
  }
  for (const t of [undefined, null, {...x,buyer:x.seller}, {...x,pending:true},
    {...x,confirmed:false}, {...x,asset:''}, {...x,id:'<b>'}, {...x,time:0}, {...x,time:1.23},
    {...x,time:NaN}, {...x,time:Number.MAX_SAFE_INTEGER}]) {
    assert.deepEqual(normalize([t]),[]);
  }
  assert.deepEqual(normalize(null),[]);
  assert.equal(normalize([x])[0].price,1n);
});

test('duplicate confirmation IDs count once, conflicting records are excluded',()=>{
  const a = Object.freeze(sale('aa','3')), b = sale('bb','2');
  assert.equal(normalize([a,a,{...a}]).length,1);
  assert.deepEqual(normalize([a,b,{...a,buyer:'other'},a]).map(x=>x.id),['bb']);
  assert.equal(a.price,'3');
});

test('period boundaries are UTC; the week starts on Monday',()=>{
  assert.equal(startOf(monday+3599,'hour'),monday);
  assert.equal(startOf(monday+3600,'hour'),monday+3600);
  assert.equal(startOf(monday+day-1,'day'),monday);
  assert.equal(startOf(monday+day,'day'),monday+day);
  assert.equal(startOf(monday-1,'week'),monday-7*day);
  assert.equal(startOf(monday+7*day-1,'week'),monday);
  assert.throws(()=>startOf(monday,'month'), RangeError);
});

test('stable chronological OHLC, count, exact volume and missing intervals',()=>{
  const rows = normalize([
    sale('a','400',monday+day*3), sale('b','300',monday+600),
    sale('z','200'),sale('c','100'),sale('j','240',monday+700)
  ]);
  const bars = candles(rows,'day');
  assert.deepEqual(bars,[
    {at:monday,open:200n,high:300n,low:100n,close:240n,count:4,volume:840n},
    {at:monday+day*3,open:400n,high:400n,low:400n,close:400n,count:1,volume:400n}
  ]);
  assert.equal(candles(rows,'week')[0].volume,1240n);
  const large = normalize(Array.from({length:10},(_,i)=>sale('tx'+i,'2100000000000000')));
  assert.equal(amount(candles(large,'hour')[0].volume),'210000000.00000000');
});

test('large time gaps do not inflate the plot or count synthetic candles',()=>{
  const bars = candles(normalize([
    sale('a','100',1),sale('b','400'),sale('c','401',monday+day)
  ]),'day');
  const view = viewport(bars,day,2,30);
  assert.equal(view.first,1);
  assert.equal(view.visible.length,2);
  assert.equal(viewport(bars,day,0,30).visible.length,1);
  const tight = candles(normalize(Array.from({length:100},(_,i)=>sale('m'+i,'8',monday+i*day))),'day');
  assert.equal(viewport(tight,day,99,22).visible.length,22);
});

// Opt in with ZECMAIL_CHART_BROWSER=1 and an installed Playwright + Edge.
test('offline UI: examples stay isolated, crosshair and intervals work at narrow widths',
  {skip:process.env.ZECMAIL_CHART_BROWSER!=='1',timeout:90000}, async()=>{
    const {chromium}=require('playwright');
    const fs=require('node:fs');
    const path=require('node:path');
    const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,
      headless:true,args:['--disable-background-networking','--no-first-run']});
    try {
      const page=await browser.newPage({viewport:{width:744,height:920},offline:true});
      const issues=[];
      page.on('pageerror',e=>issues.push(e.message));
      page.on('console',m=>{if(m.type()==='error') issues.push(m.text());});
      await page.route('**/*',route=>route.abort());
      await page.setContent('<!doctype html><html lang="zh-CN"><body><main><div id="market"></div></main></body></html>');
      const addCss=name=>page.addStyleTag({content:fs.readFileSync(path.resolve(__dirname,'../ui/css',name),'utf8')});
      await addCss('community.css');
      await addCss('community-network.css');
      await addCss('z-chart.css');
      await page.addStyleTag({content:'body { display:block; }'});
      await page.addScriptTag({path:path.resolve(__dirname,'../ui/js/z-chart.js')});
      await page.evaluate(()=>{
        window.chart=window.ZChart.mount(document.getElementById('market'),[],{network:'mainnet'});
      });
      assert.equal(await page.locator('.zmc-canvas').count(),0);
      await page.getByText('查看示例走势').click();
      assert.equal(await page.locator('.zmc-sample').innerText(),'模拟数据');
      assert.equal(await page.locator('.zmc-network').count(),0);
      for (const width of [1024,744,500,320,248]) {
        await page.setViewportSize({width,height:900});
        await page.evaluate(()=>new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve))));
        assert.ok(await page.locator('.zmc-market').evaluate(e=>e.scrollWidth<=e.clientWidth+1));
        const canvas=page.locator('.zmc-canvas');
        await canvas.hover({position:{x:50,y:100}});
        await canvas.focus();
        const first=await page.locator('.zmc-when').innerText();
        await canvas.press('Home');
        assert.notEqual(first,await page.locator('.zmc-when').innerText());
        await canvas.press('End');
        assert.ok(await canvas.evaluate(c=>c.getContext('2d').getImageData(0,0,c.width,c.height).data.some(x=>x>0)));
        await page.locator('.zmc-tab').nth(0).click();
        assert.equal(await page.locator('.zmc-tab').first().getAttribute('aria-pressed'),'true');
        await page.locator('.zmc-tab').nth(1).click();
      }
      await page.getByText('退出示例').click();
      assert.equal(await page.locator('.zmc-list').count(),0);
      const sales=[sale('a','1'),sale('a','1'),sale('b','2',monday+3600)];
      await page.getByText('查看示例走势').click();
      await page.evaluate(rows=>window.chart.update(rows),sales);
      assert.equal(await page.locator('.zmc-sample').count(),0);
      assert.equal(await page.locator('.zmc-list tbody tr').count(),2);
      assert.equal(await page.locator('.zmc-price').innerText(),'0.00000002');
      for (const [lang,text] of [['en','Recent sales'],['ko','최근 거래']]) {
        await page.evaluate(([lang,rows])=>{
          window.chart.destroy();
          document.documentElement.lang=lang;
          window.chart=window.ZChart.mount(document.getElementById('market'),rows,{network:'testnet'});
        },[lang,sales]);
        assert.equal(await page.locator('.zmc-recent-title').innerText(),text);
      }
      await page.evaluate(()=>window.chart.destroy());
      assert.equal(await page.locator('#market > *').count(),0);
      assert.deepEqual(issues,[]);
    } finally { await browser.close(); }
  });
