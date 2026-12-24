/* All destinations are data. Never navigate a wallet WebView, resolve a host,
 * retrieve previews or write to the clipboard while rendering a message. */
(() => {
  'use strict';
  const tr = (en,zh,ko) => ({'zh-CN':zh, ko}[document.documentElement.lang] || en);
  const controls = /[\p{Cc}\p{Cf}\u2028\u2029\uFFFD]/u;
  const hidden = /[\p{Cc}\p{Cf}\u2028\u2029\uFFFD]/gu;
  const international = new WeakSet();
  let active;
  function external(href) {
    if (typeof href !== 'string' || !href || href.length > 2048 ||
        !/^https:\/\//i.test(href) || /[\s\\]/u.test(href) || controls.test(href)) return null;
    // Validate the raw authority too. URL() can silently normalize extra
    // slashes, empty credentials, percent escapes, ports and Unicode letters.
    const authority = href.slice(8).split(/[/?#]/, 1)[0];
    if (!/^[^@%:]+(?::443)?$/.test(authority)) return null;
    try {
      if (controls.test(decodeURIComponent(href))) return null;
      const url = new URL(href);
      const host = url.hostname;
      if (url.href.length > 2048 || url.protocol !== 'https:' || url.username || url.password || url.port ||
          host.length > 253 || !/\.[a-z][a-z0-9-]*$/.test(host) ||
          !host.split('.').every(part => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(part)) ||
          /\.(?:localhost|internal|local|localdomain|lan)$/.test(host) ||
          /(?:^|\.)home\.arpa$/.test(host)) return null;
      if (/[^\x00-\x7F]/.test(authority)) international.add(url);
      return url;
    } catch (_) { return null; }
  }

  const node = (tag,cls,...children) => {
    const el = document.createElement(tag);
    el.className = cls;
    el.append(...children);
    return el;
  };

  function review(input, label) {
    if (active?.open) return;
    // Snapshot and re-check the destination. A URL object is mutable.
    const target = external(input instanceof URL ? input.href : input);
    if (!target) return;
    const {hostname, href} = target;
    const title = tr('Review external link', '核对外部链接', '외부 링크 확인');
    const dialog = node('dialog','zmd-dialog zls-review',node('strong','',title));
    dialog.setAttribute('aria-label',title);
    const text = typeof label === 'string' ? label : '';
    const shown = text.replace(hidden,'�');
    const destination = node('code','',href);
    destination.dir = 'ltr';
    const host = node('bdi','zls-host',hostname);
    host.dir = 'ltr';
    dialog.append(node('p','zls-key',tr('Destination host', '实际目标域名', '실제 대상 호스트')),host);

    if (shown) {
      dialog.append(node('p','zls-key',tr('Link text', '链接文字', '링크 문구')),
        node('bdi','zls-label',shown));
      // Require a complete match. A bare label may hide a path, search
      // parameters or fragment even when its domain is correct.
      if (text !== href && text !== href.slice(8) &&
          !(href === 'https://' + hostname + '/' &&
            (text === hostname || text === 'https://' + hostname))) {
        dialog.append(node('p','zls-warning zls-mismatch',tr(
          'The link text differs from the full destination. Trust neither the displayed name nor the sender alone.',
          '链接文字与完整目标网址不同。请勿仅凭显示名称或发件人判断网址是否可信。',
          '링크 문구와 전체 대상 주소가 다릅니다. 표시 이름이나 보낸 사람만으로 주소를 신뢰하지 마세요.')));
      }
    }
    if (international.has(input) || international.has(target) || /(?:^|\.)xn--/.test(hostname) ||
        controls.test(text) || (/[^\x00-\x7F]/.test(text) && /[.。．:/@]/.test(text))) {
      dialog.append(node('p','zls-warning zls-idn',tr(
        'International or hidden characters can imitate a familiar name. Compare the exact ASCII host above, including any xn-- labels.',
        '国际字符或隐藏字符可能仿冒熟悉的名称。请逐字核对上方 ASCII 域名，包括以 xn-- 开头的部分。',
        '다국어 문자나 숨겨진 문자로 익숙한 이름을 흉내 낼 수 있습니다. xn-- 부분까지 위의 ASCII 호스트를 대조하세요.')));
    }
    dialog.append(node('p','zls-key',tr('Complete URL', '完整网址', '전체 주소')),destination,
      node('p','zls-caution',tr(
        'Look for extra subdomains and similar characters such as l and 1. Verify the address independently. Never enter a recovery phrase or private key.',
        '警惕额外的子域名和 l、1 等形似字符。请通过可信渠道核对网址，切勿输入助记词或私钥。',
        '추가된 하위 도메인과 l, 1처럼 비슷한 문자를 확인하세요. 별도 채널로 주소를 확인하고 복구 문구나 개인 키를 절대 입력하지 마세요.')),
      node('p','zls-caution',tr(
        'Opening this URL in a browser may reveal your IP address and visit. Other apps may read copied URLs from the clipboard.',
        '在浏览器打开此网址可能暴露你的 IP 地址和访问记录。其他应用可能读取剪贴板中的网址。',
        '브라우저에서 열면 IP 주소와 방문 기록이 노출될 수 있습니다. 다른 앱이 클립보드의 주소를 읽을 수 있습니다.')));
    const status = node('p','zls-status');
    status.setAttribute('role','status');
    const cancel = node('button','zls-cancel',tr('Cancel', '取消', '취소'));
    const copy = node('button','zmd-accept',tr('Copy URL', '复制网址', '주소 복사'));
    cancel.type = copy.type = 'button';
    cancel.addEventListener('click', () => dialog.close());
    copy.addEventListener('click', async event => {
      if (!event.isTrusted || active !== dialog || !dialog.open || !dialog.isConnected || copy.disabled) return;
      copy.disabled = true;
      try {
        await navigator.clipboard.writeText(href);
        if (dialog.open) dialog.close();
      } catch (_) {
        if (!dialog.open) return;
        copy.disabled = false;
        status.textContent = tr('Clipboard unavailable. Select the URL and copy it manually.',
          '无法写入剪贴板，请选中网址后手动复制。', '클립보드에 쓸 수 없습니다. 주소를 선택해 직접 복사하세요.');
        window.getSelection()?.selectAllChildren(destination);
      }
    });
    dialog.append(status,node('div','zls-actions',cancel,copy));
    dialog.addEventListener('close', () => {
      if (active === dialog) active = null;
      dialog.remove();
    }, {once:true});
    document.body.append(dialog);
    active = dialog;
    dialog.showModal();
    cancel.focus({preventScroll:true});
    dialog.scrollTop = 0;
  }

  function qrWarning(kind) {
    return kind === 'identity' ? tr(
      'A QR code does not prove identity. Compare the full fingerprint with your contact through a separate trusted channel before importing a card. Never scan a code to “verify” a recovery phrase.',
      '二维码不能证明身份。导入名片前，请通过其他可信渠道与联系人核对完整指纹。切勿扫码“验证”助记词。',
      'QR 코드만으로 신원을 확인할 수 없습니다. 명함을 가져오기 전에 별도의 신뢰할 수 있는 채널로 전체 지문을 대조하세요. 복구 문구 확인을 요구하는 코드를 스캔하지 마세요.') : tr(
      'Receive only. A QR code can be replaced. Ask the payer to verify the network and the full address independently before sending. Receiving funds never requires a recovery phrase.',
      '此处二维码仅用于收款，可能被替换。请付款人在发送前通过可信渠道核对网络和完整地址。收款无需提供助记词。',
      '입금용 QR 코드는 바뀔 수 있습니다. 보내는 사람이 별도 채널로 네트워크와 전체 주소를 확인해야 합니다. 입금에 복구 문구는 필요하지 않습니다.');
  }
  const close = () => { if (active?.open) active.close(); };
  window.addEventListener('pagehide', close);
  window.addEventListener('zecmail-session-unavailable', close);
  window.ZLinkSafety = Object.freeze({external, review, qrWarning});
})();
