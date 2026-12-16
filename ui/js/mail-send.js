(function () {
    'use strict';

    const $ = id => document.getElementById(id);

    const prepare = $('mail-send-prepare');
    const confirm = $('mail-send-confirm');
    const cancel = $('mail-send-cancel');
    const panel = $('mail-send-panel');
    const summary = $('mail-send-summary');
    const status = $('mail-send-status');


    const ack = $('mainnet-ack');
    const warning = $('mainnet-warning');

    let preview = null;
    let revision = 0;
    let busy = false;
    let blocked = false;

    function discard(id) {
        if (id) {
            api('mail_send_cancel', { id: id })
                .catch(function () {});
        }
    }

    function invalidate() {
        revision++;

        if (preview) {
            discard(preview.id);
        }

        preview = null;
        panel.hidden = true;
        summary.textContent = '';
        ack.checked = false;
        warning.hidden = true;
        confirm.disabled = true;
    }

    function fields() {
        return {
            to: $('mail-to').value.trim(),
            subject: $('mail-subject').value,
            body: $('mail-body').value
        };
    }

    function updateControls() {
        prepare.disabled = busy || blocked;
        confirm.disabled =
            busy || blocked || !preview ||
            (preview.network === 'Mainnet' && !ack.checked);
        cancel.disabled = busy;

        ['mail-to', 'mail-subject', 'mail-body',
         'mail-compose-close'].forEach(function (id) {
            $(id).disabled = busy && blocked;
        });

        ack.disabled = busy;
    }

    prepare.onclick = async function () {
        if (busy || blocked) return;

        const req = fields();

        if (!req.to ||
            !req.subject.trim() ||
            !req.body.trim()) {
            status.textContent =
                '请填写完整邮件信息';
            return;
        }

        invalidate();

        const current = revision;

        busy = true;
        updateControls();

        status.textContent =
            '正在构建 Orchard 邮件交易预览...';

        try {
            const pv = await api(
                'mail_send_preview',
                { req: req }
            );

            if (current !== revision) {
                discard(pv.id);
                return;
            }

            preview = pv;

            ack.checked = false;
            warning.hidden = pv.network !== 'Mainnet';

            summary.textContent = [
                '当前网络：' + pv.network,
                '收件人：' + req.to,
                '实际接收地址：' + pv.recipient,
                '主题：' + pv.subject,
                '',
                '签名后大小：' + pv.bytes + ' bytes',
                'Memo 分片：' + pv.fragments,
                '接收金额：' + pv.amount + ' ZMR',
                '网络手续费：' + pv.fee + ' ZMR',
                '总支出：' + pv.total + ' ZMR',
                '交易有效截止高度：' + pv.expiry_height
            ].join('\n');

            status.textContent =
                '交易预览已生成，尚未广播。';

            panel.hidden = false;

        } catch (e) {
            if (current !== revision) return;
            status.textContent = e.message;
        } finally {
            busy = false;
            updateControls();
        }
    };

    confirm.onclick = async function () {
        if (busy || blocked || !preview) return;

        if (preview.network === 'Mainnet' && !ack.checked) {
            return;
        }

        const id = preview.id;
        const current = revision;

        preview = null;
        busy = true;
        blocked = true;

        window.zecmailSending = true;
        document.body.classList.add('is-sending');

        let completed = null;

        updateControls();

        status.textContent =
            '正在签署并广播 Orchard 邮件交易...';

        try {
            const result = await api(
                'mail_send_confirm',
                {
                    id: id,
                    mainnetAck: ack.checked
                }
            );

            if (current !== revision) return;

            panel.hidden = true;

            if (result.status === 'broadcast') {
                status.textContent =
                    '交易已广播，等待区块确认。\nTXID: '
                    + result.txid;

                if (result.recorded) {
                    $('mail-body').value = '';
                    $('mail-subject').value = '';

                    $('mail-body').dispatchEvent(
                        new Event('input')
                    );

                    blocked = false;
                    completed = result;
                } else {
                    status.textContent +=
                        '\n本地广播记录未确认，请检查钱包历史。';
                }

            } else {
                status.textContent = [
                    '广播结果需要核查，请勿重复发送。',
                    'TXID: ' + result.txid,
                    result.message || ''
                ].join('\n');
            }

        } catch (e) {
            if (current !== revision) return;

            status.textContent =
                e.message +
                '\n请检查钱包历史后再决定是否重新发送。';

        } finally {
            busy = false;
            window.zecmailSending = false;
            document.body.classList.remove('is-sending');

            updateControls();

            if (completed) {
                window.dispatchEvent(
                    new CustomEvent(
                        'zecmail-mail-sent',
                        { detail: completed }
                    )
                );
            }
        }
    };

    cancel.onclick = function () {
        if (busy) return;

        invalidate();
        status.textContent = '发送已取消';
        updateControls();
    };

    ['mail-to', 'mail-subject', 'mail-body']
        .forEach(function (id) {
            $(id).addEventListener(
                'input',
                invalidate
            );
        });

    $('mail-compose-close')
        .addEventListener('click', invalidate);

    window.addEventListener(
        'zecmail-session-unavailable',
        invalidate
    );

    window.addEventListener(
        'pagehide',
        invalidate
    );

    window.addEventListener(
        'zecmail-view-changed',
        function () {
            if (!window.zecmailSending) {
                invalidate();
                updateControls();
            }
        }
    );

    ack.addEventListener('change', updateControls);

    updateControls();
})();
