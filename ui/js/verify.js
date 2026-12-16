(function () {
  'use strict';
  var ACCENT = '#F26822';
  // The answers are never sent to this page. The Rust side picks the
  // positions, sends three candidate words per position, and checks the
  // picks against the phrase it holds. A wrong answer gets a new challenge.
  class Component extends DCLogic {
    mounted() { this.load(''); }
    load(msg) {
      var self = this;
      api('onboard_challenge').then(function (qs) {
        self.setState({ qs: qs, picks: {}, busy: false, msg: msg });
      }, function (e) { self.setState({ qs: [], err: window.ZecI18n.display(e.message) }); });
    }
    renderVals() {
      var st = this.state;
      var self = this;
      var picks = st.picks || {};
      var spec = st.qs || [];
      var qs = spec.map(function (q) {
        return {
          n: q.n,
          opts: q.opts.map(function (w) {
            var sel = picks[q.n] === w;
            return {
              w: w, pressed: sel ? 'true' : 'false',
              bg: sel ? '#3A3A3A' : '#262626', fg: '#FFFFFF',
              border: sel ? ACCENT : '#3A3A3A',
              pick: function () {
                var p = Object.assign({}, picks); p[q.n] = w;
                self.setState({ picks: p, msg: '' });
              }
            };
          })
        };
      });
      var ready = spec.length > 0 && spec.every(function (q) { return !!picks[q.n]; }) && !st.busy;
      var msg = st.err || st.msg || '';
      return {
        accent: ACCENT, qs: qs, msg: msg,
        msgColor: st.done ? ACCENT : '#E8A090',
        disabled: !ready,
        btnBg: ready ? ACCENT : '#3A3A3A', btnFg: ready ? '#1A1A1A' : '#8C8C8C',
        submit: function () {
          self.setState({ busy: true, msg: '' });
          var answers = spec.map(function (q) { return { n: q.n, w: picks[q.n] }; });
          api('onboard_verify', { answers: answers }).then(function (ok) {
            if (ok) { self.setState({ done: true, msg: window.ZecI18n.t('All three match. Your backup works.') }); go('wallet.html'); }
            else self.load(window.ZecI18n.t('That doesn’t match your phrase. Check the paper and try these.'));
          }, function (e) { self.setState({ busy: false, err: window.ZecI18n.display(e.message) }); });
        },
        back: function () {
          api('onboard_discard').finally(function () { go('index.html'); });
        }
      };
    }
  }
  mountDC({ Component: Component });
})();
