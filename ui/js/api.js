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
  // Every screen change replaces the current page, so the webview history
  // never holds a page to go back to. Routes are explicit (see each page's
  // back handler); the webview's own back/forward (Alt+Left, the mouse back
  // button, the Browser Back key) is switched off so it can never land on a
  // stale or half-loaded page.
  window.go = function (page) { window.location.replace(page); };
  window.addEventListener('keydown', function (e) {
    if ((e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) ||
        e.key === 'BrowserBack' || e.key === 'BrowserForward') {
      e.preventDefault();
    }
  }, true);
  ['mousedown', 'mouseup', 'auxclick'].forEach(function (t) {
    window.addEventListener(t, function (e) {
      if (e.button === 3 || e.button === 4) e.preventDefault();
    }, true);
  });
  window.BADGE = 'Testnet beta · Sapling, no Orchard yet';
})();
