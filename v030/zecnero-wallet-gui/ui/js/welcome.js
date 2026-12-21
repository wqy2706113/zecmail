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
        backup: function () { go('vault.html?restore=1'); },
        create: function () { go('create.html'); }
      };
    }
  }
  mountDC({ Component: Component });
})();
