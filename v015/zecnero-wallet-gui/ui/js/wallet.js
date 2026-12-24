(function () {
  'use strict';
  var ACCENT = '#F26822';
  // The overview is read from a snapshot the sync worker keeps, so polling
  // is cheap and never waits for the node or the wallet.
  var POLL_MS = 2000;
  // Transparent addresses (Testnet/Regtest nm/n2, Mainnet N1/N3).
  var T_ADDR = /^(nm|n2|N1|N3)[1-9A-HJ-NP-Za-km-z]{30,}$/;
  var T_REFUSED = window.ZecI18n.t('Payments are shielded: pay a unified (nu…) or Sapling address. Transparent addresses only receive mined coins.');
  // From NU2 Sapling addresses cannot be paid either (library API v4.4).
  var T_REFUSED_NU2 = window.ZecI18n.t('Payments are shielded: pay a unified (nu…) address. Transparent addresses only receive mined coins.');

  function when(r) {
    if (r.height == null) return window.ZecI18n.t('Unconfirmed');
    var parts = [];
    if (r.time != null) parts.push(new Date(r.time * 1000).toLocaleString(window.ZecI18n.locale(), { dateStyle: 'medium', timeStyle: 'short' }));
    parts.push(r.confirmations + (r.confirmations === 1 ? window.ZecI18n.t(' confirmation') : window.ZecI18n.t(' confirmations')));
    return parts.join(' \u00b7 ');
  }

  // Rows arrive display-ready from Rust; only colours and icons are chosen here.
  function styleRow(r) {
    var incoming = r.dir === 'in' || r.dir === 'coinbase';
    return {
      icon: r.dir === 'coinbase' ? '◆' : (r.dir === 'in' ? '↓' : (r.dir === 'self' ? '↻' : '↑')),
      iconColor: incoming ? ACCENT : '#D9D9D9',
      label: window.ZecI18n.display(r.label), when: when(r), tag: window.ZecI18n.display(r.tag),
      tagColor: '#A6A6A6',
      amt: r.amt, amtColor: incoming ? ACCENT : '#FFFFFF'
    };
  }

  // Never silently switch to a transparent spend when an Orchard balance
  // is reserved or pending. The same selection drives both display and IPC.
  function paymentSource(st) {
    return st.source || (st.ov?.shieldedOnly ? 'shielded' : 'transparent');
  }

  function visibleRows(st) {
    if (st.screen === 'overview') return st.ov?.activity;
    if (st.screen === 'history') return st.history;
  }

  class Component extends DCLogic {
    // DC replaces the entire scroll container synchronously. Save the reader's
    // position immediately before a same-screen update, never when polling
    // starts. A new transaction or a taller balance card may move the rows.
    setState(patch) {
      const screen = this.state.screen;
      const old = screen && (!patch.screen || patch.screen === screen) &&
        document.querySelector('.main .scroll');
      if (!old || (!old.scrollTop && !old.scrollLeft)) return super.setState(patch);
      const top = old.scrollTop, left = old.scrollLeft;
      const rows = visibleRows(this.state);
      const list = old.querySelector('.wallet-rows');
      let txid, offset;
      if (rows?.length && list) {
        const viewport = old.getBoundingClientRect();
        for (let i = 0; i < rows.length; i++) {
          const box = list.children[i].getBoundingClientRect();
          if (box.top >= viewport.bottom) break;
          if (box.bottom > viewport.top) {
            txid = rows[i].txid;
            offset = box.top - viewport.top;
            break;
          }
        }
      }
      super.setState(patch);
      const current = document.querySelector('.main .scroll');
      if (!current || this.state.screen !== screen) return;
      const index = txid ? visibleRows(this.state)?.findIndex(row => row.txid === txid) : -1;
      const row = index >= 0 && current.querySelector('.wallet-rows')?.children[index];
      current.scrollTop = row ? current.scrollTop + row.getBoundingClientRect().top -
        current.getBoundingClientRect().top - offset : top;
      current.scrollLeft = left;
    }

    mounted() {
      var self = this;
      this.state.screen = 'overview';
      this.overviewRequest = this.historyRequest = 0;
      document.addEventListener('community-unread', function (event) {
        self.setState({ communityUnread: event.detail });
      });
      this.refresh();
      setInterval(function () { if (!self.state.busy) self.refresh(); }, POLL_MS);
    }

    refresh() {
      var self = this;
      const request = ++this.overviewRequest;
      api('wallet_overview').then(function (ov) {
        if (request !== self.overviewRequest) return;
        const entry = document.getElementById('zecmail-entry');
        if (entry) entry.hidden = !!ov.watchOnly;
        const notice = ov.sync?.ok ? '' : self.state.notice;
        // Most polls carry the same snapshot. Avoid interrupting touch
        // momentum, text selection or keyboard focus in that case.
        if (!self.state.ovErr && self.state.notice === notice &&
            JSON.stringify(self.state.ov) === JSON.stringify(ov)) return;
        // Only this poll's own error is cleared here. An action's error
        // (actErr) stays until the user acts again: a poll must never wipe it.
        self.setState({ ov: ov, ovErr: '', notice: notice });
      }, function (e) {
        if (e.message === 'The wallet is locked.') { go('index.html'); return; }
        if (request !== self.overviewRequest) return;
        self.setState({ ovErr: window.ZecI18n.display(e.message) });
      });
      if (this.state.screen === 'history') this.loadHistory();
    }

    retry() {
      var self = this;
      self.setState({ retrying: true, actErr: '' });
      api('node_retry').then(function () { self.setState({ retrying: false }); self.refresh(); },
        function (e) { self.setState({ retrying: false, actErr: window.ZecI18n.display(e.message) }); });
    }

    loadHistory() {
      var self = this;
      const request = ++this.historyRequest;
      const current = () => self.state.screen === 'history' && request === self.historyRequest;
      api('wallet_history').then(function (h) {
        if (!current()) return;
        if (!self.state.historyErr && self.state.historyNote === h.note &&
            JSON.stringify(self.state.history) === JSON.stringify(h.rows)) return;
        self.setState({ history: h.rows, historyNote: h.note, historyErr: '' });
      }, function (e) {
        if (current()) self.setState({ historyErr: window.ZecI18n.display(e.message) });
      });
    }

    rescan() {
      var self = this;
      // The rescan runs in the background; the status line shows its progress.
      self.setState({ rescanning: true, actErr: '' });
      api('wallet_rescan').then(function (m) {
        self.setState({ rescanning: false, notice: m });
        self.refresh();
      }, function (e) { self.setState({ rescanning: false, notice: '', actErr: window.ZecI18n.display(e.message) }); });
    }

    importKey() {
      var self = this;
      var wif = takeField('wif');
      var pass = takeField('import-pass');
      if (!wif.trim()) { self.setState({ importErr: window.ZecI18n.t('Paste a private key first.') }); return; }
      self.setState({ busy: true, importErr: '' });
      api('import_key', { wif: wif, passphrase: pass }).then(function (addr) {
        self.setState({ busy: false, importedKey: addr, importErr: '' });
        self.refresh();
      }, function (e) { self.setState({ busy: false, importErr: window.ZecI18n.display(e.message) }); });
      wif = pass = '';
    }

    importMove(shield) {
      var self = this;
      var from = self.state.importedKey;
      self.setState({ busy: true, importErr: '' });
      // Both previews cover only the imported key's coins (library v2.2).
      api(shield ? 'import_shield_preview' : 'import_sweep_preview', { from: from }).then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: shield ? 'ishield' : 'sweep', imported: from, screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, importErr: window.ZecI18n.display(e.message) }); });
    }

    shield() {
      var self = this;
      self.setState({ busy: true, actErr: '' });
      api('shield_preview').then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: 'shield', screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, actErr: window.ZecI18n.display(e.message) }); });
    }

    // Every Sapling note into Orchard, before NU2 freezes them.
    moveToOrchard() {
      var self = this;
      self.setState({ busy: true, actErr: '' });
      api('move_to_orchard_preview').then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: 'move', screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, actErr: window.ZecI18n.display(e.message) }); });
    }

    loadAddress(fresh) {
      var self = this;
      if (self.state.ov && self.state.ov.watchOnly) {
        var cap = self.state.ov;
        if (cap.hasUnified) api('receive_unified_address').then(function (v) {
          self.setState({ unified: v, unifiedErr: '' });
        }, function (e) { self.setState({ unifiedErr: window.ZecI18n.display(e.message) }); });
        if (cap.hasSapling) api('receive_shielded_address').then(function (v) {
          self.setState({ sapling: v, saplingErr: '' });
        }, function (e) { self.setState({ saplingErr: window.ZecI18n.display(e.message) }); });
        return;
      }
      if (fresh === 'u') {
        self.setState({ busy: true });
        api('receive_new_unified_address').then(function (r) {
          self.setState({ busy: false, unified: r, unifiedErr: '', ucopied: false, zcopied: false });
          api('receive_shielded_address').then(function (z) { self.setState({ sapling: z, saplingErr: '' }); },
            function (e) { self.setState({ saplingErr: window.ZecI18n.display(e.message) }); });
        }, function (e) { self.setState({ busy: false, unifiedErr: window.ZecI18n.display(e.message) }); });
        return;
      }
      api('receive_unified_address').then(function (r) { self.setState({ unified: r, unifiedErr: '' }); },
        function (e) { self.setState({ unified: null, unifiedErr: window.ZecI18n.display(e.message) }); });
      api('receive_shielded_address').then(function (r) { self.setState({ sapling: r, saplingErr: '' }); },
        function (e) { self.setState({ sapling: null, saplingErr: window.ZecI18n.display(e.message) }); });
      self.setState({ busy: true, recvErr: '', copied: false });
      api(fresh ? 'receive_new_address' : 'receive_address').then(function (r) {
        self.setState({ busy: false, recv: r });
      }, function (e) { self.setState({ busy: false, recvErr: window.ZecI18n.display(e.message) }); });
    }

    show(screen) {
      // Leaving a pending confirm screen drops the preview on the Rust side.
      if (this.state.preview) api('send_cancel', { id: this.state.preview.id }).catch(function () {});
      this.setState({ actErr: '', screen: screen, preview: null, confirmKind: null, imported: '', sendErr: '', importErr: '', txid: '' });
      if (screen === 'receive' && !this.state.recv) this.loadAddress(false);
      if (screen === 'history') this.loadHistory();
    }

    preview(max) {
      var self = this;
      var to = document.getElementById('to').value.trim();
      var amt = document.getElementById('amt').value.trim();
      var memo = document.getElementById('memo').value;
      var fromShielded = paymentSource(this.state) === 'shielded';
      if (!to) { self.setState({ sendErr: window.ZecI18n.t('Enter an address to send to.') }); return; }
      // The wallet library refuses these too; saying so here spares a round trip.
      if (this.state.ov && this.state.ov.shieldedOnly && T_ADDR.test(to)) { self.setState({ sendErr: this.state.ov.saplingAllowed ? T_REFUSED : T_REFUSED_NU2 }); return; }
      if (!max && !amt) { self.setState({ sendErr: window.ZecI18n.t('Enter an amount.') }); return; }
      self.setState({ busy: true, sendErr: '', formTo: to, formAmt: max ? '' : amt });
      // Memo and pool rules are checked by the wallet library.
      // Parsing the amount, choosing inputs, the fee and the change all
      // happen in the wallet library. This page only shows the result.
      api('send_preview', { req: { to: to, amount: max ? null : amt, max: !!max, memo: memo || null, fromShielded: fromShielded } }).then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: 'send', screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, sendErr: window.ZecI18n.display(e.message) }); });
    }

    renderVals() {
      var st = this.state;
      var self = this;
      var s = st.screen || 'overview';
      var ov = st.ov;
      var kind = st.confirmKind || 'send';
      var fromImport = kind === 'sweep' || kind === 'ishield';
      var toOverview = kind === 'shield' || kind === 'move';
      var tabOf = s === 'confirm' || s === 'sent' ? (fromImport ? 'import' : (toOverview ? 'overview' : 'send')) : s;
      var watch = !!(ov && ov.watchOnly), spend = !!ov && !watch;
      var tabs = [['overview', window.ZecI18n.t('Overview')], ['send', window.ZecI18n.t('Send')], ['receive', window.ZecI18n.t('Receive')], ['history', window.ZecI18n.t('History')], ['import', window.ZecI18n.t('Import key')], ['vault', window.ZecI18n.t('Keys & backup')], ['community', window.ZecI18n.t('Community')], ['settings', window.ZecI18n.t('Settings')]]
        .filter(function (t) {
          if (t[0] === 'send' || t[0] === 'import') return spend;
          if (t[0] === 'receive') return spend || (watch && (ov.hasUnified || ov.hasSapling));
          return true;
        })
        .map(function (t) {
          var unread = t[0] === 'community' && st.communityUnread;
          return {
            label: t[1], cur: tabOf === t[0] ? 'page' : 'false',
            unread: unread, unreadLabel: unread ? window.CommunityUnread.label(unread) : null,
            bg: tabOf === t[0] ? '#2A2A2A' : 'transparent', fg: tabOf === t[0] ? ACCENT : '#D9D9D9',
            go: t[0] === 'settings' ? function () { go('settings.html?from=wallet'); } :
              t[0] === 'vault' ? async function () {
                if (st.busy) return;
                if (st.preview) {
                  try { await api('send_cancel', { id: st.preview.id }); }
                  catch (e) { self.setState({ actErr: window.ZecI18n.display(e.message) }); return; }
                }
                wipeFields(); go('vault.html');
              } :
              t[0] === 'community' ? async function () {
                if (st.busy) return;
                if (st.preview) {
                  self.setState({ busy: true });
                  try { await api('send_cancel', { id: st.preview.id }); }
                  catch (e) { self.setState({ busy: false, actErr: window.ZecI18n.display(e.message) }); return; }
                }
                go(window.CommunityUnread?.entry || 'community.html');
              } : function () { self.show(t[0]); }
          };
        });
      var kindTitle = { send: window.ZecI18n.t('Send ZMR'), sweep: window.ZecI18n.t('Import key'), ishield: window.ZecI18n.t('Import key'), shield: window.ZecI18n.t('Shield funds'), move: window.ZecI18n.t('Move to Orchard') }[kind];
      var titles = { overview: window.ZecI18n.t('Overview'), send: window.ZecI18n.t('Send ZMR'), confirm: kindTitle, sent: kindTitle, receive: window.ZecI18n.t('Receive ZMR'), history: window.ZecI18n.t('History'), import: window.ZecI18n.t('Import key') };
      var net = ov ? ov.network : null;
      // From NU2 the Testnet is Orchard only (library API v4.4).
      var sapling = !ov || ov.saplingAllowed;
      var recv = st.recv;
      var qr = [];
      if (recv) for (var i = 0; i < recv.qr.length; i++) if (recv.qr.charCodeAt(i) === 49) qr.push({ x: i % recv.size, y: Math.floor(i / recv.size) });
      var us = st.unified, uqr = [];
      if (us) for (var k = 0; k < us.qr.length; k++) if (us.qr.charCodeAt(k) === 49) uqr.push({ x: k % us.size, y: Math.floor(k / us.size) });
      var zs = st.sapling, zqr = [];
      if (zs) for (var j = 0; j < zs.qr.length; j++) if (zs.qr.charCodeAt(j) === 49) zqr.push({ x: j % zs.size, y: Math.floor(j / zs.size) });
      // Preserve the expanded transaction across history polling. All sends
      // look alike here, with no public social key or tip metadata attached.
      var history = (st.history || []).map(function (r) {
        var item = styleRow(r);
        item.txid = r.txid;
        item.expanded = st.historyId === r.txid;
        item.ariaExpanded = String(item.expanded);
        item.toggleId = function () { self.setState({ historyId: item.expanded ? '' : r.txid }); };
        return item;
      });
      var sync = ov ? ov.sync : null;
      const sent = s === 'sent' && st.txid && ov?.activity.find(r => r.txid === st.txid);
      // The wallet already excludes protected notes from spendable amounts.
      // Only distinguish known zero from a positive display value or a dash.
      var protectedAmount = ov && ov.atomicProtected || '—';
      var protectedNow = /[1-9]/.test(protectedAmount);
      var source = paymentSource(st);
      var fromShielded = source === 'shielded';
      var protectedSource = protectedNow && fromShielded;
      var noShieldedFunds = protectedSource && /^0(?:\.0+)? ZMR$/.test(ov.shieldedTotal);
      return {
        accent: ACCENT, tabs: tabs, title: titles[s], banner: st.actErr || st.ovErr || (s === 'history' && st.historyErr) || '', notice: window.ZecI18n.display(st.notice || ''),
        badge: net === 'Regtest' ? 'Regtest · ' + (sapling ? window.ZecI18n.t('Sapling and Orchard') : 'Orchard') : net === 'Mainnet' ? window.ZecI18n.t(badgeFor(net)) : (sapling ? window.ZecI18n.t(badgeFor(net)) : window.ZecI18n.t('Testnet beta · Orchard')),
        rescan: function () { self.rescan(); },
        rescanBusy: !!st.rescanning,
        rescanLabel: st.rescanning ? window.ZecI18n.t('Rescanning\u2026') : window.ZecI18n.t('Rescan'),
        syncColor: !sync ? '#8C8C8C' : (sync.ok ? ACCENT : (/offline|unreachable|busy|Wrong|problem/.test(sync.label) ? '#E8543A' : '#8C8C8C')),
        syncLabel: sync ? window.ZecI18n.display(sync.label) : window.ZecI18n.t('Connecting\u2026'),
        syncDetail: sync ? window.ZecI18n.display(sync.detail) : '',
        scanNote: ov ? window.ZecI18n.display(ov.scanNote) : '',
        offlineTitle: ov ? window.ZecI18n.display(ov.offlineTitle) : '',
        offlineText: ov ? window.ZecI18n.display(ov.offlineText) : '',
        retry: function () { self.retry(); },
        retrying: !!st.retrying,
        changeServer: function () { go('settings.html?from=wallet'); },

        isOverview: s === 'overview',
        spendingWallet: spend,
        showUnified: spend || (watch && ov.hasUnified),
        canReceive: spend || (watch && (ov.hasUnified || ov.hasSapling)),
        watchNote: !watch ? '' : window.ZecI18n.t(ov.incomingOnly
          ? 'Watch only · Incoming deposits only. Spending and change are invisible. This is not a balance.'
          : 'Watch only · This wallet can view shielded activity but cannot spend.'),
        totalLabel: window.ZecI18n.t(watch && ov.incomingOnly ? 'Observed deposits' : 'Total balance'),
        total: ov ? ov.total : '—',
        atomicProtected: protectedAmount,
        protectedNow: protectedNow,
        protectedSource: protectedSource,
        noShieldedFunds: noShieldedFunds,
        noPreview: !!st.busy || noShieldedFunds,
        noMax: !!st.busy || fromShielded,
        maxHint: fromShielded ? window.ZecI18n.t('MAX only sweeps the transparent balance without a memo. Enter an amount.') : '',
        spendableLabel: window.ZecI18n.t('Available to spend') + (ov && ov.shieldedOnly
          ? ' · ' + (sapling ? window.ZecI18n.t('Sapling and Orchard') : 'Orchard') : ''),
        spendableLine: !ov ? '—' : (ov.shieldedOnly ? ov.shieldedTotal : (ov.availableNow || ov.spendable)),
        shieldedValue: ov ? ov.shielded : '—',
        shieldedNote: ov ? window.ZecI18n.display(ov.shieldedNote) : '',
        shieldedTotal: ov ? ov.shieldedTotal : '—',
        orchardValue: ov ? ov.orchard : '—',
        orchardNote: ov ? window.ZecI18n.display(ov.orchardNote) : '',
        saplingShown: sapling,
        saplingNote: ov ? window.ZecI18n.display(ov.saplingNote) : '',
        moveSapling: !!(ov && ov.moveSapling),
        noMove: !ov || !ov.moveSapling || !!st.busy,
        moveIt: function () { self.moveToOrchard(); },
        transparentValue: ov ? ov.transparent : '—',
        transparentTitle: ov && ov.shieldedOnly ? window.ZecI18n.t('Transparent, to shield') : window.ZecI18n.t('Transparent'),
        noShield: !ov || !ov.shieldable || !!st.busy,
        shieldIt: function () { self.shield(); },
        subBalances: ov ? ov.sub.map(b => ({...b, label: b.label === 'Spendable'
          ? window.ZecI18n.t('Available transparent funds') : window.ZecI18n.display(b.label)})) : [],
        activity: ov ? ov.activity.map(styleRow) : [],
        activityEmpty: !ov ? window.ZecI18n.t('Loading\u2026') : (ov.activity.length === 0 ? (ov.scanNote ? window.ZecI18n.t('No transactions found yet.') : window.ZecI18n.t('No transactions yet.')) : ''),
        goSend: function () { self.show('send'); },
        goReceive: function () { self.show('receive'); },
        goOverview: function () { self.show('overview'); self.refresh(); },

        isSendForm: s === 'send',
        formTo: st.formTo || '', formAmt: st.formAmt || '',
        toPlaceholder: !sapling ? window.ZecI18n.t('Unified (nu…) address') : (ov && ov.shieldedOnly ? window.ZecI18n.t('Unified (nu…) or Sapling address') : window.ZecI18n.t('Unified, Sapling or transparent address')),
        sources: [['transparent', window.ZecI18n.t('Transparent')], ['shielded', window.ZecI18n.t('Shielded')]].map(function (o) {
          var on = source === o[0];
          return { id: 'src-' + o[0], label: o[1], on: on ? 'true' : 'false', bg: on ? ACCENT : 'transparent', fg: on ? '#1A1A1A' : '#D9D9D9',
            pick: function () { self.setState({ source: o[0], sendErr: '' }); } };
        }),
        available: !ov ? '' : (fromShielded ? ov.shieldedTotal + window.ZecI18n.t(' shielded spendable (') + (sapling ? window.ZecI18n.t('Sapling and Orchard') : 'Orchard') + ')' : ov.spendable + window.ZecI18n.t(' transparent spendable')),
        privTitle: fromShielded ? window.ZecI18n.t('Shielded') : window.ZecI18n.t('Transparent'),
        privColor: fromShielded ? ACCENT : '#A6A6A6',
        privFill: fromShielded ? ACCENT : 'transparent',
        privText: fromShielded
          ? (sapling
            ? window.ZecI18n.t('Paying from your shielded balance (Sapling and Orchard) hides the sender and amount. To a unified or Sapling address the receiver is hidden too. Signing builds a proof and can take a while the first time.')
            : window.ZecI18n.t('Paying from your shielded balance (Orchard) hides the sender, the receiver and the amount. Signing builds a proof and can take a while the first time.'))
          : (ov && ov.shieldedOnly
            ? window.ZecI18n.t('Paying from your transparent balance into a unified') + (sapling ? window.ZecI18n.t(' or Sapling') : '') + window.ZecI18n.t(' address: the sender and amount are public on chain, the receiver is hidden. The change goes to your shielded balance.')
            : window.ZecI18n.t('Paying from your transparent balance: the sender and amount are public on chain. Sending to a unified or Sapling address hides the receiver.')),
        sendErr: st.sendErr || '', busy: !!st.busy,
        review: function () { self.preview(false); },
        sendMax: function () { self.preview(true); },

        isSendConfirm: s === 'confirm' && !!st.preview,
        confirmTitle: { send: window.ZecI18n.t('Confirm send'), sweep: window.ZecI18n.t('Confirm sweep of imported key'), ishield: window.ZecI18n.t('Confirm shielding of imported key'), shield: window.ZecI18n.t('Confirm shielding'), move: window.ZecI18n.t('Confirm move to Orchard') }[kind],
        confirmLead: kind === 'sweep'
          ? window.ZecI18n.t('This moves only the imported key\u2019s spendable coins to your own address below, which your recovery phrase backs up. Mined coins that must be shielded first are not included; use Shield for those.')
          : kind === 'ishield' ? window.ZecI18n.t('This moves only the imported key\u2019s coins, mined ones included, into your own shielded (') + (st.preview && st.preview.own_pool === 'orchard' ? 'Orchard' : 'Sapling') + window.ZecI18n.t(') address below. Signing builds a zero-knowledge proof; the first time, the wallet may download and check the Sapling parameters (about 50 MB).')
          : kind === 'move' ? window.ZecI18n.t('This moves your Sapling funds, up to 150 notes per transaction, into your own Orchard address below; if more are left, Move Sapling to Orchard stays on the overview for the rest. From NU2 the testnet is Orchard only and Sapling funds can no longer be spent. Signing builds a zero-knowledge proof, which can take a while.')
          : (kind === 'shield'
            ? (st.preview && st.preview.own_pool === 'sapling'
              ? window.ZecI18n.t('This moves your mature mined coins and spendable transparent coins into your own shielded (Sapling) address below: Orchard starts at the network upgrade NU1, and until then the wallet shields into Sapling. Signing builds a zero-knowledge proof, which can take a while.')
              : window.ZecI18n.t('This moves your mature mined coins and spendable transparent coins into your own shielded (Orchard) address below. Signing builds a zero-knowledge proof, which can take a while.'))
            : ''),
        importedAddr: fromImport ? (st.imported || '') : '',
        toLabel: kind === 'send' ? window.ZecI18n.t('TO') : window.ZecI18n.t('TO YOUR ADDRESS'),
        confirmBtn: kind === 'send' ? window.ZecI18n.t('Confirm and send') : (kind === 'sweep' ? window.ZecI18n.t('Confirm and sweep') : (kind === 'move' ? window.ZecI18n.t('Confirm and move') : window.ZecI18n.t('Confirm and shield'))),
        importedKey: st.importedKey || '',
        importSweep: function () { self.importMove(false); },
        importShield: function () { self.importMove(true); },
        hasDust: !!(st.preview && st.preview.dust),
        hasNotes: !!(st.preview && st.preview.notes && st.preview.notes !== '0'),
        previewTotalLabel: kind === 'send' ? window.ZecI18n.t('Total leaving wallet') : window.ZecI18n.t('Total from inputs'),
        pv: st.preview || {},
        confirmSend: function () {
          var id = st.preview.id;
          self.setState({ busy: true, sendErr: '' });
          api('send_confirm', { id: id }).then(function (txid) {
            self.setState({ busy: false, preview: null, screen: 'sent', txid: txid, formTo: '', formAmt: '' });
            self.refresh();
          }, function (e) {
            // A failed broadcast may still have reached the network; the
            // preview is spent either way, so go back to the form.
            if (fromImport) self.setState({ busy: false, preview: null, screen: 'import', importErr: window.ZecI18n.display(e.message) });
            else if (toOverview) self.setState({ busy: false, preview: null, screen: 'overview', actErr: window.ZecI18n.display(e.message) });
            else self.setState({ busy: false, preview: null, screen: 'send', sendErr: window.ZecI18n.display(e.message) });
          });
        },
        cancelSend: function () { self.show(fromImport ? 'import' : (toOverview ? 'overview' : 'send')); },

        isImport: s === 'import',
        importErr: st.importErr || '',
        importLabel: st.busy ? window.ZecI18n.t('Checking\u2026') : window.ZecI18n.t('Import and review'),
        importKey: function () { self.importKey(); },

        isSendDone: s === 'sent', txid: st.txid || '', sentStatus: sent ? when(sent) : '',

        isReceive: s === 'receive',
        receiveQrWarning: window.ZLinkSafety.qrWarning('address'),
        addr: recv ? recv.addr : '',
        noAddr: !recv,
        qrSize: recv ? recv.size : 1,
        qr: qr,
        copyLabel: st.copied ? window.ZecI18n.t('Copied') : window.ZecI18n.t('Copy address'),
        copyAddr: function () {
          navigator.clipboard.writeText(recv.addr).then(function () { self.setState({ copied: true }); },
            function () { self.setState({ recvErr: window.ZecI18n.t('Could not reach the clipboard. Select the address and copy it.') }); });
        },
        newAddr: function () { self.loadAddress(true); },
        recvErr: st.recvErr || '',
        saplingAddr: st.sapling ? st.sapling.addr : '',
        zqrSize: st.sapling ? st.sapling.size : 1,
        zqr: zqr,
        unifiedAddr: us ? us.addr : '',
        uqrSize: us ? us.size : 1,
        uqr: uqr,
        noUAddr: !us,
        copyULabel: st.ucopied ? window.ZecI18n.t('Copied') : window.ZecI18n.t('Copy address'),
        copyUAddr: function () {
          navigator.clipboard.writeText(us.addr).then(function () { self.setState({ ucopied: true }); },
            function () { self.setState({ unifiedErr: window.ZecI18n.t('Could not reach the clipboard. Select the address and copy it.') }); });
        },
        newUAddr: function () { self.loadAddress('u'); },
        unifiedErr: st.unifiedErr || '',
        noZAddr: !st.sapling,
        copyZLabel: st.zcopied ? window.ZecI18n.t('Copied') : window.ZecI18n.t('Copy address'),
        copyZAddr: function () {
          navigator.clipboard.writeText(st.sapling.addr).then(function () { self.setState({ zcopied: true }); },
            function () { self.setState({ saplingErr: window.ZecI18n.t('Could not reach the clipboard. Select the address and copy it.') }); });
        },
        tLabel: ov && ov.shieldedOnly ? window.ZecI18n.t('Your mining address (transparent)') : window.ZecI18n.t('Your transparent address'),
        tNote: ov && ov.shieldedOnly
          ? window.ZecI18n.t('Only for mined coins: payments to transparent addresses are not allowed on this network. Shield mined coins (Overview, Shield it) before spending them.')
          : window.ZecI18n.t('Everything sent to a transparent address is public on chain: amount, sender and this address.'),
        saplingErr: st.saplingErr || '',
        saplingRecv: watch ? ov.hasSapling : sapling,

        lockLabel: st.locking ? window.ZecI18n.t('Locking\u2026') : window.ZecI18n.t('Lock wallet'),
        locking: !!st.locking,
        lockNow: function () {
          // Locking waits for a running sync to finish; say so meanwhile.
          self.setState({ locking: true });
          if (st.preview) api('send_cancel', { id: st.preview.id }).catch(function () {});
          api('lock_wallet').finally(function () { go('index.html'); });
        },

        isHistory: s === 'history',
        history: history,
        historyNote: window.ZecI18n.display(st.historyNote || ''),
        historyEmpty: !st.history ? window.ZecI18n.t('Loading\u2026') : (st.history.length === 0 ? (st.historyNote ? window.ZecI18n.t('No transactions found yet.') : window.ZecI18n.t('No transactions yet.')) : '')
      };
    }
  }
  mountDC({ Component: Component });
})();
