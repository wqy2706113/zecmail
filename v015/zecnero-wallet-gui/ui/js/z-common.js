/* The native vault meters elapsed time. No browser clock or balance is sent. */
(function (root) {
  'use strict';
  const page = location.pathname.split('/').pop();
  const call = op => root.api('community', {req:{op}});
  const T = (en,zh,ko) => ({'zh-CN':zh,'ko-KR':ko}[root.ZecI18n.locale()] || en);
  const short = id => '#' + id.slice(0,8).toUpperCase();
  const mark = () => {
    const n = document.createElement('span');
    n.className = 'zi-verified';
    n.textContent = 'Z ✓';
    n.title = T('Signed Z avatar ownership · no real-name check','已验证 Z 头像持有权，不代表实名认证','서명된 Z 아바타 소유권 · 실명 인증 아님');
    n.setAttribute('aria-label', n.title);
    return n;
  };
  let active = true, cards = [], pulseRunning = false, current;
  // An explicit trip to the feed is acknowledged there, after unlocking.
  // No identity, block height or unread state is persisted in the WebView.
  const capped = n => Number.isSafeInteger(n) && n > 0 ? Math.min(n, 99) : 0;
  const unreadLabel = n => T('Community · ' + n + ' unread', '社区 · ' + n + ' 条未读', '커뮤니티 · 읽지 않음 ' + n + '개');
  function paintUnread(button, value) {
    if (!button) return;
    const count = capped(value);
    let badge = button.querySelector('.community-unread');
    if (!count) {
      badge?.remove();
      button.removeAttribute('aria-label');
      return;
    }
    if (!badge) {
      badge = document.createElement('strong');
      badge.className = 'community-unread';
      badge.setAttribute('aria-hidden','true');
      button.append(badge);
    }
    badge.textContent = String(count);
    button.setAttribute('aria-label', unreadLabel(count));
  }
  root.CommunityUnread = Object.freeze({entry:'community.html#feed', paint:paintUnread, label:unreadLabel});

  // The wallet and inbox read only the native counter. The native reader
  // owns sync, so this poll never takes progress intended for the feed.
  let unreadTimer, unreadBusy = false, lastUnread = 0;
  function showUnread(n) {
    const count = capped(n);
    if (count === lastUnread) return;
    lastUnread = count;
    if (page === 'mail.html') paintUnread(document.getElementById('community-open'), count);
    if (page === 'wallet.html') document.dispatchEvent(new CustomEvent('community-unread', {detail:count}));
  }
  async function pollUnread() {
    if (!active || !unreadTimer || document.hidden || unreadBusy) return;
    unreadBusy = true;
    try {
      const result = await call('unread');
      if (active && unreadTimer) showUnread(result?.count);
    } catch (_) { showUnread(0); }
    finally { unreadBusy = false; }
  }
  function watchUnread(enabled) {
    if (page !== 'mail.html' && page !== 'wallet.html') return;
    if (enabled && !unreadTimer) {
      unreadTimer = setInterval(pollUnread, 5000);
      document.addEventListener('visibilitychange', pollUnread);
      pollUnread();
    } else if (!enabled && unreadTimer) {
      clearInterval(unreadTimer);
      unreadTimer = undefined;
      document.removeEventListener('visibilitychange', pollUnread);
      showUnread(0);
    }
  }
  function mailBadge({key,fingerprint}) {
    if (!active || !/^[0-9a-f]{64}$/.test(key) || !/^[0-9a-f]{64}$/.test(fingerprint)) return null;
    const c = cards.find(x=>x.key===key && x.fingerprint===fingerprint);
    if (!c || !root.ZPixel.valid(c.pixels)) return null;
    const el = mark();
    el.prepend(root.ZPixel.avatar(c.pixels,20));
    el.title += ' · '+short(c.id);
    return el;
  }
  async function pulse() {
    if (!active || pulseRunning) return;
    pulseRunning = true;
    try {
      const data = await call('z_pulse');
      if (active) watchUnread(data?.unread_available === true);
      if (active && data && Number.isSafeInteger(data.seconds)) {
        current = data;
        document.dispatchEvent(new CustomEvent('zid-tick',{detail:data}));
      }
    } catch (_) { current = null; watchUnread(false); }
    finally { pulseRunning = false; }
  }
  async function loadCards() {
    if (!active || page!=='mail.html') return;
    const rows = await call('z_cards').catch(()=>[]);
    if (!active) return;
    cards = Array.isArray(rows)?rows:[];
    document.dispatchEvent(new Event('zid-change'));
  }
  root.ZID = {mark, short, T, mailBadge, pulse, clock:()=>current,
    open:()=>root.go('community.html?view=zid')};
  if(page==='mail.html') loadCards();
  if(page!=='community.html') pulse();
  const id = setInterval(()=>{pulse();loadCards();},30000);
  function close(){
    active=false; clearInterval(id); current=null; cards=[];
    watchUnread(false);
    document.dispatchEvent(new Event('zid-change'));
  }
  addEventListener('pagehide',close);
  addEventListener('zecmail-session-unavailable',close);
})(window);
