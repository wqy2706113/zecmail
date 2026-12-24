// Synthetic post stream in both release readers. Offline Playwright routes
// only, no wallet, private data, node, IPFS gateway or signing operation.
// Usage: node release-web/pictures-ui.cjs Viewer.html Web.html
'use strict';
const assert=require('node:assert/strict'),path=require('node:path');
const {pathToFileURL}=require('node:url'),{createHash}=require('node:crypto');
const {chromium}=require('playwright'),zlib=require('node:zlib');
const [viewer,web]=process.argv.slice(2);
function cid(b){
  const block=Buffer.concat([Buffer.from([1,85,18,32]),createHash('sha256').update(b).digest()]);
  const bits=Array.from(block,b=>b.toString(2).padStart(8,'0')).join('')+'00';
  return 'b'+bits.match(/.{5}/g).map(k=>'abcdefghijklmnopqrstuvwxyz234567'[parseInt(k,2)]).join('');
}
function png(red){
  const num=n=>{const b=Buffer.alloc(4);b.writeUInt32BE(n);return b;};
  const part=(type,b)=>{const chunk=Buffer.concat([Buffer.from(type),b]);return Buffer.concat([num(b.length),chunk,num(zlib.crc32(chunk))]);};
  return Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),part('IHDR',Buffer.concat([num(1),num(1),Buffer.from([8,2,0,0,0])])),
    part('IDAT',zlib.deflateSync(Buffer.from([0,red,0,0]))),part('IEND',Buffer.alloc(0))]);
}
const id=n=>n.toString(16).padStart(64,'0');
const image={cid:cid(png(49)),thumb:cid(png(25)),width:1,height:1};
const hidden={cid:cid(png(60)),thumb:cid(png(60)),width:1,height:1};
const events=[
  {kind:'post',id:id(1),author:id(100),text:'Post',height:2,media:[image]},
  {kind:'reply',id:id(2),author:id(100),text:'Reply',target:id(1),height:2,media:[hidden]},
  {kind:'post',id:id(3),author:id(101),text:'Deleted',height:2,media:[hidden]},
  {kind:'delete',id:id(4),author:id(101),target:id(3),height:2}
];
async function run(browser,pathName,embedded){
  const context=await browser.newContext({offline:true,serviceWorkers:'block',viewport:{width:390,height:820}});
  const page=await context.newPage();page.setDefaultTimeout(5500);
  const requests=[],errors=[];
  page.on('pageerror',e=>errors.push(e.message));
  let allow=false;
  await context.route(/^https?:/,async route=>{
    const req=route.request(),url=new URL(req.url()),key=url.pathname.split('/').at(-1);
    requests.push(req.url());
    if(!['ipfs.filebase.io','gateway.pinata.cloud'].includes(url.host)||req.method()!=='GET'||url.search!=='?format=raw'||
       key===hidden.cid||!Object.values(image).includes(key)||req.headers().cookie||req.headers().referer){
      errors.push(req.url());return route.abort();
    }
    const raw=allow&&url.hostname==='gateway.pinata.cloud'?png(key===image.cid?49:25):png(0);
    await route.fulfill({status:200,body:raw,contentType:'application/vnd.ipld.raw',headers:{'Access-Control-Allow-Origin':'*'}});
  });
  await page.addInitScript(({events})=>{
    window.Worker=class{
      postMessage({op}){
        if(!['init','start-public','pause','start'].includes(op))throw Error('Unexpected worker operation');
        setTimeout(()=>this.onmessage({data:{events,phase:op.startsWith('start')?'synced':'offline',first:1,last:2,target:2}}),0);
      }
    };
  },{events});
  await page.goto(pathToFileURL(path.resolve(pathName)).href);
  if(embedded)await page.click('#go-community');
  const host=embedded?page.frameLocator('iframe'):page;
  await host.locator('#history-public.primary').waitFor();
  assert.equal(await host.locator('.posts .post').count(),1);
  assert.equal(requests.length,0);
  await host.locator('#show-ipfs').uncheck();
  await host.locator('#history-public').click();
  await host.locator('#history-pause').waitFor();
  await page.waitForTimeout(180);
  assert.equal(requests.length,0);
  await host.locator('#show-ipfs').check();
  const tile=host.locator('.ipfs-picture');
  await tile.scrollIntoViewIfNeeded();
  await tile.filter({hasText:'重试'}).waitFor();
  assert.equal(requests.length,2);assert.equal(await tile.locator('img').count(),0);
  allow=true;await tile.click();await tile.locator('img').waitFor();
  assert.equal(requests.length,4);
  await tile.click();await host.locator('.ipfs-picture.expanded img').waitFor();
  assert.equal(requests.length,6);
  assert.ok(requests.slice(-2).every(url=>url.includes(image.cid)));
  await host.locator('#show-ipfs').uncheck();await tile.waitFor({state:'detached'});
  await host.locator('#history-pause').click();await host.locator('#history-public.primary').waitFor();
  assert.equal(requests.length,6);
  assert.deepEqual(errors,[]);
  console.log('PASS verified preview, full view, hidden replies and deleted images, stale CID, retry, offline and opt-out',embedded?'Web':'Viewer');
  await context.close();
}
(async()=>{
  const browser=await chromium.launch({channel:process.platform==='win32'?'msedge':undefined,headless:true,args:['--disable-background-networking','--no-first-run']});
  try{await run(browser,viewer,false);await run(browser,web,true);}
  finally{await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1;});
