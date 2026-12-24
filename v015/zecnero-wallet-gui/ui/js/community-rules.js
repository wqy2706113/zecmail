/* A versioned, local reading preference. This panel has no wallet or network operations. */
(function () {
  'use strict';
  const key = 'zecmail.community.rules.v1';
  const identity = 'A separate password protects your local social key. Your public key links your posts across all five boards. Even Midnight is public.';
  const privacy = 'Never ask for or share seed phrases, private or viewing keys, passwords or codes. Get consent before sharing photos or messages. Hide identifying details. No doxxing.';
  const respect = 'Debate ideas. No harassment, hate, threats or intimate images. Never groom, exploit or harm minors.';
  const safety = 'No scams, impersonation, phishing, malware, unauthorized access, illegal trade or referrals to these services.';
  const sources = 'Choose the right board. Credit sources, label speculation and disclose conflicts of interest. No spam, fake likes or ranking manipulation.';
  const chain = 'Each on-chain action requires confirmation and costs real ZMR on mainnet. The public record is permanent.';
  const media = 'IPFS uploads are public even if you discard the draft. Peers may see your IP address and keep copies.';
  const reports = 'Open ••• on a post to report it locally or block the author. Reports hide posts on this device only. No report is sent to a server.';

  Object.assign(window.ZecMailLocaleCatalog, {
    'Community rules': ['社区规则', '커뮤니티 규칙'],
    'No registration required': ['无需注册', '가입 불필요'],
    [identity]: [
      '请用独立密码保护本机社区密钥。同一公钥可以关联你在五个板块的发言，午夜树洞也公开可见。',
      '별도의 암호로 이 기기의 소셜 키를 보호하세요. 다섯 게시판에 쓴 글은 공개 키를 통해 연결됩니다. 심야 이야기의 글도 공개됩니다.'
    ],
    'Protect privacy': ['保护隐私', '개인정보 보호'],
    [privacy]: [
      '不要索取或分享助记词、私钥、查看密钥、密码或验证码。转贴照片或私信先征得同意，遮住身份信息。禁止人肉搜索。',
      '복구 문구, 개인 키, 조회 키, 암호, 인증 코드를 요구하거나 공유하지 마세요. 사진이나 메시지는 동의를 얻고 신원을 가린 뒤 공유하세요. 신상 공개는 금지합니다.'
    ],
    'Respect each other': ['尊重彼此', '서로 존중하기'],
    [respect]: [
      '讨论时请就事论事。禁止骚扰、仇恨言论、威胁和传播私密影像。严禁诱骗、剥削或伤害未成年人。',
      '의견에 대해 토론하세요. 괴롭힘, 혐오 발언, 협박, 사적인 성적 이미지 유포를 금지합니다. 미성년자를 유인하거나 착취하거나 해치는 행위는 엄금합니다.'
    ],
    'Explore safely': ['安全探索', '안전하게 탐색하기'],
    [safety]: [
      '禁止诈骗、冒充他人、钓鱼、散播恶意程序、未经授权入侵、非法交易或为这些行为引流。',
      '사기, 사칭, 피싱, 악성 프로그램 유포, 무단 침입, 불법 거래 및 이를 알선하는 행위를 금지합니다.'
    ],
    'Give credit and context': ['认真分享', '출처와 맥락 밝히기'],
    [sources]: [
      '选对板块，注明出处，标明推测和利益关系。禁止刷屏、滥发广告、刷赞或操纵热榜。',
      '주제에 맞는 게시판을 고르고 출처, 추측, 이해관계를 밝히세요. 도배, 스팸, 허위 좋아요와 순위 조작을 금지합니다.'
    ],
    'Before you publish': ['发布前再确认', '게시 전 확인'],
    [chain]: [
      '每次上链都要确认，主网会收取真实 ZMR 手续费。链上记录永久公开，无法抹去。',
      '온체인 작업마다 확인이 필요하며 메인넷에서는 실제 ZMR 수수료가 듭니다. 공개된 온체인 기록은 영구히 남습니다.'
    ],
    [media]: [
      '图片上传到 IPFS 即公开，丢弃草稿也无法收回他人保存的副本。节点可能看到你的 IP 地址。',
      'IPFS에 올린 이미지는 초안을 버려도 공개됩니다. 피어는 내 IP 주소를 볼 수 있고 사본을 보관할 수 있습니다.'
    ],
    [reports]: [
      '遇到违规内容，点帖子上的 ••• 选择「本地举报」或「屏蔽用户」。举报只会在本机隐藏该帖，不会发给服务器。',
      '게시물의 ••• 에서 로컬 신고 또는 사용자 차단을 선택하세요. 신고하면 이 기기에서만 글이 숨겨지며 서버로 전송되지 않습니다.'
    ],
    'Read status stays on this device.': ['已读状态仅保存在本机', '읽음 상태는 이 기기에만 저장됩니다.'],
    'I understand': ['我已了解', '확인했습니다'],
    'Done': ['完成', '완료']
  });

  window.communityRules = function ({ el, button, dialog, t }) {
    let read = false, shown = false;
    try { read = localStorage.getItem(key) === 'read'; } catch (_) {}

    function show() {
      if (document.querySelector('#community-rules[open]')) return;
      const list = el('ol');
      for (const [label, text] of [
        ['Protect privacy', privacy], ['Respect each other', respect],
        ['Explore safely', safety], ['Give credit and context', sources]
      ]) list.append(el('li', '', el('h3', '', t(label)), el('p', '', t(text))));

      const content = el('div', 'rules-body',
        el('section', 'rules-intro', el('h3', '', t('No registration required')), el('p', '', t(identity))),
        list,
        el('section', 'rules-publish', el('h3', '', t('Before you publish')),
          el('p', '', t(chain)), el('p', '', t(media))),
        el('p', 'rules-report', t(reports)));
      content.tabIndex = 0;
      const action = button(t(read ? 'Done' : 'I understand'), () => {
        if (!read) {
          read = true;
          // If storage is unavailable, the next page load will offer the rules again.
          try { localStorage.setItem(key, 'read'); } catch (_) {}
        }
        panel.close();
      }, 'primary');
      action.id = read ? 'rules-done' : 'rules-ack';
      const title = t('Community rules');
      const panel = dialog(title, content,
        el('footer', 'row', el('small', '', t('Read status stays on this device.')), action));
      panel.id = 'community-rules';
      panel.setAttribute('aria-label', title);
      panel.querySelector('.dismiss').id = 'rules-close';
      shown = true;
    }

    function welcome() {
      if (!shown && !read) show();
    }

    return { show, welcome };
  };
})();
