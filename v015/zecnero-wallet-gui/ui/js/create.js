(function () {
  'use strict';
  var ACCENT = '#F26822';
  class Component extends DCLogic {
    renderVals() {
      var st = this.state;
      var self = this;
      return {
        badge: BADGE, err: st.err || '', busy: !!st.busy, reset: st.busy ? 'true' : null,
        btnLabel: st.busy ? window.ZecI18n.t('CREATING\u2026') : window.ZecI18n.t('CONTINUE'),
        btnBg: st.busy ? '#3A3A3A' : ACCENT, btnFg: st.busy ? '#8C8C8C' : '#1A1A1A',
        back: function () { wipeFields(); go('welcome.html'); },
        submit: function () {
          if (self.state.busy) return;
          var fromBlock1 = document.getElementById('scan-all').checked;
          var p = takeField('pass'), c = takeField('pass2');
          self.setState({ busy: true, err: '' });
          // The wallet library generates the phrase; the Rust side keeps it
          // until seed.html asks for it once.
          api('onboard_new', { passphrase: p, confirm: c, fromBlock1: fromBlock1 }).then(function () { go('seed.html'); },
            function (e) { self.setState({ busy: false, err: window.ZecI18n.display(e.message) }); });
          p = c = '';
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
