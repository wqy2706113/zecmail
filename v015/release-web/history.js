/* Transport for the standalone reader and for the sandboxed reader in Web.
   Only public history, bounded image bytes and digests cross this channel.
   No RPC URLs, credentials, storage keys or wallet data are exchanged. */
'use strict';
const HistoryReader=(()=>{
  let readerPort;
  // An opaque sandbox under file: may have no WebCrypto. The containing
  // document can compute a fixed SHA-256 on a bounded public block without
  // granting same-origin privileges or access to any wallet functionality.
  async function pictureHash(bytes){
    if(crypto.subtle)return crypto.subtle.digest('SHA-256',bytes);
    if(!readerPort||!bytes.length||bytes.length>1048576)throw Error('No verifier');
    return new Promise((resolve,reject)=>{
      const channel=new MessageChannel(),port=channel.port1;
      const fail=()=>{port.close();reject(Error('No verifier'));};
      const timeout=setTimeout(fail,5000);
      port.onmessage=({data})=>{
        clearTimeout(timeout);port.close();
        if(data instanceof ArrayBuffer&&data.byteLength===32)resolve(data);else fail();
      };
      const copy=bytes.slice().buffer;
      readerPort.postMessage({op:'picture-sha256',block:copy},[channel.port2,copy]);
    });
  }
  function controller(get,update){
    // A previous release's public-node consent must never start a scan.
    // Reuse the public block cache, and require a fresh choice on each open.
    let worker,enabled=false,shared=false,last,events=[];
    function push(message){
      if(message.events)events=message.events;
      last={...message,enabled,shared};
      update(last);
    }
    function command(op){
      if(op==='snapshot'){if(last)update({...last,events});return;}
      if(!['start','start-public','retry','pause'].includes(op)||!worker)return;
      if(op==='pause')enabled=false;
      else if(op!=='retry'){
        if(enabled)return;
        enabled=true;shared=op==='start-public';
      }
      if(enabled||op==='pause')worker.postMessage({op});
    }
    try{
      const code=Uint8Array.from(atob(get('history-engine')),ch=>ch.charCodeAt(0));
      const url=URL.createObjectURL(new Blob([code],{type:'application/javascript'}));
      worker=new Worker(url);URL.revokeObjectURL(url);
      worker.onerror=()=>{push({phase:'error',why:'decoder'});};
      worker.onmessage=({data})=>push(data);
      worker.postMessage({op:'init',archive:get('history-core')});
      window.addEventListener('online',()=>{if(enabled)command('retry');});
    }catch(_){queueMicrotask(()=>push({phase:'error',why:'decoder'}));}
    return command;
  }
  function host(iframe,html){
    let port,hashes=0,enabled=false;
    const get=id=>{
      const needle='<script id="'+id+'" type="application/octet-stream">';
      const start=html.indexOf(needle);
      if(start<0)throw Error('Reader module missing');
      const end=html.indexOf('<',start+needle.length);
      return html.slice(start+needle.length,end);
    };
    const command=controller(get,data=>port?.postMessage(data));
    iframe.addEventListener('load',()=>{
      port?.close();
      const channel=new MessageChannel();port=channel.port1;
      port.onmessage=async({data,ports})=>{
        if(['start','start-public','pause','retry'].includes(data)){
          if(data!=='retry')enabled=data!=='pause';
          command(data);return;
        }
        if(data?.op!=='picture-sha256'||ports.length!==1)return;
        const response=ports[0],block=data.block;
        if(!enabled||hashes>=3||!(block instanceof ArrayBuffer)||!block.byteLength||block.byteLength>1048576){
          response.postMessage(null);response.close();return;
        }
        hashes++;
        try{
          const digest=await crypto.subtle.digest('SHA-256',block);
          response.postMessage(digest,[digest]);
        }catch(_){response.postMessage(null);}
        finally{hashes--;response.close();}
      };
      iframe.contentWindow.postMessage('ZecMail-public-history', '*',[channel.port2]);
      command('snapshot');
    });
  }
  function connect(update){
    if(window.parent===window)return controller(id=>document.getElementById(id).textContent,update);
    let port,queued;
    window.addEventListener('message',e=>{
      if(port||e.source!==window.parent||e.data!=='ZecMail-public-history'||e.ports.length!==1)return;
      port=readerPort=e.ports[0];port.onmessage=event=>update(event.data);
      if(queued)port.postMessage(queued);
    });
    return op=>{if(port)port.postMessage(op);else queued=op;};
  }
  return {connect,host,pictureHash};
})();
