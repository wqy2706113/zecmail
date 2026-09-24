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
        back: function () { wipeFields(); go('welcome.html'); },
        submit: function () {
          var phrase = takeField('phrase'), p = takeField('pass'), c = takeField('pass2');
          self.setState({ busy: true, err: '' });
          // Word list and checksum are checked by the wallet library. Restoring
          // scans the node for used addresses, which can take a while.
          api('restore_wallet', { phrase: phrase, passphrase: p, confirm: c }).then(
            function () { go('wallet.html'); },
            function (e) { self.setState({ busy: false, err: e.message }); });
          phrase = p = c = '';
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
