(function () {
  'use strict';
  class Component extends DCLogic {
    renderVals() {
      var st = this.state;
      var self = this;
      return {
        accent: '#F26822', badge: BADGE, err: st.err || '', busy: !!st.busy,
        openSettings: function () { go('settings.html?from=welcome'); },
        restore: function () { go('restore.html'); },
        create: function () { go('create.html'); }
      };
    }
  }
  mountDC({ Component: Component });
})();
