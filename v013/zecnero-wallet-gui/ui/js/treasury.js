/* Mainnet treasury. Secrets and native preview handles live only in this
 * dialog and are removed on reset, session change, page hide or close. */
(function () {
  'use strict';
  const tr = (en,zh,ko) => ({'zh-CN':zh,ko}[document.documentElement.lang] || en);
  const title = () => tr('2-of-3 treasury','三取二金库','2/3 금고');
  const address = value => typeof value === 'string' && /^nu1[a-z0-9]{24,500}$/.test(value);
  const transaction = value => typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);
  const backup = value => typeof value === 'string' && value.length <= 8192 &&
    /^ZMT1-MAINNET-(?:[0-9a-f]{2}){157,}$/.test(value);
  const password = value => value.length <= 256 && Array.from(value.trim()).length >= 16 &&
    new TextEncoder().encode(value).length <= 256;
  const amount = zats => (BigInt(zats)/100000000n).toString() + '.' +
    (BigInt(zats)%100000000n).toString().padStart(8,'0') + ' ZMR';
  function el(tag,cls,...children) {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    n.append(...children);
    return n;
  }
  const stack = (...kids) => el('div','zt-stack',...kids);
  const note = text => el('p','zt-note',text);
  const warning = text => el('p','zt-warning',text);
  const item = (key,value) => el('div','zt-item',el('span','zt-label',key),el('bdi','zt-value',String(value)));
  const label = (text,input) => el('label','zt-field',text,input);
  function control(key,type='text') {
    const input = el(type === 'textarea' ? 'textarea' : 'input','zt-'+key);
    if (type !== 'textarea') input.type=type;
    input.autocomplete='off';
    input.autocapitalize='off';
    input.spellcheck=false;
    input.setAttribute('autocorrect','off');
    input.dir='ltr';
    return input;
  }
  function check(text,key) {
    const box = control(key,'checkbox');
    return {box,label:el('label','zt-check',box,text)};
  }
  let current;
  function close() { current?.dispose(); }
  function open(network, ipc) {
    if (current || network !== 'mainnet') return;
    const dlg = el('dialog','community-modal zt-modal');
    const info = el('p','zt-info');
    info.setAttribute('role','alert');
    const panel = stack();
    const risk = tr(
      'Experimental Mainnet treasury. Two of three encrypted shares and their passwords can spend real ZMR. Both signatures are produced on this device. One compromised device can expose both shares. No independent audit. Use only amounts you can afford to lose.',
      '主网实验金库。任意两份加密备份和对应密码可动用真实 ZMR。两份签名都在同一台设备生成，设备失陷可能同时暴露两份授权。尚未独立审计，请仅使用可承受损失的金额。',
      '메인넷 실험용 금고입니다. 세 암호화 백업 중 두 개와 해당 암호로 실제 ZMR을 쓸 수 있습니다. 한 기기에서 두 서명을 생성하므로 기기가 침해되면 두 권한이 함께 노출될 수 있습니다. 독립 감사를 받지 않았습니다. 잃어도 감당할 수 있는 금액만 사용하세요.');
    const confirmRisk = () => check(tr('I understand the Mainnet and single-device risks.',
      '我了解主网资金和同机授权风险。','메인넷 자금과 단일 기기 사용 위험을 이해했습니다.'),'ack');
    const shareName = i => tr('Encrypted backup ','加密备份 ','암호화 백업 ') + (i+1);
    const passName = i => tr('Password ','密码 ','암호 ') + (i+1);
    const fromLabel = tr('Treasury address','金库地址','금고 주소');
    const toLabel = tr('Destination · Orchard-only nu1','收款地址 · 仅含 Orchard 的 nu1 地址','수신 주소 · Orchard 전용 nu1');
    const txLabel = tr('Deposit transaction ID','入账交易 ID','입금 거래 ID');
    const heightLabel = tr('Deposit block height','入账区块高度','입금 블록 높이');
    const createLabel = tr('Create treasury','创建金库','금고 만들기');
    const restoreLabel = tr('Verify and recover address','验证并恢复地址','주소 검증 및 복구');
    const reviewLabel = tr('Review withdrawal','预览提款','출금 검토');
    const failed = tr('Could not verify. Check the shares, passwords and network. No automatic retry.',
      '验证失败。请检查备份、密码和网络。不会自动重试。','검증할 수 없습니다. 백업, 암호와 네트워크를 확인하세요. 자동으로 재시도하지 않습니다.');
    const uncertain = tr('Broadcast status unknown. Check the chain before any retry.',
      '广播状态未确认。再次操作前请先核对链上记录。','전송 상태가 불확실합니다. 재시도 전에 체인 기록을 확인하세요.');
    const stale = tr('The review expired or the chain changed. Sync and review again.',
      '预览已过期或链上状态已变化。请同步后重新预览。','검토 기한이 지났거나 체인이 변경되었습니다. 동기화 후 다시 검토하세요.');
    const confirmations = tr('The incoming note needs at least 21 confirmations.',
      '入账票据至少需要 21 次确认。','입금 노트에 최소 21회 확인이 필요합니다.');
    const depositRules = () => warning(tr(
      'Before depositing, send only one positive output to this treasury per transaction. Each deposit must be at least 0.00010054 ZMR. This version cannot combine small notes or withdraw multiple treasury outputs from one transaction.',
      '入金前请注意，每笔交易只能向本座金库支付一笔正额收款，金额至少为 0.00010054 ZMR。此版本无法合并小额票据，也无法提取同一交易中付给金库的多笔收款。',
      '입금 전 확인하세요. 거래 한 건당 이 금고에 0.00010054 ZMR 이상의 양수 출력 하나만 보내세요. 이 버전은 소액 노트를 합치거나 한 거래에서 같은 금고로 보낸 여러 출력을 인출할 수 없습니다.'));
    const historyCaution = () => warning(tr(
      'Deposit history includes spent notes. A local broadcast authorization may have been rejected or have unknown status. Check the withdrawal transaction on chain before retrying. Records on another device may be missing.',
      '入账历史包含已花费的票据。本机已授权广播的交易可能被拒绝或状态不明。再次提款前请先核对链上的提款交易。其他设备的记录可能未显示。',
      '입금 내역에는 이미 사용한 노트도 포함됩니다. 이 기기에서 전송을 승인해도 거부되었거나 상태가 불확실할 수 있습니다. 재시도 전에 체인에서 출금 거래를 확인하세요. 다른 기기 기록은 없을 수 있습니다.'));
    let busy=false, signing=false, done=false, volatileShares=null, pending, timer, state=0;
    const live = () => !done && dlg.open && current?.dispose === dispose;
    const native = action => ipc('treasury',{action});
    const cancel = () => { pending=null; return native({kind:'cancel'}).catch(()=>{}); };
    function scrub() {
      clearTimeout(timer);
      for (const n of dlg.querySelectorAll('input,textarea')) {
        if (n.type==='checkbox') n.checked=false;
        else n.value='';
      }
      if (volatileShares) volatileShares.fill('');
      volatileShares=null;
      pending=null;
      discard.hidden=true;
      panel.replaceChildren();
      info.textContent='';
    }
    function dispose() {
      if (done) return;
      done=true;
      ++state;
      scrub();
      if (dlg.open) dlg.close();
      dlg.remove();
      current=null;
      void cancel();
    }
    function warn(text) {
      info.textContent=text;
      info.scrollIntoView({block:'nearest'});
    }
    function action(text,cls,run) {
      const b=el('button',cls,text);
      b.type='button';
      b.addEventListener('click',async event=>{
        if (!event.isTrusted || !live() || !b.isConnected || busy || b.disabled) return;
        const version=state;
        const controls=Array.from(dlg.querySelectorAll('input,textarea,button')).filter(n=>!n.disabled && n!==exit);
        busy=true;
        info.textContent='';
        dlg.setAttribute('aria-busy','true');
        for (const n of controls) n.disabled=true;
        try { await run(); }
        catch (error) {
          if (!live() || version!==state) return;
          const message=error?.message || String(error);
          if (/21 confirmations/.test(message)) warn(confirmations);
          else if (/tip changed|review expired/.test(message)) warn(stale);
          else if (/No unique spendable/.test(message)) warn(tr(
            'No single spendable deposit found. Check the ID, height and whether the note was already spent.',
            '找不到唯一可支出的入账票据。请检查交易 ID、区块高度和该票据是否已经花费。',
            '사용 가능한 단일 입금 노트를 찾지 못했습니다. 거래 ID, 블록 높이와 사용 여부를 확인하세요.'));
          else if (/required treasury history/.test(message)) warn(tr(
            'The wallet node could not read all required blocks. Check synchronization and history access.',
            '钱包节点未能读取所需的历史区块。请检查节点同步和历史数据可用性。',
            '지갑 노드가 필요한 블록을 읽지 못했습니다. 동기화와 기록 접근 권한을 확인하세요.'));
          else warn(failed);
        }
        finally {
          busy=false;
          dlg.removeAttribute('aria-busy');
          for (const n of controls) if (n.isConnected) n.disabled=false;
        }
      });
      return b;
    }
    function approved(button,...checks) {
      const update = () => { button.disabled = !checks.every(c=>c.box.checked); };
      for (const c of checks) c.box.addEventListener('change',update);
      update();
      return button;
    }
    function show(...children) {
      scrub();
      panel.append(...children);
      dlg.scrollTop=0;
    }
    const back = () => action(tr('Clear and return','清空并返回','지우고 돌아가기'),'zt-back',async()=>{
      scrub(); await cancel(); if(live()) menu();
    });
    function menu() {
      show(warning(tr(
        'Creating or restoring another treasury here cannot change the official address that receives mainnet pin service fees.',
        '在这里创建或恢复其他金库，不会更改官方的主网置顶服务费收款地址。',
        '여기서 다른 금고를 만들거나 복구해도 메인넷 고정 서비스 요금을 받는 공식 금고 주소는 변경되지 않습니다.')),
        depositRules(),note(tr('Keep each backup and its password separate. Verify the address with two backups before depositing. Save the transaction ID and block height for each deposit.',
        '分别保管三份备份和各自密码。入金前先用两份备份核对金库地址。每笔入金请保存交易 ID 和区块高度。',
        '각 백업과 암호를 분리해 보관하세요. 입금 전 백업 두 개로 주소를 확인하세요. 입금마다 거래 ID와 블록 높이를 기록하세요.')),
        action(createLabel,'primary zt-create',create),
        action(restoreLabel,'zt-restore',()=>recover(false)),
        action(reviewLabel,'zt-review',()=>recover(true)));
    }
    function create() {
      const ack = confirmRisk();
      const pairs = [0,1,2].map(i=>{
        const first=control('pass','password'), second=control('confirm','password');
        first.autocomplete=second.autocomplete='new-password';
        return {first,second,row:el('div','zt-pair',label(passName(i),first),
          label(tr('Confirm password ','确认密码 ','암호 확인 ')+(i+1),second))};
      });
      const make = action(createLabel,'primary zt-make',async()=>{
        if (!ack.box.checked) return;
        const passwords=pairs.map(pair=>pair.first.value);
        if (new Set(passwords.map(v=>v.trim())).size!==3 || !passwords.every(password) ||
            !pairs.every((pair,i)=>pair.second.value===passwords[i])) {
          return warn(tr('Use three distinct passwords, 16 characters or more and at most 256 UTF-8 bytes each. Repeat each exactly.',
            '请使用三个不同的密码，每个至少 16 个字符，最多 256 UTF-8 字节，并分别重复输入确认。',
            '서로 다른 암호 세 개를 각각 16자 이상, UTF-8 기준 256바이트 이하로 입력하고 정확히 확인하세요.'));
        }
        for (const pair of pairs) pair.first.value=pair.second.value='';
        let r;
        try { r=await native({kind:'create',passwords,approved:true}); }
        finally { passwords.fill(''); }
        if (!live()) return;
        if (!Array.isArray(r?.shares) || r.shares.length!==3 || !r.shares.every(backup) || new Set(r.shares).size!==3) return warn(failed);
        exportShares(r.shares);
      });
      show(el('h3','',createLabel),note(tr(
        'Use three different passwords. Each needs at least 16 characters and at most 256 UTF-8 bytes. This vault has separate backups. Your wallet recovery phrase cannot recover it.',
        '请为三份备份分别设置不同密码，每个至少 16 个字符，最多 256 UTF-8 字节。金库独立备份，钱包助记词无法恢复。',
        '암호 세 개를 각각 다르게 설정하세요. 16자 이상, UTF-8 기준 256바이트 이하입니다. 금고는 별도 백업이 필요하며 지갑 복구 문구로 복원할 수 없습니다.')),
        ...pairs.map(p=>p.row),ack.label,approved(make,ack),back());
    }
    function exportShares(shares) {
      const body=stack();
      const saved=[false,false,false];
      const doneBtn = action(tr('Finish and clear','完成并清空','완료 후 지우기'),'primary zt-finish',async()=>{
        if (!saved.every(Boolean)) return;
        scrub(); await cancel(); if (live()) menu();
      });
      doneBtn.disabled=true;
      function display(i) {
        for (const input of body.querySelectorAll('textarea')) input.value='';
        const value=control('export','textarea');
        value.readOnly=true;
        value.value=shares[i];
        const ack=check(tr('I saved this encrypted backup separately.','我已单独保存本份加密备份。','이 암호화 백업을 따로 저장했습니다.'),'saved');
        ack.box.checked=saved[i];
        ack.box.addEventListener('change',()=>{
          saved[i]=ack.box.checked;
          doneBtn.disabled=!saved.every(Boolean);
        });
        const tabs=[0,1,2].map(j=>{
          const b=action((saved[j]?'✓ ':'')+String(j+1),'zt-slot',()=>display(j));
          b.setAttribute('aria-pressed',String(i===j));
          b.setAttribute('aria-label',shareName(j));
          return b;
        });
        const copy=action(tr('Copy encrypted backup','复制本份加密备份','암호화 백업 복사'),'zt-copy',async()=>{
          try {
            await navigator.clipboard.writeText(shares[i]);
            if(live()) warn(tr('Copied. Save it securely, then clear clipboard history.','已复制。请安全保存并清理剪贴板历史。','복사했습니다. 안전하게 저장하고 클립보드 기록을 지우세요.'));
          } catch (_) {
            if (live()) {
              value.disabled=false;
              value.focus();
              value.select();
              warn(tr('Copy the selected encrypted text manually.','请手动复制选中的加密文本。','선택된 암호문을 직접 복사하세요.'));
            }
          }
        });
        body.replaceChildren(el('div','zt-tabs',...tabs),label(shareName(i),value),copy,ack.label);
      }
      show(el('h3','',tr('Save all three encrypted backups','请保存三份加密备份','암호화 백업 세 개를 모두 저장하세요')),
        warning(tr('Only shown now. Copy each backup to its own secure location. Clipboard tools can retain copies. Never send a password with its backup.',
          '仅此一次展示。逐份复制并分开安全保存。剪贴板工具可能保留副本。切勿将密码与备份一起发送。',
          '지금만 표시됩니다. 각 백업을 별도의 안전한 장소에 복사하세요. 클립보드 도구에 사본이 남을 수 있습니다. 암호와 백업을 같이 보내지 마세요.')),
        body,doneBtn);
      volatileShares=shares;
      display(0);
    }
    async function recovered(address, details) {
      const history=stack();
      history.classList.add('zt-receipts');
      const refresh=action(tr('Refresh history','刷新记录','기록 새로 고침'),'zt-refresh',load);
      show(el('h3','',tr('Address verified','金库地址验证通过','금고 주소 검증 완료')),...details,
        note(tr('Check every character against your saved address. No transfer has been made.',
          '请逐字核对已保存的地址。本次仅验证，没有转账。','저장된 주소와 모든 문자를 대조하세요. 이체가 이루어지지 않았습니다.')),
        depositRules(),historyCaution(),refresh,history,back());
      const block = h => Number.isSafeInteger(h) && h>0 && h<=4294967295;
      function section(title, rows, render) {
        const list=stack(el('h4','',title+' ('+rows.length+')'));
        let count=0;
        const more=action(tr('Show more','显示更多','더 보기'),'zt-more',append);
        function append() {
          const end=Math.min(count+10,rows.length);
          while(count<end) list.append(render(rows[count++]));
          if(count<rows.length) list.append(more);
          else more.remove();
        }
        append();
        return list;
      }
      async function load() {
        history.replaceChildren(note(tr('Reading records…','正在读取记录…','기록 읽는 중…')));
        let data;
        try { data=await native({kind:'receipts',address}); } catch (_) {}
        if(!live() || !history.isConnected) return;
        const valid=data && typeof data.ready==='boolean' &&
          Array.isArray(data.deposits) && data.deposits.every(d=>transaction(d?.txid) && block(d.height) &&
            Number.isSafeInteger(d.amount) && d.amount>0) &&
          Array.isArray(data.withdrawals) && data.withdrawals.every(w=>transaction(w?.source) &&
            transaction(w.txid) && block(w.expiry));
        if(!valid) {
          history.replaceChildren(warning(tr('History unavailable. Verify past withdrawals before trying again.',
            '历史暂时不可用。再次操作前请核对以往提款。','기록을 불러올 수 없습니다. 재시도 전 이전 출금을 확인하세요.')));
          return;
        }
        const {ready,deposits,withdrawals}=data;
        const attempted=new Set(withdrawals.map(w=>w.source));
        history.replaceChildren(
          ...(ready ? [] : [warning(tr('Community history is incomplete. Sync and refresh.',
            '社区历史尚未同步完成，请同步后刷新。','커뮤니티 기록 동기화 후 새로 고침하세요.'))]),
          section(tr('Local broadcast authorizations','本机已授权广播记录','이 기기의 전송 승인 기록'),withdrawals,w=>{
            const row=stack(item(txLabel,w.source),
              item(tr('Withdrawal transaction ID','提款交易 ID','출금 거래 ID'),w.txid),
              item(tr('Expiry height','到期区块高度','만료 블록 높이'),w.expiry));
            row.classList.add('zt-withdrawal');
            return row;
          }),
          section(tr('Indexed pin fee deposits','已索引的置顶费入账','색인된 고정 수수료 입금'),deposits,d=>{
            const row=stack(item(txLabel,d.txid),item(heightLabel,d.height),
              item(tr('Deposit total','票据总额','입금 총액'),amount(d.amount)));
            row.classList.add('zt-deposit');
            if(attempted.has(d.txid)) row.append(warning(tr(
              'A local withdrawal attempt exists. Check its status first.',
              '本机已发起过提款，请先核对交易状态。','이 기기에서 출금을 시도했습니다. 먼저 상태를 확인하세요.')));
            else if(ready && d.amount>=10054) row.append(action(
              tr('Fill in deposit ID and height','填入本笔交易 ID 和区块高度','입금 ID 및 블록 높이 입력'),
              'zt-fill',()=>recover(true,{...d,address})));
            return row;
          }));
      }
      await load();
    }
    function recover(spend, selected) {
      const pairs=[0,1].map(i=>{
        const share=control('share','textarea'), pass=control('pass','password');
        return {share,pass,row:stack(label(shareName(i),share),label(passName(i),pass))};
      });
      const tx=control('txid'), height=control('height'), to=control('to');
      height.inputMode='numeric';
      if(selected) {
        tx.value=selected.txid;
        height.value=String(selected.height);
        tx.readOnly=height.readOnly=true;
      }
      const ack=confirmRisk();
      const go=action(spend?reviewLabel:restoreLabel,'primary zt-submit',async()=>{
        if (!ack.box.checked) return;
        const shares=pairs.map(p=>p.share.value.trim()), passwords=pairs.map(p=>p.pass.value);
        const txid=tx.value.trim().toLowerCase(), block=Number(height.value), destination=to.value.trim();
        if (!shares.every(backup) || new Set(shares).size!==2 ||
            !passwords.every(password) || passwords[0].trim()===passwords[1].trim()) return warn(tr(
          'Enter two different encrypted backups and their matching passwords.',
          '请填写两份不同的加密备份和各自对应的密码。',
          '서로 다른 암호화 백업 두 개와 해당 암호를 입력하세요.'));
        if (spend && (!transaction(txid) || !/^[1-9]\d{0,9}$/.test(height.value) || block>4294967295 ||
            !address(destination))) return warn(tr(
          'Check the 64-digit transaction ID, block height and Orchard-only nu1 address.',
          '请核对 64 位十六进制交易 ID、区块高度和仅含 Orchard 的 nu1 地址。',
          '64자리 16진수 거래 ID, 블록 높이 및 Orchard 전용 nu1 주소를 확인하세요.'));
        for(const pair of pairs) pair.pass.value=pair.share.value='';
        let r;
        try {
          r=await native(spend ? {kind:'review',shares,passwords,txid,height:block,to:destination} :
            {kind:'restore',shares,passwords});
        } finally {
          shares.fill(''); passwords.fill('');
        }
        if (!live()) return;
        const valid=address(r?.address) && Array.isArray(r.participants) && r.participants.length===2 &&
          new Set(r.participants).size===2 && r.participants.every(n=>[1,2,3].includes(n));
        if (!valid || (spend && !validReview(r,txid,block,destination)) ||
            (selected && (r.address!==selected.address || r.total!==selected.amount ||
              r.height!==selected.height || r.txid!==selected.txid))) {
          if (spend) await cancel();
          return warn(failed);
        }
        const details=[item(fromLabel,r.address),item(tr('Shares used','使用的份额','사용한 지분'),r.participants.join(' + '))];
        if (spend) review(r,details);
        else await recovered(r.address, details);
      });
      show(el('h3','',spend?reviewLabel:restoreLabel),note(tr(
        'Enter any two encrypted backups from the same treasury, each with its own password.',
        '输入同一金库的任意两份加密备份和各自密码。',
        '같은 금고의 암호화 백업 두 개와 해당 암호를 입력하세요.')),
        ...pairs.map(p=>p.row),...(spend ? [
          historyCaution(),warning(confirmations+' '+tr('Review queries block history and does not broadcast. One incoming note will be spent in full, less a 0.00010000 ZMR fee.',
            '预览会查询历史区块，不会广播。该笔收款票据扣除 0.00010000 ZMR 手续费后将全额转出。',
            '검토는 블록 기록을 조회하며 전송하지 않습니다. 수신 노트 한 건에서 수수료 0.00010000 ZMR을 제외한 전액을 보냅니다.')),
          label(txLabel,tx),label(heightLabel,height),label(toLabel,to)] : []),
        ack.label,approved(go,ack),back());
    }
    function validReview(r,txid,block,destination) {
      return transaction(r.id) && r.txid===txid && r.height===block &&
        r.to===destination && r.to!==r.address && Number.isSafeInteger(r.amount) && r.amount>0 &&
        r.fee===10000 && Number.isSafeInteger(r.total) && r.total===r.amount+r.fee &&
        Number.isSafeInteger(r.expiry) && r.expiry>block;
    }
    function review(r,details) {
      const ack=check(tr('I verified the full destination and net amount. Authorize both signatures on this device and broadcast this real Mainnet payment.',
        '我已核对完整地址与到账金额，授权在本机生成两份签名并广播这笔真实主网交易。',
        '전체 수신 주소와 실수령액을 확인했습니다. 이 기기에서 두 서명을 생성하고 실제 메인넷 거래를 전송하도록 승인합니다.'),'send-ack');
      const submit=action(tr('Sign twice and broadcast','生成两份签名并广播','두 서명 생성 및 전송'),'primary zt-send',async()=>{
        if (!ack.box.checked || pending!==r || !live()) return;
        pending=null;
        const fields={kind:'send',id:r.id,approved:true,total:r.total,to:r.to};
        show(warning(tr('Signing and broadcasting. Keep this window open.',
          '正在签名并广播，请保持窗口开启。','서명 및 전송 중입니다. 창을 열어 두세요.')));
        let txid, reason;
        signing=true;
        exit.disabled=true;
        try { txid=(await native(fields))?.txid; }
        catch (error) { reason=error?.message || String(error); }
        finally { signing=false; exit.disabled=false; }
        if (!live()) return;
        if (!transaction(txid)) {
          await cancel();
          const id = /^Broadcast unconfirmed\. Check transaction ([0-9a-f]{64}) before retrying$/.exec(reason || '')?.[1];
          if (live()) show(warning(reason?.includes('Treasury review expired') ? stale : uncertain),
            ...(id ? [item(tr('Check transaction ID','待核实交易 ID','확인할 거래 ID'),id)] : []),back());
          return;
        }
        show(el('h3','',tr('Broadcast submitted','交易已提交广播','거래 전송 제출됨')),
          item(tr('Withdrawal transaction ID','提款交易 ID','출금 거래 ID'),txid),
          note(tr('Keep this ID and wait for confirmation on chain.',
            '请保存交易 ID，等待链上确认。','거래 ID를 보관하고 체인 확인을 기다리세요.')),back());
      });
      show(el('h3','',tr('Confirm full withdrawal','确认全额提款','전액 출금 확인')),
        ...details,item(txLabel,r.txid),item(heightLabel,r.height),item(toLabel,r.to),
        item(tr('Deposit total','票据总额','입금 총액'),amount(r.total)),
        item(tr('Network fee','网络手续费','네트워크 수수료'),amount(r.fee)),
        item(tr('Recipient receives','收款方到账','실수령액'),amount(r.amount)),
        item(tr('Expiry height','到期区块高度','만료 블록 높이'),r.expiry),
        warning(tr('Review expires in 3 minutes or when the chain tip changes. Only your final confirmation creates both signatures on this device and broadcasts the transaction. A confirmed transfer cannot be reversed.',
          '预览在 3 分钟后或最新区块变化时失效。只有最终确认后，才会在本机一次性生成两份签名并广播。链上确认后无法撤回。',
          '검토는 3분 후 또는 마지막 블록이 바뀌면 만료됩니다. 최종 확인 후 이 기기에서 두 서명을 함께 생성하여 거래를 전송합니다. 체인 확인 후 취소할 수 없습니다.')),
        ack.label,approved(submit,ack),back());
      pending=r;
      timer=setTimeout(()=>{
        if (live() && pending===r) {
          void cancel();
          show(warning(stale),back());
        }
      },180000);
    }
    const discard=action(tr('Discard unsaved backups and close','丢弃未保存的备份并关闭','미저장 백업을 버리고 닫기'),'zt-discard',dispose);
    discard.hidden=true;
    function dismiss() {
      if (volatileShares) {
        warn(tr('Your encrypted backups will no longer be shown. Save them before closing.',
          '关闭后无法再次查看这些加密备份。请先保存。','닫으면 암호화 백업이 더 이상 표시되지 않습니다. 먼저 저장하세요.'));
        discard.hidden=false;
      } else dispose();
    }
    const exit=el('button','dismiss','×');
    exit.type='button';
    exit.addEventListener('click',event=>{ if(event.isTrusted && live() && !signing) dismiss(); });
    exit.setAttribute('aria-label',tr('Close','关闭','닫기'));
    const heading = el('h2','',title());
    heading.id='zt-title';
    dlg.setAttribute('aria-labelledby',heading.id);
    dlg.append(el('header','row',heading,exit),el('div','zt-warning',
      el('strong','',tr('MAINNET · EXPERIMENTAL','主网 · 实验版','메인넷 · 실험용')),el('p','',risk)),info,discard,panel);
    dlg.addEventListener('cancel',event=>{ event.preventDefault(); if (!signing) dismiss(); });
    dlg.addEventListener('close',dispose,{once:true});
    current={dispose};
    menu();
    document.body.append(dlg);
    dlg.showModal();
  }
  for (const name of ['zecmail-session-unavailable','pagehide','zecmail-language-change']) {
    window.addEventListener(name,close);
  }
  window.ZTreasury=Object.freeze({title,open,close});
})();
