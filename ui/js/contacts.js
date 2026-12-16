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

        inspection.textContent = '正在验证身份卡...';

        inspectTimer = setTimeout(async function () {
            try {
                const identity = await api(
                    'mail_contact_inspect',
                    { card: json }
                );

                if (current !== inspectVersion || panel.hidden) return;

                inspection.textContent = [
                    identity.alias + '@zecmail',
                    '签名有效',
                    '',
                    '身份指纹：',
                    identity.fingerprint,
                    '',
                    'Orchard 地址：',
                    identity.address,
                    '',
                    '签名有效不等于现实身份已核对。'
                ].join('\\n');

            } catch (e) {
                if (current !== inspectVersion || panel.hidden) return;

                inspection.textContent =
                    '身份卡验证失败：' + e.message;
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
                    '没有匹配的联系人'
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

            info.appendChild(
                element(
                    'div',
                    'contact-name',
                    c.alias + '@zecmail'
                )
            );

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
        ? '✓ 签名有效 · 指纹已核对'
        : '✓ 签名有效 · 身份尚未核对'
                )
            );

            row.appendChild(info);

            const write =
                element(
                    'button',
                    'contact-write',
                    '写邮件'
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
            contacts.length + ' 位本地联系人';
    }

    async function load() {
        if (busy) return;

        const current = revision;
        busy = true;
        add.disabled = true;

        status.textContent = '正在读取通讯录...';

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
                e.message || String(e);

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
                '请粘贴身份卡；指纹可留空';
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

            contacts.push(contact);

            card.value = '';
            fingerprint.value = '';
            inspectVersion++;
            inspection.hidden = true;
            inspection.textContent = '';

            render();

            status.textContent =
                '联系人添加成功 · ' +
                contacts.length + ' 位联系人';

        } catch (e) {
            if (current !== revision) return;

            status.textContent =
                e.message || String(e);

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
