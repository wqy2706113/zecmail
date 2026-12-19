// A transport for public, mainnet chain reads and pre-signed transaction bytes.
// Never use any wallet RPC, authentication, cookies or an automatic fallback.
'use strict';
(()=>{
  const GENESIS='a958c0b223f80f8569abce5693a21f5c38ab5143bc49e169c8a1443ed6ee0195';
  const record=x=>x!==null && typeof x==='object' && !Array.isArray(x);
  const hash=x=>typeof x==='string' && /^[0-9a-f]{64}$/.test(x);
  const height=n=>Number.isSafeInteger(n)&&n>=0&&n<4294967295;
  const heightArg=x=>typeof x==='string'&&String(Number(x))===x&&height(Number(x));
  const hex=x=>typeof x==='string'&&x.length>=16&&x.length<=4000000&&x.length%2===0&&/^[a-f0-9]+$/i.test(x);
  const fail=()=>{throw Error('NETWORK')};
  const valid=(m,a)=>{
    if(!Array.isArray(a))return false;
    switch(m){
      case 'getblockchaininfo':case 'getbestblockhash':return a.length===0;
      case 'getblockhash':return a.length===1&&height(a[0]);
      case 'getblock':return a.length===2&&heightArg(a[0])&&a[1]===0;
      case 'z_gettreestate':return a.length===1&&heightArg(a[0]);
      case 'getrawtransaction':return (a.length===1||a.length===2&&a[1]===0)&&hash(a[0]);
      case 'sendrawtransaction':return a.length===1&&hex(a[0])&&/^05000080/i.test(a[0]);
      default:return false;
    }
  };
  const verify=(m,a,x)=>{
    if(m==='getblockchaininfo'){
      if(!record(x)||x.chain!=='main'||!height(x.blocks)||x.blocks===0||
         (x.bestblockhash!=null&&!hash(x.bestblockhash)))fail();
    }else if(m==='z_gettreestate'){
      if(!record(x)||x.height!==Number(a[0])||!hash(x.hash))fail();
    }else if(m==='getblock'||m==='getrawtransaction'){
      if(!hex(x))fail();
    }else if(!hash(x))fail();
    return x;
  };
  async function bounded(res){
    const max=4200000;
    if(!res.ok||Number(res.headers.get('content-length'))>max||!res.body)fail();
    const reader=res.body.getReader(),decoder=new TextDecoder('utf-8',{fatal:true});
    let n=0,s='';
    try{
      while(true){
        const {done,value}=await reader.read();
        if(done)break;
        n+=value.length;
        if(n>max){await reader.cancel();fail()}
        s+=decoder.decode(value,{stream:true});
      }
    }finally{reader.releaseLock()}
    return JSON.parse(s+decoder.decode());
  }
  function create(endpoint='https://rpc.zecnero.org'){
    let url;
    try{url=new URL(endpoint)}catch{fail()}
    if(url.username||url.password||url.hash||url.search||
       !(url.protocol==='https:'||url.protocol==='http:'&&['127.0.0.1','localhost','[::1]'].includes(url.hostname)))fail();
    let seq=0,connected=false;
    async function rpc(method,params=[]){
      if(!valid(method,params)||method==='sendrawtransaction'&&!connected)fail();
      const id=++seq,ctrl=new AbortController(),timer=setTimeout(()=>ctrl.abort(),method==='sendrawtransaction'?90000:35000);
      try{
        const res=await fetch(url.href,{method:'POST',credentials:'omit',mode:'cors',
          referrerPolicy:'no-referrer',redirect:'error',cache:'no-store',signal:ctrl.signal,
          headers:{'Content-Type':'application/json'},body:JSON.stringify({jsonrpc:'2.0',id,method,params})});
        const j=await bounded(res);
        if(!record(j)||j.id!==id||j.error!=null||j.jsonrpc!==undefined&&j.jsonrpc!=='2.0')fail();
        return verify(method,params,j.result);
      }catch{fail()}finally{clearTimeout(timer)}
    }
    rpc.probe=async()=>{
      connected=false;
      const [genesis,info]=await Promise.all([rpc('getblockhash',[0]),rpc('getblockchaininfo')]);
      if(genesis!==GENESIS)fail();
      const head=await rpc('getblockhash',[info.blocks]);
      if(info.bestblockhash!=null&&head!==info.bestblockhash)fail();
      connected=true;
      return {chain:'main',blocks:info.blocks,hash:head};
    };
    return rpc;
  }
  globalThis.ZecRPC=Object.freeze({create});
})();
