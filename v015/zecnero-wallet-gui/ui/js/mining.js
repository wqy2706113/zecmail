(()=>{
'use strict';
const $=id=>document.getElementById(id), $$=s=>Array.from(document.querySelectorAll(s));
const dict={
 ...MiningProcess.labels,
lastStopTitle:['上次停止原因','최근 중지 사유','Last stop'],
stopPrivacy:['本机仅记录原因和时间，不含私密信息。','사유와 시각만 이 기기에 저장하며 개인 정보는 포함하지 않습니다.','Only the reason and time are saved on this Mac. No private data is recorded.'],
macSession:['最小化窗口后仍会挖矿。锁定钱包或退出应用会停止挖矿。','창을 최소화해도 채굴이 계속됩니다. 지갑을 잠그거나 앱을 종료하면 채굴이 중지됩니다.','Mining continues when you minimize the window. Locking the wallet or quitting the app stops mining.'],
stop_manual:['已手动停止','직접 중지함','Stopped manually'],
stop_wallet_locked:['钱包已锁定','지갑 잠김','Wallet locked'],
stop_network_changed:['已切换钱包网络','지갑 네트워크 변경됨','Wallet network changed'],
stop_wallet_changed:['已切换钱包','지갑 변경됨','Wallet changed'],
stop_app_exit:['已退出应用','앱 종료됨','App closed'],
stop_engine_exit:['挖矿进程已退出','채굴 프로세스 종료됨','Miner process exited'],
stop_telemetry_lost:['与挖矿进程的通信中断','채굴 프로세스와 통신이 끊김','Lost contact with the miner'],
stop_unexpected_algorithm:['挖矿任务的算法不符合要求','채굴 작업의 알고리즘 불일치','Unexpected mining algorithm'],
stop_launch_failed:['挖矿组件启动失败','채굴기 시작 실패','Miner failed to start'],
stop_interrupted:['上次挖矿意外中断','이전 채굴 세션이 중단됨','Mining session interrupted'],
Wallet:['钱包','지갑'],Inbox:['收件箱','받은 편지함'],Compose:['写邮件','편지 쓰기'],Contacts:['联系人','연락처'],Community:['社区','커뮤니티'],Mining:['挖矿','채굴'],Settings:['设置','설정'],'Lock wallet':['锁定钱包','지갑 잠금'],
Worker:['矿工名','작업자'],Uptime:['运行时长','가동 시간'],Hashrate:['实时算力','해시레이트'],Accepted:['接受份额','승인된 셰어'],Rejected:['拒绝份额','거부된 셰어'],Jobs:['收到任务','작업 수'],'CPU threads':['CPU 线程','CPU 스레드'],
'Mining process':['挖矿过程','채굴 과정'],illustration:['运行状态驱动的示意图','상태 기반 시각화','Status visualization'],'RandomX VM':['随机程序','가상 머신'],Scratchpad:['内存读写','메모리 접근'],'Target check':['目标校验','목표 확인'],
'Mining setup':['挖矿设置','채굴 설정'],'Pool directory':['官网矿池列表 ↗','풀 목록 ↗','Pool directory ↗'],Pool:['矿池合挖','공동 채굴'],Solo:['SOLO 独挖','단독 채굴'],Eco:['节能','절전'],Balanced:['均衡','균형'],Max:['全速','최대'],
bridge:['连接已配置的本机 zecnero-bridge','로컬 zecnero-bridge에 연결','Use my configured local zecnero-bridge'],
'Stratum endpoint':['矿池地址 · 主机名和端口','풀 주소 · 호스트 및 포트'],Payout:['收款地址 · 当前钱包','지급 주소 · 현재 지갑'],'Custom address':['手动填写','직접 입력'],'Custom payout':['自定义收款地址','직접 입력한 지급 주소'],
Network:['网络与矿池','네트워크 및 풀'],'Wallet tip':['钱包节点高度','지갑 노드 높이'],'Node peers':['节点连接数','피어 수'],Mode:['结算方式','보상 방식'],Fee:['矿池费率','풀 수수료'],'Minimum payout':['起付金额','최소 지급액'],'Engine log':['运行日志','채굴 기록'],'Block rewards':['钱包出块奖励','지갑 블록 보상'],
rewardsHint:['仅显示当前钱包近期收到的直接出块奖励。合挖分账请在矿池查询。','최근 지갑의 직접 채굴 보상만 표시합니다. 풀 지급은 풀에서 확인하세요.','Recent direct coinbase credits to this wallet only. Check pool payouts with the operator.'],
privacy:['锁定钱包或退出应用会自动停止挖矿。','지갑을 잠그거나 앱을 닫으면 중지됩니다.','Locking the wallet or quitting the app stops mining.'],
demo:['离线演示 · 算力和份额为示例数据。仅演示动画和操作，无需真实地址，不会挖矿或联网。','오프라인 데모 · 예시 데이터만 사용하며 채굴 및 연결은 없습니다.','Offline demo · Sample data only. No mining, wallet or network access.'],
'Get engine':['获取挖矿组件','채굴기 받기'],missing:['需要单独下载 Zecnero 官方 CPU 矿工。下载完成后仍需手动启动。','공식 CPU 채굴기를 다운로드하고 직접 시작하세요.','The official CPU miner is optional. Start it manually after download.'],
platform:['此系统暂不支持挖矿。','지원되지 않는 시스템입니다.','Unsupported platform.'],locked:['请先解锁钱包并完成备份。','지갑 잠금 해제와 백업이 필요합니다.','Unlock the wallet and complete the backup first.'],network:['请使用主网钱包。','메인넷 지갑을 선택하세요.','Select a Mainnet wallet.'],
integrity:['组件校验失败。已阻止启动，请核对官方文件。','파일 검증 실패로 실행을 차단했습니다.','Component integrity check failed. Launch blocked.'],
download:['下载失败，请检查网络后重试。','네트워크 확인 후 다시 시도하세요.','Download failed. Check your connection and retry.'],
storage:['无法保存组件或配置，请检查文件权限和已有组件。','구성 파일을 저장할 수 없습니다.','Cannot save the component or config. Check permissions and existing files.'],
archive:['官方组件解包失败。','압축 해제 실패.','Could not unpack the official archive.'],
spawn:['组件未能运行，请检查系统兼容性及权限。','실행 권한 및 호환성을 확인하세요.','Launch failed. Check platform compatibility and permissions.'],
endpoint:['请输入矿池的主机名和端口，或打开官网矿池列表选择。','호스트와 포트를 입력하거나 풀을 선택하세요.','Enter host:port or choose a pool from the directory.'],
worker:['矿工名须为 1–32 位英文字母、数字、短横线或下划线。','작업자 이름은 영문, 숫자, - 또는 _ 1~32자입니다.','Use 1–32 letters, digits, hyphens or underscores.'],
port:['该端口与挖矿模式或 TLS 设置不匹配，请重新选择矿池。','모드 또는 TLS 포트가 맞지 않습니다.','The port does not match the mode or TLS setting. Reselect the pool.'],
kind:['该矿池的收款地址类型不匹配。','지급 주소 종류가 맞지 않습니다.','The pool requires another payout type.'],
address:['收款地址无效，请核对主网地址及类型。','메인넷 지급 주소를 확인하세요.','Check the Mainnet payout address and type.'],
changed:['钱包地址或可用线程已变更，请刷新后重新核对。','주소 또는 스레드가 변경되었습니다. 새로 고침하세요.','Address or CPU availability changed. Refresh and review again.'],
account:['此矿池要求专用账户，暂不支持。','전용 계정이 필요한 풀은 지원되지 않습니다.','Account login required. Unsupported.'],
expired:['确认已过期，请重新核对。','만료되었습니다. 다시 확인하세요.','Review expired. Check again.'],
'Start mining':['开始挖矿','채굴 시작'],'Stop mining':['停止挖矿','채굴 중지'],'Play demo':['播放演示','데모 시작'],'Stop demo':['停止演示','데모 중지'],
idle:['未启动','대기','Idle'],starting:['正在启动','시작 중','Starting'],connecting:['连接中','연결 중','Connecting'],initializing:['初始化内存','메모리 초기화','Allocating memory'],mining:['挖矿中','채굴 중','Mining'],disconnected:['连接中断','연결 끊김','Disconnected'],stopped:['已停止','중지됨','Stopped'],error:['运行异常','오류','Engine error'],connected:['已连接','연결됨','Connected'],job:['收到任务','새 작업','Job'],dataset:['初始化数据集','데이터 준비','Dataset'],ready:['线程就绪','스레드 준비','Threads ready'],speed:['算力','해시레이트','Speed'],accepted:['已接受','승인','Accepted'],rejected:['被拒绝','거부','Rejected'],
'No events yet':['启动后显示矿工事件','이벤트 없음'],'CPU budget':['计划使用','예정 스레드'],'Current wallet':['当前钱包','현재 지갑'],'Custom pool':['自定义矿池','직접 입력한 풀'],'Local bridge':['本机桥接','로컬 브리지'],'Review before starting':['启动前核对','시작 전 확인'],'Confirm start':['确认启动','시작 확인'],'Download and verify':['下载并校验','다운로드 및 확인'],'Downloading…':['下载校验中…','다운로드 중…'],
consent:['我已核对收款信息，同意使用本机 CPU 和电力。','지급 설정을 확인했으며 CPU와 전력 사용에 동의합니다.','I checked the payout details and authorize use of this CPU and electricity.'],
disclosure:['约需 2.3 GB 可用内存，会增加用电和发热。主程序运行期间，切换页面仍会继续。矿池会看到你的 IP、收款地址和矿工名。','약 2.3 GB 메모리와 전력을 사용합니다. 다른 화면에서도 계속되며 풀에는 IP, 주소, 작업자가 보입니다.','Allow about 2.3 GB free RAM. Mining consumes electricity, produces heat and continues across pages. The pool sees your IP, payout address and worker.'],
bridgeInfo:['仅连接现有桥接。奖励由节点的 miner_address 决定。请核对下方地址已在节点配置中生效。','보상은 노드의 miner_address로 지급됩니다. 노드 설정과 일치하는지 확인하세요.','Use an existing bridge only. Rewards go to the node’s miner_address. Verify the displayed address matches the active node configuration.'],
bridgeConsent:['我已核对节点的 miner_address，同意本机挖矿。','노드 보상 주소와 채굴에 동의합니다.','I checked the node’s miner_address and agree to mine locally.'],
bridgePower:['约需 2.3 GB 可用内存，会持续使用 CPU 和电力。','약 2.3 GB 메모리 및 전력을 사용합니다.','Allow about 2.3 GB RAM and sustained CPU and power usage.'],
installNote:['仅从官方站点下载一次，校验压缩包和程序的 SHA-256。不会自动启动或设置开机运行。','공식 파일과 실행 파일을 검증합니다. 자동 실행되지 않습니다.','Download the official package and check both SHA-256 digests. No automatic launch or startup task.'],
installConsent:['我同意下载并保存 xmrig-zecnero。','xmrig-zecnero 다운로드 및 저장에 동의합니다.','Download and store xmrig-zecnero on this device.'],
guide:['选择下方端口可填入矿池，亦可自行输入。第三方矿池独立运营，费率和端口以运营方最新说明为准。','포트를 선택하거나 직접 입력하세요. 최신 수수료와 포트는 운영자에게 확인하세요.','Select a port to fill the form or enter one manually. Check current fees and ports with each independent operator.'],
soloHint:['SOLO 须使用独挖端口，只有自己找到区块才有出块奖励。','SOLO 포트에서 직접 블록을 찾은 경우에만 보상받습니다.','Use a SOLO port. Only your own block discoveries earn a block reward.'],
plain:['明文 TCP 连接。','암호화되지 않은 TCP.','Unencrypted TCP connection.'],
unpinned:['此 TLS 连接未固定矿池证书指纹。','TLS 인증서 지문이 고정되지 않았습니다.','TLS with no pinned server fingerprint.'],
unknown:['自填地址的结算模式及费率由矿池决定，请核实端口。','직접 입력한 풀의 지급 조건을 확인하세요.','Verify the operator’s payout mode, port and fees.'],
failed:['操作未完成。请检查组件、钱包和设置。','채굴기 및 지갑 설정을 확인하세요.','Operation failed. Check the component, wallet and settings.'],
preview:['仅演示，无真实收款。','데모 전용입니다.','Demo only. No payout.'],
'No SOLO port listed':['官网未列独挖端口','SOLO 포트 미표시'],'No pool port listed':['仅列独挖端口','공동 포트 미표시'],
'No recent credits':['暂无近期出块奖励','최근 보상 없음'],'Address':['收款地址','지급 주소'],
};
const demo=!!window.MiningPreview,apiCall=(op,extra={})=>demo?window.MiningPreview({op,...extra}):api('mining',{req:{op,...extra}});
const key='zecmail.mining.active',langKey='zecmail.ui.locale.v1';
let language=demo?'zh-CN':'en';
if(!demo)try{language=localStorage.getItem(langKey)||'en';}catch{}
const extended=['fr','ja','it','de'];
if(!['en','zh-CN','ko',...extended].includes(language))language='en';
const t=k=>window.ZecMiningLang?.[k]?.[extended.indexOf(language)]||dict[k]?.[language==='zh-CN'?0:language==='ko'?1:2]||k;
const label=(name,s)=>{const el=$(name);if(el.textContent!==String(s))el.textContent=s;};
const node=(tag,s,cl='')=>{const n=document.createElement(tag);n.textContent=s;n.className=cl;return n;};
const put=(n,value)=>label(n,value??'—');
const time=n=>[Math.floor(n/3600),Math.floor(n/60)%60,n%60].map(x=>String(x).padStart(2,'0')).join(':');
const hash=n=>n==null?'—':n>=1e6?(n/1e6).toFixed(2)+' MH/s':n>=1000?(n/1000).toFixed(2)+' kH/s':n.toFixed(1)+' H/s';
const error=e=>{const id=e?.message||e;$('notice').hidden=!e;label('notice',e?t(Object.hasOwn(dict,id)?id:'failed'):'');};
const machine=MiningProcess.mount({t,hash,demo});
let state,mode='pool',tier='eco',last={},running=false,busy=false,review,polling=false,formReady=false;
const target=()=>$('server').value.trim().toLowerCase();
const bridge=()=>mode==='solo'&&$('bridge').checked;
const selected=()=>state?.pools.find(p=>p.host===target().split(':')[0]);
function plan(){
 const kind=$('kind').value;
 return {server:target(),mode:bridge()?'bridge':mode,kind,tls:$('tls').checked,worker:$('worker').value.trim(),
   payout:$('address').value.trim(),manual:$('manual').checked,tier};
}
function threadCount(){return state?.tiers[['eco','balanced','max'].indexOf(tier)]||1;}
function update(){
 if(!state)return;
 for(const b of $$('[data-mode]'))b.setAttribute('aria-pressed',b.dataset.mode===mode);
 for(const b of $$('[data-tier]'))b.setAttribute('aria-pressed',b.dataset.tier===tier);
 const p=selected(),solo=mode==='solo',manual=$('manual').checked;
 $('bridgeRow').hidden=!solo;
 $('tls').disabled=bridge();
 $('kind').disabled=bridge()||!!p;
 if(bridge())$('kind').value='N1';
 else if(p&&p.kind!=='Kr')$('kind').value=p.kind;
 if(!manual)$('address').value=($('kind').value==='nu1'?state.ua:state.ta)||'';
 $('address').readOnly=!manual;
 label('payoutTitle',t(manual?'Custom payout':'Payout'));
 label('workTitle',$('worker').value||'—');
 const hint=bridge()?t('bridgeInfo'):p?.kind==='Kr'?t('account'):p?p.name+' · '+p.kind+' · '+(solo?t('soloHint'):p.scheme):target()?t('unknown'):solo?t('soloHint'):t('endpoint');
 label('poolInfo',hint);
 put('modeTitle',bridge()?t('Local bridge'):solo?'SOLO':p?.scheme||'—');
 put('fee',p?.fee);
 const min=p&&(solo?p.soloMin:p.min);put('minimum',min?min+' ZMR':null);
 label('count',(running?last.threads??'—':threadCount())+' / '+state.tiers[2]);
 label('usage',t({eco:'Eco',balanced:'Balanced',max:'Max'}[tier])+' · '+Math.round(100*threadCount()/state.tiers[2])+'%');
 $('action').disabled=busy||!formReady||(!running&&!!state.component);
 $('controls').disabled=running||busy;
 $('directory').disabled=running||busy;
 $('install').disabled=busy||state.component!=='missing';
 $('component').hidden=!state.component;
 $('install').hidden=state.component!=='missing';
 label('componentText',t(state.component||''));
 label('action',running?'■  '+t(demo?'Stop demo':'Stop mining'):'▶  '+t(demo?'Play demo':'Start mining'));
 label('phase',t(last.phase||'idle'));
}
function translate(){
 document.documentElement.lang=language;
 $('language').value=language;
 for(const n of $$('[data-i]'))n.textContent=t(n.dataset.i);
 $('demo').hidden=!demo;
 label('network',demo?'DEMO':'MAINNET');
 update();
}
$('language').onchange=()=>{
 language=$('language').value;if(!demo)try{localStorage.setItem(langKey,language);}catch{}
 translate();
 if(state)paint(last);
 const noCredits=$('rewards').querySelector('p');
 if(noCredits)noCredits.textContent=t('No recent credits');
};
function choose(host,port,tls){
 $('bridge').checked=false;
 $('server').value=host+':'+port;$('tls').checked=tls;
 update();error(null);
}
$('bridge').onchange=()=>{
 $('server').value=bridge()?'127.0.0.1:3333':'';$('tls').checked=!bridge();update();error(null);
};
for(const b of $$('[data-mode]'))b.onclick=()=>{
 if(b.dataset.mode===mode)return;
 const p=selected();mode=b.dataset.mode;$('bridge').checked=false;
 const solo=mode==='solo',secure=solo?p?.soloTls:p?.secure,plain=solo?p?.solo:p?.port;
 if(secure||plain) choose(p.host,secure||plain,!!secure);
 else chooseBlank();
};
function chooseBlank(){$('server').value='';$('tls').checked=true;error(null);update();}
for(const b of $$('[data-tier]'))b.onclick=()=>{tier=b.dataset.tier;update();};
$('controls').oninput=e=>{
 if(e.target===$('server')){
   const raw=target(),p=selected(),port=Number(raw.split(':')[1]);
   if(p&&port)$('tls').checked=port===p.secure||port===p.soloTls;
 }
 update();error(null);
};
$('server').onchange=()=>{
 const m=/^stratum\+(ssl|tls|tcp):\/\/([^/]+)\/?$/i.exec(target());
 if(m)choose(m[2].split(':')[0],m[2].split(':')[1]||'',m[1]!=='tcp');
};
$('home').onclick=()=>window.scrollTo({top:0,behavior:'smooth'});
for(const b of $$('[data-page]')){
 b.disabled=demo;
 b.onclick=()=>{if(!demo)go(b.dataset.page);};
}
$('lock').disabled=demo;
$('lock').onclick=async()=>{if(!demo)try{await api('lock_wallet');go('index.html');}catch(e){error(e);}};

const modal=$('dialog'),content=$('content');
function line(parent,k,v){
 const n=node('div','','line');n.append(node('small',t(k)),node('b',v||'—'));parent.append(n);
}
function show(title,agree,confirm){
 label('dialogTitle',t(title));content.replaceChildren();
 $('reviewButtons').hidden=!agree;$('consent').checked=false;$('confirm').disabled=true;
 label('agree',t(agree)||'');label('confirm',t(confirm)||'');
}
$('close').onclick=()=>modal.close();
modal.onclose=()=>{
 if(review?.id) apiCall('cancel').catch(()=>{});
 review=null; content.replaceChildren();
};
$('consent').onchange=()=>{$('confirm').disabled=!$('consent').checked;};
$('directory').onclick=()=>{
 show('Pool directory');
 content.append(node('p',t('guide')),node('address','https://zecnero.org/mine/pools'));
 const solo=mode==='solo';
 const opts=state.pools.map(p=>({p,tls:solo?p.soloTls:p.secure,tcp:solo?p.solo:p.port}))
    .sort((a,b)=>Number(!!(b.tls||b.tcp))-Number(!!(a.tls||a.tcp)));
 for(const {p,tls,tcp} of opts){
   const n=node('div','','pool'),header=node('div','','line');
   header.append(node('strong',p.name),node('small',[p.kind,solo&&p.solo?'SOLO':p.scheme,p.fee].join(' · ')));
   n.append(header);
   if(p.kind==='Kr')n.append(node('p',t('account')));
   else if(!tls&&!tcp)n.append(node('p',t(solo?'No SOLO port listed':'No pool port listed')));
   else for(const [port,ssl] of [[tls,true],[tcp,false]]){
     if(!port)continue;
     const b=node('button',p.host+':'+port+(ssl?' · TLS':' · TCP'));
     b.onclick=()=>{choose(p.host,port,ssl);modal.close();};
     n.append(b);
   }
   content.append(n);
 }
 modal.showModal();modal.scrollTop=0;
};
$('install').onclick=()=>{
 const pkg=state.package;if(!pkg)return;
 show('Get engine','installConsent','Download and verify');
 content.append(node('p',t('installNote')),node('address',pkg.url));
 line(content,'SHA-256',pkg.archive_sha256);line(content,pkg.name,pkg.sha256);
 review={install:true};modal.showModal();
};
$('action').onclick=async()=>{
 if(busy)return;
 busy=true;error(null);update();
 try{
   if(running){paint(await apiCall('stop'));return;}
   const r=await apiCall('review',{input:plan()});
   review=r;
   const p=r.plan,i=p.input,local=i.mode==='bridge';
   show('Review before starting',demo?'preview':local?'bridgeConsent':'consent',demo?'Play demo':'Confirm start');
   line(content,'Mode',local?t('Local bridge'):(p.pool||t('Custom pool'))+' · '+(p.scheme||t(i.mode==='solo'?'Solo':'Pool')));
   line(content,'Stratum',i.server+(i.tls?' · TLS':' · TCP'));
   if(!local){line(content,'Worker',i.worker);line(content,'Fee',p.fee);line(content,'Minimum payout',p.minimum?p.minimum+' ZMR':'—');}
   line(content,'CPU threads',p.threads+' / '+state.tiers[2]);
   line(content,i.manual?'Custom payout':'Current wallet',i.payout);
   if(local)content.append(node('p',t('bridgeInfo'),'warn'));
   else{
     if(!p.pool)content.append(node('p',t('unknown'),'warn'));
     if(!i.tls||!p.pin)content.append(node('p',t(i.tls?'unpinned':'plain'),'warn'));
     if(i.mode==='solo')content.append(node('p',t('soloHint')));
   }
   content.append(node('p',t(demo?'demo':local?'bridgePower':'disclosure'),'warn'));
   if(!demo&&state.native_session===true)content.append(node('p',t('macSession')));
   modal.showModal();modal.scrollTop=0;
 }catch(e){error(e);}finally{busy=false;update();}
};
$('confirm').onclick=async e=>{
 if(!e.isTrusted||!review||busy||!$('consent').checked)return;
 const pending=review;
 review=null;modal.close();busy=true;update();error(null);
 try{
   if(pending.install){
     label('componentText',t('Downloading…'));
     await apiCall('install',{confirmed:true});await init();
   }else{
     const snap=await apiCall('start',{id:pending.id,confirmed:true});
     paint(snap);
     if(!demo&&!sessionFlag(snap.running)){
       paint(await apiCall('stop'));error('storage');
     }
   }
 }catch(e){error(e);}finally{busy=false;update();}
};
function sessionFlag(active){
 try{if(active)sessionStorage.setItem(key,'1');else sessionStorage.removeItem(key);return true;}catch{return false;}
}
// XMRig prints every five seconds. Most dashboard polls have no new data.
let drawnTrend,drawnEvents,drawnRewards;
function trend(history){
 const c=$('spark'),d=Math.min(2,devicePixelRatio||1);
 const w=Math.round(c.clientWidth*d),h=Math.round(c.clientHeight*d);
 const values=history.slice(-50),key=[w,h,...values].join(',');
 if(key===drawnTrend)return;
 drawnTrend=key;
 if(c.width!==w)c.width=w;
 if(c.height!==h)c.height=h;
 const ctx=c.getContext('2d');
 ctx.clearRect(0,0,w,h);
 const max=Math.max(...values,1),min=Math.min(...values,max)*.96;
 ctx.strokeStyle=values.length?'#ffb358':'#44454b';
 ctx.lineWidth=d*1.4;ctx.beginPath();
 if(values.length<2){ctx.moveTo(0,h*.6);ctx.lineTo(w,h*.6);}
 else values.forEach((a,i)=>ctx.lineTo(w*i/(values.length-1),h*(.85-.7*(a-min)/(max-min))));
 ctx.stroke();ctx.lineTo(w,h);ctx.lineTo(0,h);ctx.closePath();
 if(values.length){
  const fill=ctx.createLinearGradient(0,0,0,h);
  fill.addColorStop(0,'#ff96284a');fill.addColorStop(1,'#ff962800');ctx.fillStyle=fill;ctx.fill();
 }
}
// Only display known reason tokens. Never render arbitrary process or pool text.
let drawnStop;
function paintLastStop(stop){
 if(demo||state.native_session!==true)return;
 const box=$('lastStop');
 if(!Number.isSafeInteger(stop?.at)||stop.at<=0||stop.at>8640000000000){
   box.hidden=true;drawnStop=undefined;return;
 }
 const key='stop_'+stop.reason;
 const reason=Object.hasOwn(dict,key)?key:'stop_interrupted';
 const signature=[language,reason,stop.at].join('/');
 if(signature===drawnStop)return;
 const at=new Date(stop.at*1000);
 label('stopReason',t(reason));
 $('stopTime').dateTime=at.toISOString();
 label('stopTime',at.toLocaleString(language,{dateStyle:'short',timeStyle:'medium'}));
 box.hidden=false;drawnStop=signature;
}
function paint(s){
 paintLastStop(s.last_stop);
 const was=running;
 const refreshControls=was!==!!s.running||s.phase!==last.phase||s.threads!==last.threads;
 last=s;running=!!s.running;
 if(!demo&&was!==running)sessionFlag(running);
 const active=running&&s.phase==='mining';
 // A timed-out telemetry stream clears the chart outside paint().
 if(active&&!document.body.hasAttribute('data-mining'))drawnTrend=undefined;
 document.body.toggleAttribute('data-running',running);document.body.toggleAttribute('data-mining',active);
 const empty=!s.phase||s.phase==='idle';
 const total=(s.accepted||0)+(s.rejected||0);
 put('rate',hash(active?s.hashrate:null));put('accepted',empty?null:s.accepted);put('rejected',empty?null:s.rejected);
 put('minuteRate',hash(active&&s.hashrate!=null?s.hashrate_60s:null));
 put('ratio',total?(s.accepted/total*100).toFixed(1)+'%':null);
 put('ping',active&&s.latency_ms!=null?s.latency_ms+' ms':null);put('jobs',empty?null:s.jobs);
 put('height',s.height?'#'+s.height.toLocaleString('en-US'):null);
 label('uptime',time(s.uptime_secs||0));
 trend(active&&s.hashrate!=null?s.history||[]:[]);
 machine.update(s,state);
 if(refreshControls)update();
 const events=(s.events||[]).slice(-12).reverse();
 const eventKey=language+JSON.stringify(events);
 if(eventKey===drawnEvents)return;
 drawnEvents=eventKey;
 $('events').replaceChildren();
 if(!events.length)$('events').append(node('p',t('No events yet')));
 for(const e of events){
   const el=node('div','',e.kind==='accepted'?'good':['rejected','error','disconnected'].includes(e.kind)?'bad':'');
   el.append(node('time',time(e.at_secs)),t(e.kind),e.value==null?'':' '+(e.kind==='speed'?hash(e.value):e.value+(e.kind==='dataset_ready'?' ms':'')));$('events').append(el);
 }
}
let change=0;
async function poll(){
 if(!state||polling||busy)return;
 const version=change;
 polling=true;
 try{
   const r=await apiCall('status');if(busy||version!==change)return;
   paint(r.snapshot);put('tip',r.tip?'#'+r.tip.toLocaleString('en-US'):null);put('peers',r.peers);
   const rewardsKey=language+JSON.stringify(r.rewards);
   if(rewardsKey===drawnRewards)return;
   drawnRewards=rewardsKey;
   $('rewards').replaceChildren();
   if(!r.rewards.length)$('rewards').append(node('p',t('No recent credits')));
   for(const [height,amount] of r.rewards){
     const s=String(amount).padStart(9,'0');
     line($('rewards'),'#'+height,(s.slice(0,-8)+'.'+s.slice(-8)).replace(/\.?0+$/,'')+' ZMR');
   }
 }catch(e){if(version===change){drawnTrend=undefined;machine.offline();if(!demo&&e.message==='locked')go('index.html');else error(e);}}
 finally{polling=false;}
}
async function init(){
 const data=await apiCall('init');
 state=data;formReady=true;
 if(data.live&&data.snapshot.running){
   const i=data.live.input;
   mode=i.mode==='pool'?'pool':'solo';tier=i.tier;
   $('server').value=i.server;$('tls').checked=i.tls;$('worker').value=i.worker;
   $('manual').checked=i.manual;$('address').value=i.payout;$('kind').value=i.kind;
   $('bridge').checked=i.mode==='bridge';
 }
 paint(data.snapshot);
 update();
 await poll();
}
translate();
for(const el of [$('action'),$('confirm')])el.addEventListener('click',()=>change++,true);
if(demo) for(const button of $$('[data-fire]'))button.onclick=async()=>{
 if(!running||busy)return;
 change++;
 const frame=await apiCall('example',{kind:button.dataset.fire});
 paint(frame);
};
init().then(()=>{
 let timer;
 function schedule(){
   clearInterval(timer);
   // Keep native session liveness checks even when the window is minimized.
   // A hidden dashboard needs no history, reward list or canvas updates.
   if(document.hidden&&!demo){
     // macOS owns the worker independently. Resume status polling on visibility.
     if(state.native_session===true)return;
     timer=setInterval(async()=>{
       if(running&&!busy&&!polling){
         try{if(!await apiCall('heartbeat'))await poll();}catch{ /* native watchdog still applies */ }
       }
     },10000);
   }else timer=setInterval(poll,demo?500:900);
 }
 function visibility(){schedule();if(!document.hidden)poll();}
 schedule();
 document.addEventListener('visibilitychange',visibility);
 window.addEventListener('pagehide',()=>{clearInterval(timer);document.removeEventListener('visibilitychange',visibility);machine.destroy();});
})
 .catch(e=>{error(e);if(!demo&&e.message==='locked')go('index.html');});
})();
