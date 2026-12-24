(function () {
  'use strict';
  var BACK_FROM_SETTINGS = { wallet: 'wallet.html', unlock: 'unlock.html', welcome: 'welcome.html' };
  var ACCENT = '#F26822';
  var NETS = [['Mainnet', 'https://rpc.zecnero.org'], ['Testnet', 'https://node.zecnero.org'], ['Regtest', '']];
  // What a node you do not run learns, and what it cannot. Kept in one place
  // so the settings page and the docs say the same thing.
  var PRIVACY = 'What the public node (or any node you do not run) can see: your IP address; each transaction you ' +
    'send, and when; and your transparent addresses with their balances and history, because the wallet looks ' +
    'up their coins by address, so the node can tell they belong together. It also sees which blocks the wallet ' +
    'downloads, which shows roughly when the wallet was created. What it cannot see: your keys or recovery ' +
    'phrase, which shielded addresses and notes are yours, your shielded balance, or the amounts and memos of ' +
    'shielded transactions, which stay encrypted. The scan for your coins and all signing happen on this ' +
    'computer. The public node is run by the Zecnero project behind Cloudflare, so both can see the same. For ' +
    'full privacy, run your own node.';
  var OWN_PRIVACY = 'With your own node nothing leaves this computer except what your node shares with the ' +
    'network: the transactions you send. Your keys, the scan for your coins and signing stay here.';

  class Component extends DCLogic {
    mounted() {
      var self = this;
      api('settings_get').then(function (s) {
        if (self.state.net) return;
        setNetwork(s.network);
        self.setState({
          net: s.network, mode: s.nodeMode, port: String(s.rpcPort), cookie: s.cookiePath || '',
          url: s.customUrl || '', nets: s.networks, cb: !!s.allowUnshieldedCoinbase, loaded: true
        });
      }, function (e) { self.setState({ msg: e.message, bad: true }); });
    }
    // Each network has its own node settings: picking one shows what was
    // last saved for it, and nothing typed for the network left behind.
    pickNet(net) {
      var self = this;
      self.setState({ net: net, mode: null, port: '', cookie: '', url: '', cb: false, fresh: true, loaded: false, msg: '', bad: false });
      api('settings_get', { network: net }).then(function (s) {
        if (self.state.net !== s.network) return;
        self.setState({
          mode: s.nodeMode, port: String(s.rpcPort), cookie: s.cookiePath || '', url: s.customUrl || '',
          cb: !!s.allowUnshieldedCoinbase, fresh: true, loaded: true
        });
      }, function (e) { self.setState({ msg: e.message, bad: true }); });
    }
    // Keeps what was typed in fields that the next render may hide.
    keep() {
      var st = { fresh: false };
      var p = document.getElementById('port'), c = document.getElementById('cookie'), u = document.getElementById('nodeurl');
      if (p) st.port = p.value;
      if (c) st.cookie = c.value;
      if (u) st.url = u.value;
      var cb = document.getElementById('cbspend');
      if (cb) st.cb = !!cb.checked;
      return st;
    }
    renderVals() {
      var st = this.state;
      var self = this;
      var net = st.net || 'Mainnet';
      var nets = st.nets || NETS;
      var publicUrl = (nets.filter(function (n) { return n[0] === net; })[0] || [net, ''])[1];
      var hasPublic = !!publicUrl;
      var mode = st.mode || 'OwnNode';
      if (mode === 'Public' && !hasPublic) mode = 'OwnNode';
      var modes = [
        ['OwnNode', window.ZecI18n.t('My own node'), window.ZecI18n.t('zecnerod on this computer (127.0.0.1), with its cookie file. The most private.')],
        ['Custom', window.ZecI18n.t('Custom node URL'), window.ZecI18n.t('A node you trust elsewhere: https:// only (http:// only for 127.0.0.1).')],
        ['Public', window.ZecI18n.t('Public node'), hasPublic
          ? window.ZecI18n.t('Nothing to install. The wallet talks to ') + publicUrl.replace(/^https?:\/\//, '') +
            (/^http:/.test(publicUrl) ? '.' : window.ZecI18n.t(' over an encrypted connection.'))
          : window.ZecI18n.t('There is no public node for ') + net + '.']
      ].map(function (m) {
        var on = mode === m[0];
        var off = !st.loaded || !!st.busy || (m[0] === 'Public' && !hasPublic);
        return {
          id: 'mode-' + m[0].toLowerCase(), label: m[1], note: m[2], on: on ? 'true' : 'false', off: off,
          bg: on ? '#2A2A2A' : 'transparent', border: on ? ACCENT : '#4D4D4D', dot: on ? ACCENT : 'transparent',
          pick: function () { var k = self.keep(); k.mode = m[0]; k.msg = ''; self.setState(k); }
        };
      });
      return {
        mailSettings: new URLSearchParams(location.search).get('from') === 'wallet',
        accent: ACCENT, badge: BADGE, busy: !!st.busy || !st.loaded,
        lead: window.ZecI18n.t('Choose how the wallet reaches the Zecnero network. In every case your keys, the scan for your coins and signing stay on this computer.'),
        port: st.port || '', cookie: st.cookie || '', customUrl: st.url || '',
        nets: nets.map(function (n) {
          var on = net === n[0];
          return {
            label: n[0], on: on ? 'true' : 'false',
            bg: on ? ACCENT : 'transparent', fg: on ? '#1A1A1A' : '#D9D9D9',
            pick: function () { if (n[0] !== net) self.pickNet(n[0]); }
          };
        }),
        netNote: net === 'Regtest' ? window.ZecI18n.t('Regtest is for local testing against your own node only.')
          : net === 'Mainnet' ? window.ZecI18n.t('The Zecnero main network. This wallet is in beta: keep only small amounts in it.')
            : window.ZecI18n.t('The public Zecnero test network. Test coins have no value.'),
        modes: modes,
        isOwn: mode === 'OwnNode', isCustom: mode === 'Custom',
        privacy: window.ZecI18n.t(mode === 'OwnNode' ? OWN_PRIVACY : PRIVACY),
        cbChecked: !!st.cb, debugOption: net !== 'Mainnet', fresh: st.fresh ? 'true' : null,
        msg: window.ZecI18n.display(st.msg || ''), msgColor: st.bad ? '#E8A090' : ACCENT,
        // Explicit routes: back returns to the screen that opened Settings.
        back: function () { go(BACK_FROM_SETTINGS[new URLSearchParams(location.search).get('from')] || 'index.html'); },
        save: function () {
          if (!st.loaded || st.busy) return;
          var k = self.keep();
          var port = (k.port !== undefined ? k.port : (st.port || '')).trim();
          var cookie = (k.cookie !== undefined ? k.cookie : (st.cookie || '')).trim();
          var url = (k.url !== undefined ? k.url : (st.url || '')).trim();
          var cb = k.cb !== undefined ? k.cb : !!st.cb;
          if (mode === 'OwnNode' && (!/^[0-9]{1,5}$/.test(port) || Number(port) < 1 || Number(port) > 65535)) {
            self.setState({ msg: 'Port must be a number from 1 to 65535.', bad: true, port: port, cookie: cookie }); return;
          }
          if (mode === 'Custom' && !url) {
            self.setState({ msg: 'Enter the node’s address, starting with https://.', bad: true }); return;
          }
          self.setState({ busy: true, msg: 'Connecting…', bad: false, port: port, cookie: cookie, url: url, cb: cb, mode: mode });
          api('settings_set', { settings: {
            network: net, nodeMode: mode, rpcPort: Number(port) || 0, cookiePath: cookie, customUrl: url,
            allowUnshieldedCoinbase: cb && net !== 'Mainnet', publicUrl: ''
          } })
            .then(function () { setNetwork(net); return api('node_test'); })
            .then(function (r) { self.setState({ busy: false, bad: false, msg: r }); },
              function (e) { self.setState({ busy: false, bad: true, msg: e.message }); });
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
