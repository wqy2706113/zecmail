(function(root) {
  'use strict';
  const Z=root.ZID, {T,short}=Z, P=root.ZPixel;
  const levels=[
    [0,'Electron','电子','전자'],[1,'Proton','质子','양성자'],[4,'Atomic nucleus','原子核','원자핵'],
    [10,'Atom','原子','원자'],[24,'Molecule','分子','분자'],[48,'Cell','细胞','세포'],
    [96,'Human body','人体','인체'],[168,'Earth','地球','지구'],[288,'Sun','太阳','태양'],
    [480,'Solar System','太阳系','태양계'],[800,'Milky Way','银河系','은하수'],
    [1280,'Local Group','本星系群','국부 은하군'],[2048,'Cosmic web','宇宙网','우주 거대 그물'],
    [3200,'Observable universe','可观测宇宙','관측 가능한 우주']
  ];
  const lvl=n=>levels.filter(x=>n>=x[0]*3600).length||1;
  const levelName=n=>T(...levels[n-1].slice(1));
  const icon=(n,size)=>root.ZSymbols.icon(n,size);
  const fmt=n=>Math.floor(n/3600)+' h '+Math.floor(n%3600/60)+' min';
  const title=()=>T('Z Identity','Z 身份','Z 신원');
  const label=k=>({
    zmint:T('Mint Z identity','铸造 Z 身份','Z 신원 발행'),
    zbind:T('Link mail key','绑定邮箱公钥','메일 키 연결'),
    zunbind:T('Unlink mail key','解除邮箱绑定','메일 키 연결 해제'),
    zlevel:T('Publish online level','发布在线等级','온라인 등급 공개'),
    zpick:T('Set as my Z avatar','设为当前 Z 头像','Z 아바타 선택'),
    zask:T('List for ZMR','以 ZMR 挂单','ZMR 판매 등록'),
    zlist2:T('List for automatic transfer','原子交易挂单','원자 거래 등록'),
    zupgrade:T('Upgrade listing to automatic transfer','将挂单升级为原子交易','원자 거래로 전환'),
    zhold2:T('Reserve at the listed price','按挂单价格锁单','판매 가격으로 예약'),
    zbid:T('Request purchase','提交购买意向','구매 신청'),
    zlock:T('Reserve for buyer','锁定给买家','구매자 지정'),
    zdrop:T('Cancel order','撤销订单','주문 취소'),
    zfill:T('Transfer avatar and ID','转让头像与编号','아바타 및 번호 이전')
  })[k];
  const node=(tag,cls,...kids)=>{const x=document.createElement(tag); x.className=cls; x.append(...kids);return x;};
  const pane=(...kids)=>node('section','zi-pane',...kids);
  const muted=t=>node('p','zi-muted',t);
  const row=(...items)=>node('div','zi-row',...items);
  let s,host,dlg,body,notice,bar,tool,tab='home',subject,draft,busy=false,changed=false;
  function fail(err) {
    if(!notice?.isConnected) return;
    notice.textContent=ZecI18n.display(err?.message||String(err));
    notice.hidden=false;
    notice.scrollIntoView({block:'nearest'});
  }
  function btn(text,task,cls='zi-btn'){
    const b=node('button',cls,text);b.type='button';
    b.onclick=async()=>{ if(busy)return; try{await task();}catch(e){fail(e);} };
    return b;
  }
  function asset(key) {
    if(!s?.chain||!s.zid?.ready)return;
    const r=s.zid.registry, a=r.assets[r.primary[key]];
    return a?.owner===key && P.valid(a.pixels) ? a : undefined;
  }
  function score(key){
    const x=s.zid?.scores[key]||{posts:0,activity:0,likes:0};
    return {...x,total:x.posts+x.activity+x.likes};
  }
  function secs(key) {
    return key===s.me ? (s.zid?.seconds||0) : (s.zid?.registry.minutes[key]||0)*60;
  }
  function badge(key){
    const mark=Z.mark();
    mark.title+=' · '+short(asset(key).id)+' · '+T('Credit','信用分','신용 점수')+' '+score(key).total;
    if(key===s.me || s.zid.registry.minutes[key]){
      const n=lvl(secs(key));
      mark.append(node('span','zi-badge-level','L'+n));
      mark.title+=' · '+levelName(n)+(key===s.me?'':T(' (self-reported)','（本人申报）',' (자체 신고)'));
    }
    mark.setAttribute('aria-label',mark.title);
    return mark;
  }
  function portrait(a){const n=P.avatar(a.pixels,64);n.classList.add('avatar');return n;}
  function review(container,e,parts){
    const a=s.zid?.registry.assets[e.target];
    if(a) container.append(P.avatar(a.pixels,72));
    if(e.kind==='zmint') {
      container.classList.add('zi-mint-review');
      container.append(P.avatar(e.text,112),
        node('strong','',T('The full 512-byte avatar goes on-chain. No IPFS needed.',
          '512 字节头像完整上链，无需 IPFS。','512바이트 아바타 전체를 블록체인에 저장합니다. IPFS는 필요 없습니다.')),
        muted(T(`Each memo holds 512 bytes. The encoded pixels and signature span ${parts} memos in one transaction. The ID is unique. Anyone can copy or mint the same design.`,
          `每条备注最多 512 字节。编码后的像素和签名分成 ${parts} 条备注，写入同一笔交易。编号唯一，图案可被复制或再次铸造。`,
          `메모당 최대 512바이트입니다. 인코딩된 픽셀과 서명을 메모 ${parts}개로 나누어 한 거래에 기록합니다. 번호는 고유하지만 그림은 복사하거나 다시 발행할 수 있습니다.`)));
    }else if(['zlist2','zupgrade','zhold2'].includes(e.kind)){
      const {rows,warnings}=root.ZMarket.publication(s,e);
      for(const [name,value] of rows)container.append(muted(name),node('code','public-key',value));
      for(const warning of warnings)container.append(muted(warning));
    }else if(e.kind==='zask'){
      const [p,address]=e.text.split('|');
      const price=String(p).padStart(9,'0');
      container.append(node('strong','',price.slice(0,-8)+'.'+price.slice(-8)+' ZMR'),node('code','public-key',address),
        muted(T('This receiving address becomes public.','收款地址将公开。','받는 주소가 공개됩니다.')));
      container.append(muted(T('Display only. Upgrade this listing separately to authorize automatic transfer.',
        '仅展示。需另行升级此单并授权，才可自动交割。','표시 전용입니다. 자동 양도는 별도로 이 판매를 전환하고 승인해야 합니다.')));
    }else if(e.kind==='zbind'){
      container.append(muted(T('Anyone will be able to associate your public mail key with this account.',
        '绑定后，任何人都可以把这个邮箱公钥与社区账号关联。解除绑定不会抹去历史记录。','메일 공개 키와 커뮤니티 계정의 연결이 공개됩니다.')),node('code','public-key',JSON.parse(e.text).key));
    }else if(e.kind==='zlevel'){
      container.append(muted(fmt(Number(e.text)*60)+' · '+levelName(lvl(Number(e.text)*60))));
    }else if(e.text){
      const o=a?.offer;
      if(e.kind==='zlock'||e.kind==='zfill'){
        const buyer=e.kind==='zfill'?o?.buyer:o?.bids.find(b=>b.id===e.text)?.buyer;
        container.append(muted(T('Buyer','买家','구매자')),node('code','public-key',buyer||'—'));
      }
      container.append(node('code','public-key',e.text));
    }
  }
  function pending(){
    return s.events.some(e=>e.author===s.me&&e.kind.startsWith('z')&&s.chain_pending.includes(e.id));
  }
  async function send(kind,target='',text=''){
    if(busy)return false;
    if(!s.zid?.ready||pending())throw Error(T('Wait for the index and pending actions.','请等待同步完成及上一笔 Z 操作上链。','동기화 및 승인 대기 작업을 확인하세요.'));
    busy=true;
    try{
      const ok=await host.publish({kind,target,text});
      if(ok){if(kind==='zmint')draft=null;subject=s.me;show(kind==='zmint'?'home':tab);}
      return ok;
    }finally{busy=false;}
  }
  function publishButton(kind,fn){
    const b=btn(label(kind),fn,'zi-btn zi-solid');
    b.disabled=!s.zid?.ready||pending();
    return b;
  }
  function summaryCard(a,key){
    const own=key===s.me,n=lvl(secs(key));
    const hero=node('div','zi-hero');
    const cover=P.avatar(a?.pixels||P.templates[0],160);
    cover.classList.add('zi-tile');
    const syncing=own&&s.chain&&!s.zid?.ready;
    const titleRow=row(node('h2','',a?host.name(key):syncing?T('Checking ownership','正在核对身份归属','소유권 확인 중'):T('Your first Z identity','你的第一枚 Z 身份','첫 Z 신원')));
    if(a) titleRow.append(badge(key));
    const info=node('div','zi-hero-text',node('code','zi-kicker',a?short(a.id):T('OPTIONAL  /  512 B','可选身份  /  512 B','선택 사항  /  512 B')),titleRow);
    if(a) {
      const infoId=node('code','zi-long',a.id);
      const detail=node('details','zi-id',node('summary','',T('Full ID','完整编号','전체 번호')),infoId);
      info.append(row(node('span','zi-label',T('Credit','信用分','신용')+' '+score(key).total),
        node('span','zi-label',own||secs(key)?'Lv.'+n+' · '+levelName(n):T('Level private','等级未公开','등급 비공개'))),detail);
    }else if(syncing){
      info.append(muted(T('Your avatar and credit will appear after identity history syncs. Wait before minting again.',
        '同步身份历史后才能确认头像和信用分。请先等待同步，无需重复铸造。','기록 동기화 후 아바타와 신용 점수를 확인할 수 있습니다. 다시 발행하기 전에 기다려 주세요.')));
    }else{
      info.append(muted(T('Design a 32 × 32 avatar. Mint it to show a verified badge in Community. Link your mail key only if you choose.',
        '画一枚 32 × 32 的头像，铸造后在社区显示持有徽标。绑定邮箱由你决定，跳过也能照常发帖和收信。',
        '32 × 32 아바타를 발행하면 커뮤니티 소유 배지가 표시됩니다. 메일 연결은 선택 사항입니다.')));
      if(own)info.append(btn(T('Open studio','进入画室','스튜디오 열기'),()=>show('studio'),'zi-btn zi-solid'));
    }
    const star=node('div','zi-orbit',icon(n,116),node('span','',a&&(!own&&!secs(key))?'Z':levelName(n)));
    const rings=node('div','zi-rings');
    rings.setAttribute('aria-hidden','true');
    hero.append(rings,cover,info,star);
    return hero;
  }
  const creditInfo=()=>T('Included events in the local index. A removed action stops counting. Self-likes and repeat likes do not count.',
    '按本机已收录的链上互动计算，撤回后扣除。自赞、重复点赞不计分。分数只反映社区活动。',
    '로컬에 기록된 온체인 활동 기준입니다. 취소, 본인 및 중복 좋아요는 제외됩니다.');
  function creditCard(key) {
    const sc=score(key);
    const p=pane(row(node('h3','',T('Community credit','社区信用','커뮤니티 신용')),node('b','zi-total',String(sc.total))));
    const metric=(en,zh,ko,val)=>node('div','zi-metric',node('span','',T(en,zh,ko)),node('b','',String(val)));
    p.append(metric('Post +2 · up to 10/day','发帖 +2 · 每天最多 10 分','게시 +2 · 일 10점',sc.posts),
      metric('Reply or repost +1 · up to 10/day','回复或转发他人 +1 · 每天最多 10 分','답글·공유 +1 · 일 10점',sc.activity),
      metric('Likes received +3 · up to 30/day','获赞 +3 · 每天最多 30 分','받은 좋아요 +3 · 일 30점',sc.likes),
      muted(creditInfo()),muted(T('One like per giver and recipient per UTC day.','同一账号给同一作者的赞，每个 UTC 日只计一次。','동일 계정 간 좋아요는 UTC 기준 하루 한 번만 반영됩니다.')));
    return p;
  }
  function progressCard(key){
    const own=key===s.me,seconds=secs(key),n=lvl(seconds);
    const p=pane(row(node('h3','',T('Online growth','在线成长','온라인 성장')), node('code','zi-kicker','LV '+String(n).padStart(2,'0'))));
    const clock=node('div','zi-clock',icon(n,64),node('div','',node('strong','',levelName(n)),muted(fmt(seconds))));
    const progress=node('progress','zi-progress');
    progress.max=n===14?1:(levels[n][0]-levels[n-1][0])*3600;
    progress.value=n===14?1:seconds-levels[n-1][0]*3600;
    if(own||seconds)p.append(clock,progress,muted(n<14?T('Next','下一级','다음')+' · '+levelName(n+1)+' / '+levels[n][0]+' h':T('Top level','已达最高等级','최고 등급')));
    if(own)p.append(muted(T('Today','今日有效时长','오늘')+'  '+fmt(s.zid?.today||0)+' / 8 h'));
    else p.append(muted(seconds?T('Shared by the owner. Time cannot be independently verified.','时长由本人申报，其他用户无法独立核实。','소유자의 자체 신고 정보입니다.'):T('The owner has not shared a level.','持有人尚未公开等级。','소유자가 등급을 공유하지 않았습니다.')));
    p.append(btn(T('View all 14 levels','查看全部 14 个等级','14단계 보기'),()=>show('levels')));
    return p;
  }
  function home(){
    const key=subject,own=key===s.me,a=asset(key);
    body.append(summaryCard(a,key));
    if(own) {
      const account=node('details','zi-id zi-device',
        node('summary','',T('Community account & devices','社区账号与设备','커뮤니티 계정 및 기기')+' · '+short(key)),
        node('code','zi-long',key),
        muted(T('Compare this public key on both devices. Your wallet phrase alone cannot restore the community key. Use a complete backup from the original device and restore it on a fresh profile on the same network.',
          '请在两台设备上核对上方社区公钥。仅凭钱包助记词无法恢复社区密钥。请从原设备导出完整备份，在同一网络的空白配置中恢复。','두 기기에서 이 공개 키를 확인하세요. 지갑 복구 문구만으로 커뮤니티 키를 복원할 수 없습니다. 기존 기기의 전체 백업을 같은 네트워크의 새 프로필에 복원하세요.')),
        muted(T('The backup includes local progress. The same account also picks up its highest published level after sync. Unpublished time stays on the device.',
          '完整备份包含备份时的本机进度。同一账号同步后还会读取已发布的最高等级。未发布的新增时长只保存在本机。','전체 백업에는 로컬 진행 상황이 포함됩니다. 동기화 후 같은 계정에서 공개한 최고 등급을 반영합니다. 미공개 시간은 기기에만 남습니다.')),
        btn(T('Open complete backup','前往完整备份','전체 백업 열기'),()=>root.go('vault.html?kind=complete')));
      body.append(account);
    }
    if(a&&own){
      const bind=pane(node('h3','',T('Mail verification','邮箱认证','메일 인증')),
        muted(a.mail?T('Linked mail fingerprint','已绑定的邮箱指纹','연결된 메일 지문'):T('Optional. Linking publishes your mail public key under this community account.',
        '可选。持有徽标只证明你控制此头像。绑定会公开你的邮箱公钥与社区账号的关联。','선택 사항입니다. 메일 공개 키와 이 계정이 연결됩니다.')));
      if(a.mail)bind.append(node('code','zi-long',a.fingerprint),publishButton('zunbind',()=>send('zunbind',a.id)));
      else bind.append(publishButton('zbind',async()=>{
        const proof=await api('z_mail_proof',{asset:a.id});
        if(!dlg?.open||asset(s.me)?.id!==a.id)return;
        await send('zbind',a.id,JSON.stringify({key:proof.key,sig:proof.sig}));
      }));
      const mine=pane(node('h3','',T('My avatars','我的头像','내 아바타')));
      for(const item of Object.values(s.zid.registry.assets).filter(x=>x.owner===key)){
        const r=row(P.avatar(item.pixels,40),node('code','',short(item.id)));
        if(a.id!==item.id)r.append(btn(T('Use','使用','선택'),()=>send('zpick',item.id)));
        else r.append(node('span','zi-label',T('Active','当前','사용 중')));
        r.append(btn(item.offer?T('Order','查看挂单','주문'):T('List','出售','판매'),()=>show('market',item.id)));
        mine.append(r);
      }
      body.append(node('div','zi-grid',mine,bind));
    }
    body.append(node('div','zi-grid',creditCard(key),progressCard(key)));
    if(a)body.append(muted(T('Only the avatar and ID change hands. Credit, mail and online growth stay with the account.',
      '出售只转让头像和编号。信用与在线等级留在原账号，邮箱关联在交割时解除。','아바타와 번호만 이전됩니다. 신용과 등급은 계정에 남고 메일 연결은 해제됩니다.')));
  }
  function growth(){
    const h=subject,n=lvl(secs(h)),own=h===s.me,a=asset(h);
    const top=pane(node('h3','',T('From electron to universe','从电子到宇宙','전자에서 우주까지')),
      muted(T('While you hold a Z avatar, keep Community unlocked and your node online. Wallet, mail and community all count. Up to 8 hours per UTC day. Sleep and long offline gaps stop the clock.',
        '持有 Z 身份后，保持社区解锁、节点在线。停留在钱包、邮箱或社区都能累计，每个 UTC 日上限 8 小时。休眠、长时间断网或锁定时暂停。','Z 아바타 보유 중 커뮤니티 잠금을 해제하고 노드 연결을 유지하세요. UTC 기준 하루 8시간까지 누적됩니다. 절전, 장시간 단절, 잠금 시 중단됩니다.')));
    if(own&&a){
      const minutes=Math.floor(secs(h)/60);
      const b=publishButton('zlevel',()=>send('zlevel',a.id,String(minutes)));
      b.disabled ||= minutes<1||minutes<=(s.zid.registry.minutes[h]||0);
      top.append(row(node('span','zi-label',fmt(secs(h))),b),
        muted(T('This account uses the higher of local and published time. Publishing discloses your cumulative minutes and costs a fee. It does not affect credit or discounts.',
          '同一社区账号取本机与已发布时长的较高值，不跨设备相加。发布会公开累计分钟数并产生手续费，不影响信用或折扣。','같은 계정의 로컬 시간과 공개 시간 중 더 높은 값을 사용합니다. 누적 분을 공개하면 수수료가 들며 신용과 할인에 영향을 주지 않습니다.')));
    }
    const list=node('div','zi-stage-list');
    for(let i=1;i<=14;i++){
      const [hours]=levels[i-1];
      const card=node('div','zi-stage',icon(i,42),node('div','',node('code','',String(i).padStart(2,'0')+' / '+hours.toLocaleString()+' h'),node('h3','',levelName(i))));
      if(a&&(own||secs(h))){if(n===i)card.classList.add('zi-here');if(n>i) card.append(node('span','zi-tick','✓'));}
      list.append(card);
    }
    body.append(top,list);
  }
  function studio(){
    const holder=node('div','zi-surface');
    const mint=publishButton('zmint',async()=>{
      const pixels=tool.value();
      if(new Set(pixels).size<2)throw Error(T('Draw with at least two colors.','请至少使用两种颜色。','두 가지 이상의 색을 사용하세요.'));
      if(await send('zmint','',pixels))draft=null;
    });
    const intro=muted(T('512 bytes of art. Signing and on-chain framing take extra space. No IPFS. The preview shows the fee before you decide.',
      '头像原图占 512 字节，签名和链上封装另计。不需要 IPFS，先预览手续费再决定是否铸造。','원본은 512바이트입니다. 서명과 프레임은 별도입니다. IPFS 없이 수수료를 검토한 후 발행합니다.'));
    const foot=node('div','zi-studio-footer',intro,mint);
    body.append(holder,foot);
    tool=P.mount(holder,{value:draft,onChange:hex=>{draft=hex;}});
  }
  function stateMessage(){
    if(!s.chain)return T('On-chain mode is off. You can design a portrait now. Enable it to mint.',
        '当前未启用链上模式。可以先画头像，铸造时再启用。','온체인 모드를 켜야 발행할 수 있습니다. 먼저 그려 보세요.');
    if(!s.zid?.ready)return T('Sync identity history to verify ownership. Older blocks may require extra data.',
      '同步身份历史后才能验证归属，补读早期区块会消耗流量。','소유권 확인을 위해 이전 블록을 동기화하세요. 데이터가 추가로 사용됩니다.');
    if(pending())return T('Action submitted. Waiting for a block. Do not submit it again.','已提交，等待区块确认。请勿重复提交。','블록 승인을 기다리는 중입니다. 다시 제출하지 마세요.');
    return '';
  }
  function refreshNotice(){
    if(!notice)return;
    notice.replaceChildren();
    const message=stateMessage();
    if(message)notice.append(node('span','',message));
    if(!s.chain)notice.append(btn(T('Settings','设置','설정'),host.settings));
    else if(!s.zid?.ready&&!s.zid?.deep)notice.append(btn(T('Load history','补读历史','기록 불러오기'),async()=>{await host.history();refreshNotice();}));
    if(changed)notice.append(btn(T('New data · refresh','数据已更新，点击刷新','새 데이터 · 새로고침'),()=>show(tab)));
    notice.hidden=!notice.childNodes.length;
  }
  function cleanup(){
    if(tab==='studio'&&tool?.value)draft=tool.value();
    tool?.destroy?.();tool=null;
  }
  async function refresh(){await host.refresh();if(dlg?.open)show(tab);}
  function show(next,focus){
    if(!dlg?.open)return;
    const expanded=next==='home'&&body.querySelector('.zi-device')?.open;
    cleanup();tab=next;changed=false;
    if(next==='studio'||next==='market')subject=s.me;
    if(!asset(subject))subject=s.me;
    bar.replaceChildren();
    const tabs=[['home',subject===s.me?T('My identity','我的身份','내 신원'):T('Holder','持有人','소유자')],
      ['studio',T('Studio','像素画室','픽셀 스튜디오')],['levels',T('Levels','宇宙等级','우주 등급')],['market',T('Market','身份市场','신원 마켓')]];
    for(const [k,label] of tabs){
      const b=btn(label,()=>show(k),'zi-tab');if(k===tab)b.setAttribute('aria-current','page');
      bar.append(b);
    }
    body.replaceChildren();refreshNotice();
    switch(tab){
      case 'home':home();if(expanded&&body.querySelector('.zi-device'))body.querySelector('.zi-device').open=true;break;
      case 'studio':studio();break;
      case 'levels':growth();break;
      case 'market':
        if(s.zid?.ready)tool=root.ZMarket.mount(body,{snapshot:s,publish:send,refresh,profileName:host.name,focus});
        else {const chart=pane();body.append(chart);tool=root.ZChart.mount(chart,[],{network:s.network});}
        break;
    }
    dlg.scrollTop=0;
  }
  function open(key){
    if(!s||dlg?.open)return;
    subject=key||s.me;
    dlg=node('dialog','zi-shell');
    dlg.setAttribute('aria-label',title());
    const close=btn('×',()=>dlg.close(),'zi-exit');
    close.setAttribute('aria-label',T('Close','关闭','닫기'));
    const brand=row(node('span','zi-monogram','Z'),node('h2','',title()),node('code','zi-kicker',s.network.toUpperCase()));
    const header=node('header','zi-top',brand,close);
    bar=node('nav','zi-tabs');body=node('div','zi-body');
    notice=node('div','zi-alert');notice.setAttribute('role','status');
    dlg.append(header,bar,notice,body);
    document.body.append(dlg);
    dlg.addEventListener('cancel',e=>{if(busy)e.preventDefault();});
    const dialog=dlg;
    dialog.addEventListener('close',()=>{
      if(dlg===dialog){cleanup();dlg=body=bar=notice=null;}
      dialog.remove();
    },{once:true});
    dlg.showModal();show('home');
  }
  function adopt(snapshot){
    const old=s;s=snapshot;
    if(!dlg?.open)return;
    if(!old||s.me!==old.me||s.network!==old.network){dlg.close();return;}
    if(busy)return;
    if(tab==='market')tool?.update?.(s);
    if(s.chain!==old.chain||s.zid?.ready!==old.zid?.ready||s.chain_pending.join()!==old.chain_pending.join()||
        s.zid?.atomic?.enabled!==old.zid?.atomic?.enabled||
        s.chain_ids.length!==old.chain_ids.length||s.chain_ids.some((x,i)=>x!==old.chain_ids[i])){
      if(tab==='market'){changed=true;refreshNotice();}
      else if(tab==='studio'){
        refreshNotice();
        const b=body.querySelector('.zi-studio-footer button');
        if(b)b.disabled=!s.zid?.ready||pending();
      }else show(tab);
    }
  }
  document.addEventListener('zid-tick',({detail})=>{
    if(!s?.zid)return;
    const before=lvl(secs(s.me));
    Object.assign(s.zid,detail);
    if(dlg?.open&&!busy&&subject===s.me){
      if(tab==='home'||tab==='levels'){
        const pos=dlg.scrollTop, focused=document.activeElement;
        if(!body.contains(focused)){show(tab);dlg.scrollTop=pos;}
      }
    }
    if(before!==lvl(secs(s.me)))host.refresh().catch(()=>{});
  });
  Object.assign(Z,{connect:h=>{host=h;},adopt,open,asset,badge,portrait,review,title,label,level:lvl});
})(window);
