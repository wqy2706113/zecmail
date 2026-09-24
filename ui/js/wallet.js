(function () {
  'use strict';
  var ACCENT = '#F26822';
  var POLL_MS = 15000;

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
        self.setState({ ov: ov, banner: '' });
      }, function (e) {
        if (/locked/i.test(e.message)) { go('index.html'); return; }
        self.setState({ banner: e.message });
      });
      if (this.state.screen === 'history') this.loadHistory();
    }

    loadHistory() {
      var self = this;
      api('wallet_history').then(function (h) { self.setState({ history: h }); },
        function (e) { self.setState({ banner: e.message }); });
    }

    loadAddress(fresh) {
      var self = this;
      self.setState({ busy: true, recvErr: '', copied: false });
      api(fresh ? 'receive_new_address' : 'receive_address').then(function (r) {
        self.setState({ busy: false, recv: r });
      }, function (e) { self.setState({ busy: false, recvErr: e.message }); });
    }

    show(screen) {
      // Leaving a pending confirm screen drops the preview on the Rust side.
      if (this.state.preview) api('send_cancel', { id: this.state.preview.id }).catch(function () {});
      this.setState({ screen: screen, preview: null, sendErr: '', txid: '' });
      if (screen === 'receive' && !this.state.recv) this.loadAddress(false);
      if (screen === 'history') this.loadHistory();
    }

    preview(max) {
      var self = this;
      var to = document.getElementById('to').value.trim();
      var amt = document.getElementById('amt').value.trim();
      if (!to) { self.setState({ sendErr: 'Enter an address to send to.' }); return; }
      if (!max && !amt) { self.setState({ sendErr: 'Enter an amount.' }); return; }
      self.setState({ busy: true, sendErr: '', formTo: to, formAmt: max ? '' : amt });
      // Parsing the amount, choosing inputs, the fee and the change all
      // happen in the wallet library. This page only shows the result.
      api('send_preview', { req: { to: to, amount: max ? null : amt, max: !!max } }).then(function (pv) {
        self.setState({ busy: false, preview: pv, screen: 'confirm' });
      }, function (e) { self.setState({ busy: false, sendErr: e.message }); });
    }

    renderVals() {
      var st = this.state;
      var self = this;
      var s = st.screen || 'overview';
      var ov = st.ov;
      var tabOf = s === 'confirm' || s === 'sent' ? 'send' : s;
      var tabs = [['overview', 'Overview'], ['send', 'Send'], ['receive', 'Receive'], ['history', 'History'], ['settings', 'Settings']]
        .map(function (t) {
          return {
            label: t[1], cur: tabOf === t[0] ? 'page' : 'false',
            bg: tabOf === t[0] ? '#2A2A2A' : 'transparent', fg: tabOf === t[0] ? ACCENT : '#D9D9D9',
            go: t[0] === 'settings' ? function () { go('settings.html'); } : function () { self.show(t[0]); }
          };
        });
      var titles = { overview: 'Overview', send: 'Send ZMR', confirm: 'Send ZMR', sent: 'Send ZMR', receive: 'Receive ZMR', history: 'History' };
      var recv = st.recv;
      var qr = [];
      if (recv) for (var i = 0; i < recv.qr.length; i++) if (recv.qr.charCodeAt(i) === 49) qr.push({ x: i % recv.size, y: Math.floor(i / recv.size) });
      var history = (st.history || []).map(styleRow);
      var sync = ov ? ov.sync : null;
      return {
        accent: ACCENT, badge: BADGE, tabs: tabs, title: titles[s], banner: st.banner || '',
        syncColor: sync && sync.ok ? ACCENT : '#8C8C8C',
        syncLabel: sync ? sync.label : 'Connecting…',
        syncDetail: sync ? sync.detail : '',

        isOverview: s === 'overview',
        spendable: ov ? ov.spendable : '—',
        subBalances: ov ? ov.sub : [],
        activity: ov ? ov.activity.map(styleRow) : [],
        activityEmpty: !ov ? 'Loading\u2026' : (ov.activity.length === 0 ? 'No transactions yet.' : ''),
        goSend: function () { self.show('send'); },
        goReceive: function () { self.show('receive'); },
        goOverview: function () { self.show('overview'); self.refresh(); },

        isSendForm: s === 'send',
        formTo: st.formTo || '', formAmt: st.formAmt || '',
        toPlaceholder: 'Transparent address',
        available: ov ? ov.spendable + ' spendable' : '',
        sendErr: st.sendErr || '', busy: !!st.busy,
        review: function () { self.preview(false); },
        sendMax: function () { self.preview(true); },

        isSendConfirm: s === 'confirm' && !!st.preview,
        hasDust: !!(st.preview && st.preview.dust),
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
            self.setState({ busy: false, preview: null, screen: 'send', sendErr: e.message });
          });
        },
        cancelSend: function () { self.show('send'); },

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

        lockNow: function () {
          if (st.preview) api('send_cancel', { id: st.preview.id }).catch(function () {});
          api('lock_wallet').finally(function () { go('index.html'); });
        },

        isHistory: s === 'history',
        history: history,
        historyEmpty: !st.history ? 'Loading\u2026' : (st.history.length === 0 ? 'No transactions yet.' : '')
      };
    }
  }
  mountDC({ Component: Component });
})();
