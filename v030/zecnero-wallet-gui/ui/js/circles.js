/* Local OpenMLS groups. The native side holds membership state and keys.
 * Manual by default. Sealed delivery requires a separate per-dialog grant. */
(() => {
  'use strict';
  let api;
  const tr = (en, zh, ko) => ({'zh-CN':zh, 'ko-KR':ko}[ZecI18n.locale()] || en);
  const title = () => tr('Private groups', '私密讨论组', '비공개 그룹');
  const size = text => new TextEncoder().encode(text).length;
  const clean = value => String(value || '').replace(
    /[\u0000-\u001f\u007f-\u009f\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, '\uFFFD');
  const short = key => key.slice(0, 9) + '…' + key.slice(-7);
  const role = value => ({
    owner:tr('Owner', '创建者', '소유자'),
    admin:tr('Admin', '管理员', '관리자'),
    member:tr('Member', '成员', '멤버')
  })[value];
  const limits = {name:80, about:500, avatar:24, body:4096, card:8192, packet:262144};
  const epoch = n => tr('Epoch ', '密钥世代 ', '에포크 ') + n;
  const expires = n => tr('Expires ', '有效期至 ', '만료 ') + new Date(n * 1000).toLocaleString(ZecI18n.locale());

  // Display the claimed recipient before the user authorizes sending an
  // invitation. Native code still verifies the entire signed key package.
  function claimedKey(card) {
    if (!/^ZMC1\.[A-Za-z0-9_-]+$/.test(card) || card.length > limits.card) return '';
    try {
      const envelope = JSON.parse(atob(card.slice(5).replace(/-/g, '+').replace(/_/g, '/')));
      return typeof envelope.author === 'string' && /^[0-9a-f]{64}$/.test(envelope.author) ? envelope.author : '';
    } catch (_) { return ''; }
  }

  async function open(network) {
    const {el, button, dialog, confirmAction, ipc} = api;
    if (document.querySelector('.ci-modal[open]')) return;
    if (!['mainnet', 'testnet', 'regtest'].includes(network)) {
      dialog(title(), el('div','ci-warning',tr('Unknown network. Reopen Community.',
        '网络无法识别，请重新打开社区。', '알 수 없는 네트워크입니다. 커뮤니티를 다시 여세요.')));
      return;
    }
    const mainnet = network === 'mainnet';
    const row = (...items) => el('div', 'ci-row', ...items);
    const note = text => el('p', 'ci-note', text);
    const key = id => el('code', 'ci-key', id);
    const disclosure = (label, ...children) => el('details', 'ci-panel', el('summary', '', label), ...children);
    const price = () => button(tr('Simulate a fee', '模拟费用', '수수료 시뮬레이션'),
      () => ZServices.openGroup(), 'ci-price');
    const banner = el('div','ci-warning',
      el('strong','',tr('OpenMLS experiment', 'OpenMLS 实验功能', 'OpenMLS 실험 기능') + ' · ' + network.toUpperCase()),
      note(tr('Manual delivery by default. A separate opt-in enables encrypted relay sync while this dialog is open. Groups are free and do not post to the chain.',
        '默认手动交付。未另行开启加密中继时不会自动送达。开启后仅在本窗口打开时同步，建群和聊天免费，不上链。',
        '기본은 수동 전달입니다. 별도 동의 시 이 창이 열려 있는 동안 암호화 중계로 동기화합니다. 그룹은 무료이며 온체인에 게시하지 않습니다.')));
    const privacy = disclosure(tr('How to exchange packets safely', '收发流程与隐私边界', '패킷 교환과 개인정보 보호'),
      el('ol', '', ...[
        tr('Compare signing keys over a separate trusted channel. Share a single-use join card privately with the owner.',
          '通过其他可信渠道核对签名公钥。申请者将一次性入组卡私下交给创建者。',
          '별도의 신뢰할 수 있는 채널로 서명 키를 확인하세요. 일회용 가입 카드를 소유자에게 비공개로 전달하세요.'),
        tr('The owner creates an invitation. The recipient imports it, checks the inviter and returns the encrypted response.',
          '创建者生成邀请包。申请者导入邀请包，核对邀请人后将加密答复交回创建者。',
          '소유자가 초대를 만듭니다. 수신자는 가져온 초대의 발신자를 확인한 후 암호화된 응답을 돌려보냅니다.'),
        tr('The owner imports the response and sends any resulting update to everyone, including new members. Import all updates in order before messaging.',
          '创建者导入答复，将生成的更新包分发给所有成员（包括新成员）。每人按顺序导入更新后再发送消息。',
          '소유자가 응답을 가져오고 생성된 업데이트를 새 멤버를 포함한 전원에게 전달합니다. 순서대로 모두 적용한 후 메시지를 보내세요.'),
        tr('Check the group ID and signing keys independently. Importing a removal for yourself deletes this group’s local history. Other people can keep copies.',
          '请独立核对讨论组编号与签名公钥。导入将自己移出讨论组的更新后，本机该组记录会被删除，其他人仍能保留副本。',
          '그룹 ID와 서명 키를 별도로 확인하세요. 본인을 제외하는 업데이트를 가져오면 이 그룹의 로컬 기록이 삭제됩니다. 다른 멤버는 사본을 보관할 수 있습니다.'),
        tr('Save each output before making another. Only the latest output can be recalled. Clipboard history and external tools may keep copies. Group IDs, packet sizes, timing and frequency can be visible.',
          '生成新包前请妥善保存当前包。程序仅可取回最后一个输出。剪贴板历史和外部工具可能保留副本，讨论组编号、包大小、通信时间和频率可能外露。',
          '다음 출력을 만들기 전에 저장하세요. 마지막 출력만 복원됩니다. 클립보드와 외부 도구에 복사본이 남을 수 있습니다. 그룹 ID, 패킷 크기, 통신 시간 및 빈도가 노출될 수 있습니다.'),
        tr('For a second device, create a fresh card on it. Verify and invite it separately. Each device has its own signing key and receives only messages after joining. Remove lost devices. Never clone live MLS state. Saved copies cannot be recalled.',
          '每台设备都要生成新的入组卡，分别核验并邀请。各设备使用独立签名密钥，仅同步加入后的消息。设备丢失后请移除，切勿复制正在使用的 MLS 状态。已保存的副本无法撤回。',
          '추가 기기에서 새 가입 카드를 생성하고 개별적으로 확인 및 초대하세요. 각 기기는 독립 서명 키로 가입 후 메시지만 받습니다. 분실 기기는 삭제하세요. 사용 중인 MLS 상태를 복제하지 마세요. 저장된 사본은 회수할 수 없습니다.')
      ].map(text => el('li', '', text))));
    const root = el('div', 'ci-root');
    const info = el('p', 'ci-info');
    info.setAttribute('role', 'status');
    const modal = dialog(title(), banner, privacy, info);
    modal.classList.add('ci-modal');
    const drafts = new Map();
    let busy = false, state, active = '', section = 'messages';
    let approved = false, disposed = false, token = '';
    // Never write a dialog token into HTML, storage, drafts or packets.
    const groupSession = () => approved && !disposed && modal.open ? token : '';
    function release() {
      pause();
      const group_session = token;
      token = '';
      approved = false;
      if (group_session) ipc('circle_close', {group_session}).catch(() => {});
    }
    function call(action) {
      if (disposed || !modal.open || (mainnet && !groupSession())) throw Error();
      return ipc('circle', {network, approved, action, group_session:groupSession() || undefined,
        delivery_session:relayToken || undefined});
    }
    function field(label, limit, multi = false) {
      const f = el(multi ? 'textarea' : 'input');
      f.maxLength = limit;
      f.placeholder = label;
      f.setAttribute('aria-label', label);
      f.autocomplete = 'off';
      f.autocapitalize = 'off';
      f.spellcheck = false;
      return f;
    }
    let relayToken = '', retryTimer, failures = 0, retryAfter = 0, polling = false, refresh = false;
    const endpoint = field(tr('Relay origin', '中继地址', '중계 서버 주소'), 512);
    endpoint.className = 'ci-endpoint';
    endpoint.placeholder = 'https://relay.example.org';
    endpoint.dir = 'ltr';
    endpoint.inputMode = 'url';
    const grant = api.check(tr('Enable this relay for all my groups and pending deliveries in this dialog.',
      '我同意本窗口内所有群组及待投递队列使用此中继。', '이 창의 모든 그룹과 전송 대기열에서 이 중계 서버를 사용합니다.'), false);
    grant.box.autocomplete = 'off';
    const start = button(tr('Enable sync', '启用同步', '동기화 켜기'), startSync, 'ci-start');
    const stop = button(tr('Pause sync', '暂停同步', '동기화 중지'), () => pause(), 'ci-stop');
    const retry = button(tr('Sync now', '立即同步', '지금 동기화'), () => schedule(0), 'ci-retry');
    const relayNotice = note('');
    relayNotice.setAttribute('role','status');
    relayNotice.classList.add('ci-status');
    const panelName = tr('Encrypted relay', '加密中继', '암호화 중계');
    const delivery = disclosure(panelName, note(tr(
      'Enter the same ZecMail group relay on each device. Use HTTPS, or HTTP on loopback. Exchange the first card and invitation privately. Enable before accepting for automatic responses, key updates and messages.',
      '请在每台设备上填写同一 ZecMail 群中继地址。使用 HTTPS，本机回环可用 HTTP。私下交换入组卡和邀请。接受邀请前启用，可自动传递答复、密钥更新及消息。',
      '모든 기기에 같은 ZecMail 그룹 중계 주소를 입력하세요. HTTPS 또는 로컬 루프백 HTTP를 사용합니다. 최초 카드와 초대는 비공개로 교환하고, 수락 전에 동기화를 켜면 응답, 키 갱신, 메시지가 자동 전달됩니다.')),
      endpoint, note(network.toUpperCase() + ' · ' + tr(
        'The relay sees IPs, opaque routes, sizes and times. It can retain ciphertext, delay or drop packets. Delivery depends on retention and re-enabling sync. A relay receipt does not confirm reading. Membership changes can invalidate offline sends. No wallet payments.',
        '中继可见 IP、通道标识、大小和时间，可能留存密文、延迟或丢弃数据。离线接收取决于中继保留和重新启用同步。中继回执不代表已读。成员变动可能使离线发送失效。不会从钱包扣款。',
        '중계는 IP, 임의 경로, 크기와 시간을 볼 수 있고 암호문을 보관하거나 지연 또는 삭제할 수 있습니다. 오프라인 수신은 서버 보관과 동기화 재개에 달려 있습니다. 수신 확인은 읽음을 보장하지 않습니다. 멤버 변경 시 오프라인 전송이 무효가 될 수 있습니다. 결제는 없습니다.')),
      grant.label, row(start, retry, stop));
    delivery.classList.add('ci-delivery');
    const pair = () => ({network, group_session:groupSession() || undefined});
    const sendLabel = () => relayToken
      ? tr('Encrypt and send', '加密并发送', '암호화 후 보내기')
      : tr('Encrypt message', '加密消息', '메시지 암호화');
    function deliveryStatus() {
      const on = !!relayToken, d = state?.delivery || {};
      for (const {submit} of drafts.values()) submit.textContent = sendLabel();
      const label = on ? tr('On','开启','켜짐') : tr('Off','关闭','꺼짐');
      const count = tr('Queued ','排队 ','대기 ') + (d.pending || 0);
      delivery.querySelector('summary').textContent = [panelName, label, count].join(' · ');
      endpoint.disabled = on;
      grant.box.disabled = on;
      start.disabled = !grant.box.checked || !endpoint.value.trim();
      start.hidden = on;
      stop.hidden = retry.hidden = !on;
      retry.disabled = polling || performance.now() < retryAfter;
      const stale = d.stale ? tr('Expired before delivery. Review and resend manually if appropriate. ',
        '有消息在投递前已失效，请核对成员后自行决定是否重发。', '전송 전 만료된 메시지가 있습니다. 멤버 확인 후 필요할 때만 다시 보내세요. ') + d.stale : '';
      const rejected = d.rejected ? tr('Invalid packets ignored ','已忽略无效包 ','잘못된 패킷 제외 ') + d.rejected : '';
      relayNotice.textContent = [delivery.dataset.status, stale, rejected].filter(Boolean).join(' · ');
    }
    endpoint.addEventListener('input', () => { grant.box.checked = false; deliveryStatus(); });
    grant.box.addEventListener('change', deliveryStatus);
    async function startSync(event) {
      if (!event.isTrusted || !grant.box.checked || busy || disposed || !modal.open || relayToken) return;
      const origin = endpoint.value.trim();
      if (!origin) return;
      busy = root.inert = true;
      try {
        const value = await ipc('circle_delivery_start', {...pair(),origin,approved:true,mainnet_ack:mainnet});
        if (typeof value !== 'string' || !/^[0-9a-f]{64}$/.test(value)) throw Error();
        relayToken = value;
        if (disposed || !modal.open) {pause();return;}
        failures = 0;
        delivery.dataset.status = tr('Syncing…','正在同步…','동기화 중…');
        schedule(0);
      } catch (_) {
        delivery.dataset.status = tr('Check the relay origin. Finish any queued deliveries on the original server first.',
          '请核对中继地址。有排队消息时，须先在原中继完成投递。','중계 주소를 확인하세요. 전송 대기열이 있다면 기존 서버에서 먼저 완료하세요.');
      } finally { busy = root.inert = false; deliveryStatus(); }
    }
    function pause() {
      clearTimeout(retryTimer);
      const delivery_session = relayToken;
      relayToken = '';
      if (delivery_session) ipc('circle_delivery_stop',{delivery_session}).catch(() => {});
      grant.box.checked = false;
      delivery.dataset.status = '';
      deliveryStatus();
    }
    function schedule(delay) {
      clearTimeout(retryTimer);
      if (!disposed && relayToken && modal.open) retryTimer = setTimeout(sync, Math.max(delay,retryAfter-performance.now()));
    }
    function reconnect() { if (!document.hidden && !polling) schedule(0); }
    window.addEventListener('online',reconnect);
    document.addEventListener('visibilitychange',reconnect);
    async function sync() {
      if (disposed || !relayToken || !modal.open) return;
      if (busy || polling || document.hidden) return schedule(1000);
      const delivery_session = relayToken;
      const prior = state;
      polling = true;
      deliveryStatus();
      let delay = 8500;
      try {
        const result = await ipc('circle_delivery_sync',{...pair(),delivery_session});
        if (disposed || relayToken !== delivery_session) return;
        if (busy || state !== prior) {
          refresh = true;
          delay = 500;
          return;
        }
        const next = refresh ? await call({kind:'list'}) : result.view;
        if (disposed || relayToken !== delivery_session || busy || state !== prior) return;
        refresh = false;
        if (next) {
          state = next;
          const focused = document.activeElement;
          render();
          if (focused?.isConnected && root.contains(focused)) focused.focus({preventScroll:true});
        } else state.delivery = result.delivery;
        if (result.limited) {
          delay = 60000;
          retryAfter = performance.now()+delay;
          delivery.dataset.status = tr('Relay rate limit reached. Retrying in one minute.',
            '中继请求频率受限，一分钟后重试。','중계 요청 한도 초과. 1분 후 재시도합니다.');
          return;
        }
        if (result.failed) throw Error();
        failures = 0;
        delivery.dataset.status = result.blocked ? tr('Missing or invalid update. Check delivery order and import missing packets.',
          '更新缺失或无效。请核对顺序并手动导入缺失包。','업데이트 누락 또는 오류입니다. 순서를 확인하고 빠진 패킷을 가져오세요.') :
          tr('Last check ', '上次检查 ', '최근 확인 ') + new Date().toLocaleTimeString(ZecI18n.locale());
        if (result.more && !result.blocked) delay = 1800;
      } catch (_) {
        if (disposed || relayToken !== delivery_session) return;
        delay = Math.min(60000, 5000 * 2 ** Math.min(failures++,4));
        delivery.dataset.status = tr('Relay unavailable. Keeping the queue and retrying.',
          '中继不可用，已保留队列，将自动重试。', '중계를 사용할 수 없습니다. 대기열 유지 후 재시도합니다.');
      } finally {
        polling = false;
        if (!disposed) {deliveryStatus();schedule(delay);}
      }
    }
    deliveryStatus();
    const packet = field(tr('Paste incoming packet', '粘贴收到的数据包', '받은 패킷 붙여넣기'), limits.packet, true);
    const outgoing = field(tr('Outgoing packet', '待交付数据包', '전달할 패킷'), limits.packet, true);
    outgoing.readOnly = true;
    const destination = note('');
    const output = el('div', 'ci-panel ci-output', destination, outgoing,
      row(button(tr('Copy packet', '复制数据包', '패킷 복사'), async () => {
        try {
          await navigator.clipboard.writeText(outgoing.value);
          notice(tr('Copied. Deliver privately.', '已复制，请私下交付。', '복사했습니다. 비공개로 전달하세요.'));
        } catch (_) {
          outgoing.focus();
          outgoing.select();
          notice(tr('Copy the selection manually.', '请手动复制选中内容。', '선택한 내용을 직접 복사하세요.'));
        }
      }, 'ci-copy'), button(tr('Hide', '隐藏', '숨기기'), hideOutput)));
    output.hidden = true;
    const imports = disclosure(tr('Import a packet', '导入数据包', '패킷 가져오기'), packet,
      button(tr('Import', '导入', '가져오기'), () => {
        const value = packet.value.trim();
        if (!value) return packet.focus();
        return action({kind:'import', packet:value});
      }, 'ci-import'));
    imports.classList.add('ci-imports');
    const identity = key('');
    const make = createGroup();
    const inbox = el('div', 'ci-stack ci-inbox');
    const groups = el('div', 'ci-stack ci-groups');
    const detail = el('div', 'ci-stack ci-detail');
    const toolbar = row(button(tr('New join card', '生成入组卡', '가입 카드 만들기'),
      () => action({kind:'card'}), 'ci-card'),
    button(tr('Last output', '取回上次输出', '마지막 출력'), () => action({kind:'last'}), 'ci-last'));
    root.append(disclosure(tr('My signing key', '我的签名公钥', '내 서명 공개 키'), identity),
      delivery, relayNotice, toolbar, output, imports, make, inbox, el('div', 'ci-layout', groups, detail));
    function hideOutput() {
      outgoing.value = destination.textContent = '';
      output.hidden = true;
    }
    function dispose() {
      if (disposed) return;
      disposed = true;
      release();
      window.removeEventListener('pagehide', dismiss);
      window.removeEventListener('zecmail-session-unavailable', dismiss);
      window.removeEventListener('online',reconnect);
      document.removeEventListener('visibilitychange',reconnect);
      for (const draft of drafts.values()) draft.input.value = '';
      drafts.clear();
      state = null;
      hideOutput();
      packet.value = identity.textContent = info.textContent = '';
      root.replaceChildren();
      window.dispatchEvent(new Event('zecmail-circles-closed'));
    }
    function dismiss() {
      dispose();
      if (modal.open) modal.close();
    }
    modal.addEventListener('close', dispose, {once:true});
    window.addEventListener('pagehide', dismiss);
    window.addEventListener('zecmail-session-unavailable', dismiss);
    function notice(text, problem = false) {
      info.textContent = text;
      info.classList.toggle('warn', problem);
      if (problem) info.scrollIntoView({block:'nearest'});
    }
    function deliver(kind, value) {
      outgoing.value = value;
      output.hidden = false;
      destination.textContent = kind === 'card'
        ? tr('Public, single-use card. Share privately with the verified owner.',
          '一次性公开入组卡，仅私下交给已核对身份的创建者。', '일회용 공개 카드입니다. 확인된 소유자에게만 비공개로 전달하세요.')
        : kind === 'invite'
          ? tr('Send only to the invitee.', '仅交给受邀者。', '초대 대상에게만 전달하세요.')
          : kind === 'answer' || kind === 'leave' || kind === 'request'
            ? tr('Return this to the owner for processing.', '请交回创建者处理。', '소유자에게 전달하여 처리하세요.')
            : kind === 'last'
              ? tr('Verify the original destination before sharing.', '请先核实原接收方，再私下交付。', '원래 수신자를 확인한 후 전달하세요.')
              : tr('Deliver in order to all current members, including anyone just added.',
                '按顺序交给所有现有成员，包括刚加入的成员。', '새 멤버를 포함한 모든 현재 멤버에게 순서대로 전달하세요.');
      output.scrollIntoView({block:'nearest'});
    }
    async function action(request) {
      if (busy || disposed || !modal.open) return false;
      busy = root.inert = true;
      notice(tr('Processing locally…', '正在本地处理…', '로컬 처리 중…'));
      try {
        let next, route = request.kind;
        if (request.kind === 'invite' && state.groups.find(g => g.id === request.group)?.owner !== state.me) route = 'request';
        try {
          next = await call(request);
        } catch (err) {
          if (request.kind !== 'import' || !modal.open) throw err;
          const [prompt, group, from, who] = String(err?.message || err).split('\n');
          if (prompt !== 'Approve invitation request?') throw err;
          if (![group, from, who].every(id => /^[0-9a-f]{64}$/.test(id || ''))) throw err;
          const details = [
            tr('Group', '讨论组', '그룹') + ' · ' + group,
            tr('Requested by', '申请人', '요청자') + ' · ' + from,
            tr('Invitee', '受邀者', '초대 대상') + ' · ' + who
          ].join('\n');
          if (!await confirmAction(tr('Approve invitation request?', '批准邀请申请？', '초대 요청을 승인할까요?'),
            tr('Check the group and both keys independently before approving.', '请通过可信渠道核对讨论组及双方公钥后再批准。',
              '그룹과 양쪽 공개 키를 별도 채널로 먼저 확인하세요.') + '\n' + details, tr('Approve', '批准', '승인'))) {
            notice('');
            return false;
          }
          if (!modal.open) return false;
          next = await call({...request, approve_request:true});
          route = 'invite';
        }
        if (disposed || !modal.open) return false;
        if (request.kind === 'create') {
          active = next.groups.find(g => !state.groups.some(before => before.id === g.id))?.id || '';
          section = 'members';
        }
        if (request.kind === 'import') { packet.value = ''; imports.open = false; }
        if (request.kind === 'send') drafts.delete(request.group);
        if (!state && next.delivery?.origin) endpoint.value = next.delivery.origin;
        state = next;
        deliveryStatus();
        render();
        if (next.queued) {
          hideOutput();
          notice(tr('Encrypted and queued. Keep sync on to deliver.', '已加密排队，请保持同步以完成投递。', '암호화 후 대기열에 추가했습니다. 동기화를 유지하세요.'));
          schedule(0);
          return true;
        }
        if (next.output) deliver(route, next.output);
        else if (['last','import','revoke'].includes(request.kind)) hideOutput();
        if (!next.output && request.kind === 'last') {
          notice(tr('No output yet.', '暂无输出。', '아직 출력이 없습니다.'));
          return true;
        }
        notice(request.kind === 'list' ? '' : next.output
          ? tr('Packet ready. Deliver it manually.', '数据包已生成，请手动交付。', '패킷이 준비되었습니다. 직접 전달하세요.')
          : tr('Processed locally.', '本地处理完成。', '로컬 처리를 완료했습니다.'));
        return true;
      } catch (_) {
        // Never echo an exception that could contain a packet or an attachment key.
        notice(tr('Operation failed. Check keys, packet order, expiry, permissions and size limits.',
          '操作失败。请核对公钥、数据包顺序、有效期、权限及大小限制。',
          '실패했습니다. 공개 키, 패킷 순서, 만료, 권한 및 크기 제한을 확인하세요.'), true);
        return false;
      } finally { busy = root.inert = false; }
    }

    function createGroup() {
      const name = field(tr('Group name', '讨论组名称', '그룹 이름'), limits.name);
      const avatar = field(tr('Avatar · emoji', '头像 · 表情符号', '아바타 · 이모지'), limits.avatar);
      const about = field(tr('Description', '简介', '설명'), limits.about);
      const setting = api.check(tr('Allow all members to request invites', '允许全体成员申请邀请', '모든 멤버의 초대 요청 허용'), false);
      const submit = button(tr('Create locally · free', '本地免费创建', '로컬에서 무료로 만들기'), async () => {
        if (!state) return;
        if (!name.value.trim()) return name.focus();
        for (const [label, input] of Object.entries({name, about, avatar})) {
          if (size(input.value.trim()) > limits[label]) {
            input.focus();
            return notice(input.placeholder + ' · ' + limits[label] + ' B', true);
          }
        }
        if (await action({kind:'create', name:name.value.trim(), about:about.value.trim(),
          avatar:avatar.value.trim(), invite_all:setting.box.checked, approved:true})) {
          form.open = setting.box.checked = false;
          name.value = avatar.value = about.value = '';
          detail.scrollIntoView({block:'nearest'});
        }
      }, 'primary ci-create');
      const form = disclosure(tr('Create a group', '创建讨论组', '그룹 만들기'),
        name, avatar, about, setting.label,
        note(tr('Owners approve all invitations. Admins may request them. Add members after creation. Only messages after joining are shared.',
          '创建者审批所有邀请，管理员可提交申请。创建后可邀请成员，新人仅接收加入后的消息。',
          '소유자가 모든 초대를 승인하고 관리자는 요청할 수 있습니다. 그룹을 만든 후 초대하세요. 가입 후 메시지만 공유합니다.')),
        mainnet ? row(submit) : row(price(), submit));
      form.classList.add('ci-new');
      return form;
    }
    function invitation(invite) {
      function respond(accept) {
        return async () => {
          if (accept && !await confirmAction(tr('Accept invitation?', '接受邀请？', '초대를 수락할까요?'),
            (relayToken ? tr('Verify the owner key independently. Your encrypted response will be queued for automatic delivery.',
              '请独立核对创建者公钥。确认后，加密答复将进入自动投递队列。',
              '소유자 키를 별도로 확인하세요. 암호화된 응답은 자동 전송 대기열에 추가됩니다.') :
            tr('Verify the inviter independently. Return the response and wait for the owner’s membership update.',
              '请独立核对邀请者公钥。交回答复后，需等待创建者分发入组更新包。',
              '초대자의 키를 별도로 확인하세요. 응답 전달 후 소유자의 가입 업데이트를 기다리세요.')) +
            '\n' + clean(invite.name) + '\n' + invite.group + '\n' + invite.from, tr('Accept', '接受', '수락'))) return;
          return action({kind:'answer', id:invite.id, accept});
        };
      }
      return el('div', 'ci-panel', el('strong','',tr('Invitation', '收到邀请', '초대') + ' · ' + clean(invite.name)),
        note(tr('Group ID', '讨论组编号', '그룹 ID')), key(invite.group),
        note(tr('Owner signing key', '创建者签名公钥', '소유자 서명 키')), key(invite.from), note(expires(invite.expires)),
        row(button(tr('Accept', '接受', '수락'), respond(true), 'ci-accept'),
          button(tr('Decline', '拒绝', '거절'), respond(false), 'ci-decline')));
    }
    function members(group) {
      const pane = el('div', 'ci-stack');
      const owner = group.owner === state.me;
      const admin = group.members.some(m => m.id === state.me && m.role === 'admin');
      if (owner || admin || group.invite_all) {
        const card = field(tr('Paste single-use join card', '粘贴一次性入组卡', '일회용 가입 카드 붙여넣기'), limits.card, true);
        const invite = button(owner ? tr('Create invitation', '生成邀请包', '초대 만들기')
          : tr('Ask owner to invite', '向创建者申请邀请', '소유자에게 초대 요청'), async () => {
          const value = card.value.trim();
          if (!value) return card.focus();
          const who = claimedKey(value);
          if (!who) return notice(tr('Invalid join card.', '入组卡无效。', '잘못된 가입 카드입니다.'), true);
          if (!await confirmAction(tr('Check the invitee', '核对受邀者', '초대 대상 확인'),
            tr('Independently verify the signing key shown on this card. The app will verify the signature before issuing an invitation.',
              '请通过其他可信渠道核对此卡声明的签名公钥。程序会在生成邀请前校验签名。',
              '카드에 표시된 서명 공개 키를 별도 채널에서 확인하세요. 앱에서 초대를 만들기 전에 서명을 검증합니다.') +
            '\n' + who + '\n' + clean(group.name), tr('Continue', '继续', '계속'))) return;
          return action({kind:'invite', group:group.id, card:value});
        }, 'ci-invite');
        pane.append(el('div', 'ci-panel', note(tr('Verify the card source. Invitations expire in 24 hours.',
          '请核对入组卡来源。邀请 24 小时后失效。', '카드 출처를 확인하세요. 초대는 24시간 후 만료됩니다.')), card, invite));
      }
      for (const item of state.pending.filter(item => item.group === group.id)) {
        pane.append(el('div', 'ci-panel', note(tr('Pending invitation', '待处理邀请', '대기 중인 초대')),
          key(item.who), note(expires(item.expires)), button(tr('Revoke', '撤销邀请', '초대 취소'),
            () => action({kind:'revoke', id:item.id}), 'ci-revoke')));
      }
      for (const m of group.members) {
        const card = el('div', 'ci-panel', el('strong', '', role(m.role) +
          (m.id === state.me ? tr(' · You', ' · 你', ' · 나') : '')), key(m.id));
        if (owner && m.id !== state.me) {
          const promote = m.role !== 'admin';
          const change = promote ? tr('Make admin', '设为管理员', '관리자 지정') : tr('Make member', '设为普通成员', '일반 멤버로 변경');
          const remove = tr('Remove member', '移除成员', '멤버 삭제');
          card.append(row(button(change, async () => {
            if (await confirmAction(change, m.id, change))
              await action({kind:'role', group:group.id, member:m.id, admin:promote});
          }, 'ci-role'), button(remove, async () => {
            if (await confirmAction(remove, m.id + '\n' + tr('Deliver the key update to all remaining members before messaging. The removed member may keep old messages.',
              '请先把密钥更新包交给所有剩余成员，再发送消息。已移除的成员可能保留旧消息。',
              '메시지를 보내기 전에 남은 모든 멤버에게 키 업데이트를 전달하세요. 삭제된 멤버는 이전 메시지를 보관할 수 있습니다.'), remove))
              await action({kind:'remove', group:group.id, member:m.id});
          }, 'ci-remove')));
        }
        pane.append(card);
      }
      if (!owner) {
        const leave = tr('Request to leave', '申请退出讨论组', '탈퇴 요청');
        const warning = tr('Membership continues until the owner imports this request and distributes the update.',
          '创建者导入申请并分发更新前，你的成员资格仍然有效。', '소유자가 요청을 가져와 업데이트를 배포할 때까지 멤버 자격이 유지됩니다.');
        pane.append(note(warning), button(leave, async () => {
          if (await confirmAction(leave, warning, leave)) await action({kind:'leave', group:group.id});
        }, 'ci-leave'));
      }
      return pane;
    }
    function messages(group) {
      const pane = el('div', 'ci-stack');
      const search = field(tr('Search local history', '搜索本地聊天记录', '로컬 기록 검색'), 128);
      const list = el('div', 'ci-stack ci-history');
      const byId = new Map(group.messages.map(m => [m.id, m]));
      const quoted = id => byId.has(id)
        ? short(byId.get(id).author) + ' · ' + clean(ZMarkdown.plain(byId.get(id).body)).slice(0, 125)
        : tr('Earlier message unavailable', '未找到被引用的消息', '이전 메시지를 볼 수 없음');
      let draft = drafts.get(group.id);
      if (!draft) {
        const input = field(tr('Write a private message', '输入私密消息', '비공개 메시지 작성'), limits.body, true);
        const counter = el('span', 'ci-note');
        const compose = el('div', 'ci-panel ci-compose', input);
        ZMarkdown.editor(input, {private:true, group:true, groupSession, groupNetwork:network});
        const submit = button(sendLabel(), async () => {
          const body = ZMarkdown.encode(input);
          if (!body.trim() || size(body) > limits.body) return input.focus();
          await action({kind:'send', group:group.id, body, reply:draft.reply});
        }, 'primary ci-send');
        const update = () => {
          const body = ZMarkdown.encode(input);
          counter.textContent = size(body) + ' / ' + limits.body + ' B';
          submit.disabled = !body.trim() || size(body) > limits.body;
        };
        input.addEventListener('input', update);
        update();
        compose.append(row(counter, submit));
        draft = {input, compose, submit, reply:''};
        drafts.set(group.id, draft);
      }
      const reference = row();
      function reply(id) {
        draft.reply = id;
        reference.hidden = !id;
        reference.replaceChildren();
        if (id) reference.append(el('blockquote', 'ci-quote', quoted(id)), button(
          tr('Cancel reply', '取消回复', '답장 취소'), () => reply(''), 'ci-cancel'));
      }
      reply(draft.reply);
      let offset = 0;
      function draw() {
        const q = search.value.trim().toLowerCase();
        const matches = group.messages.filter(m => !q || ZMarkdown.plain(m.body).toLowerCase().includes(q) || m.author.includes(q));
        list.replaceChildren();
        if (!matches.length) list.append(note(tr('No local messages', '没有本地消息', '로컬 메시지 없음')));
        // Bound the number of simultaneous rich-text views, even at the
        // native history limit. Search still covers the entire transcript.
        const end = matches.length - offset;
        if (end > 40) list.append(button(tr('Older messages', '更早消息', '이전 메시지'),
          () => { offset += 40; draw(); }, 'ci-older'));
        for (const item of matches.slice(Math.max(0, end - 40), end)) {
          const sender = el('bdi', '', short(item.author));
          sender.title = item.author;
          const msg = el('div', 'ci-message', row(sender, note(epoch(item.epoch)),
            button(tr('Reply', '回复', '답장'), () => {
              reply(item.id);
              draft.input.focus();
            }, 'ci-reply')));
          if (item.reply) msg.append(el('blockquote', 'ci-quote', quoted(item.reply)));
          msg.append(ZMarkdown.render(item.body, {private:true, group:true, groupSession, groupNetwork:network}));
          list.append(msg);
        }
        if (offset) list.append(button(tr('Newer messages', '更新消息', '최신 메시지'),
          () => { offset -= 40; draw(); }, 'ci-newer'));
        list.scrollTop = list.scrollHeight;
      }
      search.addEventListener('input', () => { offset = 0; draw(); });
      pane.append(search, list, reference, draft.compose);
      draw();
      requestAnimationFrame(() => { if (!search.value) list.scrollTop = list.scrollHeight; });
      return pane;
    }
    function render() {
      identity.textContent = state.me;
      inbox.replaceChildren(...state.invites.map(invitation));
      const selected = state.groups.find(group => group.id === active) || state.groups[0];
      active = selected?.id || '';
      groups.replaceChildren();
      detail.replaceChildren();
      for (const id of drafts.keys()) {
        if (!state.groups.some(group => group.id === id)) drafts.delete(id);
      }
      if (!selected) {
        detail.append(note(tr('Create a group or exchange a join card with an owner.',
          '创建讨论组，或向创建者发送入组卡。', '그룹을 만들거나 소유자에게 가입 카드를 보내세요.')));
        return;
      }
      for (const g of state.groups) {
        const tab = button(clean(g.avatar) + ' ' + clean(g.name), () => {
          active = g.id;
          section = 'messages';
          render();
        }, 'ci-group');
        tab.setAttribute('aria-pressed', String(active === g.id));
        if (g.muted) tab.append(el('span', 'ci-note', tr('Muted', '免打扰', '알림 끔')));
        else if (g.unread > 0) tab.append(el('span', 'ci-badge', String(g.unread)));
        groups.append(tab);
      }
      const g = selected;
      const head = el('div', 'ci-stack', row(el('h3', '', clean(g.avatar) + ' ' + clean(g.name)), note(epoch(g.epoch))),
        note(clean(g.about)), disclosure(tr('Group ID and owner', '讨论组编号与创建者', '그룹 ID 및 소유자'), key(g.id), key(g.owner)));
      const controls = row();
      for (const [id, text] of [['messages', tr('Messages', '消息', '메시지')],
        ['members', tr('Members', '成员', '멤버') + ' · ' + g.members.length]]) {
        const tab = button(text, () => { section = id; render(); }, 'ci-' + id);
        tab.setAttribute('aria-pressed', String(id === section));
        controls.append(tab);
      }
      controls.append(button(g.muted ? tr('Unmute', '取消免打扰', '알림 켜기') : tr('Mute', '免打扰', '알림 끄기'),
        () => action({kind:'mute', group:g.id, value:!g.muted}), 'ci-mute'));
      if (g.unread > 0) controls.append(button(tr('Mark read', '标记已读', '읽음으로 표시'),
        () => action({kind:'read', group:g.id}), 'ci-read'));
      detail.append(head, controls, section === 'members' ? members(g) : messages(g));
    }
    if (mainnet) {
      const consent = api.check(tr('I understand and want to use mainnet groups in this dialog.',
        '我已了解，仅在本次打开时启用主网讨论组。',
        '위 내용을 이해했으며 이 창에서만 메인넷 그룹을 사용하겠습니다.'), false);
      consent.box.autocomplete = 'off';
      const enter = button(tr('Open mainnet groups', '进入主网讨论组', '메인넷 그룹 열기'), async event => {
        if (!event.isTrusted || !consent.box.checked || approved || disposed || !modal.open) return;
        approved = true;
        enter.disabled = true;
        consent.box.disabled = true;
        try {
          const granted = await ipc('circle_open', {network, approved:true});
          if (typeof granted !== 'string' || !/^[0-9a-f]{64}$/.test(granted)) throw Error();
          token = granted;
          // The dialog may have been dismissed while native work was queued.
          if (disposed || !modal.open) { release(); return; }
        } catch (_) {
          release();
          if (disposed || !modal.open) return;
          consent.box.disabled = false;
          enter.disabled = !consent.box.checked;
          notice(tr('Could not authorize groups. Reopen Community.', '讨论组授权失败，请重新打开社区。',
            '그룹을 승인하지 못했습니다. 커뮤니티를 다시 여세요.'), true);
          return;
        }
        // Keep asynchronous Markdown readers connected during the first render.
        root.hidden = true;
        panel.after(root);
        if (await action({kind:'list'})) {
          panel.remove();
          root.hidden = false;
          toolbar.querySelector('button').focus({preventScroll:true});
        } else {
          root.remove();
          release();
          consent.box.disabled = false;
          enter.disabled = !consent.box.checked;
        }
      }, 'primary ci-enable');
      enter.disabled = true;
      consent.box.addEventListener('change', () => { enter.disabled = approved || !consent.box.checked; });
      const panel = el('section','ci-panel ci-opt-in',
        note(tr('This experimental feature has not been independently audited. Avoid sensitive content. Check signing keys through a separate trusted channel. Recipients and clipboard tools can keep copies.',
          '此实验功能尚未经过独立审计，请避免发送敏感信息。请通过其他可信渠道核对签名公钥。接收人和剪贴板工具可能保留副本。',
          '이 실험 기능은 독립적인 감사를 받지 않았습니다. 민감한 내용은 피하고 별도의 신뢰할 수 있는 경로로 서명 키를 확인하세요. 수신자와 클립보드 도구가 사본을 보관할 수 있습니다.')),
        consent.label, row(button(tr('Cancel','取消','취소'), dismiss, 'ci-cancel-open'), enter));
      modal.append(panel);
    } else {
      modal.append(root);
      await action({kind:'list'});
    }
  }
  window.ZCircles = Object.freeze({title, connect:config => {api = config;}, open});
})();
