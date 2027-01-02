/* Start the desktop IPFS image provider only when the unlocked account
 * permits it. Pinning an image always requires an explicit confirmation. */
'use strict';
window.communityIPFS = function ({ ipc, el, button, icon, dialog, confirmAction, settings, manualNode }) {
  const { t, locale } = window.ZecI18n;
  const privacy = 'IPFS peers may see your IP address, Peer ID and the CIDs you request or share. Sharing uses storage and bandwidth.';
  const cache = 'Browsing can temporarily cache and serve public images. Only uploads and images you choose to keep are pinned.';
  const session = 'Closing Zecmail Masquerade or locking the wallet or community stops the built-in node. Saved copies stay on disk. You cannot erase copies held by others.';
  const sharing = 'Keep the original and thumbnail pinned on this device and share them publicly while the node is online. Other people may keep copies or go offline at any time.';
  const schedule = 'Desktop sharing starts when you unlock Community. Stop the node here to keep it off on future visits.';
  const online = 'Keep this app open and Community unlocked to share your images. If no provider is online, images may be unavailable.';
  const readOnly = 'Public images load via verified IPFS gateways. To upload or keep images, run Kubo on this device or use the desktop app.';
  const fallback = 'For public images, the default connection can use ipfs.filebase.io and gateway.pinata.cloud. Disable automatic downloads to load images only when tapped.';
  let status, reading, starting, transition = '', uploading = 0, keeping = false;

  function paint() {
    const running = status?.running;
    const stopped = status?.stopped;
    const locked = Boolean(!status || running || stopped || transition);
    const label = t(transition || (running ? 'Running' : status?.busy ? 'Repository busy' : stopped ? 'Stopped unexpectedly' :
      status ? 'Off' : reading ? 'Loading…' : 'Unavailable'));
    for (const trigger of document.querySelectorAll('.ipfs-trigger')) {
      trigger.classList.toggle('is-running', Boolean(running));
      trigger.classList.toggle('is-stopped', Boolean(stopped));
      trigger.title = t('Built-in IPFS') + ' · ' + label;
      trigger.setAttribute('aria-label', trigger.title);
      const value = trigger.querySelector('.ipfs-value');
      if (value) value.textContent = label;
    }
    for (const field of document.querySelectorAll('.ipfs-manual input')) field.disabled = locked;
    for (const note of document.querySelectorAll('.ipfs-stop-note')) note.hidden = !running;
    for (const panel of document.querySelectorAll('.ipfs-panel[open]')) {
      const toggle = panel.querySelector('.ipfs-toggle');
      panel.classList.toggle('is-running', Boolean(running));
      panel.querySelector('.ipfs-value').textContent = label;
      panel.querySelector('.ipfs-sharing').textContent = status?.supported ? t(schedule) + ' ' + t(online) : t(readOnly);
      panel.querySelector('.ipfs-description').textContent = t(status?.busy ?
        'IPFS repository busy. Retry after the other node exits.' : stopped ?
        'Built-in IPFS stopped. Start it again to continue.' : status && !status.supported ?
        'Built-in IPFS is not included in this build.' :
        'Share images from this device without setting up a service. Connect to the internet to fetch images from other people.');
      const busy = transition || (uploading && 'Uploading…') || (keeping && 'Saving and sharing…');
      toggle.disabled = Boolean(busy || reading || (status && !status.supported));
      toggle.setAttribute('aria-busy', String(Boolean(busy || reading)));
      toggle.classList.toggle('primary', !running);
      toggle.textContent = t(busy || (running ? 'Stop node' : status ? 'Start node' : reading ? 'Loading…' : 'Retry'));
      panel.querySelector('.ipfs-configure').disabled = locked;
      panel.querySelector('.ipfs-manual-switch').hidden = !stopped;
      panel.querySelector('.ipfs-manual-switch').disabled = Boolean(busy || reading);
    }
  }

  async function refresh() {
    if (transition) throw Error(t('Please wait for IPFS to finish.'));
    if (reading) return reading;
    reading = ipc('ipfs_status');
    paint();
    try { status = await reading; }
    catch (err) { status = undefined; throw err; }
    finally { reading = null; paint(); }
    return status;
  }

  async function openSession() {
    const current = await refresh();
    if (current.busy || !current.supported || !current.autostart || current.running || current.stopped) return;
    if (current.starting) {
      // Reopening the WebView must never launch a second provider.
      for (let n = 0; n < 26; n++) {
        await new Promise(resolve => setTimeout(resolve, 2000));
        if (!(await refresh()).starting) return;
      }
      return;
    }
    transition = 'Starting…';
    paint();
    try {
      starting = ipc('ipfs_auto');
      status = await starting;
    } catch (err) {
      status = { ...current, stopped:true };
      throw err;
    } finally { starting = null; transition = ''; paint(); }
  }

  function trigger(fromSettings = false) {
    const open = button(fromSettings ? t('Built-in IPFS') : 'IPFS', () => manage(fromSettings), 'ipfs-trigger', 'cube');
    open.setAttribute('aria-haspopup', 'dialog');
    if (fromSettings) open.append(el('span', 'ipfs-value'));
    open.append(el('span', 'ipfs-dot'));
    // The control may be constructed before the dialog is attached.
    queueMicrotask(paint);
    return open;
  }

  function manualFields(kubo, gateway) {
    return el('section', 'ipfs-manual fields',
      trigger(true),
      el('small', '', t(fallback)),
      el('small', 'ipfs-stop-note', t('Stop the built-in node to edit these addresses.')),
      el('label', '', t('External Kubo') + ' · localhost', kubo),
      el('label', '', t('Gateway'), gateway));
  }

  async function manage(fromSettings) {
    const state = el('span', 'ipfs-value');
    state.setAttribute('role', 'status');
    async function changeNode(start) {
      panel.querySelector('.modal-error').textContent = '';
      if (!status) return refresh();
      if (transition || reading || uploading || keeping) return;
      if (start && !await confirmAction('Start built-in IPFS?', [privacy, cache, session].map(t).join('\n\n'), 'Agree and start')) return;
      if (!start && status.stopped && !await confirmAction('Switch to external Kubo?',
        t('Relays and gateways can see your IP. A gateway also sees the requested CIDs.') + '\n\n' + manualNode(),
        'Switch to external Kubo')) return;
      transition = start ? 'Starting…' : 'Stopping…';
      paint();
      try {
        status = start ? await ipc('ipfs_start', { approved: true }) : await ipc('ipfs_stop');
      } finally { transition = ''; paint(); }
    }
    const toggle = button(t('Loading…'), () => changeNode(!status?.running), 'ipfs-toggle');
    const manual = button(t('Switch to external Kubo'), () => changeNode(false), 'ipfs-manual-switch');
    const config = button(t('Configure Kubo'), () => {
      panel.close();
      if (!fromSettings) settings();
      document.querySelector('.ipfs-manual input')?.focus();
    }, 'link ipfs-configure');
    const panel = dialog(t('IPFS storage'),
      el('section', 'ipfs-node',
        el('div', 'row', icon('cube'), el('strong', '', t('Built-in IPFS')), state),
        el('p', 'ipfs-description'), el('small', 'ipfs-sharing'), toggle),
      el('div', 'ipfs-notice', icon('lock'), el('small', '', t(privacy) + ' ' + t(session))),
      el('section', 'ipfs-external',
        el('strong', '', t('External Kubo') + ' · ' + t('Manual setup')),
        el('code', '', manualNode()), manual, config,
        el('small', 'ipfs-stop-note', t('Stop the built-in node to edit these addresses.'))));
    panel.classList.add('ipfs-panel');
    if (transition) paint();
    else await refresh();
  }

  async function destination() {
    if (starting) await starting;
    const current = await refresh();
    if (current.busy) throw Error(t('IPFS repository busy. Retry after the other node exits.'));
    if (current.stopped) throw Error(t('Built-in IPFS stopped. Start it again to continue.'));
    return current.running ? t('Built-in IPFS on this device') : t('External Kubo') + ' · ' + manualNode();
  }

  async function approveUpload(count) {
    const node = await destination();
    return confirmAction('Publish to IPFS?',
      t('Images become public immediately and may be copied permanently, even if you discard this draft.') +
      '\n\n' + (status.supported ? t(online) : t(readOnly)) + '\n\n' + node + ' · ' + count, 'Upload');
  }

  function keepControl(dlg, { target, index }) {
    const receipt = el('span', 'ipfs-receipt');
    receipt.setAttribute('role', 'status');
    const save = button(t('Help keep this image'), async () => {
      if (keeping) return;
      save.disabled = true;
      dlg.querySelector('.modal-error').textContent = '';
      try {
        receipt.textContent = t('Loading…');
        const node = await destination();
        receipt.textContent = '';
        if (!dlg.open || !await confirmAction('Save and share on IPFS?', t(sharing) + '\n\n' +
          t(privacy) + '\n\n' + node, 'Save and share')) return;
        keeping = true;
        paint();
        receipt.textContent = t('Saving and sharing…');
        const { bytes } = await ipc('keep_image', { target, index, approved: true });
        receipt.replaceChildren(icon('check'), t('Saved and shared') + ' · ' + bytes.toLocaleString(locale()) + ' B');
        save.hidden = true;
      } catch (err) {
        receipt.textContent = '';
        save.replaceChildren(icon('sync'), t('Retry'));
        throw err;
      } finally {
        keeping = false;
        save.disabled = false;
        paint();
      }
    }, 'outline keep-image', 'peers');
    return el('div', 'ipfs-keep row', receipt, save);
  }

  return {
    refresh, openSession, trigger, manualFields, approveUpload, keepControl,
    uploading(active) { uploading += active ? 1 : -1; paint(); }
  };
};
