(function () {
  'use strict';
  const $ = id => document.getElementById(id);
  const {t, display} = ZecI18n;
  const restoring = new URLSearchParams(location.search).has('restore');
  const hints = {
    backup: ['Encrypted backup', 'Wallet and local mail only. Select Complete backup to include Community and read-only group history.'],
    complete: ['Complete backup', 'Save a v2 .zmb with this wallet, imported keys, local mail, independent HPKE vault if present, Community identity and read-only group history. Requires an existing Community identity.'],
    migrate: ['Restore complete backup', 'Use a v2 .zmb on a fresh profile with the same network. Existing wallet, mail and Community files will not be overwritten. Sync before spending.'],
    history: ['Read-only group history', 'Unlock group transcripts restored from a complete backup. Messages here cannot be sent or edited.'],
    seed: ['Recovery phrase', 'The phrase controls this wallet. It does not recover imported keys or the separate mail vault.'],
    wif: ['Transparent private key (WIF)', 'This compressed WIF spends funds at one transparent address. It does not recover Orchard funds.'],
    ufvk: ['Full viewing key', 'Reveals shielded deposits, spending and change for the included pools. Cannot spend.'],
    uivk: ['Incoming viewing key', 'Reveals shielded deposits to external addresses. Cannot see spending, change or the true balance.'],
    restore: ['Restore encrypted backup', 'Use a ZecMail .zmb file or a native .wallet backup. The original password stays in use. A .wallet file alone has no mail sidecars. Sync before spending.'],
    watch: ['Import viewing key', 'Accepts unified full or incoming viewing keys and supported Sapling extended full viewing keys. Use a new passphrase of at least 10 characters.']
  };
  const select = $('kind');
  let busy = false, timer, generation = 0, android = false;
  let network = '', rooms = [], offset = 0;
  const transfer = kind => ['complete','migrate','history'].includes(kind);
  const exporting = kind => ['backup','complete'].includes(kind);
  function option(node, value, label) { node.add(new Option(label, value)); }
  function hide() {
    clearTimeout(timer);
    generation++;
    $('disclosure').textContent = '';
    $('reveal').hidden = true;
    $('saved').hidden = true;
    $('path').textContent = '';
    rooms = [];
    $('archive-room').replaceChildren();
    $('archive-messages').replaceChildren();
    $('archive-owner').textContent = '';
    $('archive-view').hidden = true;
    $('confirm-action').checked = false;
    $('perform').disabled = true;
  }
  function status(text) {
    $('status').textContent = text;
    $('status').hidden = !text;
  }
  function clear() {
    hide();
    wipeFields();
    $('archive').value = '';
    $('birthday').value = '';
    status('');
  }
  function refresh() {
    clear();
    const key = select.value;
    for (const name of ['restore','watch','wif']) $(name).hidden = name !== key;
    if (key === 'migrate') $('restore').hidden = false;
    $('migration').hidden = !transfer(key);
    $('migration-mail').hidden = key === 'history';
    $('migration-note').textContent = t(key === 'history'
      ? 'Text only. Attachments are not fetched. Hides after 60 seconds of inactivity.'
      : 'After migration, stop using the old device. Its keys remain valid. Old group history is read-only. Node and relay settings reset. IPFS files are not copied.');
    $('confirm-section').hidden = key !== 'watch';
    $('pass-label').textContent = t(key === 'watch' ? 'New wallet passphrase' : restoring ? 'Backup passphrase' : 'Re-enter wallet passphrase');
    $('hint').textContent = t(hints[key][1]);
    if(['complete','migrate','seed'].includes(key)) {
      $('hint').textContent += ' ' + t('Only a complete backup includes your community key and local Z Identity progress.');
    }
    $('warning').textContent = t(key === 'history' ? 'My screen is private. Show the restored group history.'
      : key === 'migrate' ? 'I trust this backup, checked the network and understand that this does not disable the old device.'
      : restoring ? 'I trust this file or viewing key and have checked the network.'
      : exporting(key) && android ? 'Choose a trusted folder for this encrypted backup. A cloud folder may sync it to other devices.'
      : exporting(key) ? 'Save an encrypted file in my private wallet directory.'
      : 'My screen is private. I understand the disclosure risk.');
    $('perform').textContent = t(key === 'complete' ? 'Save complete backup' : key === 'backup' ? 'Save encrypted backup' : restoring || key === 'history' ? hints[key][0] : 'Verify and reveal');
  }
  async function init() {
    const state = await api('app_state');
    android = state.android === true;
    if (android) {
      // Android document providers often have no MIME mapping for .zmb or .wallet.
      // The native restore command authenticates the file and checks the network.
      $('archive').removeAttribute('accept');
      $('copy-path').hidden = true;
    }
    if (restoring ? state.hasWallet || state.unlocked : !state.unlocked || state.needsBackup) {
      go('index.html');
      return;
    }
    network = String(state.network).toLowerCase();
    $('network').textContent = network.toUpperCase();
    if (restoring) {
      $('heading').textContent = t('Restore or watch');
      $('scope').textContent = t('One wallet per network. A receiving address gives no access to funds. Viewing keys never grant spending rights.');
      for (const item of ['restore','migrate','watch']) option(select, item, t(hints[item][0]));
    } else {
      const cap = await api('wallet_capabilities');
      $('scope').textContent = t(cap.watchOnly ? 'Watch only · This wallet can view shielded activity but cannot spend.'
        : 'Enter your passphrase again for each action. Use Receive to copy an address or show its QR code.');
      for (const addr of cap.transparent) option($('address'), addr, addr);
      for (const item of ['backup','complete','history','seed','wif','ufvk','uivk']) {
        if (cap.watchOnly && ['complete','history','seed','wif'].includes(item)) continue;
        if (item === 'ufvk' && cap.incomingOnly) continue;
        if (item === 'wif' && !cap.transparent.length) continue;
        option(select, item, t(hints[item][0]));
      }
    }
    // A shortcut may preselect a backup mode, never supply passwords or consent.
    if(new URLSearchParams(location.search).get('kind')==='complete'){
      const action=restoring?'migrate':'complete';
      if([...select.options].some(o=>o.value===action)) select.value=action;
    }
    select.disabled = false;
    refresh();
  }
  function ready() {
    $('perform').disabled = busy || select.disabled || !$('confirm-action').checked || !$('password').value ||
      (transfer(select.value) && !$('community-password').value);
  }
  function disable(on) {
    busy = on;
    for (const item of document.querySelectorAll('select,input,#back')) item.disabled = on;
    ready();
  }
  function idle() {
    clearTimeout(timer);
    timer = setTimeout(hide,60000);
  }
  function draw() {
    const room = rooms[$('archive-room').selectedIndex];
    if (!room) return;
    const end = room.messages.length - offset;
    const target = $('archive-messages');
    target.replaceChildren();
    $('archive-owner').textContent = room.id + ' · ' + room.device.slice(0,12);
    for (const m of room.messages.slice(Math.max(0,end-40),end)) {
      const row = document.createElement('article'), tag = document.createElement('small'), body = document.createElement('p');
      tag.textContent = m.author.slice(0,12) + ' · #' + m.epoch;
      tag.title = m.author;
      body.textContent = m.body || t('Attachment hidden');
      body.dir = 'auto';
      row.append(tag,body);
      target.append(row);
    }
    $('earlier').disabled = end <= 40;
    $('later').disabled = offset === 0;
    target.scrollTop = target.scrollHeight;
    idle();
  }
  function showHistory(result) {
    if (!result.length) { status(t('No restored group history.')); return; }
    rooms = result;
    offset = 0;
    rooms.forEach((r,i) => option($('archive-room'),i,r.name+' · '+r.messages.length));
    $('archive-view').hidden = false;
    draw();
    $('archive-view').scrollIntoView({block:'nearest'});
  }
  async function perform(event) {
    if (busy || $('perform').disabled || !$('confirm-action').checked || (transfer(select.value) && !event.isTrusted)) return;
    const kind = select.value;
    const file = $('archive').files[0];
    if ((kind === 'restore' || kind === 'migrate') && (!file || !file.size || file.size > 64 * 1024 * 1024)) {
      status(t('Choose a non-empty encrypted wallet backup up to 64 MiB.'));
      return;
    }
    disable(true);
    hide();
    status(t('Checking…'));
    const ticket = generation;
    let passphrase = takeField('password'), secret = '', req;
    try {
      if (transfer(kind)) req={passphrase,network,approved:true,
        community_password:takeField('community-password'),mail_password:takeField('mail-password')};
      if (kind === 'migrate') {
        const archive=await file.text();
        if (ticket!==generation) return;
        await api('migration_restore',{req,archive});
        go('wallet.html?view=assets');
      } else if (kind === 'history') {
        const result=await api('migration_history',{req});
        status('');
        if (ticket===generation && !document.hidden && document.hasFocus()) showHistory(result);
        return;
      } else if (kind === 'restore') {
        const archive = await file.text();
        await api('restore_backup', {passphrase, archive});
        go('wallet.html?view=assets');
      } else if (kind === 'watch') {
        await api('restore_watch', {passphrase, confirm:takeField('confirm'), viewingKey:takeField('viewing-key').trim(), birthday:$('birthday').value.trim() || null});
        go('wallet.html?view=assets');
      } else if (exporting(kind)) {
        const saved = kind==='complete' ? await api('migration_backup',{req}) : await api('wallet_backup', {passphrase});
        $('path').textContent = android ? t('Saved to the location selected in Android.') : saved;
        $('saved').hidden = false;
        $('saved').scrollIntoView({block:'nearest'});
      } else {
        secret = await api('wallet_secret', {kind, passphrase, address:kind === 'wif' ? $('address').value : null});
        if (ticket !== generation || document.hidden || !document.hasFocus()) return;
        $('disclosure').textContent = secret;
        $('reveal').hidden = false;
        $('hide').focus();
        $('reveal').scrollIntoView({block:'nearest'});
        timer = setTimeout(hide,60000);
      }
      status('');
    } catch (e) {
      status(display(e.message));
    } finally {
      secret = passphrase = '';
      if (req) req.passphrase = req.mail_password = req.community_password = '';
      wipeFields();
      disable(false);
    }
  }
  $('back').addEventListener('click', () => { clear(); go(restoring ? 'welcome.html' : 'wallet.html?view=assets'); });
  $('perform').addEventListener('click', perform);
  $('copy-path').addEventListener('click', async () => {
    try { await navigator.clipboard.writeText($('path').textContent); status(t('Copied')); }
    catch (_) { status(t('Select the displayed path and copy it manually.')); }
  });
  $('hide').addEventListener('click', hide);
  $('close-archive').addEventListener('click',hide);
  $('archive-room').addEventListener('change',()=>{offset=0;draw();});
  $('archive-messages').addEventListener('scroll',()=>{if(rooms.length)idle();});
  $('earlier').addEventListener('click',()=>{offset+=40;draw();});
  $('later').addEventListener('click',()=>{offset-=40;draw();});
  select.addEventListener('change', refresh);
  $('address').addEventListener('change', () => { hide(); wipeFields(); });
  $('archive').addEventListener('change', () => { hide(); wipeFields(); });
  $('confirm-action').addEventListener('change', ready);
  $('password').addEventListener('input', ready);
  $('community-password').addEventListener('input', ready);
  window.addEventListener('zecmail-session-unavailable',clear);
  for (const event of ['pagehide','blur']) window.addEventListener(event, () => {
    if (event === 'pagehide') clear();
    else if (!restoring && !exporting(select.value)) { hide(); wipeFields(); status(''); }
  });
  document.addEventListener('visibilitychange', () => { if (document.hidden) clear(); });
  document.addEventListener('keydown', e => { if (e.key === 'Escape') clear(); });
  init().catch(e => status(display(e.message)));
})();
