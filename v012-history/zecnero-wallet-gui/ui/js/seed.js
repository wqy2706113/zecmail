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
    mounted() {
      var self = this;
      api('onboard_reveal').then(function (list) {
        words = list;
        self.setState({ loaded: true, shown: true });
      }, function (e) {
        self.setState({ err: window.ZecI18n.display(e.message) });
      });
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
        hiddenNote: shown ? '' : (st.err || (words ? window.ZecI18n.t('Words hidden. Make sure nobody can see your screen, then show them again.') : window.ZecI18n.t('Loading…'))),
        noteColor: st.err ? '#E8A090' : '#A6A6A6',
        canToggle: !!words,
        toggleLabel: st.shown ? window.ZecI18n.t('Hide words') : window.ZecI18n.t('Show words'),
        toggle: function () { self.setState({ shown: !st.shown }); },
        canRestart: !words && !!st.err,
        restart: function () {
          api('onboard_discard').then(function () { go('index.html'); },
            function (e) { self.setState({ err: window.ZecI18n.display(e.message) }); });
        },
        back: function () {
          forget();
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
