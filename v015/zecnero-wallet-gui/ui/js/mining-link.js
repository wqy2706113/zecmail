// Only a running session can display the persistent Stop control.
(()=>{
  'use strict';
  const android=/Android/i.test(navigator.userAgent)&&typeof window.__TAURI__?.core?.invoke==='function';
  const available=android||!/Android|iPhone|iPad|iPod/i.test(navigator.userAgent);
  const tr=(en,zh,ko)=>{const lang=window.ZecI18n?.locale()||document.documentElement.lang;
    return lang.startsWith('zh')?zh:lang.startsWith('ko')?ko:window.ZecI18n?.t?.(en)||en;};
  const open=()=>go('mining.html');
  window.ZMiningLink=Object.freeze({available,open,title:()=>tr('Mining','挖矿','채굴')});
  if(!available||location.pathname.endsWith('/mining.html'))return;
  const key='zecmail.mining.active';
  let timer,bar,checking=false;
  function clear(){
    clearInterval(timer);timer=null;bar?.remove();bar=null;
    try{sessionStorage.removeItem(key);}catch{}
  }
  async function pulse(){
    if(checking||android&&document.hidden)return;
    checking=true;
    try{
      if(!await api('mining',{req:{op:'heartbeat'}})){clear();return;}
      if(bar)return;
      bar=document.createElement(android?'div':'aside');bar.id='mining-status';
      const openBtn=document.createElement('button'),stop=document.createElement('button');
      openBtn.textContent=tr('● Mining','● 挖矿中','● 채굴 중'); openBtn.onclick=open;
      stop.textContent=tr('■ Stop','■ 停止','■ 중지');
      if(android){
        const locale=window.ZecI18n?.locale()||document.documentElement.lang;
        const labels={fr:['Minage','Arrêter'],ja:['マイニング','停止'],it:['Mining','Ferma'],de:['Mining','Stoppen']};
        if(Object.hasOwn(labels,locale)){
          openBtn.textContent='● '+labels[locale][0];
          stop.textContent='■ '+labels[locale][1];
        }
        bar.dataset.android='';
        if(!timer)timer=setInterval(pulse,5000);
      }
      stop.onclick=async()=>{try{await api('mining',{req:{op:'stop'}});clear();}catch{open();}};
      bar.append(openBtn,stop);document.body.append(bar);
    }catch{/* Android also exposes Stop in the notification. */}
    finally{checking=false;}
  }
  if(android){
    // Android may recreate the WebView with empty sessionStorage. Only ask
    // about an existing session. Never start, resume or reinstall.
    document.addEventListener('visibilitychange',()=>{if(!document.hidden)pulse();});
    pulse();
    return;
  }
  try{
    if(sessionStorage.getItem(key)==='1'){timer=setInterval(pulse,10000);pulse();}
  }catch{}
})();
