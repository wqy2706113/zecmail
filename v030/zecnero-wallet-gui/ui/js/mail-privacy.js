/* Mail filtering and the independent HPKE inbox vault. All identity, storage,
 * filtering and cryptographic operations run in the native wallet. */
(function () {
  'use strict';
  const $ = id => document.getElementById(id);
  const {t, display, locale} = window.ZecI18n;
  const make = (tag, cls='', text='') => {
    const item = document.createElement(tag);
    if (cls) item.className = cls;
    item.textContent = text;
    return item;
  };
  const action = (label, cls, handler) => {
    const button = make('button', cls, t(label));
    button.type = 'button';
    button.addEventListener('click', handler);
    return button;
  };
  let current;
  let revision = 0;
  function erase() {
    const d = current;
    current = null;
    if (!d) return;
    for (const input of d.querySelectorAll('input,textarea')) input.value = '';
    d.close();
    d.remove();
  }
  const notice = $('mail-hpke-info');
  const strict = $('mail-require-hpke');
  let replying = null;
  function replyTo(mail) {
    replying = mail.verified && /^[a-f0-9]{64}$/.test(mail.fingerprint)
      ? {address:mail.reply_address, fingerprint:mail.fingerprint, hpke:mail.hpke === true} : null;
    if (mail.hpke && mail.verified) requireEncryption();
  }
  function replyFingerprint() {
    return replying && $('mail-to').value.trim().toLowerCase() === replying.address.toLowerCase()
      ? replying.fingerprint : null;
  }
  function requiresHPKE(body) {
    return strict?.checked === true || body.startsWith('ZATT1\n') ||
      (replying?.hpke === true && replyFingerprint() !== null);
  }
  $('mail-compose-close')?.addEventListener('click', () => { replying = null; });
  function requireEncryption() {
    if (!strict) return;
    $('mail-require-row').hidden = false;
    strict.checked = true;
    strict.dispatchEvent(new Event('input'));
  }
  function protection(hpke) {
    return hpke === true ? t('Orchard + HPKE · Signed') : t('Orchard · Signed · No HPKE');
  }
  let checked;
  function contactsChanged() {
    checked = null;
    changed();
  }
  function badges(hpke, mail, signature) {
    const badges = make('div','mp-badges');
    badges.append(make('span','',t('Orchard Protected')));
    if (hpke) badges.append(make('span','',t('HPKE Encrypted')));
    // A valid signature alone doesn't establish who owns the sender key.
    // Retain only independently checked contact bindings until wallet lock.
    if (mail && mail.verified === true) {
      if (!checked) checked = api('mail_contacts_get').then(rows => rows
        .filter(c => c.fingerprint_checked === true)
        .map(c => [c.public_key,c.fingerprint,c.address])).catch(() => []);
      const token = checked;
      const {public_key, fingerprint, reply_address} = mail;
      token.then(bindings => {
        if (token !== checked || !badges.isConnected) return;
        if (!bindings.some(([key,fp,address]) =>
          key === public_key && fp === fingerprint && address === reply_address)) return;
        badges.append(make('span','',t('Identity Verified')));
        signature.textContent = t('✓ Valid signature · Fingerprint verified');
        badges.title = t('Verification covers the signing key, not a real-world identity.');
      });
    }
    return badges;
  }
  async function status() {
    if (!notice) return;
    const stamp = ++revision;
    try {
      const info = await api('mail_hpke_status');
      if (stamp !== revision) return;
      const optIn = info.mainnet === true && info.enabled !== true;
      $('mail-require-row').hidden = !info.available && !strict.checked;
      notice.hidden = !info.available && !optIn;
      notice.textContent = optIn ? t('Mainnet HPKE · Review risks') :
        info.unlocked ? t('HPKE inbox unlocked · Manage')
        : info.exists ? t('Unlock HPKE inbox') : t('Set up HPKE mail');
      if (info.unlocked && info.failures > 0) {
        notice.textContent += ' · ' + t('Failed decryption or verification') + ' (' + info.failures + ')';
      }
    } catch (_) {
      if (stamp === revision) notice.hidden = true;
    }
  }
  function changed() {
    window.dispatchEvent(new Event('zecmail-mail-privacy-changed'));
  }
  function open(tab, sender) {
    if (window.zecmailSending) return;
    erase();
    const dialog = make('dialog','mp-settings');
    current = dialog;
    dialog.setAttribute('aria-labelledby','mp-title');
    const heading = make('div','mp-line');
    const title = make('h2','',t('Mail privacy'));
    title.id = 'mp-title';
    const close = action('Close', 'mp-close', erase);
    heading.append(title,close);
    const tabs = make('div','mp-tabs');
    const stage = make('section','mp-stage');
    const feedback = make('p','mp-feedback');
    feedback.setAttribute('role','status');
    let seq = 0, busy = false;
    const update = () => {
      for (const control of dialog.querySelectorAll('input,button,textarea')) control.disabled = busy;
      const approve = dialog.querySelector('#mp-mainnet-enable');
      if (approve && !dialog.querySelector('#mp-mainnet-ack')?.checked) approve.disabled = true;
      dialog.setAttribute('aria-busy',String(busy));
    };
    const error = e => { feedback.textContent = display((e.message || String(e)).replace(/^Internal error: /i,'')); };
    async function run(fn) {
      if (busy || current !== dialog) return;
      busy = true;
      feedback.textContent = '';
      update();
      try { await fn(); } catch (e) { if (current === dialog) error(e); }
      finally { busy = false; update(); }
    }
    const input = (id, label, type='text') => {
      const node = make('input');
      node.type = type;
      node.id = id;
      node.autocomplete = 'off';
      node.spellcheck = false;
      const l = make('label','mp-label',t(label));
      l.htmlFor = id;
      stage.append(l,node);
      return node;
    };
    const check = (id,label) => {
      const box = make('input');
      box.id = id;
      box.type = 'checkbox';
      const l = make('label','mp-choice');
      l.append(box,document.createTextNode(t(label)));
      return [box,l];
    };
    function blocked(rows, selected) {
      stage.append(make('p','mp-muted',t('Hidden on this wallet only. Notes and rules are encrypted locally. No notification is sent.')));
      const target = input('mp-target','Identity fingerprint, public key or Orchard address');
      target.maxLength = 1024;
      if (selected) {
        target.value = selected.fingerprint;
        target.readOnly = true;
        stage.prepend(make('strong','mp-sender',selected.sender));
      }
      const note = input('mp-note','Private note · Optional');
      note.maxLength = 512;
      const submit = action(selected ? 'Block this sender' : 'Save block', 'mp-primary', () => run(async () => {
        if (!target.value.trim()) { feedback.textContent = t('Enter a fingerprint or address.'); return; }
        if (new TextEncoder().encode(note.value).length > 512) {
          feedback.textContent = t('Private notes can use up to 512 UTF-8 bytes.');
          return;
        }
        await api('mail_block',{target:target.value.trim(), note:note.value});
        changed();
        if (current !== dialog) return;
        if (selected) { erase(); return; }
        await show('blocked');
        feedback.textContent = t('Sender blocked on this wallet.');
      }));
      submit.id = 'mp-save';
      stage.append(submit);
      if (selected) return;
      stage.append(make('h3','',t('Blocked senders') + ' · ' + rows.length));
      if (!rows.length) return;
      stage.append(make('p','mp-muted',t('Sync before unblocking. If you leave recovery off, mail received during the block stays hidden through the last scanned block.')));
      rows.forEach((row,i) => {
        const card = make('article','mp-record');
        const code = make('code','',row.target);
        const since = make('time','',new Date(1000*row.blocked_at).toLocaleString(locale()));
        card.append(code,since);
        if (row.note) card.append(make('bdi','',row.note));
        const [restore,option] = check('mp-restore-'+i,'Restore mail received while blocked');
        const edit = action('Edit note','mp-edit',() => {
          target.value = row.target;
          note.value = row.note || '';
          note.focus();
        });
        const remove = action('Unblock','mp-unblock',() => run(async () => {
          await api('mail_unblock',{target:row.target,restore:restore.checked});
          changed();
          if (current === dialog) {
            await show('blocked');
            feedback.textContent = t('Sender unblocked.');
          }
        }));
        card.append(option,edit,remove);
        stage.append(card);
      });
    }

    function mainnetControls(enabled) {
      const box = make('section','mp-mainnet');
      box.append(make('strong','',t(enabled ? 'Mainnet HPKE · Enabled for this session' : 'Mainnet HPKE · Off by default')),
        make('p','',t('Experimental. Sending on Mainnet spends real ZMR. Encrypted records can remain on the chain permanently. Timing and size may identify activity.')),
        make('p','',t('HPKE does not provide forward secrecy. Anyone who obtains your mail key may read past mail. Back up the encrypted mail vault and its separate password. A seed phrase alone cannot recover it.')),
        make('p','',t('Confirm the full fingerprint separately. Both users need compatible software. Legacy Orchard mail remains readable. A verified HPKE contact cannot silently switch to legacy delivery.')));
      const toggle = async value => {
        await api('mail_hpke_mainnet',{enabled:value, acknowledged:value});
        window.dispatchEvent(new Event('zecmail-hpke-permission-changed'));
        changed();
        if (current === dialog) await show('hpke');
      };
      if (enabled) {
        const disable = action('Disable HPKE and lock inbox','',e => {
          if (e.isTrusted) return run(() => toggle(false));
        });
        disable.id = 'mp-mainnet-disable';
        box.append(disable);
      } else {
        const [ack,label] = check('mp-mainnet-ack','I understand these risks and want to enable HPKE until I disable it or lock this wallet.');
        const enable = action('Enable HPKE for this session','mp-primary',e => {
          if (e.isTrusted && ack.checked && !enable.disabled) return run(() => toggle(true));
        });
        enable.id = 'mp-mainnet-enable';
        enable.disabled = true;
        ack.addEventListener('change',() => { enable.disabled = busy || !ack.checked; });
        box.append(label, enable);
      }
      stage.append(box);
    }
    function hpke(info, card) {
      if (info.mainnet === true) {
        mainnetControls(info.enabled === true);
        if (info.enabled !== true) return;
      } else {
        stage.append(make('p','mp-muted',t('HPKE adds encryption for each message. This version does not provide forward secrecy.')));
      }
      if (!info.available) return;
      if (info.unlocked) {
        stage.append(make('strong','mp-sender',t('HPKE inbox unlocked')));
        stage.append(action('Lock HPKE inbox','mp-lock',() => run(async () => {
          await api('mail_hpke_lock');
          window.dispatchEvent(new Event('zecmail-hpke-permission-changed'));
          changed();
          if (current === dialog) await show('hpke');
        })));
      }
      if (card) {
        stage.append(make('p','mp-muted',t('Share this public card only with intended senders. Have them import it in Contacts and check your fingerprint independently.')));
        const area = make('textarea');
        area.id = 'mp-card';
        area.rows = 4;
        area.readOnly = true;
        area.setAttribute('aria-label',t('HPKE card'));
        area.value = JSON.stringify(card);
        stage.append(area,action('Copy HPKE card','mp-primary',async () => {
          try {
            await navigator.clipboard.writeText(area.value);
            feedback.textContent = t('Public card copied.');
          } catch (_) { area.select(); feedback.textContent = t('Copy the selected public card manually.'); }
        }));
        return;
      }
      stage.append(make('p','mp-muted',info.exists ?
        t('Enter your mail password to unlock your inbox or view your public card again.') :
        t('Create a mail identity first. Use a separate password of at least 16 characters and back up the encrypted vault. Your seed phrase cannot recover this key.')));
      const password = input('mp-password','Mail password','password');
      const repeat = info.exists ? null : input('mp-repeat','Repeat mail password','password');
      const submit = action(!info.exists ? 'Create HPKE vault' : info.unlocked ? 'Show HPKE card' : 'Unlock HPKE inbox','mp-primary',() => run(async () => {
        if (!password.value || (repeat && password.value !== repeat.value)) {
          feedback.textContent = t('Enter matching mail passwords.');
          return;
        }
        const result = api('mail_hpke_unlock',{password:password.value, create:!info.exists});
        password.value = '';
        if (repeat) repeat.value = '';
        const publicCard = await result;
        changed();
        if (current === dialog) await show('hpke',null,publicCard);
      }));
      submit.id = 'mp-hpke-submit';
      stage.append(submit);
    }

    async function show(which, selected, card) {
      const request = ++seq;
      for (const field of stage.querySelectorAll('input,textarea')) field.value = '';
      stage.replaceChildren();
      feedback.textContent = '';
      for (const button of tabs.children) button.setAttribute('aria-pressed',String(button.dataset.panel === which));
      try {
        if (which === 'blocked') {
          const rows = selected ? [] : await api('mail_blocklist');
          if (current === dialog && request === seq) blocked(rows,selected);
        } else {
          const info = await api('mail_hpke_status');
          if (current === dialog && request === seq) hpke(info,card);
        }
      } catch(e) { if (current === dialog && request === seq) error(e); }
    }
    for (const [name,label] of [['blocked','Blocked senders'],['hpke','HPKE']]) {
      const b = action(label,'',() => show(name));
      b.dataset.panel = name;
      tabs.append(b);
    }
    dialog.addEventListener('cancel', e => { e.preventDefault(); if (!busy) erase(); });
    dialog.append(heading,tabs,feedback,stage);
    document.body.append(dialog);
    dialog.showModal();
    show(tab,sender);
  }
  document.addEventListener('click',e => {
    if (e.target.closest('#mail-privacy-open')) open('blocked');
    if (e.target.closest('#mail-hpke-info')) open('hpke');
  });
  function clear() {
    revision++;
    replying = null;
    checked = null;
    erase();
    if (notice) notice.hidden = true;
  }
  window.addEventListener('pagehide',clear);
  window.addEventListener('zecmail-session-unavailable',clear);
  window.addEventListener('zecmail-language-change',erase);
  window.MailPrivacy = Object.freeze({block:mail => open('blocked',mail), badges, contactsChanged, replyTo, replyFingerprint, requiresHPKE, requireEncryption, status, protection});
})();

