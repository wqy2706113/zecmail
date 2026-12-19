/* A tip is an ordinary wallet send. Nothing in this file writes a social
 * event, accesses storage, calls a relay, or asks the wallet for a memo. */
(function (root) {
  'use strict';

  // The profile limit is for the full address, including its network prefix.
  // The wallet performs the actual checksum, network and receiver checks.
  const addressPattern = /^(?=.{1,1024}$)nu(?:test|regtest)?1[a-z0-9]{20,}$/i;
  const txPattern = /^[0-9a-f]{64}$/i;
  const invalid = 'Tips require a unified address with an Orchard receiver on this network.';

  // All amounts stay decimal strings. The wallet validates the recipient,
  // selects shielded notes and checks the available balance including fees.
  function amountText(s) {
    if (!/^\d{1,8}(?:\.\d{1,8})?$/.test(s) || !/[1-9]/.test(s)) return '';
    const [whole, fraction = ''] = s.split('.');
    return whole.replace(/^0+(?=\d)/, '') + '.' + fraction.padEnd(8, '0') + ' ZMR';
  }

  class Tip {
    constructor(api, address) {
      this.api = api;
      this.address = address;
      this.state = 'editing';
    }

    async review(amount) {
      if (this.state !== 'editing') return;
      if (!addressPattern.test(this.address)) throw new Error(invalid);
      if (!amountText(amount)) throw new Error('amountError');
      this.state = 'checking';
      const req = { to: this.address, amount, max: false, memo: null, fromShielded: true, tip: true };
      try {
        const quote = await this.api('send_preview', { req });
        if (this.state !== 'checking' || !quote.id || quote.to !== this.address ||
            quote.amount !== amountText(amount) || quote.kind !== 'shielded' ||
            quote.sweep || quote.memo || quote.inputs !== '0' || !quote.fee || !quote.total) {
          if (quote.id) await this.api('send_cancel', { id: quote.id });
          throw new Error('mismatch');
        }
        this.quote = quote;
        this.state = 'pending';
      } catch (e) {
        if (this.state === 'checking') this.state = 'editing';
        throw e;
      }
    }

    async cancel() {
      if (this.state === 'checking') this.state = 'cancelled';
      if (this.state !== 'pending') return;
      this.state = 'cancelled';
      await this.api('send_cancel', { id: this.quote.id });
    }

    // Sole caller is the distinct confirmation button. An uncertain result
    // must never lead to reissuing a send, even after an IPC timeout.
    async confirm() {
      if (this.state !== 'pending') return;
      this.state = 'broadcasting';
      try {
        const txid = await this.api('send_confirm', { id: this.quote.id });
        if (!txPattern.test(txid)) {
          this.state = 'unknown';
          return;
        }
        this.txid = txid;
        this.state = 'broadcast';
      } catch (e) {
        const message = e.message || '';
        const match = message.match(/^Broadcast requires verification\. TXID: ([a-f0-9]{64})\./i);
        if (match) this.txid = match[1];
        // Only definitive pre-broadcast failures may be presented as failed.
        if (/^(This preview is no longer valid|Preview is stale|The wallet is locked|Not ready to send yet|Not enough spendable funds|Could not download the Sapling parameters)/.test(message)) {
          this.state = 'failed';
          this.error = message;
        } else {
          this.state = 'unknown';
        }
      }
    }

    async refresh() {
      if (!this.txid) return;
      const { rows } = await this.api('wallet_history');
      const row = rows.find(r => r.txid === this.txid);
      if (row && row.height != null && row.confirmations > 0) {
        this.state = 'confirmed';
        this.confirmations = row.confirmations;
      } else if (this.state === 'confirmed') {
        // A reorg or rescan may remove a previously observed confirmation.
        this.state = 'unknown';
      }
    }
  }

  if (typeof module !== 'undefined' && module.exports) {
    module.exports = Tip;
    return;
  }

  const strings = {
    title: ['Shielded tip', '隐私打赏', '보호된 후원'],
    recipient: ['Recipient', '接收地址', '받는 주소'],
    available: ['Shielded balance', '可用隐私余额', '사용 가능한 보호 잔액'],
    amount: ['Amount', '金额', '금액'],
    fee: ['Network fee', '网络手续费', '네트워크 수수료'],
    total: ['Total', '合计', '합계'],
    review: ['Review tip', '预览打赏', '후원 검토'],
    confirm: ['Confirm and broadcast', '确认并广播', '확인 후 전송'],
    cancel: ['Cancel', '取消', '취소'],
    close: ['Close', '关闭', '닫기'],
    checked: ['I checked the address and total.', '我已核对地址与总额。', '주소와 총액을 확인했습니다.'],
    checking: ['Checking balance and fee…', '正在核对余额和手续费…', '잔액과 수수료 확인 중…'],
    pending: ['Awaiting approval', '待确认', '승인 대기 중'],
    broadcasting: ['Signing and broadcasting…', '签名及广播中…', '서명 및 전송 중…'],
    broadcast: ['Broadcast · awaiting inclusion', '已广播，等待上链', '전송 완료 · 블록 포함 대기 중'],
    confirmed: ['Confirmed', '已确认', '확인됨'],
    failed: ['Failed', '失败', '실패'],
    unknown: ['Result uncertain. Check wallet history before sending again.', '结果待核实。请先核对钱包历史，切勿重复发送。', '결과가 불확실합니다. 다시 보내기 전에 지갑 내역을 확인하세요.'],
    amountError: ['Enter a positive amount with up to 8 decimal places.', '请输入大于零的金额，最多 8 位小数。', '소수점 이하 최대 8자리의 양수를 입력하세요.'],
    mismatch: ['The preview does not match this tip. Nothing was sent.', '预览与打赏不符，未发送。', '미리보기가 후원 내용과 달라 전송하지 않았습니다.'],
    [invalid]: [invalid, '请使用本网络含 Orchard 接收方的统一地址。', '이 네트워크의 Orchard 수신자가 포함된 통합 주소를 사용하세요.'],
    safety: ['Verify the full address independently. Payments cannot be reversed. The wallet may retry the same signed transaction after approval.',
      '请另行核对完整地址。付款不可撤销。授权后，钱包可能重播同一笔已签名交易。',
      '전체 주소를 별도로 확인하세요. 결제는 취소할 수 없습니다. 승인하면 지갑에서 동일한 서명 거래를 재전송할 수 있습니다.'],
    history: ['Follow this transaction in Wallet → History. No receipt is posted to Community.',
      '可在钱包 → 历史记录中查看交易。社区不会发布交易回执。', '지갑 → 내역에서 거래를 확인하세요. 커뮤니티에는 영수증이 게시되지 않습니다.'],
    another: ['New tip', '再次打赏', '새 후원'],
    stale: ['History unavailable. Do not resend.', '暂时无法核实历史，请勿重复发送。', '내역을 확인할 수 없습니다. 다시 보내지 마세요.']
  };
  function t(key) {
    const i = { 'en-US': 0, 'zh-CN': 1, 'ko-KR': 2 }[root.ZecI18n.locale()] || 0;
    return Object.hasOwn(strings, key) ? strings[key][i] : root.ZecI18n.display(key);
  }

  function el(tag, text, cls) {
    const node = document.createElement(tag);
    if (text) node.textContent = text;
    if (cls) node.className = cls;
    return node;
  }
  function button(text, handler, cls) {
    const b = el('button', text, cls);
    b.type = 'button';
    b.addEventListener('click', handler);
    return b;
  }

  // In-memory only. The wallet remains the authoritative history after
  // navigation, and public profiles never include payer IDs or tip amounts.
  const recent = new Map();
  root.communityTip = async function (address) {
    if (document.querySelector('.zm-tip[open]')) return;
    const dialog = el('dialog', '', 'zm-tip');
    dialog.setAttribute('aria-label', t('title'));
    const status = el('p', '', 'tip-status');
    status.setAttribute('role', 'status');
    const content = el('div', '', 'tip-content');
    const actions = el('div', '', 'tip-actions');
    const close = button(t('cancel'), () => dialog.close());
    actions.append(close);
    dialog.append(el('h2', t('title')), status, content, actions);
    document.body.append(dialog);
    dialog.showModal();
    let timer, tip;
    dialog.addEventListener('cancel', e => {
      if (tip?.state === 'broadcasting') e.preventDefault();
    });
    dialog.addEventListener('close', () => {
      clearTimeout(timer);
      tip?.cancel().catch(() => {});
      dialog.remove();
    }, { once: true });
    try {
      if (typeof address !== 'string' || !addressPattern.test(address)) throw new Error(invalid);
      const ov = await root.api('wallet_overview');
      if (!dialog.open) return;
      const key = ov.network + '/' + address;
      tip = recent.get(key) || new Tip(root.api, address);
      function row(label, value) {
        const line = el('div', '', 'tip-row');
        line.append(el('span', label), el('strong', value));
        content.append(line);
      }
      function header() {
        content.replaceChildren(el('small', ov.network + ' · ' + t('recipient')), el('code', address));
      }
      function preview() {
        header();
        row(t('amount'), tip.quote.amount);
        row(t('fee'), tip.quote.fee);
        row(t('total'), tip.quote.total);
      }
      async function tracking() {
        if (!dialog.open) return;
        preview();
        close.textContent = t('close');
        actions.replaceChildren(close);
        close.disabled = false;
        status.textContent = t(tip.state);
        if (tip.error) content.append(el('p', t(tip.error)));
        content.append(el('p', t('history')));
        if (!tip.txid) return;
        content.append(el('code', tip.txid));
        try {
          await tip.refresh();
          if (!dialog.open) return;
          status.textContent = t(tip.state);
          if (tip.state === 'confirmed') {
            status.textContent += ' · ' + tip.confirmations;
            actions.append(button(t('another'), () => {
              recent.delete(key);
              dialog.close();
              root.communityTip(address);
            }));
            return;
          }
        } catch (_) {
          status.textContent = t('stale');
        }
        if (dialog.open) timer = setTimeout(tracking, 10000);
      }
      if (tip.state !== 'editing') return tracking();
      header();
      row(t('available'), ov.shieldedTotal);
      const label = el('label', t('amount') + ' · ZMR');
      const amount = el('input');
      amount.inputMode = 'decimal';
      amount.maxLength = 17;
      amount.autocomplete = 'off';
      amount.placeholder = '0.00';
      label.append(amount);
      const presets = el('div', '', 'tip-presets');
      for (const value of ['0.01', '0.1', '1']) {
        presets.append(button(value, () => { amount.value = value; amount.focus(); }));
      }
      content.append(label, presets);
      amount.focus();
      const review = button(t('review'), async () => {
        if (tip.state !== 'editing') return;
        review.disabled = amount.disabled = presets.inert = true;
        status.textContent = t('checking');
        try {
          await tip.review(amount.value.trim());
          if (!dialog.open || tip.state !== 'pending') return;
          status.textContent = t('pending');
          preview();
          const checked = el('input');
          checked.type = 'checkbox';
          const verified = el('label', '', 'tip-checked');
          verified.append(checked, t('checked'));
          content.append(el('p', t('safety')), verified);
          close.focus();
          const confirm = button(t('confirm'), async () => {
            if (!checked.checked || tip.state !== 'pending') return;
            checked.disabled = confirm.disabled = close.disabled = true;
            status.textContent = t('broadcasting');
            await tip.confirm();
            if (tip.state !== 'failed') recent.set(key, tip);
            await tracking();
          }, 'tip-approve');
          confirm.disabled = true;
          checked.addEventListener('change', () => { confirm.disabled = !checked.checked; });
          actions.replaceChildren(close, confirm);
        } catch (e) {
          review.disabled = amount.disabled = presets.inert = false;
          status.textContent = t('failed') + ' · ' + t(e.message);
        }
      }, 'tip-approve');
      actions.append(review);
    } catch (e) {
      status.textContent = t('failed') + ' · ' + t(e.message);
    }
  };
})(globalThis);
