/* Native PIN1 market. Only explicitly approved wallet previews can broadcast.
 * There is no network access or payment callback in the service simulator. */
(function () {
  'use strict';
  let api, market, review, feed=false, collapsed=false, tipTime, observedAt, ticker;
  const tr = (en,zh,ko) => ({'zh-CN':zh,ko}[ZecI18n.locale()] || en);
  const title = () => tr('Mainnet pins','主网置顶','메인넷 고정');
  const risk = () => tr(
    'Real ZMR. Your community identity, amounts and receiving addresses become public permanently. Only clients using this protocol and treasury show these pins. Readers can hide promotions.',
    '主网会花费真实 ZMR。社区身份、金额和收款地址将永久公开。仅采用同一协议和金库的客户端展示置顶，读者可以隐藏推广。',
    '실제 ZMR을 사용합니다. 커뮤니티 신원, 금액, 수신 주소가 영구 공개됩니다. 같은 프로토콜과 금고를 사용하는 앱만 고정 글을 표시하며 독자는 홍보를 숨길 수 있습니다.');
  const lockNote = () => tr(
    'A reservation costs only the network fee. It is nonrefundable even if the bid loses. The wallet protects a funding note. After 21 confirmations, review a separate payment before the deadline. Payment is never automatic.',
    '锁单只收网络手续费，即使落选也不退。钱包会保护一张付款票据。锁单达到 21 次确认后，须在期限内另行核对并付款，系统不会自动付款。',
    '예약 시 네트워크 수수료만 지불하며 낙찰에 실패해도 환불되지 않습니다. 지갑은 결제용 노트 하나를 보호합니다. 21회 확인 후 기한 내에 별도로 결제해야 하며 자동 결제되지 않습니다.');
  const bidNote = () => tr(
    'A winning bid pays the displaced author their full original service fee. The amount is fixed at reservation even if that seat expires. The new seat cannot be outbid.',
    '竞价须向被替换的作者补偿原服务费全额。补偿在锁单时确定，即使原席位已到期仍须支付。竞价成功的新席位受保护。',
    '낙찰 시 이전 작성자에게 원래 서비스 요금 전액을 보상합니다. 예약 때 확정된 보상은 기존 자리가 만료되어도 지급하며 새 자리는 교체할 수 없습니다.');
  const trust = () => tr(
    'Independently verify the full Orchard-only address. Different addresses create separate markets. An address alone does not prove 2-of-3 control. Recheck it on every device. Changing it hides previous orders.',
    '请独立核对完整的主网纯 Orchard 地址。不同地址对应不同市场，地址本身不能证明由 3 人中的 2 人共同控制。每台设备都要重新核对。更换后原市场订单会隐藏。',
    '메인넷 Orchard 전용 주소 전체를 별도로 확인하세요. 주소가 다르면 시장이 다릅니다. 주소만으로는 3명 중 2명의 공동 통제를 입증할 수 없습니다. 기기마다 확인하세요. 주소를 바꾸면 기존 주문이 숨겨집니다.');
  const stale = () => tr('State changed or preview invalid. Refresh and review again.','状态已变化或预览无效。请刷新后重新核对。','상태가 바뀌었거나 미리보기가 올바르지 않습니다. 새로고침 후 확인하세요.');
  const waiting = () => tr('Wait for complete community history and matching wallet height.','请等待社区历史回填完整，且钱包与社区高度一致。','커뮤니티 내역 동기화가 끝나고 지갑 높이가 일치할 때까지 기다리세요.');
  const pending = () => tr('Wait for the pending transaction to confirm.','请等待上一笔交易上链。','대기 중인 거래가 확인될 때까지 기다리세요.');
  const splitNote = () => tr(
    'If only one Orchard note is available, split it by transferring 0.001 ZMR to yourself. Only the network fee is spent. Wait for confirmation before reserving.',
    '若只有一张可用 Orchard 票据，可向自己转账 0.001 ZMR 拆分。实际只花费网络手续费。请等上链后再锁单。',
    '사용 가능한 Orchard 노트가 하나뿐이면 자신에게 0.001 ZMR을 보내 나눌 수 있습니다. 네트워크 수수료만 소모됩니다. 확인 후 예약하세요.');
  const treasuryLabel = () => tr('Verified treasury','已核对的金库地址','확인한 금고 주소');
  const service = () => tr('Service fee','服务费','서비스 요금');
  const refund = () => tr('Compensation','补偿金','보상금');
  const expiry = () => tr('Payment deadline','付款截止区块','결제 기한 블록');
  const areaName = a => a==='all' ? tr('Global','全社区','전체') : api.forum.name(a);
  const text = (tag,cls,...children) => api.el(tag,cls,...children);
  const note = value => text('p','pin-note',value);
  const row = (...items) => text('div','pin-row',...items);
  const card = (...items) => text('section','pin-card',...items);
  const pair = (key,value) => text('div','pin-pair',text('small','',key),text('span','',String(value)));
  const btn = (label,fn,cls='') => api.button(label,e=>{if(e.isTrusted) return fn();},cls);
  const money = value => {
    const units=String(value).padStart(9,'0');
    return units.slice(0,-8)+'.'+units.slice(-8)+' ZMR';
  };
  const id = x => typeof x==='string' && /^[a-f0-9]{64}$/.test(x);
  const number = x => Number.isSafeInteger(x) && x>0;
  const token = x => typeof x==='string' && /^[a-zA-Z0-9_.:-]{1,160}$/.test(x);
  const orchard = x => typeof x==='string' && /^nu1[a-z0-9]{20,253}$/.test(x);
  const caption = p => ZMarkdown.plain(p.text).slice(0,110) || '#'+p.id.slice(0,10);
  const state = () => api.snapshot();
  const book = () => state().promotions;
  const available = () => state()?.network==='mainnet' && state().chain===true && !!book();
  const synced = () => available() && book().ready===true && book().depth===21 &&
    number(book().basis) && book().basis===state().chain_tip-20 && state().chain_tip===state().chain_height;
  const inFlight = () => {
    const pendingIds=new Set(state().chain_pending || []);
    return state().events.some(e=>e.author===state().me && pendingIds.has(e.id) && (e.kind==='pinlock' || e.kind==='pinpay'));
  };
  const ready = () => synced() && orchard(book().treasury) && !inFlight();
  const post = (key,author) => {
    const p=api.post(key);
    return p?.kind==='post' && p.author===author && api.confirmed(key) ? p : undefined;
  };
  const eligible = key => {
    const h=state().chain_heights?.[key];
    return number(h) && h<=book().basis && post(key,state().me);
  };
  const reservations = () => book().holds.filter(h=>h.author===state().me);
  const confirms = h => state().chain_tip-h.height+1;
  const payable = h => number(h.height) && confirms(h)>=book().depth && h.bill.deadline>=state().chain_tip+5;
  const price = area => area==='all'?book().global:book().board;
  function slots(area,key) {
    const seats=book().seats.filter(s=>s.terms.area===area);
    const holds=book().holds.filter(h=>h.bill.terms.area===area);
    const occupied=seats.length+holds.filter(h=>!seats.some(s=>s.id===h.bill.terms.replace)).length;
    const duplicate=seats.some(s=>s.terms.post===key) || holds.some(h=>h.author===state().me || h.bill.terms.post===key);
    const open=seats.filter(s=>s.author!==state().me && !s.terms.refund && s.end-book().now>=300 &&
      !holds.some(h=>h.bill.terms.replace===s.id) && post(s.terms.post,s.author));
    return {seats,occupied,duplicate,bids:seats.length===5 && !duplicate ? open:[]};
  }
  // Re-evaluate all UI constraints when a preview arrives and just before approval.
  // The vault separately replays the order book and checks the actual inputs.
  function allowed(a) {
    if(!ready() || a.me!==state().me || a.treasury!==book().treasury) return false;
    if(a.type==='split') return true;
    if(!eligible(a.post)) return false;
    if(a.type==='pay') return reservations().some(h=>h.order===a.order && payable(h) &&
      h.bill.deadline===a.deadline && sameTerms(h.bill.terms,a.terms));
    const s=slots(a.area,a.post);
    return a.basis===book().basis && (a.area==='all' || a.area===api.post(a.post).board) &&
      a.service===price(a.area) && !s.duplicate && (a.replace ?
        s.bids.some(b=>b.id===a.replace && b.terms.service===a.refund && b.terms.payout===a.beneficiary) : s.occupied<5);
  }
  const fields=['area','post','replace','basis','treasury','payout','service','refund','beneficiary','marker'];
  function sameTerms(t,u) {
    return t && u && fields.every(k=>t[k]===u[k]) && Object.keys(t).length===fields.length && Object.keys(u).length===fields.length;
  }
  function valid(a,q) {
    if(!token(q?.id) || q.network!=='mainnet' || !allowed(a)) return false;
    if(a.type==='split') return q.asset==='@pin' && q.listing==='@pin' && q.address===a.own &&
      q.price==='100000' && typeof q.fee==='string' && /^[1-9]\d{0,15}$/.test(q.fee) &&
      Number(q.fee)+100000<=2100000000000000;
    const t=q.terms, pay=a.type==='pay';
    if(!t || !number(t.service) || !Number.isSafeInteger(t.refund) || t.refund<0 ||
      !orchard(t.payout) || t.payout===t.treasury || !id(t.marker) ||
      (t.refund>0 ? !orchard(t.beneficiary) || !id(t.replace) : t.beneficiary!=='' || t.replace!=='') ||
      !number(q.expiry) || q.expiry<=state().chain_tip || !number(q.total) ||
      q.total!==q.fee+(pay?t.service+t.refund:0) || !number(q.bytes)) return false;
    if(pay ? !sameTerms(t,a.terms) || q.expiry>a.deadline :
      !['area','post','replace','basis','treasury','service','refund','beneficiary'].every(k=>t[k]===a[k])) return false;
    const draft={kind:pay?'pinpay':'pinlock',target:pay?a.order:a.post,text:q.event?.text};
    if(!CommunityModel.previewFee(state(),draft,q)) return false;
    try {
      const signed=JSON.parse(draft.text);
      return pay ? signed.deadline===a.deadline && Object.keys(signed).length===2 && sameTerms(t,signed.terms) : sameTerms(t,signed);
    } catch(_) { return false; }
  }

  function statusError(error) {
    const message=error?.message || String(error);
    if(message.includes('Split Orchard funds')) return splitNote();
    if(message.includes('Wait for full community')) return waiting();
    if(message.includes('Wait for the pending')) return pending();
    if(message.includes('Pin or price changed')) return stale();
    if(/insufficient|insufficien|balance|available orchard|funds/i.test(message)) {
      return tr('Insufficient available Orchard funds or notes. Sync the wallet and check spendable funds. No payment was submitted.',
        '可用 Orchard 余额或票据不足。请同步钱包并核查可用资金。未提交付款。',
        '사용 가능한 Orchard 잔액이나 노트가 부족합니다. 지갑을 동기화하고 잔액을 확인하세요. 결제되지 않았습니다.');
    }
    return ZecI18n.display(message);
  }
  function describe(t) {
    const d=card(pair(tr('Area','范围','범위'),areaName(t.area)+' · 6 h'),pair(tr('Post','帖子','게시물'),t.post),
      pair(service(),money(t.service)),pair(treasuryLabel(),t.treasury),
      pair(tr('Your public payout address','你的公开收款地址','내 공개 수신 주소'),t.payout));
    if(t.refund) d.append(pair(tr('Seat to replace','被替换席位','교체할 자리'),t.replace),
      pair(refund(),money(t.refund)),pair(tr('Compensation address','补偿收款地址','보상 수신 주소'),t.beneficiary),
      note(bidNote()));
    return d;
  }
  function discard(r) {
    if(!r || r.sending || r.discarded || !token(r.q?.id)) return;
    r.discarded=true;
    api.ipc(r.a.type==='split'?'z_split_cancel':'chain_cancel',{id:r.q.id}).catch(()=>{});
  }
  function closeReview(r) {
    discard(r);
    if(review===r) review=null;
    if(r.dlg.open) r.dlg.close();
  }
  function clear() {
    clearInterval(ticker);
    ticker=tipTime=undefined;
    if(review) closeReview(review);
    if(market?.dlg.open) market.dlg.close();
    market=null;
    const panel=document.getElementById('live-pins');
    panel.replaceChildren();
    panel.hidden=true;
  }
  function active(m) {
    return market===m && m.dlg.open && available() && m.me===state().me;
  }
  async function preview(m,action) {
    const a={...action,me:m.me,treasury:m.treasury};
    if(review || !active(m) || !allowed(a)) throw Error(stale());
    const split=a.type==='split',pay=a.type==='pay';
    const body=text('section','pin-stack',note(tr('Checking spendable notes and fee…','正在核对可用票据和手续费…','사용 가능한 노트와 수수료 확인 중…')));
    const dlg=api.dialog('MAINNET · '+(split ? tr('Review self-transfer','核对自转拆分','본인 송금 확인') :
      pay ? tr('Review payment','核对付款','결제 확인') : tr('Review reservation','核对锁单','예약 확인')),body);
    dlg.classList.add('pin-dialog','pin-review');
    const r=review={a,dlg};
    const live=()=>active(m) && review===r && dlg.open;
    dlg.addEventListener('close',()=>closeReview(r));
    dlg.addEventListener('cancel',e=>{if(r.sending)e.preventDefault();});
    try {
      if(split) {
        a.own=await api.ownAddress();
        if(!live()) return;
        if(typeof a.own!=='string'||!/^nu1[a-z0-9]{20,1021}$/.test(a.own) || !allowed(a)) throw Error(stale());
      }
      const q=r.q=split?await api.ipc('pin_split_preview',{}):pay?await api.ipc('pin_payment',{order:a.order}):
        await api.ipc('pin_reserve',{post:a.post,area:a.area,replace:a.replace});
      if(!live()) return discard(r);
      if(!valid(a,q)) throw Error(stale());
      const summary=card(pair(tr('Network fee','网络手续费','네트워크 수수료'),money(q.fee)));
      if(split) {
        body.replaceChildren(note(splitNote()),pair(tr('Your wallet address','自己的钱包地址','내 지갑 주소'),q.address),
          pair(tr('Amount moved to yourself','转给自己的金额','본인 송금액'),money(q.price)));
      } else {
        body.replaceChildren(text('p','pin-warning',risk()),note(trust()),pair(tr('Identity','社区身份','커뮤니티 신원'),state().me),
          text('strong','',caption(api.post(a.post))),describe(q.terms));
        if(pay) body.append(pair(tr('Reservation','锁单编号','예약 ID'),a.order),pair(expiry(),'#'+a.deadline));
        else body.append(note(lockNote()),pair(tr('Due later, plus payment fee','后续另付，另加付款手续费','추후 결제액, 결제 수수료 별도'),money(q.terms.service+q.terms.refund)));
        summary.prepend(pair(tr('Preview expires at block','预览过期区块','미리보기 만료 블록'),'#'+q.expiry));
      }
      const charge=split?q.fee:q.total;
      summary.append(pair(tr('Total spent now','本次实际支出','지금 지출할 금액'),money(charge)));
      summary.classList.add('pin-bill');
      const consent=api.check(split ?
        tr('I verified my own address and accept the real network fee.','我核对了自己的地址并同意支付真实网络手续费。','내 수신 주소를 확인했고 실제 네트워크 수수료에 동의합니다.') :
        tr('I verified all addresses and amounts. I accept permanent publication and this real charge.','我核对了所有地址与金额，同意永久公开并支付本次真实费用。','모든 주소와 금액을 확인했으며 영구 공개와 실제 지출에 동의합니다.'),false);
      let armed=false;
      const approve=btn((split ? tr('Split','确认拆分','분할') : pay ? tr('Pay','确认付款','결제') :
        tr('Reserve','确认锁单','예약'))+' · '+money(charge),async()=>{
        if(!live() || r.sending || !armed || !consent.box.checked) return;
        if(!valid(a,q)) {
          closeReview(r);
          m.error.textContent=stale();
          return;
        }
        r.sending=true;
        approve.disabled=consent.box.disabled=cancel.disabled=dlg.querySelector('.dismiss').disabled=true;
        approve.textContent=tr('Submitting…','正在提交…','제출 중…');
        try {
          const result=split ? await api.ipc('z_split_confirm',{id:q.id,approved:true}) :
            await api.ipc('pin_confirm',{id:q.id,total:q.total,network:'mainnet',approved:true});
          if(!live()) return;
          if(split ? !id(result?.txid) : result?.network!=='mainnet'||result.me!==a.me||result.promotions?.treasury!==a.treasury) {
            throw Error(stale());
          }
          closeReview(r);
          if(!split) api.adopt(result);
          if(!active(m)) return;
          m.notice.textContent=split?pending()+' · '+result.txid:pending();
          m.error.textContent='';
          // Do not offer another approval until the user refreshes.
          m.wait=true;
          draw(m);
          m.dlg.scrollTop=0;
        } catch(_) {
          if(!live()) return;
          closeReview(r);
          m.wait=true;
          m.notice.textContent=tr('Result uncertain. Check wallet history and refresh. Do not submit again.',
            '结果待核实。请检查钱包历史并刷新，切勿重复提交。','결과가 불확실합니다. 지갑 내역을 확인한 후 새로고침하세요. 다시 제출하지 마세요.');
          draw(m);
          m.dlg.scrollTop=0;
        }
      },'primary pin-approve');
      approve.disabled=true;
      consent.box.addEventListener('change',e=>{
        armed=e.isTrusted && consent.box.checked && live() && !r.sending && valid(a,q);
        approve.disabled=!armed;
      });
      const cancel=btn(tr('Cancel','取消','취소'),()=>closeReview(r),'pin-cancel');
      body.append(summary,consent.label,row(cancel,approve));
    } catch(err) {
      discard(r);
      if(live()) body.replaceChildren(text('p','pin-warning',statusError(err)),btn(tr('Back','返回','뒤로'),()=>closeReview(r)));
    }
  }

  function treasury(m) {
    const value=text('input','pin-address'),again=text('input','pin-repeat');
    for(const f of [value,again]) {
      f.maxLength=256;
      f.autocomplete='off';
      f.spellcheck=false;
      f.placeholder='nu1…';
      f.autocapitalize='off';
    }
    const consent=api.check(tr('I independently checked this address or chose to clear it.','我已独立核对该地址，或已决定清除它。','이 주소를 별도로 확인했거나 삭제를 선택했습니다.'),false);
    const update=()=>{
      const clear=!value.value && !again.value;
      apply.textContent=clear && m.treasury?tr('Clear treasury','清除金库地址','금고 주소 삭제'):tr('Use this address','使用此地址','이 주소 사용');
      apply.disabled=!consent.box.checked || value.value===m.treasury || value.value!==again.value || (!clear&&!orchard(value.value));
    };
    const apply=btn('',async()=>{
      if(!active(m) || m.busy || !consent.box.checked || m.treasury!==book().treasury) return;
      update();
      if(apply.disabled) return;
      const address=value.value;
      m.busy=true;
      apply.disabled=value.disabled=again.disabled=consent.box.disabled=true;
      try {
        const result=await api.ipc('pin_treasury',{address,approved:true});
        if(!active(m)) return;
        if(result?.me!==m.me || result.network!=='mainnet' || result.promotions?.treasury!==address) throw Error(stale());
        m.treasury=address;
        m.dlg.close();
        api.adopt(result);
        open(api.post(m.selected));
      } finally {
        m.busy=false;
        consent.box.checked=false;
        value.disabled=again.disabled=consent.box.disabled=false;
        update();
      }
    },'pin-apply');
    value.oninput=again.oninput=()=>{consent.box.checked=false;update();};
    consent.box.onchange=update;
    update();
    const box=text('details','pin-trust',text('summary','',tr('Choose treasury','设置金库地址','금고 선택')),
      note(trust()),text('label','',tr('Address · leave both blank to clear','地址 · 两栏均留空可清除','주소 · 두 칸을 비우면 삭제'),value),
      text('label','',tr('Repeat address','再次输入地址','주소 재입력'),again),consent.label,apply);
    box.open=!m.treasury;
    return box;
  }
  function benefits() {
    const b=book();
    return card(row(text('strong','',tr('Service level','置顶权益等级','서비스 레벨')+' · L'+b.level),
        text('span','pin-gold',b.hours+' UTC h · '+(b.owns?'Z ✓':tr('No Z identity','未持有 Z 身份','Z 신원 없음')))),
      note(tr('Each distinct UTC hour with a post or reply counts once after 21 confirmations. With a Z identity, L7 gets 10% off and L10 gets 20% off. Other levels pay full price. Online level stays separate.',
        '帖子或回复达到 21 次确认后，按不同 UTC 小时计数。持有 Z 身份时，L7 享九折，L10 享八折，其他等级按原价。在线等级独立计算。',
        '게시물과 답글은 21회 확인 후 서로 다른 UTC 시간대별로 한 번씩 계산합니다. Z 신원이 있으면 L7은 10%, L10은 20% 할인됩니다. 다른 레벨은 정가이며 온라인 레벨은 별도입니다.')),
      row(pair(areaName('all')+' · 6 h',money(b.global)),pair(tr('Board','单版块','게시판')+' · 6 h',money(b.board))));
  }
  function orders(m,canSpend) {
    const list=reservations();
    if(!list.length) return;
    m.body.append(text('strong','',tr('My reservations','我的锁单','내 예약')));
    for(const h of list) {
      const t=h.bill.terms;
      if(!eligible(t.post)) continue;
      const entry=card(text('strong','',caption(api.post(t.post))),row(
        pair(tr('Confirmations','锁单确认','예약 확인'),confirms(h)+' / '+book().depth),pair(expiry(),'#'+h.bill.deadline)),
        pair(tr('Reservation','锁单编号','예약 ID'),h.order),pair(areaName(t.area)+' · '+service(),money(t.service)),pair(refund(),money(t.refund)));
      const pay=btn(tr('Review payment','预览付款','결제 미리보기'),()=>preview(m,{
        type:'pay',order:h.order,post:t.post,terms:t,deadline:h.bill.deadline
      }),'primary pin-pay');
      pay.disabled=!canSpend || !payable(h);
      entry.append(pay,note(tr('The payment must be mined by the deadline. New previews require at least five blocks remaining.',
        '付款必须在截止区块前或该区块内上链。剩余不足 5 个区块时停止新付款预览。',
        '기한 블록까지 결제가 포함되어야 합니다. 최소 5블록이 남아야 새 결제를 미리 볼 수 있습니다.')));
      m.body.append(entry);
    }
  }
  // Wall-clock changes cannot remove a seat or make a bid eligible. Only the
  // native book can do that. This timer interpolates between chain snapshots.
  function countdown(node) {
    const remaining=Math.max(0, Number(node.dataset.end)-tipTime-Math.floor((performance.now()-observedAt)/1000));
    const parts=[Math.floor(remaining/3600),Math.floor(remaining/60)%60,remaining%60];
    node.textContent=remaining ? '≈ '+parts.map(n=>String(n).padStart(2,'0')).join(':') :
      tr('Awaiting a block','等待新区块','블록 대기 중');
  }
  function timer(end) {
    if(tipTime!==book().now) {
      tipTime=book().now;
      observedAt=performance.now();
    }
    const node=text('time','pin-time');
    node.dataset.end=String(end);
    countdown(node);
    if(!ticker) ticker=setInterval(()=>{
      const nodes=document.querySelectorAll('.pin-time');
      if(nodes.length) nodes.forEach(countdown);
      else { clearInterval(ticker); ticker=undefined; }
    },1000);
    return node;
  }
  function seatCard(s,click) {
    const p=post(s.terms.post,s.author);
    if(!p) return;
    const link=btn(caption(p),()=>{if(post(s.terms.post,s.author))click(s.terms.post);},'pin-link');
    const t=s.terms,held=book().holds.some(h=>h.bill.terms.replace===s.id);
    const status=t.refund?tr('Protected bid','竞价保护中','입찰 보호 중'):
      held?tr('Bid reserved','竞价已锁单','입찰 예약됨'):
      s.end-book().now<300?tr('Bidding closed','竞价已截止','입찰 종료'):tr('Standard pin','普通置顶','일반 고정');
    const confirmed=tr('Confirmed','已上链','확인됨');
    const h=state().chain_heights?.[s.id];
    const time=n=>new Date(n*1000).toLocaleString(ZecI18n.locale());
    const details=text('details','pin-details',text('summary','',confirmed+(number(h)?' · '+(state().chain_tip-h+1):'')+' · '+status),
      pair(tr('Author','作者','작성자'),s.author),pair(tr('Post','帖子','게시물'),t.post),
      pair(tr('Seat','席位','자리'),s.id),pair(tr('Transaction','交易','거래'),s.tx),
      pair(tr('Start / end','起止时间','시작 / 종료'),time(s.end-21600)+' – '+time(s.end)),pair(service(),money(t.service)));
    if(t.refund) details.append(pair(tr('Replaced seat','被替换席位','교체된 자리'),t.replace),
      pair(refund(),money(t.refund)),pair(tr('Compensation address','补偿收款地址','보상 수신 주소'),t.beneficiary));
    const box=card(row(text('strong','pin-mark',areaName(t.area)+' · '+money(t.service)),timer(s.end)),
      text('small','pin-note',api.name(s.author)),link,details);
    box.classList.add('board-'+t.area,'pin-seat');
    return box;
  }
  function options(m,canSpend) {
    const pick=text('select','pin-post');
    const choices=api.posts().filter(p=>p.kind==='post' && p.author===m.me && eligible(p.id));
    if(!choices.length) {
      m.body.append(note(tr('Your own visible posts become eligible after 21 confirmations.','自己可见的原创帖子达到 21 次确认后可置顶。','내가 볼 수 있는 내 원글은 21회 확인 후 고정할 수 있습니다.')));
      return;
    }
    for(const p of choices) pick.append(new Option(caption(p)+' · #'+p.id.slice(0,8),p.id));
    if(choices.some(p=>p.id===m.selected)) pick.value=m.selected;
    m.selected=pick.value;
    const p=api.post(m.selected);
    const area=text('select','pin-area',new Option(areaName('all'),'all'),new Option(areaName(p.board),p.board));
    if(m.area===p.board) area.value=m.area;
    m.area=area.value;
    pick.onchange=()=>{m.selected=pick.value;m.area='all';draw(m);};
    area.onchange=()=>{m.area=area.value;draw(m);};
    const a=m.area,s=slots(a,m.selected);
    const section=card(row(text('strong','',tr('Reserve a seat','锁定席位','자리 예약')),
      text('span','pin-gold',s.occupied+' / 5 · '+money(price(a)))),
      text('label','',tr('Your post','我的帖子','내 게시물'),pick),text('label','',tr('Area','置顶范围','고정 범위'),area),note(lockNote()));
    const reserve=bid=>{
      const action={type:'reserve',post:p.id,area:a,basis:book().basis,service:price(a),
        replace:bid?.id||'',refund:bid?.terms.service||0,beneficiary:bid?.terms.payout||''};
      const button=btn(bid ? tr('Review bid','预览竞价','입찰 미리보기')+' · +'+money(action.refund) :
        tr('Review reservation fee','预览锁单手续费','예약 수수료 미리보기'),()=>preview(m,action),bid?'pin-bid':'primary pin-reserve');
      button.disabled=!canSpend;
      return button;
    };
    if(s.duplicate) section.append(note(tr('This post is already pinned or reserved, or you have a reservation here.','该帖已置顶、已锁单或你在这里已有锁单。','이미 고정·예약한 게시물이거나 이 영역에 내 예약이 있습니다.')));
    else if(s.occupied<5) section.append(reserve());
    else section.append(text('strong','pin-gold',tr('All five seats taken','5 个席位已满','5개 자리 마감')),note(bidNote()));
    m.body.append(section);
    for(const seat of s.seats) {
      const entry=seatCard(seat,key=>{m.dlg.close();api.detail(key);});
      if(!entry) continue;
      if(s.bids.includes(seat)) entry.append(reserve(seat));
      m.body.append(entry);
    }
  }
  function draw(m) {
    if(!active(m)) return;
    const body=m.body;
    body.replaceChildren();
    if(!synced()) return body.append(note(waiting()));
    body.append(benefits());
    if(!orchard(book().treasury)) return;
    const canSpend=!m.wait && ready();
    if(inFlight()) body.append(note(pending()));
    orders(m,canSpend);
    options(m,canSpend);
    const split=btn(tr('Review self-transfer','预览自转拆分','본인 송금 미리보기'),()=>preview(m,{type:'split'}),'pin-split');
    split.disabled=!canSpend;
    body.append(text('details','pin-trust',text('summary','',tr('Only one Orchard note?','只有一张 Orchard 票据？','Orchard 노트가 하나뿐인가요?')),note(splitNote()),split));
  }
  function open(selected) {
    if(!available() || market?.dlg.open) return;
    const body=text('div','pin-stack');
    const notice=text('p','pin-warning');
    const m={me:state().me,treasury:book().treasury,body,notice,selected:selected?.id,area:'all'};
    const reload=btn(tr('Refresh','刷新','새로고침'),async()=>{
      if(!active(m) || m.busy) return;
      reload.disabled=m.busy=true;
      try {
        const next=await api.ipc('snapshot');
        if(!active(m)) return;
        m.wait=false;
        m.notice.textContent=m.error.textContent='';
        api.adopt(next);
      } finally {reload.disabled=m.busy=false;}
    },'pin-refresh');
    const stack=text('section','pin-stack',text('p','pin-warning',risk()),row(reload,notice));
    if(m.treasury) stack.append(pair(treasuryLabel(),m.treasury));
    stack.append(treasury(m),body);
    const dlg=m.dlg=api.dialog(title()+' · MAINNET',stack);
    dlg.classList.add('pin-dialog','pin-market');
    m.error=dlg.querySelector('.modal-error');
    market=m;
    dlg.addEventListener('close',()=>{
      if(market!==m) return;
      market=null;
      if(review) closeReview(review);
    });
    draw(m);
  }
  function render(show) {
    feed=show;
    const panel=document.getElementById('live-pins');
    panel.hidden=true;
    panel.replaceChildren();
    if(!available() || (market && (market.me!==state().me || market.treasury!==book().treasury))) return clear();
    if(review && !review.sending && (!allowed(review.a) || (review.q&&!valid(review.a,review.q)))) {
      closeReview(review);
      if(market) market.notice.textContent=stale();
    }
    if(market) draw(market);
    if(!show || api.hidden() || !synced() || !orchard(book().treasury)) return;
    const seen=new Set(),items=[];
    for(const seat of book().seats) {
      const {post:key,area}=seat.terms;
      if((area!=='all' && area!==api.scope()) || seen.has(key)) continue;
      const box=seatCard(seat,api.detail);
      if(!box) continue;
      seen.add(key);
      items.push(box);
    }
    if(items.length) {
      const toggle=btn(collapsed?tr('Expand','展开','펼치기'):tr('Collapse','收起','접기'),()=>{
        collapsed=!collapsed;
        render(feed);
      },'link pin-toggle');
      toggle.setAttribute('aria-expanded',String(!collapsed));
      panel.append(row(text('strong','pin-gold',tr('Paid pins · MAINNET','付费置顶 · 主网','유료 고정 · 메인넷')+' · '+items.length),
        row(btn(title(),()=>open(),'link'),toggle)));
      if(!collapsed) panel.append(...items);
    }
    panel.hidden=!seen.size;
  }
  window.addEventListener('zecmail-session-unavailable',clear);
  window.addEventListener('pagehide',clear);
  window.addEventListener('zecmail-promotions-visibility',()=>{if(api)render(feed);});
  window.ZPromotions=Object.freeze({connect:config=>{api=config;},open,title,available,clear,render});
})();

