(function () {
    'use strict';

    const $ = id => document.getElementById(id);

    const views = {
        'inbox-open': ['messages', window.ZecI18n.t('Inbox')],
        'outbox-open': ['outbox-panel', window.ZecI18n.t('Sent')],
        'contacts-open': ['contacts-panel', window.ZecI18n.t('Contacts')],
        'identity-open': ['identity-panel', window.ZecI18n.t('My Identity')],
        'compose': ['compose-panel', window.ZecI18n.t('Compose')]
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

            // Preserve existing identity, contacts and outbox loading interfaces.
            // Do not toggle panels that are already open.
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
                window.ZecI18n.display(e.message || String(e));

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
                window.ZecI18n.t('Message broadcast. Awaiting confirmation.TXID: ') +
                e.detail.txid;

            $('outbox-open').click();
            $('outbox-refresh').click();
        }
    );

    show('inbox-open');
    $('community-open').onclick = () => go('community.html');
    const requested = new URLSearchParams(location.search).get('view');
    if (requested === 'contacts') $('contacts-open').click();
    if (requested === 'compose') {
        $('compose').click();
        // Only a public address crosses this page boundary. Never put it
        // in the URL, auto-import a contact or trigger transaction preview.
        if (location.hash === '#community') {
            const key = 'zecmail.community.compose';
            const destination = sessionStorage.getItem(key);
            sessionStorage.removeItem(key);
            if (destination) {
                $('mail-to').value = destination;
                $('mail-to').dispatchEvent(new Event('input'));
            }
        }
    }
})();
