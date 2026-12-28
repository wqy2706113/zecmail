/* Display-only view. The native app supplies a sanitized snapshot of the active
   session. No pool jobs, credentials, register values or raw memory enter here. */
window.MiningProcess=(()=>{
 'use strict';
 const labels={
  demoLive:['离线演示 · 样例数据，点击触发事件','오프라인 예시 · 이벤트 선택','Offline demo · Sample data · Trigger an event'],
  newJob:['新任务','새 작업','New job'],boost:['切换算力','속도 전환','Change speed'],cut:['模拟断线','연결 끊기','Disconnect'],recover:['恢复连接','재연결','Reconnect'],
  dataset_ready:['数据集就绪','데이터 준비 완료','Dataset ready'],
  step0:['任务与 Nonce','작업 입력','Job & nonce'],step1:['工作区填充','메모리 초기화','Scratchpad'],step2:['虚拟机执行','가상 머신','RandomX VM'],step3:['摘要与承诺','해시 및 커밋','Commitment'],step4:['目标与回执','풀 응답','Pool response'],
  explain0:['矿工接收区块模板并不断更换 Nonce。每次尝试从输入数据的 BLAKE2b 摘要开始。','채굴기가 작업에 새 nonce를 넣고 BLAKE2b로 입력을 처리합니다.','The miner changes the nonce in the job input and starts each attempt with BLAKE2b.'],
  explain1:['种子对应的数据集会重复使用。每次哈希尝试由 AES 填充线程自己的 2 MiB 工作区。','시드별 데이터셋을 재사용하며 AES로 각 스레드의 2 MiB 작업 영역을 채웁니다.','The seed selects a reusable dataset. AES fills a private 2 MiB scratchpad for each hashing thread.'],
  explain2:['虚拟机依次执行 8 段程序。每段有 384 条指令，循环 2,048 次，期间读数据集、更新工作区。','VM은 384개 명령을 2,048회 반복하는 프로그램 8개를 실행하며 데이터셋을 읽습니다.','The VM runs 8 programs. Each has 384 instructions and 2,048 iterations, reading the dataset and updating the scratchpad.'],
  explain3:['虚拟机混合工作区与寄存器状态生成哈希，再将任务输入和该哈希一起计算成 v2 承诺值。','VM의 최종 해시와 작업 입력으로 v2 커밋을 계산합니다.','The VM mixes scratchpad and register state into the final hash. That hash and the job input form the v2 commitment.'],
  explain4:['承诺值达到份额目标时，矿工提交结果。绿环表示矿池接受，红环表示拒绝。份额和出块奖励单独统计。','목표를 만족하면 결과를 전송합니다. 녹색은 승인, 빨간색은 거부이며 블록 보상은 별개입니다.','When the commitment meets the share target, the miner submits it. Green means accepted, red means rejected. Block rewards are tracked separately.'],
  algorithm:['算法示意','알고리즘 예시','Algorithm illustration'],feed:['矿工读数','채굴기 수치','Miner data'],sample:['演示数据','예시 데이터','Demo data'],
  cpuUnknown:['CPU 型号不可用','CPU 모델 미확인','CPU model unavailable'],
  logical:['可用逻辑线程','가용 스레드','logical threads available'],workers:['已启用','활성','active'],configured:['待启动','대기 중','Standby'],
  totalMem:['线程工作区合计','작업 메모리','Worker memory'],pages:['大页','대형 페이지','Huge pages'],delay:['回执延迟','응답 시간','Response time'],
  focus:['展开视图','확대','Expand'],collapse:['收起视图','축소','Collapse'],pauseFx:['暂停动画','일시 정지','Pause FX'],playFx:['播放动画','재생','Play FX'],
  follow:['跟随事件','이벤트 추적','Following events'],resume:['恢复跟随','추적 재개','Follow events'],
  difficulty:['份额难度','난이도','Share difficulty'],recent:['最近 10 秒','최근 10초','10 s average'],
  inputs:['矿工任务','작업','Jobs'],sampleAge:['采样距今','측정 후','Sample age'],waiting:['等待算力采样','측정 대기','Awaiting sample'],lost:['数据中断 · 动画已停止','데이터 없음 · 정지','Telemetry lost · animation stopped'],
  rateOld:['算力读数已过期','속도 만료','Hashrate stale'],paused:['动画已暂停','애니메이션 일시 정지','Animation paused'],
  deviceSample:['示例设备','예시 장치','Sample CPU'],deviceLocal:['生成时的本机 CPU','생성 시 CPU','Build-time host CPU'],
  diffShort:['难度','난이도','Diff'],rounds:['段程序','프로그램','programs'],calc:['运算中','계산 중','Computing']
 };
 function mount({t,hash,demo}){
  const $=id=>document.getElementById(id);
  const buttons=Array.from(document.querySelectorAll('[data-step]'));
  const events={job:0,dataset:1,dataset_ready:1,ready:2,speed:2,accepted:4,rejected:4};
  let model,last,seq=0,focus=null,alert=null,timeout,deadline,offline=false,expired=false;
  const reduce=matchMedia('(prefers-reduced-motion: reduce)');
  let paused=reduce.matches,full=false;
  const fx=MiningVisual.attach($('machine'));
  const text=(id,value)=>{const node=$(id);if(node.textContent!==value)node.textContent=value;};
  const count=n=>Number.isSafeInteger(n)?n.toLocaleString('en-US'):'—';
  const ms=n=>Number.isFinite(n)?count(n)+' ms':'—';
  const badge=(id,label,on)=>{text(id,label);$(id).setAttribute('aria-pressed',String(on));};
  function refresh(){
   if(!last||!model)return;
   const s=last,capacity=model.tiers[2],threads=s.threads,ready=s.running&&s.phase==='mining'&&!offline;
   const rate=ready&&!expired?s.hashrate:null;
   const signal=offline?'lost':expired?'rateOld':s.phase==='disconnected'?'disconnected':
    alert?.kind||(ready?(rate==null?'waiting':'mining'):s.phase||'idle');
   const stage=focus??(alert?events[alert.kind]:undefined)??(s.phase==='initializing'?1:ready?2:0);
   const label=demo?t(model.device_local?'deviceLocal':'deviceSample')+' · ':'';
   text('cpuName',label+(model.cpu_model||t('cpuUnknown')));
   const enabled=ready&&threads!=null? t('workers')+' '+count(threads):s.running?t(offline?'lost':s.phase):t('configured');
   text('cpuMeta',capacity+' '+t('logical')+'  ·  '+enabled+(s.huge_pages&&ready?'  ·  '+t('pages')+' '+s.huge_pages:''));
   const lanes=$('lanes'),n=Math.min(capacity,32);
   if(lanes.children.length!==n)lanes.replaceChildren(...Array.from({length:n},()=>document.createElement('i')));
   for(let i=0;i<n;i++)lanes.children[i].classList.toggle('on',ready&&threads!=null&&i<Math.round(threads*n/capacity));
   const ai=alert&&signal===alert.kind?alert:null;
   const detail=!ai?'':ai.kind==='job'&&ai.value!=null?'  #'+count(ai.value):
     ['rejected','accepted'].includes(ai.kind)?'  ×'+ai.delta:
     ai.kind==='speed'&&ai.value!=null?'  '+hash(ai.value):ai.kind==='dataset_ready'?'  '+ms(ai.value):'';
   $('announce').dataset.state=signal;
   text('pulseText',t(signal)+detail);
   text('measured',t(paused?'paused':'algorithm')+'  /  '+t(demo?'sample':'feed'));
   const diff=s.difficulty||'—';
   const mem=s.memory_kib!=null?Number((s.memory_kib/1024).toFixed(2))+' MiB':'—';
   text('v0',s.height?'#'+count(s.height):'BLAKE2b');
   text('v1',ready&&s.memory_kib!=null?mem:'AES · 2 MiB');
   text('v2',hash(rate));
   text('v3','BLAKE2b-256');
   text('v4',s.running?t('diffShort')+' '+diff:'TARGET');
   for(const b of buttons)b.setAttribute('aria-pressed',String(+b.dataset.step===stage));
   text('stageInfo',t('explain'+stage));
   const facts=[
     t('inputs')+' '+count(s.jobs)+'  ·  '+t('difficulty')+' '+diff,
     t('dataset_ready')+' '+ms(s.dataset_ready_ms)+'  ·  '+t('totalMem')+' '+mem,
     t('recent')+' '+hash(rate)+'  ·  '+t('sampleAge')+' '+(s.rate_age_secs!=null&&!offline?s.rate_age_secs+' s':'—'),
     'RandomX v2   •   BLAKE2b-256 ( blob ∥ hash )',
     t('accepted')+' '+count(s.accepted)+'  ·  '+t('rejected')+' '+count(s.rejected)+'  ·  '+t('delay')+' '+ms(s.latency_ms)
   ];
   text('stageData',facts[stage]);
   badge('pauseFx',t(paused?'playFx':'pauseFx'),paused);badge('theater',t(full?'collapse':'focus'),full);
   badge('follow',t(focus===null?'follow':'resume'),focus===null);
   if(demo)for(const b of document.querySelectorAll('[data-fire]')){
     if(b.dataset.fire==='disconnected')b.textContent=t(s.phase==='disconnected'?'recover':'cut');
     b.disabled=!s.running||(s.phase!=='mining'&&b.dataset.fire!=='disconnected');
   }
   fx.update({phase:offline?'lost':expired?'stale':s.phase||'idle',rate,threads,capacity,paused,focus,stage,android:model.android===true});
  }
  function reset(){
    clearTimeout(timeout);alert=null;fx.reset();
  }
  function update(s,state){
    const boundary=!last||s.running!==last.running||offline||s.uptime_secs<last.uptime_secs||
       (Number.isFinite(s.event_seq)&&s.event_seq<seq);
    const ok=s.running&&s.phase!=='disconnected'&&s.phase!=='error';
    model=state;
    const fresh=boundary||document.hidden||!ok?[]:(s.events||[]).filter(e=>e.seq>seq&&Object.hasOwn(events,e.kind));
    const delta={accepted:(s.accepted||0)-(last?.accepted||0),rejected:(s.rejected||0)-(last?.rejected||0)};
    seq=s.event_seq??0;
    // Invalidate once at the boundary. Repainting an inactive GPU canvas on
    // every status poll wastes CPU and can make its dither pattern shimmer.
    if(boundary||(!ok&&s.phase!==last.phase)||(document.hidden&&alert))reset();
    last=s;offline=false;expired=s.phase==='mining'&&s.rate_age_secs>45&&s.hashrate==null;
    clearTimeout(deadline);if(s.running)deadline=setTimeout(disconnect,5500);
    let choice;
    const priority={speed:1,ready:2,job:3,dataset:4,dataset_ready:4,accepted:5,rejected:5};
    const kinds=new Set();
    for(const event of fresh){
      if(Object.hasOwn(delta,event.kind)&&delta[event.kind]<=0)continue;
      kinds.add(event.kind);
      if(!choice||priority[event.kind]>=priority[choice.kind])choice=event;
    }
    if(choice&&(!alert||priority[choice.kind]>=priority[alert.kind]||choice.kind!=='speed')){
      alert={...choice,delta:delta[choice.kind]||1};
      clearTimeout(timeout);timeout=setTimeout(()=>{alert=null;refresh();},priority[choice.kind]>=3?2700:1250);
    }
    refresh();
    for(const kind of kinds)fx.event(kind,delta[kind]||1);
  }
  function disconnect(){
    if(!last?.running)return;
    offline=true;reset();refresh();
    text('rate','—');text('minuteRate','—');text('ping','—');
    $('spark').getContext('2d').clearRect(0,0,$('spark').width,$('spark').height);
    document.body.removeAttribute('data-mining');
  }
  function inspect(i){focus=focus===i?null:i;refresh();}
  buttons.forEach((b,i)=>b.onclick=()=>inspect(i));
  $('machine').onclick=e=>{
   const rect=$('machine').getBoundingClientRect();
   inspect(Math.min(4,Math.max(0,Math.floor((e.clientX-rect.left)/rect.width*5))));
  };
  $('follow').onclick=()=>{focus=null;refresh();};
  function toggle(){
    full=!full;document.body.toggleAttribute('data-theater',full);
    window.scrollTo(0,0);refresh();
  }
  $('theater').onclick=toggle;
  document.addEventListener('keydown',e=>{
    if(e.key==='Escape'&&full&&!$('dialog').open)toggle();
  });
  $('pauseFx').onclick=()=>{paused=!paused;refresh();};
  reduce.onchange=()=>{paused=reduce.matches;refresh();};
  return {update,offline:disconnect,destroy(){clearTimeout(timeout);clearTimeout(deadline);reduce.onchange=null;fx.destroy();}};
 }
 return Object.freeze({labels,mount});
})();
