(function () {
    'use strict';

    const panel = document.getElementById('compose-panel');
    const to = document.getElementById('mail-to');
    const subject = document.getElementById('mail-subject');
    const body = document.getElementById('mail-body');
    const markdown = ZMarkdown.editor(body, {private:true,mail:true});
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
        document.getElementById('mail-require-hpke').checked = false;
        markdown.reset();
        size.textContent = window.ZecI18n.t('0 bytes');
        result.textContent = window.ZecI18n.t('Awaiting fee estimate');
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
            subject.value + ZMarkdown.encode(body)
        ).length;

        size.textContent = bytes +
            window.ZecI18n.t(' bytes (excluding identity card and signature overhead)');

        result.textContent = window.ZecI18n.t('Awaiting fee estimate');
    }

    [to, subject, body, document.getElementById('mail-require-hpke')].forEach(function (el) {
        el.addEventListener('input', updateSize);
    });

    preview.addEventListener('click', async function () {
        if (busy) return;

        if (!to.value.trim() ||
            !subject.value.trim() ||
            !body.value.trim()) {
            result.textContent = window.ZecI18n.t('Please complete all message fields');
            return;
        }

        const current = revision;

        busy = true;
        preview.disabled = true;
        result.textContent = window.ZecI18n.t('Estimating Orchard transaction fees…');
        const encoded = ZMarkdown.encode(body);

        try {
            if (!encoded.trim()) {
                result.textContent = window.ZecI18n.t('Please complete all message fields');
                return;
            }
            const requireHPKE = MailPrivacy.requiresHPKE(encoded);
            const quote = await api('mail_fee_probe', {
                req: {
                    to: to.value.trim(),
                    subject: subject.value,
                    require_hpke: requireHPKE,
                    reply_fingerprint: MailPrivacy.replyFingerprint(),
                    body: encoded
                }
            });

            if (current !== revision || panel.hidden) return;
            if (requireHPKE && quote.hpke !== true) {
                throw new Error('HPKE required. Import the recipient’s signed HPKE card and verify their fingerprint first.');
            }

            result.textContent = [
                MailPrivacy.protection(quote.hpke),
                (quote.hpke ? ZAttachments.envelope() : window.ZecI18n.t('Encoded message size after signing:')) + ' ' + quote.bytes + window.ZecI18n.t(' bytes'),
                window.ZecI18n.t('Memo fragments:') + ' ' + quote.fragments,
                window.ZecI18n.t('Recipient amount:') + ' ' + window.ZecI18n.zmrAmount(quote.amount),
                window.ZecI18n.t('Network fee:') + ' ' + window.ZecI18n.zmrAmount(quote.fee),
                window.ZecI18n.t('Total cost:') + ' ' + window.ZecI18n.zmrAmount(quote.total),
                '',
                window.ZecI18n.t('Fee estimate only. No transaction has been sent.')
            ].join('\n');

        } catch (e) {
            if (current !== revision || panel.hidden) return;

            const error = e.message || String(e);

            const funds = error.match(
                /^Not enough spendable funds: this needs ([\d.,]+) ZMR including the fee, ([\d.,]+) ZMR is spendable\.$/
            );

            if (funds) {
                result.textContent = [
                    window.ZecI18n.t('Estimated Message Cost'),
                    '',
                    window.ZecI18n.t('Required total:') + ' ' + funds[1] + ' ZMR',
                    window.ZecI18n.t('Orchard funds available for this message') + ' · ' + funds[2] + ' ZMR',
                    '',
                    window.ZecI18n.t('Insufficient Orchard balance.'),
                    window.ZecI18n.t('Any funds protected for V2 orders are excluded. Check available funds in the wallet overview.'),
                    window.ZecI18n.t('Add spendable funds and estimate again.'),
                    window.ZecI18n.t('No transaction has been signed or broadcast.')
                ].join('\n');
            } else {
                result.textContent = ZAttachments.budgetError(encoded,error) ||
                    window.ZecI18n.t('Fee estimation failed:') + ' ' + window.ZecI18n.display(error);
            }

        } finally {
            busy = false;
            preview.disabled = false;
        }
    });

    window.addEventListener('zecmail-hpke-permission-changed',updateSize);
    window.addEventListener(
        'zecmail-session-unavailable',
        function () {
            clear();
            panel.hidden = true;
        }
    );

    window.addEventListener('pagehide', clear);
})();
