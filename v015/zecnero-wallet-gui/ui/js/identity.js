(function () {
    'use strict';

    const panel =
        document.getElementById('identity-panel');
    const form =
        document.getElementById('identity-create-form');
    const details =
        document.getElementById('identity-details');
    const status =
        document.getElementById('identity-status');
    const alias =
        document.getElementById('identity-alias');
    const create =
        document.getElementById('identity-create');

    let busy = false;
    let revision = 0;

    function clear() {
        revision++;
        form.hidden = true;
        details.hidden = true;
        alias.value = '';

        document.getElementById(
            'identity-name'
        ).textContent = '';

        document.getElementById(
            'identity-fingerprint'
        ).textContent = '';

        document.getElementById(
            'identity-address'
        ).textContent = '';

        document.getElementById(
            'identity-card'
        ).value = '';
    }

    function render(identity) {
        clear();

        if (!identity) {
            status.textContent =
                window.ZecI18n.t('No ZecMail identity yet');
            form.hidden = false;
            return;
        }

        status.textContent =
            window.ZecI18n.t('Identity loaded · ') + identity.network;

        const heading = document.getElementById('identity-name');
        heading.textContent = identity.alias + '@zecmail';
        window.ZMailMark?.attach(heading, identity);
        if (typeof window.ZID?.open === 'function') {
            const button = document.createElement('button');
            button.type = 'button';
            button.className = 'z-mail-manage';
            button.textContent = ({
                'zh-CN': '管理 Z 身份',
                'ko-KR': 'Z 신원 관리'
            })[window.ZecI18n.locale()] || 'Manage Z identity';
            button.addEventListener('click', () => {
                if (!window.zecmailSending) window.ZID.open();
            });
            heading.append(button);
        }

        document.getElementById(
            'identity-fingerprint'
        ).textContent =
            identity.fingerprint;

        document.getElementById(
            'identity-address'
        ).textContent =
            identity.address;

        document.getElementById(
            'identity-card'
        ).value =
            // Serializing a JSON string a second time would turn line
            // breaks into visible escape sequences and break re-import.
            typeof identity.card === 'string' ? identity.card : JSON.stringify(identity.card, null, 2);

        details.hidden = false;
    }

    async function load() {
        if (busy) return;

        clear();

        const current = revision;

        busy = true;
        status.textContent = window.ZecI18n.t('Loading mail identity...');

        try {
            const identity =
                await api('mail_identity_get');

            if (current !== revision) return;

            render(identity);

        } catch (e) {
            if (current !== revision) return;

            clear();

            status.textContent =
                window.ZecI18n.display(e.message || String(e));

        } finally {
            busy = false;
        }
    }

    document.getElementById('identity-open')
        .addEventListener('click', function () {
            if (!panel.hidden) {
                clear();
                panel.hidden = true;
                return;
            }

            panel.hidden = false;
            load();
        });

    create.addEventListener('click', async function () {
        if (busy) return;

        const name = alias.value.trim();

        if (!/^[a-z0-9][a-z0-9_-]{1,30}[a-z0-9]$/.test(name)) {
            status.textContent =
                window.ZecI18n.t('Enter a valid alias of 3–32 characters');
            return;
        }

        const current = revision;

        busy = true;
        create.disabled = true;

        try {
            const identity = await api(
                'mail_identity_create',
                { alias: name }
            );

            if (current !== revision) return;

            render(identity);

        } catch (e) {
            if (current !== revision) return;

            status.textContent =
                window.ZecI18n.display(e.message || String(e));

        } finally {
            busy = false;
            create.disabled = false;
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
