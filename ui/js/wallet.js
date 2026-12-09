(function () {
  'use strict';
  var ACCENT = '#F26822';
  // The overview is read from a snapshot the sync worker keeps, so polling
  // is cheap and never waits for the node or the wallet.
  var POLL_MS = 2000;
  // Transparent addresses (Testnet/Regtest nm/n2, Mainnet N1/N3).
  var T_ADDR = /^(nm|n2|N1|N3)[1-9A-HJ-NP-Za-km-z]{30,}$/;
  var T_REFUSED = 'Payments are shielded: pay a unified (nu…) or Sapling address. Transparent addresses only receive mined coins.';
  // From NU2 Sapling addresses cannot be paid either (library API v4.4).
  var T_REFUSED_NU2 = 'Payments are shielded: pay a unified (nu…) address. Transparent addresses only receive mined coins.';

  function when(r) {
    if (r.height == null) return 'Unconfirmed';
    var parts = [];
    if (r.time != null) parts.push(new Date(r.time * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' }));
    parts.push(r.confirmations + (r.confirmations === 1 ? ' confirmation' : ' confirmations'));
    return parts.join(' \u00b7 ');
  }

  // Rows arrive display-ready from Rust; only colours and icons are chosen here.
  function styleRow(r) {
    var incoming = r.dir === 'in' || r.dir === 'coinbase';
    return {
      icon: r.dir === 'coinbase' ? '◆' : (r.dir === 'in' ? '↓' : (r.dir === 'self' ? '↻' : '↑')),
      iconColor: incoming ? ACCENT : '#D9D9D9',
      label: r.label, when: when(r), tag: r.tag,
      tagColor: '#A6A6A6',
      amt: r.amt, amtColor: incoming ? ACCENT : '#FFFFFF'
    };
  }

  class Component extends DCLogic {
    mounted() {
      var self = this;
      this.state.screen = 'overview';
      this.refresh();
      setInterval(function () { if (!self.state.busy) self.refresh(); }, POLL_MS);
    }

    refresh() {
      var self = this;
      api('wallet_overview').then(function (ov) {
        // Only this poll's own error is cleared here. An action's error
        // (actErr) stays until the user acts again: a poll must never wipe it.
        self.setState({ ov: ov, ovErr: '' });
      }, function (e) {
        if (e.message === 'The wallet is locked.') { go('index.html'); return; }
        self.setState({ ovErr: e.message });
      });
      if (this.state.screen === 'history') this.loadHistory();
    }

    retry() {
      var self = this;
      self.setState({ retrying: true, actErr: '' });
      api('node_retry').then(function () { self.setState({ retrying: false }); self.refresh(); },
        function (e) { self.setState({ retrying: false, actErr: e.message }); });
    }

    loadHistory() {
      var self = this;
      api('wallet_history').then(function (h) { self.setState({ history: h.rows, historyNote: h.note }); },
        function (e) { self.setState({ actErr: e.message }); });
    }

    rescan() {
      var self = this;
      // The rescan runs in the background; the status line shows its progress.
      self.setState({ rescanning: true, actErr: '' });
      api('wallet_rescan').then(function (m) {
        self.setState({ rescanning: false, notice: m });
        self.refresh();
      }, function (e) { self.setState({ rescanning: false, notice: '', actErr: e.message }); });
    }

    importKey() {
      var self = this;
      var wif = takeField('wif');
      if (!wif.trim()) { self.setState({ importErr: 'Paste a private key first.' }); return; }
      self.setState({ busy: true, importErr: '' });
      api('import_key', { wif: wif }).then(function (addr) {
        self.setState({ busy: false, importedKey: addr, importErr: '' });
        self.refresh();
      }, function (e) { self.setState({ busy: false, importErr: e.message }); });
      wif = '';
    }

    importMove(shield) {
      var self = this;
      var from = self.state.importedKey;
      self.setState({ busy: true, importErr: '' });
      // Both previews cover only the imported key's coins (library v2.2).
      api(shield ? 'import_shield_preview' : 'import_sweep_preview', { from: from }).then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: shield ? 'ishield' : 'sweep', imported: from, screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, importErr: e.message }); });
    }

    shield() {
      var self = this;
      self.setState({ busy: true, actErr: '' });
      api('shield_preview').then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: 'shield', screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, actErr: e.message }); });
    }

    // Every Sapling note into Orchard, before NU2 freezes them.
    moveToOrchard() {
      var self = this;
      self.setState({ busy: true, actErr: '' });
      api('move_to_orchard_preview').then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: 'move', screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, actErr: e.message }); });
    }

    loadAddress(fresh) {
      var self = this;
      if (fresh === 'u') {
        self.setState({ busy: true });
        api('receive_new_unified_address').then(function (r) {
          self.setState({ busy: false, unified: r, unifiedErr: '', ucopied: false, zcopied: false });
          api('receive_shielded_address').then(function (z) { self.setState({ sapling: z, saplingErr: '' }); },
            function (e) { self.setState({ saplingErr: e.message }); });
        }, function (e) { self.setState({ busy: false, unifiedErr: e.message }); });
        return;
      }
      api('receive_unified_address').then(function (r) { self.setState({ unified: r, unifiedErr: '' }); },
        function (e) { self.setState({ unified: null, unifiedErr: e.message }); });
      api('receive_shielded_address').then(function (r) { self.setState({ sapling: r, saplingErr: '' }); },
        function (e) { self.setState({ sapling: null, saplingErr: e.message }); });
      self.setState({ busy: true, recvErr: '', copied: false });
      api(fresh ? 'receive_new_address' : 'receive_address').then(function (r) {
        self.setState({ busy: false, recv: r });
      }, function (e) { self.setState({ busy: false, recvErr: e.message }); });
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
      var fromShielded = this.state.source === 'shielded';
      if (!to) { self.setState({ sendErr: 'Enter an address to send to.' }); return; }
      // The wallet library refuses these too; saying so here spares a round trip.
      if (this.state.ov && this.state.ov.shieldedOnly && T_ADDR.test(to)) { self.setState({ sendErr: this.state.ov.saplingAllowed ? T_REFUSED : T_REFUSED_NU2 }); return; }
      if (!max && !amt) { self.setState({ sendErr: 'Enter an amount.' }); return; }
      self.setState({ busy: true, sendErr: '', formTo: to, formAmt: max ? '' : amt });
      // Memo and pool rules are checked by the wallet library.
      // Parsing the amount, choosing inputs, the fee and the change all
      // happen in the wallet library. This page only shows the result.
      api('send_preview', { req: { to: to, amount: max ? null : amt, max: !!max, memo: memo || null, fromShielded: fromShielded } }).then(function (pv) {
        self.setState({ busy: false, preview: pv, confirmKind: 'send', screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, sendErr: e.message }); });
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
      var tabs = [['overview', 'Overview'], ['send', 'Send'], ['receive', 'Receive'], ['history', 'History'], ['import', 'Import key'], ['settings', 'Settings']]
        .map(function (t) {
          return {
            label: t[1], cur: tabOf === t[0] ? 'page' : 'false',
            bg: tabOf === t[0] ? '#2A2A2A' : 'transparent', fg: tabOf === t[0] ? ACCENT : '#D9D9D9',
            go: t[0] === 'settings' ? function () { go('settings.html?from=wallet'); } : function () { self.show(t[0]); }
          };
        });
      var kindTitle = { send: 'Send ZMR', sweep: 'Import key', ishield: 'Import key', shield: 'Shield funds', move: 'Move to Orchard' }[kind];
      var titles = { overview: 'Overview', send: 'Send ZMR', confirm: kindTitle, sent: kindTitle, receive: 'Receive ZMR', history: 'History', import: 'Import key' };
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
      var history = (st.history || []).map(styleRow);
      var sync = ov ? ov.sync : null;
      return {
        accent: ACCENT, tabs: tabs, title: titles[s], banner: st.actErr || st.ovErr || '', notice: st.notice || '',
        badge: net === 'Regtest' ? 'Regtest · ' + (sapling ? 'Sapling and Orchard' : 'Orchard') : net === 'Mainnet' ? badgeFor(net) : (sapling ? badgeFor(net) : 'Testnet beta · Orchard'),
        rescan: function () { self.rescan(); },
        rescanBusy: !!st.rescanning,
        rescanLabel: st.rescanning ? 'Rescanning\u2026' : 'Rescan',
        syncColor: !sync ? '#8C8C8C' : (sync.ok ? ACCENT : (/offline|unreachable|busy|Wrong|problem/.test(sync.label) ? '#E8543A' : '#8C8C8C')),
        syncLabel: sync ? sync.label : 'Connecting\u2026',
        syncDetail: sync ? sync.detail : '',
        scanNote: ov ? ov.scanNote : '',
        offlineTitle: ov ? ov.offlineTitle : '',
        offlineText: ov ? ov.offlineText : '',
        retry: function () { self.retry(); },
        retrying: !!st.retrying,
        changeServer: function () { go('settings.html?from=wallet'); },

        isOverview: s === 'overview',
        total: ov ? ov.total : '—',
        spendableLine: ov ? ov.spendable + ' spendable now' : '',
        shieldedValue: ov ? ov.shielded : '—',
        shieldedNote: ov ? ov.shieldedNote : '',
        shieldedTotal: ov ? ov.shieldedTotal : '—',
        orchardValue: ov ? ov.orchard : '—',
        orchardNote: ov ? ov.orchardNote : '',
        saplingShown: sapling,
        saplingNote: ov ? ov.saplingNote : '',
        moveSapling: !!(ov && ov.moveSapling),
        noMove: !ov || !ov.moveSapling || !!st.busy,
        moveIt: function () { self.moveToOrchard(); },
        transparentValue: ov ? ov.transparent : '—',
        transparentTitle: ov && ov.shieldedOnly ? 'Transparent, to shield' : 'Transparent',
        noShield: !ov || !ov.shieldable || !!st.busy,
        shieldIt: function () { self.shield(); },
        subBalances: ov ? ov.sub : [],
        activity: ov ? ov.activity.map(styleRow) : [],
        activityEmpty: !ov ? 'Loading\u2026' : (ov.activity.length === 0 ? (ov.scanNote ? 'No transactions found yet.' : 'No transactions yet.') : ''),
        goSend: function () { self.show('send'); },
        goReceive: function () { self.show('receive'); },
        goOverview: function () { self.show('overview'); self.refresh(); },

        isSendForm: s === 'send',
        formTo: st.formTo || '', formAmt: st.formAmt || '',
        toPlaceholder: !sapling ? 'Unified (nu…) address' : (ov && ov.shieldedOnly ? 'Unified (nu…) or Sapling address' : 'Unified, Sapling or transparent address'),
        sources: [['transparent', 'Transparent'], ['shielded', 'Shielded']].map(function (o) {
          var on = (st.source || 'transparent') === o[0];
          return { id: 'src-' + o[0], label: o[1], on: on ? 'true' : 'false', bg: on ? ACCENT : 'transparent', fg: on ? '#1A1A1A' : '#D9D9D9',
            pick: function () { self.setState({ source: o[0], sendErr: '' }); } };
        }),
        available: !ov ? '' : (st.source === 'shielded' ? ov.shieldedTotal + ' shielded spendable (' + (sapling ? 'Sapling and Orchard' : 'Orchard') + ')' : ov.spendable + ' transparent spendable'),
        privTitle: st.source === 'shielded' ? 'Shielded' : 'Transparent',
        privColor: st.source === 'shielded' ? ACCENT : '#A6A6A6',
        privFill: st.source === 'shielded' ? ACCENT : 'transparent',
        privText: st.source === 'shielded'
          ? (sapling
            ? 'Paying from your shielded balance (Sapling and Orchard) hides the sender and amount. To a unified or Sapling address the receiver is hidden too. Signing builds a proof and can take a while the first time.'
            : 'Paying from your shielded balance (Orchard) hides the sender, the receiver and the amount. Signing builds a proof and can take a while the first time.')
          : (ov && ov.shieldedOnly
            ? 'Paying from your transparent balance into a unified' + (sapling ? ' or Sapling' : '') + ' address: the sender and amount are public on chain, the receiver is hidden. The change goes to your shielded balance.'
            : 'Paying from your transparent balance: the sender and amount are public on chain. Sending to a unified or Sapling address hides the receiver.'),
        sendErr: st.sendErr || '', busy: !!st.busy,
        review: function () { self.preview(false); },
        sendMax: function () { self.preview(true); },

        isSendConfirm: s === 'confirm' && !!st.preview,
        confirmTitle: { send: 'Confirm send', sweep: 'Confirm sweep of imported key', ishield: 'Confirm shielding of imported key', shield: 'Confirm shielding', move: 'Confirm move to Orchard' }[kind],
        confirmLead: kind === 'sweep'
          ? 'This moves only the imported key\u2019s spendable coins to your own address below, which your recovery phrase backs up. Mined coins that must be shielded first are not included; use Shield for those.'
          : kind === 'ishield' ? 'This moves only the imported key\u2019s coins, mined ones included, into your own shielded (' + (st.preview && st.preview.own_pool === 'orchard' ? 'Orchard' : 'Sapling') + ') address below. Signing builds a zero-knowledge proof; the first time, the wallet may download and check the Sapling parameters (about 50 MB).'
          : kind === 'move' ? 'This moves your Sapling funds, up to 150 notes per transaction, into your own Orchard address below; if more are left, Move Sapling to Orchard stays on the overview for the rest. From NU2 the testnet is Orchard only and Sapling funds can no longer be spent. Signing builds a zero-knowledge proof, which can take a while.'
          : (kind === 'shield'
            ? (st.preview && st.preview.own_pool === 'sapling'
              ? 'This moves your mature mined coins and spendable transparent coins into your own shielded (Sapling) address below: Orchard starts at the network upgrade NU1, and until then the wallet shields into Sapling. Signing builds a zero-knowledge proof, which can take a while.'
              : 'This moves your mature mined coins and spendable transparent coins into your own shielded (Orchard) address below. Signing builds a zero-knowledge proof, which can take a while.')
            : ''),
        importedAddr: fromImport ? (st.imported || '') : '',
        toLabel: kind === 'send' ? 'TO' : 'TO YOUR ADDRESS',
        confirmBtn: kind === 'send' ? 'Confirm and send' : (kind === 'sweep' ? 'Confirm and sweep' : (kind === 'move' ? 'Confirm and move' : 'Confirm and shield')),
        importedKey: st.importedKey || '',
        importSweep: function () { self.importMove(false); },
        importShield: function () { self.importMove(true); },
        hasDust: !!(st.preview && st.preview.dust),
        hasNotes: !!(st.preview && st.preview.notes && st.preview.notes !== '0'),
        totalLabel: kind === 'send' ? 'Total leaving wallet' : 'Total from inputs',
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
            if (fromImport) self.setState({ busy: false, preview: null, screen: 'import', importErr: e.message });
            else if (toOverview) self.setState({ busy: false, preview: null, screen: 'overview', actErr: e.message });
            else self.setState({ busy: false, preview: null, screen: 'send', sendErr: e.message });
          });
        },
        cancelSend: function () { self.show(fromImport ? 'import' : (toOverview ? 'overview' : 'send')); },

        isImport: s === 'import',
        importErr: st.importErr || '',
        importLabel: st.busy ? 'Checking\u2026' : 'Import and review',
        importKey: function () { self.importKey(); },

        isSendDone: s === 'sent', txid: st.txid || '',

        isReceive: s === 'receive',
        addr: recv ? recv.addr : '',
        noAddr: !recv,
        qrSize: recv ? recv.size : 1,
        qr: qr,
        copyLabel: st.copied ? 'Copied' : 'Copy address',
        copyAddr: function () {
          navigator.clipboard.writeText(recv.addr).then(function () { self.setState({ copied: true }); },
            function () { self.setState({ recvErr: 'Could not reach the clipboard. Select the address and copy it.' }); });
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
        copyULabel: st.ucopied ? 'Copied' : 'Copy address',
        copyUAddr: function () {
          navigator.clipboard.writeText(us.addr).then(function () { self.setState({ ucopied: true }); },
            function () { self.setState({ unifiedErr: 'Could not reach the clipboard. Select the address and copy it.' }); });
        },
        newUAddr: function () { self.loadAddress('u'); },
        unifiedErr: st.unifiedErr || '',
        noZAddr: !st.sapling,
        copyZLabel: st.zcopied ? 'Copied' : 'Copy address',
        copyZAddr: function () {
          navigator.clipboard.writeText(st.sapling.addr).then(function () { self.setState({ zcopied: true }); },
            function () { self.setState({ saplingErr: 'Could not reach the clipboard. Select the address and copy it.' }); });
        },
        tLabel: ov && ov.shieldedOnly ? 'Your mining address (transparent)' : 'Your transparent address',
        tNote: ov && ov.shieldedOnly
          ? 'Only for mined coins: payments to transparent addresses are not allowed on this network. Shield mined coins (Overview, Shield it) before spending them.'
          : 'Everything sent to a transparent address is public on chain: amount, sender and this address.',
        saplingErr: st.saplingErr || '',
        saplingRecv: sapling,

        lockLabel: st.locking ? 'Locking\u2026' : 'Lock wallet',
        locking: !!st.locking,
        lockNow: function () {
          // Locking waits for a running sync to finish; say so meanwhile.
          self.setState({ locking: true });
          if (st.preview) api('send_cancel', { id: st.preview.id }).catch(function () {});
          api('lock_wallet').finally(function () { go('index.html'); });
        },

        isHistory: s === 'history',
        history: history,
        historyNote: st.historyNote || '',
        historyEmpty: !st.history ? 'Loading\u2026' : (st.history.length === 0 ? (st.historyNote ? 'No transactions found yet.' : 'No transactions yet.') : '')
      };
    }
  }
  mountDC({ Component: Component });
})();
