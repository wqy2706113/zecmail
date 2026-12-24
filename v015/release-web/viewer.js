/* Public reader. Imported snapshots stay offline. A connected forum can
   display verified public IPFS blocks. No private accounts or credentials. */
(function() {
  'use strict';
  const $=id=>document.getElementById(id), app=$('app'), detail=$('detail');
  const el=(tag,cls,...children)=>{
    const item=document.createElement(tag);
    item.className=cls;
    item.append(...children);
    return item;
  };
  const paths={...boardIcons,
    community:'M3 4h18v13H9l-5 4v-4H3zM7 9h10M7 13h6',
    studio:'M4 16 16 4q1.5-1.5 3 0l1 1q1.5 1.5 0 3L8 20l-5 1zM13 7l4 4M14 20h7',
    market:'M5 3v18M2 7h6v9H2zM18 3v18M15 9h6v10h-6z',
    up:'M12 15V3M7 8l5-5 5 5M4 14v6h16v-6',
    down:'M12 3v12M7 10l5 5 5-5M4 14v6h16v-6',
    search:'M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0M15 15l6 6',
    heart:'M12 21c7-6 10-9 10-13a5 5 0 0 0-10-1A5 5 0 0 0 2 8c0 4 3 7 10 13Z',
    reply:'M4 4h16v12h-9l-6 4v-4H4z',
    share:'m16 2 4 4-4 4M20 6H4v6M8 22l-4-4 4-4M4 18h16v-6',
    close:'M5 5l14 14M19 5 5 19',next:'m9 5 7 7-7 7',
    info:'M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M12 11v6M12 7v.5',
    box:'M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10',
    language:'M2 12h20M2 12a10 10 0 1 0 20 0 10 10 0 1 0-20 0M12 2q-9 10 0 20 9-10 0-20'};
  function icon(k) {
    const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg'),path=document.createElementNS(ns,'path');
    svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('class','glyph');svg.setAttribute('aria-hidden','true');
    path.setAttribute('d',paths[k]);svg.append(path);return svg;
  }
  function button(label,run,cls='button',glyph) {
    const btn=el('button',cls,...(glyph?[icon(glyph)]:[]),label);
    btn.type='button';btn.addEventListener('click',run);return btn;
  }
  const pressed=(button,on)=>{button.setAttribute('aria-pressed',String(on));return button;};
  const params=new URLSearchParams(location.search);
  let english=params.get('lang')==='en'||location.hash.endsWith('?lang=en'), tab='community', board='all', query='', sort='new',scope='all',limit=18;
  const tr=(zh,en)=>english?en:zh;
  const label=k=>({
    community:tr('社区','Community'),market:tr('身份市场','Z Market'),studio:tr('像素画室','Pixel studio'),
    all:tr('全部板块','All boards'),frequency:tr('自由频道','Frequency'),'deep-web':tr('深网探索','Deep Web'),
    'ghost-files':tr('幽灵档案','Ghost Files'),cypherpunk:tr('密码朋克','Cypherpunk'),midnight:tr('午夜树洞','Midnight')
  })[k];
  const short=k=>k.slice(0,7)+'…'+k.slice(-4);
  const amount=n=>{const digits=n.padStart(9,'0');return digits.slice(0,-8)+'.'+digits.slice(-8)+' ZMR';};
  const date=sec=>sec?new Date(sec*1000).toISOString().slice(0,16).replace('T',' ')+' UTC':'—';
  const pair=(key,value)=>el('div','pair',el('span','dim',key),el('code','',String(value)));
  const more=()=>tr('显示更多','Show more');
  const edition=()=>tr('v0.1.5 · 只读社区','v0.1.5 · Viewer');
  let toastID;
  function notify(s) {
    clearTimeout(toastID);const bar=$('notice');bar.textContent=s;bar.hidden=false;
    toastID=setTimeout(()=>{bar.hidden=true;},4400);
  }
  function dialog(title,...content) {
    const close=button('',()=>detail.close(),'round','close');close.setAttribute('aria-label',tr('关闭','Close'));
    detail.replaceChildren(el('header','dialog-top',el('h2','',title),close),el('div','dialog-content',...content));
    if(!detail.open) detail.showModal();
    detail.scrollTop=0;
  }
  detail.addEventListener('close',()=>{if(!detail.open)detail.replaceChildren();});
  detail.addEventListener('click',e=>{
    if(e.target===detail) {
      const r=detail.getBoundingClientRect();
      if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)detail.close();
    }
  });
  const snapshotFile=el('input','');snapshotFile.type='file';snapshotFile.accept='.json,application/json';snapshotFile.hidden=true;
  const snapshotButton=()=>{
    const b=button(tr('导入快照','Load snapshot'),()=>snapshotFile.click(),'button import','up');
    b.title=tr('选择公开社区 JSON 快照','Choose a public community JSON file');return b;
  };
  const initial=JSON.parse($('snapshot').textContent);
  let source,model,assets,registry,chart,studio,editor,studioHost;
  let local=!!initial,refreshFeed,historyCommand,known=[],status={phase:'loading',enabled:false};
  let images=true;
  const pictures=PublicPictures.gallery(tr,id=>tab==='community'&&model.posts.has(id));
  const allowPictures=()=>!local&&images&&status.enabled&&status.why!=='decoder';
  function load(input,reset=true) {
    const next=input?publicSnapshot(input):null;
    const events=next?.events||[];
    const rows=events.map(e=>e.attachments&&!e.media?{...e,media:[{}]}:e);
    const chain_heights=Object.fromEntries(rows.map(e=>[e.id,e.height]));
    const projection=CommunityModel.build({events:rows,chain_heights,me:'',chain:false,chain_ids:[],chain_pending:[],blocked:[],reports:[],filters:[]},
      next?.as_of ? Date.parse(next.as_of)/1000 : Math.floor(Date.now()/1000));
    source=next;model=projection;registry=source?.zid.registry||{assets:{},trades:[],primary:{}};
    assets=Object.values(registry.assets).sort((a,b)=>b.height-a.height);
    if(reset){board='all';query='';sort='new';scope='all';limit=18;}
  }
  load(initial);
  function importSnapshot(data) {
    load(data);local=true;pictures.set(false);
    if(status.enabled)historyCommand('pause');
    if(embedded()||tab==='market')render();else navigate('community');
    notify(tr('已打开离线快照，主网同步已暂停。','Opened an offline snapshot. Mainnet sync paused.'));
  }
  function loadHistory(reset=false) {
    const data={network:'mainnet',chain_tip:status.last||0,events:known};
    if(status.updated)data.as_of=new Date(status.updated).toISOString();
    load(data,reset);
  }
  function updateHistory(msg) {
    const prior=allowPictures();
    status=msg;
    pictures.set(allowPictures());
    if(Array.isArray(msg.events))known=msg.events;
    if(local)return;
    const redraw=prior!==allowPictures()||!!msg.events||!source||(!model.posts.size&&['error','offline','synced'].includes(msg.phase));
    if(msg.events||!source)loadHistory();
    if(msg.events&&detail.open&&[...detail.querySelectorAll('[data-post]')].some(node=>!model.posts.has(node.dataset.post)))detail.close();
    if(source)source.chain_tip=status.last||0;
    if(tab==='community'){
      if(redraw)refreshFeed?.();
      const info=$('source-info');
      if(info&&redraw)info.replaceWith(sourceInfo());
      historyStatus();
    }
  }
  function historyStatus(){
    const box=$('history');
    if(!box)return;
    const {phase,enabled,why,first,last,target,single,cacheIssue}=status;
    const action=(key,zh,en,run,primary=false)=>{
      const b=button(tr(zh,en),run,'button'+(primary?' primary':''),primary?'down':null);
      b.id='history-'+key;return b;
    };
    const badge=document.querySelector('.heading .tag');
    if(badge&&!local)badge.textContent='MAINNET · '+(last?tip():tr('只读','READ ONLY'));
    box.dataset.phase=local?'snapshot':phase;
    const stateKey=[english,local,phase,enabled,status.shared,why,cacheIssue,single].join('/');
    if(box.dataset.state!==stateKey){
      box.dataset.state=stateKey;
      const controls=el('div','history-controls'),body=el('div','history-copy');
      box.replaceChildren(body,controls);
      if(local){
        body.append(el('b','',tr('本地快照','Local snapshot')),
          el('p','dim',tr('内容来自导入文件，未在本页验证。','Imported data has not been verified by this page.')));
        controls.append(action('live','返回主网阅读','Mainnet reader',()=>{local=false;loadHistory(true);render();}));
        return;
      }
      const titles={
        loading:tr('正在打开本机缓存','Opening local cache'),
        offline:tr('读取主网历史帖子','Read mainnet posts'),
        checking:tr('正在核对主网区块','Checking mainnet'),
        scanning:tr('正在补读历史帖子','Reading earlier posts'),
        synced:tr('已读至最新区块','History caught up'),
        error:tr('同步中断，保留本机记录','Sync interrupted. Local posts remain available.')
      };
      body.append(el('strong','history-title',titles[phase]||titles.loading));
      const stats=el('div','history-progress');stats.id='history-progress';body.append(stats);
      const bar=el('progress','');bar.id='history-bar';bar.setAttribute('aria-label',tr('历史区块进度','Historical block progress'));body.append(bar);
      if(phase==='error'){
        const failures={
          verify:tr('区块验证失败，未载入异常数据。','Block validation failed. The affected data was skipped.'),
          fork:tr('链头或父区块发生变化，正在重新核对。','The chain changed. The reader will check again.'),
          limited:tr('节点暂时限流，将自动重试。','The node is rate limiting requests. The reader will retry.'),
          behind:tr('节点落后于缓存，等待节点追上。','The node is behind the cache. Waiting for it to catch up.'),
          network:tr('请检查所选节点和跨域配置。仅重试该节点。若要更换，请先暂停。','Check the selected node and its CORS support. Only that node is retried. Pause to switch nodes.'),
          decoder:tr('浏览器无法加载读取模块，请用新版 Edge 或 Chrome 打开。','This browser could not load the reader. Try a current Edge or Chrome.')
        };
        body.append(el('p','warn',failures[why]||failures.network));
      }
      if(phase!=='loading'&&why!=='decoder'){
        if(!enabled){
          body.append(el('p','dim',tr('默认通过 rpc.zecnero.org 读取至第 1 块。节点可见你的 IP 和查询高度。本机节点需支持跨域。连接失败不会自动切换节点。','The default is rpc.zecnero.org. The first scan reads back to block 1. The node sees your IP and queried heights. Local nodes require CORS. There is no automatic fallback.')));
          controls.append(action('public','用公共节点同步','Use public node',()=>historyCommand('start-public'),true),
            action('start','用本机节点同步','Sync with my node',()=>historyCommand('start')));
        }else {
          const node=status.shared?'rpc.zecnero.org':'127.0.0.1:8732';
          body.append(el('p','dim',node+' · '+tr('按区块链接和签名检查帖子，链头依赖节点。','The reader checks block links and signatures and relies on this node for the chain tip.')));
          if(['synced','error'].includes(phase))controls.append(action('retry','立即刷新','Check now',()=>historyCommand('retry')));
          controls.append(action('pause','暂停并离线','Pause & go offline',()=>{pictures.set(false);historyCommand('pause');}));
        }
        const check=el('input','');check.type='checkbox';check.id='show-ipfs';check.checked=images;
        check.addEventListener('change',()=>{
          images=check.checked;pictures.set(allowPictures());refreshFeed?.();
        });
        body.append(el('label','ipfs-option',check,el('span','',tr('显示公开 IPFS 图片','Show public IPFS images'))),
          el('p','dim',tr('启用后，ipfs.filebase.io 或 gateway.pinata.cloud 可见你的 IP 和图片编号。分享者离线时，图片可能无法加载。','When enabled, ipfs.filebase.io or gateway.pinata.cloud sees your IP and image IDs. Images may be unavailable if the sender goes offline.')));
      }
      if(cacheIssue)body.append(el('p','warn',tr('缓存不可用，关闭后需要重新同步。','Storage unavailable. Reopening will require a fresh scan.')));
    }
    if(local)return;
    const remaining=first?first-1+Math.max(0,target-last):target;
    const stats=$('history-progress'),bar=$('history-bar');
    stats.hidden=bar.hidden=!target;
    if(target){
      bar.max=target;bar.value=Math.min(target,first?last-first+1:0);
      stats.textContent=(first?'#'+first+' – #'+last+' · ':'')+
        tr('剩余 '+remaining+' 块','Remaining blocks '+remaining)+' · '+tr(model.rank('new').length+' 个主题',model.rank('new').length+' topics')+
        (single?tr(' · 单块模式',' · Single blocks'):'');
    }
  }
  snapshotFile.addEventListener('change',async()=>{
    const file=snapshotFile.files[0];if(!file)return;snapshotFile.value='';
    try {
      if(file.size>32*1024*1024)throw Error();
      const data=JSON.parse((await file.text()).replace(/^\uFEFF/,''));
      if(!data)throw Error();
      importSnapshot(data);
    }catch(_){notify(tr('请选择有效的公开快照 JSON，不超过 32 MB。','Choose a valid public JSON snapshot of up to 32 MB.'));}
  });
  const pages=['community','market','studio'];
  const embedded=()=>params.get('embed')==='1'||location.hash.startsWith('#embed/');
  const route=()=>location.hash.split('?')[0].replace(/^#(?:embed\/)?/,'');
  function navigate(name) {
    if(!pages.includes(name))return;
    const hash='#'+(embedded()?'embed/':'')+name;
    if(location.hash!==hash)location.hash=hash;
    else render();
  }
  function showRoute() {
    if(embedded())english=params.get('lang')==='en'||location.hash.endsWith('?lang=en');
    const name=route();
    tab=pages.includes(name)?name:'community';
    render();
    window.dispatchEvent(new Event('zecmail-language-change'));
  }
  function language() {
    english=!english;render();
    window.dispatchEvent(new Event('zecmail-language-change'));
  }
  function about() {
    dialog(tr('关于此版本','About this edition'),
      el('p','',tr('选择节点后才会读取主网公开帖子，历史记录缓存在此浏览器。暂停后可继续阅读。画室和快照无需联网。','Select a node to read public posts and cache them locally. Pause to read offline. The studio and snapshots work offline.')),
      el('p','dim',tr('快照只反映导出时的公开信息，本页不验证链上签名。请使用可信来源的 JSON 文件。请勿导入钱包文件或密钥。','Snapshots describe public data at export time. This viewer does not verify chain signatures. Use trusted public JSON only. Never load a wallet file or private keys.')),
      el('p','dim',tr('关闭页面后，导入内容和未导出的画稿会丢失。发帖、收发邮件、铸造与交易需在钱包中完成。','Imports and unsaved drawings disappear when you close the page. Use the wallet to post, exchange mail, mint or trade.')),
      el('details','licenses',el('summary','',tr('开源与字体许可','Software & font licenses')),$('licenses').content.cloneNode(true)));
  }
  const tip=()=>source?.chain_tip?'#'+source.chain_tip.toLocaleString('en-US'):'—';
  function sourceInfo() {
    const box=el('section','box',el('h2','mini',icon('box'),local?tr('公开快照','Public snapshot'):tr('本机记录','Local history')));
    box.id='source-info';
    if(source) {
      box.append(pair(tr('网络','Network'),source.network.toUpperCase()),pair(tr('区块高度','Height'),tip()),
        pair(tr('主题','Topics'),model.rank('new').length),pair(tr('Z 身份','Z identities'),assets.length));
      if(source.as_of)box.append(el('div','stamp',date(Date.parse(source.as_of)/1000)));
      box.append(el('p','dim',local?tr('仅反映导出时的公开记录，未在本页验证。','Public records at export time. This page does not verify them.'):
        tr('主网同步仅加载公开讨论。查看身份和成交可导入公开快照。','Mainnet sync reads public discussions. Import a snapshot for identities and sales.')));
    } else box.append(el('p','dim',tr('正在读取本机记录。','Opening local history.')));
    box.append(snapshotButton());
    if(source!==null&&initial&&JSON.stringify(source)!==JSON.stringify(initial))box.append(button(tr('恢复内置快照','Restore embedded data'),()=>importSnapshot(initial),'plain'));
    return box;
  }
  function render() {
    refreshFeed=null;
    chart?.destroy();chart=null;
    if(detail.open)detail.close();
    document.documentElement.lang=english?'en':'zh-CN';
    document.title='Zecmail Masquerade '+edition()+' · '+label(tab);
    app.className=embedded()?'embedded':'';
    const brand=el('div','brand',$('logo').content.cloneNode(true),el('div','',el('strong','','Zecmail Masquerade'),el('small','',edition())));
    const nav=el('nav','nav');
    for(const k of pages) {
      const b=button(label(k),()=>navigate(k),'nav-button',k);b.id='nav-'+k;
      if(tab===k)b.setAttribute('aria-current','page');
      nav.append(b);
    }
    const lang=button(english?'中文':'EN',language,'plain','language');lang.id='language';
    const info=button(tr('说明','About'),about,'plain','info');
    const rail=el('aside','rail',brand,nav,el('div','meta',lang,info));
    const heading=el('div','heading',el('h1','',label(tab)));
    if(source)heading.append(el('span','tag',source.network.toUpperCase()+' · '+tip()));
    else heading.append(el('span','tag','OFFLINE'));
    const importer=snapshotButton();importer.id='import-snapshot';
    const toolbar=el('header','toolbar',heading,importer);
    if(embedded())toolbar.append(lang);
    const main=el('main','',toolbar);
    const side=el('aside','side');
    app.replaceChildren(rail,main,side,snapshotFile);
    if(!embedded())side.append(sourceInfo());
    if(tab==='community')community(main,side);
    if(tab==='market')market(main,side);
    if(tab==='studio')studioPage(main,side);
    window.scrollTo(0,0);
  }
  const owner=k=>model.profiles.get(k)?.name?.trim()||short(k);
  const artFor=k=>registry.assets[registry.primary[k]];
  function person(key) {
    const art=artFor(key);
    const face=art?ZPixel.avatar(art.pixels,48):el('span','fallback',key.slice(0,2).toUpperCase());
    const who=el('div','who',el('strong','',owner(key)));
    if(art)who.append(el('span','dim',tr('快照','Snapshot')));
    return el('div','person',face,el('div','identity',who,el('code','dim',short(key))));
  }
  function postBody(p) {
    const box=el('div','copy');
    if(p.text) {const msg=el('p','message',p.text);msg.dir='auto';box.append(msg);}
    if(p.attachments){
      if(allowPictures()&&p.media?.[0]?.cid)box.append(pictures.make(p));
      else box.append(el('span','dim',tr('未加载外部附件','External attachments not loaded')+' · '+p.attachments));
    }
    if(p.kind==='repost') {
      const original=model.posts.get(p.target);
      box.append(el('div','quoted',original?owner(original.author)+' · '+original.text:tr('转发的原帖不在快照中','Original post unavailable')));
    }
    return box;
  }
  function postCard(p,full=false) {
    const stat=model.stats.get(p.id);
    const header=el('div','post-top',person(p.author),el('span','category',icon(p.board),label(p.board)));
    const stats=el('div','stats',el('span','',icon('heart'),String(stat.likes.size)),
      el('span','',icon('reply'),String(stat.replies.length)),el('span','',icon('share'),String(stat.reposts.length)));
    const footer=el('div','post-footer',stats,el('time','',date(p.created)));
    const card=el('article',full?'post full':'post',header,postBody(p),footer);
    card.dataset.post=p.id;
    if(!full) {
      const open=button('',()=>thread(p),'post-link');
      open.setAttribute('aria-label',tr('查看讨论','Read discussion')+' · '+owner(p.author));
      card.append(open);
    }
    return card;
  }
  function thread(p) {
    const replies=model.thread(p.id),body=el('div','thread');
    const children=[postCard(p,true)];
    const parent=model.posts.get(p.target);
    if(parent && parent.id!==p.id) children.unshift(button(tr('查看上文','View parent post'),()=>thread(parent),'plain','reply'));
    const info=el('details','metadata',el('summary','',tr('查看编号和作者公钥','Post ID and author key')),
      pair('ID',p.id),pair(tr('作者','Author'),p.author));
    children.push(info,el('h3','reply-title',tr('全部回复','Replies')+' · '+replies.length),body);
    let shown=0;
    const next=button(more(),draw);
    function draw(){
      next.remove();
      for(const {post,depth} of replies.slice(shown,shown+24)) {
        const card=postCard(post,true);
        if(depth>1)card.classList.add('nested');
        body.append(card);
      }
      shown+=24;if(shown<replies.length)body.append(next);
    }
    draw();dialog(label(p.board),...children);
  }
  const empty=(title,body)=>el('div','empty',icon('box'),el('h2','',title),el('p','dim',body));
  function community(main,side) {
    const statusBox=el('section','history');statusBox.id='history';main.append(statusBox);
    historyStatus();
    const tabs=el('div','boards'),posts=el('div','posts'),count=el('span','dim');
    const find=el('input','search');find.value=query;find.type='search';
    find.placeholder=tr('搜索帖子、作者或编号','Search posts, authors or IDs');find.setAttribute('aria-label',find.placeholder);
    const ordering=el('select','order');
    ordering.setAttribute('aria-label',tr('排序','Sort'));
    for(const [value,name] of [['new',tr('最新','Latest')],['oldest',tr('最早','Oldest')],['active',tr('讨论最多','Most replies')],['liked',tr('获赞最多','Most likes')]]) {
      const option=el('option','',name);option.value=value;ordering.append(option);
    }
    ordering.value=sort;
    main.append(tabs,el('div','tools',el('label','find',icon('search'),find),ordering),el('div','results',count),posts);
    for(const k of ['all',...CommunityModel.boards]){
      tabs.append(pressed(button(label(k),()=>{board=k;limit=18;render();},'board',k),k===board));
    }
    function draw() {
      const q=query.trim().toLowerCase();
      const rows=q?[...model.posts.values()].filter(p=>(board==='all'||p.board===board)&&
        [p.text,p.author,p.id,owner(p.author)].some(v=>v.toLowerCase().includes(q))).sort(model.newest):[...model.rank('new',board)];
      const score=p=>{const st=model.stats.get(p.id);return sort==='active'?st.replies.length:st.likes.size;};
      if(sort==='oldest')rows.sort(model.oldest);
      else if(sort!=='new')rows.sort((a,b)=>score(b)-score(a)||model.newest(a,b));
      count.textContent=label(board)+' · '+rows.length;
      posts.replaceChildren(...rows.slice(0,limit).map(p=>postCard(p)));
      if(rows.length>limit)posts.append(button(more(),()=>{limit+=18;draw();},'button more'));
      if(!rows.length&&!local&&!query&&board==='all'&&!source?.events?.length) {
        posts.append(empty(status.phase==='synced'?tr('没有公开讨论','No public discussions'):tr('暂无本地帖子','No local posts yet'),
          status.enabled?tr('读取到的帖子会在这里显示。','Posts appear here as the reader finds them.'):
          tr('同意同步后，即可在这里阅读主网帖子。也可以导入离线快照。','Enable sync to read mainnet posts, or import an offline snapshot.')));
      } else if(!rows.length) {
        const item=empty(source?tr('没有匹配的讨论','No matching discussions'):tr('尚未载入公开快照','No public snapshot loaded'),
          source?tr('可换个板块、修改搜索词或导入另一份快照。','Choose another board, change the search or load another snapshot.'):
          tr('导入公开 JSON 后即可离线阅读。请勿导入钱包文件。','Load public JSON to read offline. Never load wallet files.'));
        item.append(snapshotButton());posts.append(item);
      }
    }
    refreshFeed=draw;
    find.addEventListener('input',()=>{query=find.value;limit=18;draw();});
    ordering.addEventListener('change',()=>{sort=ordering.value;limit=18;draw();});draw();
    const tags=new Map();
    for(const p of model.rank('new',board))for(const k of CommunityModel.tags(p.text))if(k.length<=36)
      tags.set(k,(tags.get(k)||0)+1);
    if(tags.size) {
      const cloud=el('section','box',el('h2','mini',tr('讨论标签','Topics')));
      for(const [k,n] of [...tags].sort((a,b)=>b[1]-a[1]).slice(0,7)) {
        const b=button(k,()=>{find.value=query=k;limit=18;draw();find.focus();},'topic');
        b.append(el('code','dim',String(n)));cloud.append(b);
      }
      side.append(cloud);
    }
    side.append(studioPromo());
  }
  function studioPromo() {
    const b=button('',()=>navigate('studio'),'promo');
    b.append(ZPixel.avatar(ZPixel.templates[1],60),el('div','',el('b','',label('studio')),el('small','','32 × 32 · 512 B')),icon('next'));
    return b;
  }
  function assetPage(a) {
    const o=a.offer;
    const actions=el('div','actions',
      button(tr('导出 512 字节','Save 512 bytes'),()=>saveBin(a.pixels),'button','down'),
      button(tr('在画室编辑副本','Edit a copy'),()=>{getEditor();editor.load(a.pixels);detail.close();navigate('studio');},'button primary','studio'));
    const parts=[el('div','portrait',ZPixel.avatar(a.pixels,192)),pair(tr('铸造编号','Mint ID'),a.id),
      pair(tr('持有人','Holder'),a.owner),pair(tr('转让次数','Transfers'),a.transfers)];
    if(o)parts.push(pair(tr('挂单编号','Listing ID'),o.id),pair(tr('挂单价','Asking price'),amount(o.price)),
      el('p','gold',tr('历史快照无法确认当前归属或报价。切勿直接转账。','The snapshot cannot confirm current ownership or price. Never pay a listing directly.')));
    parts.push(actions);
    dialog('Z · '+short(a.id),...parts);
  }
  function market(main,side) {
    const host=el('div','chart'),filters=el('div','filters'),grid=el('div','gallery');
    main.append(el('div','market',host,filters,grid));
    const trades=registry.trades.map(t=>({...t,pixels:registry.assets[t.asset]?.pixels}));
    chart=ZChart.mount(host,trades,{network:source?.network});
    function draw(){
      filters.replaceChildren();
      const list=assets.filter(a=>a.offer);
      for(const [k,name,n] of [['all',tr('全部身份','All identities'),assets.length],['offers',tr('挂单','Listings'),list.length]]) {
        filters.append(pressed(button(name+' · '+n,()=>{scope=k;limit=18;draw();},'filter'),k===scope));
      }
      grid.replaceChildren();
      const rows=scope==='offers'?list:assets;
      for(const a of rows.slice(0,limit)) {
        const o=a.offer;
        const card=button('',()=>assetPage(a),'asset');
        const status=!o?tr('未挂单','Unlisted'):o.lock?tr('已锁单','Reserved'):o.atomic?'V2 · '+tr('原子交易','Atomic'):tr('仅展示 · V1','Display only · V1');
        card.append(ZPixel.avatar(a.pixels,192),el('code','','#'+a.id.slice(0,8).toUpperCase()),el('small','dim',status),
          el('strong','gold',o?amount(o.price):'—'));
        grid.append(card);
      }
      if(!rows.length)grid.append(empty(tr('暂无记录','No records'),local?
        tr('此快照没有对应的公开身份记录。','No matching public identities in this snapshot.'):
        tr('主网同步仅加载论坛帖子。请导入公开身份快照查看市场。','Mainnet sync covers the forum. Import a public identity snapshot to view the market.')));
      if(rows.length>limit)grid.append(button(more(),()=>{limit+=18;draw();},'button more'));
    }
    draw();
    side.append(el('section','box',el('h2','mini',icon('market'),tr('行情说明','Price history')),
      el('p','dim',tr('小时、日线与周线基于快照收录的实际成交。单笔挂单不会生成 K 线。','Hourly, daily and weekly candles use completed sales in the snapshot. Listings do not create candles.')),
      el('p','gold',tr('此市场只读，不能下单、核对或保留钱包资金。请在原设备处理订单，勿向挂单地址直接转账。','This market is read-only. It cannot place orders, check or reserve wallet funds. Manage orders on the original device. Never pay a listing directly.'))),studioPromo());
  }
  function save(blob,name) {
    const link=document.createElement('a'),url=URL.createObjectURL(blob);
    link.href=url;link.download=name;document.body.append(link);link.click();link.remove();
    setTimeout(()=>URL.revokeObjectURL(url),4000);
  }
  function saveBin(value) {
    const bytes=Uint8Array.from(value.match(/../g),pair=>parseInt(pair,16));
    save(new Blob([bytes],{type:'application/octet-stream'}),'Zecmail-Masquerade-32x32.bin');
  }
  function getEditor() {
    if(!editor) {
      studioHost=el('div','studio-host');
      editor=ZPixel.mount(studioHost);
    }
  }
  function studioPage(main,side) {
    getEditor();
    const file=el('input','');file.type='file';file.accept='.bin,.hex,.txt';file.hidden=true;
    file.addEventListener('change',async()=>{
      const src=file.files[0];if(!src)return;file.value='';
      try{
        if(src.size>4096)throw Error();
        const value=/\.bin$/i.test(src.name)&&src.size===512?
          Array.from(new Uint8Array(await src.arrayBuffer()),n=>n.toString(16).padStart(2,'0')).join(''):
          (await src.text()).trim().toLowerCase();
        if(!ZPixel.valid(value))throw Error();
        editor.load(value);notify(tr('已载入头像，可以撤销。','Portrait loaded. Undo is available.'));
      }catch(_){notify(tr('需要 512 字节的 .bin 或 1024 个十六进制字符。','Use a 512-byte .bin or 1,024 hexadecimal characters.'));}
    });
    const raw=button(tr('导出 512 字节','Save 512 bytes'),()=>saveBin(editor.value()),'button primary','down');raw.id='export-bin';
    const png=button(tr('导出 PNG','Save PNG'),()=>{
      ZPixel.avatar(editor.value(),512).toBlob(blob=>{if(blob)save(blob,'Zecmail-Masquerade-portrait.png');},'image/png');
    },'button','down');png.id='export-png';
    const hex=button(tr('导出 HEX','Save HEX'),()=>save(new Blob([editor.value()],{type:'text/plain'}),'Zecmail-Masquerade-32x32.hex'),'button');
    const loadRaw=button(tr('导入 BIN / HEX','Load BIN / HEX'),()=>file.click(),'button','up');loadRaw.id='import-bin';
    studio=el('div','studio',studioHost,file,el('div','actions',loadRaw,hex,png,raw),
      el('p','dim',tr('画稿只保留在本页，关闭前请导出。此处不会铸造身份或发布到链上。','Export before closing this page. Drafts stay in memory. This page cannot mint or publish.')));
    main.append(studio);
    side.prepend(el('section','box guide',el('h2','mini',icon('studio'),tr('头像格式','Portrait format')),
      pair(tr('画布','Canvas'),'32 × 32'),pair(tr('调色板','Palette'),tr('16 色','16 colors')),
      pair(tr('每像素','Per pixel'),'4 bits'),pair(tr('原图','Raw file'),'512 B'),
      el('p','dim',tr('原图按行保存，每个字节记录两个像素。HEX 为文本格式，PNG 为 512 像素预览图。','The raw file stores two pixels per byte in row order. HEX is plain text. PNG is a 512-pixel preview.')),
      el('p','dim',tr('可导入 PNG 或 JPEG。方向键移动光标，空格绘制，右键取色。','Import PNG or JPEG. Use arrows to move, Space to draw and right-click to pick a color.'))));
  }
  window.ZecMailViewer=Object.freeze({open:navigate,loadSnapshot(value){if(!value)throw Error('Missing snapshot');importSnapshot(value);}});
  window.addEventListener('hashchange',showRoute);showRoute();
  historyCommand=HistoryReader.connect(updateHistory);
})();
