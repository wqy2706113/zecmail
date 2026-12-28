// Offline synthetic UI. No miner, Android system services, wallet or pool.
const { chromium } = require('playwright');
const { pathToFileURL } = require('node:url');
const { resolve } = require('node:path');
const { mkdirSync } = require('node:fs');
const assert = require('node:assert/strict');
const pools = require('../ui/assets/mining-pools.json');
const local = name => pathToFileURL(resolve(__dirname,'../ui',name)).href;
const shots = process.argv[2];
const agent = 'Mozilla/5.0 (Linux; Android 14; Mobile) AppleWebKit/537.36 Chrome/130.0 Mobile Safari/537.36';
function setup(pools) {
  const tiers = [1,2,4], ua = 'nu1'+'a'.repeat(101), ta = 'N1'+'b'.repeat(32);
  window.ops = [];
  window.sample = {running:false,phase:'idle'};
  window.__TAURI__ = {core:{invoke:async (cmd,{req})=>{
    if (cmd!=='mining') throw Error(cmd);
    ops.push(req);
    switch(req.op) {
      case 'init': return {android:true,component:null,package:{name:'xmrig-zecnero'},tiers,ua,ta,pools,
        cpu_model:'ARM64 test device',snapshot:{...sample}};
      case 'status': return {snapshot:{...sample},tip:42,peers:7,rewards:[]};
      case 'heartbeat': return sample.running;
      case 'review': return {id:'fixture',plan:{input:req.input,threads:tiers[['eco','balanced','max'].indexOf(req.input.tier)],fee:'1%',scheme:'PPLNS'}};
      case 'start':
        if (window.rejection) throw Error(window.rejection);
        window.sample = {phase:'mining',running:true,threads:1,hashrate:12.4,hashrate_60s:11.7,history:[12,11,12.4],accepted:3,rejected:0,jobs:2,uptime_secs:49};
        return {...sample};
      case 'cancel': return true;
      case 'stop': window.sample = {phase:'stopped',running:false};return {...sample};
      default: throw Error(req.op);
    }
  }}};
}
(async()=>{
  const browser = await chromium.launch({headless:true, channel:process.platform==='win32'?'msedge':undefined,
    args:['--disable-background-networking','--no-first-run']});
  try {
    const failures=[];
    const p = await browser.newPage({offline:true,viewport:{width:360,height:780},hasTouch:true,isMobile:true,userAgent:agent});
    p.setDefaultTimeout(5000);
    p.on('pageerror',e=>failures.push(e.message));
    p.on('request',r=>{if(/^https?:/.test(r.url()))failures.push(r.url())});
    const tap = s=>p.locator(s).tap();
    async function fit(where){
      const overflow=await p.evaluate(()=>[document.documentElement,document.querySelector('dialog[open]')].filter(Boolean)
        .filter(el=>el.scrollWidth>el.clientWidth+1).map(el=>el.tagName+' '+el.scrollWidth+'/'+el.clientWidth));
      assert.deepEqual(overflow,[],where+' '+overflow.join(' '));
    }
    async function shot(name){
      if(!shots)return;
      mkdirSync(shots,{recursive:true});
      await p.screenshot({path:resolve(shots,name+'.png')});
    }
    await p.goto(local('assets/mining-pools.json'));
    await p.addScriptTag({path:resolve(__dirname,'../ui/js/mining-link.js')});
    assert.equal(await p.evaluate(()=>window.ZMiningLink.available),false,'plain mobile browser');
    await p.addInitScript(setup,pools);
    await p.goto(local('mining.html'));
    await p.waitForSelector('body[data-android] #action:enabled');
    assert.equal(await p.locator('#install:visible,#demo:visible').count(),0);
    assert.equal(await p.getAttribute('[data-tier="eco"]','aria-pressed'),'true');
    assert.equal(await p.textContent('#count'),'1 / 4');
    assert(await p.locator('aside [data-page^="wallet"]').isVisible());
    assert.equal(await p.evaluate(()=>ops.some(c=>c.op==='start'||c.op==='install')),false);
    await tap('#setupJump');
    await tap('[data-mode="solo"]');
    assert(!(await p.isVisible('#bridgeRow')));
    await tap('#directory');
    await tap('.pool button:has-text("xtrapool.net:23340")');
    assert.equal(await p.inputValue('#server'),'xtrapool.net:23340');
    assert(await p.isChecked('#tls'));
    await tap('[data-tier="max"]');assert.equal(await p.textContent('#count'),'4 / 4');
    await tap('[data-tier="balanced"]');assert.equal(await p.textContent('#count'),'2 / 4');
    await tap('[data-tier="eco"]');
    await tap('[data-mode="pool"]');
    await p.fill('#server','synthetic.invalid:3000');
    const to = 'nu1'+'f'.repeat(101);
    await tap('#manual');
    await p.fill('#address',to);
    await shot('setup');
    for(const [language,width] of [['fr',320],['it',390],['de',360],['ko',412],['ja',480],['zh-CN',360],['en',390]]){
      await p.setViewportSize({width,height:800});
      await p.selectOption('#language',language);
      await fit(language);
      await tap('#action');
      await p.waitForSelector('dialog[open]');
      await fit(language+' review');
      assert(await p.isDisabled('#confirm'));
      const content=await p.textContent('#content');
      assert(content.includes(to)&&content.includes('synthetic.invalid:3000'));
      assert(!content.includes('2.3 GB')&&!content.includes('2,3'));
      const consent=await p.textContent('#agree');
      assert(consent.length>25);
      if(language==='zh-CN')assert(content.includes('低')&&content.includes('锁屏'));
      if(language==='en')assert(content.includes('low battery')&&content.includes('screen locked')&&content.includes('notification'));
      await tap('#close');
    }
    assert.equal(await p.evaluate(()=>ops.filter(c=>c.op==='start').length),0);
    await tap('#manual');
    assert.equal(await p.inputValue('#address'),'nu1'+'a'.repeat(101));
    await p.evaluate(()=>{window.rejection='notifications'});
    await tap('#action');await tap('#consent');await tap('#confirm');
    await p.waitForSelector('#notice:visible');
    assert.match(await p.textContent('#notice'),/notifications/);
    assert(!(await p.locator('body[data-running]').count()));
    await p.evaluate(()=>{window.rejection=null});
    await tap('#action');await tap('#consent');await shot('review');
    await tap('#confirm');
    await p.waitForSelector('body[data-running]');
    assert.deepEqual(await p.evaluate(()=>ops.filter(c=>c.op==='start').at(-1)),{op:'start',id:'fixture',confirmed:true,locale:'en'});
    assert.equal(await p.textContent('#rate'),'12.4 H/s');
    assert.equal(await p.textContent('#minuteRate'),'11.7 H/s');
    await p.evaluate(()=>scrollTo(0,0));await shot('running');
    await tap('#pauseFx');assert(await p.locator('body[data-running]').count());
    await p.evaluate(()=>scrollTo(0,document.documentElement.scrollHeight));
    const box=await p.locator('#action').boundingBox();
    assert(box.y>=0&&box.y<100,'Stop stays in reach');
    const background=await p.evaluate(async()=>{
      const saved=window.setInterval;
      const timers=[];
      const before=ops.length;
      try {
        window.setInterval=(_,ms)=>timers.push(ms);
        Object.defineProperty(document,'hidden',{configurable:true,value:true});
        document.dispatchEvent(new Event('visibilitychange'));
        return {timers,ops:ops.slice(before).map(o=>o.op)};
      } finally {
        window.setInterval=saved;delete document.hidden;
        document.dispatchEvent(new Event('visibilitychange'));
      }
    });
    assert.deepEqual(background,{timers:[],ops:[]});
    await p.evaluate(()=>{window.sample={running:false,phase:'error',reason:'hot'}});
    await p.waitForSelector('#notice:visible');
    assert.match(await p.textContent('#notice'),/too warm/);
    assert.equal(await p.evaluate(()=>ops.filter(r=>r.op==='start').length),2,'no auto-restart');
    await p.goto(local('assets/mining-pools.json'));
    await p.evaluate(()=>{sessionStorage.clear();sample.running=true;window.api=__TAURI__.core.invoke});
    await p.addScriptTag({path:resolve(__dirname,'../ui/js/mining-link.js')});
    await tap('#mining-status button:last-child');
    await p.waitForSelector('#mining-status',{state:'detached'});
    assert.deepEqual(await p.evaluate(()=>ops.map(c=>c.op)),['heartbeat','stop']);
    assert.deepEqual(failures,[]);
    console.log('PASS Android mining UI · 7 locales, touch, consent, pool/solo, telemetry, thermal stop, background lifecycle and cross-page Stop. Synthetic IPC only.');
  } finally {await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
