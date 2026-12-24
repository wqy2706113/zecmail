/* Mainnet community only. Raw blocks and the decoder stay in this worker.
   Only public, signed forum events are indexed. No wallet operations. */
'use strict';
(()=>{
  const localNode='http://127.0.0.1:8732/',publicNode='https://rpc.zecnero.org/';
  let endpoint=publicNode;
  const GENESIS='a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195';
  const HASH=v=>typeof v==='string'&&/^[0-9a-f]{64}$/.test(v);
  const height=v=>Number.isSafeInteger(v)&&v>0&&v<4294967295;
  const error=k=>{throw Error(k);};
  const forum=new Set(['post','reply','reaction','repost','delete','profile']);
  const finite=n=>Number.isSafeInteger(n)&&n>=0?n:0;
  const text=(s,n)=>typeof s==='string'?s.slice(0,n):'';
  function project(e){
    if(!forum.has(e?.kind)||!HASH(e.id)||!HASH(e.author)||(e.network&&e.network!=='mainnet')||e.pending)return;
    const p={kind:e.kind,id:e.id,author:e.author,target:HASH(e.target)?e.target:'',created:finite(e.created),
      seq:finite(e.seq),text:text(e.text,24576)};
    if(e.kind==='profile')p.profile={name:text(e.profile?.name,96),bio:text(e.profile?.bio,512)};
    const attachments=Array.isArray(e.media)?e.media.length:finite(e.attachments);
    if(attachments){
      p.attachments=Math.min(40,attachments);
      if(['post','reply','repost'].includes(p.kind)&&Array.isArray(e.media)&&e.media.length<=9){
        p.media=e.media.map(m=>({cid:text(m?.cid,60),thumb:text(m?.thumb,60),width:finite(m?.width),height:finite(m?.height)}));
      }
    }
    return p;
  }
  function block(row,n){
    if(!row||row.height!==n||!height(n)||!HASH(row.hash)||!HASH(row.previous)||!Array.isArray(row.events))error('verify');
    if(n===1&&row.previous!==GENESIS)error('verify');
    return {height:n,hash:row.hash,previous:row.previous,events:row.events.map(project).filter(Boolean)};
  }
  let db=null,cacheIssue=false,first=0,last=0,target=0,sequence=0,updated=0,changed=true,drawn=0;
  const chain=new Map(),missingMedia=new Set();
  function publish(phase,why='',force=false){
    const state={phase,why,first,last,target,updated,cacheIssue,single:!batch};
    if(changed&&(force||Date.now()-drawn>=700)){
      const events=[];
      for(let i=first;i&&i<=last;i++)for(const e of chain.get(i)?.events||[])events.push({...e,height:i});
      state.events=events;changed=false;drawn=Date.now();
    }
    postMessage(state);
  }
  function transaction(mode,run){
    return new Promise((resolve,reject)=>{
      const tx=db.transaction('blocks',mode);
      const value=run(tx.objectStore('blocks'));
      tx.oncomplete=()=>resolve(value?.result);
      tx.onerror=tx.onabort=()=>reject(Error('storage'));
    });
  }
  async function save(rows,cut=null){
    if(!db)return;
    try{
      await transaction('readwrite',s=>{
        if(cut!==null)s.delete(IDBKeyRange.lowerBound(cut,true));
        for(const row of rows)s.put(row);
      });
    }catch(_){cacheIssue=true;db.close();db=null;}
  }
  async function restore(){
    try{
      db=await new Promise((resolve,reject)=>{
        const open=indexedDB.open('ZecMail-Public-ZSOCIAL1-v1',1);
        open.onupgradeneeded=()=>open.result.createObjectStore('blocks',{keyPath:'height'});
        open.onsuccess=()=>resolve(open.result);open.onerror=open.onblocked=()=>reject(Error('storage'));
      });
      const rows=await transaction('readonly',s=>s.getAll());
      for(const raw of rows.reverse()){
        let row;
        try{row=block(raw,raw.height);}catch(_){break;}
        if(first&&(row.height!==first-1||row.hash!==chain.get(first).previous))break;
        if(!last)last=row.height;
        first=row.height;chain.set(row.height,row);
        // v0.1.4 cached counts only. Re-read just the affected heights on next sync.
        if(row.events.some(e=>e.attachments&&!e.media))missingMedia.add(row.height);
      }
      if(rows.length!==chain.size){
        // Discard only discontinuous or corrupted public cache rows.
        await transaction('readwrite',s=>{for(const row of rows)if(!chain.has(row.height))s.delete(row.height);});
      }
    }catch(_){cacheIssue=true;db=null;}
    target=last;publish('offline','',true);
  }
  let archive,loaded=false,batch=true,active=false,running=false,timer,request,epoch=0,retries=0;
  const sleep=n=>new Promise(resolve=>setTimeout(resolve,n));
  function check(version){if(!active||version!==epoch)error('paused');}
  async function decoder(){
    if(loaded)return;
    try{
      const data=Uint8Array.from(atob(archive),c=>c.charCodeAt(0));
      const bytes=await new Response(new Blob([data]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
      await wasm_bindgen({module_or_path:bytes});
      if(typeof wasm_bindgen.read_block!=='function')error('decoder');
      archive=null;loaded=true;
    }catch(_){error('decoder');}
  }
  async function rpc(version,method,params){
    check(version);
    // Construct every request here. There is no generic RPC bridge.
    if(!['getblockchaininfo','getblockhash','getblock'].includes(method))error('network');
    const queries=params.map(p=>({jsonrpc:'2.0',id:++sequence,method,params:p}));
    const many=queries.length>1;
    const ctrl=request=new AbortController(),timeout=setTimeout(()=>ctrl.abort(),many?50000:30000);
    try{
      const res=await fetch(endpoint,{method:'POST',credentials:'omit',mode:'cors',cache:'no-store',
        referrerPolicy:'no-referrer',redirect:'error',signal:ctrl.signal,headers:{'Content-Type':'application/json'},
        body:JSON.stringify(many?queries:queries[0])});
      if(res.status===429)error('limited');
      if(many&&[400,405,413,415,422,501].includes(res.status))error('batch');
      if(!res.ok||!res.body)error('network');
      const max=(method==='getblock'?4100000:64000)*queries.length;
      if(Number(res.headers.get('content-length'))>max)error('network');
      const reader=res.body.getReader(),decoder=new TextDecoder('utf8',{fatal:true});
      let data='',len=0;
      try{
        while(true){
          const {done,value}=await reader.read();if(done)break;
          len+=value.length;
          if(len>max){await reader.cancel();error('network');}
          data+=decoder.decode(value,{stream:true});
        }
      }finally{reader.releaseLock();}
      check(version);
      const reply=JSON.parse(data+decoder.decode());
      if(many&&!Array.isArray(reply))error('batch');
      const out=many?reply:[reply];
      if(out.length!==queries.length)error(many?'batch':'network');
      return queries.map(q=>{
        const r=out.find(x=>x?.id===q.id);
        if(!r||r.error!=null||r.result==null)error(many?'batch':'network');
        return r.result;
      });
    }finally{clearTimeout(timeout);if(request===ctrl)request=null;}
  }
  async function hashAt(version,n){
    const [hash]=await rpc(version,'getblockhash',[[n]]);
    if(!HASH(hash))error('verify');
    return hash;
  }
  async function anchor(version){
    if(await hashAt(version,0)!==GENESIS)error('verify');
    const [info]=await rpc(version,'getblockchaininfo',[[]]);
    if(info?.chain!=='main'||!height(info.blocks))error('verify');
    const tip=await hashAt(version,info.blocks);
    if(info.bestblockhash!=null&&info.bestblockhash!==tip)error('fork');
    target=info.blocks;
    if(last>target)error('behind');
    // Locate a common ancestor. Do not change the cache for a lagging node.
    if(last&&(last===target?tip:await hashAt(version,last))!==chain.get(last).hash){
      let lo=first-1,hi=last;
      while(hi-lo>1){
        const mid=Math.floor((lo+hi)/2);
        if(await hashAt(version,mid)===chain.get(mid).hash)lo=mid;else hi=mid;
      }
      if(await hashAt(version,target)!==tip)error('fork');
      check(version);
      const keep=lo>=first?lo:0;
      for(let n=last;n>keep&&n>=first;n--){chain.delete(n);missingMedia.delete(n);}
      last=keep;if(!last)first=0;
      await save([],keep);changed=true;publish('scanning','',true);
    }
    return tip;
  }
  function parse(n,raw){
    if(typeof raw!=='string'||!raw.length||raw.length>4000000||raw.length%2||!/^[0-9a-f]+$/i.test(raw))error('verify');
    const response=JSON.parse(wasm_bindgen.read_block(JSON.stringify({height:n,raw})));
    if(response?.ok!==true)error('verify');
    return block(response.result,n);
  }
  async function recoverMedia(version){
    const n=missingMedia.values().next().value;
    const [raw]=await rpc(version,'getblock',[[String(n),0]]);
    const row=parse(n,raw),previous=chain.get(n);
    if(!previous||row.hash!==previous.hash||row.previous!==previous.previous)error('fork');
    check(version);await save([row]);
    chain.set(n,row);missingMedia.delete(n);changed=true;
    publish(active?'scanning':'offline');
  }
  async function extend(version,tip){
    const upwards=last>0&&last<target;
    const start=upwards?last+1:first?first-1:target;
    const size=Math.min(batch?12:1,upwards?target-last:start);
    const nums=Array.from({length:size},(_,i)=>start+(upwards?i:-i));
    const anchorHash=upwards?chain.get(last).hash:first?chain.get(first).previous:tip;
    let raw;
    try{raw=await rpc(version,'getblock',nums.map(n=>[String(n),0]));}
    catch(e){
      check(version);
      if(nums.length>1&&['batch','Failed to fetch'].includes(e.message)){batch=false;return;}
      throw e;
    }
    let expected=anchorHash;
    const rows=[];
    for(const [i,n] of nums.entries()){
      const row=parse(n,raw[i]);
      if((upwards?row.previous:row.hash)!==expected)error('fork');
      expected=upwards?row.hash:row.previous;rows.push(row);
    }
    if(upwards){
      const top=nums.at(-1);
      if(expected!==(top===target?tip:await hashAt(version,top)))error('fork');
    }
    check(version);
    // Stage the complete linked batch before allowing its events into the feed.
    await save(rows);
    for(const row of rows){
      first=first?Math.min(first,row.height):row.height;last=Math.max(last,row.height);
      chain.set(row.height,row);if(row.events.length)changed=true;
    }
    retries=0;updated=Date.now();publish(active?'scanning':'offline');
  }
  async function poll(){
    if(running||!active)return;
    running=true;const version=epoch;
    const shared=endpoint===publicNode;
    let delay=shared?60000:30000;
    try{
      await initialized;check(version);publish('checking');
      await decoder();check(version);
      const tip=await anchor(version),started=Date.now();
      check(version);publish('scanning');
      while(first!==1||last!==target||missingMedia.size){
        check(version);
        if(missingMedia.size&&last===target)await recoverMedia(version);
        else await extend(version,tip);
        if(Date.now()-started>60000){delay=200;return;}
        if(first!==1||last!==target||missingMedia.size)await sleep(shared?(batch?500:250):(batch?250:170));
      }
      check(version);updated=Date.now();retries=0;publish('synced','',true);
    }catch(e){
      if(active&&version===epoch){
        const why=['verify','fork','behind','limited','decoder'].includes(e.message)?e.message:'network';
        delay=why==='limited'?60000:Math.min(90000,5000*2**Math.min(5,retries++));
        publish('error',why,true);
        if(why==='decoder')active=false;
      }
    }finally{
      running=false;if(active)timer=setTimeout(poll,version!==epoch?0:delay);
    }
  }
  const initialized=restore();
  self.onmessage=({data})=>{
    if(data.op==='init'){archive=data.archive;return;}
    if(data.op==='pause'){clearTimeout(timer);epoch++;active=false;request?.abort();publish('offline','',true);return;}
    if(!active&&(data.op==='start'||data.op==='start-public')){
      endpoint=data.op==='start-public'?publicNode:localNode;
      batch=true;
      active=true;retries=0;poll();
    }else if(data.op==='retry'&&active){
      clearTimeout(timer);poll();
    }
  };
})();
