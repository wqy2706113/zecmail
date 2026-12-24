/* Network feedback uses the wallet worker's local view, never a second RPC endpoint.
 * A completed community scan is distinct from a reachable wallet node. */
window.communityNetwork = function (helpers) {
  'use strict';
  const {el, button, icon, dialog, settings}=helpers;
  const {t,locale} = window.ZecI18n;
  const $ = id => document.getElementById(id);
  const number = new Intl.NumberFormat(locale());
  const clock = new Intl.DateTimeFormat(locale(),{hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false});
  const valid = n => Number.isSafeInteger(n) && n >= 0;
  const fmt = n => valid(n) ? number.format(n) : '—';
  let snapshot, node, ui, busy = false, closed = false, lastCheck = 0, lastError = '', chartKey = '', timer;
  let retrying = false;
  const motion = matchMedia('(prefers-reduced-motion: reduce)');
  const peerExplanation = t('Peer connections reported by your wallet node. A dash means the node did not report this number.');
  const detail = (name,text) => el('div','row',el('span','muted',t(name)),el('strong','block-value',text));
  let info;
  function value(id,text) {
    const box=$(id);
    if (box.textContent === text) return;
    const changed = box.textContent && box.textContent !== '—';
    box.textContent=text;
    if (changed && !motion.matches && box.tagName === 'STRONG' && text!=='—') {
      box.animate([{transform:'translateY(3px)',color:'#ff8638'},{transform:'none'}],{duration:550,easing:'ease-out'});
    }
  }
  function showBlock(block) {
    dialog(t('Block #')+fmt(block.height),el('section','fields block-details',
      detail('Network', snapshot.network.toUpperCase()),
      detail('Block time',new Date(block.time*1000).toLocaleString(locale())),
      detail('Transactions',fmt(block.txs)),
      el('div','hash',el('small','muted',t('Block hash')),el('code','public-key',block.hash))));
  }
  function drawBlocks() {
    const blocks = (snapshot.chain_blocks || []).slice(0,12).filter(b=>valid(b.height)&&valid(b.txs)&&valid(b.time));
    const box = $('blocks');
    box.hidden = !snapshot.chain;
    if (box.hidden) return;
    const key = blocks.map(b=>b.hash).join('.') || '-';
    if (chartKey === key) return;
    chartKey=key;
    const title = el('h3','',icon('activity'),t('Block activity'));
    const head = el('header','row',title);
    box.replaceChildren(head);
    if (!blocks.length) {
      box.append(el('p','muted',t('Waiting for verified blocks')));
      return;
    }
    head.append(el('small','group-count',fmt(blocks.length)+' '+t('blocks')));
    const bars = el('div','block-chart');
    const biggest = Math.max(1,...blocks.map(b=>b.txs));
    const label = b => '#'+fmt(b.height)+' · '+clock.format(b.time*1000)+' · '+fmt(b.txs)+' '+t('tx');
    const rows = el('div','block-rows');
    const caption = el('div','chart-info');
    const describe = b => {
      caption.replaceChildren(el('span','',t('Block #')+fmt(b.height)),
        el('strong','',fmt(b.txs)+' '+t('tx')));
    };
    describe(blocks[0]);
    for (const b of [...blocks].reverse()) {
      const bar = button('',()=>showBlock(b),'block-bar');
      bar.title = label(b);
      bar.setAttribute('aria-label',label(b));
      const ns = 'http://www.w3.org/2000/svg';
      const plot = document.createElementNS(ns,'svg');
      plot.setAttribute('viewBox','0 0 14 64');
      plot.setAttribute('preserveAspectRatio','none');
      const rect = document.createElementNS(ns,'rect');
      const height = Math.round(60*b.txs/biggest);
      for (const [attr,val] of Object.entries({x:1,y:64-height,width:12,height,rx:2.4})) rect.setAttribute(attr,val);
      plot.append(rect); bar.append(plot);
      for (const event of ['mouseenter','focus']) bar.addEventListener(event,()=>describe(b));
      for (const event of ['mouseleave','blur']) bar.addEventListener(event,()=>describe(blocks[0]));
      bars.append(bar);
    }
    for (const b of blocks.slice(0,3)) {
      const row = button('',()=>showBlock(b),'block-row');
      row.append(icon('cube'),el('span','','#'+fmt(b.height)),el('time','',clock.format(b.time*1000)),
        el('small','',fmt(b.txs)+' '+t('tx')));
      rows.append(row);
    }
    box.append(bars,caption,rows);
  }
  function paint() {
    if (!snapshot || closed) return;
    const {chain, network, chain_height:h, chain_tip:tip, chain_remaining:remaining} = snapshot;
    const panel = $('network-panel');
    const connected = !!node?.available && (!node.network || node.network===network);
    const height = connected && valid(node.height) ? node.height : null;
    const observed = valid(height) ? Math.max(height,chain && valid(tip) ? tip : 0) : null;
    const peers = connected && valid(node.peers) ? node.peers : null;
    const behind = connected && (node.synced===false ||
      (valid(node.network_height) && valid(height) && node.network_height>height));
    const target = behind && valid(node.network_height) ? Math.max(observed||0,node.network_height) : observed;
    const live = chain && h > 0 && !snapshot.chain_limited && !lastError && lastCheck && connected && valid(observed) && valid(h) && valid(tip) && h>=tip && h>=observed && !behind;
    let stage, status, detail;
    if (!chain) {
      stage='local';
      status = t(snapshot.relays.length?'Relays':'Local only');
      detail=snapshot.relays.length ? ui.status || t('Relays')+' · '+snapshot.relays.length : t('Local only · No relays configured');
    } else if (node===undefined) {
      stage='checking'; status=t('Checking node'); detail=t('Waiting for node');
    } else if (!connected || (peers===0 && network!=='regtest')) {
      stage='offline'; status=t(!connected?'Node offline':'Waiting for peers');
      detail=t('Last scanned')+'  '+fmt(h);
    } else if (snapshot.chain_limited) {
      stage='error'; status=t('History incomplete'); detail=t('Community index full');
    } else if (lastError) {
      stage='error'; status=t('Sync failed'); detail=t('Last scanned')+'  '+fmt(h);
    } else if (retrying) {
      stage='retrying'; status=t('Retrying community sync…');
      detail=remaining>0 ? t('Earlier blocks left')+'  '+fmt(remaining) : t('Last scanned')+'  '+fmt(h);
    } else if (!live) {
      stage='syncing'; status=t('Syncing…');
      detail=t('Scanned')+'  '+fmt(h)+' / '+fmt(target);
    } else if (remaining>0) {
      stage='history'; status=t('Loading history');
      detail=t('Earlier blocks left')+'  '+fmt(remaining);
    } else {
      stage='synced'; status=t('Synced');
      detail=t('Last sync')+'  '+clock.format(lastCheck);
    }
    if (panel.dataset.stage!==stage) panel.dataset.stage=stage;
    $('sync').classList.toggle('working',ui.running);
    $('sync').hidden=!(chain||snapshot.relays.length);
    $('sync').disabled=ui.running;
    $('sync').title=t(ui.running?'Syncing…':'Sync now');
    const configureLabel=t(chain||snapshot.relays.length?'Configure':'Set up Zecnero');
    value('configure',configureLabel);
    $('configure').setAttribute('aria-label',configureLabel);
    $('node-detail').classList.toggle('chain-progress',!!chain);
    $('network-error').hidden=!lastError;
    value('network-error',lastError);
    value('node-title',chain?t('Zecnero on-chain'):'Zecnero');
    value('node-state',status);
    $('node-info').setAttribute('aria-label',t('Sync details')+' · '+status);
    value('node-height',fmt(observed));
    value('node-peers',fmt(peers));
    value('pending-label',t(chain?'Unconfirmed':'Pending'));
    value('node-pending',fmt(chain?ui.pending:snapshot.pending));
    value('node-detail',detail);
    const meter=$('scan-progress');
    meter.hidden=!['history','syncing','retrying'].includes(stage);
    if (stage==='history' || (stage==='retrying' && remaining>0)) {
      meter.max=Math.max(1,tip-(snapshot.chain_floor || 1)+1);
      meter.value=Math.max(0,meter.max-remaining);
    } else if (!meter.hidden && target>0 && h<target) {
      meter.max=target;meter.value=h;
    } else meter.removeAttribute('value');
    meter.setAttribute('aria-label',status);
    if (info?.isConnected) renderInfo(status, height, peers, connected ? node.network_height : null);
    drawBlocks();
  }
  function renderInfo(status,height,peers,estimate) {
    info.replaceChildren(
      detail('Network',snapshot.network.toUpperCase()+' · '+status),
      detail('Wallet node height',fmt(height)),
      detail("Node's network estimate",fmt(estimate)),
      detail('Connected peers',fmt(peers))
    );
    if (snapshot.chain) {
      info.append(detail('Community scan height',fmt(snapshot.chain_height)),
        detail('Scanned block range',snapshot.chain_first>0 ?
          fmt(snapshot.chain_first)+' – '+fmt(snapshot.chain_height) : '—'),
        detail('First block to read',fmt(snapshot.chain_floor || 1)),
        detail('Earlier blocks left',fmt(snapshot.chain_remaining)),
        detail('Awaiting inclusion',fmt(ui.pending)),
        detail('Last sync',lastCheck ? new Date(lastCheck).toLocaleString(locale()) : '—'));
    }
    info.append(el('p','muted',peerExplanation+' '+t('The globe is an illustration. No peer locations are collected.')));
  }
  async function refresh() {
    if (busy || document.hidden || closed || !snapshot) return;
    busy=true;
    try {node=await api('mail_network_status');}
    catch (_) {node=null;}
    finally {busy=false;paint();}
  }
  function onVisible() { if (!document.hidden) refresh(); }
  $('peers-label').title = $('node-peers').title = peerExplanation;
  $('node-info').addEventListener('click',()=>{
    info=el('section','fields sync-details');
    dialog(t('Sync details'),info);
    paint();
    refresh();
  });
  $('configure').addEventListener('click',settings);
  $('height-label').prepend(icon('cube'));
  $('peers-label').replaceChildren(icon('peers'),t('Peers'));
  $('pending-label').before(icon('clock'));
  $('search').querySelector('button').append(icon('search'));
  $('sync').append(icon('sync'));
  $('lock').prepend(icon('lock'));
  window.communityGlobe($('network-globe'));
  document.addEventListener('visibilitychange',onVisible);
  window.addEventListener('pagehide',()=>{
    closed=true;clearInterval(timer);document.removeEventListener('visibilitychange',onVisible);
  },{once:true});
  return function update(state, next) {
    if (!snapshot || snapshot.chain!==state.chain || snapshot.network!==state.network) {
      lastCheck=0; lastError=''; retrying=false;
    }
    const justScanned = !!next.outcome;
    snapshot=state;ui=next;
    if (justScanned) {
      lastError=next.outcome==='error' ? next.status : '';
      retrying=next.outcome==='retrying';
      if (next.outcome==='success') lastCheck=Date.now();
    }
    if (!timer) timer=setInterval(refresh,10000);
    $('connection').hidden = $('search').hidden = false;
    paint();
    if (justScanned || !node) refresh();
  };
};
