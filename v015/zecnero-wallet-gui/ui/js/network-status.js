
(function () {
    'use strict';

    const height = document.getElementById('chain-height');
    const peers = document.getElementById('chain-peers');
    const state = document.getElementById('chain-state');

    let busy = false;
    let closed = false;

    function format(n) {
        return Number.isSafeInteger(n) && n >= 0
            ? n.toLocaleString(window.ZecI18n.locale())
            : '—';
    }

    function clear() {
        height.textContent = '—';
        peers.textContent = '—';
        state.classList.remove('online');
        state.textContent = window.ZecI18n.t('Network unavailable');
    }

    async function refresh() {
        if (busy || closed || document.hidden) return;
        busy = true;

        try {
            const data = await api('mail_network_status');
            if (closed) return;

            if (!data.available) {
                clear();
                return;
            }

            height.textContent = format(data.height);
            peers.textContent = format(data.peers);
            state.textContent = window.ZecI18n.t('Network connected');
            state.classList.add('online');

        } catch (e) {
            if (!closed) clear();
        } finally {
            busy = false;
        }
    }

    const timer = setInterval(refresh, 10000);

    document.addEventListener('visibilitychange', function () {
        if (!document.hidden) refresh();
    });

    window.addEventListener('pagehide', function () {
        closed = true;
        clearInterval(timer);
        clear();
    });

    refresh();
})();
