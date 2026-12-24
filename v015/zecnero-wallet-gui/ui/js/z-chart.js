/* A read-only projection of completed Z identity sales. No wallet IPC or storage.
 * Inputs are per-network, in confirmed order. All amounts stay in atomic units
 * until rendering. Never derive a trade from a listing, a payment or a bid. */
(function (root) {
  'use strict';
  const intervals = {hour: 3600, day: 86400, week: 604800};
  const MAX_MONEY = 2100000000000000n;
  const key = s => typeof s === 'string' && /^[a-zA-Z0-9._:~-]{1,180}$/.test(s);
  const compact = s => s.length > 13 ? s.slice(0, 6) + '…' + s.slice(-4) : s;
  const amount = n => {
    const digits = n.toString().padStart(9, '0');
    return digits.slice(0, -8) + '.' + digits.slice(-8);
  };
  function normalize(input) {
    const seen = new Map();
    for (const t of Array.isArray(input) ? input : []) {
      if (!t || !key(t.id) || !key(t.asset) || !key(t.buyer) || !key(t.seller) ||
          t.buyer === t.seller || t.pending || t.confirmed === false ||
          !Number.isSafeInteger(t.time) || t.time < 1 || t.time > 253402300799 ||
          typeof t.price !== 'string' || !/^[1-9]\d{0,15}$/.test(t.price)) continue;
      const price = BigInt(t.price);
      if (price > MAX_MONEY) continue;
      if (seen.has(t.id)) {
        // A collision with contradictory terms is not a usable observation.
        const old = seen.get(t.id);
        if (old && (old.price !== price || old.time !== t.time || old.asset !== t.asset ||
            old.buyer !== t.buyer || old.seller !== t.seller)) seen.set(t.id, null);
        continue;
      }
      const pixels = typeof t.pixels === 'string' && /^[0-9a-f]{1024}$/.test(t.pixels) ? t.pixels : '';
      seen.set(t.id, {id:t.id, asset:t.asset, seller:t.seller, buyer:t.buyer, price, time:t.time, pixels});
    }
    // Stable sort preserves the ledger order within one timestamp.
    return [...seen.values()].filter(Boolean).sort((a,b) => a.time - b.time);
  }
  function startOf(time, period) {
    const span = intervals[period];
    if (!Number.isInteger(span)) throw new RangeError('Unknown candle period');
    // UTC weeks begin on Monday. 1970-01-05 is the first such boundary.
    const offset = period === 'week' ? 4 * 86400 : 0;
    return Math.floor((time - offset) / span) * span + offset;
  }
  function candles(rows, period) {
    const bars = [];
    for (const {time, price} of rows) {
      const at = startOf(time, period);
      const last = bars.at(-1);
      if (!last || last.at !== at) {
        bars.push({at, open:price, high:price, low:price, close:price, volume:price, count:1});
      } else {
        if (price > last.high) last.high = price;
        if (price < last.low) last.low = price;
        last.close = price;
        last.volume += price;
        last.count++;
      }
    }
    return bars;
  }
  // Keep absolute time spacing. A long gap uses no synthetic flat bars and
  // never allocates an array proportional to the number of empty periods.
  function viewport(bars, span, end, capacity) {
    const last = bars[end].at;
    const floor = last - (capacity - 1) * span;
    let first = end;
    while (first && bars[first - 1].at >= floor) first--;
    const visible = bars.slice(first, end + 1);
    const slots = Math.max(5, (last - visible[0].at) / span + 1);
    const start = last - (slots - 1) * span;
    return {first, end, visible, start, slots};
  }
  const catalog = {
    title:['Z Identity / ZMR','Z 身份 / ZMR','Z 신원 / ZMR'],
    hour:['1H','1 小时','1시간'], day:['1D','日线','일봉'], week:['1W','周线','주봉'],
    period:['Candle interval','K 线周期','캔들 간격'],
    open:['Open','开','시가'], high:['High','高','고가'], low:['Low','低','저가'], close:['Close','收','종가'],
    count:['Trades','笔数','건수'], volume:['Volume','成交额','거래액'], last:['Last sale','最近成交价','최근 체결가'],
    older:['Earlier trades','更早的成交','이전 거래'], latest:['Jump to latest','回到最新','최근 거래로'],
    recent:['Recent sales','最近成交','최근 거래'], asset:['Mint ID','身份编号','발행 ID'],
    time:['Time · UTC','时间 · UTC','시간 · UTC'], price:['Price · ZMR','价格 · ZMR','가격 · ZMR'],
    sales:['Signed by both parties. Local history combines different identities.','按本机收录的双方签名成交汇总，涵盖不同身份。','양측 서명이 있는 여러 신원의 로컬 거래 기록입니다.'],
    empty:['No completed sales in local history','本机尚无已完成的成交','로컬 기록에 완료된 거래가 없습니다'],
    hint:['Candles appear after a sale. Open listings are excluded.','有成交后才会生成 K 线，挂单不计入行情。','체결 후 캔들이 표시됩니다. 미체결 주문은 집계하지 않습니다.'],
    demo:['View sample chart','查看示例走势','예시 차트 보기'],
    sample:['Sample data','模拟数据','예시 데이터'],
    sampleNote:['Offline example only. No actual sales.','仅演示图表，所有数值均为模拟数据。','실제 거래가 없는 오프라인 예시입니다.'],
    exit:['Exit sample','退出示例','예시 닫기'],
    guide:['Price and volume. Use arrow keys to inspect candles. Escape returns to the latest sale.','成交价与成交额。用方向键查看各根 K 线，按 Esc 回到最新成交。','가격과 거래액입니다. 방향키로 이동하고 Esc로 최신 거래에 돌아갑니다.'],
    rise:['Up','涨','상승'], fall:['Down','跌','하락'],
    people:['Seller → buyer','卖方 → 买方','판매자 → 구매자']
  };
  // Deterministic offline examples exist only in an explicitly selected,
  // watermarked view. No sample ever enters the caller's array or its cache.
  function sample() {
    const list = [];
    for (let i=0; i<70*24; i++) {
      const base = 1440000 + 350*i + 126000*Math.sin(i/25) + 122000*Math.cos(i/53) + 47000*Math.sin(i/4);
      const density = 1 + Math.round((1+Math.sin(i/37))*1.6) + (Math.floor(i/24)*17)%3;
      for (let j=0; j<density + i%3; j++) {
        const id = list.length + 1;
        const price = Math.round(base + 46000 * Math.sin(id*4.37) + 33000 * Math.cos(i*2.15));
        list.push({id:'demo-'+id, asset:'DEMO-'+(1000+id), price:BigInt(price),
          time:Date.UTC(2025,0,6)/1000 + i*3600 + 420*j, seller:'A', buyer:'B'});
      }
    }
    return list;
  }
  const stamp = sec => new Date(sec*1000).toISOString().slice(0,16).replace('T',' ');
  const el = (tag, cls, ...children) => {
    const item = document.createElement(tag);
    item.className = 'zmc-' + cls;
    item.append(...children);
    return item;
  };
  const button = (name, action, cls) => {
    const item = el('button',cls,name);
    item.type = 'button';
    item.addEventListener('click',action);
    return item;
  };
  const gold = '#f4be5a', copper = '#ef8768', ivory = '#fce9b9', dim = '#aaa799';
  function tone(c) { return c.close > c.open ? gold : c.close < c.open ? copper : ivory; }
  function mount(container, trades, {network}={}) {
    const lang = root.ZecI18n?.locale?.() || document.documentElement.lang;
    const t = name => catalog[name][/^zh/i.test(lang) ? 1 : /^ko/i.test(lang) ? 2 : 0];
    let data = normalize(trades), period = 'day', demo = false, bars = [], end, focus = -1;
    let graph, canvas, head, values, previous, latest, buttons, observer, points = [], frame = 0;
    let disposed = false, cross = null;
    const shell = el('section','market');
    shell.setAttribute('aria-label',t('title'));
    container.replaceChildren(shell);

    function build() {
      observer?.disconnect();
      cancelAnimationFrame(frame);
      frame = 0;
      points = [];
      graph = null;
      shell.replaceChildren();
      shell.classList.toggle('zmc-demo',demo);
      const rows = demo ? sample() : data;
      const left = el('div','name',el('strong','title',t('title')));
      if (demo) left.append(el('span','sample',t('sample')));
      else if (typeof network === 'string' && /^(?:mainnet|testnet|regtest)$/i.test(network)) {
        left.append(el('span','network',network.toUpperCase()));
      }
      const banner = el('div','top',left);
      shell.append(banner);
      if (!rows.length) {
        const symbol = el('div','empty-icon');
        symbol.setAttribute('aria-hidden','true');
        for (let i=0;i<5;i++) symbol.append(el('i','stick'));
        shell.append(el('div','empty',symbol,el('strong','empty-title',t('empty')),
          el('div','sub',t('hint')),button(t('demo'),()=>{demo=true; build();},'preview')));
        return;
      }
      if (demo) banner.append(button(t('exit'),()=>{demo=false; build();},'preview'));
      const info = el('div','sub',demo ? t('sampleNote') : t('sales'));
      const last = el('div','last',el('span','last-label',t('last')),
        el('strong','price',amount(rows.at(-1).price)),el('span','last-unit','ZMR'));
      const tabs = el('div','intervals');
      tabs.setAttribute('role','group');
      tabs.setAttribute('aria-label',t('period'));
      buttons = {};
      for (const name of Object.keys(intervals)) {
        buttons[name] = button(t(name),()=>{period=name; reset();},'tab');
        tabs.append(buttons[name]);
      }
      shell.append(info,el('div','quotes',last,tabs));
      values = {};
      const stats = el('div','stats');
      for (const name of ['open','high','low','close','count','volume']) {
        values[name] = el('b','number');
        stats.append(el('div','stat',el('span','label',t(name)),values[name]));
      }
      head = el('span','when');
      head.setAttribute('aria-live','polite');
      previous = button('‹',()=>{end=graph.first-1; inspect(end);},'step');
      latest = button('›|',()=>{end=bars.length-1; inspect(-1);},'step');
      for (const [b, label] of [[previous,'older'],[latest,'latest']]) {
        b.disabled = true;
        b.title = t(label);
        b.setAttribute('aria-label',b.title);
      }
      const legend = el('div','legend',el('span','up',t('rise')),el('span','down',t('fall')));
      canvas = el('canvas','canvas');
      canvas.tabIndex = 0;
      canvas.setAttribute('role','img');
      canvas.setAttribute('aria-label',t('guide'));
      shell.append(el('div','plot',el('div','caption',head,legend,previous,latest),stats,canvas));
      const body = el('tbody','body');
      const labels = ['time','asset','price'];
      const table = el('table','list',el('thead','columns',
        el('tr','row',...labels.map(s=>el('th','cell',t(s))))),body);
      for (const item of rows.slice(-6).reverse()) {
        const ref = el('span','mint',compact(item.asset));
        ref.title = item.asset + '\n' + t('people') + '\n' + item.seller + ' → ' + item.buyer;
        const art = el('span','identity',ref);
        if (item.pixels && root.ZPixel?.avatar) art.prepend(root.ZPixel.avatar(item.pixels,20));
        const clock = el('time','clock',stamp(item.time).slice(5));
        clock.title = stamp(item.time)+' UTC';
        clock.dateTime = new Date(item.time*1000).toISOString();
        body.append(el('tr','row',el('td','cell',clock),el('td','cell',art),
          el('td','cell',amount(item.price))));
      }
      shell.append(el('div','recent',el('strong','recent-title',t('recent')),
        el('span','source',demo ? t('sample') : 'UTC')),table);
      function reset() {
        bars = candles(rows,period);
        end = bars.length-1;
        for (const name in buttons) buttons[name].setAttribute('aria-pressed',String(period === name));
        inspect(-1);
      }
      reset();
      observer = new ResizeObserver(request);
      observer.observe(canvas);
      canvas.addEventListener('pointermove',e=>{ if(e.pointerType==='mouse') point(e); });
      canvas.addEventListener('pointerleave',e=>{ if(e.pointerType==='mouse') inspect(-1); });
      canvas.addEventListener('pointerdown',point);
      canvas.addEventListener('pointercancel',()=>inspect(-1));
      canvas.addEventListener('keydown',e=>{
        if (!graph) return;
        const i = focus < 0 ? end : focus;
        const next = {ArrowLeft:i-1, ArrowRight:i+1, Home:0, End:bars.length-1, Escape:-1};
        if (!Object.hasOwn(next,e.key)) return;
        e.preventDefault();
        e.stopPropagation();
        const n = Math.min(bars.length-1,Math.max(0,next[e.key]));
        if (e.key==='Escape') {end=bars.length-1; inspect(-1); return;}
        if (n < graph.first || n > end) end=n;
        inspect(n);
      });
    }
    function point(e) {
      if (!points.length) return;
      const rect=canvas.getBoundingClientRect(), x=e.clientX-rect.left;
      const pin=points.reduce((a,b)=>Math.abs(a.x-x)<Math.abs(b.x-x) ? a : b);
      inspect(pin.index,e.clientY-rect.top);
    }
    function inspect(index,y=null) {
      cross = y;
      focus = index;
      const bar = bars[index<0 ? end : index];
      const time = stamp(bar.at);
      head.textContent = (period==='hour' ? time : time.slice(0,10))+' UTC';
      for (const name in values) {
        values[name].textContent = name==='count' ? String(bar[name]) : amount(bar[name]);
      }
      values.close.dataset.trend = bar.close<bar.open ? 'down' : 'up';
      if (y===null) draw();
      else request();
    }
    function request() {
      if (!frame && !disposed) frame=requestAnimationFrame(()=>{frame=0; draw();});
    }
    function draw() {
      if (disposed || !canvas?.isConnected) return;
      const W=canvas.clientWidth, H=canvas.clientHeight;
      if (W<110 || H<110) return;
      const ratio=Math.min(3,root.devicePixelRatio||1);
      if (canvas.width!==Math.round(W*ratio)) canvas.width=Math.round(W*ratio);
      if (canvas.height!==Math.round(H*ratio)) canvas.height=Math.round(H*ratio);
      const ctx=canvas.getContext('2d');
      ctx.setTransform(canvas.width/W,0,0,canvas.height/H,0,0);
      ctx.clearRect(0,0,W,H);
      ctx.font='11px Consolas, monospace';
      ctx.textBaseline='middle';
      const line=(x,y,x2,y2,color)=>{
        ctx.strokeStyle=color;
        ctx.beginPath();ctx.moveTo(x,y);ctx.lineTo(x2,y2);ctx.stroke();
      };
      const rect=(x,y,w,h,color)=>{ctx.fillStyle=color;ctx.fillRect(x,y,w,h);};
      const label=(s,x,y,align='left',color=dim)=>{
        ctx.fillStyle=color;ctx.textAlign=align;ctx.fillText(s,x,y);
      };
      const span=intervals[period], l=8, top=15, bottom=H-84, base=H-29;
      const range=viewport(bars,span,end,Math.max(6,Math.min(75,Math.floor((W-90)/11))));
      graph=range;
      previous.disabled=!range.first;
      latest.disabled=end===bars.length-1;
      const shown=range.visible;
      const min=Math.min(...shown.map(c=>Number(c.low)));
      const max=Math.max(...shown.map(c=>Number(c.high)));
      const pad=Math.max(2,Math.ceil((max-min)*.13 || max*.04));
      const floor=Math.max(0,min-pad), ceiling=max+pad;
      // The full ZMR supply fits safely in a JS integer. Volume sums may
      // exceed it; only ratios used for bar heights are converted to floats.
      const fmt=n=>amount(BigInt(Math.round(n))).replace(/(\.\d{2,}?)0+$/,'$1');
      const axis=Math.max(64,...shown.map(c=>ctx.measureText(fmt(Number(c.close))).width+14),
        ctx.measureText(fmt(ceiling)).width+14,ctx.measureText(fmt(ceiling-1)).width+14);
      const r=W-axis-3, width=r-l, step=width/(range.slots+1);
      const x=n=>l+step*(1+(n-range.start)/span);
      const y=n=>bottom-(Number(n)-floor)*(bottom-top)/(ceiling-floor);
      const volumeMax=Math.max(...shown.map(c=>Number(c.volume)));
      const chosen=bars[focus>=range.first && focus<=end ? focus : end], yy=y(chosen.close);
      const priceTicks=Math.min(4,ceiling-floor);
      for(let i=0;i<=priceTicks;i++) {
        const level=Math.round(floor+(ceiling-floor)*i/priceTicks);
        const lineY=Math.round(y(level))+.5;
        line(l,lineY,r,lineY,'#2b2924');
        if (Math.abs(lineY-yy)>16) label(fmt(level),W-8,lineY,'right');
      }
      const every=Math.max(1,Math.ceil((period==='hour'?90:67)/step));
      let edge=Infinity;
      for(let i=range.slots-1;i>=0;i-=every) {
        const sec=range.start+span*i, xx=x(sec), mark=stamp(sec);
        const str=period==='hour'? mark.slice(5,13)+'h' : mark.slice(5,10);
        line(Math.round(xx)+.5,top,Math.round(xx)+.5,base,'#211f1c');
        const half=ctx.measureText(str).width/2, center=Math.max(l+half,xx);
        if (center+half+6<edge) {label(str,center,H-12,'center');edge=center-half;}
      }
      line(l,base+.5,r,base+.5,'#36322b');
      label(t('volume'),r+7,base-31);
      label('ZMR',r+7,base-15);
      if (demo) {
        ctx.save();
        ctx.font='bold '+Math.min(34,Math.floor(width/8))+'px system-ui';
        label(t('sample'),l+width/2,(top+bottom)/2,'center','#f6cf7b30');
        ctx.restore();
      }
      const w=Math.min(16,Math.max(2,Math.floor(step*.6)));
      points=shown.map((c,i)=>{
        const cx=Math.round(x(c.at))+.5, color=tone(c);
        const upper=Math.min(y(c.open),y(c.close)), height=Math.max(2,Math.abs(y(c.close)-y(c.open)));
        const bar=Math.max(1,36*Number(c.volume)/volumeMax);
        line(cx,y(c.high),cx,y(c.low),color);
        rect(cx-w/2,upper,w,height,color);
        if (c.close<c.open && height>3 && w>3) rect(cx-w/2+1,upper+1,w-2,height-2,'#211a18');
        rect(cx-w/2,base-bar,w,bar,color+'83');
        return {x:cx,index:i+range.first};
      });
      const pin=points.find(p=>p.index===focus);
      ctx.setLineDash([3,4]);
      line(l,yy,r,yy,tone(chosen)+'96');
      if(pin) {
        line(pin.x,top-5,pin.x,base,'#f7deb78c');
        if(cross!==null && cross>=top && cross<=bottom) line(l,cross,r,cross,'#eae0c089');
      }
      ctx.setLineDash([]);
      rect(r+1,yy-9,axis,18,tone(chosen));
      label(fmt(Number(chosen.close)),W-8,yy,'right','#15130e');
      if(pin) {
        const title=stamp(chosen.at).slice(0,period==='hour'?16:10)+' UTC';
        const box=Math.min(width,ctx.measureText(title).width+12);
        const left=Math.max(l,Math.min(r-box,pin.x-box/2));
        rect(l,H-23,W-l,23,'#101113');
        rect(left,H-23,box,21,'#45341a');
        label(title,left+box/2,H-12,'center',ivory);
      }
    }
    build();
    return {
      update(next) {
        if (disposed) return;
        data=normalize(next);
        if (data.length) demo=false;
        if (!demo) build();
      },
      destroy() {
        disposed=true;
        observer?.disconnect();
        cancelAnimationFrame(frame);
        shell.remove();
        shell.replaceChildren();
        data=[];bars=[];points=[];
      }
    };
  }
  if(typeof module==='object' && module.exports) module.exports={normalize,amount,startOf,candles,viewport,mount};
  else root.ZChart=Object.freeze({mount});
})(typeof window==='object'?window:globalThis);
