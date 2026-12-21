/* One attachment per signed, encrypted message. Keep the IPFS reference
 * (including its capability key) out of the editor, snippets, link targets,
 * logs, page storage and HTML. Never run the public image upload command. */
(function () {
  'use strict';
  const prefix = 'ZATT1\n';
  const valid = value => typeof value === 'string' && /^bafkrei[a-h][a-z2-7]{50}[aeimquy4]\.[0-9a-f]{64}$/.test(value);
  const inlineRef = value => typeof value === 'string' && /^i1\.[A-Za-z0-9_-]{99,2146}$/.test(value)
    && (value.length - 3) % 4 !== 1;
  const bytes = value => new TextEncoder().encode(value).length;
  const privateOp = (op, fields) => api('community',{req:{op,...fields}});
  const words = {
    attach:['Encrypted attachment', '加密附件', '암호화 첨부'],
    inline:['Small encrypted file', '内嵌小附件', '작은 암호화 첨부'],
    kubo:['IPFS · Kubo', 'IPFS · Kubo', 'IPFS · Kubo'],
    inlineLimits:[
      'Attach one UTF-8 text file up to 1,536 B or a photo up to 4 MiB as a small still thumbnail (up to 128 px). For larger files, configure Kubo and choose IPFS separately.',
      '可内嵌 1 个 1,536 字节以内的 UTF-8 文本，或将 4 MiB 以内的图片转为最长边 128 像素以内的静态缩略图。较大文件需另行配置 Kubo 并选择 IPFS。',
      'UTF-8 텍스트 1,536 B 이하 또는 4 MiB 이하 이미지를 최대 128픽셀 정지 썸네일로 첨부합니다. 더 큰 파일은 Kubo를 설정한 뒤 IPFS를 따로 선택하세요.'
    ],
    smallReady:['Embedded · encrypted with message', '已内嵌 · 随消息加密发送', '메시지와 함께 암호화할 첨부'],
    localOpen:['Open embedded file', '查看内嵌附件', '포함된 첨부 열기'],
    localOnly:['This attachment travels inside the encrypted message. It is processed on this device without IPFS. Recipients can keep or share copies.',
      '附件包含在加密消息中，在本机处理，无需 IPFS。收件人可以保存或转发副本。',
      '첨부는 암호화된 메시지에 포함되어 IPFS 없이 기기에서 처리됩니다. 수신자가 사본을 저장하거나 공유할 수 있습니다.'],
    estimate:['Attach & estimate fee','添加并估算费用','첨부 및 수수료 계산'],
    add:['Add thumbnail or text', '添加缩略图或文本', '썸네일 또는 텍스트 첨부'],
    cost:['HPKE mail may use more memos and cost more ZMR. The wallet will estimate fees using its node. Review the total before sending.',
      'HPKE 邮件可能需要更多备注分片，增加 ZMR 费用。钱包将通过节点估算费用。发送前请核对总额。',
      'HPKE 메일의 메모 조각 수와 ZMR 비용이 늘어날 수 있습니다. 지갑 노드로 수수료를 계산합니다. 발송 전 총액을 확인하세요.'],
    ackInline:['I understand and approve this Mainnet attachment only.', '我知晓风险，仅同意本次主网内嵌附件操作。','위험을 이해하고 이번 메인넷 첨부 작업만 승인합니다.'],
    full:['Message too large. Shorten the caption or remove the attachment. For a separate encrypted upload, configure Kubo and choose IPFS.',
      '消息过大。请缩短正文或移除附件。如需单独上传密文，请先配置 Kubo，再选择 IPFS。',
      '메시지가 너무 큽니다. 본문을 줄이거나 첨부를 제거하세요. 암호문을 별도로 올리려면 Kubo를 설정한 뒤 IPFS를 선택하세요.'],
    fields:['Complete the recipient, subject and message first.', '请先填写收件人、主题和正文。', '수신자, 제목, 내용을 먼저 입력하세요.'],
    quote:['Estimated total', '预计总额', '예상 총액'],
    fee:['Fee', '手续费', '수수료'],
    memos:['Memos', '备注分片', '메모 조각'],
    envelope:['Encrypted message size', '加密后消息大小', '암호화된 메시지 크기'],
    failed:['Could not estimate mail fees. Check your connection and spendable balance.', '暂时无法估算邮件费用，请检查网络和可用余额。', '메일 요금을 계산할 수 없습니다. 연결 및 사용 가능한 잔액을 확인하세요.'],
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
  function consent(upload, detail, network, scope, inline = false) {
    return new Promise(resolve => {
      const dlg = node('dialog','zmd-dialog za-consent');
      dlg.dataset.scope = scope;
      const mainnet = network === 'mainnet';
      let accepted = false;
      const ack = node('input','');
      ack.type = 'checkbox';
      const cancel = button('cancel','', () => dlg.close());
      const actionLabel = inline ? (upload ? (scope === 'mail' ? 'estimate' : 'add') : 'localOpen')
        : upload ? 'upload' : 'fetch';
      const action = button(actionLabel,'zmd-accept', event => {
        if (!event.isTrusted || !dlg.isConnected || !dlg.open || (mainnet && !ack.checked)) return;
        accepted = true;
        dlg.close();
      });
      dlg.append(node('strong','',network.toUpperCase() + ' · ' + tr(inline ? 'inline' : 'attach')),node('code','',detail),
        node('p','',tr(inline ? 'localOnly' : upload ? 'sendWarning' : 'getWarning')));
      if (inline && upload) {
        dlg.append(node('p','',tr('inlineLimits')));
        if (scope === 'mail') dlg.append(node('p','za-risk',tr('cost')));
      }
      if (mainnet) {
        action.disabled = true;
        ack.addEventListener('change',() => { action.disabled = !ack.checked; });
        if (!inline) dlg.append(node('p','za-risk',tr('risk')));
        dlg.append(node('label','za-ack',ack,tr(inline ? 'ackInline' : 'ack')));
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
    const subject = options.mail && document.getElementById('mail-subject');
    const hpke = options.mail && document.getElementById('mail-require-hpke');
    const recipient = () => to ? to.value.trim() : '';
    const picker = node('input','');
    picker.type = 'file';
    picker.hidden = true;
    picker.accept = 'image/jpeg,image/png,image/webp,image/gif,text/plain,.txt';
    const status = node('span','');
    status.setAttribute('role','status');
    let inlinePicker = false;
    function select(inline) {
      if (field.disabled || field.readOnly || busy || reference) return;
      if (!field.value.trim()) { status.textContent = tr('needs'); return; }
      if (inline && options.mail && (!subject?.value.trim() || !recipient())) {
        status.textContent = tr('fields');
        return;
      }
      inlinePicker = inline;
      status.textContent = tr(inline ? 'inlineLimits' : 'unsupported');
      picker.click();
    }
    const small = button('inline','za-inline',() => select(true));
    small.title = tr('inlineLimits');
    const attach = button('kubo','za-attach',() => select(false));
    attach.title = tr('unsupported');
    const remove = button('drop','za-remove',() => {
      if (field.disabled || field.readOnly) return;
      clear();
      changed();
    });
    remove.hidden = true;
    const control = node('div','za-edit',small,attach,picker,status,remove);
    control.dataset.scope = scope;
    field.before(control);
    let reference = '', bound = '', busy = false, revision = 0, notifying = false;
    const changed = () => {
      notifying = true;
      try { field.dispatchEvent(new Event('input',{bubbles:true})); }
      finally { notifying = false; }
    };
    function clear() {
      ++revision;
      reference = bound = picker.value = status.textContent = '';
      busy = small.disabled = small.hidden = attach.disabled = attach.hidden = false;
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
    function edited() {
      if (notifying) return;
      if (!field.value.trim()) { clear(); return; }
      if (busy) { invalidate(); return; }
      if (inlineRef(reference)) {
        const over = bytes(ZMarkdown.encode(field)) > 4096 || (subject && bytes(subject.value) > 256);
        status.textContent = tr(over ? 'full' : 'smallReady');
      }
    }
    field.addEventListener('input',edited);
    if (subject) subject.addEventListener('input',edited);
    picker.addEventListener('cancel',() => { if (!busy && !reference) status.textContent = ''; });
    picker.addEventListener('change',async () => {
      const file = picker.files[0];
      picker.value = '';
      if (!file || field.disabled || field.readOnly || busy || reference) return;
      const inline = inlinePicker;
      if (inline && (!field.value.trim() || (options.mail && (!subject?.value.trim() || !recipient())))) {
        status.textContent = tr(options.mail ? 'fields' : 'needs');
        return;
      }
      const text = file.type === 'text/plain' || (!file.type && /\.txt$/i.test(file.name));
      if ((!text && !/^image\/(jpeg|png|webp|gif)$/.test(file.type)) ||
          !file.size || file.size > (text ? (inline ? 1536 : 65536) : 4194304)) {
        status.textContent = tr(inline ? 'inlineLimits' : 'unsupported');
        return;
      }
      const caption = ZMarkdown.encode(field);
      const title = subject && subject.value;
      const predicted = text ? 3 + Math.ceil((73 + file.size) * 4 / 3) : 102;
      if (inline && (bytes(caption) + predicted + prefix.length + 1 > 4096 ||
          (subject && bytes(title) > 256))) {
        status.textContent = tr('full');
        return;
      }
      const token = ++revision;
      const epoch = generation[scope];
      bound = recipient();
      const current = () => token === revision && epoch === generation[scope] && !field.disabled &&
        !field.readOnly && field.isConnected && bound === recipient();
      busy = small.disabled = attach.disabled = true;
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
        const approval = await consent(true,clean(file.name).slice(0,160) + ' · ' + file.size + ' B', network, scope, inline);
        if (!approval || !current()) {
          if (current()) status.textContent = '';
          return;
        }
        status.textContent = tr('loading');
        const data = await fileData(file);
        if (!current()) return;
        if (grant.group_session && grant.group_session !== options.groupSession?.()) return;
        const result = await privateOp(inline ? 'private_inline' : 'private_upload',{data,text,...approval,...grant});
        if (!current() || !(inline ? inlineRef(result) : valid(result))) throw Error();
        let ready = tr(inline ? 'smallReady' : 'ready');
        if (inline) {
          const body = prefix + result + '\n' + caption;
          if (bytes(body) > 4096) { status.textContent = tr('full'); return; }
          if (options.mail) {
            // The native wallet checks the signed JSON (including escapes and
            // sender card) before it estimates the real HPKE memo fees.
            let quote;
            try {
              quote = await api('mail_fee_probe',{req:{to:bound,subject:title,body,
                require_hpke:true,reply_fingerprint:window.MailPrivacy.replyFingerprint()}});
            } catch (err) {
              if (current()) status.textContent = tr(/4096|length|too large|too long/i.test(err?.message || String(err)) ? 'full' : 'failed');
              return;
            }
            if (!current()) return;
            if (quote?.hpke !== true) { status.textContent = tr('hpke'); return; }
            if (!Number.isSafeInteger(quote.fragments) || quote.fragments < 1 || quote.fragments > 16 ||
                !Number.isSafeInteger(quote.bytes) || quote.bytes < 1 || quote.bytes > 5532 ||
                typeof quote.fee !== 'string' || typeof quote.total !== 'string') {
              status.textContent = tr('failed');
              return;
            }
            ready += ' · ' + tr('memos') + ' ' + quote.fragments + ' · ' +
              tr('fee') + ' ' + quote.fee + ' ZMR · ' + tr('quote') + ' ' + quote.total + ' ZMR';
          }
        }
        if (hpke) window.MailPrivacy.requireEncryption();
        reference = result;
        small.hidden = attach.hidden = true;
        remove.hidden = false;
        status.textContent = ready;
      } catch (_) {
        if (current()) status.textContent = tr('problem') + ' ' + tr(inline ? 'inlineLimits' : 'local');
      } finally {
        if (token === revision) {
          busy = small.disabled = attach.disabled = false;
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
    if (typeof wire !== 'string' || !wire.startsWith(prefix)) return;
    const eol = wire.indexOf('\n',prefix.length);
    if (eol < prefix.length + 102 || eol > prefix.length + 2149) return;
    const reference = wire.slice(prefix.length,eol);
    const text = wire.slice(eol + 1);
    const inline = inlineRef(reference);
    if (!(inline || valid(reference)) || !text || text.startsWith(prefix) ||
        (inline && (wire.length > 4096 || bytes(wire) > 4096))) return;
    function view(options) {
      if (!options.private || !(options.hpke === true || options.group === true)) {
        return node('div','zmd-muted', tr('blocked'));
      }
      const container = node('div','za-reader');
      const status = node('span','');
      status.setAttribute('role','status');
      const load = button(inline ? 'localOpen' : 'fetch','za-fetch',async event => {
        if (load.disabled || !event.isTrusted) return;
        load.disabled = true;
        const scope = options.group ? 'group' : 'mail';
        const epoch = generation[scope];
        const current = () => load.isConnected && epoch === generation[scope];
        try {
          status.textContent = '';
          const grant = await permission(scope, status, options);
          if (!current() || !grant) return;
          const approval = await consent(false,inline ? tr('localOpen') : reference.split('.')[0],grant.network,scope,inline);
          if (!approval || !current()) return;
          status.textContent = tr('loading');
          if (grant.group_session && grant.group_session !== options.groupSession?.()) return;
          const payload = inline ? await privateOp('private_inline',{data:reference,...approval,...grant})
            : await privateOp('private_load',{reference,...approval,...grant});
          if (!current()) return;
          if (typeof payload.text === 'string' && bytes(payload.text) <= (inline ? 1536 : 65536)) {
            container.replaceChildren(node('pre','',clean(payload.text)));
          } else if (typeof payload.image === 'string' && payload.image.length < 1500000 &&
            /^data:image\/(?:jpeg|png|gif);base64,[a-zA-Z0-9+/]+=*$/.test(payload.image)) {
            const img = node('img','');
            img.alt = tr('attach');
            img.src = payload.image;
            container.replaceChildren(img);
          } else throw Error();
        } catch (_) {
          if (current()) status.textContent = tr('problem') + (inline ? '' : ' ' + tr('local'));
        } finally { load.disabled = false; }
      });
      container.append(load,status);
      return container;
    }
    return {text,view};
  }
  const budgetError = (body,error) => body.startsWith(prefix+'i1.') &&
    /4096|length|too large|too long|invalid mail fields/i.test(error) ? tr('full') : '';
  window.ZAttachments = Object.freeze({bind,read,budgetError,envelope:() => tr('envelope')});
})();
