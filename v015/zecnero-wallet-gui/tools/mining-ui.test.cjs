// Local fixtures only. This test never downloads, launches or connects a miner.
const {chromium}=require('playwright'),fs=require('node:fs'),assert=require('node:assert/strict');
const path=require('node:path'),{pathToFileURL}=require('node:url');
const root=path.resolve(process.argv[2]), page=pathToFileURL(path.join(root,'Zecmail-Mining-Demo.html')).href;
const shots=process.argv[3]?path.resolve(process.argv[3]):null;
if(shots)fs.mkdirSync(shots,{recursive:true});
(async()=>{
 const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,args:['--disable-background-networking','--no-first-run']});
 try{
 const p=await browser.newPage({viewport:{width:1440,height:960},offline:true}),errors=[];
 p.on('console',m=>{if(m.type()==='error')errors.push(m.text().slice(0,250));});
 p.on('pageerror',e=>errors.push(e.message));
 p.on('request',r=>{if(/^https?:/.test(r.url()))errors.push(r.url());});
 p.setDefaultTimeout(5000);
 async function shot(name){
   if(!shots)return;await p.mouse.move(2,2);await p.screenshot({path:path.join(shots,name+'.png'),fullPage:true});
 }
 async function fit(){assert(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1));}
 async function processShot(name){
   if(!shots)return;
   await p.mouse.move(2,2);
   await p.locator('section.visual').screenshot({path:path.join(shots,'Process-'+name+'.png')});
 }
 async function fire(kind){await p.click('[data-fire="'+kind+'"]');}
 async function signal(kind){await p.waitForSelector('#announce[data-state="'+kind+'"]');}
 async function framesDiffer(){
   return p.locator('#machine').evaluate(async canvas=>{
     // Let the click and any pending draw settle first. Compare the actual
     // process canvas, excluding live counter text and the separate sparkline.
     const tick=()=>new Promise(resolve=>requestAnimationFrame(resolve));
     await tick();await tick();
     const frame=canvas.toDataURL();
     await new Promise(resolve=>setTimeout(resolve,320));
     return frame!==canvas.toDataURL();
   });
 }
 await p.emulateMedia({reducedMotion:'no-preference'});
 await p.goto(page);assert.deepEqual(errors,[]);
 await p.waitForSelector('body[data-mining]');
 assert(await p.locator('#demo').isVisible());
 await fit();await shot('Mining-CN');
 for(const [locale,title] of Object.entries({fr:'Minage',ja:'マイニング',it:'Mining',de:'Mining'})){
   await p.selectOption('#language',locale);
   assert.equal(await p.textContent('h1'),title);
   assert.equal(await p.getAttribute('html','lang'),locale);
   await p.waitForFunction(()=>document.querySelector('#stageInfo').textContent===window.ZecMiningLang.explain2[['fr','ja','it','de'].indexOf(document.documentElement.lang)]);
   assert.notEqual(await p.textContent('#action'),'■  Stop demo');
   await fit();await shot('Mining-'+locale.toUpperCase());
   for(const width of [960,390]){await p.setViewportSize({width,height:840});await fit();}
   await p.setViewportSize({width:1440,height:960});
 }
 await p.selectOption('#language','en');await shot('Mining-EN');
 assert.match(await p.textContent('#cpuName'),/CPU.*·\s*\S/);
 assert.equal(await p.locator('[data-step]').count(),5);
 assert(await framesDiffer(),'the mining canvas should animate with a live sample');
 await p.click('#pauseFx');
 assert.equal(await p.getAttribute('#pauseFx','aria-pressed'),'true');
 assert(!(await framesDiffer()),'pause should freeze the mining canvas');
 assert(await p.locator('body[data-mining]').count(),'pausing the illustration must not stop the session');
 await p.click('#pauseFx');
 for(let i=0;i<5;i++){
   const step='[data-step="'+i+'"]';
   await p.click(step);
   assert.equal(await p.getAttribute(step,'aria-pressed'),'true');
   assert.equal(await p.getAttribute('#follow','aria-pressed'),'false');
   assert((await p.textContent('#stageInfo')).length>20);
 }
 await p.click('#follow');assert.equal(await p.getAttribute('#follow','aria-pressed'),'true');
 await p.click('#theater');await p.waitForSelector('body[data-theater]');await fit();
 await processShot('Theater');
 const before=await p.textContent('#v2');
 await fire('boost');assert.notEqual(await p.textContent('#v2'),before);
 await fire('job');await signal('job');
 assert.equal(await p.getAttribute('[data-step="0"]','aria-pressed'),'true');
 await fire('dataset');await signal('dataset');
 assert.equal(await p.textContent('#v2'),'—');
 assert.equal(await p.getAttribute('[data-step="1"]','aria-pressed'),'true');
 await signal('dataset_ready');await p.waitForSelector('body[data-mining]');
 for(const kind of ['accepted','rejected']){
   const count=Number(await p.textContent('#'+kind));
   await fire(kind);await signal(kind);
   assert.equal(Number(await p.textContent('#'+kind)),count+1);
   assert.equal(await p.getAttribute('[data-step="4"]','aria-pressed'),'true');
   // Capture the expanding ring rather than the instant before it starts.
   await p.waitForTimeout(350);
   await processShot(kind==='accepted'?'Accepted':'Rejected');
 }
 await fire('disconnected');await signal('disconnected');
 assert(await p.isDisabled('[data-fire="accepted"]'));
 assert.equal(await p.textContent('#v2'),'—');
 assert(!(await framesDiffer()),'a disconnected session must not simulate live hashing');
 await fire('disconnected');await p.waitForSelector('body[data-mining]');
 assert(await p.isEnabled('[data-fire="accepted"]'));
 await p.keyboard.press('Escape');assert.equal(await p.locator('body[data-theater]').count(),0);
 assert.deepEqual(errors,[]);
 console.log('PASS animated process, pause, all stages, theater, sample speed, job, dataset, share receipts and reconnect');
 await p.click('#action');await p.click('[data-mode=solo]');
 await p.click('#directory');await shot('Solo-Pools');
 await p.locator('.pool button').filter({hasText:'zmr.rabidmining.com:9034'}).click();
 assert.equal(await p.inputValue('#kind'),'N1');
 assert.equal(await p.inputValue('#address'),'N1…DEMO');
 await p.check('#manual');await p.fill('#address','N1manual');
 await p.click('[data-tier=max]');assert.match(await p.textContent('#count'),/^([1-9]\d*) \/ \1$/);
 await p.click('[data-mode=pool]');
 assert.equal(await p.inputValue('#address'),'N1manual');
 assert.equal(await p.inputValue('#server'),'zmr.rabidmining.com:9033');
 await p.click('[data-mode=solo]');await p.click('#action');
 assert(await p.isDisabled('#confirm'));await shot('Solo-Review');
 await p.check('#consent');await p.click('#confirm');await p.waitForSelector('body[data-mining]');
 assert.match(await p.textContent('#count'),/^([1-9]\d*) \/ \1$/);
 assert(await framesDiffer(),'Max must retain active telemetry animation');
 await p.click('#pauseFx');
 assert(!(await framesDiffer()),'Max respects Pause FX');
 assert(await p.locator('body[data-mining]').count());
 await p.click('#pauseFx');
 assert(await framesDiffer(),'Max resumes animation');
 await p.click('#action');await p.uncheck('#manual');
 await p.check('#bridge');assert.equal(await p.inputValue('#server'),'127.0.0.1:3333');
 await p.click('[data-mode=pool]');await p.fill('#server','stratum.zecnero.org:3334');
 assert.equal(await p.inputValue('#kind'),'nu1');assert(await p.isChecked('#tls'));
 await p.click('[data-tier=eco]');await p.click('#action');await p.click('#close');
 assert(!(await p.locator('body[data-running]').count()));
 for(const width of [1280,960,390]){await p.setViewportSize({width,height:840});await fit();}
 assert.deepEqual(errors,[]);
 console.log('PASS offline demo, SOLO and pooled ports, current wallet vs manual, tiers, confirmation, cancel, loopback bridge, 4 widths');
 const q=await browser.newPage({offline:true,viewport:{width:1280,height:850}});q.setDefaultTimeout(6000);
 q.on('pageerror',e=>errors.push(e.message));
 const pools=JSON.parse(fs.readFileSync(path.join(__dirname,'../ui/assets/mining-pools.json')));
 await q.addInitScript(pools=>{
   const ua='nu1fixture',ta='N1fixture';let installed=false,run=false;
   const mac=location.hash==='#mac';
   if(mac)installed=true;
   window.stopRecord=mac?{at:1700000000,reason:'wallet_locked'}:undefined;
   window.calls=[];
   window.fixture={threads:3,huge_pages:'2/3',memory_kib:6144,difficulty:'45K',rate_age_secs:1,
     accepted:4,rejected:0,event_seq:1,events:[{seq:1,kind:'accepted',value:4,at_secs:1}]};
   window.__TAURI__={core:{invoke:async(cmd,{req})=>{
     if(cmd!=='mining')throw Error('wrong command');
     window.calls.push(req);
     const snapshot={phase:run?'mining':'idle',running:run,hashrate:run?3500:null,history:[3333,3500],...(run?window.fixture:{}),last_stop:window.stopRecord};
     if(req.op==='init')return {native_session:mac,ua,ta,pools,cpu_model:'Fixture CPU 6-Core',tiers:[3,6,12],component:installed?null:'missing',package:{url:'https://example.invalid/fixture',name:'fixture'},snapshot};
     if(req.op==='install'){installed=true;return true;}
     if(req.op==='status')return {snapshot,rewards:[],tip:400,peers:4};
     if(req.op==='heartbeat')return run;
     if(req.op==='review')return {id:'one-shot',plan:{input:req.input,threads:3,pool:'Zecnero',pin:'pin',scheme:'PPLNS'}};
     if(req.op==='start'){run=true;return {...snapshot,...window.fixture,running:true,phase:'starting'};}
     if(req.op==='stop'){run=false;if(mac)window.stopRecord={at:1700000800,reason:'manual'};return {phase:'stopped',running:false,last_stop:window.stopRecord};}
     throw Error(req.op);
   }}};
 },pools);
 await q.goto(pathToFileURL(path.join(__dirname,'../ui/mining.html')).href);
 await q.waitForSelector('#install');assert(await q.isDisabled('#action'));
 assert(!(await q.locator('#demo').isVisible()));
 assert.equal(await q.locator('[data-fire]:visible').count(),0);
 assert.equal(await q.textContent('#cpuName'),'Fixture CPU 6-Core');
 assert(!(await q.evaluate(()=>window.calls.some(c=>['start','install'].includes(c.op)))));
 await q.click('#install');assert(await q.isDisabled('#confirm'));
 await q.check('#consent');await q.click('#confirm');await q.waitForSelector('#component[hidden]',{state:'attached'});
 assert(!(await q.evaluate(()=>window.calls.some(c=>c.op==='start'))));
 await q.fill('#server','stratum.zecnero.org:3334');
 await q.click('#action');await q.check('#consent');await q.click('#confirm');
 await q.waitForSelector('body[data-mining]');
 assert.equal(await q.textContent('#rate'),'3.50 kH/s');assert(await q.isDisabled('#server'));
 assert.equal(await q.textContent('#minuteRate'),'—');
 assert.deepEqual(await q.evaluate(()=>window.calls.find(c=>c.op==='start')),{op:'start',id:'one-shot',confirmed:true});
 assert.equal(await q.textContent('#v2'),'3.50 kH/s');
 assert.equal(await q.textContent('#v1'),'6 MiB');
 assert.match(await q.textContent('#v4'),/45K/);
 assert.equal(await q.locator('#lanes i.on').count(),3);
 assert.equal(await q.getAttribute('#announce','data-state'),'mining','initial historical receipts should not replay');
 await q.evaluate(()=>{
   window.fixture.accepted+=2;window.fixture.event_seq++;
   window.fixture.events.push({seq:2,kind:'accepted',value:6,at_secs:2});
 });
 await q.waitForSelector('#announce[data-state="accepted"]');
 assert.match(await q.textContent('#pulseText'),/×2$/);
 await q.waitForSelector('#announce[data-state="mining"]');
 await q.evaluate(()=>{
   window.fixture.hashrate=3958.6;window.fixture.hashrate_60s=3956.8;
   window.lastReceipt=document.querySelector('#events').firstChild;
 });
 await q.waitForFunction(()=>document.querySelector('#minuteRate').textContent==='3.96 kH/s');
 assert.equal(await q.textContent('#rate'),'3.96 kH/s');
 assert(await q.evaluate(()=>window.lastReceipt===document.querySelector('#events').firstChild));
 await q.evaluate(()=>{window.fixture.hashrate=2500;});
 await q.waitForFunction(()=>document.querySelector('#rate').textContent==='2.50 kH/s');
 assert.equal(await q.textContent('#minuteRate'),'3.96 kH/s');
 // Use a controlled interval to exercise the hidden-window heartbeat
 // without depending on the headless browser's background timer policies.
 const counts=await q.evaluate(async()=>{
   const before=window.calls.length;
   const real=window.setInterval;
   let beat;
   window.setInterval=(cb,ms,...args)=>{
     if(ms===10000){beat=cb;return 0;}
     return real(cb,ms,...args);
   };
   try{
     Object.defineProperty(document,'hidden',{configurable:true,value:true});
     document.dispatchEvent(new Event('visibilitychange'));
     await beat();
     return window.calls.slice(before).map(c=>c.op);
   }finally{
     window.setInterval=real;delete document.hidden;
     document.dispatchEvent(new Event('visibilitychange'));
   }
 });
 assert.deepEqual(counts,['heartbeat']);
 await q.waitForFunction(()=>window.calls.at(-1).op==='status');
 await q.evaluate(()=>{window.fixture.rate_age_secs=46;window.fixture.hashrate=null;});
 await q.waitForSelector('#announce[data-state="rateOld"]');
 assert.equal(await q.textContent('#v2'),'—');
 assert.equal(await q.textContent('#minuteRate'),'—');
 await q.click('#action');assert.equal(await q.evaluate(()=>sessionStorage.getItem('zecmail.mining.active')),null);
 assert.deepEqual(errors,[]);
 console.log('PASS desktop mock IPC, separate consent for package and session, token-only start, hashrate, stop');
 assert(await q.isHidden('#lastStop'));
 await q.goto(pathToFileURL(path.join(__dirname,'../ui/mining.html')).href+'?fixture#mac');
 await q.waitForSelector('#lastStop');
 assert.equal(await q.textContent('#stopReason'),'Wallet locked');
 assert.equal(await q.getAttribute('#stopTime','datetime'),new Date(1700000000000).toISOString());
 for(const lang of ['zh-CN','ko','fr','ja','it','de','en']){
   await q.selectOption('#language',lang);
   assert.equal(await q.textContent('#stopTime'),await q.evaluate(l=>new Date(1700000000000).toLocaleString(l,{dateStyle:'short',timeStyle:'medium'}),lang));
   assert(!(await q.textContent('#lastStop')).includes('wallet_locked'));
 }
 await q.fill('#server','stratum.zecnero.org:3334');
 await q.click('#action');assert(await q.isDisabled('#confirm'));
 assert.match(await q.textContent('#dialog'),/minimize the window/);
 await q.check('#consent');await q.click('#confirm');await q.waitForSelector('body[data-mining]');
 assert.equal(await q.textContent('#stopReason'),'Wallet locked');
 await q.evaluate(()=>{
   Object.defineProperty(document,'hidden',{configurable:true,value:true});
   document.dispatchEvent(new Event('visibilitychange'));
   window.fixture.hashrate=4100;
   delete document.hidden;
   document.dispatchEvent(new Event('visibilitychange'));
 });
 await q.waitForFunction(()=>document.getElementById('rate').textContent==='4.10 kH/s');
 await q.click('#action');await q.waitForFunction(()=>document.getElementById('stopReason').textContent==='Stopped manually');
 await q.evaluate(()=>window.stopRecord.reason='private-pool.example.invalid');
 await q.waitForFunction(()=>document.getElementById('stopReason').textContent==='Mining session interrupted');
 assert(!(await q.textContent('#lastStop')).includes('private-pool'));
 assert.deepEqual(errors,[]);
 console.log('PASS macOS session consent, retained last stop, localized time, visibility refresh, safe stop reasons');
 const link=await browser.newPage({offline:true});
 link.setDefaultTimeout(5000);
 link.on('pageerror',e=>errors.push(e.message));
 await link.goto(pathToFileURL(path.join(__dirname,'../ui/assets/mining-pools.json')).href);
 await link.evaluate(()=>{
   sessionStorage.setItem('zecmail.mining.active','1');
   window.ops=[];
   window.api=async(cmd,{req})=>{window.ops.push(req.op);return true;};
 });
 await link.addScriptTag({path:path.join(__dirname,'../ui/js/mining-link.js')});
 await link.click('#mining-status button:last-child');
 await link.waitForSelector('#mining-status',{state:'detached'});
 assert.deepEqual(await link.evaluate(()=>window.ops),['heartbeat','stop']);
 assert.deepEqual(errors,[]);
 console.log('PASS cross-page stop and mining status cleanup');
 }finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
