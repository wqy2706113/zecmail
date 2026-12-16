(function () {
    'use strict';

    const $ = id => document.getElementById(id);

    const status = $('identity-share-status');
    const details = $('identity-details');
    const qrPanel = $('identity-qr-panel');
    const canvas = $('identity-qr');

    let revision = 0;

    function clear() {
        revision++;
        qrPanel.hidden = true;
        canvas.width = 0;
        canvas.height = 0;
        status.textContent = '';
    }

    async function copyText(text) {
        if (!text) return;

        try {
            if (!navigator.clipboard) {
                throw new Error('Clipboard unavailable');
            }

            await navigator.clipboard.writeText(text);

        } catch (_) {
            const temp = document.createElement('textarea');

            temp.value = text;
            document.body.appendChild(temp);
            temp.select();

            const copied = document.execCommand('copy');

            temp.remove();

            if (!copied) {
                status.textContent = '复制失败，请手动选择复制';
                return;
            }
        }

        if (!details.hidden) {
            status.textContent = '已复制';
        }
    }

    $('identity-copy-card').onclick = function () {
        copyText($('identity-card').value);
    };

    $('identity-copy-fp').onclick = function () {
        copyText($('identity-fingerprint').textContent);
    };

    $('identity-show-qr').onclick = async function () {
        if (!qrPanel.hidden) {
            clear();
            return;
        }

        const current = ++revision;

        try {
            const rows = await api('mail_identity_qr');

            if (revision !== current || details.hidden) return;

            const size = rows.length;
            const quiet = 4;
            const scale = Math.max(
                3,
                Math.floor(480 / (size + quiet * 2))
            );

            canvas.width = canvas.height =
                (size + quiet * 2) * scale;

            const ctx = canvas.getContext('2d');

            ctx.fillStyle = '#ffffff';
            ctx.fillRect(0, 0, canvas.width, canvas.height);
            ctx.fillStyle = '#000000';

            rows.forEach(function (row, y) {
                Array.from(row).forEach(function (bit, x) {
                    if (bit === '1') {
                        ctx.fillRect(
                            (x + quiet) * scale,
                            (y + quiet) * scale,
                            scale,
                            scale
                        );
                    }
                });
            });

            qrPanel.hidden = false;
            status.textContent = '身份二维码已生成';

        } catch (e) {
            if (revision !== current) return;
            status.textContent = e.message;
        }
    };

    $('identity-export').onclick = async function () {
        const current = revision;

        try {
            const path = await api('mail_identity_export');

            if (revision !== current || details.hidden) return;

            status.textContent = '身份卡已导出：' + path;

        } catch (e) {
            if (revision !== current) return;
            status.textContent = e.message;
        }
    };

    new MutationObserver(function () {
        if (details.hidden) clear();
    }).observe(details, {
        attributes: true,
        attributeFilter: ['hidden']
    });

    window.addEventListener(
        'zecmail-session-unavailable',
        clear
    );

    window.addEventListener('pagehide', clear);
})();
