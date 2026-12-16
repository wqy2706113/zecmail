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
                '尚未创建 ZecMail 邮件身份';
            form.hidden = false;
            return;
        }

        status.textContent =
            '身份已加载 · ' + identity.network;

        document.getElementById(
            'identity-name'
        ).textContent =
            identity.alias + '@zecmail';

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
            JSON.stringify(identity.card, null, 2);

        details.hidden = false;
    }

    async function load() {
        if (busy) return;

        clear();

        const current = revision;

        busy = true;
        status.textContent = '正在读取邮件身份...';

        try {
            const identity =
                await api('mail_identity_get');

            if (current !== revision) return;

            render(identity);

        } catch (e) {
            if (current !== revision) return;

            clear();

            status.textContent =
                e.message || String(e);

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
                '请输入有效的 3–32 位邮箱别名';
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
                e.message || String(e);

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
