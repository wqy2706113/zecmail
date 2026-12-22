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

    window.zecmailCanChangeLanguage = function () {
        return !busy && !blocked && !preview && !window.zecmailSending;
    };

    function discard(id) {
        if (id) {
            api('mail_send_cancel', { id: id })
                .catch(function () {});
        }
    }

    function clearPreview() {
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

    function invalidate() {
        // Once authorized, the result is tied to the submitted transaction.
        // A contacts update must not invalidate its pending reply.
        if (window.zecmailSending) return;
        clearPreview();
        if (!blocked) status.textContent = '';
    }

    function fields() {
        const body = ZMarkdown.encode($('mail-body'));
        return {
            to: $('mail-to').value.trim(),
            subject: $('mail-subject').value,
            require_hpke: MailPrivacy.requiresHPKE(body),
            reply_fingerprint: MailPrivacy.replyFingerprint(),
            body
        };
    }

    function updateControls() {
        prepare.disabled = busy || blocked;
        confirm.disabled =
            busy || blocked || !preview ||
            (preview.network === 'Mainnet' && !ack.checked);
        cancel.disabled = busy || blocked;

        ['mail-to', 'mail-subject', 'mail-body',
         'mail-compose-close', 'mail-require-hpke'].forEach(function (id) {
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
                window.ZecI18n.t('Please complete all message fields');
            return;
        }

        invalidate();

        const current = revision;

        busy = true;
        updateControls();

        status.textContent =
            window.ZecI18n.t('Preparing Orchard message transaction preview...');

        try {
            const pv = await api(
                'mail_send_preview',
                { req: req }
            );

            if (current !== revision) {
                discard(pv.id);
                return;
            }
            if (req.require_hpke && pv.hpke !== true) {
                discard(pv.id);
                throw new Error('HPKE required. Import the recipient’s signed HPKE card and verify their fingerprint first.');
            }

            preview = pv;

            ack.checked = false;
            warning.hidden = pv.network !== 'Mainnet';

            summary.textContent = [
                window.ZecI18n.t('Network:') + ' ' + pv.network,
                MailPrivacy.protection(pv.hpke),
                ...(pv.hpke === true
                    ? [window.ZecI18n.t('HPKE encrypts each signed message using the recipient’s verified public key.')] : []),
                window.ZecI18n.t('Recipient:') + ' ' + req.to,
                window.ZecI18n.t('Destination address:') + ' ' + pv.recipient,
                window.ZecI18n.t('Subject:') + ' ' + pv.subject,
                '',
                (pv.hpke ? ZAttachments.envelope() : window.ZecI18n.t('Signed message size:')) + ' ' + pv.bytes + window.ZecI18n.t(' bytes'),
                window.ZecI18n.t('Memo fragments:') + ' ' + pv.fragments,
                window.ZecI18n.t('Recipient amount:') + ' ' + window.ZecI18n.zmrAmount(pv.amount),
                window.ZecI18n.t('Network fee:') + ' ' + window.ZecI18n.zmrAmount(pv.fee),
                window.ZecI18n.t('Total cost:') + ' ' + window.ZecI18n.zmrAmount(pv.total),
                window.ZecI18n.t('Transaction expiry height:') + ' ' + pv.expiry_height
            ].join('\n');

            status.textContent =
                window.ZecI18n.t('Transaction preview ready. Not yet broadcast.');

            panel.hidden = false;

        } catch (e) {
            if (current !== revision) return;
            status.textContent = ZAttachments.budgetError(req.body,e.message || String(e)) ||
                window.ZecI18n.display(e.message || String(e));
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
            window.ZecI18n.t('Signing and broadcasting Orchard message transaction...');

        try {
            const result = await api(
                'mail_send_confirm',
                {
                    id: id,
                    mainnetAck: ack.checked
                }
            );

            if (current !== revision) return;

            if (result.status === 'broadcast' && result.recorded) {
                blocked = false;
                status.textContent = '';
                $('mail-body').value = '';
                $('mail-subject').value = '';
                $('mail-body').dispatchEvent(new Event('input'));
                completed = result;
            } else if (result.status === 'broadcast') {
                status.textContent =
                    window.ZecI18n.t('Transaction broadcast. Awaiting confirmation.\nTXID: ') +
                    result.txid +
                    window.ZecI18n.t('\nLocal broadcast record is unconfirmed. Check wallet history.');
            } else {
                status.textContent = [
                    window.ZecI18n.t('Broadcast outcome requires verification. Do not resend.'),
                    'TXID: ' + result.txid,
                    window.ZecI18n.display(result.message || '')
                ].join('\n');
            }

        } catch (e) {
            if (current !== revision) return;

            status.textContent =
                window.ZecI18n.display(e.message) +
                window.ZecI18n.t('\nCheck wallet history before deciding whether to resend.');

        } finally {
            clearPreview();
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
        if (busy || blocked) return;

        invalidate();
        status.textContent = window.ZecI18n.t('Sending cancelled');
        updateControls();
    };

    ['mail-to', 'mail-subject', 'mail-body', 'mail-require-hpke']
        .forEach(function (id) {
            $(id).addEventListener(
                'input',
                invalidate
            );
        });

    $('mail-compose-close')
        .addEventListener('click', invalidate);
    window.addEventListener('zecmail-contacts-updated', invalidate);
    window.addEventListener('zecmail-hpke-permission-changed', invalidate);

    function clearSession() {
        clearPreview();
        status.textContent = '';
    }

    window.addEventListener('zecmail-session-unavailable', clearSession);
    window.addEventListener('pagehide', clearSession);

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
