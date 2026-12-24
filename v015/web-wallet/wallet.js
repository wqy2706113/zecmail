/* Main document. No signing capability is exposed to the reader iframe.
   Plain passwords are transferred once, secrets never go to storage or RPC. */
(function(){
  'use strict';
  const $=id=>document.getElementById(id),app=$('app'),modal=$('dialog'),alertBar=$('alert');
  let english=false,tab='home',mode='new',wallet=null,account='',vaults=[],tip=null;
  const ownNode='http://127.0.0.1:8732/',publicNode='https://rpc.zecnero.org/';
  let endpoint=publicNode,worker=null,ready=null,serial=0,calling=null,lockedTimer,hiddenTimer;
  let busy=false,signing=false,progress,stopButton,reader,readerURL,mailMode='inbox',replyTo='',noticeTimer,storeOK=true;
  let draft=null;
  const tr=(zh,en)=>english?en:zh;
  const paths={
    home:'M3 4h18v16H3zM3 10h18M10 10v10',receive:'M4 13v7h16v-7M12 3v12m-5-5 5 5 5-5',
    send:'M2 10 22 2l-8 20-3-9zM11 13 22 2',mail:'M3 4h18v16H3zM3 5l9 8 9-8',
    community:'M3 4h18v13H9l-5 4v-4H3zM7 9h10M7 13h6',studio:'M4 16 16 4q1.5-1.5 3 0l1 1q1.5 1.5 0 3L8 20l-5 1zM13 7l4 4M14 20h7',
    market:'M5 3v18M2 7h6v9H2zM18 3v18M15 9h6v10h-6z',
    settings:'M3 6h9m5 0h4M3 18h5m5 0h8M12 3h5v6h-5zM8 15h5v6H8z',
    lock:'M5 10h14v11H5zM8 10V7a4 4 0 1 1 8 0v3M12 14v3',
    sync:'M3 10a9 9 0 0 1 15-5l3 3M21 3v5h-5M21 14a9 9 0 0 1-15 5l-3-3M3 21v-5h5',
    copy:'M8 8h12v13H8zM4 16V3h11',shield:'M3 6l9-4 9 4v6q0 6-9 10-9-4-9-10zM8 12l3 3 5-6'};
  const icon=k=>{
    const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg'),path=document.createElementNS(ns,'path');
    svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('aria-hidden','true');path.setAttribute('d',paths[k]);svg.append(path);return svg;
  };
  const name=k=>({
    home:tr('钱包','Wallet'),receive:tr('接收','Receive'),send:tr('发送','Send'),mail:tr('邮箱','Mail'),
    community:tr('社区','Community'),studio:tr('像素画室','Pixel studio'),market:tr('身份市场','Z Market'),
    settings:tr('设置与备份','Settings & backup'),lock:tr('锁定钱包','Lock wallet'),sync:tr('同步钱包','Sync wallet'),
    open:tr('解锁','Unlock'),new:tr('新建钱包','Create'),restore:tr('恢复','Restore'),
    inbox:tr('收件箱','Inbox'),compose:tr('写邮件','Compose'),card:tr('邮箱名片','Mail card'),
    backup:tr('导出加密备份','Save encrypted backup'),cancel:tr('取消','Cancel'),close:tr('关闭','Close')
  })[k];
  function el(tag,c,...kids){const n=document.createElement(tag);n.className=c;n.append(...kids);return n;}
  const txt=(zh,en)=>el('p','dim',tr(zh,en));
  const warn=(zh,en)=>el('p','warning',tr(zh,en));
  const title=(zh,en)=>el('h2','',tr(zh,en));
  const row=(...children)=>el('div','row',...children);
  const panel=(...children)=>el('section','panel',...children);
  const order=(label,value)=>el('div','order',el('span','dim',label),el('code','',String(value??'—')));
  const money=value=>value+' ZMR';
  const short=id=>String(id).slice(0,7)+'…'+String(id).slice(-5);
  const nodeName=()=>{try{return new URL(endpoint).origin;}catch(_){return '—';}};
  function toast(value,bad=false){
    clearTimeout(noticeTimer);alertBar.className=bad?'bad':'';
    alertBar.textContent=value;alertBar.hidden=false;noticeTimer=setTimeout(()=>{alertBar.hidden=true;},7000);
  }
  function fail(key){throw Error(key);}
  function errorText(e){
    const errors={
      STORAGE:tr('浏览器未能保存加密钱包。请检查存储权限和剩余空间。','The browser could not save the encrypted wallet. Check storage access and free space.'),
      VAULT:tr('口令不正确或加密备份已损坏。','Incorrect passphrase or damaged backup.'),
      PASSWORD:tr('请使用至少 12 个字符的口令，并确认两次输入一致。','Use at least 12 characters and enter the same passphrase twice.'),
      REQUIRED:tr('请完整填写字段。','Complete the required fields.'),
      SEED:tr('单词不匹配，请核对备份。','The word does not match. Check the backup.'),
      NETWORK:tr('无法核对主网信息。请检查节点、网络和浏览器的跨域限制。','Cannot verify mainnet information. Check the node, network and CORS.'),
      HASH:tr('节点区块与本地记录不同。请核实节点，必要时在设置中重新扫描。','Chain data differs from local history. Verify the node before rescanning in Settings.'),
      ZSYNC:tr('钱包与链上锁单尚未核对到同一区块。请同步钱包后再发送。','Wallet and identity and pin reservations are not verified at the same tip. Sync the wallet before sending.'),
      ZHELD:tr('Z 身份与置顶锁单已保留部分资金，其余资金不足或原交易使用了保留资金。请在原设备处理订单或等过期后同步。','An identity or pin reservation protects funds needed for this transaction. Complete it on the original device or sync after expiry.'),
      ZNOTE:tr('本地收款记录未通过核验。请在设置中重新扫描。','A local note failed validation. Rescan in Settings.'),
      ZSTALE:tr('签名期间区块已更新。交易已保存，尚未广播。请同步后核对原交易。','The chain changed during signing. This saved transaction was not submitted. Sync and review the original.'),
      PREVIEW:tr('交易预览失效。请同步并重新核对。','Invalid preview. Sync and review again.'),
      AMOUNT:tr('请输入正数 ZMR，最多 8 位小数。','Enter a positive ZMR amount with at most eight decimals.'),
      CONFLICT:tr('其他标签页已更新钱包。请重新解锁。','Another tab updated this wallet. Unlock it again.'),
      DUPLICATE:tr('此钱包已保存在浏览器中。请直接解锁，避免覆盖较新记录。','This wallet exists in the browser. Unlock it instead of overwriting newer data.'),
      BIRTHDAY:tr('请填写有效的起始区块高度。','Enter a valid starting block.'),
      UNSUPPORTED:tr('请使用支持 WebCrypto、WASM 和本地存储的现代浏览器。','Use a modern browser with WebCrypto, WebAssembly and local storage.'),
      WASM:tr('钱包模块无法加载，请检查文件完整性与浏览器支持。','Cannot load the wallet module. Check file integrity and browser support.'),
      LOCKED:tr('请重新解锁钱包。','Unlock your wallet again.'),
      ENDPOINT:tr('节点仅支持 HTTPS 或本机回环地址。','Use HTTPS or a local loopback node.'),
      ALIAS:tr('别名需 3 至 32 位小写字母、数字、短横或下划线，首尾须为字母或数字。','Use 3–32 lowercase letters, digits, hyphens or underscores, starting and ending with a letter or digit.')
    };
    return Object.hasOwn(errors,e.message)?errors[e.message]:String(e.message||'Error').slice(0,220);
  }
  function button(label,action,c='button',glyph){
    const b=el('button',c,...(glyph?[icon(glyph)]:[]),label);b.type='button';
    b.addEventListener('click',async()=>{
      if(b.disabled||busy||!b.isConnected||(b.consent&&!b.consent.checked))return;
      busy=true;const original=b.disabled;b.disabled=true;
      app.setAttribute('aria-busy','true');
      try{await action();}
      catch(e){
        if(e.message!=='CLOSED'){
          if(!wallet&&modal.open&&$('setup-word'))$('setup-error').textContent=errorText(e);
          else if(modal.open){const err=el('p','warning',errorText(e));modal.append(err);err.scrollIntoView({block:'nearest'});}
          else toast(errorText(e),true);
        }
      }
      finally{busy=false;b.disabled=original||!!(b.consent&&!b.consent.checked);app.removeAttribute('aria-busy');}
    });
    return b;
  }
  function field(id,label,type='text',value=''){
    const input=el(type==='area'?'textarea':'input','control');input.id=id;
    if(type!=='area')input.type=type;
    input.autocomplete='off';input.spellcheck=false;input.autocapitalize='off';input.value=value;
    if(type==='password')input.maxLength=512;
    return el('label','field',el('span','',label),input);
  }
  const read=id=>$(id).value.trim();
  function integer(id,optional=false){
    const num=read(id);
    if(optional&&!num)return null;
    if(!/^[1-9]\d{0,9}$/.test(num)||Number(num)>=4294967295)fail('BIRTHDAY');
    return Number(num);
  }
  function check(label,target) {
    const input=el('input','');input.type='checkbox';target.disabled=true;target.consent=input;
    input.addEventListener('change',()=>{target.disabled=!input.checked;});
    return el('label','consent',input,el('span','',label));
  }
  const choose=(options,selected,set)=>{
    const nav=el('div','choices');
    for(const key of options){
      const b=button(name(key),()=>set(key),'choice');b.setAttribute('aria-pressed',String(key===selected));nav.append(b);
    }
    return nav;
  };
  function popup(...children){modal.replaceChildren(...children);if(!modal.open)modal.showModal();modal.scrollTop=0;}
  function close(){if(modal.open)modal.close();modal.replaceChildren();}
  modal.addEventListener('cancel',e=>e.preventDefault());
  async function unpack(id){
    const bytes=Uint8Array.from(atob($(id).textContent),c=>c.charCodeAt(0));
    return new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip'))).blob();
  }
  function send(op,fields={},transfers=[]){
    if(!worker||calling)fail('LOCKED');
    return new Promise((resolve,reject)=>{
      calling={serial:++serial,resolve,reject};worker.postMessage({...fields,op,serial},transfers);
    });
  }
  function terminate() {
    worker?.terminate();worker=null;ready=null;calling?.reject(Error('CLOSED'));calling=null;
  }
  let generation=0;
  async function launch() {
    if(!window.isSecureContext||!crypto.subtle||!window.DecompressionStream||!window.Worker||!window.WebAssembly)fail('UNSUPPORTED');
    const started=generation;
    const source=await unpack('worker');
    if(started!==generation)fail('CLOSED');
    const url=URL.createObjectURL(new Blob([source],{type:'application/javascript'}));
    const channel=worker=new Worker(url);URL.revokeObjectURL(url);
    channel.onerror=e=>{
      e.preventDefault();if(channel!==worker)return;
      calling?.reject(Error('WASM'));calling=null;lock();
    };
    channel.onmessage=async e=>{
      if(channel!==worker)return;
      const m=e.data;
      if(m.kind==='store'){
        try{await WalletStorage.store(m.record,m.expected);channel.postMessage({op:'ack',saved:true,token:m.token});}
        catch(err){channel.postMessage({op:'ack',saved:false,token:m.token,error:err.message});}
        return;
      }
      if(m.kind==='progress'){
        if(progress)progress.textContent=(m.phase==='reservations'?tr('核验 Z 身份与置顶锁单 ','Checking identity and pin reservations '):tr('扫描区块 ','Scanning '))+m.height+' / '+m.total;
        return;
      }
      if(m.serial!==calling?.serial)return;
      const request=calling;calling=null;
      if(m.kind==='error'){
        if(m.halted)lock();
        request.reject(Error(m.error));
      }else request.resolve(m.result);
    };
    await send('initWorker',{archive:$('wasm').textContent});
  }
  async function call(op,fields={},transfer=[]) {
    if(!ready)ready=launch();
    await ready;
    return send(op,{endpoint,...fields},transfer);
  }
  function lock(){
    generation++;terminate();close();wallet=null;tip=null;account='';replyTo='';draft=null;mailMode='inbox';
    tab='home';mode=vaults.length?'open':'new';clearTimeout(lockedTimer);clearTimeout(hiddenTimer);
    alertBar.hidden=true;render();
  }
  function resetTimer(){
    if(!wallet&&!$('setup-word'))return;
    clearTimeout(lockedTimer);lockedTimer=setTimeout(lock,signing?900000:300000);
  }
  for(const k of ['pointerdown','keydown','input'])document.addEventListener(k,resetTimer,{passive:true});
  document.addEventListener('visibilitychange',()=>{
    clearTimeout(hiddenTimer);
    if(document.hidden&&(wallet||$('setup-word')))hiddenTimer=setTimeout(lock,signing?900000:60000);
  });
  window.addEventListener('pagehide',()=>{generation++;terminate();wallet=null;close();app.replaceChildren();});
  window.addEventListener('pageshow',e=>{if(e.persisted)lock();});
  function publicSection(){return ['community','market','studio'].includes(tab);}
  function go(next){tab=next;render();}
  const readerHost=el('div','frame'),shell=el('main','',readerHost);
  async function displayReader(stage){
    const locale=english?'en':'zh-CN';
    if(!reader){
      const file=await unpack('reader');
      const html=await file.text();
      if(!stage.isConnected||stage.hidden||reader)return;
      // Language is a viewer setting. It is changed via a local fragment,
      // preserving the viewer's independent content security policy.
      readerURL=URL.createObjectURL(new Blob([file],{type:'text/html'}));
      reader=el('iframe','reader');reader.dataset.locale=locale;
      reader.setAttribute('sandbox','allow-scripts allow-downloads');
      reader.referrerPolicy='no-referrer';
      HistoryReader.host(reader,html);
    }
    if(!stage.isConnected)return;
    reader.title=name(tab);
    const src=readerURL+'#embed/'+tab+(english?'?lang=en':'');
    if(reader.src!==src)reader.src=src;
    if(!reader.isConnected)stage.replaceChildren(reader);
  }
  let renderedHome=null;
  function render(){
    const keepHome=wallet && tab==='home' ? account : null;
    const scrollY=keepHome && keepHome===renderedHome ? window.scrollY : 0;
    renderedHome=keepHome;
    const edition=tr('v0.1.5 · 网页钱包','v0.1.5 · Web');
    document.documentElement.lang=english?'en':'zh-CN';document.title='Zecmail Masquerade '+edition+' · '+name(tab);
    const logo=el('div','brand',$('logo').content.cloneNode(true),el('div','',el('strong','','Zecmail Masquerade'),el('small','',edition)));
    const nav=el('nav','nav');
    for(const page of ['home',...(wallet?['send','receive','mail']:[]),'community','market','studio',...(wallet?['settings']:[])]){
      const b=button(name(page),()=>go(page),'nav-link',page);b.id='go-'+page;
      if(page===tab)b.setAttribute('aria-current','page');
      nav.append(b);
    }
    const rail=el('aside','rail',logo,nav);
    if(wallet)rail.append(el('div','id',icon('shield'),short(account)));
    const lang=button(english?'中文':'EN',()=>{english=!english;render();},'plain');
    const tools=row(lang);
    if(wallet||worker){
      const exit=el('button','button exit',icon('lock'),wallet?name('lock'):name('cancel'));exit.id='lock';exit.type='button';
      exit.addEventListener('click',lock);tools.append(exit);
    }
    const heading=row(el('h1','',name(tab)),el('code','badge',publicSection()?tr('公开阅读','READER'):'MAINNET'));
    const stage=el('div','stage');
    if(!shell.isConnected)app.replaceChildren(rail,shell);
    else app.firstChild.replaceWith(rail);
    for(const child of [...shell.children])if(child!==readerHost)child.remove();
    readerHost.hidden=!publicSection();
    shell.prepend(el('header','bar',heading,tools));
    if(!publicSection())shell.append(stage);
    if(publicSection())displayReader(readerHost).catch(()=>toast(errorText(Error('UNSUPPORTED')),true));
    else if(!wallet)gate(stage);
    else if(tab==='settings')settings(stage);
    else if(tab==='mail')mail(stage);
    else if(tab==='receive')receive(stage);
    else if(tab==='send')sendPage(stage,false);
    else home(stage);
    window.scrollTo(0,scrollY);
  }
  function accepted(result){
    close();wallet=result.view;account=result.id;if(!vaults.includes(account))vaults.push(account);
    tab='home';tip=null;render();resetTimer();
  }
  function setEndpoint(){
    const raw=read('node');
    let url;try{url=new URL(raw);}catch(_){fail('ENDPOINT');}
    if(!((url.protocol==='https:')||(url.protocol==='http:'&&['127.0.0.1','localhost'].includes(url.hostname)))||
      url.username||url.password||url.hash||url.search)fail('ENDPOINT');
    endpoint=url.href;tip=null;
  }
  function nodeControl(){
    const control=field('node',tr('钱包主网 RPC 节点','Wallet mainnet RPC node'),'url',endpoint);
    const select=url=>()=>{control.lastChild.value=url;};
    return el('div','',control,row(
      button(tr('公共节点 · rpc.zecnero.org','Public · rpc.zecnero.org'),select(publicNode),'button'),
      button(tr('本机节点','My local node'),select(ownNode),'button')),
      txt('默认使用公共节点。也可填写支持跨域的自有 HTTPS 节点，连接失败不会自动切换。社区阅读单独选择节点。','The public node is the default. You can enter a CORS-enabled HTTPS endpoint. The wallet never switches nodes automatically. Choose the reader node separately.'));
  }
  function setup(result){
    const words=el('ol','words',...result.words.map(word=>el('li','',word)));
    const finish=button(tr('完成备份并保存','Save wallet'),async()=>{
      const res=await call('finish',{word:read('setup-word'),approved:true});accepted(res);
    },'button primary');
    const err=el('p','warning');err.id='setup-error';
    popup(title('备份助记词','Back up your recovery phrase'),order(tr('起始区块','Starting block'),result.birthday),
      warn('按顺序离线抄写。这是唯一一次显示。任何获得这些单词的人都能转走资产。','Write these words down offline in order. They appear once. Anyone with the words can spend your funds.'),
      words,field('setup-word',tr('填写第 '+(result.index+1)+' 个单词','Enter word '+(result.index+1))),
      check(tr('已离线备份助记词和起始高度。','I backed up the phrase and starting block offline.'),finish),
      err,row(button(name('cancel'),lock),finish));resetTimer();
  }
  function gate(stage){
    const unlock=mode==='open',restoring=mode==='restore';
    const box=panel(choose([...(vaults.length?['open']:[]),'new','restore'],mode,k=>{mode=k;render();}));
    const kind=el('select','control');kind.id='format';
    for(const [value,text] of [['file',tr('加密钱包备份','Encrypted backup')],['words',tr('助记词','Recovery phrase')]]){
      const option=el('option','',text);option.value=value;kind.append(option);
    }
    if(unlock){
      const sel=el('select','control');sel.id='vault';
      for(const id of vaults){const option=el('option','',short(id));option.value=id;sel.append(option);}
      sel.value=vaults.at(-1);box.append(el('label','field',tr('本机加密钱包','Encrypted local wallet'),sel));
    }
    const restoreFields=el('div','form');
    function restoreMode(){
      if(!restoring)return;
      if(kind.value==='file'){
        const f=field('backup-file',tr('选择加密备份','Select encrypted backup'),'file');
        f.lastChild.accept='.zecmail,.json';restoreFields.replaceChildren(f);
      }else restoreFields.replaceChildren(field('words',tr('钱包助记词','Wallet recovery phrase'),'password'),
        field('birth',tr('起始区块高度','Starting block'),'text','1'),
        txt('高度应早于首次收款。仅用助记词可能无法恢复独立邮箱密钥。','Choose a height before the first payment. A phrase alone may not recover separate mail keys.'));
    }
    if(restoring){kind.addEventListener('change',restoreMode);box.append(kind,restoreFields);restoreMode();}
    if(mode==='new'){
      const more=el('details','advanced',el('summary','',tr('节点与起始高度','Node and starting height')),
        nodeControl(),field('birth',tr('起始高度（可留空）','Starting block (optional)')),
        txt('填入高度可离线创建。留空会在创建时查询所选节点，从下一块开始扫描。','Enter a height to create offline. Leave it blank to query the selected node and start at the next block.'));
      more.open=true;box.append(more);
    }
    const pass=field('pass',tr('本机加密口令','Local passphrase'),'password');
    const repeat=field('repeat',tr('确认新口令','Repeat new passphrase'),'password');
    const setLabel=()=>{
      repeat.hidden=unlock||(restoring&&kind.value==='file');
      pass.lastChild.autocomplete=repeat.hidden?'current-password':'new-password';
      repeat.lastChild.autocomplete='new-password';
    };setLabel();kind.addEventListener('change',setLabel);
    box.append(pass,repeat);
    const next=button(name(mode),async()=>{
      if(!storeOK)fail('STORAGE');
      const op=unlock?'unlock':restoring?(kind.value==='file'?'import':'restore'):'create';
      const fields={};
      if(op==='create'){setEndpoint();fields.birthday=integer('birth',true);}
      if(op==='restore'){fields.phrase=read('words');fields.birthday=integer('birth');if(!fields.phrase)fail('REQUIRED');}
      if(op==='unlock')fields.record=await WalletStorage.read($('vault').value);
      if(op==='import'){
        const f=$('backup-file').files[0];
        if(!f||f.size>130*1024*1024)fail('VAULT');
        try{fields.record=JSON.parse(await f.text());}catch(_){fail('VAULT');}
      }
      const pwd=$('pass').value;
      if(!pwd||(!repeat.hidden&&(pwd.length<12||pwd!==$('repeat').value)))fail('PASSWORD');
      const password=new TextEncoder().encode(pwd);
      $('pass').value=$('repeat').value='';if($('words'))$('words').value='';
      try{
        const result=await call(op,{...fields,password},[password.buffer]);
        if(op==='create')setup(result);else accepted(result);
      }catch(e){terminate();throw e;}
      finally{if(password.byteLength)password.fill(0);}
    },'button primary');
    next.id='unlock';
    if(!unlock)box.append(txt('新口令至少 12 个字符。关闭标签页会锁定钱包。','New passphrases require at least 12 characters. Closing the tab locks the wallet.'),
      check(tr('已核验 HTML 来源，了解此实验版本使用真实主网 ZMR，可能损失资金。','I checked the HTML source and understand this experimental wallet uses real mainnet ZMR with risk of loss.'),next));
    box.append(next);
    if(!storeOK)box.append(warn('本地存储不可用。请使用允许 IndexedDB 的浏览器。','Storage unavailable. Use a browser with IndexedDB enabled.'));
    const info=el('div','intro',el('div','emblem',icon('shield')),el('h2','hero',tr('浏览器本地钱包','Local web wallet')),
      txt('密钥在浏览器中生成或恢复。加密钱包存在当前浏览器里。清理数据、移动文件或更换浏览器前，请先导出备份。','Keys are generated or restored locally. Export an encrypted backup before clearing data, moving this file or changing browsers.'),
      warn('仅在可信设备打开经核验的文件。不要向任何人提供助记词、口令或备份。','Open a verified file on a trusted device. Never share your phrase, passphrase or backup.'),
      txt('网页版支持 ZMR 转账、普通邮件和社区阅读。HPKE 邮件、完整备份、发帖、身份交易和付费置顶请用安装版。','Use Web for ZMR transfers, standard mail and reading posts. Use the native app for HPKE mail, full backups, posting, identity trading and paid pins.'),
      txt('阅读主网帖子无需解锁钱包。首次连接前会征求你的同意。','Read public mainnet posts without unlocking a wallet. We ask before the first connection.'),
      button(tr('进入社区阅读','Read community posts'),()=>go('community'),'button','community'));
    stage.append(el('div','gate',info,box));
  }
  function download(data,filename){
    const a=el('a','');a.href=URL.createObjectURL(new Blob([data],{type:'application/json'}));a.download=filename;
    document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(a.href),5000);
  }
  function exportBackup(){
    return button(name('backup'),async()=>{
      const record=await WalletStorage.read(account);
      if(!record)fail('STORAGE');
      download(JSON.stringify(record),'Zecmail-Masquerade-'+account.slice(0,12)+'.zecmail');
    },'button','receive');
  }
  function copy(text){
    return button(tr('复制','Copy'),async()=>{
      try{await navigator.clipboard.writeText(text);toast(tr('已复制','Copied'));}
      catch(_){toast(tr('请手动选择上方文本并复制。','Select the text and copy manually.'));}
    },'button','copy');
  }
  function syncControl(){
    progress=el('code','dim',tr('已扫描至 ','Scanned ')+(wallet.height??'—')+' / '+(tip?.blocks??'—'));
    progress.setAttribute('role','status');
    const sync=button(name('sync'),async()=>{
      stopButton.hidden=false;
      try{
        const result=await call('sync');
        wallet=result.view;tip=result.tip;render();
        toast(result.stopped?tr('扫描已暂停','Scan paused'):tr('已同步本次查询的区块','Scanned to the queried tip'));
      }catch(e){
        if(wallet){
          try{wallet=await call('view');}catch(_){}
          if(wallet)render();
        }
        throw e;
      }finally{if(stopButton)stopButton.hidden=true;}
    },'button','sync');
    sync.id='sync';
    stopButton=el('button','button',tr('暂停','Pause'));stopButton.hidden=true;
    stopButton.addEventListener('click',()=>worker?.postMessage({op:'stop'}));
    return el('div','sync',el('div','origin',el('strong','',nodeName()),progress),row(sync,stopButton));
  }
  const otherDevice=()=>warn(
    '网页看不到其他设备本地保留的资金或尚未上链的锁单。同一助记词若正在其他设备下单，请先在原设备完成交易或等锁单过期，再同步并发送。',
    'This browser cannot see local reservations on another device or unmined orders. If you used this recovery phrase to place an order elsewhere, finish it there or wait for expiry, then sync before sending.');
  function protection(){
    const p=wallet.protection;
    if(!p?.ready)return warn('请同步钱包以核对已上链的 Z 身份与置顶锁单。核对完成前暂停转账、发信和重播。','Sync the wallet to check confirmed identity and pin reservations. Transfers, outgoing mail and rebroadcasts are paused until verified.');
    const box=el('div','entry',el('strong','',tr('已核对链上 Z 身份与置顶锁单至区块 ','Identity and pin reservations verified through block ')+p.height));
    if(p.until)box.append(order(tr('锁单保留（已计入锁定）','Reserved for orders (included in locked)'),money(p.reserved)),
      txt('保留整笔对应的 Orchard 收款，最晚截止区块 '+p.until+'。到期后同步，未花费的资金将恢复可用。','The corresponding Orchard notes are reserved in full through block '+p.until+' at the latest. Sync after expiry to release unspent notes.'));
    return box;
  }
  function home(stage) {
    const funds=el('div','funds',el('div','eyebrow',tr('已扫描余额','Scanned balance')),
      el('div','balance',wallet.balance,el('span','',' ZMR')),
      el('div','fund-info',el('span','',tr('可支配 ','Spendable '),el('code','',wallet.protection?.ready?wallet.spendable:'—')),
        el('span','',tr('锁定 ','Locked '),el('code','',wallet.protection?.ready?wallet.locked:'—'))),
      row(button(name('send'),()=>go('send'),'button black','send'),button(name('receive'),()=>go('receive'),'button outline','receive')));
    stage.append(syncControl(),funds,protection(),el('div','backup-row',txt('实验版本。转账前请核对节点并同步，妥善保存加密备份。','Experimental. Verify the node, sync before sending and keep an encrypted backup.'),exportBackup()));
    if(wallet.pending?.length){
      const pending=panel(title('待确认交易','Pending transactions'),
        warn('记录已签名，广播结果可能不明。请先同步，切勿重新创建同一付款。','These transactions are signed and may already have been broadcast. Sync first. Never recreate the payment.'));
      for(const tx of wallet.pending){
        const item=el('div','entry',order('TXID',tx.txid),order(tr('金额','Amount'),money(tx.amount)),
          order(tr('过期高度','Expiry'),tx.expiry),
          button(tr('核对原交易','Review signed transaction'),()=>rebroadcast(tx)));
        pending.append(item);
      }
      stage.append(pending);
    }
    const history=panel(title('交易记录','Transaction history'));
    const rows=wallet.history||[];
    if(!rows.length)history.append(txt('暂无已扫描交易。','No scanned transactions.'));
    const chunk=button(tr('更多','Show more'),draw);
    let limit=0;
    function draw(){
      chunk.remove();
      for(const tx of rows.slice(limit,limit+24)){
        const date=tx.time?new Date(tx.time*1000).toISOString().slice(0,16).replace('T',' ')+' UTC':'';
        const detail=el('details','entry',el('summary','',el('code','',money(tx.net)),el('small','dim','#'+tx.height+' '+date)),
          order('TXID',tx.txid));
        if(tx.memo)detail.append(order(tr('备注','Memo'),tx.memo));
        history.append(detail);
      }
      limit+=24;if(limit<rows.length)history.append(chunk);
    }
    draw();stage.append(history);
  }
  function receive(stage){
    stage.append(panel(title('屏蔽收款地址','Shielded receiving address'),
      txt('仅用于 Zecnero 主网。请核对完整地址，勿与其他网络混用。','Zecnero mainnet only. Check the full address and network.'),
      el('code','block',wallet.address),row(copy(wallet.address),exportBackup())));
  }
  function settings(stage){
    const backup=panel(title('本机加密钱包','Local encrypted wallet'),order('ID',account),order(tr('起始区块','Starting block'),wallet.birthday),
      txt('助记词可恢复密钥。请另存加密备份以保留邮箱别名、扫描进度和待确认记录。','The phrase restores keys. Save an encrypted backup to retain your mail alias, scan progress and pending transactions.'),
      txt('闲置 5 分钟或切到后台 1 分钟后自动锁定。交易处理中延长至 15 分钟。','Locks after 5 minutes idle or 1 minute in the background. The limit is 15 minutes during transaction processing.'),exportBackup());
    const test=button(tr('测试并使用此节点','Test & use this node'),async()=>{
      const previous=endpoint;
      try{setEndpoint();tip=await call('probe');}
      catch(e){endpoint=previous;throw e;}
      render();toast(tr('节点区块高度 ','Node height ')+tip.blocks);
    },'button','sync');
    const config=panel(title('网络','Network'),nodeControl(),
      txt('仅在本次会话使用。节点会看到你的网络地址、查询高度及广播交易。浏览器要求节点允许跨域请求。','For this session only. The node can observe your IP, requested heights and broadcasts. The browser requires CORS support.'),
      test);
    const scan=panel(title('重新扫描','Rescan'),field('birthday',tr('起始区块','Starting block'),'text',String(wallet.birthday)),
      txt('重置已扫描历史，然后手动同步。会保留密钥和已签名的待确认交易。','Reset scanned history, then sync manually. Keys and signed pending transactions are retained.'),
      button(tr('核对重扫范围','Review rescan'),()=>{
        const birthday=integer('birthday');
        const action=button(tr('重新扫描','Rescan'),async()=>{
          wallet=await call('rescan',{birthday,approved:true});close();go('home');
        },'button primary');
        popup(title('重置扫描记录','Reset scan records'),order(tr('从区块','From block'),birthday),
          warn('起始高度过晚会漏掉之前的收款。','Starting too late can omit earlier payments.'),
          check(tr('已确认起始高度并导出备份。','I checked the height and saved a backup.'),action),row(button(name('cancel'),close),action));
      }));
    stage.append(backup,config,scan);
  }
  function parseAmount(value){
    if(!/^\d{1,8}(?:\.\d{1,8})?$/.test(value))fail('AMOUNT');
    const [whole,frac='']=value.split('.');
    const formatted=String(BigInt(whole))+'.'+frac.padEnd(8,'0');
    const atoms=BigInt(formatted.replace('.',''));
    if(atoms<=0n||atoms>2100000000000000n)fail('AMOUNT');
    return formatted;
  }
  function sendPage(stage,isMail){
    const form=panel(title(isMail?'新邮件':'发送 ZMR',isMail?'New mail':'Send ZMR'),
      order(tr('可支配','Spendable'),wallet.protection?.ready?money(wallet.spendable):'—'),protection(),
      field('to',isMail?tr('收件地址或 ZMAIL1 名片','Recipient address or ZMAIL1 card'):tr('主网收款地址','Mainnet recipient'),'area',isMail?draft?.to??replyTo:''));
    if(isMail)form.append(field('subject',tr('主题','Subject'),'text',draft?.subject||''),field('body',tr('正文','Message'),'area',draft?.body||''),
      txt('草稿仅在本次解锁期间保留。锁定、刷新或关闭页面会清除草稿。','The draft stays in memory only. Locking, refreshing or closing the page clears it.'),
      txt('邮件通过屏蔽交易发送。分片需转出少量 ZMR，另付手续费。发送前核验收件人。','Mail uses a shielded transaction. Each part transfers a small amount of ZMR plus the transaction fee. Verify the recipient.'));
    else{
      const amount=field('amount','ZMR');amount.lastChild.inputMode='decimal';
      form.append(amount,field('memo',tr('备注（可留空，最多 512 字节）','Memo (optional, up to 512 bytes)'),'area'));
    }
    const preview=button(isMail?tr('签署邮件并预览交易','Sign mail & preview transaction'):tr('预览交易','Preview transaction'),async()=>{
      const to=read('to');
      if(!to)fail('REQUIRED');
      const fields=isMail?{kind:'mail',to,subject:read('subject'),body:$('body').value,signMail:true}:{kind:'send',to,amount:parseAmount(read('amount')),memo:$('memo').value};
      if(isMail&&(!fields.subject||!fields.body.trim()))fail('REQUIRED');
      const q=await call('preview',fields);
      review(q,to);
    },'button primary');
    preview.id='preview';
    form.append(otherDevice());
    if(isMail){
      const grant=check(tr('同意在本机签署这封邮件，用于计算分片和费用。此步骤不广播。','Sign this message locally to calculate parts and fees. This step does not broadcast.'),preview);
      form.addEventListener('input',event=>{
        if(event.target!==preview.consent){
          preview.consent.checked=false;preview.disabled=true;
          draft={to:$('to').value,subject:$('subject').value,body:$('body').value};
        }
      });
      form.append(grant);
    }
    if(!wallet.protection?.ready){
      preview.disabled=true;
      if(preview.consent)preview.consent.disabled=true;
      form.append(button(name('sync'),()=>go('home'),'button','sync'));
    }
    form.append(preview);
    stage.append(form);
  }
  function review(q,to){
    const mail=q.kind==='mail';
    const details=[title('主网交易预览','Mainnet transaction preview'),order(tr('节点','Node'),nodeName()),
      order(tr('收款地址','Recipient'),q.to)];
    if(mail){
      if(to!==q.to)details.push(order(tr('原始地址','Original address'),q.reply_address||to),
        txt('收款地址为从上述信息提取的 Orchard 接收地址。','The payment uses the Orchard receiver extracted from this input.'));
      if(q.alias)details.push(order(tr('收件人别名','Recipient alias'),q.alias));
      if(q.fingerprint)details.push(order(tr('收件人指纹','Recipient fingerprint'),q.fingerprint));
      details.push(order(tr('主题','Subject'),q.subject),order(tr('正文','Body'),q.body),order(tr('分片','Parts'),q.parts));
    }
    else if(q.memo)details.push(order(tr('备注','Memo'),q.memo));
    details.push(...paymentBreakdown(q),order(tr('总扣款','Total debit'),money(q.total)),
      order(tr('过期高度','Expiry block'),q.expiry));
    const confirm=button(tr('签名并广播','Sign & broadcast'),async()=>{
      await broadcast('confirm',{quote:q.id,approved:true});
    },'button primary');confirm.id='confirm';
    const cancel=button(name('cancel'),async()=>{try{await call('cancel');}finally{close();}});
    popup(...details,warn('将花费真实 ZMR。交易被确认后不可撤回。','This spends real ZMR. Confirmed payments cannot be reversed.'),otherDevice(),
      check(tr('我已核对完整地址、内容、总额和主网，确认此前未付款，且其他设备没有未完成的订单。','I checked the full address, content, total and network. I have not paid before and have no open orders on other devices.'),confirm),
      row(cancel,confirm));
  }
  function paymentBreakdown(q){
    const mail=q.kind==='mail';
    // worker.js verifies amount = 54 base units per part against the Rust quote.
    return [
      order(mail?tr('收件人所得（所有分片）','To mail recipient (all parts)'):tr('收款人所得','To recipient'),money(q.amount)),
      ...(mail?[txt('每片 0.00000054 ZMR，全部付至上方收款地址。','Each part pays 0.00000054 ZMR to the recipient address shown above.')]:[]),
      order(tr('网络手续费（矿工）','Network fee (miners)'),money(q.fee)),
      txt('网络手续费由出块矿工收取，无固定收款地址。','The miner of the block receives the network fee. There is no fixed payout address.'),
      order(tr('服务费（无开发者或金库收款）','Service fee (no developer or treasury payment)'),money('0.00000000'))
    ];
  }
  function rebroadcast(tx){
    if(!wallet.protection?.ready)fail('ZSYNC');
    const confirm=button(tr('重新广播原交易','Rebroadcast original'),()=>broadcast('rebroadcast',{txid:tx.txid,approved:true}),'button primary');
    popup(title('重新广播已签名交易','Rebroadcast signed transaction'),order('TXID',tx.txid),order(tr('收款地址','Recipient'),tx.to),
      ...paymentBreakdown(tx),order(tr('总扣款','Total debit'),money(tx.total)),order(tr('过期高度','Expiry'),tx.expiry),
      warn('此操作将向节点提交原始已签名交易，可能支出真实 ZMR。','This submits the original signed transaction to the node and can spend real ZMR.'),
      otherDevice(),check(tr('我已核对原交易，确认其他设备没有未完成的订单，同意重新广播。','I verified the original transaction, have no open orders on other devices and approve rebroadcast.'),confirm),
      row(button(name('cancel'),close),confirm));
  }
  async function broadcast(op,args){
    signing=true;resetTimer();
    const spinner=el('div','spinner');spinner.setAttribute('aria-hidden','true');
    popup(row(spinner,title('处理交易中','Processing transaction')),
      txt('本机生成证明和签名可能需要数分钟。请勿关闭本页或重复提交。','Local proof generation and signing may take several minutes. Keep this tab open. Do not submit again.'));
    try{
      const result=await call(op,args);
      if(tab==='mail'&&op==='confirm'){draft=null;replyTo='';mailMode='inbox';}
      wallet=result.view;close();go('home');
      popup(title(result.accepted?'节点已接收':'广播状态待核实',result.accepted?'Node accepted transaction':'Broadcast status uncertain'),
        order('TXID',result.txid),warn('请同步等待链上确认，切勿重复创建付款。','Sync and wait for confirmation. Never create the same payment again.'),button(name('close'),close));
    }catch(e){
      close();
      if(wallet){
        try{await call('cancel');wallet=await call('view');}catch(_){}
        if(wallet){go('home');popup(title('请核对交易记录','Check transaction history'),
          el('p','warning',errorText(e)),txt('同步并核实待确认交易，请勿重复付款。','Sync and check pending transactions. Do not pay twice.'),button(name('close'),close));}
      }else if(e.message!=='CLOSED')throw e;
    }finally{
      signing=false;resetTimer();clearTimeout(hiddenTimer);
      if(document.hidden&&wallet)hiddenTimer=setTimeout(lock,60000);
    }
  }
  function mail(stage){
    stage.append(choose(['inbox','compose','card'],mailMode,k=>{mailMode=k;replyTo='';render();}));
    const identity=wallet.identity;
    if(mailMode==='inbox'){
      stage.append(syncControl());
      const box=panel(title('收件箱','Inbox'));
      if(!wallet.inbox?.length)box.append(txt('已扫描区块中暂无邮件。','No mail in scanned blocks.'));
      for(const m of wallet.inbox||[]){
        const entry=el('details','entry',el('summary','',el('strong','',m.subject),el('span','dim',m.alias+' · #'+m.height)),
          order(tr('发件人地址','Sender'),m.address),order(tr('签名指纹','Fingerprint'),m.fingerprint),
          el('p','body',m.body),order('TXID',m.txid));
        if(m.address)entry.append(button(tr('回复','Reply'),()=>{
          const reply=()=>{draft=null;mailMode='compose';replyTo=m.address;close();render();};
          if(draft&&(draft.subject||draft.body||draft.to))popup(title('替换当前草稿？','Replace the current draft?'),
            row(button(name('cancel'),close),button(tr('放弃草稿并回复','Discard draft & reply'),reply,'button primary')));
          else reply();
        },'button','send'));
        box.append(entry);
      }
      stage.append(box);return;
    }
    if(mailMode==='compose'&&identity){sendPage(stage,true);return;}
    const box=panel(title('ZMAIL1 邮箱名片','ZMAIL1 mail card'),
      warn('别名不唯一。请通过可信渠道核对签名指纹和收件地址。','Aliases are not unique. Verify the fingerprint and address with the recipient through a trusted channel.'));
    if(identity)box.append(order(tr('别名','Alias'),identity.alias),order(tr('签名指纹','Fingerprint'),identity.fingerprint),
      order(tr('地址','Address'),identity.address),el('code','block',identity.card),row(copy(identity.card),exportBackup()));
    else {
      const sign=button(tr('签署并保存名片','Sign & save card'),async()=>{
        const alias=read('alias');
        if(!/^[a-z0-9][a-z0-9_-]{1,30}[a-z0-9]$/.test(alias))fail('ALIAS');
        const confirm=button(tr('确认本机签名','Sign locally'),async()=>{
          wallet=await call('identity',{alias,approved:true});close();mailMode='card';render();
        },'button primary');
        popup(title('确认邮箱名片','Review mail card'),order(tr('别名','Alias'),alias),order(tr('地址','Address'),wallet.address),
          check(tr('同意在本机生成并签署此名片，不广播交易。','Generate and sign this card locally. No transaction will be broadcast.'),confirm),
          row(button(name('cancel'),close),confirm));
      },'button primary');
      box.append(txt('写邮件前请创建邮箱名片，创建后请再次导出备份。','Create your mail card before composing. Save a fresh backup afterwards.'),
        field('alias',tr('别名（3 至 32 位）','Alias (3–32 characters)')),sign);
    }
    stage.append(box);
  }
  WalletStorage.read().then(ids=>{vaults=ids;mode=ids.length?'open':'new';}).catch(()=>{storeOK=false;}).finally(render);
})();
