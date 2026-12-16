(function () {
    'use strict';

    const $ = id => document.getElementById(id);

    const views = {
        'inbox-open': ['messages', '收件箱'],
        'outbox-open': ['outbox-panel', '已发送'],
        'contacts-open': ['contacts-panel', '联系人'],
        'identity-open': ['identity-panel', '我的身份'],
        'compose': ['compose-panel', '撰写邮件']
    };

    let active = 'inbox-open';

    function show(id) {
        if (!views[id]) return;

        const previous = active;
        active = id;

        Object.entries(views).forEach(
            ([key, value]) => {
                const panel = $(value[0]);
                const button = $(key);

                panel.classList.toggle(
                    'inactive-view',
                    key !== id
                );

                if (key === id) {
                    button.setAttribute(
                        'aria-current', 'page'
                    );
                } else {
                    button.removeAttribute(
                        'aria-current'
                    );
                }
            }
        );

        if ($('privacy-overview')) {
            $('privacy-overview').hidden =
                id !== 'inbox-open';
        }

        $('page-title').textContent =
            views[id][1];

        $('refresh').hidden =
            id !== 'inbox-open';

        if (previous !== id) {
            window.dispatchEvent(
                new Event('zecmail-view-changed')
            );
        }
    }

    document.addEventListener(
        'click',
        function (e) {
            const nav = e.target.closest(
                '.sidebar button, .sidebar a'
            );

            if (!nav) return;

            if (window.zecmailSending) {
                e.preventDefault();
                e.stopImmediatePropagation();
                return;
            }

            if (!views[nav.id]) return;

            show(nav.id);

            if (nav.id === 'inbox-open') {
                $('refresh').click();
                return;
            }

            // 保留现有的身份、联系人及发件箱加载接口。
            // 已展开的面板无需再次触发开关。
            if (!$(views[nav.id][0]).hidden) {
                e.stopImmediatePropagation();
            }
        },
        true
    );

    Object.entries(views).forEach(
        ([id, value]) => {
            const panel = $(value[0]);

            new MutationObserver(function () {
                if (active === id && panel.hidden) {
                    show('inbox-open');
                }
            }).observe(panel, {
                attributes: true,
                attributeFilter: ['hidden']
            });
        }
    );

    $('mail-lock').onclick = async function () {
        if (window.zecmailSending) return;

        this.disabled = true;

        try {
            await api('lock_wallet');

            window.dispatchEvent(
                new Event('zecmail-session-unavailable')
            );

            go('index.html');

        } catch (e) {
            $('mail-feedback').textContent =
                e.message || String(e);

            this.disabled = false;
        }
    };

    window.addEventListener(
        'zecmail-session-unavailable',
        function () {
            $('mail-feedback').textContent = '';
            show('inbox-open');
        }
    );

    window.addEventListener(
        'zecmail-mail-sent',
        function (e) {
            $('mail-feedback').textContent =
                '邮件已广播，等待区块确认。TXID: ' +
                e.detail.txid;

            $('outbox-open').click();
            $('outbox-refresh').click();
        }
    );

    show('inbox-open');
})();
