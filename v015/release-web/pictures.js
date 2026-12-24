/* Read-only public post images. No wallet messages, user-provided URLs,
   redirects, persistent downloads, pinning API or private attachments. */
'use strict';
const PublicPictures=(()=>{
  const gateways=['https://ipfs.filebase.io','https://gateway.pinata.cloud'];
  const maxBytes=1048576,maxPixels=24000000;
  const invalid=()=>{throw Error('Invalid IPFS picture');};
  function cid(bytes){
    const alphabet='abcdefghijklmnopqrstuvwxyz234567';
    let out='b',bits=0,value=0;
    for(const byte of [1,0x55,0x12,32,...bytes]){
      value=(value<<8)|byte;bits+=8;
      while(bits>=5){bits-=5;out+=alphabet[value>>>bits&31];}
    }
    if(bits)out+=alphabet[(value<<(5-bits))&31];
    return out;
  }
  // The native publisher strips metadata and re-encodes to PNG, JPEG or GIF.
  // Bound raster dimensions and animation work before invoking an image decoder.
  function shape(b){
    if(!b.length||b.length>maxBytes)invalid();
    const view=new DataView(b.buffer,b.byteOffset,b.byteLength);
    const word=(i,little=false)=>view.getUint16(i,little);
    const int=i=>view.getUint32(i);
    const dimensions=(type,width,height)=>{
      if(!width||!height||Math.max(width,height)>6000||width*height>maxPixels)invalid();
      return {type:'image/'+type,width,height};
    };
    if(int(0)===0x89504e47&&int(4)===0x0d0a1a0a&&int(8)===13&&int(12)===0x49484452){
      for(let i=8;i+12<=b.length;){
        const type=int(i+4);i+=12+int(i);
        if(type===0x6163544c||i>b.length)invalid(); // No animated PNG.
        if(type===0x49454e44&&i===b.length)return dimensions('png',int(16),int(20));
      }
    }else if(word(0)===0xffd8&&word(b.length-2)===0xffd9){
      for(let i=2;i+8<b.length;){
        if(b[i++]!==255)invalid();
        const marker=b[i++],n=word(i);
        if(n<2||i+n>b.length)invalid();
        if(marker===0xc0&&n>=8)return dimensions('jpeg',word(i+5),word(i+3));
        if(marker!==0xdb&&marker!==0xc4&&marker!==0xdd&&(marker<0xe0||marker>0xef))invalid();
        i+=n;
      }
    }else if(int(0)===0x47494638&&[0x3761,0x3961].includes(word(4))){
      const w=word(6,true),h=word(8,true);
      const result=dimensions('gif',w,h);
      const palette=flags=>(flags&128)?6<<(flags&7):0;
      let frames=0,i=13+palette(b[10]);
      while(i<b.length){
        const tag=b[i++];
        if(tag===0x3b&&frames&&i===b.length)return result;
        if(tag===0x21)i++; // Extension label.
        else if(tag===0x2c){
          const fw=word(i+4,true),fh=word(i+6,true);
          if(!fw||!fh||word(i,true)+fw>w||word(i+2,true)+fh>h||
             ++frames>80||frames*w*h>maxPixels)invalid();
          i+=10+palette(b[i+8]); // Descriptor, optional palette and LZW size.
        }else invalid();
        while(i<b.length&&b[i])i+=1+b[i];
        i++;
      }
    }
    invalid();
  }
  async function read(response){
    if(!response.ok||!response.body||response.redirected||Number(response.headers.get('content-length'))>maxBytes)invalid();
    const stream=response.body.getReader(),parts=[];
    let length=0;
    try{
      for(;;){
        const {done,value}=await stream.read();
        if(done)break;
        length+=value.byteLength;
        if(length>maxBytes){await stream.cancel();invalid();}
        parts.push(value);
      }
    }finally{stream.releaseLock();}
    const bytes=new Uint8Array(length);
    let i=0;
    for(const part of parts){bytes.set(part,i);i+=part.byteLength;}
    return bytes;
  }
  async function get(key,signal){
    if(!/^bafkrei[a-h][a-z2-7]{50}[aeimquy4]$/.test(key))invalid();
    for(const gateway of gateways){
      if(signal.aborted)invalid();
      const controller=new AbortController();
      const cancel=()=>controller.abort(),timer=setTimeout(cancel,12000);
      signal.addEventListener('abort',cancel,{once:true});
      try{
        const response=await fetch(gateway+'/ipfs/'+key+'?format=raw',{
          signal:controller.signal,method:'GET',mode:'cors',credentials:'omit',redirect:'error',
          referrerPolicy:'no-referrer',cache:'no-store',headers:{Accept:'application/vnd.ipld.raw'}});
        const bytes=await read(response);
        if(signal.aborted||cid(new Uint8Array(await HistoryReader.pictureHash(bytes)))!==key)invalid();
        const info=shape(bytes);
        return {...info,blob:new Blob([bytes],{type:info.type})};
      }catch(_){/* One alternate read-only gateway, then a manual retry. */}
      finally{cancel();clearTimeout(timer);signal.removeEventListener('abort',cancel);}
    }
    invalid();
  }

  function gallery(tr,allowed){
    // Queue only visible media. A rebuilt feed can reuse a pending request or
    // one of twelve recently verified blocks. Never persist reading history.
    const cache=new Map(),failed=new Map(),pending=new Map(),tiles=new Map();
    let active=false,scheduled=0;
    const schedule=()=>{if(!scheduled)scheduled=setTimeout(pump,70);};
    function visible(tile){
      const box=tile.node;
      return active&&!document.hidden&&tile.intersects&&box.isConnected&&
        box.getClientRects().length>0&&!box.closest('[hidden],details:not([open])')&&
        (!document.querySelector('dialog[open]')||box.closest('dialog[open]'))&&allowed(tile.post);
    }
    const observer=new IntersectionObserver(items=>{
      for(const entry of items){
        const tile=tiles.get(entry.target);
        if(!tile)continue;
        tile.intersects=entry.isIntersecting;
        if(!entry.isIntersecting)reset(tile);
      }
      schedule();
    });
    function reset(tile){
      if(tile.url)URL.revokeObjectURL(tile.url);
      tile.url=null;tile.state='idle';tile.key=tile.item.thumb;tile.expanded=false;tile.node.title='';
      tile.node.classList.remove('expanded');
      tile.node.textContent=tr('IPFS 图片','IPFS image');
    }
    function error(tile){
      tile.state='error';
      tile.node.textContent=tr('暂时无法加载 · 重试','Image unavailable · Retry');
    }
    function show(tile,file){
      const {node,item}=tile,large=tile.key===item.cid;
      if(large&&(file.width!==item.width||file.height!==item.height)){error(tile);return;}
      const image=new Image();
      image.alt=tr('公开帖子图片','Public post image');
      const url=tile.url=URL.createObjectURL(file.blob);
      image.onload=image.onerror=()=>{
        URL.revokeObjectURL(url);
        if(tile.url!==url)return;
        tile.url=null;
        if(!image.naturalWidth||image.naturalWidth!==file.width||image.naturalHeight!==file.height){error(tile);return;}
        if(!visible(tile)){reset(tile);return;}
        tile.state='ready';node.replaceChildren(image);node.classList.toggle('expanded',large&&tile.expanded);
        node.title=tile.expanded?tr('收起','Collapse'):tr('查看原图','View original');
      };
      image.src=url;
    }
    function transfer(key){
      const control=new AbortController();
      const job={control};pending.set(key,job);
      job.promise=get(key,control.signal).then(file=>{
        if(control.signal.aborted)return;
        if(cache.size>=12)cache.delete(cache.keys().next().value);
        cache.set(key,file);return file;
      },()=>{
        if(control.signal.aborted)return;
        if(failed.size>=64)failed.delete(failed.keys().next().value);
        failed.set(key,Date.now()+30000);
      }).finally(()=>{
        if(pending.get(key)===job)pending.delete(key);
        schedule();
      });
      return job;
    }
    function pump(){
      scheduled=0;
      for(const [node,tile] of tiles){
        if(!node.isConnected){observer.unobserve(node);tiles.delete(node);reset(tile);continue;}
        if(tile.state!=='idle'||!visible(tile))continue;
        const key=tile.key;
        if(failed.get(key)>Date.now()){error(tile);continue;}
        if(!pending.has(key)&&!cache.has(key)&&pending.size>=3)continue;
        tile.state='loading';
        node.textContent=tr('正在加载…','Loading…');
        if(cache.has(key)){show(tile,cache.get(key));continue;}
        const job=pending.get(key)||transfer(key);
        job.promise.then(file=>{
          if(job.control.signal.aborted||tile.state!=='loading'||tile.key!==key)return;
          if(!visible(tile)){reset(tile);return;}
          if(file)show(tile,file);else error(tile);
        });
      }
    }
    function set(enabled){
      if(active===enabled)return;
      active=enabled;
      if(active){schedule();return;}
      for(const job of pending.values())job.control.abort();
      pending.clear();cache.clear();failed.clear();
      for(const tile of tiles.values())reset(tile);
    }
    function make(post){
      const grid=document.createElement('div');grid.className='ipfs-grid';
      for(const item of post.media){
        const node=document.createElement('button');
        node.type='button';node.className='ipfs-picture';
        const tile={node,item,post:post.id,intersects:false};
        reset(tile);
        node.addEventListener('click',()=>{
          if(tile.state==='ready'){
            const expand=!tile.expanded;
            reset(tile);tile.expanded=expand;tile.key=expand?item.cid:item.thumb;
          }else if(tile.state==='error'){
            failed.delete(tile.key);cache.delete(tile.key);tile.state='idle';
          }
          schedule();
        });
        grid.append(node);tiles.set(node,tile);observer.observe(node);
      }
      return grid;
    }
    new MutationObserver(schedule).observe(document.body,{childList:true,subtree:true,attributes:true,attributeFilter:['open','hidden']});
    document.addEventListener('visibilitychange',schedule);
    return {make,set};
  }
  return {gallery};
})();
