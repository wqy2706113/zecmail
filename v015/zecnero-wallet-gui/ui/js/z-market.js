/* Confirmed registry only. Listings do not authorize payments. The wallet
 * checks ownership, lock, network, balance and receipts independently. */
(function (root) {
  'use strict';
  const id = s => typeof s==='string' && /^[0-9a-f]{64}$/.test(s);
  const testNet = n => n==='testnet' || n==='regtest';
  const money = (n,min=54n) => typeof n==='string' && /^[1-9]\d{0,15}$/.test(n) &&
    BigInt(n)>=min && BigInt(n)<=2100000000000000n;
  const address = (s,n) => typeof s==='string' && s.length<=1024 && /^[a-z0-9]{20,}$/.test(s) &&
    s.startsWith(({mainnet:'nu1',testnet:'nutest1',regtest:'nuregtest1'})[n]);
  function priceOf(s) {
    if (typeof s!=='string' || !/^\d{1,8}(?:\.\d{1,8})?$/.test(s)) return '';
    const [whole,fraction=''] = s.split('.');
    const units=BigInt(whole+fraction.padEnd(8,'0')).toString();
    return money(units) ? units : '';
  }
  function format(n) {
    const v=String(n).padStart(9,'0');
    return v.slice(0,-8)+'.'+v.slice(-8)+' ZMR';
  }
  function pending(s) {
    const ids=new Set(s.chain_pending||[]);
    return (s.events||[]).some(e=>ids.has(e.id) && e.author===s.me && e.kind?.startsWith('z'));
  }
  const ready=s=>s?.chain===true && s.zid?.ready===true && id(s.me) && !pending(s);
  const mature=(s,o)=>Number.isSafeInteger(o.locked_at) && o.locked_at>0 &&
    Number.isSafeInteger(s.chain_tip) && s.chain_tip>o.locked_at;
  const height=h=>Number.isSafeInteger(h) && h>0;
  function available(s) {
    const v=s?.zid?.atomic;
    return v?.available===true && (
      (s.network==='mainnet' && v.depth===6 && v.window===144) ||
      (s.network==='testnet' && v.depth===21 && v.window===144) ||
      (s.network==='regtest' && v.depth===2 && v.window===60));
  }
  const enabledV2=s=>available(s) && s.zid.atomic.enabled===true;
  // The signed listing determines the depth even after an app update.
  const validDepth=(s,o)=>available(s) && (o.depth===s.zid.atomic.depth ||
    (s.network==='mainnet' && o.depth===21));
  const listed=(s,a)=>id(a?.id) && id(a.owner) && id(a.offer?.id) &&
    address(a.offer.address,s.network) && money(a.offer.price) &&
    (a.offer.atomic!==true || validDepth(s,a.offer));
  const activeReservation=s=>Object.values(s.zid?.registry?.assets||{}).some(a=>
    a?.offer?.atomic===true && a.offer.buyer===s.me);
  const reservable=(s,a)=>ready(s) && enabledV2(s) && listed(s,a) && a.owner!==s.me && !activeReservation(s) &&
    a.offer.atomic===true && !a.offer.lock && !a.offer.buyer;
  const windowValid=o=>height(o.locked_at) && height(o.pay_from) && height(o.pay_until) &&
    height(o.deadline) && o.locked_at<=o.pay_from && o.pay_from<=o.pay_until && o.pay_until<o.deadline;
  const payable=(s,o)=>enabledV2(s) && windowValid(o) && height(s.chain_tip) &&
    o.pay_from===o.locked_at+o.depth-1 && o.deadline===o.locked_at+s.zid.atomic.window &&
    o.pay_until===o.deadline-6 &&
    s.chain_tip>=o.pay_from && s.chain_tip<=o.pay_until;
  const legacy=o=>o.atomic===false || o.atomic===undefined;
  // This extra in-memory guard also covers uncertain IPC responses while the
  // wallet is writing its own persistent payment journal. Never retry a send.
  const attempts=new Set(),splits=new Set();
  const splitKey=(s,a)=>[s.network,s.me,a.offer.id].join('/');
  const attempted=(s,o)=>(s.zid?.paid||[]).includes(o.lock) || attempts.has(o.lock);
  function paymentAllowed(s,a) {
    const o=a?.offer;
    return !!(o && ready(s) && listed(s,a) && a.owner!==s.me &&
      id(o.lock) && o.buyer===s.me && !attempted(s,o) &&
      (o.atomic===true ? payable(s,o) : legacy(o) && testNet(s.network) && mature(s,o)));
  }
  const token=v=>typeof v==='string' && /^[a-zA-Z0-9_.:-]{1,160}$/.test(v);
  function matches(q,s,a,splitTo) {
    if(!q || !token(q.id) || q.asset!==a.id || q.network!==s.network || !money(q.fee,1n) ||
      !money(q.price) || BigInt(q.price)+BigInt(q.fee)>2100000000000000n) return false;
    const o=a.offer;
    if(splitTo!==undefined) return q.listing===o.id && q.address===splitTo && q.price==='100000';
    if(q.order!==o.lock || q.address!==o.address || q.price!==o.price) return false;
    if(legacy(o)) return legacy(q) && (!q.memo || q.memo==='ZID1:'+o.lock);
    return q.atomic===true && q.listing===o.id && q.deadline===o.deadline && q.depth===o.depth &&
      height(q.expiry) && q.expiry>=s.chain_tip+5 && q.expiry<=o.deadline && q.memo==='ZID2:'+o.lock;
  }
  class Payment {
    constructor(call,s,a,splitTo) {
      this.call=call; this.s=s; this.a=a; this.phase='new';
      this.splitTo=splitTo;
      this.split=splitTo!==undefined;
      this.op=this.split?'z_split_':'z_pay_';
    }
    allowed() {
      const {s,a}=this;
      return this.split ? reservable(s,a) && address(this.splitTo,s.network) &&
        !splits.has(splitKey(s,a)) : paymentAllowed(s,a);
    }
    async preview() {
      if (this.phase!=='new' || !this.allowed()) throw new Error('stale');
      this.phase='loading';
      const ref=this.split ? {listing:this.a.offer.id} : {order:this.a.offer.lock};
      let q;
      try {q=await this.call(this.op+'preview',{asset:this.a.id,...ref});}
      catch(error) {this.phase='closed';throw error;}
      if (this.phase!=='loading' || !this.allowed() || !matches(q,this.s,this.a,this.splitTo)) {
        this.phase='closed';
        if (token(q?.id)) await this.call(this.op+'cancel',{id:q.id});
        throw new Error('stale');
      }
      this.quote=Object.freeze({...q});
      this.phase='review';
      return this.quote;
    }
    async cancel() {
      const prior=this.phase;
      this.phase='closed';
      if (prior==='review') await this.call(this.op+'cancel',{id:this.quote.id});
    }
    async confirm(approved) {
      if (approved!==true || this.phase!=='review') throw new Error('stale');
      if (!this.allowed() || !matches(this.quote,this.s,this.a,this.splitTo)) {
        await this.cancel();
        throw new Error('stale');
      }
      this.phase='sending';
      if(this.split) splits.add(splitKey(this.s,this.a));
      else attempts.add(this.quote.order);
      const receipt=await this.call(this.op+'confirm',{id:this.quote.id,approved:true});
      if (!id(receipt?.txid)) throw new Error('unknown');
      return receipt.txid;
    }
  }
  if (typeof module==='object' && module.exports) {
    module.exports={priceOf,format,paymentAllowed,Payment,pending,reservable,enabledV2};
    return;
  }

  const words={
    main:['Mainnet spends real ZMR, including network fees. Never send directly to a listing.',
      '主网交易和手续费会花费真实 ZMR。切勿直接向挂单地址转账。',
      '메인넷에서는 거래와 수수료에 실제 ZMR을 사용합니다. 등록 주소로 직접 송금하지 마세요.'],
    test:['Test funds only. Never pay a listing directly.','仅使用测试币。请勿直接向挂单地址转账。','테스트 코인 전용입니다. 등록 주소로 직접 송금하지 마세요.'],
    off:['Atomic trading is off. New listings are display only.','原子交易已关闭。新挂单仅供展示。','원자 거래가 꺼져 있습니다. 새 판매는 표시 전용입니다.'],
    enable:['Review atomic trading','了解并启用原子交易','원자 거래 검토'],
    disable:['Disable atomic trading','关闭原子交易','원자 거래 끄기'],
    optIn:['Enable for this session','仅在本次会话启用','이번 세션에만 켜기'],
    caution:['Experimental. Back up your wallet first and use your own node for sensitive trades. Use up-to-date clients only. Chain reorganizations or inconsistent data can cause losses. No escrow or refund.',
      '实验功能。请先备份钱包，重要交易请使用自有节点。勿使用旧版客户端。链重组或数据不一致可能造成损失。没有托管或退款保障。',
      '실험 기능입니다. 지갑을 백업하고 중요한 거래에는 자체 노드를 사용하세요. 최신 클라이언트만 사용하세요. 체인 재구성이나 데이터 불일치로 손실이 생길 수 있습니다. 에스크로나 환불은 없습니다.'],
    acknowledge:['I understand the risks and choose atomic trading for this session. Turning it off will not cancel published orders.',
      '我了解风险，愿意在本次会话使用原子交易。关闭功能不会撤销已上链的订单。',
      '위험을 이해하고 이번 세션에 원자 거래를 사용합니다. 기능을 꺼도 게시한 주문은 취소되지 않습니다.'],
    v2:['Atomic V2','原子交易 V2','원자 거래 V2'],v1:['Display only · V1','仅展示 · V1','표시 전용 · V1'],
    manual:['Manual · V1','手动交割 · V1','수동 양도 · V1'],
    automatic:['Updated clients assign the avatar and ID from the confirmed, valid order payment. No manual release. The blockchain does not enforce avatar ownership.',
      '新版客户端根据有效的订单付款交易，在确认后自动变更头像和编号归属，无需卖家手动交割。头像归属由客户端规则判定，链本身不保障交割。',
      '최신 클라이언트가 유효한 주문 결제의 확인 후 아바타와 번호를 자동 이전합니다. 판매자의 승인 절차는 없습니다. 블록체인이 아바타 소유권을 보장하지는 않습니다.'],
    disclosure:['The order links the buyer, recipient address and payment amount publicly. No escrow or refund. Do not pay twice, even on another device.',
      '订单会公开关联买家、收款地址和付款金额。无托管或退款保障。即使更换设备也切勿重复付款。',
      '주문에 구매자, 수신 주소, 결제 금액이 공개적으로 연결됩니다. 에스크로나 환불은 없습니다. 다른 기기에서도 중복 결제하지 마세요.'],
    authorize:['I agree to publish the address and price and authorize automatic transfer of this avatar and mint ID for that price.',
      '我同意公开收款地址与售价，并授权按此价格自动转让该头像和铸造编号。',
      '수신 주소와 가격을 공개하고 이 가격으로 아바타와 발행 ID를 자동 양도하는 데 동의합니다.'],
    sellerInfo:['You can go offline after listing. You may cancel only before the first valid reservation confirms. An unpaid reservation closes the listing at expiry.',
      '挂单后卖家可离线。仅在首笔有效锁单确认前可撤单。逾期未付，挂单自动关闭。',
      '등록 후 오프라인 상태여도 됩니다. 첫 유효 예약이 확인되기 전까지만 취소할 수 있습니다. 미결제 예약이 만료되면 판매가 종료됩니다.'],
    upgrade:['Review upgrade and fee','预览升级及手续费','전환 및 수수료 검토'],
    bidsPending:['This listing has outstanding V1 requests. Wait for withdrawals or cancel and list again.',
      '此单仍有旧版求购意向。请等待买家撤回，或撤销挂单后重新发布。',
      '기존 V1 구매 요청이 있습니다. 철회를 기다리거나 판매를 취소한 후 다시 등록하세요.'],
    reserve:['Reserve','锁单','예약'],waitDepth:['Confirmations','等待确认','승인'],settle:['Pay & transfer','付款交割','결제 및 양도'],
    policy:['Required confirmations / reservation window (blocks)','锁单确认数 / 锁定区块数','필요 승인 수 / 예약 기간(블록)'],
    newPolicy:['New listings · confirmations / window (blocks)','新挂单 · 锁单确认数 / 锁定区块数','신규 판매 · 필요 승인 수 / 예약 기간(블록)'],
    originalDepth:['This listing keeps its original 21 confirmations. New listings require 6.',
      '这笔旧挂单仍需 21 次确认。新挂单只需 6 次。','이전 판매는 원래대로 21회, 신규 판매는 6회 승인이 필요합니다.'],
    relist:['To use 6 confirmations, cancel this listing and list again once cancellation is confirmed.',
      '如需改为 6 次，请先撤单，待撤单确认后重新挂单。','6회로 변경하려면 판매를 취소하고 취소가 확인된 후 다시 등록하세요.'],
    sixInfo:['Use an updated client on every device. Older versions cannot verify six-confirmation listings or their transfers.',
      '请在所有设备上使用新版。旧版无法识别 6 次确认的挂单及其交割记录。','모든 기기에서 최신 버전을 사용하세요. 이전 버전은 6회 승인 판매와 해당 양도를 확인할 수 없습니다.'],
    listing:['Listing ID','挂单编号','판매 ID'],marker:['Funding marker','资金标记','자금 표시'],
    reserveInfo:['The first valid on-chain reservation wins. Reservation and any self-transfer fees apply even if you lose. This does not pay the seller. Pay later from the same wallet.',
      '首笔在链上确认的有效锁单获得购买权。此步不向卖家付款，未抢到也需承担锁单及已发生的自转手续费。后续付款须使用原钱包。',
      '처음 확인된 유효 예약만 구매할 수 있습니다. 예약에 실패해도 예약 및 본인 송금 수수료가 듭니다. 판매자 결제는 나중에 같은 지갑에서 진행하세요.'],
    protection:['This wallet protects the entire Orchard note bound to the order. It may be worth more than the price. Other payments, posts and mail can use only the remaining funds. Protection ends automatically after settlement or expiry once synced.',
      '本钱包会保护锁单绑定的整张 Orchard 资金票据，保护金额可能高于售价。其他付款、发帖和邮件只能使用剩余可用余额。成交或到期并同步后，保护自动解除。',
      '이 지갑은 주문에 연결된 Orchard 노트 전체를 보호하므로 보호 금액이 판매가보다 클 수 있습니다. 다른 결제, 게시물, 메일에는 남은 잔액만 사용할 수 있습니다. 거래가 완료되거나 예약이 만료되면 동기화 후 보호가 자동으로 해제됩니다.'],
    older:['Check protection in your wallet overview. Do not spend from older or unsynced wallets. This update cannot restore a note already spent.',
      '请在钱包概览核对锁单保护。勿用旧版或未同步的钱包花费这笔资金，升级无法恢复已花费的票据。',
      '지갑 개요에서 예약 보호 상태를 확인하세요. 구버전이나 동기화되지 않은 지갑에서 이 자금을 사용하지 마세요. 이미 사용한 노트는 업데이트해도 복구할 수 없습니다.'],
    oneOrder:['You already have a V2 reservation. Check My requests and sync after settlement or expiry before reserving again.',
      '你已有一笔 V2 锁单。请在「我的求购」查看，成交或到期并同步后才可再次锁单。',
      '이미 V2 예약이 있습니다. 내 구매 요청을 확인하세요. 거래 완료 또는 예약 만료 후 동기화하면 다시 예약할 수 있습니다.'],
    start:['Prepare reservation','准备锁单','예약 준비'],hold:['Review reservation and fee','预览锁单及手续费','예약 및 수수료 검토'],
    split:['Review private self-transfer','预览屏蔽自转','비공개 본인 송금 검토'],
    splitInfo:['The wallet needs a separate Orchard note for the reservation. You can send 0.001 ZMR to yourself. Only the fee is spent. Wait for sync and retry the reservation. This does not pay the seller.',
      '锁单需一笔独立的 Orchard 资金。可先向自己屏蔽转账 0.001 ZMR，实际成本为手续费。待钱包同步后再锁单，卖家不会收到这笔钱。',
      '예약에 별도 Orchard 노트가 필요합니다. 자신에게 0.001 ZMR을 보낼 수 있습니다. 수수료만 소모됩니다. 동기화 후 다시 예약하세요. 판매자에게 보내는 결제가 아닙니다.'],
    self:['My receiving address','本钱包收款地址','내 수신 주소'],selfValue:['Transfer to myself','自转金额','본인 송금액'],
    selfConfirm:['Confirm self-transfer','确认向自己转账','본인 송금 확인'],
    selfCheck:['I verified my own address, amount and fee.','我已核实本钱包收款地址、自转金额和手续费。','본인 주소, 금액, 수수료를 확인했습니다.'],
    selfSent:['Check the self-transfer in wallet history. Wait for sync before reserving again. Do not repeat it.',
      '请在钱包历史中核对自转，等待同步后再锁单。切勿重复自转。','지갑 내역에서 본인 송금을 확인하세요. 동기화 후 다시 예약하세요. 중복 송금하지 마세요.'],
    window:['Eligible tip heights','可付款时的链顶高度','결제 가능한 체인 높이'],
    height:['Current chain tip','当前链顶高度','현재 체인 높이'],deadline:['Reservation deadline','锁单截止高度','예약 만료 높이'],
    expiry:['Payment expiry','付款交易过期高度','결제 만료 높이'],
    waiting:['Wait for the required confirmations and sync the wallet that made this reservation.',
      '请等待锁单达到所需确认数，并同步原钱包。','필요한 승인 수를 기다리고 예약한 지갑을 동기화하세요.'],
    late:['Payment window closed. Sync to check the order. Do not send funds directly.',
      '已过可付款窗口。请同步查看订单状态，切勿直接转账。','결제 기한이 지났습니다. 동기화하여 주문을 확인하세요. 직접 송금하지 마세요.'],
    real:['Confirm mainnet payment','确认支付主网 ZMR','메인넷 결제 확인'],
    settling:['Check wallet history and sync until the order settles or expires. Do not pay again.',
      '请核对钱包历史并继续同步，等待订单交割或到期。切勿重复付款。','주문이 처리되거나 만료될 때까지 지갑 내역을 확인하고 동기화하세요. 중복 결제하지 마세요.'],
    funding:['The original V2 funding note is unavailable. Sync the wallet that reserved the order. A note already spent in an older wallet cannot be restored. Never pay the seller directly.',
      '原锁单资金票据不可用。请同步锁单时使用的钱包。旧版钱包已花费的票据无法恢复。切勿直接向卖家转账。',
      'V2 예약에 연결된 원래 노트를 사용할 수 없습니다. 예약한 지갑을 동기화하세요. 구버전 지갑에서 이미 사용한 노트는 복구할 수 없습니다. 판매자에게 직접 송금하지 마세요.'],
    noNote:['No Orchard note is available for a new reservation. Sync your wallet and check its available balance. Protected notes cannot be reused.',
      '没有可用于新锁单的 Orchard 资金票据。请同步钱包并核对可用余额。受保护的票据不能重复锁单。',
      '새 예약에 사용할 수 있는 Orchard 노트가 없습니다. 지갑을 동기화하고 사용 가능 잔액을 확인하세요. 보호 중인 노트는 다시 예약할 수 없습니다.'],
    terms:['Only the avatar and its mint ID transfer. Credit, level and mail stay with the original account.',
      '只转移头像和铸造编号。信用、等级和邮箱不随交易转移。',
      '아바타와 발행 ID만 이전합니다. 신용, 레벨, 메일은 원래 계정에 남습니다.'],
    sync:['Sync Z identity history to enable orders.','同步完整的 Z 身份历史后可操作挂单。','주문하려면 Z 신원 기록을 동기화하세요.'],
    pending:['A Z action is awaiting inclusion. Sync before continuing.','有一项 Z 身份操作正在等候上链，同步后再继续。','Z 작업이 블록 포함 대기 중입니다. 동기화 후 계속하세요.'],
    refresh:['Refresh','刷新','새로 고침'], all:['Listings','市场挂单','판매 목록'], mine:['My assets','我的资产','내 자산'],
    buying:['My requests','我的求购','내 구매 요청'],empty:['No listings yet.','暂时没有挂单。','등록된 판매가 없습니다.'],
    noAssets:['Mint a Z identity to list it.','铸造 Z 身份后可在这里挂单。','Z 신원을 발행하면 등록할 수 있습니다.'],
    none:['No active requests.','暂无进行中的求购。','진행 중인 구매 요청이 없습니다.'],
    asset:['Mint ID','铸造编号','발행 ID'],seller:['Seller','卖家','판매자'],buyer:['Buyer','买家','구매자'],
    ask:['List for sale','挂单出售','판매 등록'],price:['Price · ZMR','价格 · ZMR','가격 · ZMR'],
    unlisted:['Unlisted','未挂单','미등록'],listed:['Listed','在售','판매 중'],reserved:['Reserved','已锁单','예약됨'],
    address:['Receiving address','收款地址','수신 주소'],order:['Reservation ID','锁单编号','예약 ID'],
    min:['Enter 0.00000054–21000000 ZMR with up to 8 decimals.','输入 0.00000054 至 21000000 ZMR，最多 8 位小数。','0.00000054~21000000 ZMR, 소수점 이하 8자리까지 입력하세요.'],
    show:['Details','查看详情','상세 정보'],back:['Back','返回','돌아가기'],more:['Show more','显示更多','더 보기'],
    public:['I agree to permanently publish my receiving address and price with this identity.',
      '我同意将收款地址和售价与此身份一起永久公开。','이 신원과 함께 수신 주소 및 판매가를 영구 공개하는 데 동의합니다.'],
    review:['Review listing and fee','预览挂单及手续费','등록 및 수수료 검토'],
    cancelAsk:['Cancel listing','撤销挂单','등록 취소'],cancelBid:['Withdraw request','撤销求购','구매 요청 철회'],
    pay:['Review payment','预览付款','결제 검토'],wait:['Wait for two lock confirmations, then sync.','锁单达到 2 次确认后请同步。','예약이 2회 확인되면 동기화하세요.'],
    check:['Check payment','核实收款','입금 확인'],missing:['No matching payment with two confirmations. Sync both wallet and community.','尚未找到有 2 次确认的匹配收款，请同步钱包与社区。','2회 확인된 일치하는 입금이 없습니다. 지갑과 커뮤니티를 동기화하세요.'],
    received:['The wallet matched the amount and order memo with at least two confirmations.','钱包已核对金额和订单备注，收款已达到 2 次确认。','지갑이 금액과 주문 메모를 확인했으며 2회 이상 승인되었습니다.'],
    delivery:['I checked the buyer and agree to transfer ownership permanently.','我已核对买家，同意永久转移该头像所有权。','구매자를 확인했으며 아바타 소유권을 영구 양도하는 데 동의합니다.'],
    fill:['Review transfer and fee','预览交割及手续费','양도 및 수수료 검토'],
    unpaid:['I have not paid or signed a payment for this order on any device.','我确认从未在任何设备上为此单付款或签署付款交易。','어떤 기기에서도 이 주문을 결제하거나 결제에 서명하지 않았습니다.'],
    release:['Release unpaid order','解除未付款锁单','미결제 예약 해제'],
    fee:['Network fee','网络手续费','네트워크 수수료'],total:['Total debit','合计扣款','총 결제액'],memo:['Order memo','订单备注','주문 메모'],
    network:['Network','网络','네트워크'],tx:['Transaction ID','交易编号','거래 ID'],
    risk:['Payment is irreversible. There is no escrow or automatic delivery. The seller may never transfer this avatar. Never pay twice, even on another device.',
      '付款不可撤回，没有托管或自动交割。卖家可能不交付头像。即使换设备也不要重复付款。',
      '결제는 되돌릴 수 없으며 에스크로나 자동 양도가 없습니다. 판매자가 아바타를 넘기지 않을 수 있습니다. 기기를 바꿔도 중복 결제하지 마세요.'],
    consent:['I checked the full address, order and total. I accept this risk and have not already paid.',
      '我已核对完整地址、订单和总额，了解风险，并确认此前没有付款。','전체 주소, 주문, 총액을 확인했습니다. 위험을 이해하며 이전에 결제하지 않았습니다.'],
    confirm:['Confirm test payment','确认支付测试币','테스트 코인 결제 확인'],cancel:['Cancel','取消','취소'],
    sent:['Broadcast submitted. Wait for the seller to verify and transfer. Do not pay again.',
      '交易已广播，等待卖家核实收款并交割。请勿重复付款。','거래가 전송되었습니다. 판매자의 확인과 양도를 기다리세요. 다시 결제하지 마세요.'],
    paid:['Payment recorded. Check wallet history and wait for delivery. Do not pay again.',
      '此笔付款已有记录。请核对钱包历史，等待卖家交割，切勿重复支付。','이미 결제 기록이 있습니다. 지갑 내역을 확인하고 양도를 기다리세요. 다시 결제하지 마세요.'],
    unknown:['Payment status uncertain. Check wallet history. Do not resend.','付款结果待核实。请检查钱包历史，切勿重发。','결제 결과가 불확실합니다. 지갑 내역을 확인하고 다시 보내지 마세요.'],
    stale:['Details have changed or are invalid. Sync and review again.','订单信息已变化或无效，请同步后重新核对。','정보가 변경되었거나 잘못되었습니다. 동기화 후 다시 확인하세요.'],
    busy:['Working…','处理中…','처리 중…']
  };
  const errors={
    'Z identity changed. Sync and review again.':'stale',
    'Sync Z identity history first':'sync',
    'Payment already submitted. Check wallet history.':'paid',
    'No matching confirmed Z payment':'missing',
    'Wait for pending Z actions to settle':'pending',
    'Z trades are test-network only':'main',
    'Split Orchard funds before reserving':'splitInfo',
    'Atomic funding note unavailable':'funding',
    'Atomic order expires too soon':'late',
    'Enable atomic orders for this session first':'off',
    'Check wallet history before another split':'selfSent',
    'Atomic trading not enabled':'off',
    'Atomic order is not payable':'stale',
    'Atomic funding unavailable':'funding',
    'Atomic reservation expired':'late'
  };
  const t=k=>{
    if (Object.hasOwn(errors,k)) k=errors[k];
    return Object.hasOwn(words,k) ? root.ZID.T(...words[k]) : root.ZecI18n.display(k);
  };
  const el=(tag,c,...children)=>{
    const node=document.createElement(tag);
    node.className='zmk-'+c;
    node.append(...children);
    return node;
  };
  const ipc=(op,fields)=>root.api('community',{req:{op,...fields}});
  const short=k=>'#'+k.slice(0,8).toUpperCase();
  const policy=(s,o)=>(o ? o.depth : s.zid.atomic.depth)+' / '+s.zid.atomic.window;
  const sellerSuffix=net=>net==='mainnet'?'|6':'';
  // Re-read the chain preview rather than relying on the previous form state.
  function publication(s,e) {
    const a=s.zid?.registry?.assets?.[e.target],o=a?.offer;
    const fields=e.text.split('|'),hold=e.kind==='zhold2',fresh=e.kind==='zlist2';
    const stale=()=>{throw new Error(t('stale'));};
    if(!a || a.id!==e.target || !id(a.id) || !ready(s) || !enabledV2(s)) stale();
    if(hold) {
      if(!reservable(s,a) || fields.length!==2 || fields[0]!==o.id || !id(fields[1])) stale();
    } else if(a.owner!==s.me || (fresh ? o || e.text!==fields.slice(0,2).join('|')+sellerSuffix(s.network) :
      e.kind!=='zupgrade' || !listed(s,a) || !legacy(o) || o.lock || o.bids?.length!==0 ||
      o.id+sellerSuffix(s.network)!==e.text)) stale();
    const [price,recipient]=fresh?fields:[o.price,o.address];
    if(!money(price) || !address(recipient,s.network)) stale();
    const rows=[['asset',a.id],['seller',a.owner],['price',format(price)],['address',recipient],['policy',policy(s,hold?o:null)]];
    if(o) rows.push(['listing',o.id]);
    if(hold) rows.push(['buyer',s.me],['marker',fields[1]]);
    const warnings=hold?['reserveInfo','protection','older']:['sellerInfo'];
    if(s.network==='mainnet') warnings.push(hold && o.depth===21?'originalDepth':'sixInfo');
    return {rows:rows.map(([k,v])=>[t(k),v]),
      warnings:[...warnings,'automatic','disclosure','terms'].map(t)};
  }
  function mount(container,{snapshot:s,publish,refresh,profileName,focus}) {
    const reg=s.zid?.registry||{}, me=s.me, net=s.network, isTest=testNet(net);
    const validNet=isTest || net==='mainnet';
    const enabled=validNet && ready(s);
    const atomic=enabledV2(s);
    let live=s,current;
    const fresh=a=>{
      const next=live.zid?.registry?.assets?.[a.id];
      return ready(live) && live.network===net && live.me===me && enabledV2(live)===atomic &&
        next?.owner===a.owner && JSON.stringify(next.offer)===JSON.stringify(a.offer);
    };
    const all=Object.values(reg.assets||{}).filter(a=>id(a?.id) && id(a.owner) && root.ZPixel.valid(a.pixels));
    const mine=all.filter(a=>a.owner===me);
    const ownBid=o=>(o?.bids||[]).find(b=>b.buyer===me);
    const orders=all.filter(a=>a.offer).sort((a,b)=>b.height-a.height);
    const lists={all:orders,mine,buying:orders.filter(a=>a.offer.buyer===me || ownBid(a.offer))};
    const shell=el('section','market'), mountPoint=el('div','chart'), tabs=el('div','tabs');
    const panel=el('div','panel'), notice=el('div','notice');
    notice.setAttribute('role','status');
    notice.hidden=true;
    let tab=mine.some(a=>a.id===focus)?'mine':'all',limit=12,busy=false,closed=false,payment;
    const active=()=>!closed && shell.isConnected;
    const parent=el('div','orders',tabs,panel,notice);
    const warning=el('div','policy',el('strong','network',String(net).toUpperCase()),
      el('div','terms',el('div','warn',t(isTest?'test':'main')),el('div','sub',t('terms'))));
    shell.append(mountPoint,warning,parent);
    container.replaceChildren(shell);
    const trades=(reg.trades||[]).map(row=>({...row,pixels:reg.assets?.[row.asset]?.pixels}));
    const chart=root.ZChart.mount(mountPoint,trades,{network:net});

    function notify(message='') {
      notice.textContent=message;
      notice.hidden=!message;
      if(message && message!==t('busy')) notice.scrollIntoView({block:'nearest'});
    }
    function button(label,run,cls='btn') {
      const b=el('button',cls,t(label));
      b.type='button';
      b.addEventListener('click',async()=>{
        if(busy || !active() || b.disabled) return;
        busy=true;
        parent.setAttribute('aria-busy','true');
        notify(t('busy'));
        try {
          await run();
          if(active() && notice.textContent===t('busy')) notify();
        } catch(e) {
          if(active()) notify(t(e?.message||'stale'));
        } finally {
          busy=false;
          parent.removeAttribute('aria-busy');
        }
      });
      return b;
    }
    function sign(kind,a,text) {
      if (!enabled || !active() || !fresh(a)) throw new Error('stale');
      if(['zlist2','zhold2','zupgrade'].includes(kind)) publication(live,{kind,target:a.id,text});
      else if(kind!=='zdrop' && !(kind==='zask' && !atomic) && !(kind==='zfill' && isTest)) throw new Error('stale');
      return publish(kind,a.id,text);
    }
    const pair=(k,value)=>el('div','pair',el('span','label',t(k)),el('code','value',value));
    const check=(message,btn)=>{
      const box=el('input','check');
      box.type='checkbox';
      btn.disabled=true;
      box.addEventListener('change',()=>{btn.disabled=!box.checked;});
      return el('label','agree',box,t(message));
    };
    function title(a) {
      const name=el('div','name',root.ZPixel.avatar(a.pixels,48),
        el('div','line',el('strong','title',short(a.id)),
          el('span','sub',String(profileName?.(a.owner)||short(a.owner)).slice(0,52))));
      const o=a.offer;
      if(o) name.append(el('span',o.atomic?'version':'legacy',t(o.atomic?'v2':o.lock?'manual':'v1')));
      return name;
    }
    function details(a) {
      const o=a.offer;
      const box=el('div','detail',title(a),pair('asset',a.id),pair('seller',a.owner));
      if(o) {
        box.append(pair('listing',o.id),pair('price',format(o.price)),pair('address',o.address));
        if(o.atomic===true && validDepth(s,o)) {
          box.append(pair('policy',policy(s,o)));
          if(net==='mainnet') {
            box.append(el('div','sub',t(o.depth===21?'originalDepth':'sixInfo')));
            if(o.depth===21 && a.owner===me && !o.lock) box.append(el('div','sub',t('relist')));
          }
        }
        if(o.lock) box.append(pair('order',o.lock),pair('buyer',o.buyer));
        if(o.atomic===true && o.lock && o.buyer===me) box.append(protection());
      }
      return box;
    }
    function protection() {
      return el('div','protection',el('div','sub',t('protection')),el('div','warn',t('older')));
    }
    function showPanel(...nodes) {
      panel.replaceChildren(...nodes);
      panel.scrollIntoView({block:'nearest'});
    }
    async function changeMode(approved) {
      if(!available(live) || live.me!==me || live.network!==net || enabledV2(live)===approved) throw new Error('stale');
      const result=await ipc('z_enable_atomic',{approved});
      if(result?.enabled!==approved) throw new Error('stale');
      if(active()) await refresh();
    }
    function optIn() {
      current=null;
      const accept=button('optIn',()=>changeMode(true),'primary');
      showPanel(el('div','detail',el('strong','title',t('v2')+' · '+net.toUpperCase()),
        el('div','warn',t(isTest?'test':'main')),el('div','sub',t('automatic')),
        pair('newPolicy',policy(s)),el('div','sub',t('reserveInfo')),protection(),el('div','sub',t('sellerInfo')),
        el('div','warn',t('disclosure')),el('div','warn',t('caution')),
        check('acknowledge',accept),el('div','actions',button('cancel',list),accept)));
    }
    function session() {
      const banner=el('div','session',el('div','line',el('strong','title',t('v2')),
        el('span','sub',atomic?t('newPolicy')+' · '+policy(s):t('off'))));
      if(available(s) && net!=='regtest') banner.append(atomic
        ?button('disable',()=>changeMode(false)):button('enable',optIn));
      return banner;
    }
    function list() {
      current=null;
      tabs.replaceChildren();
      for(const name of ['all','mine','buying']) {
        const b=button(name,()=>{tab=name;limit=12;list();},'tab');
        b.append(el('span','count',String(lists[name].length)));
        b.setAttribute('aria-pressed',String(tab===name));
        tabs.append(b);
      }
      tabs.append(button('refresh',refresh,'refresh'));
      panel.replaceChildren(session());
      if(!enabled) panel.append(el('div','warn',t(pending(s)?'pending':'sync')));
      if(!lists[tab].length) panel.append(el('div','empty',t(({all:'empty',mine:'noAssets',buying:'none'})[tab])));
      const grid=el('div','grid');
      for(const a of lists[tab].slice(0,limit)) {
        const o=a.offer;
        const card=el('div','card',title(a),el('div','bottom',
          el('div','line',el('span','sub',t(!o?'unlisted':o.lock?'reserved':'listed')),
            el('strong','amount',o?format(o.price):'—'))));
        const action=button(o?'show':'ask',()=>open(a),o?'btn':'primary');
        action.disabled=!o && !enabled;
        card.lastChild.append(action);
        grid.append(card);
      }
      panel.append(grid);
      if(lists[tab].length>limit) panel.append(button('more',()=>{limit+=12;list();}));
    }
    async function open(a) {
      current=a;
      const o=a.offer, box=details(a);
      showPanel(button('back',list),box);
      if(!enabled) {box.append(el('div','warn',t(pending(s)?'pending':'sync')));return;}
      if(!fresh(a)) throw new Error('stale');
      if(!o && a.owner===me) {
        const addr=(await root.api('receive_unified_address'))?.addr;
        if(!active() || !fresh(a)) return;
        if(!address(addr,net)) throw new Error('stale');
        const field=el('input','price');
        field.type='text';field.inputMode='decimal';field.maxLength=17;
        field.placeholder='0.00000000';field.autocomplete='off';
        const submit=button('review',()=>{
          const price=priceOf(field.value);
          if(!price) throw new Error('min');
          return sign(atomic?'zlist2':'zask',a,price+'|'+addr+(atomic?sellerSuffix(net):''));
        },'primary');
        if(atomic) box.append(el('strong','title',t('v2')),el('div','sub',t('sellerInfo')),pair('policy',policy(s)));
        else box.append(session());
        box.append(pair('address',addr),el('label','input',t('price'),field),
          el('div','sub',t('min')),check(atomic?'authorize':'public',submit),submit);
        return;
      }
      if(!listed(s,a) || (!legacy(o) && o.atomic!==true)) throw new Error('stale');
      if(!o.lock) {
        if(a.owner===me) {
          box.append(button('cancelAsk',()=>sign('zdrop',a,o.id)));
          if(o.atomic) box.append(el('div','sub',t('sellerInfo')));
          else if(o.bids?.length!==0) box.append(el('div','sub',t('bidsPending')));
          else if(atomic) {
            const upgrade=button('upgrade',()=>sign('zupgrade',a,o.id+sellerSuffix(net)),'primary');
            box.append(el('strong','title',t('v2')),pair('policy',policy(s)),el('div','warn',t('sellerInfo')),
              check('authorize',upgrade),upgrade);
          } else box.append(session());
        } else if(o.atomic) {
          box.append(el('div','sub',t('automatic')));
          if(!atomic) box.append(session());
          else if(activeReservation(live)) box.append(el('div','warn',t('oneOrder')));
          else if(reservable(live,a)) {
            box.append(steps(0),el('div','warn',t('reserveInfo')),
              protection(),el('div','sub',t('disclosure')),button('start',()=>prepare(a,box),'primary'));
          }
        } else if(isTest) {
          const bid=ownBid(o);
          if(id(bid?.id)) box.append(button('cancelBid',()=>sign('zdrop',a,bid.id)));
        }
        return;
      }
      if(!id(o.lock) || !id(o.buyer)) return;
      if(o.atomic) {locked(a,box);return;}
      if(!isTest) return;
      const request={asset:a.id,order:o.lock};
      if(a.owner===me) {
        if(!mature(live,o)) {box.append(el('div','sub',t('wait')));return;}
        box.append(button('check',async()=>{
          const result=await ipc('z_receipt',request);
          if(!active()) return;
          if(result?.received!==true) throw new Error('missing');
          const transfer=button('fill',()=>sign('zfill',a,o.lock),'primary');
          box.lastChild.remove();
          box.append(el('div','sub',t('received')),check('delivery',transfer),transfer);
        },'primary'));
      } else if(o.buyer===me) {
        if(attempted(live,o)) {box.append(el('div','warn',t('paid')));return;}
        if(paymentAllowed(live,a)) box.append(button('pay',()=>review(a),'primary'));
        else box.append(el('div','sub',t('wait')));
        const release=button('release',()=>sign('zdrop',a,o.lock));
        box.append(check('unpaid',release),release);
      }
    }
    function steps(index) {
      const line=el('ol','steps');
      for(const [i,k] of ['reserve','waitDepth','settle'].entries()) {
        const p=el('li','step',el('span','num',String(i+1)),t(k));
        if(i===index) p.setAttribute('aria-current','step');
        if(i<index) p.classList.add('zmk-done');
        line.append(p);
      }
      return line;
    }
    async function prepare(a,box) {
      if(!fresh(a) || !reservable(live,a)) throw new Error('stale');
      let r;
      try {r=await ipc('z_marker',{asset:a.id,listing:a.offer.id});}
      catch(e) {
        if(errors[e?.message]==='funding') throw new Error('noNote');
        throw e;
      }
      if(!active() || !fresh(a) || !reservable(live,a)) throw new Error('stale');
      if(r?.split===true) {
        box.lastChild.remove();
        if(splits.has(splitKey(live,a))) box.append(el('div','warn',t('selfSent')));
        else box.append(el('div','warn',t('splitInfo')),button('split',()=>review(a,true),'primary'));
      } else if(r?.split===false && id(r.marker)) {
        box.lastChild.remove();
        box.append(pair('marker',r.marker),button('hold',()=>sign('zhold2',a,a.offer.id+'|'+r.marker),'primary'));
      } else throw new Error('stale');
    }
    function locked(a,box) {
      const o=a.offer;
      if(!windowValid(o) || !height(live.chain_tip) || live.chain_tip<o.locked_at) throw new Error('stale');
      const tip=live.chain_tip, waiting=tip<o.pay_from, late=tip>o.pay_until;
      box.append(steps(waiting?1:2),pair('height',String(tip)),
        pair('waitDepth',(tip-o.locked_at+1)+' / '+(o.pay_from-o.locked_at+1)),
        pair('window',o.pay_from+' – '+o.pay_until),pair('deadline',String(o.deadline)),
        el('div','sub',t('automatic')),el('div','sub',t('sellerInfo')));
      if(o.buyer!==me) return;
      if(attempted(live,o)) {box.append(el('div','warn',t('settling')));return;}
      if(late) {box.append(el('div','warn',t('late')));return;}
      if(waiting) box.append(el('div','warn',t('waiting')));
      if(!atomic) box.append(session());
      else if(paymentAllowed(live,a)) box.append(el('div','warn',t('disclosure')),button('pay',()=>review(a),'primary'));
    }
    async function review(a,split=false) {
      const own=split ? (await root.api('receive_unified_address'))?.addr : undefined;
      if(!active() || !fresh(a) || (split && !address(own,net))) throw new Error('stale');
      const flow=payment=new Payment(ipc,live,a,own);
      let quote;
      try { quote=await flow.preview(); }
      catch(e) {
        if(!split && active() && fresh(a) && a.offer.atomic && errors[e?.message]==='funding') {
          current=null;
          const warning=el('div','warn',t('funding'));
          const box=details(a);
          box.append(warning,button('refresh',refresh));
          showPanel(button('back',list),box);
          warning.scrollIntoView({block:'nearest'});
          return;
        }
        throw e;
      }
      if(!active() || !fresh(a)) {await flow.cancel();return;}
      tabs.hidden=true;
      const box=split ? el('div','detail',title(a),pair('asset',a.id),pair('listing',a.offer.id)) : details(a);
      const cancel=button('cancel',async()=>{
        try {await flow.cancel();} finally {if(active()){tabs.hidden=false; list();}}
      });
      const confirm=button(split?'selfConfirm':isTest?'confirm':'real',async()=>{
        confirm.disabled=cancel.disabled=true;
        let txid,fundingError=false;
        try {
          if(!fresh(a)) {await flow.cancel();throw new Error('stale');}
          txid=await flow.confirm(true);
        } catch(e) {
          if(flow.phase!=='sending') {
            box.replaceChildren(el('div','warn',t('stale')),button('refresh',refresh));
            return;
          }
          // A failed response can still mean the wallet broadcast. Never retry.
          fundingError=!split && errors[e?.message]==='funding';
        }
        if(!active()) return;
        current=null;
        box.replaceChildren(el('strong','warn',t(!txid?'unknown':split?'selfSent':quote.atomic?'settling':'sent')));
        if(fundingError) box.append(el('div','warn',t('funding')));
        if(txid) box.append(pair('tx',txid));
        box.append(button('refresh',refresh));
      },'primary');
      box.prepend(pair('network',net.toUpperCase()));
      if(split) box.append(pair('self',own),pair('selfValue',format(quote.price)));
      else {
        box.append(pair('memo',quote.atomic?quote.memo:'ZID1:'+quote.order));
        if(quote.atomic) box.append(pair('deadline',String(quote.deadline)),pair('expiry',String(quote.expiry)),
          el('div','sub',t('automatic')));
      }
      box.append(pair('fee',format(quote.fee)));
      if(!split) box.append(pair('total',format(BigInt(quote.price)+BigInt(quote.fee))));
      if(!isTest) box.append(el('div','warn',t('main')));
      box.append(el('div','warn',t(split?'splitInfo':quote.atomic?'disclosure':'risk')),
        check(split?'selfCheck':'consent',confirm),el('div','actions',cancel,confirm));
      showPanel(box);
      box.scrollIntoView({block:'start'});
    }
    function update(next) {
      const previous=live;
      live=next;
      if(!active() || !current || payment?.phase==='sending') return;
      const reviewing=['loading','review'].includes(payment?.phase);
      if(reviewing) payment.s=next;
      if(!fresh(current) || (reviewing && (!payment.allowed() ||
        (payment.quote && !matches(payment.quote,next,current,payment.splitTo))))) {
        payment?.cancel().catch(()=>{});
        current=null;
        tabs.hidden=false;
        showPanel(el('div','warn',t('stale')),button('refresh',refresh));
      } else if(!busy && !reviewing && current.offer?.atomic && current.offer.lock &&
        (next.chain_tip!==previous.chain_tip || attempted(next,current.offer)!==attempted(previous,current.offer))) {
        const box=details(current);
        try {locked(current,box);} catch(_){box.append(el('div','warn',t('stale')));}
        panel.replaceChildren(button('back',list),box);
      }
    }
    function destroy() {
      if(closed) return;
      closed=true;
      root.removeEventListener('pagehide',destroy);
      root.removeEventListener('zecmail-session-unavailable',destroy);
      payment?.cancel().catch(()=>{});
      chart.destroy();
      shell.remove();
    }
    root.addEventListener('pagehide',destroy);
    root.addEventListener('zecmail-session-unavailable',destroy);
    list();
    const selected=mine.find(a=>a.id===focus);
    if(selected && enabled) {
      busy=true;
      open(selected).catch(e=>{if(active())notify(t(e.message));}).finally(()=>{busy=false;});
      requestAnimationFrame(()=>{if(active()) panel.scrollIntoView({block:'start'});});
    }
    return {destroy,update};
  }
  root.ZMarket=Object.freeze({mount,publication});
})(typeof window==='object'?window:globalThis);
