(function () {
  'use strict';
  const $ = id => document.getElementById(id);
  const {t, display} = ZecI18n;
  const restoring = new URLSearchParams(location.search).has('restore');
  const hints = {
    backup: ['Encrypted backup', 'Includes the wallet, imported keys and local mail files. Community data is separate. Keep the independent mail password.'],
    seed: ['Recovery phrase', 'The phrase controls this wallet. It does not recover imported keys or the separate mail vault.'],
    wif: ['Transparent private key (WIF)', 'This compressed WIF spends funds at one transparent address. It does not recover Orchard funds.'],
    ufvk: ['Full viewing key', 'Reveals shielded deposits, spending and change for the included pools. Cannot spend.'],
    uivk: ['Incoming viewing key', 'Reveals shielded deposits to external addresses. Cannot see spending, change or the true balance.'],
    restore: ['Restore encrypted backup', 'Use a ZecMail .zmb file or a native .wallet backup. The original password stays in use. A .wallet file alone has no mail sidecars. Sync before spending.'],
    watch: ['Import viewing key', 'Accepts unified full or incoming viewing keys and supported Sapling extended full viewing keys. Use a new passphrase of at least 10 characters.']
  };
  const select = $('kind');
  let busy = false, timer, generation = 0, android = false;
  function option(node, value, label) { node.add(new Option(label, value)); }
  function hide() {
    clearTimeout(timer);
    generation++;
    $('disclosure').textContent = '';
    $('reveal').hidden = true;
    $('saved').hidden = true;
    $('path').textContent = '';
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
    $('confirm-section').hidden = key !== 'watch';
    $('pass-label').textContent = t(key === 'watch' ? 'New wallet passphrase' : key === 'restore' ? 'Backup passphrase' : 'Re-enter wallet passphrase');
    $('hint').textContent = t(hints[key][1]);
    $('warning').textContent = t(restoring ? 'I trust this file or viewing key and have checked the network.'
      : key === 'backup' && android ? 'Choose a trusted folder for this encrypted backup. A cloud folder may sync it to other devices.'
      : key === 'backup' ? 'Save an encrypted file in my private wallet directory.'
      : 'My screen is private. I understand the disclosure risk.');
    $('perform').textContent = t(key === 'backup' ? 'Save encrypted backup' : restoring ? hints[key][0] : 'Verify and reveal');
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
    $('network').textContent = String(state.network).toUpperCase();
    if (restoring) {
      $('heading').textContent = t('Restore or watch');
      $('scope').textContent = t('One wallet per network. A receiving address gives no access to funds. Viewing keys never grant spending rights.');
      for (const item of ['restore','watch']) option(select, item, t(hints[item][0]));
    } else {
      const cap = await api('wallet_capabilities');
      $('scope').textContent = t(cap.watchOnly ? 'Watch only · This wallet can view shielded activity but cannot spend.'
        : 'Enter your passphrase again for each action. Use Receive to copy an address or show its QR code.');
      for (const addr of cap.transparent) option($('address'), addr, addr);
      for (const item of ['backup','seed','wif','ufvk','uivk']) {
        if (cap.watchOnly && ['seed','wif'].includes(item)) continue;
        if (item === 'ufvk' && cap.incomingOnly) continue;
        if (item === 'wif' && !cap.transparent.length) continue;
        option(select, item, t(hints[item][0]));
      }
    }
    select.disabled = false;
    refresh();
  }
  function ready() {
    $('perform').disabled = busy || select.disabled || !$('confirm-action').checked || !$('password').value;
  }
  function disable(on) {
    busy = on;
    for (const item of document.querySelectorAll('select,input,#back')) item.disabled = on;
    ready();
  }
  async function perform() {
    if (busy || $('perform').disabled || !$('confirm-action').checked) return;
    const kind = select.value;
    const file = $('archive').files[0];
    if (kind === 'restore' && (!file || !file.size || file.size > 64 * 1024 * 1024)) {
      status(t('Choose a non-empty encrypted wallet backup up to 64 MiB.'));
      return;
    }
    disable(true);
    hide();
    status(t('Checking…'));
    const ticket = generation;
    let passphrase = takeField('password'), secret = '';
    try {
      if (kind === 'restore') {
        const archive = await file.text();
        await api('restore_backup', {passphrase, archive});
        go('wallet.html?view=assets');
      } else if (kind === 'watch') {
        await api('restore_watch', {passphrase, confirm:takeField('confirm'), viewingKey:takeField('viewing-key').trim(), birthday:$('birthday').value.trim() || null});
        go('wallet.html?view=assets');
      } else if (kind === 'backup') {
        const saved = await api('wallet_backup', {passphrase});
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
  select.addEventListener('change', refresh);
  $('address').addEventListener('change', () => { hide(); wipeFields(); });
  $('archive').addEventListener('change', () => { hide(); wipeFields(); });
  $('confirm-action').addEventListener('change', ready);
  $('password').addEventListener('input', ready);
  for (const event of ['pagehide','blur']) window.addEventListener(event, () => {
    if (event === 'pagehide') clear();
    else if (!restoring && select.value !== 'backup') { hide(); wipeFields(); status(''); }
  });
  document.addEventListener('visibilitychange', () => { if (document.hidden) clear(); });
  document.addEventListener('keydown', e => { if (e.key === 'Escape') clear(); });
  init().catch(e => status(display(e.message)));
})();
