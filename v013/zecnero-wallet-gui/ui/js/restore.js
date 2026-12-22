(function () {
  'use strict';
  var ACCENT = '#F26822';
  class Component extends DCLogic {
    renderVals() {
      var st = this.state;
      var self = this;
      return {
        badge: BADGE, err: st.err || '', busy: !!st.busy, reset: st.busy ? 'true' : null,
        btnLabel: st.busy ? window.ZecI18n.t('RESTORING\u2026') : window.ZecI18n.t('RESTORE WALLET'),
        btnBg: st.busy ? '#3A3A3A' : ACCENT, btnFg: st.busy ? '#8C8C8C' : '#1A1A1A',
        back: function () { wipeFields(); go('welcome.html'); },
        backup: function () { if (!self.submitting) { wipeFields(); go('vault.html?restore=1'); } },
        complete: function () { if (!self.submitting) { wipeFields(); go('vault.html?restore=1&kind=complete'); } },
        submit: function () {
          var bd = document.getElementById('birthday');
          var birthday = bd ? bd.value.trim() : '';
          if (self.submitting) return;
          self.submitting = true;
          // The height is checked first, so a bad one does not cost the typed phrase.
          api('restore_check_birthday', { birthday: birthday || null }).then(function () {
            var phrase = takeField('phrase'), p = takeField('pass'), c = takeField('pass2');
            self.setState({ busy: true, err: '' });
            // Word list and checksum are checked by the wallet library. The scan
            // for the wallet's coins then runs in the background with progress.
            api('restore_wallet', { phrase: phrase, passphrase: p, confirm: c, birthday: birthday || null }).then(
              function () { go('wallet.html'); },
              function (e) { self.submitting = false; self.setState({ busy: false, err: window.ZecI18n.display(e.message) }); });
            phrase = p = c = '';
          }, function (e) { self.submitting = false; self.setState({ busy: false, err: window.ZecI18n.display(e.message) }); });
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
