/* Every wallet operation goes through a Tauri command in src-tauri. The UI
 * never sees keys, never builds or signs transactions, never computes fees.
 * Errors come back as plain strings meant for display. */
(function () {
  'use strict';
  var invoke = window.__TAURI__.core.invoke;
  window.api = function (cmd, args) {
    return invoke(cmd, args || {}).catch(function (e) {
      throw new Error(typeof e === 'string' ? e : (e && e.message) || 'Unknown error');
    });
  };
  window.go = function (page) { window.location.replace(page); };
  window.BADGE = 'Testnet beta · Sapling, no Orchard yet';
})();
