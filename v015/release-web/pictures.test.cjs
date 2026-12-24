// No sockets or browser storage. Synthetic verified content and malformed blocks.
'use strict';
const {test}=require('node:test'),assert=require('node:assert/strict');
const fs=require('node:fs'),path=require('node:path'),vm=require('node:vm');
const {createHash,webcrypto}=require('node:crypto');
const clean=require('./public.cjs');
const png=Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+XvbQAAAAASUVORK5CYII=','base64');
function cid(bytes){
  const block=Buffer.concat([Buffer.from([1,85,18,32]),createHash('sha256').update(bytes).digest()]);
  const bits=Array.from(block,b=>b.toString(2).padStart(8,'0')).join('')+'00';
  return 'b'+bits.match(/.{5}/g).map(s=>'abcdefghijklmnopqrstuvwxyz234567'[parseInt(s,2)]).join('');
}
function fixture(fetch){
  const program=fs.readFileSync(path.join(__dirname,'pictures.js'),'utf8');
  const source=program.replace('return {gallery};','return {get,shape};')+'\nPublicPictures';
  const history=fs.readFileSync(path.join(__dirname,'history.js'),'utf8');
  return vm.runInNewContext(history+'\n;'+source,{fetch,crypto:webcrypto,Blob,setTimeout,clearTimeout,AbortController});
}
const image={cid:cid(png),thumb:cid(png),width:1,height:1};
test('read-only public image gateways, verified raw CID and fallback on mismatching content',async()=>{
  const seen=[];
  const client=fixture(async(url,opt)=>{
    assert.equal(opt.credentials,'omit');assert.equal(opt.redirect,'error');
    assert.equal(opt.referrerPolicy,'no-referrer');assert.equal(opt.method,'GET');
    assert.equal(opt.cache,'no-store');assert.equal(opt.mode,'cors');
    seen.push(url);return new Response(seen.length===1?'incorrect':png);
  });
  const controller=new AbortController();
  const file=await client.get(image.cid,controller.signal);
  assert.deepEqual(seen,['https://ipfs.filebase.io','https://gateway.pinata.cloud'].map(g=>g+'/ipfs/'+image.cid+'?format=raw'));
  assert.equal(file.type,'image/png');assert.equal(file.width,1);
  assert.deepEqual(Buffer.from(await file.blob.arrayBuffer()),png);
  for(const key of [image.cid.toUpperCase(),image.cid+'/',image.cid.slice(0,-1)+'b','https://evil.invalid/']){
    await assert.rejects(client.get(key,controller.signal));
  }
  controller.abort();
  await assert.rejects(client.get(image.cid,controller.signal));
  assert.equal(seen.length,2);
});
test('reject mismatched CIDs, SVG, giant rasters, oversize and truncated blocks, and redirects',async()=>{
  const giant=Buffer.from(png);giant.writeUInt32BE(6001,16);
  const svg=Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"/>');
  const oversized=Buffer.alloc(1048577);
  for(const [bytes,key,redirected] of [[png,cid('other')],[giant,cid(giant)],[svg,cid(svg)],
      [oversized,cid(oversized)],[png.slice(0,10),cid(png.slice(0,10))],[png,cid(png),true]]){
    const client=fixture(async()=>{const res=new Response(bytes);if(redirected)Object.defineProperty(res,'redirected',{value:true});return res;});
    await assert.rejects(client.get(key,new AbortController().signal));
  }
  const {shape}=fixture();
  const gif=Buffer.from('R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==','base64');
  assert.equal(shape(gif).type,'image/gif');
  const animation=Buffer.concat([gif.slice(0,19),...Array(81).fill(gif.slice(19,-1)),gif.slice(-1)]);
  assert.throws(()=>shape(animation));
});
test('only recognized public image fields survive projection',()=>{
  const event={kind:'post',author:'1'.repeat(64),id:'2'.repeat(64),text:'ok'};
  const project=media=>clean({network:'mainnet',events:[{...event,media}]}).events[0].media;
  assert.deepEqual(project([{...image,url:'https://evil.invalid',secret:'private'}]),[image]);
  for(const media of [[{...image,cid:'not-a-cid'}],[{...image,width:0}],Array(10).fill(image),[{...image,width:6000,height:6000}]]){
    assert.equal(project(media),undefined);
  }
  assert.deepEqual(clean({network:'mainnet',events:[{...event,media:[image]},{kind:'delete',author:event.author,id:'4'.repeat(64),target:event.id}]}).events,[]);
});
