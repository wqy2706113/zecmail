(function () {
  'use strict';
  var ACCENT = '#F26822';
  // The words live only in this closure while the page is open. They are
  // never put in state that outlives the page, never logged, never stored.
  var words = null;

  function forget() {
    if (words) for (var i = 0; i < words.length; i++) words[i] = '';
    words = null;
  }
  window.addEventListener('pagehide', forget);

  class Component extends DCLogic {
    authenticate() {
      if (this.state.busy || words) return;
      var self = this;
      var pass = takeField('seed-pass');
      self.setState({ busy: true, err: '' });
      api('onboard_reveal', { passphrase: pass }).then(function (list) {
        words = list;
        self.setState({ busy: false, loaded: true, shown: true });
      }, function (e) {
        self.setState({ busy: false, err: window.ZecI18n.display(e.message) });
      });
      pass = '';
    }
    renderVals() {
      var st = this.state;
      var self = this;
      var shown = !!(words && st.shown);
      return {
        accent: ACCENT,
        count: words ? words.length : 24,
        showGrid: shown,
        words: shown ? words.map(function (w, i) { return { n: i + 1, w: w }; }) : [],
        busy: !!st.busy,
        authenticate: function () { self.authenticate(); },
        hiddenNote: shown ? '' : (st.err || window.ZecI18n.t(st.busy ? 'Loading…' : 'Verify your wallet passphrase before revealing the words.')),
        noteColor: st.err ? '#E8A090' : '#A6A6A6',
        canToggle: !!words,
        toggleLabel: st.shown ? window.ZecI18n.t('Hide words') : window.ZecI18n.t('Show words'),
        toggle: function () {
          forget();
          self.setState({ shown: false, busy: true });
          api('lock_wallet').finally(function () { go('index.html'); });
        },
        canRestart: false,
        restart: function () {
          api('onboard_discard').then(function () { go('index.html'); },
            function (e) { self.setState({ err: window.ZecI18n.display(e.message) }); });
        },
        back: function () {
          if (st.busy) return;
          forget();
          wipeFields();
          api('onboard_discard').finally(function () { go('index.html'); });
        },
        notReady: !words,
        btnBg: words ? ACCENT : '#3A3A3A', btnFg: words ? '#1A1A1A' : '#8C8C8C',
        next: function () { forget(); go('verify.html'); }
      };
    }
  }
  mountDC({ Component: Component });
})();
