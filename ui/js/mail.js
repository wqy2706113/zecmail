(function () {
    'use strict';

    const messages =
        document.getElementById('messages');

    const status =
        document.getElementById('status');

    let busy = false;
    let closed = false;
    let selectedKey = null;
    let lastRows = null;

    function mailKey(mail) {
        return mail.txid + ':' + mail.id;
    }

    function safeText(value) {
        return String(value || '').replace(
            /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g,
            '\uFFFD'
        );
    }

    function element(tag, cls, value) {
        const node = document.createElement(tag);
        node.className = cls;
        node.textContent = safeText(value);
        return node;
    }

    function render(rows) {
        messages.replaceChildren();

        if (!rows.length) {
            messages.appendChild(
                element(
                    'div',
                    'empty',
                    '暂无已确认的签名邮件'
                )
            );
            return;
        }


        if (!rows.some(m => mailKey(m) === selectedKey)) {
            selectedKey = mailKey(rows[0]);
        }

        const layout = element('div', 'mail-layout', '');
        const list = element('div', 'mail-list', '');
        const reader = element('div', 'mail-reader', '');

        rows.forEach(function (mail) {
            const key = mailKey(mail);
            const button = element(
                'button', 'mail-list-item', ''
            );

            button.type = 'button';

            if (key === selectedKey) {
                button.classList.add('selected');
            }

            button.appendChild(
                element('span', 'list-sender', mail.sender)
            );

            button.appendChild(
                element('span', 'list-subject', mail.subject)
            );

            button.appendChild(
                element(
                    'span',
                    'list-snippet',
                    mail.body.slice(0, 90)
                )
            );

            button.onclick = function () {
                selectedKey = key;
                render(rows);
            };

            list.appendChild(button);
        });

        layout.appendChild(list);
        layout.appendChild(reader);
        messages.appendChild(layout);

        rows.filter(
            mail => mailKey(mail) === selectedKey
        ).forEach(function (mail) {

            const item =
                element('article', 'message', '');

            item.appendChild(
                element('h3', '', mail.subject)
            );

            item.appendChild(
                element(
                    'div',
                    'mail-sender',
                    mail.sender
                )
            );

            item.appendChild(
                element(
                    'div',
                    'mail-signature',
                    '✓ 数字签名有效 · 真实身份需独立核对'
                )
            );

            item.appendChild(
                element(
                    'div',
                    'body',
                    mail.body
                )
            );

            const technical =
                document.createElement('details');

            technical.className = 'mail-technical';

            technical.appendChild(
                element(
                    'summary',
                    'meta',
                    '查看身份指纹与链上交易'
                )
            );

            technical.appendChild(
                element(
                    'pre',
                    'meta',
                    [
                        'Fingerprint: ' + mail.fingerprint,
                        'TXID: ' + mail.txid,
                        'Block: ' + mail.height,
                        'Confirmations: ' + mail.confirmations,
                        'Memo fragments: ' + mail.fragments
                    ].join('\n')
                )
            );

            item.appendChild(technical);

            const reply =
                element('button', 'mail-reply', '回复邮件');

            reply.onclick = function () {
                document.getElementById('compose').click();

                const to =
                    document.getElementById('mail-to');

                const subject =
                    document.getElementById('mail-subject');

                to.value = mail.reply_address;

                subject.value =
                    mail.subject.startsWith('Re: ')
                        ? mail.subject
                        : 'Re: ' + mail.subject;

                to.dispatchEvent(new Event('input'));
                subject.dispatchEvent(new Event('input'));

                document.getElementById('mail-body').focus();
            };

            item.appendChild(reply);
            reader.appendChild(item);
        });
    }

    async function refresh() {
        if (busy || closed || window.zecmailSending) return;

        busy = true;

        try {
            const rows =
                await api('mail_inbox_probe');

            if (closed) return;

            const snapshot = JSON.stringify(rows);

            if (snapshot !== lastRows) {
                render(rows);
                lastRows = snapshot;
            }

            status.textContent =
                '钱包已解锁 · ' + rows.length + ' 封邮件';

        } catch (e) {
            if (window.zecmailSending &&
                e.message !== 'The wallet is locked.') {
                return;
            }

            lastRows = null;
            selectedKey = null;
            messages.replaceChildren();

            window.dispatchEvent(
                new Event('zecmail-session-unavailable')
            );

            if (closed) return;

            if (e.message === 'The wallet is locked.') {
                closed = true;
                go('index.html');
                return;
            }

            status.textContent = '读取失败';

        } finally {
            busy = false;
        }
    }

    document.getElementById('refresh')
        .addEventListener('click', refresh);

    const timer = setInterval(refresh, 3000);

    window.addEventListener('pagehide', function () {
        closed = true;
        clearInterval(timer);
        messages.replaceChildren();
    });

    refresh();
})();
