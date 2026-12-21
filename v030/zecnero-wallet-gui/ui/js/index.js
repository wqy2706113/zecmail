(function () {
  'use strict';
  api('app_state').then(function (s) {
    setNetwork(s.network);
    if (!s.hasWallet) go('welcome.html');
    else if (!s.unlocked) go('unlock.html');
    else if (s.needsBackup) go('seed.html');
    else go(s.watchOnly ? 'wallet.html?view=assets' : 'wallet.html');
  }, function (e) {
    document.getElementById('msg').textContent = window.ZecI18n.display(e.message);
  });
})();
