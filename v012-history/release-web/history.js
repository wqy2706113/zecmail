/* Transport for the standalone reader and for the sandboxed reader in Web.
   No IPC, request parameters, storage keys or wallet data cross this port. */
'use strict';
const HistoryReader=(()=>{
  const consent='ZecMail.PublicHistory.rpc.zecnero.org.v1';
  function controller(get,update){
    let worker,enabled=false,last,events=[];
    try{enabled=localStorage.getItem(consent)==='yes';}catch(_){}
    function push(message){
      if(message.events)events=message.events;
      last={...message,enabled};
      update(last);
    }
    function command(op){
      if(op==='snapshot'){if(last)update({...last,events});return;}
      if(!['start','retry','pause'].includes(op)||!worker)return;
      if(op!=='retry'){
        enabled=op==='start';
        try{
          if(enabled)localStorage.setItem(consent,'yes');else localStorage.removeItem(consent);
        }catch(_){}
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
      if(enabled)command('start');
      window.addEventListener('online',()=>{if(enabled)command('retry');});
    }catch(_){queueMicrotask(()=>push({phase:'error',why:'decoder'}));}
    return command;
  }
  function host(iframe,html){
    let port;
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
      port.onmessage=({data})=>{
        if(['start','pause','retry'].includes(data))command(data);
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
      port=e.ports[0];port.onmessage=event=>update(event.data);
      if(queued)port.postMessage(queued);
    });
    return op=>{if(port)port.postMessage(op);else queued=op;};
  }
  return {connect,host};
})();
