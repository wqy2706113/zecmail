(function () {
    'use strict';

    const $ = id => document.getElementById(id);
    const panel = $('outbox-panel');
    const list = $('outbox-list');
    const status = $('outbox-status');

    let busy = false;
    let revision = 0;
    let receipt = null;

    const labels = {
        confirmed: window.ZecI18n.t('Confirmed'),
        pending: window.ZecI18n.t('Broadcast · Awaiting confirmation'),
        check_history: window.ZecI18n.t('Outcome unverified · Do not resend'),
        expiry_check: window.ZecI18n.t('Expired · Check transaction history')
    };

    // Only the transaction acknowledged by this composer owns the banner.
    // Replacing it elsewhere (e.g. a lock failure) detaches its text node.
    function updateReceipt(row) {
        if (!receipt || !receipt.node.isConnected) return;
        const state = row?.status;
        const label = labels[state] || labels.check_history;
        const count = state === 'confirmed' ? ' · ' +
            window.ZecI18n.t('Confirmations: ') + row.confirmations : '';
        const text = label + count + ' · TXID: ' + receipt.txid;
        if (receipt.node.data !== text) receipt.node.data = text;
    }

    window.addEventListener('zecmail-mail-sent', function ({detail}) {
        if (detail?.status !== 'broadcast' || !detail.recorded || !detail.txid) return;
        receipt = {txid: detail.txid, node: document.createTextNode('')};
        $('mail-feedback').replaceChildren(receipt.node);
        updateReceipt({status: 'pending'});
    });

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
        busy = false;
        if (receipt) receipt.node.remove();
        receipt = null;
        panel.hidden = true;
        list.replaceChildren();
        status.textContent = '';
    }

    function render(rows) {
        list.replaceChildren();

        status.textContent =
            rows.length + window.ZecI18n.t(' archived messages');

        if (!rows.length) {
            list.appendChild(element(
                'p', 'muted', window.ZecI18n.t('No sent messages')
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
                window.ZecI18n.t('To: ') + mail.recipient
            ));

            article.appendChild(element(
                'p',
                row.status === 'confirmed'
                    ? 'sent-confirmed'
                    : 'sent-pending',
                labels[row.status] || window.ZecI18n.t('Unknown status')
            ));

            const detail =
                document.createElement('details');

            detail.appendChild(element(
                'summary', '',
                window.ZecI18n.t('View message and transaction')
            ));
            if (mail.version === 1 || mail.version === 2) {
                detail.appendChild(MailPrivacy.badges(mail.version === 2 && Boolean(mail.hpke_recipient)));
            }

            const body = ZMarkdown.render(mail.body, {private:true,hpke:mail.version === 2 && !!mail.hpke_recipient});
            body.classList.add('sent-body');
            detail.appendChild(body);

            detail.appendChild(element(
                'pre', 'sent-meta',
                [
                    'TXID: ' + r.txid,
                    window.ZecI18n.t('Sent at: ') +
                        new Date(
                            r.created * 1000
                        ).toLocaleString(window.ZecI18n.locale()),
                    window.ZecI18n.t('Recipient amount: ') +
                        formatZmr(r.amount) + ' ZMR',
                    window.ZecI18n.t('Network fee: ') +
                        formatZmr(r.fee) + ' ZMR',
                    window.ZecI18n.t('Confirmation height: ') +
                        (row.height ?? '—'),
                    window.ZecI18n.t('Confirmations: ') +
                        row.confirmations,
                    window.ZecI18n.t('Expiry height: ') +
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

            if (receipt) updateReceipt(rows.find(row => row.record.txid === receipt.txid));
            render(rows);

        } catch (e) {
            if (current !== revision) return;

            updateReceipt(null);
            list.replaceChildren();
            status.textContent = window.ZecI18n.display(e.message);

        } finally {
            if (current === revision) busy = false;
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

    window.addEventListener('zecmail-view-changed', function () {
        if (!panel.hidden && panel.classList.contains('inactive-view')) clear();
    });

    window.addEventListener(
        'zecmail-session-unavailable',
        clear
    );

    window.addEventListener('pagehide', function () {
        clearInterval(timer);
        clear();
    });
})();
