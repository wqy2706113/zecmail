(function () {
  'use strict';
  var BACK_FROM_SETTINGS = { wallet: 'wallet.html', unlock: 'unlock.html', welcome: 'welcome.html' };
  var ACCENT = '#F26822';
  var NETS = [['Testnet', 'Testnet'], ['Regtest', 'Regtest']];
  class Component extends DCLogic {
    mounted() {
      var self = this;
      api('settings_get').then(function (s) {
        self.setState({ net: s.network, port: String(s.rpcPort), cookie: s.cookiePath || '', cb: !!s.allowUnshieldedCoinbase });
      }, function (e) { self.setState({ msg: e.message, bad: true }); });
    }
    renderVals() {
      var st = this.state;
      var self = this;
      var net = st.net || 'Testnet';
      return {
        accent: ACCENT, badge: BADGE, busy: !!st.busy,
        port: st.port || '', cookie: st.cookie || '',
        nets: NETS.map(function (n) {
          var on = net === n[0];
          return {
            label: n[1], on: on ? 'true' : 'false',
            bg: on ? ACCENT : 'transparent', fg: on ? '#1A1A1A' : '#D9D9D9',
            pick: function () {
              // Keep what was typed; the port and cookie defaults differ per
              // network, so a switch only changes them if they were untouched.
              self.setState({ net: n[0], port: document.getElementById('port').value, cookie: document.getElementById('cookie').value });
            }
          };
        }),
        netNote: net === 'Regtest' ? 'Regtest is for local testing against your own node only.' : 'The public Zecnero test network. Test coins have no value.',
        cbChecked: !!st.cb,
        msg: st.msg || '', msgColor: st.bad ? '#E8A090' : ACCENT,
        // Explicit routes: back returns to the screen that opened Settings.
        back: function () { go(BACK_FROM_SETTINGS[new URLSearchParams(location.search).get('from')] || 'index.html'); },
        save: function () {
          var port = document.getElementById('port').value.trim();
          var cookie = document.getElementById('cookie').value.trim();
          var cbEl = document.getElementById('cbspend');
          var cb = !!(cbEl && cbEl.checked);
          if (!/^[0-9]{1,5}$/.test(port) || Number(port) < 1 || Number(port) > 65535) {
            self.setState({ msg: 'Port must be a number from 1 to 65535.', bad: true }); return;
          }
          self.setState({ busy: true, msg: 'Connecting\u2026', bad: false, port: port, cookie: cookie, cb: cb });
          api('settings_set', { settings: { network: net, rpcPort: Number(port), cookiePath: cookie, allowUnshieldedCoinbase: cb } })
            .then(function () { return api('node_test'); })
            .then(function (r) { self.setState({ busy: false, bad: false, msg: r }); },
              function (e) { self.setState({ busy: false, bad: true, msg: e.message }); });
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
