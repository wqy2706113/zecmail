/* Classic dedicated worker. The only outward RPC payloads are public chain
   lookups and an explicitly approved, durably journalled signed transaction. */
'use strict';
(()=>{
  const key=value=>typeof value==='string'&&/^[a-fA-F0-9]{64}$/.test(value);
  const amount=value=>typeof value==='string'&&/^(?:0|[1-9]\d{0,7})\.\d{8}$/.test(value);
  const amountUnits=v=>BigInt(v.replace('.',''));
  const validHeight=n=>Number.isSafeInteger(n)&&n>=0&&n<4294967295;
  const fail=message=>{throw Error(message);};
  let active=false,session,engine,approval,receiving,stopped=false,commitID=0,halted=false;
  let stage;
  const rpc=url=>globalThis.ZecRPC.create(url);
  async function probe(client){
    const tip=await client.probe();
    if(tip.chain!=='main'||!validHeight(tip.blocks)||!key(tip.hash))fail('NETWORK');
    return {chain:'main',blocks:tip.blocks,hash:tip.hash};
  }
  function run(op,fields={}) {
    const response=JSON.parse(engine.dispatch(JSON.stringify({...fields,op})));
    if(response.ok!==true)throw Error(typeof response.error==='string'?response.error:'WASM');
    return response.result;
  }
  async function init(archive) {
    if(engine||!crypto.subtle)fail('UNSUPPORTED');
    const compressed=Uint8Array.from(atob(archive),c=>c.charCodeAt(0));
    const bytes=await new Response(new Blob([compressed]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
    await wasm_bindgen({module_or_path:bytes});
    if(typeof wasm_bindgen.dispatch!=='function')fail('WASM');
    engine=wasm_bindgen;
    return true;
  }
  async function persist() {
    try {
      const record=await Vault.seal(session,run('save'));
      const token=++commitID;
      await new Promise((resolve,reject)=>{
        receiving={token,resolve,reject};
        postMessage({kind:'store',record,token,expected:session.revision});
      });
      session.revision=record.iv;
    }catch(e){
      halted=true;
      throw Error(['DUPLICATE','CONFLICT'].includes(e.message)?e.message:'STORAGE');
    }
  }
  const view=()=>run('view');
  async function sync(client) {
    stopped=false;
    let guard=run('guard_begin');
    const tip=await probe(client);
    let {height,hash,birthday}=view();
    if(!validHeight(birthday)||birthday<1||birthday>tip.blocks+1)fail('BIRTHDAY');
    if(height===null&&hash===null){
      const h=birthday-1;
      const known=await client('getblockhash',[h]);
      if(!key(known))fail('NETWORK');
      const tree=await client('z_gettreestate',[String(h)]);
      const first=run('init',{tree,hash:known});
      if(first.height!==h||first.hash!==known)fail('HASH');
      ({height,hash}=first);await persist();
    }
    if(!validHeight(height)||!key(hash)||height>tip.blocks||await client('getblockhash',[height])!==hash)fail('HASH');
    if(!validHeight(guard?.height)||!key(guard.hash)||tip.blocks<8356)fail('ZSYNC');
    if(guard.height>8355&&(guard.height>height||await client('getblockhash',[guard.height])!==guard.hash)){
      guard=run('guard_reset');
    }
    function protect(n,raw){
      const next=run('guard_block',{height:n,raw});
      if(next.height!==n||!key(next.hash))fail('ZSYNC');
      guard=next;
    }
    // Replaying the same seed can start after a hold. Ignore local forum
    // snapshots and validate the original bytes from the registry origin.
    while(!stopped&&guard.height<height){
      postMessage({kind:'progress',phase:'reservations',height:guard.height,total:height});
      const batch=await client.blocks(guard.height+1,Math.min(12,height-guard.height));
      for(const raw of batch){
        if(stopped)break;
        protect(guard.height+1,raw);
      }
      if(!stopped&&guard.height<height)await new Promise(resolve=>setTimeout(resolve,180));
    }
    if(!stopped&&guard.height===height&&guard.hash!==hash)fail('ZSYNC');
    const start=height;
    const progress=()=>postMessage({kind:'progress',height,total:tip.blocks,start});
    progress();
    while(!stopped&&height<tip.blocks) {
      const blockHeight=height+1;
      const raw=await client('getblock',[String(blockHeight),0]);
      if(stopped)break;
      if(typeof raw!=='string'||raw.length%2||!/^[a-fA-F0-9]+$/.test(raw))fail('NETWORK');
      const next=run('block',{height:blockHeight,raw});
      if(next.height!==blockHeight||!key(next.hash))fail('HASH');
      if(blockHeight>guard.height){
        protect(blockHeight,raw);
        if(guard.hash!==next.hash)fail('ZSYNC');
      }
      ({height,hash}=next);
      if((height-start)%25===0||height===tip.blocks){
        if(await client('getblockhash',[height])!==hash)fail('HASH');
        await persist();
      }
      progress();
    }
    if(stopped&&height<tip.blocks&&(height-start)%25!==0)await persist();
    if(!stopped){
      const latest=await probe(client);
      if(latest.blocks!==height||latest.hash!==hash||run('guard_check',{tip:latest}).ready!==true)fail('ZSYNC');
    }
    return {view:view(),tip,stopped};
  }
  async function preview(req){
    const {endpoint,to,subject,body,memo,kind}=req,mail=kind==='mail';
    if(approval||!['send','mail'].includes(kind)||(mail&&req.signMail!==true))fail('PREVIEW');
    const tip=await probe(rpc(endpoint));
    let q;
    try{
      q=run(mail?'mail_preview':'preview',mail?{to,subject,body,tip}:{to,amount:req.amount,memo,tip});
      if(q.kind!==kind||!q.id||typeof q.to!=='string'||!q.to||
        !amount(q.amount)||!amount(q.fee)||!amount(q.total)||amountUnits(q.amount)+amountUnits(q.fee)!==amountUnits(q.total)||
        !validHeight(q.expiry)||q.expiry<=tip.blocks)fail('PREVIEW');
      if(mail) {
        if(q.subject!==subject||q.body!==body||!Number.isSafeInteger(q.parts)||q.parts<1)fail('PREVIEW');
        // The Rust core verifies the input and extracts its Orchard receiver.
        // Unified addresses can therefore differ from the payment address.
        if(!/^nu1[a-z0-9]{20,1024}$/.test(q.to)||amountUnits(q.amount)!==54n*BigInt(q.parts))fail('PREVIEW');
        if(to.startsWith('{')){
          const {payload:p}=JSON.parse(to);
          if(p?.network!=='mainnet'||!key(p.public_key)||!p.reply_address||!p.alias)fail('PREVIEW');
          const pub=Uint8Array.from(p.public_key.match(/../g),pair=>parseInt(pair,16));
          const bytes=new Uint8Array(await crypto.subtle.digest('SHA-256',pub));
          q.fingerprint=Array.from(bytes,n=>n.toString(16).padStart(2,'0')).join('');
          q.alias=p.alias;q.reply_address=p.reply_address;
        }
      }else if(q.to!==to||q.memo!==memo||q.amount!==req.amount)fail('PREVIEW');
      approval={endpoint,id:q.id};
      return q;
    }catch(e){try{run('cancel');}catch(_){}throw e;}
  }
  async function approve(req) {
    const {endpoint,approved}=req,again=req.op==='rebroadcast';
    if(approved!==true)fail('PREVIEW');
    if(again){
      if(!key(req.txid)||!view().pending.some(p=>p.txid===req.txid))fail('PREVIEW');
    } else if(!approval||approval.endpoint!==endpoint||approval.id!==req.quote)fail('PREVIEW');
    const client=rpc(endpoint);
    const tip=await probe(client);
    let signed;
    if(again)signed=run('rebroadcast',{txid:req.txid,approved,tip});
    else {
      approval=null;
      signed=run('confirm',{id:req.quote,approved,tip});
    }
    await persist();
    const {raw,txid,expiry}=signed;
    if(typeof raw!=='string'||!/^[0-9a-fA-F]+$/.test(raw)||!key(txid)||!validHeight(expiry)||expiry<=tip.blocks||
      (again&&txid!==req.txid))fail('PREVIEW');
    // Generating an Orchard proof can take minutes. Keep the signed pending
    // record but do not broadcast against a tip we have not checked.
    const latest=await probe(client);
    if(latest.blocks!==tip.blocks||latest.hash!==tip.hash){
      run('guard_begin');fail('ZSTALE');
    }
    let accepted=false;
    try{accepted=await client('sendrawtransaction',[raw])===txid;}catch(_){/* May have reached the node. */}
    return {txid,accepted,view:view()};
  }
  async function handle(req) {
    const {op,endpoint,password,birthday}=req;
    if(op==='initWorker')return init(req.archive);
    if(!engine||halted)fail('LOCKED');
    if(op==='probe')return probe(rpc(endpoint));
    if(op==='unlock'||op==='import'){
      if(session)fail('LOCKED');
      const opened=await Vault.open(password,req.record);
      const unlocked=run('unlock',{data:opened.data});
      session=opened.session;
      if(op==='import'){session.revision=null;await persist();}
      return {id:session.id,view:unlocked};
    }
    if(op==='create'||op==='restore'){
      if(session)fail('LOCKED');
      const base=birthday||((await probe(rpc(endpoint))).blocks+1);
      if(!validHeight(base)||base<1||(op==='restore'&&!birthday))fail('BIRTHDAY');
      const next=await Vault.create(password);
      if(op==='restore'){
        const restored=run('restore',{phrase:req.phrase,birthday:base});
        session=next;await persist();
        return {id:session.id,view:restored};
      }
      const result=run('create',{birthday:base});
      const words=result.phrase.trim().split(/\s+/);
      if(words.length<12)fail('WASM');
      const index=crypto.getRandomValues(new Uint32Array(1))[0]%words.length;
      stage={index,word:words[index],session:next};
      return {words,index,birthday:base};
    }
    if(op==='finish'){
      if(!stage||req.approved!==true||req.word!==stage.word)fail('SEED');
      session=stage.session;stage=null;await persist();
      return {id:session.id,view:view()};
    }
    if(!session)fail('LOCKED');
    switch(op){
      case 'sync':return sync(rpc(endpoint));
      case 'rescan':
        if(!validHeight(birthday)||!birthday||req.approved!==true)fail('BIRTHDAY');
        run('rescan',{birthday});await persist();return view();
      case 'identity':
        if(req.approved!==true)fail('PREVIEW');
        run('identity',{alias:req.alias});await persist();return view();
      case 'preview':return preview(req);
      case 'confirm':case 'rebroadcast':return approve(req);
      case 'cancel':approval=null;return run('cancel');
      case 'view':return view();
      default:fail('ACTION');
    }
  }
  self.onmessage=async event=>{
    const req=event.data;
    if(req.op==='ack'){
      if(receiving&&req.token===receiving.token){
        const pending=receiving;receiving=null;
        if(req.saved===true)pending.resolve();else pending.reject(Error(req.error));
      }
      return;
    }
    if(req.op==='stop'){stopped=true;return;}
    if(active||halted){postMessage({kind:'error',serial:req.serial,error:'LOCKED'});return;}
    active=true;
    try{
      const result=await handle(req);
      postMessage({kind:'result',serial:req.serial,result});
    } catch(e){
      postMessage({kind:'error',serial:req.serial,error:String(e?.message||'WASM').slice(0,220),halted});
    } finally{req.password?.fill?.(0);active=false;}
  };
})();
