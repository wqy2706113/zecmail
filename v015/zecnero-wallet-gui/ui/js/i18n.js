/* ZecMail UI locale only. No network requests and no wallet storage. */
(function () {
  'use strict';
  const catalog = window.ZecMailLocaleCatalog;
  const key = 'zecmail.ui.locale.v1';
  const locales = ['en', 'zh-CN', 'ko'];
  let lang = 'en';
  try { const saved = localStorage.getItem(key); if (locales.includes(saved)) lang = saved; } catch (_) {}
  const originalTitle = document.title;
  const normalize = s => s.trim().replace(/\s+/g, ' ');
  function t(value) {
    if (typeof value !== 'string' || lang === 'en') return value;
    const core = value.trim();
    if (!core) return value;
    const k = Object.prototype.hasOwnProperty.call(catalog, core) ? core : normalize(core);
    if (!Object.prototype.hasOwnProperty.call(catalog, k)) return value;
    const translation = catalog[k][lang === 'zh-CN' ? 0 : 1];
    return value.slice(0, value.indexOf(core)) + translation + value.slice(value.indexOf(core) + core.length);
  }
  // Only called for application-owned messages and display fields.
  // Unknown backend errors remain intact, rather than being hidden or guessed.
  function display(value) {
    if (typeof value !== 'string' || !value) return value;
    if (value === 'Atomic funding note unavailable' || value === 'Atomic funding unavailable') {
      return t('The original V2 funding note is unavailable. Sync the wallet that reserved the order. A note already spent in an older wallet cannot be restored. Never pay the seller directly.');
    }
    if (/^Preview is stale: (?:a shielded note (?:was spent or )?is no longer spendable|an Orchard note is no longer spendable); preview again$/i.test(value)) {
      return t('The funds for this preview are no longer available. Sync and review again. V2 reservations can protect entire Orchard notes.');
    }
    const funds = value.match(/^Not enough spendable funds: this needs ([\d.,]+) ZMR including the fee, ([\d.,]+) ZMR is spendable\.$/);
    if (funds) {
      const detail = lang === 'zh-CN' ? '可用余额不足。含手续费需要 ' + funds[1] + ' ZMR，可用 ' + funds[2] + ' ZMR。'
        : lang === 'ko' ? '사용 가능 잔액이 부족합니다. 수수료 포함 ' + funds[1] + ' ZMR이 필요하며 ' + funds[2] + ' ZMR을 사용할 수 있습니다.'
        : value;
      return detail + ' ' + t('Any funds protected for V2 orders are excluded. Check available funds in the wallet overview.');
    }
    if (lang === 'en') return value.replace(/^Broadcast outcome requires verification\. Do not resend\.Transaction expiry height:(\d+)$/, 'Broadcast outcome requires verification. Do not resend. Transaction expiry height: $1');
    const exact = t(value);
    if (exact !== value) return exact;
    const z = lang === 'zh-CN';
    let m;
    if ((m = value.match(/^Use a passphrase of at least (\d+) characters\.$/))) return z ? `钱包密码至少需要 ${m[1]} 个字符。` : `지갑 암호는 최소 ${m[1]}자여야 합니다.`;
    if ((m = value.match(/^Amount is too small to send; the minimum is ([\d.,]+) ZMR\.$/))) return z ? `金额过小，最低为 ${m[1]} ZMR。` : `금액이 너무 적습니다. 최소 ${m[1]} ZMR입니다.`;
    if ((m = value.match(/^The fee would be ([\d.,]+) ZMR, above the ([\d.,]+) ZMR safety cap\. Nothing was sent\.$/))) return z ? `手续费 ${m[1]} ZMR 超过安全上限 ${m[2]} ZMR。未发送任何交易。` : `수수료 ${m[1]} ZMR가 안전 한도 ${m[2]} ZMR를 초과합니다. 전송되지 않았습니다.`;
    if ((m = value.match(/^Broadcast outcome requires verification\. Do not resend\.\s*Transaction expiry height:\s*(\d+)$/))) return z ? `广播结果需要核查，请勿重复发送。交易截止高度：${m[1]}` : `브로드캐스트 결과를 확인해야 합니다. 다시 보내지 마세요. 거래 만료 높이: ${m[1]}`;
    if ((m = value.match(/^(Synced|Syncing|Scanning your wallet|Waiting for peers) · block ([\d,]+)(?: of ([\d,]+))?$/))) {
      const labels = z ? ['已同步','节点同步中','正在扫描钱包','等待节点连接'] : ['동기화 완료','동기화 중','지갑 스캔 중','피어 대기 중'];
      return labels[['Synced','Syncing','Scanning your wallet','Waiting for peers'].indexOf(m[1])] + ' · ' + (z ? '区块 ' : '블록 ') + m[2] + (m[3] ? ' / ' + m[3] : '');
    }
    if ((m = value.match(/^(\d+) peers?$/))) return m[1] + (z ? ' 个节点连接' : '개 피어');
    if ((m = value.match(/^((?:Public|Your|Custom) node) · (\d+ peers?)$/))) return t(m[1]) + ' · ' + display(m[2]);
    if ((m = value.match(/^The node is on ([\w-]+)$/))) return (z ? '节点网络：' : '노드 네트워크: ') + m[1];
    if ((m = value.match(/^Still scanning: shown as of block ([\d,]+) of ([\d,]+)\. Newer transactions appear as the scan reaches them\.$/))) return z ? `正在扫描：当前显示至区块 ${m[1]} / ${m[2]}。后续交易将在扫描到达后显示。` : `스캔 중: 블록 ${m[1]} / ${m[2]}까지 표시합니다. 이후 거래는 스캔이 도달하면 표시됩니다.`;
    if ((m = value.match(/^Still scanning \(node at block ([\d,]+)\)\. Shown: what the wallet knows so far\.$/))) return z ? `正在扫描（节点高度 ${m[1]}）。仅显示钱包当前已知的数据。` : `스캔 중(노드 블록 ${m[1]}). 지갑에서 현재 확인한 정보만 표시합니다.`;
    if ((m = value.match(/^([\d.,]+ ZMR) pending$/))) return m[1] + (z ? ' 待确认' : ' 확인 대기');
    if ((m = value.match(/^Block reward(, #[\d,]+)?$/))) return t('Block reward') + (m[1] || '');
    if ((m = value.match(/^Sent to (.+)$/))) return (z ? '发送至 ' : '전송 대상: ') + m[1];
    if ((m = value.match(/^Rescanning from block ([\d,]+)\. The status at the bottom left shows the progress\.$/))) return z ? `从区块 ${m[1]} 重新扫描。左下角状态显示进度。` : `블록 ${m[1]}부터 다시 스캔합니다. 왼쪽 아래 상태에 진행률이 표시됩니다.`;
    if ((m = value.match(/^Could not reach the node\. (.+)$/))) return (z ? '无法连接节点。' : '노드에 연결할 수 없습니다. ') + m[1];
    if ((m = value.match(/^The node did not confirm the payment\. (.+)$/))) return (z ? '节点未确认付款。' : '노드가 결제를 확인하지 않았습니다. ') + display(m[1]);
    if ((m = value.match(/^Connected to (.+)$/))) return (z ? '已连接：' : '연결됨: ') + m[1];
    return value;
  }
  function staticText(s) { return t(s); }
  // A fee probe returns amounts with a ticker. Preview amounts can be bare
  // decimal strings. Keep all eight digits exactly as the wallet sent them.
  function zmrAmount(value) {
    const text = String(value);
    return /^\d+(?:\.\d+)?$/.test(text) ? text + ' ZMR' : text;
  }
  function syncControls() {
    document.documentElement.lang = lang;
    document.title = t(originalTitle);
    document.querySelectorAll('[data-zecmail-language]').forEach(el => { el.value = lang; });
  }
  // Only run before any application JS renders wallet data or messages.
  function initialStatic(root) {
    for (const n of Array.from(root.childNodes)) {
      if (n.nodeType === 3) { n.nodeValue = staticText(n.nodeValue); continue; }
      if (n.nodeType !== 1 || /^(SCRIPT|STYLE|TEMPLATE)$/.test(n.tagName)) continue;
      for (const name of ['placeholder','title','aria-label','alt']) {
        if (n.hasAttribute(name)) n.setAttribute(name, staticText(n.getAttribute(name)));
      }
      initialStatic(n);
    }
  }
  window.ZecI18n = Object.freeze({t,display,staticText,syncControls,zmrAmount,locale:()=>lang === 'en' ? 'en-US' : lang === 'ko' ? 'ko-KR' : 'zh-CN'});
  initialStatic(document.body);
  syncControls();
  document.addEventListener('change', e => {
    if (!e.target.matches('[data-zecmail-language]') || !locales.includes(e.target.value)) return;
    const selected = e.target.value;
    if (e.target.id === 'mail-language') {
      const note = document.getElementById('mail-language-note');
      const dirty = ['mail-to','mail-subject','mail-body','contact-card','contact-fingerprint','identity-alias'].some(id => {
        const el = document.getElementById(id);
        return el && el.value.trim();
      });
      const busy = ['mail-fee-preview','contact-import','identity-create','mail-lock'].some(id => {
        const el = document.getElementById(id);
        return el && el.disabled;
      });
      if (dirty || busy || !document.querySelector('#inbox-open[aria-current="page"]') ||
          !window.zecmailCanChangeLanguage || !window.zecmailCanChangeLanguage()) {
        note.hidden = false;
        note.textContent = {en:'Finish pending operations, clear unfinished forms and return to Inbox before changing language.', 'zh-CN':'请先完成待处理操作、清空未完成的表单并返回收件箱。',ko:'진행 중인 작업을 완료하고 미완성 양식을 비운 뒤 받은편지함으로 돌아가세요.'}[lang];
        syncControls();
        return;
      }
      try {
        localStorage.setItem(key, selected);
        if (localStorage.getItem(key) !== selected) throw new Error('Locale not saved');
      } catch (_) {
        note.hidden = false;
        note.textContent = {en:'Could not save language preference.', 'zh-CN':'无法保存语言设置。',ko:'언어 설정을 저장할 수 없습니다.'}[lang];
        syncControls();
        return;
      }
      location.reload();
      return;
    }
    lang = selected;
    try { localStorage.setItem(key, lang); } catch (_) {}
    syncControls();
    window.dispatchEvent(new Event('zecmail-language-change'));
  });
})();
