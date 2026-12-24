/* Render only the wallet's current quote. Keep addresses out of logs and storage. */
(function () {
  'use strict';
  const tr = (en, zh, ko) => ({'zh-CN': zh, 'ko-KR': ko}[ZecI18n.locale()] || en);
  const network = () => tr('Zecnero network fee', 'Zecnero 网络手续费', 'Zecnero 네트워크 수수료');
  const networkNote = () => tr(
    'The network fee has no fixed recipient address. Zecmail does not collect it.',
    '网络手续费没有固定收款地址，Zecmail 不收取这笔费用。',
    '네트워크 수수료에는 고정 수신 주소가 없으며 Zecmail이 받지 않습니다.');
  const service = () => tr('Zecmail service fee now', '本次 Zecmail 服务费', '이번 Zecmail 서비스 요금');
  const zero = '0.00000000 ZMR';
  const total = () => tr('Total spent now', '本次实际支出', '지금 지출할 금액');
  const invalid = () => Error(tr('Invalid fee breakdown. Nothing was sent.',
    '费用明细有误，未发送。', '요금 내역이 올바르지 않아 전송하지 않았습니다.'));

  // Probes can include a ticker. Use integer zats even for large totals.
  function zats(value) {
    const match = typeof value === 'string' && /^(\d{1,12})(?:\.(\d{1,8}))?(?: ZMR)?$/.exec(value);
    if (!match) throw invalid();
    return BigInt(match[1] + (match[2] || '').padEnd(8, '0'));
  }
  function mailLines(q) {
    if (typeof q.recipient !== 'string' || !/^[a-zA-Z0-9]{1,1024}$/.test(q.recipient) ||
        !Number.isInteger(q.fragments) || q.fragments < 1 || q.fragments > 16 ||
        zats(q.fragment_amount) <= 0n || zats(q.fee) <= 0n ||
        zats(q.amount) !== BigInt(q.fragments) * zats(q.fragment_amount) ||
        zats(q.total) !== zats(q.amount) + zats(q.fee)) throw invalid();
    const {t, zmrAmount} = ZecI18n;
    return [
      t('Memo fragments:') + ' ' + q.fragments + ' × ' + zmrAmount(q.fragment_amount),
      t('Recipient amount:') + ' ' + zmrAmount(q.amount),
      t('Destination address:') + '\n' + q.recipient,
      service() + ' · ' + zero,
      network() + ' · ' + zmrAmount(q.fee),
      networkNote(),
      t('Total cost:') + ' ' + zmrAmount(q.total)
    ];
  }

  // ZSOCIAL1 memo outputs transfer no value. List only the public receivers
  // supplied by the wallet, separate from paid outputs and private change.
  function memos(q) {
    if (!Array.isArray(q.memo_addresses) || q.memo_addresses.length !== q.parts ||
        q.memo_addresses.some(a => typeof a !== 'string' || !/^[a-zA-Z0-9]{1,1024}$/.test(a))) throw invalid();
    const details = document.createElement('details');
    details.className = 'fee-memos';
    const title = document.createElement('summary');
    title.textContent = tr('Public memo addresses', '公开备注地址', '공개 메모 주소') +
      ' (' + q.parts + ') · ' + zero;
    details.append(title);
    for (const address of q.memo_addresses) {
      const code = document.createElement('code');
      code.textContent = address;
      details.append(code);
    }
    return details;
  }
  window.ZFees = Object.freeze({mailLines, network, networkNote, service, zero, total, memos});
})();
