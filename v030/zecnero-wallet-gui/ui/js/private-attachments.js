/* One attachment per signed, encrypted message. Keep the IPFS reference
 * (including its capability key) out of the editor, snippets, link targets,
 * logs, page storage and HTML. Never run the public image upload command. */
(function () {
  'use strict';
  const prefix = 'ZATT1\n';
  const valid = value => typeof value === 'string' && /^bafkrei[a-h][a-z2-7]{50}[aeimquy4]\.[0-9a-f]{64}$/.test(value);
  const privateOp = (op, fields) => api('community',{req:{op,...fields}});
  const words = {
    attach:['Encrypted attachment', '加密附件', '암호화 첨부'],
    drop:['Remove','移除','삭제'],
    ready:['Encrypted on IPFS · 1 file','已加密并上传至 IPFS · 1 个文件','IPFS 암호화 업로드 완료 · 파일 1개'],
    upload:['Encrypt & upload','加密并上传','암호화 후 업로드'],
    cancel:['Cancel','取消','취소'],
    fetch:['Decrypt attachment', '解密附件', '첨부 복호화'],
    loading:['Working…','处理中…','처리 중…'],
    needs:['Enter the message first.','请先输入正文。','먼저 메시지를 입력하세요.'],
    enable:['Enable HPKE for this Mainnet wallet session first.','请先为本次主网钱包会话启用 HPKE。','먼저 현재 메인넷 지갑 세션에서 HPKE를 켜세요.'],
    risk:['Mainnet experiment. Anyone who obtains the attachment key and CID can read a retained copy. IPFS availability and deletion are not guaranteed. A recipient may save or share this file.',
      '主网实验功能。获得附件密钥和 CID 的人可以读取留存的副本。IPFS 不保证文件可用或可删除。收件人可能保存或转发文件。',
      '메인넷 실험 기능입니다. 첨부 키와 CID를 얻은 사람은 보관된 사본을 읽을 수 있습니다. IPFS는 파일 가용성이나 삭제를 보장하지 않습니다. 수신자가 파일을 저장하거나 공유할 수 있습니다.'],
    ack:['I understand the risks and approve this Mainnet IPFS transfer only.',
      '我了解风险，仅同意本次主网 IPFS 传输。','위험을 이해하고 이번 메인넷 IPFS 전송만 승인합니다.'],
    hpke:['Choose a contact with a verified HPKE card.','请选择已验证 HPKE 名片的联系人。','검증된 HPKE 카드가 있는 연락처를 선택하세요.'],
    unsupported:['Use a JPG, PNG, GIF or WebP image up to 4 MiB, or a UTF-8 text file up to 64 KiB.','请选择 4 MiB 以内的 JPG、PNG、GIF、WebP 图片或 64 KiB 以内的 UTF-8 文本。','최대 4 MiB의 JPG, PNG, GIF, WebP 이미지 또는 64 KiB 이하의 UTF-8 텍스트 파일을 선택하세요.'],
    local:['Unlock Community and check your configured IPFS node or gateway.','请先解锁社区并检查已配置的 IPFS 节点或网关。','커뮤니티 잠금을 해제하고 IPFS 노드 또는 게이트웨이를 확인하세요.'],
    problem:['Could not verify or process the attachment.','无法验证或处理此附件。','첨부 파일을 확인하거나 처리할 수 없습니다.'],
    blocked:['Attachment hidden · encrypted delivery required','已隐藏附件 · 仅支持加密传输','암호화가 필요해 첨부 파일이 숨겨졌습니다.'],
    sendWarning:[
      'The app encrypts this file locally, then pins the ciphertext to IPFS. Copies can persist even if you cancel the message. Size and timing may be visible. Images are re-encoded. The attachment key travels inside the encrypted message.',
      '客户端将在本机加密文件，随后把密文固定到 IPFS。取消发送后密文仍可能留存，文件大小和时间可能暴露。图片会重新编码，附件密钥随加密消息发送。',
      '파일을 로컬에서 암호화한 뒤 암호문을 IPFS에 고정합니다. 메시지를 취소해도 사본이 남을 수 있고 크기나 시간이 노출될 수 있습니다. 이미지는 다시 인코딩되며 키는 암호화된 메시지에 포함됩니다.'
    ],
    getWarning:[
      'Fetch encrypted content from your configured node or gateway? It may link the CID and request time to your IP address. The attachment key stays on this device.',
      '从已配置的节点或网关获取密文吗？它可能将 CID 和请求时间与你的 IP 地址关联。解密密钥不会发送给该节点或网关。',
      '설정한 노드 또는 게이트웨이에서 암호문을 가져올까요? CID와 요청 시간이 IP 주소에 연결될 수 있습니다. 복호화 키는 전송하지 않습니다.'
    ]
  };
  const tr = key => words[key][{'zh-CN':1,ko:2}[document.documentElement.lang] || 0];
  const clean = text => text.replace(/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g,'\uFFFD');
  function node(tag, cls, ...children) {
    const el = document.createElement(tag);
    el.className = cls;
    el.append(...children);
    return el;
  }
  function button(label, cls, action) {
    const el = node('button', cls, tr(label));
    el.type = 'button';
    el.addEventListener('click',action);
    return el;
  }
  const generation = {mail:0,group:0};
  function revoke(scope) {
    generation[scope]++;
    for (const dialog of document.querySelectorAll('dialog.za-consent[open]')) {
      if (dialog.dataset.scope === scope) dialog.close();
    }
    for (const control of document.querySelectorAll('.za-edit')) {
      if (control.dataset.scope === scope) control.dispatchEvent(new Event('za-invalidate'));
    }
  }
  for (const name of ['pagehide','zecmail-session-unavailable']) {
    window.addEventListener(name,() => { revoke('mail'); revoke('group'); });
  }
  for (const name of ['zecmail-hpke-permission-changed','zecmail-contacts-updated']) {
    window.addEventListener(name,() => revoke('mail'));
  }
  window.addEventListener('zecmail-circles-closed',() => revoke('group'));
  async function permission(scope, status, options) {
    const {network} = await privateOp('status');
    if (!['mainnet','testnet','regtest'].includes(network)) throw Error();
    if (scope === 'group' && options.groupNetwork && network !== options.groupNetwork) throw Error();
    if (scope === 'group' && network === 'mainnet') {
      const group_session = options.groupSession?.();
      if (typeof group_session !== 'string' || !/^[0-9a-f]{64}$/.test(group_session)) throw Error();
      return {network, group_session};
    }
    if (scope === 'mail' && network === 'mainnet') {
      const info = await api('mail_hpke_status');
      if (info.mainnet !== true || info.enabled !== true || info.available !== true) {
        status.textContent = tr('enable');
        return;
      }
    }
    return {network};
  }
  function consent(upload, detail, network, scope) {
    return new Promise(resolve => {
      const dlg = node('dialog','zmd-dialog za-consent');
      dlg.dataset.scope = scope;
      const mainnet = network === 'mainnet';
      let accepted = false;
      const ack = node('input','');
      ack.type = 'checkbox';
      const cancel = button('cancel','', () => dlg.close());
      const action = button(upload ? 'upload' : 'fetch','zmd-accept', event => {
        if (!event.isTrusted || !dlg.isConnected || !dlg.open || (mainnet && !ack.checked)) return;
        accepted = true;
        dlg.close();
      });
      dlg.append(node('strong','',network.toUpperCase() + ' · ' + tr('attach')),node('code','',detail),
        node('p','',tr(upload ? 'sendWarning' : 'getWarning')));
      if (mainnet) {
        action.disabled = true;
        ack.addEventListener('change',() => { action.disabled = !ack.checked; });
        dlg.append(node('p','za-risk',tr('risk')),node('label','za-ack',ack,tr('ack')));
      }
      dlg.append(node('div','',cancel,action));
      dlg.addEventListener('close',() => {
        dlg.remove();
        resolve(accepted ? {approved:true, mainnet_ack:mainnet, network, scope} : null);
      },{once:true});
      document.body.append(dlg);
      dlg.showModal();
      cancel.focus();
    });
  }
  function fileData(file) {
    return new Promise((resolve,reject) => {
      const reader = new FileReader();
      reader.onerror = reader.onabort = () => reject(Error());
      reader.onload = () => resolve(reader.result.split(',')[1]);
      reader.readAsDataURL(file);
    });
  }
  function bind(field, options) {
    const scope = options.group ? 'group' : 'mail';
    const to = options.mail && document.getElementById('mail-to');
    const hpke = options.mail && document.getElementById('mail-require-hpke');
    const recipient = () => to ? to.value.trim() : '';
    const picker = node('input','');
    picker.type = 'file';
    picker.hidden = true;
    picker.accept = 'image/jpeg,image/png,image/webp,image/gif,text/plain,.txt';
    const status = node('span','');
    status.setAttribute('role','status');
    const attach = button('attach','za-attach',() => {
      if (field.disabled || field.readOnly || busy || reference) return;
      if (!field.value.trim()) { status.textContent = tr('needs'); return; }
      status.textContent = '';
      picker.click();
    });
    attach.title = tr('unsupported');
    const remove = button('drop','za-remove',() => {
      if (field.disabled || field.readOnly) return;
      clear();
      changed();
    });
    remove.hidden = true;
    const control = node('div','za-edit',attach,picker,status,remove);
    control.dataset.scope = scope;
    field.before(control);
    let reference = '', bound = '', busy = false, revision = 0;
    const changed = () => field.dispatchEvent(new Event('input',{bubbles:true}));
    function clear() {
      ++revision;
      reference = bound = picker.value = status.textContent = '';
      busy = attach.disabled = attach.hidden = false;
      remove.hidden = true;
    }
    function invalidate() {
      if (!busy && !reference) return;
      clear();
      changed();
    }
    if (to) to.addEventListener('input',invalidate);
    control.addEventListener('za-invalidate',invalidate);
    if (hpke) hpke.addEventListener('input',() => { if (!hpke.checked) invalidate(); });
    field.addEventListener('input',() => { if (!field.value.trim()) clear(); });
    picker.addEventListener('change',async () => {
      const file = picker.files[0];
      picker.value = '';
      if (!file || field.disabled || field.readOnly || busy || reference) return;
      const text = file.type === 'text/plain' || (!file.type && /\.txt$/i.test(file.name));
      if ((!text && !/^image\/(jpeg|png|webp|gif)$/.test(file.type)) ||
          !file.size || file.size > (text ? 65536 : 4194304)) {
        status.textContent = tr('unsupported');
        return;
      }
      const token = ++revision;
      const epoch = generation[scope];
      bound = recipient();
      const current = () => token === revision && epoch === generation[scope] && !field.disabled &&
        !field.readOnly && field.isConnected && bound === recipient();
      busy = attach.disabled = true;
      status.textContent = tr('loading');
      changed(); // Discard any pending estimate or wallet preview.
      try {
        const grant = await permission(scope, status, options);
        if (!current() || !grant) return;
        const {network} = grant;
        if (options.mail) {
          const contacts = await api('mail_contacts_get');
          if (!current()) return;
          const matches = contacts.filter(c => [c.alias, c.alias+'@zecmail', c.address].includes(bound));
          const replying = window.MailPrivacy?.replyFingerprint();
          if (matches.length !== 1 || matches[0].hpke !== true || matches[0].fingerprint_checked !== true ||
              !hpke || (replying && matches[0].fingerprint !== replying)) {
            status.textContent = tr('hpke');
            return;
          }
        }
        const approval = await consent(true,clean(file.name).slice(0,160) + ' · ' + file.size + ' B', network, scope);
        if (!approval || !current()) {
          if (current()) status.textContent = '';
          return;
        }
        status.textContent = tr('loading');
        const data = await fileData(file);
        if (!current()) return;
        if (grant.group_session && grant.group_session !== options.groupSession?.()) return;
        const result = await privateOp('private_upload',{data,text,...approval,...grant});
        if (!current() || !valid(result)) throw Error();
        if (hpke) window.MailPrivacy.requireEncryption();
        reference = result;
        attach.hidden = true;
        remove.hidden = false;
        status.textContent = tr('ready');
      } catch (_) {
        if (current()) status.textContent = tr('problem') + ' ' + tr('local');
      } finally {
        if (token === revision) {
          busy = attach.disabled = false;
          changed();
        }
      }
    });
    return {
      clear,
      wrap(body) {
        if (busy || (reference && (recipient() !== bound || (hpke && !hpke.checked)))) return '';
        return reference ? prefix + reference + '\n' + body : body;
      }
    };
  }
  function read(wire) {
    const eol = wire.indexOf('\n',prefix.length);
    if (eol !== prefix.length + 124) return;
    const reference = wire.slice(prefix.length,eol);
    const text = wire.slice(eol + 1);
    if (!valid(reference) || !text || text.startsWith(prefix)) return;
    function view(options) {
      if (!options.private || !(options.hpke === true || options.group === true)) {
        return node('div','zmd-muted', tr('blocked'));
      }
      const container = node('div','za-reader');
      const status = node('span','');
      status.setAttribute('role','status');
      const load = button('fetch','za-fetch',async event => {
        if (load.disabled || !event.isTrusted) return;
        load.disabled = true;
        const scope = options.group ? 'group' : 'mail';
        const epoch = generation[scope];
        const current = () => load.isConnected && epoch === generation[scope];
        try {
          status.textContent = '';
          const grant = await permission(scope, status, options);
          if (!current() || !grant) return;
          const approval = await consent(false,reference.split('.')[0],grant.network,scope);
          if (!approval || !current()) return;
          status.textContent = tr('loading');
          if (grant.group_session && grant.group_session !== options.groupSession?.()) return;
          const payload = await privateOp('private_load',{reference,...approval,...grant});
          if (!current()) return;
          if (typeof payload.text === 'string' && payload.text.length <= 65536) {
            container.replaceChildren(node('pre','',clean(payload.text)));
          } else if (typeof payload.image === 'string' && payload.image.length < 1500000 &&
            /^data:image\/(?:jpeg|png|gif);base64,[a-zA-Z0-9+/]+=*$/.test(payload.image)) {
            const img = node('img','');
            img.alt = tr('attach');
            img.src = payload.image;
            container.replaceChildren(img);
          } else throw Error();
        } catch (_) {
          status.textContent = tr('problem') + ' ' + tr('local');
        } finally { load.disabled = false; }
      });
      container.append(load,status);
      return container;
    }
    return {text,view};
  }
  window.ZAttachments = Object.freeze({bind,read});
})();
