/* Every wallet operation goes through a Tauri command in src-tauri. The UI
 * does not build or sign transactions or compute fees. The native vault
 * requires per-operation authentication for credential exports.
 * Errors come back as plain strings meant for display. */
(function () {
  'use strict';
  var invoke = window.__TAURI__.core.invoke;
  // Every command answers well within this (waits for the wallet or the node
  // are bounded in Rust); it only guards against a page waiting forever.
  var TIMEOUT_MS = 180000;
  window.api = function (cmd, args) {
    var call = invoke(cmd, args || {}).catch(function (e) {
      var m = typeof e === 'string' ? e : (e && e.message);
      // Never an empty error: a failure must always say something on screen.
      throw new Error(m && String(m).trim() ? String(m) : 'The wallet reported an error without a message (' + cmd + ').');
    });
    var timer;
    var late = new Promise(function (_, reject) {
      timer = setTimeout(function () { reject(new Error('The wallet did not answer in time (' + cmd + '). Try again.')); }, TIMEOUT_MS);
    });
    return Promise.race([call, late]).finally(function () { clearTimeout(timer); });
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
  // The pages before the wallet show the network that index.js or the
  // settings page last saw.
  window.badgeFor = function (net) {
    return net === 'Mainnet' ? 'Mainnet beta · Orchard' : 'Testnet beta · Sapling and Orchard';
  };
  window.setNetwork = function (net) {
    sessionStorage.setItem('network', net);
    window.BADGE = badgeFor(net);
  };
  window.BADGE = badgeFor(sessionStorage.getItem('network'));
})();
