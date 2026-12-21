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
      if (active && data && Number.isSafeInteger(data.seconds)) {
        current = data;
        document.dispatchEvent(new CustomEvent('zid-tick',{detail:data}));
      }
    } catch (_) { current = null; }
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
    document.dispatchEvent(new Event('zid-change'));
  }
  addEventListener('pagehide',close);
  addEventListener('zecmail-session-unavailable',close);
})(window);
