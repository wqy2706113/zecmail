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

    // Identity, contact and inbox cards all come from native verification.
    // Match their full signing key, never the alias, address or visible label.
    // Weak references release the link when the row is cleared or replaced.
    const marks = new WeakMap();
    function refreshMark(slot) {
        slot.replaceChildren();
        const link = marks.get(slot);
        if (!link || !window.ZID?.mailBadge) return;
        try {
            const badge = window.ZID.mailBadge(link);
            if (badge) slot.append(badge);
        } catch (_) {
            // Optional community data may be unavailable while reading mail.
        }
    }
    window.ZMailMark = Object.freeze({
        attach(node, identity) {
            const key = identity?.public_key;
            const fingerprint = identity?.fingerprint;
            if (!/^[a-f0-9]{64}$/.test(key) || !/^[a-f0-9]{64}$/.test(fingerprint)) return;
            const slot = document.createElement('span');
            slot.className = 'z-mail-mark';
            marks.set(slot, { key, fingerprint });
            node.append(slot);
            refreshMark(slot);
        }
    });
    document.addEventListener('zid-change', () => {
        if (!closed) document.querySelectorAll('.z-mail-mark').forEach(refreshMark);
    });
    window.addEventListener('zecmail-session-unavailable', () => {
        document.querySelectorAll('.z-mail-mark').forEach(slot => {
            marks.delete(slot);
            slot.remove();
        });
    });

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
                    window.ZecI18n.t('No confirmed signed messages')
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

            const sender = element('span', 'list-sender', '');
            sender.append(element('span', 'z-mail-alias', mail.sender));
            if (mail.verified === true) window.ZMailMark.attach(sender, mail);
            button.appendChild(sender);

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

            const sender = element('div', 'mail-sender', mail.sender);
            if (mail.verified === true) window.ZMailMark.attach(sender, mail);
            item.appendChild(sender);

            item.appendChild(
                element(
                    'div',
                    'mail-signature',
                    window.ZecI18n.t('✓ Valid signature · Verify identity independently')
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
                    window.ZecI18n.t('View fingerprint and transaction')
                )
            );

            technical.appendChild(
                element(
                    'pre',
                    'meta',
                    [
                        window.ZecI18n.t('Fingerprint: ') + mail.fingerprint,
                        'TXID: ' + mail.txid,
                        window.ZecI18n.t('Block: ') + mail.height,
                        window.ZecI18n.t('Confirmations: ') + mail.confirmations,
                        window.ZecI18n.t('Memo fragments: ') + mail.fragments
                    ].join('\n')
                )
            );

            item.appendChild(technical);

            const reply =
                element('button', 'mail-reply', window.ZecI18n.t('Reply'));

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
                window.ZecI18n.t('Wallet unlocked · ') + rows.length + window.ZecI18n.t(' messages');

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

            status.textContent = window.ZecI18n.t('Failed to load');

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
