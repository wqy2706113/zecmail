/* Community is a separate, explicit signing context. Never read a private
 * address book, wallet secrets or message content here. */
(function () {
  'use strict';
  const $ = id => document.getElementById(id);
  const { t, display, locale } = window.ZecI18n;
  const ipc = (op, fields) => api('community', { req: { op, ...fields } });
  const bytes = str => new TextEncoder().encode(str).length;
  const short = key => key.slice(0, 7) + '…' + key.slice(-5);
  const relayWarning = 'Each relay receives all your signed local and relay history, including deleted posts. Leave URLs empty for local use.';
  const paths = {
    chevron: 'M5 9l7 7 7-7',
    rules: 'M12 2 4 5v6c0 5 4 9 8 11 4-2 8-6 8-11V5ZM8.5 11.5l2.5 2.5 4.5-5',
    heart: 'M12 21 3 12C-2 5 7 0 12 7 17 0 26 5 21 12Z',
    comment: 'M20 12a8 8 0 1 0-15 4l-2 5 6-2a8 8 0 0 0 11-7Z',
    repost: 'M3 10V7h16l-4-4m4 4-4 4M21 14v3H5l4 4m-4-4 4-4',
    save: 'M6 3h12v18l-6-4-6 4Z',
    image: 'M3 4h18v16H3ZM3 16l6-6 6 6 3-3 3 3M16 8h.5',
    bell: 'M3 17c3-2 3-5 3-8a6 6 0 0 1 12 0c0 3 0 6 3 8ZM10 21h4',
    sync: 'M3 11a9 9 0 0 1 15-5l3 3m0-6v6h-6M21 13a9 9 0 0 1-15 5l-3-3m6 0H3v6',
    peers: 'M7 17l4-9m2 0 4 9M8 19h8M15 5a3 3 0 1 1-6 0 3 3 0 0 1 6 0M8 19a3 3 0 1 1-6 0 3 3 0 0 1 6 0M22 19a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
    cube: 'M12 2 3 7v10l9 5 9-5V7L12 2ZM3 7l9 5 9-5M12 12v10M7.5 4.5l9 5',
    search: 'M18 10.5A7.5 7.5 0 1 1 3 10.5a7.5 7.5 0 1 1 15 0ZM16 16l5 5',
    lock: 'M5 10h14v11H5zM8 10V7a4 4 0 1 1 8 0v3M12 15v2',
    wallet: 'M20 8H5a2 2 0 0 1 0-4h13v4M3 6v12a2 2 0 0 0 2 2h15V8m0 4h-4a2 2 0 1 0 0 4h4',
    inbox: 'M3 5h18v14H3zM3 6l9 7 9-7',
    compose: 'M12 5H4v16h16v-8M10 11l9-9 3 3-9 9-4 1 1-4Z',
    users: 'M15 21v-2a5 5 0 0 0-5-5H7a5 5 0 0 0-5 5v2M12.5 7A4 4 0 1 1 4.5 7a4 4 0 0 1 8 0ZM16 3a4 4 0 0 1 0 8M22 21v-2a5 5 0 0 0-4-5',
    network: 'M22 12A10 10 0 1 1 2 12a10 10 0 0 1 20 0ZM2 12h20M12 2c6 6 6 14 0 20-6-6-6-14 0-20Z',
    identity: 'M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0ZM4 21a8 7 0 0 1 16 0',
    settings: 'M10 2h4l.6 2.4 2 .9 2.2-1.1 2.8 3-1.1 2.1.8 2.1.7.2v2.8l-2.2.7-.9 2 1.1 2.1-2.9 2.6-2.2-1.3-2 .5H11l-2-.6-2.2 1.2-2.7-2.8 1.2-2.2-.8-2-2.5-.7v-4l2.4-.6.9-2-1.2-2.1 2.8-2.7 2.1 1.2ZM15.4 12a3.4 3.4 0 1 1-6.8 0 3.4 3.4 0 0 1 6.8 0',
    activity: 'M2 12h5l3-8 4 16 3-8h5',
    flame: 'M13 2c1 5-4 6-3 10-2-1-3-3-3-5-6 7-3 15 5 15 8 0 11-11 1-20Z',
    hash: 'M9 3 6 21M18 3l-3 18M3 9h18M2 15h18',
    check: 'M22 12A10 10 0 1 1 2 12a10 10 0 0 1 20 0M7.5 12l3 3 6-6',
    clock: 'M22 12A10 10 0 1 1 2 12a10 10 0 0 1 20 0M12 6v6l4 2',
    arrow: 'M4 12h16M14 6l6 6-6 6'
  };
  let state, model, mode = 'latest', view = { kind: 'feed' }, limit = 25, stack = [];
  let syncTimer, syncRunning = false, retry = 15000, status = '', mutateBusy = false;
  let observer, queue = [], running = 0;
  const cache = new Map();
  const tabs = {
    latest: 'Latest', oldest: 'Oldest', following: 'Following', recommended: 'Recommended',
    day: 'Hot · 24h', week: 'Hot · 7d'
  };

  function el(tag, cls, ...children) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    node.append(...children);
    return node;
  }
  function icon(name, drawing = paths[name]) {
    if (!drawing) {
      const img = el('img', 'icon');
      img.src = 'assets/icons/' + name + '.svg';
      img.alt = '';
      return img;
    }
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('aria-hidden', 'true');
    const path = document.createElementNS(svg.namespaceURI, 'path');
    path.setAttribute('d', drawing);
    svg.append(path);
    return svg;
  }
  function error(e) {
    if (e.message === 'The wallet is locked.') return go('index.html');
    if (e.message === 'Unlock and verify the wallet first') return go('index.html');
    if (e.message === 'Community locked' && state) return location.reload();
    const target = [...document.querySelectorAll('dialog[open] .modal-error')].pop() || $('message');
    target.hidden = false;
    target.textContent = display(e.message || String(e));
  }
  function handle(node, event, fn) {
    node.addEventListener(event, async e => {
      try { await fn(e); } catch (err) { error(err); }
    });
  }
  function button(label, fn, cls, symbol) {
    const btn = el('button', cls, label);
    btn.type = 'button';
    if (symbol) btn.prepend(icon(symbol));
    handle(btn, 'click', fn);
    return btn;
  }
  function input(value, placeholder, multiline = false) {
    const field = el(multiline ? 'textarea' : 'input');
    field.value = value;
    field.placeholder = t(placeholder);
    field.setAttribute('aria-label', field.placeholder);
    return field;
  }
  function check(label, checked) {
    const box = el('input');
    box.type = 'checkbox';
    box.checked = checked;
    return { box, label: el('label', 'check', box, t(label)) };
  }
  function dialog(label, ...children) {
    const dlg = el('dialog', 'community-modal');
    const close = button('×', () => dlg.close(), 'dismiss');
    close.setAttribute('aria-label', t('Close'));
    dlg.append(el('header', 'row', el('h2', '', label), close),
      ...children, el('p', 'modal-error'));
    dlg.addEventListener('close', () => dlg.remove());
    document.body.append(dlg);
    dlg.showModal();
    return dlg;
  }
  function confirmAction(title, text, label) {
    return new Promise(resolve => {
      const dlg = dialog(t(title), el('p', 'copy', text));
      dlg.append(el('div', 'row end', button(t('Cancel'), () => dlg.close()),
        button(t(label), () => dlg.close('yes'), 'primary')));
      dlg.addEventListener('close', () => resolve(dlg.returnValue === 'yes'));
    });
  }
  // The native build grants this capability. A public treasury address never does.
  const treasuryAdmin = s => s?.network === 'mainnet' && s.treasury_admin === true;
  const treasuryTitle = () => ({'zh-CN':'三取二金库', 'ko-KR':'2/3 금고'}[locale()] || t('2-of-3 treasury'));
  let treasuryLoader, treasuryEpoch = 0;
  function closeTreasury() {
    ++treasuryEpoch;
    window.ZTreasury?.close();
  }
  for (const name of ['zecmail-session-unavailable', 'pagehide', 'zecmail-language-change']) {
    window.addEventListener(name, closeTreasury);
  }
  async function openTreasury(event) {
    if (!event.isTrusted || !treasuryAdmin(state)) return;
    const epoch = treasuryEpoch;
    if (!treasuryLoader) {
      const css = document.createElement('link');
      css.rel = 'stylesheet';
      css.href = 'css/treasury.css';
      const script = document.createElement('script');
      script.src = 'js/treasury.js';
      treasuryLoader = Promise.all([css, script].map(node => new Promise((resolve, reject) => {
        node.onload = () => resolve();
        node.onerror = () => reject(Error(treasuryTitle()));
        document.head.append(node);
      }))).catch(err => {
        css.remove();
        script.remove();
        treasuryLoader = undefined;
        throw err;
      });
    }
    await treasuryLoader;
    if (epoch === treasuryEpoch && treasuryAdmin(state)) window.ZTreasury.open(state.network, ipc);
  }
  function adopt(snapshot) {
    if (state && (state.me !== snapshot.me || state.network !== snapshot.network)) {
      reading = readThrough = undefined;
      ZPromotions.clear();
      closeTreasury();
    } else if (treasuryAdmin(state) && !treasuryAdmin(snapshot)) {
      closeTreasury();
    }
    const story = $('timeline').querySelector('article.reading');
    const bounds = story?.getBoundingClientRect();
    state = snapshot;
    model = CommunityModel.build(state);
    ZID.adopt(state);
    if (!state.personalized && mode === 'recommended') mode = 'latest';
    render();
    // A new event above a story must not move the reader to another paragraph.
    if (bounds && bounds.top < innerHeight && bounds.bottom > 0) {
      const replacement = $('timeline').querySelector('article.reading');
      if (replacement) scrollBy(0, replacement.getBoundingClientRect().top - bounds.top);
    }
  }
  // The review shows the signed payload returned by the wallet. Closing,
  // Escape, an invalid preview or a failed IPC call never approve a send.
  async function publishOnChain(fields) {
    const panel = el('div', 'fields', el('p', 'muted', t('Checking balance and fee…')));
    const dlg = dialog(t('Review on-chain action'), panel);
    const dismiss = dlg.querySelector('.dismiss');
    let quote, sending = false;
    dlg.addEventListener('cancel', e => { if (sending) e.preventDefault(); });
    try {
      quote = await ipc('chain_preview', fields);
      if (!dlg.open) return false;
      const fee = CommunityModel.previewFee(state, fields, quote);
      // Only zero-value public memos belong on this path. Paid pin outputs
      // have a separate review that checks every service and compensation row.
      if (!fee || quote.total !== quote.fee) throw Error(t('Invalid on-chain preview. Nothing was sent.'));
      const e = quote.event;
      const parent = model.byId.get(e.target);
      const action = ZID.label(e.kind) || {
        post: 'Publish', reply: 'Reply', repost: 'Repost', profile: 'Publish profile',
        follow: 'Follow', unfollow: 'Unfollow', reaction: 'Like',
        delete: parent?.kind === 'reaction' ? 'Unlike' : 'Delete'
      }[e.kind];
      const content = el('section', 'chain-content', el('strong', '', t(action)));
      if (e.target) {
        const user = e.kind === 'follow' || e.kind === 'unfollow';
        const post = model.posts.get(parent?.kind === 'reaction' ? parent.target : e.target);
        if (user) content.append(el('span', '', name(e.target)));
        else if (post) content.append(el('span', 'muted', name(post.author) + ' · ' + ZMarkdown.plain(post.text).slice(0, 120)));
        content.append(el('code', 'public-key', t('Target') + ' · ' + e.target));
      }
      if (ZID.label(e.kind)) ZID.review(content, e, quote.parts);
      else if (e.kind === 'post') forum.review(content, e.text);
      else if (e.text) content.append(el('p', 'copy', e.text));
      if (e.profile) {
        for (const [key, label] of Object.entries({
          name: 'Nickname', bio: 'Bio', avatar: 'Avatar', banner: 'Banner', mail: 'Public identity card', tip: 'Public tip address'
        })) {
          if (e.profile[key]) content.append(el('small', '', t(label)), el('p', 'copy', e.profile[key]));
        }
      }
      for (const m of e.media) content.append(el('code', '', 'IPFS · ' + m.cid + '\n' + m.thumb));
      // Z avatars are carried in the signed event. Only attachments and the
      // profile editor's uploaded avatar/banner use external content IDs.
      const usesIPFS = e.media.length > 0 || e.profile?.avatar || e.profile?.banner;
      const warning = el('small', 'warn', t('This action will be public forever. A deletion request cannot erase the on-chain record.'));
      if (usesIPFS) warning.append(' ', t('Images are stored on IPFS. Only their CIDs are recorded on-chain.'));
      const agree = check('I accept permanent publication and the fee.', false);
      const cancel = button(t('Cancel'), () => dlg.close());
      let approve;
      const decision = new Promise(resolve => {
        approve = resolve;
        dlg.addEventListener('close', () => resolve(false), { once: true });
      });
      const pay = button(t('Confirm and broadcast'), () => {
        if (agree.box.checked && !sending && dlg.open) approve(true);
      }, 'primary');
      pay.disabled = true;
      agree.box.addEventListener('change', () => { pay.disabled = !agree.box.checked; });
      panel.replaceChildren(
        el('div', 'row start', el('strong', 'network', 'Zecnero · ' + quote.network),
          el('span', 'muted', t('Memo parts') + ' · ' + quote.parts +
            (Number.isSafeInteger(quote.bytes) && quote.bytes > 0 ? ' · ' + quote.bytes + ' B' : ''))),
        content,
        el('section', 'chain-setting fee-breakdown',
          el('div', 'row', el('span', '', ZFees.network()), el('bdi', '', fee)),
          el('small', 'muted', ZFees.networkNote()),
          el('div', 'row', el('span', '', ZFees.service()), el('bdi', '', ZFees.zero)),
          ZFees.memos(quote),
          el('div', 'row chain-fee', el('span', '', ZFees.total()), el('strong', '', fee))),
        warning,
        el('small', 'muted', t('Your public key links these actions. Publishing a card or tip address can reveal your identity.')),
        agree.label, el('div', 'row end chain-actions', cancel, pay));
      if (quote.network === 'mainnet') panel.insertBefore(
        el('strong', 'warn', t('Mainnet uses real ZMR.')), agree.label);
      if (!await decision || !dlg.open) return false;
      sending = true;
      dismiss.disabled = cancel.disabled = agree.box.disabled = pay.disabled = true;
      pay.textContent = t('Signing and broadcasting…');
      try {
        adopt(await ipc('chain_confirm', { id: quote.id, approved: true }));
        return true;
      } catch (err) {
        if (err.message === 'The wallet is locked.' || err.message === 'Community locked') throw err;
        // A timeout can occur after the pending event was saved. Refresh
        // the local copy even if the node is offline, and never repeat a send.
        try {
          adopt(await ipc('snapshot'));
        } catch (refreshError) {
          if (refreshError.message === 'The wallet is locked.' || refreshError.message === 'Community locked') throw refreshError;
        } finally { schedule(500); }
        if (err.message?.startsWith('The wallet did not answer in time') ||
            err.message?.startsWith('Community broadcast uncertain.')) {
          throw Error(t('Broadcast result uncertain. Check wallet history. Do not send again.'));
        }
        throw err;
      }
    } finally {
      if (dlg.open) dlg.close();
      if (!sending && quote?.id) await ipc('chain_cancel', { id: quote.id });
    }
  }
  async function change(op, fields) {
    if (mutateBusy) throw Error(t('Please wait…'));
    mutateBusy = true;
    try {
      $('message').hidden = true;
      if (op === 'publish' && state.chain) {
        if (!await publishOnChain(fields)) return false;
      } else {
        adopt(await ipc(op, fields));
      }
      if (op === 'configure' || op === 'publish') {
        status = '';
        connection();
        schedule(250);
      }
      return true;
    } finally { mutateBusy = false; }
  }
  const rules = window.communityRules({el, button, dialog, t});
  $('forum-rules').prepend(icon('rules'));
  handle($('forum-rules'), 'click', () => rules.show());
  const forum = window.communityBoards({el, button, icon, t, select: chooseBoard});
  const scope = () => view.board || 'all';
  function chooseBoard(board, fromPost = false) {
    if (view.kind === 'search' && !fromPost) {
      view = { ...view, board, expanded: null };
      limit = 25;
      render();
      return;
    }
    const picker = $('post-board');
    const draft = $('composer').querySelector('textarea').value || $('composer').querySelector('.preview');
    if (board !== 'all' || !draft) {
      picker.value = board === 'all' ? CommunityModel.boards[0] : board;
      picker.dispatchEvent(new Event('change'));
    }
    if (fromPost) mode = 'latest';
    if (view.kind !== 'feed' || fromPost) return navigate({ kind: 'feed', board }, true);
    view = { kind: 'feed', board };
    limit = 25;
    render();
  }
  const updateNetwork = window.communityNetwork({el,button,icon,dialog,settings});
  const ipfs = window.communityIPFS({
    ipc, el, button, icon, dialog, confirmAction, settings, manualNode: () => state.kubo
  });
  function connection(outcome) {
    updateNetwork(state, {running:syncRunning, status, outcome, pending:model.pending.size});
  }
  function schedule(ms) {
    clearTimeout(syncTimer);
    if (state?.chain || state?.relays.length) syncTimer = setTimeout(sync, ms);
  }
  document.addEventListener('visibilitychange', () => { if (!document.hidden && !syncRunning) schedule(250); });
  async function sync() {
    if (syncRunning || !(state?.chain || state?.relays.length)) return;
    if (document.hidden || mutateBusy) return schedule(3000);
    syncRunning = true;
    status = t('Syncing…');
    connection();
    const chain = state.chain;
    let outcome;
    try {
      const { sent, received, errors, scanning, unchanged, retrying, retry_after, public_node } = await ipc('sync');
      if (chain !== state.chain) return;
      const waiting = chain && retrying && !errors.length;
      // During backfill the native reader owns the timer. Once caught up,
      // this page schedules the next read. Neither case is a success yet.
      if (waiting) {
        outcome = 'retrying';
        retry = scanning ? 1000 : (retry_after === 4 ? 4000 : 2000);
        if (unchanged) return;
      }
      // The native reader stays alive when this page is hidden or unloaded.
      // Poll only its progress and skip expensive snapshots on idle ticks.
      if (chain && scanning && unchanged) {
        retry = errors.length ? 3000 : 1000;
        if (errors.length) {
          status = '⚠ ' + errors.map(display).join(' · ');
          outcome = 'error';
        }
        return;
      }
      status = '↑ ' + sent + '   ↓ ' + received + ' · ' + new Date().toLocaleTimeString(locale());
      if (errors.length) status += ' ⚠ ' + errors.map(msg => msg.split(' · ').map(display).join(' · ')).join(' · ');
      if (!waiting) {
        outcome = errors.length ? 'error' : 'success';
        // Active catch-up has its own short timer below. Keep the faster
        // cadence for outstanding broadcasts and user-operated nodes.
        const idle = chain && public_node && !state.chain_pending.length ? 60000 : 15000;
        retry = errors.length ? Math.min(240000, Math.max(15000, retry * 2)) : idle;
      }
      if (!mutateBusy && (chain || sent || received || state.pending)) {
        const old = state;
        const next = await ipc('snapshot');
        if (old === state && !mutateBusy) {
          // Avoid rebuilding the feed and losing focus while scanning empty blocks.
          if (chain && !received && !sent && next.events.length === state.events.length &&
              (next.chain_remaining > 0) === (state.chain_remaining > 0) && !!next.chain_limited === !!state.chain_limited &&
              next.chain_ids.length === model.confirmed.size && next.chain_pending.length === model.pending.size &&
              next.chain_ids.every(id => model.confirmed.has(id)) && next.chain_pending.every(id => model.pending.has(id))) {
            state = next;
            showUnread();
            ZID.adopt(next);
            // An empty block can mature a reservation, expire a seat or invalidate a quote.
            if (old.chain_tip !== next.chain_tip || old.chain_height !== next.chain_height ||
                old.chain_blocks?.[0]?.hash !== next.chain_blocks?.[0]?.hash ||
                old.promotions?.ready !== next.promotions?.ready || old.promotions?.basis !== next.promotions?.basis) {
              ZPromotions.render(view.kind === 'feed');
            }
          } else adopt(next);
          if (chain && !waiting && !errors.length && !next.chain_limited &&
              (next.chain_remaining > 0 || next.chain_height < next.chain_tip)) retry = scanning ? 1000 : 300;
          if (scanning && errors.length) retry = 3000;
        }
      }
    } catch (err) {
      if (chain !== state.chain) return;
      if (err.message === 'The wallet is locked.' || err.message === 'Community locked') return error(err);
      status = '⚠ ' + display(err.message);
      outcome = 'error';
      retry = Math.min(240000, Math.max(15000, retry * 2));
    } finally {
      syncRunning = false;
      connection(chain === state.chain ? outcome : undefined);
      schedule(chain === state.chain ? retry : 250);
    }
  }
  function navigate(next, reset = false) {
    if (reset) stack = [];
    else if (stack.length < 60) stack.push({ view, limit, top: scrollY });
    view = next;
    $('search').querySelector('input').value = next.q || '';
    limit = 25;
    $('message').hidden = true;
    render();
    scrollTo(0, 0);
  }
  function back() {
    const last = stack.pop();
    if (!last) return navigate({ kind: 'feed' }, true);
    view = last.view;
    $('search').querySelector('input').value = view.q || '';
    limit = last.limit;
    render();
    scrollTo(0, last.top);
  }
  // Only a deliberate feed visit acknowledges notifications. Polling, tab
  // changes and rerendering the current feed must leave new arrivals unread.
  let reading, readThrough;
  function unreadCount() {
    if (!state?.chain || !Number.isSafeInteger(state.community_unread)) return 0;
    if (state.chain_height <= (reading?.height || readThrough || 0)) return 0;
    return state.community_unread;
  }
  function showUnread() {
    window.CommunityUnread.paint($('community-open'), unreadCount());
  }
  async function markFeedRead() {
    if (unreadCount() <= 0 || !Number.isSafeInteger(state.chain_height)) return;
    const request = {height:state.chain_height, me:state.me, network:state.network};
    reading = request;
    showUnread();
    try {
      const result = await ipc('mark_read', request);
      if (reading !== request || result?.me !== request.me || result.network !== request.network) return;
      readThrough = request.height;
      // Another block may already have arrived. Never acknowledge past the
      // displayed snapshot or overwrite a newer count with an older reply.
      if (result.height === state.chain_height) state.community_unread = result.count;
    } finally {
      if (reading === request) {
        reading = undefined;
        showUnread();
      }
    }
  }
  function openFeed() {
    navigate({ kind: 'feed' }, true);
    return markFeedRead();
  }
  function nav() {
    const items = [
      ['Wallet', 'wallet', () => go('wallet.html?view=assets')],
      ['Inbox', 'inbox', () => go('mail.html')],
      ['Compose', 'compose', () => go('mail.html?view=compose')],
      ['Contacts', 'users', () => go('mail.html?view=contacts')],
      ['Community', 'network', openFeed, 'feed'],
      ...(window.ZMiningLink?.available ? [[window.ZMiningLink.title(), 'mining', window.ZMiningLink.open, 'mining']] : []),
      ['Notifications', 'bell', () => navigate({ kind: 'notifications' }, true), 'notifications'],
      ['Profile', 'identity', () => navigate({ kind: 'profile', key: state.me }, true), 'profile'],
      ['Bookmarks', 'save', () => navigate({ kind: 'saved' }, true), 'saved'],
      [ZID.title(), 'cube', () => ZID.open(), 'zid'],
      ...(ZPromotions.available() ? [[ZPromotions.title(), 'activity', () => ZPromotions.open(), 'promotions']] : []),
      ...(treasuryAdmin(state) ? [[treasuryTitle(), 'rules', openTreasury, 'treasury']] : []),
      ['Settings', 'settings', settings, 'settings']
    ];
    $('nav').replaceChildren(...items.map(([label, image, fn, key]) => {
      const item = button(t(label), fn, '', image);
      if(key==='feed') item.id='community-open';
      if(key==='mining') item.id='mining-open';
      if(key==='zid') item.id='zid-open';
      if(key==='promotions') item.id='promotions-open';
      if(key==='treasury') item.id='treasury-open';
      item.disabled = Boolean(!state && key);
      if (key === view.kind) item.setAttribute('aria-current', 'page');
      return item;
    }));
    showUnread();
  }

  // A gateway never becomes a DOM URL. The Rust command verifies the CID and
  // decodes media before a limited set of data URLs can reach the WebView.
  const imageRequests = new Map();
  async function imageData(cid) {
    if (cache.has(cid)) return cache.get(cid);
    const key = state.gateway + '/' + cid;
    if (!imageRequests.has(key)) {
      imageRequests.set(key, fetchImage(cid).finally(() => imageRequests.delete(key)));
    }
    return imageRequests.get(key);
  }
  async function fetchImage(cid) {
    const gateway = state.gateway;
    const data = await ipc('load', { cid });
    if (!/^data:image\/(png|jpe?g|webp|gif);base64,/.test(data)) throw Error(t('Failed to load'));
    if (gateway !== state.gateway) throw Error(t('Retry'));
    if (cache.size >= 12) cache.delete(cache.keys().next().value);
    cache.set(cid, data);
    return data;
  }
  async function zoom(cid, attachment) {
    const dlg = dialog(t('Image'), el('code', '', cid));
    dlg.classList.add('lightbox');
    const full = el('img');
    full.alt = t('Image');
    const load = async () => {
      btn.disabled = true;
      btn.textContent = t('Loading…');
      dlg.querySelector('.modal-error').textContent = '';
      try {
        full.src = await imageData(cid);
        btn.replaceWith(full);
        if (attachment) dlg.append(ipfs.keepControl(dlg, attachment));
      } catch (err) {
        btn.disabled = false;
        btn.textContent = t('Retry');
        dlg.querySelector('.modal-error').textContent = display(err.message);
      }
    };
    const btn = button(t('Loading…'), load);
    dlg.append(btn);
    await load();
  }
  function pump() {
    while (queue.length && running < 2) {
      const task = queue.shift();
      if (!task.node.isConnected || !state.auto_media) continue;
      running++;
      task.load().finally(() => { running--; pump(); });
    }
  }
  function photo(cid, thumb = cid, cls = '', attachment) {
    const node = el('button', 'photo ' + cls, icon('image'), el('span', '', t('Load image')));
    node.type = 'button';
    node.title = t('Load image') + ' · IPFS · ' + cid;
    let loaded = false, attempts = 0;
    const load = async () => {
      if (loaded || node.disabled) return;
      node.disabled = true;
      try {
        const img = el('img');
        img.alt = t('Image');
        img.src = await imageData(thumb);
        node.replaceChildren(img);
        node.title = t('Enlarge') + ' · ' + cid;
        loaded = true;
      } catch (err) {
        node.replaceChildren(icon('image'), el('span', '', t('Retry')));
        node.title = display(err.message);
        // DHT provider records may take a little time to propagate. Retry a
        // visible thumbnail at most twice, through the same two-slot queue.
        if (state.auto_media && attempts < 2 && node.isConnected) {
          const delay = [6000, 20000][attempts++];
          setTimeout(() => {
            if (!loaded && !node.disabled && node.isConnected && state.auto_media) {
              node.fetchVisible = load;
              observer.observe(node);
            }
          }, delay);
        }
      } finally { node.disabled = false; }
    };
    handle(node, 'click', () => loaded ? zoom(cid, attachment) : load());
    if (cache.has(thumb)) load();
    else if (state.auto_media) {
      node.fetchVisible = load;
      observer.observe(node);
    }
    return node;
  }
  function dataOf(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result.split(',')[1]);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(file);
    });
  }
  function uploader(max, label, initialCid) {
    const files = el('input');
    files.type = 'file';
    files.hidden = true;
    files.multiple = max > 1;
    files.accept = 'image/jpeg,image/png,image/webp,image/gif';
    const select = button(t(label), () => files.click(), 'soft', 'image');
    const list = el('div', 'previews'), items = [];
    const progress = el('progress');
    progress.hidden = true;
    const line = el('div', 'row', select, files, progress);
    if (max > 1) line.append(ipfs.trigger());
    let busy = false;
    function refresh() {
      select.disabled = busy || items.length === max;
      progress.hidden = !busy;
      list.replaceChildren(...items.map(item => {
        const card = el('div', 'preview');
        if (item.media) card.append(photo(item.media.cid, item.media.thumb));
        else {
          card.append(el('small', 'warn', item.error || t('Uploading…')));
          if (item.error) card.append(button(t('Retry'), () => send([item], true), 'link'));
        }
        const remove = button('×', () => { items.splice(items.indexOf(item), 1); refresh(); }, 'remove');
        remove.disabled = busy;
        remove.title = t('Remove');
        card.append(remove);
        return card;
      }));
    }
    async function send(batch, retry = false) {
      if (busy) return;
      busy = true;
      ipfs.uploading(true);
      progress.max = batch.length;
      progress.value = 0;
      try {
        if (!await ipfs.approveUpload(batch.length) || !list.isConnected) return;
        if (!retry) items.push(...batch);
        for (const item of batch) {
          item.error = '';
          refresh();
          if (!list.isConnected) break;
          try {
            const data = await dataOf(item.file);
            item.media = await ipc('upload', { data, public: true });
            delete item.file;
          } catch (err) { item.error = display(err.message); }
          progress.value++;
        }
      } finally { ipfs.uploading(false); busy = false; refresh(); }
    }
    async function add(files) {
      if (!files.length || busy) return;
      if (items.length + files.length > max) throw Error(t('Image limit') + ' · ' + max);
      if (files.some(f => f.size > 10 * 1024 * 1024)) throw Error(t('Maximum file size is 10 MiB.'));
      await send(files.map(file => ({ file })));
    }
    handle(files, 'change', () => {
      const selected = [...files.files];
      files.value = '';
      return add(selected);
    });
    if (initialCid) {
      items.push({ media: { cid: initialCid, thumb: initialCid } });
      refresh();
    }
    return {
      list, line, add,
      get() {
        if (busy || items.some(x => !x.media)) throw Error(t('Finish or remove pending uploads.'));
        return items.map(x => x.media);
      },
      clear() { items.length = 0; refresh(); }
    };
  }

  function editor(kind, target = '', dlg) {
    const upload = uploader(9, 'Images');
    const field = input('', kind === 'post' ? 'Share a public update…' : kind === 'reply' ? 'Write a public reply…' : 'Add a quote or leave empty to repost', true);
    const count = el('small', 'muted', '0 / 4000 B');
    const panel = el('div', 'editor');
    const isPost = kind === 'post';
    const destination = isPost ? forum.destination(field) : null;
    const picker = destination?.querySelector('select');
    const bodyText = () => ZMarkdown.encode(field, {trim:true});
    const wireText = () => isPost ? CommunityModel.encodeBoard(picker.value, bodyText()) : bodyText();
    const send = button(t(kind === 'post' ? 'Publish' : kind === 'reply' ? 'Reply' : 'Repost'), async () => {
      const media = upload.get();
      if (!field.value.trim() && !media.length && kind !== 'repost') throw Error(t('Add text or an image.'));
      const text = wireText();
      if (bytes(text) > 4000) throw Error(t('Text too long.'));
      send.disabled = true;
      field.disabled = true;
      if (picker) picker.disabled = true;
      try {
        if (!await change('publish', { kind, target, text, media })) return;
        field.value = '';
        field.dispatchEvent(new Event('input'));
        upload.clear();
        if (dlg) dlg.close();
        if (isPost) {
          mode = 'latest';
          navigate({ kind: 'feed', board: scope() === 'all' ? 'all' : picker.value }, true);
        } else if (kind === 'reply') navigate({ kind: 'thread', id: target });
      } finally {
        send.disabled = false;
        field.disabled = false;
        if (picker) picker.disabled = false;
      }
    }, 'primary');
    field.addEventListener('input', () => {
      const size = bytes(bodyText());
      const budget = 4000 - (picker ? bytes(CommunityModel.encodeBoard(picker.value, '')) : 0);
      count.textContent = size + ' / ' + budget + ' B';
      count.classList.toggle('warn', size > budget);
    });
    if (isPost) {
      count.title = t('Body limit after reserving the signed board tag');
      panel.append(destination);
      field.dispatchEvent(new Event('input'));
    }
    panel.addEventListener('dragover', e => { e.preventDefault(); panel.classList.add('drag'); });
    panel.addEventListener('dragleave', () => panel.classList.remove('drag'));
    handle(panel, 'drop', e => {
      e.preventDefault();
      panel.classList.remove('drag');
      return upload.add([...e.dataTransfer.files]);
    });
    handle(field, 'paste', e => {
      if (!e.clipboardData.files.length) return;
      e.preventDefault();
      return upload.add([...e.clipboardData.files]);
    });
    panel.append(field, upload.list, el('div', 'row controls', upload.line, count, send),
      el('small', 'muted', t('Public · Drop or paste up to 9 images')));
    ZMarkdown.editor(field, {private:false, trim:true, onImage:cid => zoom(cid),
      bodyLimit:() => 4000 - (picker ? bytes(CommunityModel.encodeBoard(picker.value, '')) : 0)});
    return panel;
  }
  function compose(kind, post) {
    const dlg = dialog(t(kind === 'reply' ? 'Reply' : 'Repost'), excerpt(post));
    const form = editor(kind, post.id, dlg);
    dlg.append(form);
    form.querySelector('textarea').focus();
  }
  function settings() {
    const chain = check('Use Zecnero on-chain', state.chain);
    const relays = input(state.relays.join('\n'), 'Relay URLs, one per line', true);
    const kubo = input(state.kubo, 'Kubo');
    const gateway = input(state.gateway, 'Gateway');
    const filters = input(state.filters.join('\n'), 'Muted words, one per line', true);
    const personal = check('Personalized recommendations', state.personalized);
    const promotions = ZPromotions.preference();
    const auto = check('Allow automatic image downloads via the active IPFS node or gateway', state.auto_media);
    // Only builds with the native public image provider expose this preference.
    const share = typeof state.auto_share_public === 'boolean'
      ? check('Temporarily share images from recent public posts via built-in IPFS', state.auto_share_public)
      : null;
    const mediaFields = [auto.label];
    if (share) {
      const hint = el('small', '', t('Requires automatic downloads. While Wallet and Community are unlocked, the built-in node downloads and shares images from confirmed posts. This does not pin images or share private attachments.'));
      hint.id = 'public-image-sharing-help';
      share.box.setAttribute('aria-describedby', hint.id);
      const updateSharing = () => { share.box.disabled = !auto.box.checked; };
      auto.box.addEventListener('change', updateSharing);
      updateSharing();
      mediaFields.push(el('section', '', share.label, hint));
    }
    const muted = el('section');
    const relayFields = el('section', 'fields',
      el('label', '', t('Relays') + ' · 0–6', relays),
      el('small', 'warn', t(relayWarning)));
    const toggleRelay = () => { relayFields.hidden = chain.box.checked; };
    toggleRelay();
    chain.box.addEventListener('change', toggleRelay);
    const section = el('div', 'fields',
      el('section', 'chain-setting', chain.label,
        el('small', '', t('Text and Z avatars sync directly from the blockchain through your wallet node. Post attachments and profile uploads use IPFS.')),
        el('small', 'warn', t('Public posts, profiles, likes, replies, reposts, follows and reversals each require approval and a ZMR fee.')),
        el('small', '', t('Read public blocks from newest to block 1. Mainnet history continues in the background while Zecmail Masquerade runs and both Wallet and Community are unlocked. Interrupted scans resume after unlocking. Switch off for local and relay history.'))),
      relayFields,
      ipfs.manualFields(kubo, gateway),
      el('small', 'muted', t('Relays and gateways can see your IP. A gateway also sees the requested CIDs.')),
      ...mediaFields, personal.label, promotions.label,
      el('label', '', t('Muted words, one per line'), filters), muted);
    const dlg = dialog(t('Community settings'), section);
    for (const target of state.blocked) {
      muted.append(el('div', 'row', el('code', '', short(target)), button(t('Unblock'), async () => {
        await change('block', { target, enabled: false });
        dlg.close();
      }, 'link')));
    }
    const lines = field => [...new Set(field.value.split('\n').map(s => s.trim()).filter(Boolean))];
    dlg.append(el('div', 'row', button(t('Lock community'), async () => {
      await ipc('close');
      location.reload();
    }), button(t('Save'), async () => {
      const useChain = chain.box.checked;
      const urls = useChain ? state.relays : lines(relays);
      if (!useChain && urls.length && (state.chain || urls.some(s => !state.relays.includes(s))) &&
        !await confirmAction('Enable synchronization?', t(relayWarning) + '\n\n' + urls.join('\n'), 'Enable')) return;
      cache.clear();
      const switching = Boolean(state.chain) !== useChain;
      await change('configure', {
        chain: useChain, relays: urls, kubo: kubo.value.trim(), gateway: gateway.value.trim(),
        personalized: personal.box.checked, auto_media: auto.box.checked, filters: lines(filters),
        ...(share && typeof state.auto_share_public === 'boolean' ? { auto_share_public: share.box.checked } : {})
      });
      ZPromotions.hidePromotions(promotions.box.checked);
      dlg.close();
      if (switching) {
        mode = 'latest';
        navigate({ kind: 'feed' }, true);
      }
    }, 'primary')));
  }
  function editProfile() {
    const p = model.profiles.get(state.me) || {};
    const name = input(p.name || '', 'Nickname');
    const bio = input(p.bio || '', 'Bio', true);
    const avatar = uploader(1, 'Avatar', p.avatar);
    const banner = uploader(1, 'Banner', p.banner);
    const mail = check('Link my public ZecMail identity card', !!p.mail);
    const tip = input(p.tip || '', 'Optional Orchard unified address', true);
    const dlg = dialog(t('Edit profile'), el('div', 'fields',
      el('label', '', t('Nickname') + ' · 96 B', name),
      el('label', '', t('Bio') + ' · 800 B', bio),
      avatar.line, avatar.list, banner.line, banner.list,
      mail.label,
      el('label', '', t('Public tip address') + ' · ' + state.network, tip),
      el('small', 'warn', t('Leave addresses and identity unlinked for privacy. Public associations may persist even after removal.'))));
    dlg.append(button(t('Publish profile'), async () => {
      const profile = {
        name: name.value.trim(), bio: bio.value.trim(), tip: tip.value.trim(), mail: '',
        avatar: avatar.get()[0]?.cid || '', banner: banner.get()[0]?.cid || ''
      };
      if (bytes(profile.name) > 96 || bytes(profile.bio) > 800) throw Error(t('Text too long.'));
      if (mail.box.checked) {
        const identity = await api('mail_identity_get');
        if (!identity) throw Error(t('No ZecMail identity yet'));
        profile.mail = typeof identity.card === 'string' ? identity.card : JSON.stringify(identity.card);
      }
      if ((profile.mail || profile.tip) && !await confirmAction('Publish linked identities?',
        t('Leave addresses and identity unlinked for privacy. Public associations may persist even after removal.') +
        '\n\n' + profile.tip + '\n' + profile.mail, 'Publish')) return;
      if (await change('publish', { kind: 'profile', profile })) dlg.close();
    }, 'primary'));
  }
  async function mailAuthor(card) {
    const identity = await api('mail_contact_inspect', { card });
    const disclosure = t('Verify this address and fingerprint independently. Anyone can repost another person’s public identity card.');
    if (!await confirmAction('Private mail', disclosure + '\n\n' + identity.alias + '@zecmail\n' +
      identity.fingerprint + '\n' + identity.address, 'Compose')) return;
    sessionStorage.setItem('zecmail.community.compose', identity.address);
    go('mail.html?view=compose#community');
  }
  function userActions(key, panel) {
    if (key === state.me) return;
    const p = model.profiles.get(key);
    if (p?.mail) panel.append(button(t('Private mail'), () => mailAuthor(p.mail), 'link', 'inbox'));
    if (p?.tip) panel.append(button(t('Tip') + ' ZMR', () => window.communityTip(p.tip), 'link'));
  }
  function name(key) { return model.profiles.get(key)?.name || short(key); }
  // A deterministic geometric mark for identities without a public avatar.
  function identicon(key) {
    const canvas = el('canvas', 'avatar identicon');
    canvas.setAttribute('aria-hidden','true');
    canvas.width = canvas.height = 96;
    const g = canvas.getContext('2d');
    const seed = parseInt(key.slice(0,8),16) || 1;
    const hue = key===state.me ? 24 : seed%360;
    const grad = g.createLinearGradient(10,0,85,96);
    grad.addColorStop(0, 'hsl('+hue+' 83% 32%)');
    grad.addColorStop(1, 'hsl('+((hue+340)%360)+' 59% 14%)');
    g.fillStyle=grad;g.fillRect(0,0,96,96);
    for (let y=0;y<5;y++) for (let x=0;x<3;x++) {
      const n=(seed>>>((5*x+y)*2))&3;
      if (!n) continue;
      g.fillStyle='hsl('+hue+' 98% '+[0,49,63,80][n]+'%)';
      for (const i of [x,4-x]) g.fillRect(18+i*12,18+y*12,12,12);
    }
    return canvas;
  }
  function who(key, avatar = true) {
    const p = model.profiles.get(key);
    const user = button('', () => navigate({ kind: 'profile', key }), 'user');
    user.title = key;
    const title=el('strong', '', name(key));
    const zuser=ZID.asset(key);
    if (zuser) title.append(ZID.badge(key));
    user.append(title);
    if (p?.name) user.append(el('code', 'muted', short(key)));
    const row = el('div', 'identity', user);
    if (avatar) {
      if (zuser) row.prepend(ZID.portrait(zuser));
      else if (p?.avatar) row.prepend(photo(p.avatar, p.avatar, 'avatar'));
      else row.prepend(identicon(key));
    }
    return row;
  }
  function follow(key) {
    const active = model.mine.has(key);
    return button(t(active ? 'Unfollow' : 'Follow'), () => change('publish',
      { kind: active ? 'unfollow' : 'follow', target: key }), active ? 'soft' : 'outline');
  }
  function userRow(key) {
    const row = el('div', 'row person', who(key));
    if (key !== state.me) row.append(follow(key));
    return row;
  }
  function showProfile(key) {
    if (state.blocked.includes(key)) return el('p', 'empty', t('Blocked'));
    const p = model.profiles.get(key);
    const header = el('header', 'profile');
    if (p?.banner) header.append(photo(p.banner, p.banner, 'banner'));
    const mine = key === state.me;
    header.append(el('div', 'row', who(key), mine ? button(t('Edit profile'), editProfile, 'outline') : follow(key)),
      el('code', 'public-key', key), el('p', 'copy', p?.bio || ''));
    const links = el('div', 'row start');
    if (mine || ZID.asset(key)) links.append(button(ZID.title(), () => ZID.open(key), 'link', 'cube'));
    for (const [label, source] of [['Followers', model.followers], ['Following', model.following]]) {
      links.append(button((source.get(key)?.size || 0) + ' ' + t(label),
        () => navigate({ kind: 'people', key, label }), 'link'));
    }
    userActions(key, links);
    if (!mine) links.append(button(t('Block'), () => block(key), 'link'));
    header.append(links);
    return header;
  }
  async function block(target) {
    if (!await confirmAction('Block', name(target) + '\n' + target, 'Block')) return;
    await change('block', { target, enabled: true });
  }
  function actions(post) {
    const content = el('section', 'fields');
    const dlg = dialog(t('Post options'), content);
    if (ZPromotions.available() && post.kind === 'post' && post.author === state.me) {
      content.append(button(ZPromotions.pinTitle(), () => { dlg.close(); ZPromotions.open(post); }, 'pin-action', 'activity'));
    }
    if (post.author === state.me) {
      if (state.chain && !model.confirmed.has(post.id)) content.append(el('small', 'warn', t('Awaiting inclusion')));
      else content.append(el('small', 'warn', t(state.chain ? 'A deletion request hides the post in the app. Its contents stay public on-chain.' : 'Deletion requests cannot erase copies on relays or IPFS.')),
        button(t('Delete'), async () => {
          if (await change('publish', { kind: 'delete', target: post.id })) dlg.close();
        }));
    } else {
      const reason = input('', 'Reason', true);
      content.append(button(t('Block'), async () => { await block(post.author); dlg.close(); }),
        el('small', 'muted', t('Reports hide this post locally. No report is sent to a server.')),
        reason, button(t('Report locally'), async () => {
          if (!reason.value.trim() || bytes(reason.value) > 500) throw Error(t('Enter a reason up to 500 bytes.'));
          await change('report', { target: post.id, text: reason.value.trim() });
          dlg.close();
        }));
    }
    content.append(el('code', 'muted', post.id));
  }
  function detail(id) { navigate({ kind: 'thread', id }); }
  function excerpt(post) {
    if (!post) return el('small', 'muted', t('Post unavailable'));
    const body = ZMarkdown.plain(post.text);
    const summary = body.slice(0, 120) + (body.length > 120 ? '…' : '') || t('Image');
    const btn = button('', () => detail(post.id), 'excerpt');
    btn.append(el('strong', '', name(post.author)), el('span', '', summary));
    return btn;
  }
  function search(q) {
    navigate({ kind: 'search', q, board: scope() });
  }
  function postBody(container, post, nested = false) {
    if (post.kind === 'reply' && !nested) {
      container.append(excerpt(model.posts.get(post.target)));
    }
    if (ZMarkdown.formatted(post.text)) {
      const copy = ZMarkdown.render(post.text, {private:false, onImage:cid => zoom(cid),
        tag:token => button(token, () => search(token), 'tag')});
      copy.classList.add('copy');
      container.append(copy);
    } else if (post.text) {
      const copy = el('p', 'copy');
      for (const token of ZMarkdown.plain(post.text).split(/(#[\p{L}\p{N}_-]+)/gu)) {
        if (token.startsWith('#') && token.length > 1) copy.append(button(token, () => search(token), 'tag'));
        else copy.append(token);
      }
      container.append(copy);
    }
    if (post.media.length) {
      const gallery = el('div', 'gallery size-' + post.media.length);
      for (const [index, m] of post.media.entries()) {
        gallery.append(photo(m.cid, m.thumb, '', { target: post.id, index }));
      }
      container.append(gallery);
    }
    if (post.kind === 'repost') container.append(excerpt(model.posts.get(post.target)));
  }
  function card(post, reader, depth = 0) {
    const stat = model.stats.get(post.id);
    const waiting = state.chain && !model.confirmed.has(post.id);
    const mine = stat.likes.get(state.me);
    const saved = state.saved.includes(post.id);
    const root = el('article', depth ? 'nested nest-' + Math.min(depth, 3) : '');
    const stamp = new Date(post.created * 1000);
    const today = new Date().toDateString() === stamp.toDateString();
    const date = stamp.toLocaleString(locale(), { month:today?undefined:'short', day:today?undefined:'numeric', hour:'2-digit', minute:'2-digit',hour12:false });
    const more = button('•••', () => actions(post), 'link');
    more.title = t('Post options');
    const dateBtn = button(date, () => detail(post.id), 'date');
    dateBtn.title=stamp.toLocaleString(locale());
    const header=el('header','row',who(post.author));
    if (!depth) header.append(forum.badge(post.board));
    if (state.chain) header.append(el('small', waiting ? 'warn receipt' : 'muted receipt',
      icon(waiting?'clock':'check'),el('span','',t(waiting?'Awaiting inclusion':'On-chain'))));
    header.append(dateBtn,more);
    root.append(header);
    if (depth) postBody(root, post, true);
    else {
      const original = post.kind === 'repost' && model.posts.get(post.target);
      const fallback = original?.text || (post.kind === 'repost' ? t('Repost') : t('Image'));
      reader(root, post, fallback);
    }
    const controls = el('div', 'row actions');
    function action(label, image, count, fn, active = false) {
      const btn = button(String(count), fn, active ? 'selected' : '', image);
      btn.title = t(label);
      btn.setAttribute('aria-label', t(label) + ' ' + count);
      if (image === 'heart') btn.disabled = waiting || !!(state.chain && mine && !model.confirmed.has(mine.id));
      if (image === 'repost') btn.disabled = waiting;
      controls.append(btn);
    }
    action(mine ? 'Unlike' : 'Like', 'heart', stat.likes.size,
      () => change('publish', { kind: mine ? 'delete' : 'reaction', target: mine?.id || post.id }), !!mine);
    action('View conversation', 'comment', stat.replies.length, () => detail(post.id));
    action('Repost', 'repost', stat.reposts.length, () => compose('repost', post));
    action(saved ? 'Remove bookmark' : 'Bookmark', 'save', '',
      () => change('save', { target: post.id, enabled: !saved }), saved);
    const reply = button(t('Reply'), () => compose('reply', post), 'link');
    reply.disabled = waiting;
    controls.append(reply);
    userActions(post.author, controls);
    root.append(controls);
    return root;
  }

  function notify(e) {
    const label = {
      follow: 'Followed you', reaction: 'Liked your post', repost: 'Reposted your post', reply: 'Replied to you'
    }[e.kind];
    const row = el('section', 'notice', who(e.author),
      el('small', '', t(label) + ' · ' + new Date(e.created * 1000).toLocaleString(locale())));
    if (e.kind !== 'follow') row.append(excerpt(model.posts.get(e.kind === 'reaction' ? e.target : e.id)));
    return row;
  }
  function timeline() {
    const area = $('timeline');
    area.replaceChildren();
    const reader = window.communityReading({
      el, button, icon, t, view, fill: postBody,
      release(panel) {
        for (const node of panel.querySelectorAll('.photo')) observer.unobserve(node);
      }
    });
    const show = post => card(post, reader);
    const { kind, key, id, q } = view;
    const latest = [...model.posts.values()].sort(model.newest);
    function title(text) {
      area.append(el('div', 'row start caption', button('‹ ' + t('Back'), back, 'link'), el('h2', '', text)));
    }
    function list(items, fn, empty = 'Nothing here yet') {
      if (!items.length) area.append(el('p', 'empty', t(empty)));
      for (const item of items.slice(0, limit)) area.append(fn(item));
      if (items.length > limit) area.append(button(t('Show more'), () => { limit += 25; render(); }, 'more'));
    }
    switch (kind) {
      case 'feed':
        list(model.rank(mode, scope()), show, scope() !== 'all'
          ? 'No matching posts in this board yet.' : state.chain ?
            (state.chain_limited ? 'History incomplete. The community index is full.' :
              state.chain_remaining > 0 ? 'Earlier blocks remain. Posts appear as they are found.' :
              'No posts in the scanned blocks yet.') :
            'No posts yet. Publish an update or connect a relay.');
        break;
      case 'saved':
        title(t('Bookmarks'));
        list(latest.filter(e => state.saved.includes(e.id)), show);
        break;
      case 'notifications':
        title(t('Notifications'));
        list(model.notifications, notify);
        break;
      case 'thread': {
        title(t('Conversation'));
        const post = model.posts.get(id);
        if (!post) return area.append(el('p', 'empty', t('Post unavailable')));
        area.append(show(post));
        list(model.thread(id), x => card(x.post, reader, x.depth), 'No replies yet');
        break;
      }
      case 'profile':
        title(t('Profile'));
        area.append(showProfile(key));
        list(latest.filter(e => e.author === key), show);
        break;
      case 'people': {
        title(t(view.label));
        const source = view.label === 'Followers' ? model.followers : model.following;
        list([...(source.get(key) || [])], userRow);
        break;
      }
      case 'search': {
        title(t('Search') + ' · ' + q);
        const { people, results } = model.search(q, scope());
        area.append(el('h3', '', t('People')));
        list(people, userRow);
        area.append(el('h3', '', t('Posts') + ' · ' + forum.name(scope())));
        list(results, show);
        break;
      }
    }
  }
  function discover() {
    const area = $('explore');
    area.replaceChildren();
    function group(title, rows, mark='users') {
      const box = el('section', 'group '+mark+'-group', el('h3', '', icon(mark), t(title)));
      if (!rows.length) box.append(el('small', 'muted', t(mark==='hash'?'Share a post with # to start a topic.':'Nothing here yet')));
      else box.append(...rows);
      area.append(box);
    }
    group('Hot · 24h', model.rank('day', scope()).slice(0, 3).map((p,i)=>{
      const item=excerpt(p);
      item.prepend(el('b','rank','0'+(i+1)));
      return item;
    }), 'flame');
    group('Topics · 7d', model.topicsFor(scope()).map(([tag, count]) => {
      const btn = button(tag, () => search(tag), 'topic');
      btn.append(el('small', 'muted', String(count)));
      return btn;
    }), 'hash');
    if (state.personalized) group('Who to follow', model.suggest().map(userRow));
    area.append(el('details', 'group muted', el('summary', '', t('How ranking works')),
      el('p', '', t('Score = (1 + 2 × people + likes + 2 × replies + 3 × reposts) ÷ (2 + hours)¹·³⁵. Each key counts once per action. Self-interaction and tips are excluded. Recommendations multiply followed authors by 1.5 over 7 days.'))));
    area.append(el('small', 'muted', t('Zecmail Masquerade v0.1.5')));
  }
  function render() {
    observer?.disconnect();
    queue = [];
    observer = new IntersectionObserver(entries => {
      for (const entry of entries) {
        const node = entry.target;
        if (entry.isIntersecting && node.isConnected) {
          observer.unobserve(node);
          queue.push({ node, load: node.fetchVisible });
        }
      }
      pump();
    });
    nav();
    connection();
    forum.render(scope(), view.kind === 'feed' || view.kind === 'search');
    ZPromotions.render(view.kind === 'feed');
    const composer = $('composer');
    composer.querySelector('.controls > button').replaceChildren(t(state.chain ? 'Review fee' : 'Publish'),icon('arrow'));
    composer.querySelector('.editor > small').replaceChildren(icon('network'),t(state.chain ?
      'Public forever · Up to 9 IPFS images' : 'Public · Drop or paste up to 9 images'));
    composer.querySelector('.editor .identity')?.remove();
    const author=who(state.me);
    author.querySelector('.user').remove();
    composer.querySelector('.editor').prepend(author);
    $('profile-shortcut')?.remove();
    const shortcut=who(state.me,false);
    shortcut.id='profile-shortcut';
    shortcut.prepend(ZID.asset(state.me) ? ZID.portrait(ZID.asset(state.me)) : identicon(state.me));
    shortcut.querySelector('button').setAttribute('aria-label', t('Your profile'));
    document.querySelector('.rail-end').prepend(shortcut);
    $('tabs').hidden = $('composer').hidden = view.kind !== 'feed';
    $('tabs').replaceChildren(...Object.entries(tabs)
      .filter(([id]) => state.personalized || id !== 'recommended')
      .map(([id, label]) => button(t(label), () => {
        mode = id;
        view.expanded = null;
        limit = 25;
        render();
      }, mode === id ? 'active' : '')));
    timeline();
    discover();
  }
  function enter(snapshot) {
    $('gate').hidden = $('message').hidden = true;
    $('space').hidden = $('discover').hidden = false;
    $('composer').append(editor('post'));
    adopt(snapshot);
    if (location.hash === '#feed') {
      // Consume the route once so a subsequent reload cannot clear new posts.
      history.replaceState(history.state, '', location.href.split('#')[0]);
      markFeedRead().catch(error);
    }
    rules.welcome();
    if(snapshot.zid) ZID.pulse();
    if (new URLSearchParams(location.search).get('view') === 'zid') ZID.open();
    ipfs.openSession().catch(error);
    schedule(250);
  }
  async function init() {
    nav();
    const app = await api('app_state');
    if (!app.unlocked || app.needsBackup) return go('index.html');
    const { exists, network, supports_auto_share_public } = await ipc('status');
    $('network').textContent = network;
    try {
      enter(await ipc('snapshot'));
      return;
    } catch (e) { if (e.message !== 'Community locked') throw e; }
    $('gate').hidden = false;
    $('gate-title').textContent = t(exists ? 'Unlock community' : 'Create a social identity');
    $('gate-text').textContent = t(exists ? 'Enter the separate password for this social identity.' :
      'Choose at least 10 characters. Use a different password from your wallet. Lost passwords cannot be recovered.');
    if (!exists) $('gate-text').textContent += ' ' + t('Community downloads public blocks from your wallet node by default. Reading uses data and requires no Z Identity.');
    if (!exists) $('gate-text').textContent += ' ' + t('This creates a separate community account. To keep an existing Z Identity, restore a complete backup on a fresh profile.');
    $('again').hidden = exists;
    $('confirm-password').required = !exists;
    $('gate-text').textContent += ' ' + t(supports_auto_share_public === true
      ? 'When Wallet and Community are unlocked, built-in IPFS can share pinned images. By default it also downloads and temporarily shares images from recent public posts. Peers may see your IP address and image CIDs. Manage sharing in Community settings.'
      : 'Desktop IPFS can share pinned images while Community is unlocked. Public image requests may reveal your IP address and the requested CID. Manage sharing and downloads in Community settings.');
    $('open').textContent = t(exists ? 'Unlock community' : 'Create a social identity');
    handle($('gate-form'), 'submit', async e => {
      e.preventDefault();
      const password = $('password').value;
      if (!exists && password !== $('confirm-password').value) throw Error(t('Passwords do not match.'));
      $('open').disabled = true;
      try {
        const snapshot = await ipc('open', { password });
        $('gate-form').reset();
        enter(snapshot);
      } finally { $('open').disabled = false; }
    });
    $('password').focus();
  }
  handle($('sync'), 'click', sync);
  // Drops outside the editor must never navigate the WebView to a file or URL.
  for (const kind of ['dragover', 'drop']) window.addEventListener(kind, e => e.preventDefault());
  handle($('menu'), 'click', () => {
    const expanded = $('nav').classList.toggle('expanded');
    $('menu').setAttribute('aria-expanded', String(expanded));
  });
  handle($('search'), 'submit', e => {
    e.preventDefault();
    const q = $('search').querySelector('input').value.trim();
    if (q) search(q);
  });
  handle($('lock'), 'click', async () => {
    await api('lock_wallet');
    window.dispatchEvent(new Event('zecmail-session-unavailable'));
    go('index.html');
  });
  window.addEventListener('zecmail-language-change', () => location.reload());
  window.addEventListener('pagehide', () => {
    clearTimeout(syncTimer);
    observer?.disconnect();
    cache.clear();
  });
  ZID.connect({publish:fields=>change('publish',fields), refresh:async()=>adopt(await ipc('snapshot')),
    history:async()=>{adopt(await ipc('z_history'));schedule(100);}, settings, name});
  ZPromotions.connect({ipc, el, button, dialog, check, forum, detail, scope, adopt, name, snapshot: () => state,
    post: id => model?.posts.get(id), posts: () => [...model.posts.values()],
    confirmed: id => model.confirmed.has(id),
    ownAddress: async () => (await api('receive_unified_address'))?.addr});
  init().catch(error);
})();
