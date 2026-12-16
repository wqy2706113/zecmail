(function () {
    'use strict';

    const $ = id => document.getElementById(id);
    const panel = $('outbox-panel');
    const list = $('outbox-list');
    const status = $('outbox-status');

    let busy = false;
    let revision = 0;

    const labels = {
        confirmed: '区块已确认',
        pending: '已广播 · 等待区块确认',
        check_history: '发送结果待核查 · 请勿重复发送',
        expiry_check: '已超过有效高度 · 请核查交易历史'
    };

    function element(tag, cls, text) {
        const node = document.createElement(tag);
        node.className = cls;
        node.textContent = String(text ?? '');
        return node;
    }

    function formatZmr(value) {
        const n = BigInt(value);
        return String(n / 100000000n) + '.' +
            String(n % 100000000n).padStart(8, '0');
    }

    function clear() {
        revision++;
        panel.hidden = true;
        list.replaceChildren();
        status.textContent = '';
    }

    function render(rows) {
        list.replaceChildren();

        status.textContent =
            rows.length + ' 封已归档邮件';

        if (!rows.length) {
            list.appendChild(element(
                'p', 'muted', '暂无发件记录'
            ));
            return;
        }

        rows.forEach(function (row) {
            const r = row.record;
            const mail = r.message.payload;

            const article = element(
                'article', 'sent-message', ''
            );

            article.appendChild(element(
                'h3', '', mail.subject
            ));

            article.appendChild(element(
                'p', 'sent-recipient',
                'To: ' + mail.recipient
            ));

            article.appendChild(element(
                'p',
                row.status === 'confirmed'
                    ? 'sent-confirmed'
                    : 'sent-pending',
                labels[row.status] || '状态未知'
            ));

            const detail =
                document.createElement('details');

            detail.appendChild(element(
                'summary', '',
                '查看邮件及链上交易'
            ));

            detail.appendChild(element(
                'pre', 'sent-body', mail.body
            ));

            detail.appendChild(element(
                'pre', 'sent-meta',
                [
                    'TXID: ' + r.txid,
                    '发送时间: ' +
                        new Date(
                            r.created * 1000
                        ).toLocaleString(),
                    '接收金额: ' +
                        formatZmr(r.amount) + ' ZMR',
                    '手续费: ' +
                        formatZmr(r.fee) + ' ZMR',
                    '交易确认高度: ' +
                        (row.height ?? '—'),
                    '确认数: ' +
                        row.confirmations,
                    '有效截止高度: ' +
                        r.expiry_height
                ].join('\n')
            ));

            article.appendChild(detail);
            list.appendChild(article);
        });
    }

    async function refresh() {
        if (busy || panel.hidden) return;

        const current = revision;
        busy = true;

        try {
            const rows = await api(
                'mail_outbox_list'
            );

            if (current !== revision ||
                panel.hidden) return;

            render(rows);

        } catch (e) {
            if (current !== revision) return;

            list.replaceChildren();
            status.textContent = e.message;

        } finally {
            busy = false;
        }
    }

    $('outbox-open').onclick = function () {
        if (!panel.hidden) {
            clear();
            return;
        }

        panel.hidden = false;
        refresh();
    };

    $('outbox-close').onclick = clear;
    $('outbox-refresh').onclick = refresh;

    const timer = setInterval(refresh, 15000);

    window.addEventListener(
        'zecmail-session-unavailable',
        clear
    );

    window.addEventListener('pagehide', function () {
        clearInterval(timer);
        clear();
    });
})();
