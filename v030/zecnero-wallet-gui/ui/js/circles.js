/* Local OpenMLS groups. The native side holds membership state and keys.
 * Delivery is manual. Mainnet opt-in is scoped to one open dialog. */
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
      note(tr('Manual delivery. Copy each encrypted packet and send it privately. Creating a group and encrypting messages are free. No automatic delivery or on-chain posting.',
        '需手动交付。请复制加密数据包并私下发送。建群和加密消息免费，程序不会自动送达或发布到链上。',
        '암호화된 패킷을 복사해 직접 비공개로 전달하세요. 그룹 생성과 메시지 암호화는 무료이며, 자동 전송이나 온체인 게시는 없습니다.')));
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
        tr('New members receive no prior history. Saved copies cannot be recalled. Forward secrecy is unverified. Only explicitly approved encrypted IPFS transfers use the network in this tool.',
          '新成员不接收入组前的历史。已保存的副本无法撤回。前向保密性未经验证。本工具仅在明确同意后联网传输加密的 IPFS 附件。',
          '가입 전 기록은 공유하지 않습니다. 저장된 사본은 회수할 수 없습니다. 전방향 안전성은 검증되지 않았습니다. 이 도구는 명시적 동의를 받은 암호화 IPFS 전송에만 네트워크를 사용합니다.')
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
      const group_session = token;
      token = '';
      approved = false;
      if (group_session) ipc('circle_close', {group_session}).catch(() => {});
    }
    function call(action) {
      if (disposed || !modal.open || (mainnet && !groupSession())) throw Error();
      return ipc('circle', {network, approved, action, group_session:groupSession() || undefined});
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
      toolbar, output, imports, make, inbox, el('div', 'ci-layout', groups, detail));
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
        state = next;
        render();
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
            tr('Verify the inviter independently. Return the response and wait for the owner’s membership update.',
              '请独立核对邀请者公钥。交回答复后，需等待创建者分发入组更新包。',
              '초대자의 키를 별도로 확인하세요. 응답 전달 후 소유자의 가입 업데이트를 기다리세요.') +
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
        const submit = button(tr('Encrypt message', '加密消息', '메시지 암호화'), async () => {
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
        draft = {input, compose, reply:''};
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
