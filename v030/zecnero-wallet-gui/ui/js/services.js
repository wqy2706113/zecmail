/* Isolated service lab. The only IPC operation is community.service.
 * Local test personas never use the wallet or the social signing key. */
(function () {
  'use strict';
  let api, snapshot, inFeed = false, expanded = true, epoch = 0;
  function clear() {
    epoch++;
    snapshot = undefined;
    document.querySelector('dialog.sv-modal[open]')?.close();
    render(false);
  }
  window.addEventListener('zecmail-session-unavailable',clear);
  window.addEventListener('pagehide',clear);
  const pref = 'zecmail.ui.hide-promotions.v1';
  let hidden = false;
  try { hidden = localStorage.getItem(pref) === '1'; } catch (_) {}
  const tr = (en,zh,ko) => ({'zh-CN':zh,'ko-KR':ko}[ZecI18n.locale()] || en);
  const title = () => tr('Service simulator','服务模拟器','서비스 시뮬레이터');
  const pinTitle = () => tr('Simulate a paid pin','模拟付费置顶','유료 고정 모의실험');
  const groupName = () => tr('Create private group','创建私密讨论组','비공개 그룹 만들기');
  const areaName = a => a === 'group' ? groupName() : a === 'all' ?
    tr('Global pin','全社区置顶','전체 고정') : api.forum.name(a);
  const level = n => 'L' + n + (n === 7 ? ' · Human Body' : n === 10 ? ' · Solar System' : '');
  const money = n => (n / 1e8).toFixed(8).replace(/\.?0+$/,'') + ' ZMR';
  // Local estimate only. Never send this level to the lab or wallet IPC.
  function estimate(area) {
    const n = api.localLevel?.();
    const base = area === 'group' ? 100000000 : area === 'all' ? 200000000 : 20000000;
    const percent = n === 7 ? 90 : n === 10 ? 80 : 100;
    const label = Number.isInteger(n) && n >= 1 && n <= 14 ? 'L'+n :
      tr('No synced Z Identity','暂无已同步的 Z 身份','동기화된 Z 신원 없음');
    return e('section','sv-clock sv-estimate',
      row(e('strong','',tr('My local estimate','我的本机试算','내 로컬 예상액')+' · '+label),
          e('code','',money(base)+' → '+money(base*percent/100))),
      muted(tr('Level unverified. Actual charge 0 ZMR. Test orders below use a separate persona.',
        '等级未核验，实际扣款 0 ZMR。下方模拟订单使用独立测试身份。',
        '레벨 미인증 · 실제 청구 0 ZMR. 모의 주문은 별도 테스트 신원을 사용합니다.')));
  }
  const short = id => id.slice(0,8) + '…' + id.slice(-4);
  const timer = seconds => [Math.floor(seconds/3600), Math.floor(seconds/60)%60, seconds%60]
    .map(n=>String(n).padStart(2,'0')).join(':');
  const active = r => r.status === 'active';
  const pending = r => ['pending','queued'].includes(r.status);
  const e = (...args) => api.el(...args);
  const b = (...args) => api.button(...args);
  const row = (...items) => e('div','sv-row',...items);
  const muted = (...items) => e('small','sv-note',...items);
  function field(label,value,important = false) {
    return e('div', important ? 'sv-pair sv-total':'sv-pair',e('span','',label),e('strong','',String(value)));
  }
  function reason(code) {
    return ({
      duplicate:tr('Already pinned or pending here.','本区域已置顶或等待确认。','이미 고정되었거나 확인 대기 중입니다.'),
      closing:tr('Bidding closed · under five minutes','剩余不足 5 分钟，竞价已截止','마감까지 5분 미만 · 입찰 종료'),
      protected:tr('Protected after a bid','竞价成功，受保护','낙찰 후 보호됨'),
      own:tr('Your own seat','自己的席位','내 자리'),
      full:tr('All five seats are occupied.','5 个席位已满。','5자리 모두 사용 중입니다.'),
      stale:tr('Offer expired or changed. Review again.','报价已过期或状态已改变，请重新核对。','조건 변경 또는 만료로 다시 확인하세요.'),
      invalid_order:tr('Service verification failed.','服务验证失败。','서비스 검증에 실패했습니다.'),
      lab_limit:tr('Session limit reached. Reset the simulation.','已达本次实验上限，请重置模拟。','세션 한도에 도달했습니다. 초기화하세요.')
    })[code] || code;
  }
  const status = r => ({
    queued:tr('Signed locally · 0/2','模拟签名完成 · 0/2','모의 서명 완료 · 0/2'),
    pending:tr('Waiting · 1/2','等待确认 · 1/2','확인 대기 · 1/2'),
    active:tr('Confirmed · 2/2','已确认 · 2/2','확인 완료 · 2/2'),
    completed:tr('One-time fee confirmed · 2/2','一次性费用已确认 · 2/2','일회성 수수료 확인 · 2/2'),
    expired:tr('Expired','已到期','만료'),
    replaced:tr('Replaced · compensated','已替换并补偿','교체 및 보상 완료'),
    rejected:tr('Rejected · no charge','验证失败 · 未扣费','거절 · 청구 없음')
  })[r.status];
  function preference() {
    return api.check(tr('Hide paid promotions in the feed','隐藏信息流中的付费推广','피드에서 유료 홍보 숨기기'),hidden);
  }
  function hidePromotions(value) {
    hidden = value;
    try { localStorage.setItem(pref,value ? '1':'0'); } catch (_) {}
    render(inFeed);
    window.dispatchEvent(new Event('zecmail-promotions-visibility'));
  }
  function serviceName(order) {
    return (order.compensation ? tr('Seat bid · ','席位竞价 · ','자리 입찰 · ') : '') + areaName(order.area);
  }
  function card(r, action) {
    const o = r.order, post = api.post(o.post);
    const label = post ? ZMarkdown.plain(post.text).slice(0,108) || short(o.post)
      : tr('Test post ','模拟帖子 ','모의 게시물 ') + short(o.post);
    const heading = row(e('strong','sv-ink',serviceName(o)),muted(status(r)),
      e('code','sv-count',timer(r.end-snapshot.time)));
    const content = e('div','sv-seat board-'+o.area,heading,
      post && !action ? b(label,()=>api.detail(post.id),'link sv-post') : e('div','sv-post',label),
      row(muted(tr('Sponsor ','推广身份 ','후원자 ') + short(o.actor) + ' · ' + level(o.level)),
        e('code','',money(o.service)),muted(o.compensation ? reason('protected') :
          r.end-snapshot.time < snapshot.cutoff ? reason('closing') : tr('Standard','普通席位','일반 자리'))));
    if (action) content.append(action);
    return content;
  }
  function render(visible) {
    inFeed = visible;
    const panel = document.getElementById('service-pins');
    if (!panel) return;
    panel.replaceChildren();
    panel.hidden = true;
    if (!inFeed || hidden || !snapshot) return;
    // Only render locally selected, still-visible posts. Never bypass a
    // community block/filter with cached text or insert synthetic content.
    const visiblePins = new Map();
    for (const area of new Set(['all',api.scope()])) {
      for (const r of snapshot.records) {
        const o = r.order;
        if (active(r) && o.area === area && api.post(o.post) && !visiblePins.has(o.post)) visiblePins.set(o.post,r);
      }
    }
    if (!visiblePins.size) return;
    const section = e('details','sv-preview',
      e('summary','',tr('Simulation only · paid promotion preview','仅模拟 · 付费推广预览','모의 전용 · 유료 홍보 미리보기')+' ('+visiblePins.size+')'),
      muted(tr('Private to this session. Time advances with simulated blocks.','仅在本次会话可见，倒计时随模拟区块推进。','이 세션에서만 표시되며 모의 블록에 맞춰 시간이 흐릅니다.')),
      ...[...visiblePins.values()].map(r=>card(r)));
    section.open = expanded;
    section.addEventListener('toggle',()=>{ if(section.isConnected) expanded = section.open; });
    panel.append(section);
    panel.hidden = false;
  }
  function select(options,selected,onchange) {
    const node = e('select');
    for (const [value,label] of options) {
      const option = e('option','',label);
      option.value = String(value);
      node.append(option);
    }
    node.value = String(selected);
    node.addEventListener('change',()=>onchange(node.value));
    return node;
  }
  function cost(order) {
    const comp = order.compensation;
    const box = e('div','sv-cost',
      field(tr('Service','服务','서비스'),serviceName(order)),
      field(tr('Base price','基础价格','기본 가격'),money(order.base)),
      field(tr('Test identity','模拟身份','모의 신원'),level(order.level) + ' · '+short(order.actor)),
      field(tr('Discount','折扣','할인'),order.discount+'%'),
      field(tr('Service fee','实际服务费','실제 서비스 요금'),money(order.service)),
      field(tr('Compensation','原用户补偿','보상'),money(comp?.amount||0)),
      field(tr('Mock network fee','模拟网络手续费','모의 네트워크 수수료'),money(order.fee)),
      field(tr('Total','模拟支付合计','모의 결제 합계'),money(order.total),true),
      field(tr('Validity','有效期','유효 기간'),order.duration ?
        tr('6 h after 2 confirmations','2 次确认后生效 6 小时','2회 확인 후 6시간') :
        tr('One time · no renewal','一次性 · 不续费','일회성 · 갱신 없음')),
      field(tr('Test treasury key','模拟金库公钥','모의 금고 공개키'),order.treasury));
    if (order.post) box.append(field(tr('Post','帖子','게시물'),order.post));
    if (comp) box.append(field(tr('Replaces','替换记录','교체 대상'),comp.replaces),
      field(tr('Compensation recipient','补偿接收方','보상 수령인'),comp.beneficiary));
    return box;
  }
  function ledger() {
    const pane = e('details','sv-ledger',
      e('summary','','ZecMail Community Treasury · '+tr('Test ledger','模拟账本','모의 원장')),
      muted(tr('No live address. Service fees only. Network fees and compensation stay separate.',
        '未配置真实收款地址。仅计入服务费，网络费和用户补偿单独核算。',
        '실제 수령 주소가 없습니다. 서비스 수익과 네트워크 수수료 및 보상은 별도로 계산합니다.')),
      field(tr('Test public key','测试公钥','모의 공개키'),snapshot.treasury),
      field(tr('Service income','服务收入','서비스 수익'),money(snapshot.income)),
      field(tr('Treasury spending','金库支出','금고 지출'),money(snapshot.outflow)),
      field(tr('User compensation','用户间补偿','사용자 간 보상'),money(snapshot.compensation)),
      muted(tr('Proposed uses include open source maintenance, nodes, IPFS, audits, community events and developer or security bounties.',
        '拟用于开源维护、节点、IPFS、安全审计、社区活动、开发者奖励和漏洞奖励。',
        '계획된 용도는 오픈 소스 유지, 노드, IPFS, 감사, 커뮤니티 행사, 개발 및 취약점 보상입니다.')));
    for (const r of [...snapshot.records].reverse()) {
      const paid = ['completed','active','expired','replaced'].includes(r.status);
      const receipt = e('details','sv-receipt',e('summary','',
        serviceName(r.order)+' · '+status(r)+' · '+money(paid ? r.order.service : 0)),
        field(tr('Order ID','交易编号','주문 ID'),r.id),cost(r.order));
      if (r.reason) receipt.append(muted(reason(r.reason)));
      if (r.start) receipt.append(field(tr('Simulated chain seconds','模拟链时间（秒）','모의 체인 시간(초)'),r.start + (r.order.duration ? ' → '+r.end : '')));
      if (r.replaced_by) receipt.append(field(tr('Compensation order','补偿订单','보상 주문'),r.replaced_by));
      pane.append(receipt);
    }
    return pane;
  }
  async function open(post, group = false) {
    if (document.querySelector('dialog.sv-modal[open]')) return;
    const opened = epoch;
    let actor = 0, area = group ? 'group' : post?.board || api.scope(), busy = false;
    const body = e('section','sv-body');
    const warning = e('div','sv-banner',e('strong','',tr('Isolated preview · no real ZMR','隔离预览 · 不使用真实 ZMR','격리 미리보기 · 실제 ZMR 사용 안 함')),
      muted(tr('Local fixtures only. Nothing is broadcast. Locking Community clears this test chain.',
        '仅使用模拟身份，不广播交易。锁定社区后清空本次模拟链。',
        '테스트 신원만 사용하며 전송하지 않습니다. 커뮤니티 잠금 시 모의 체인이 삭제됩니다.')));
    const modal = api.dialog(title(),warning,body);
    modal.classList.add('sv-modal');
    const error = modal.querySelector('.modal-error');
    const feedback = e('div','sv-live');
    feedback.setAttribute('role','status');
    modal.insertBefore(feedback,body);
    let currentQuote = '';
    function discard() {
      if (!currentQuote || opened !== epoch) return;
      const id = currentQuote;
      currentQuote = '';
      // A close may race another window's preview. Rust only cancels this ID.
      api.ipc('service',{action:{cmd:'cancel',id}}).catch(()=>{});
    }
    modal.addEventListener('close',discard,{once:true});
    async function send(cmd, data = {}) {
      if (busy || !modal.open || opened !== epoch) return;
      busy = true;
      if (cmd === 'confirm') currentQuote = '';
      error.textContent = '';
      body.inert = true;
      feedback.textContent = cmd === 'confirm' ?
        tr('Building and signing the test order…','正在构建并签署模拟订单…','모의 주문 작성 및 서명 중…') :
        tr('Checking test chain…','正在核对模拟链…','모의 체인 확인 중…');
      try {
        const result = await api.ipc('service',{action:{cmd,...data}});
        if (opened !== epoch) return;
        if (result.network !== 'ZecMail/isolated-services/v1') throw Error('invalid_order');
        currentQuote = result.quote?.nonce || '';
        if (!modal.open) { discard(); return; }
        snapshot = result;
        render(inFeed);
        if (modal.open) {
          if (result.quote) review(result.quote);
          else draw();
        }
      } catch (err) {
        if (modal.open) {
          error.textContent = reason(err.message || String(err));
          if (cmd !== 'status' && snapshot) draw();
          error.scrollIntoView({block:'nearest'});
        }
      } finally {
        feedback.textContent = '';
        body.inert = false;
        busy = false;
      }
    }
    const quote = (replace = '') => send('quote',{actor,area,post:area==='group' ? '' : post?.id || '',replace});
    function review(o) {
      const agree = b(tr('Sign test order','确认模拟签名','모의 주문 서명'),()=>send('confirm',{id:o.nonce,approved:true}),'primary');
      body.replaceChildren(e('h3','',tr('Review · awaiting confirmation','支付核对 · 等待确认','결제 검토 · 승인 대기')),cost(o),
        muted(tr('Valid for 15 simulated minutes. Orders settle by block and then signed ID. Losing bids, expired offers or failed checks cost nothing. No refund is needed.',
          '报价在模拟链上 15 分钟内有效。按区块高度、签名订单编号确定先后。竞价落选、超时或验证失败不扣费，无需退款。',
          '모의 시간 15분간 유효하며 블록과 서명된 주문 ID 순서로 처리합니다. 낙찰 실패, 만료, 검증 실패 시 청구나 환불이 없습니다.')),
        row(b(tr('Cancel','取消','취소'),()=>{discard();draw();}),agree));
      modal.scrollTop = 0;
    }
    function seats() {
      const seats = snapshot.records.filter(r=>active(r)&&r.order.area===area);
      const full = seats.length >= snapshot.seats;
      const list = e('section','sv-list',row(e('h3','',areaName(area)),e('code','sv-count',seats.length+' / '+snapshot.seats)));
      const identity = snapshot.actors[actor].id;
      const duplicate = !!post && snapshot.records.some(r=>r.order.post===post.id && r.order.area===area && (active(r)||pending(r)));
      if (duplicate) list.append(muted(reason('duplicate')));
      if (full) list.append(muted(reason('full')+' '+tr('Bids repay the original fee. Each seat can be replaced once.',
        '竞价全额补偿原服务费，每席仅能替换一次。','입찰 시 원래 서비스 요금을 전액 보상합니다. 자리 교체는 한 번만 가능합니다.')));
      if (!full && !duplicate) list.append(b(pinTitle(),()=>quote(),'primary'));
      if (!seats.length && !snapshot.records.some(pending)) {
        list.append(b(tr('Load 5 test pins to try bidding','载入 5 条模拟置顶，体验竞价','입찰 연습용 고정 5개 로드'),
          ()=>send('fill',{area,approved:true}),'outline'));
      }
      for (const r of seats) {
        let action;
        if (!duplicate && full && !r.order.compensation && r.end-snapshot.time>=snapshot.cutoff) {
          const submitted = snapshot.records.some(p=>pending(p)&&p.order.actor===identity&&p.order.compensation?.replaces===r.id);
          if (r.order.actor===identity) action = muted(reason('own'));
          else if (submitted) action = muted(reason('duplicate'));
          else action = b(tr('Review bid','预览竞价','입찰 검토')+' · +'+money(r.order.service),()=>quote(r.id),'outline sv-bid');
        }
        list.append(card(r,action));
      }
      return list;
    }
    function draw() {
      const sec = n => send('mine',{seconds:n});
      const choices = ['all',...(post ? [post.board] : CommunityModel.boards),'group'];
      const areaPicker = select(choices.map(a=>[a,areaName(a)]),area,v=>{area=v;draw();});
      const actors = select(snapshot.actors.map((a,i)=>[i,level(a.level)+' · '+short(a.id)]),actor,v=>{actor=Number(v);draw();});
      const undo = b(tr('Reorg −1 block','回滚 1 块','블록 1개 되돌리기'),()=>send('reorg'));
      undo.disabled = !snapshot.height;
      const clock = e('section','sv-clock',
        row(e('strong','',tr('Test block','模拟区块','모의 블록')+' #'+snapshot.height),e('code','sv-count',timer(snapshot.time))),
        muted(tr('Advance two blocks to confirm. Each step updates remaining time. A rollback drops unmined orders.',
          '推进两个区块完成确认。倒计时随区块更新。回滚会丢弃尚未入块的订单。',
          '블록 2개를 진행해 확인합니다. 남은 시간은 블록을 따르며 롤백 시 미포함 주문은 사라집니다.')),
        row(b(tr('+1 block · 1 min','+1 块 · 1 分钟','+1 블록 · 1분'),()=>sec(60),'outline'),
          b('+1 h',()=>sec(3600)),b('+6 h',()=>sec(21600)),undo));
      const waiting = snapshot.records.filter(pending);
      for (const r of waiting) clock.append(row(e('code','',short(r.id)),muted(serviceName(r.order)+' · '+status(r))));
      const failed = snapshot.records.filter(r=>r.status==='rejected').at(-1);
      if (failed) clock.append(muted(short(failed.id)+' · '+status(failed)+' · '+reason(failed.reason)));
      body.replaceChildren(estimate(area),clock,
        muted(tr('Global · 2 ZMR / board · 0.2 ZMR for 6 h / private group · 1 ZMR once. L7 saves 10%, L10 saves 20% on service fees only.',
          '全社区 2 ZMR，单板块 0.2 ZMR，均为 6 小时。建组一次性 1 ZMR。仅服务费享 L7 九折、L10 八折。',
          '6시간 전체 고정 2 ZMR, 게시판 0.2 ZMR, 그룹 생성 1회 1 ZMR. 서비스 요금만 L7 10%, L10 20% 할인됩니다.')),
        e('div','sv-selects',e('label','',tr('Service','服务','서비스'),areaPicker),e('label','',tr('Test persona','模拟身份','모의 신원'),actors)));
      if (area==='group') body.append(b(tr('Review creation fee','核对建组费用','생성 요금 검토'),()=>quote(),'primary'),
        muted(tr('This exercise does not create a group.','本次模拟不会实际建组。','이 모의 주문은 그룹을 만들지 않습니다.')));
      else {
        body.append(muted(post ? tr('Selected post ','所选帖子 ','선택한 게시물 ')+short(post.id) :
          tr('Each preview uses a new synthetic post.','每次预览用一条新模拟帖子。','미리보기마다 새 모의 게시물을 사용합니다.')),seats());
      }
      body.append(ledger(),b(tr('Reset simulation','重置模拟','모의 기록 초기화'),()=>send('reset'),'link'));
    }
    await send('status');
    if (group && modal.open && !error.textContent) await quote();
  }
  window.ZServices = Object.freeze({title,pinTitle,clear,connect:config=>{api=config;},open,openGroup:()=>open(null,true),
    render,preference,hidePromotions,isHidden:()=>hidden});
})();
