(function () {
  'use strict';
  var ACCENT = '#F26822';
  class Component extends DCLogic {
    renderVals() {
      var st = this.state;
      var self = this;
      return {
        badge: BADGE, err: st.err || '', busy: !!st.busy, reset: st.busy ? 'true' : null,
        btnBg: st.busy ? '#3A3A3A' : ACCENT, btnFg: st.busy ? '#8C8C8C' : '#1A1A1A',
        back: function () { wipeFields(); go('index.html'); },
        openSettings: function () { wipeFields(); go('settings.html?from=unlock'); },
        submit: function () {
          var p = takeField('pass');
          self.setState({ busy: true, err: '' });
          api('unlock', { passphrase: p }).then(function (needsBackup) {
            go(needsBackup ? 'seed.html' : 'wallet.html');
          }, function (e) { self.setState({ busy: false, err: window.ZecI18n.display(e.message) }); });
          p = '';
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
