(function () {
    'use strict';

    const panel = document.getElementById('compose-panel');
    const to = document.getElementById('mail-to');
    const subject = document.getElementById('mail-subject');
    const body = document.getElementById('mail-body');
    const size = document.getElementById('mail-size');
    const result = document.getElementById('mail-fee-result');
    const preview = document.getElementById('mail-fee-preview');

    let revision = 0;
    let busy = false;

    function clear() {
        revision++;
        to.value = '';
        subject.value = '';
        body.value = '';
        size.textContent = '0 bytes';
        result.textContent = '等待费用计算';
    }

    document.getElementById('compose')
        .addEventListener('click', function () {
            panel.hidden = false;
            to.focus();
        });

    document.getElementById('mail-compose-close')
        .addEventListener('click', function () {
            clear();
            panel.hidden = true;
        });

    function updateSize() {
        revision++;

        const bytes = new TextEncoder().encode(
            subject.value + body.value
        ).length;

        size.textContent = bytes +
            ' bytes（不含身份卡及签名开销）';

        result.textContent = '等待费用计算';
    }

    [to, subject, body].forEach(function (el) {
        el.addEventListener('input', updateSize);
    });

    preview.addEventListener('click', async function () {
        if (busy) return;

        if (!to.value.trim() ||
            !subject.value.trim() ||
            !body.value.trim()) {
            result.textContent = '请填写完整邮件信息';
            return;
        }

        const current = revision;

        busy = true;
        preview.disabled = true;
        result.textContent = '正在计算 Orchard 交易费用…';

        try {
            const quote = await api('mail_fee_probe', {
                req: {
                    to: to.value.trim(),
                    subject: subject.value,
                    body: body.value
                }
            });

            if (current !== revision || panel.hidden) return;

            result.textContent = [
                '签名后邮件编码大小：' + quote.bytes + ' bytes',
                'Memo 分片：' + quote.fragments,
                '接收金额：' + quote.amount + ' ZMR',
                '网络手续费：' + quote.fee + ' ZMR',
                '总支出：' + quote.total + ' ZMR',
                '',
                '仅费用预览，尚未发送交易。'
            ].join('\n');

        } catch (e) {
            if (current !== revision || panel.hidden) return;

            const error = e.message || String(e);

            const funds = error.match(
                /needs\s+([\d.]+)\s+ZMR including the fee,\s+([\d.]+)\s+ZMR is spendable/i
            );

            if (funds) {
                result.textContent = [
                    '邮件费用预估',
                    '',
                    '所需总金额：' + funds[1] + ' ZMR',
                    '可支配余额：' + funds[2] + ' ZMR',
                    '',
                    '当前 Orchard 余额不足。',
                    '请补充可支配余额后重新计算。',
                    '尚未签名或广播资金交易。'
                ].join('\n');
            } else {
                result.textContent =
                    '费用计算失败：' + error;
            }

        } finally {
            busy = false;
            preview.disabled = false;
        }
    });

    window.addEventListener(
        'zecmail-session-unavailable',
        function () {
            clear();
            panel.hidden = true;
        }
    );

    window.addEventListener('pagehide', clear);
})();
