(function () {
    'use strict';

    const panel =
        document.getElementById('contacts-panel');
    const list =
        document.getElementById('contacts-list');
    const status =
        document.getElementById('contacts-status');
    const search =
        document.getElementById('contacts-search');
    const card =
        document.getElementById('contact-card');
    const fingerprint =
        document.getElementById('contact-fingerprint');
    const add =
        document.getElementById('contact-import');

    let contacts = [];
    let revision = 0;
    let busy = false;

    let inspectVersion = 0;
    let inspectTimer;

    const inspection =
        document.getElementById('contact-preview');

    card.addEventListener('input', function () {
        clearTimeout(inspectTimer);

        const current = ++inspectVersion;
        const json = card.value.trim();

        inspection.hidden = !json;
        inspection.textContent = '';

        if (!json) return;

        inspection.textContent = window.ZecI18n.t('Verifying identity card...');

        inspectTimer = setTimeout(async function () {
            try {
                const identity = await api(
                    'mail_contact_inspect',
                    { card: json }
                );

                if (current !== inspectVersion || panel.hidden) return;

                inspection.textContent = identity.alias + '@zecmail';
                if (identity.hpke) {
                    inspection.append(document.createTextNode(' · ' + window.ZecI18n.t('HPKE card')));
                    panel.querySelector('.fingerprint-options').open = true;
                }
                window.ZMailMark?.attach(inspection, identity);
                // Separate fields with actual DOM breaks. Never interpret
                // escape sequences in a verified fingerprint or address.
                for (const line of [
                    window.ZecI18n.t('Valid signature'),
                    '',
                    window.ZecI18n.t('Identity fingerprint:'),
                    identity.fingerprint,
                    '',
                    window.ZecI18n.t('Orchard address:'),
                    identity.address,
                    '',
                    window.ZecI18n.t('A valid signature does not verify a real-world identity.')
                ]) {
                    inspection.append(document.createElement('br'), line);
                }

            } catch (e) {
                if (current !== inspectVersion || panel.hidden) return;

                inspection.textContent =
                    window.ZecI18n.t('Identity card verification failed:') + ' ' + window.ZecI18n.display(e.message);
            }
        }, 350);
    });



    function clear() {
        revision++;
        contacts = [];
        document.getElementById('contact-preview').hidden = true;
        document.getElementById('contact-preview').textContent = '';
        inspectVersion++;
        list.replaceChildren();
        search.value = '';
        card.value = '';
        fingerprint.value = '';
        status.textContent = '';
    }

    function element(tag, cls, text) {
        const el = document.createElement(tag);
        el.className = cls;
        el.textContent = text;
        return el;
    }

    function render() {
        list.replaceChildren();

        const query =
            search.value.trim().toLowerCase();

        const filtered = contacts.filter(function (c) {
            return (
                c.alias.toLowerCase().includes(query)
                || c.fingerprint.includes(query)
            );
        });

        if (!filtered.length) {
            list.appendChild(
                element(
                    'div',
                    'muted',
                    window.ZecI18n.t('No matching contacts')
                )
            );
        }

        filtered.forEach(function (c) {
            const row =
                element('div', 'contact-row', '');

            row.appendChild(
                element(
                    'div',
                    'contact-avatar',
                    c.alias[0].toUpperCase()
                )
            );

            const info =
                element('div', 'contact-info', '');

            const name = element('div', 'contact-name', c.alias + '@zecmail');
            window.ZMailMark?.attach(name, c);
            if (c.hpke) name.append(document.createTextNode(' · HPKE'));
            info.appendChild(name);

            info.appendChild(
                element(
                    'div',
                    'contact-fingerprint',
                    c.fingerprint
                )
            );

            info.appendChild(
                element(
                    'div',
                    'contact-verified',
                    c.fingerprint_checked
        ? window.ZecI18n.t('✓ Valid signature · Fingerprint verified')
        : window.ZecI18n.t('✓ Valid signature · Identity not verified')
                )
            );

            row.appendChild(info);

            const write =
                element(
                    'button',
                    'contact-write',
                    window.ZecI18n.t('Compose')
                );

            write.addEventListener(
                'click',
                function () {
                    // Use the selected card's exact address,
                    // not an ambiguous display alias.
                    document.getElementById(
                        'compose'
                    ).click();

                    const to =
                        document.getElementById('mail-to');

                    to.value = c.address;
                    if (c.hpke) MailPrivacy.requireEncryption();

                    to.dispatchEvent(
                        new Event('input')
                    );

                    panel.hidden = true;
                    clear();
                    to.focus();
                }
            );

            row.appendChild(write);
            list.appendChild(row);
        });

        status.textContent =
            contacts.length + window.ZecI18n.t(' local contacts');
    }

    async function load() {
        if (busy) return;

        const current = revision;
        busy = true;
        add.disabled = true;

        status.textContent = window.ZecI18n.t('Loading contacts...');

        try {
            const rows =
                await api('mail_contacts_get');

            if (current !== revision) return;

            contacts = rows;
            render();

        } catch (e) {
            if (current !== revision) return;

            contacts = [];
            list.replaceChildren();

            status.textContent =
                window.ZecI18n.display(e.message || String(e));

        } finally {
            busy = false;
            add.disabled = false;
        }
    }

    document.getElementById('contacts-open')
        .addEventListener('click', function () {
            if (busy) return;

            if (!panel.hidden) {
                panel.hidden = true;
                clear();
                return;
            }

            panel.hidden = false;
            load();
        });

    search.addEventListener('input', render);

    add.addEventListener('click', async function () {
        if (busy) return;

        const json = card.value.trim();
        const fp =
            fingerprint.value.trim().toLowerCase();

        if (!json || (fp && !/^[a-f0-9]{64}$/.test(fp))) {
            status.textContent =
                window.ZecI18n.t('Paste a public card. For HPKE, enter the full verified fingerprint.');
            return;
        }

        const current = revision;

        busy = true;
        add.disabled = true;

        try {
            const contact = await api(
                'mail_contact_import',
                {
                    card: json,
                    fingerprint: fp
                }
            );

            if (current !== revision) return;

            contacts = contacts.filter(c => c.fingerprint !== contact.fingerprint);
            contacts.push(contact);
            MailPrivacy.contactsChanged();
            window.dispatchEvent(new Event('zecmail-contacts-updated'));

            card.value = '';
            fingerprint.value = '';
            inspectVersion++;
            inspection.hidden = true;
            inspection.textContent = '';

            render();

            status.textContent =
                window.ZecI18n.t('Contact added · ') +
                contacts.length + window.ZecI18n.t(' contacts');

        } catch (e) {
            if (current !== revision) return;

            status.textContent =
                window.ZecI18n.display(e.message || String(e));

        } finally {
            busy = false;
            add.disabled = false;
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
